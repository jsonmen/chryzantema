use chryzantema_error::{ChryzantemaError, CommunicationError};
mod handle_special;
mod utils;
use chryzantema_pm::PetalManager;
use chryzantema_proto::{Event, receive_event, send_event};
use chryzantema_sem::{SpecialEvent, SpecialEventKind, SpecialEventManager};
use dashmap::DashMap;
use handle_special::{PendingApprovals, handle_approval, handle_stream};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;
use utils::into_special_event;

/// Starts the Unix Domain Socket server.
/// Handles socket cleanup and listens for incoming CLI connections.
pub async fn run_server<P: AsRef<Path>>(
    path: P,
    pm: Arc<PetalManager>,
) -> Result<(), ChryzantemaError> {
    // Remove existing socket file to prevent "Address already in use" errors
    if path.as_ref().exists() {
        fs::remove_file(&path)?;
    }

    let listener = UnixListener::bind(&path)?;

    loop {
        let (stream, _) = listener.accept().await?;
        let pm_clone = Arc::clone(&pm);

        tokio::spawn(async move {
            if let Err(e) = handle_connection(stream, pm_clone).await {
                tracing::error!("Connection Error: {}", e);
            }
        });
    }
}

/// Handles the communication lifecycle for a single connection.
/// Routes events to petals and returns their responses back to the socket.
pub async fn handle_connection(
    stream: UnixStream,
    pm: Arc<PetalManager>,
) -> Result<(), ChryzantemaError> {
    let (mut reader, mut writer) = stream.into_split();
    let (event_tx, mut event_rx) =
        mpsc::channel::<Event>(pm.config.server.event_channel_capacity.max(1));
    let (event_response_tx, mut event_response_rx) =
        mpsc::channel::<Event>(pm.config.server.event_response_channel_capacity.max(1));
    let (special_event_tx, mut special_event_rx) =
        mpsc::channel::<SpecialEvent>(pm.config.server.special_event_channel_capacity.max(1));
    let special_event_tx_reader = special_event_tx.clone();
    let pending_approvals: PendingApprovals = Arc::new(DashMap::new());

    // Reader
    let reader_handle = tokio::spawn(async move {
        loop {
            let event = match receive_event(&mut reader).await {
                Ok(e) => e,
                Err(CommunicationError::ReadSocket { source: io_err })
                    if io_err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    tracing::debug!("Client closed connection cleanly (EOF).");
                    break Ok(());
                }
                Err(e) => {
                    let err: ChryzantemaError = e.into();
                    tracing::error!(error = %err, "Socket reader failed.");
                    return Err(err);
                }
            };

            if event.is_special {
                let special_event = match into_special_event(event) {
                    Ok(se) => se,
                    Err(err) => {
                        tracing::error!(error = %err, "Failed to convert event into SpecialEvent");
                        return Err(err);
                    }
                };

                if let Err(send_err) = special_event_tx_reader.send(special_event).await {
                    let unsent = send_err.0;
                    tracing::warn!(
                        event_id = unsent.event_id,
                        "Special event channel closed before event could be delivered."
                    );
                    break Ok(());
                }
            } else if let Err(send_err) = event_tx.send(event).await {
                let unsent = send_err.0;
                tracing::warn!(
                    petal = %unsent.petal_name,
                    event = %unsent.event_name,
                    "Main event_rx closed before event could be delivered."
                );
                break Ok(());
            }
        }
    });

    // Writer
    let writer_handle = tokio::spawn(async move {
        while let Some(event) = event_response_rx.recv().await {
            if let Err(e) = send_event(&mut writer, &event).await {
                let err: ChryzantemaError = e.into();
                tracing::error!(error = %err, "Socket writer failed.");
                return Err(err);
            }
        }
        Ok(())
    });

    let mut handlers: JoinSet<Result<(), ChryzantemaError>> = JoinSet::new();
    let mut special_event_rx_closed = false;
    let mut main_highway_closed = false;

    loop {
        if main_highway_closed {
            tracing::error!(
                "Main event_rx closed; aborting active handlers and stopping connection."
            );
            handlers.abort_all();
            while let Some(joined) = handlers.join_next().await {
                if let Ok(Err(err)) = joined {
                    tracing::error!(error = %err, "Handler failed during shutdown.");
                }
            }
            break;
        }

        tokio::select! {
            msg = event_rx.recv() => {
                match msg {
                    Some(event) => {
                        handlers.spawn(handle_event(
                            event,
                            event_response_tx.clone(),
                            special_event_tx.clone(),
                            Arc::clone(&pm),
                        ));
                    }
                    None => {
                        tracing::error!("Main event_rx closed unexpectedly.");
                        main_highway_closed = true;
                    }
                }
            }
            msg = special_event_rx.recv(), if !special_event_rx_closed => {
                match msg {
                    Some(special_event) => {
                        handlers.spawn(handle_special_event(
                            special_event,
                            event_response_tx.clone(),
                            Arc::clone(&pending_approvals),
                        ));
                    }
                    None => {
                        tracing::warn!("Special event channel closed.");
                        special_event_rx_closed = true;
                    }
                }
            }
            Some(joined) = handlers.join_next(), if !handlers.is_empty() => {
                match joined {
                    Ok(Ok(())) => {}
                    Ok(Err(err)) => {
                        tracing::error!(error = %err, "Event handler returned an error.");
                    }
                    Err(join_err) if join_err.is_cancelled() => {}
                    Err(join_err) => {
                        tracing::error!(error = %join_err, "Handler task panicked.");
                    }
                }
            }
        }
    }

    // Dropping senders lets writer finish remaining queued responses before aborting
    drop(event_response_tx);
    drop(special_event_tx);
    pending_approvals.clear();

    reader_handle.abort();
    let _ = reader_handle.await;

    writer_handle.abort();
    let _ = writer_handle.await;

    Ok(())
}

async fn handle_event(
    event: Event,
    response_sender: mpsc::Sender<Event>,
    special_event_sender: mpsc::Sender<SpecialEvent>,
    pm: Arc<PetalManager>,
) -> Result<(), ChryzantemaError> {
    let Some(petal_sender) = pm.petal_senders.get(&event.petal_name) else {
        let err = ChryzantemaError::PetalNotFound {
            petal_name: event.petal_name.clone(),
        };
        tracing::error!(error = %err, petal = %event.petal_name, "Petal not found.");
        return Err(err);
    };

    let id = event.id;
    let event_name = event.event_name.clone();
    let petal_name = event.petal_name.clone();
    let is_special = event.is_special;

    let sem = SpecialEventManager::new(id, special_event_sender);
    let (res_tx, res_rx) = oneshot::channel();

    if let Err(send_err) = petal_sender.send((event, res_tx, sem)).await {
        let (unsent, _, _) = send_err.0;
        tracing::error!(
            petal = %unsent.petal_name,
            event = %unsent.event_name,
            "Petal receiver dropped before event could be delivered."
        );
        return Ok(());
    }

    let response_payload = res_rx.await.map_err(|_| {
        let err = ChryzantemaError::ResponseChannelClosed {
            petal_name: petal_name.clone(),
            event_name: event_name.clone(),
        };
        tracing::error!(error = %err, "Petal response oneshot dropped.");
        err
    })?;

    let response_event = Event {
        id,
        event_name,
        petal_name,
        is_special,
        payload: response_payload,
    };

    if let Err(send_err) = response_sender.send(response_event).await {
        let unsent = send_err.0;
        tracing::warn!(
            petal = %unsent.petal_name,
            event = %unsent.event_name,
            "Response channel closed before response could be delivered."
        );
    }

    Ok(())
}

async fn handle_special_event(
    event: SpecialEvent,
    response_sender: mpsc::Sender<Event>,
    pending_approvals: PendingApprovals,
) -> Result<(), ChryzantemaError> {
    let id = event.event_id;
    match event.kind {
        SpecialEventKind::Approval(action, event) => {
            handle_approval(id, action, event, response_sender, pending_approvals).await?
        }
        SpecialEventKind::Stream(event) => handle_stream(id, event, response_sender).await?,
    }
    Ok(())
}
