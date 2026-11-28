use chryzantema_error::{ChryzantemaError, CommunicationError};
use chryzantema_pm::PetalManager;
use chryzantema_proto::{Event, receive_event, send_event}; // Ensure CommunicationError is imported
use chryzantema_sem::{SpecialEvent, SpecialEventManager};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;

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
    let (event_tx, mut event_rx) = mpsc::channel::<Event>(32);
    let (event_response_tx, mut event_response_rx) = mpsc::channel::<Event>(32);
    let (special_event_tx, mut special_event_rx) = mpsc::channel::<SpecialEvent>(32);

    // Reader
    tokio::spawn(async move {
        loop {
            let event = match receive_event(&mut reader).await {
                Ok(e) => e,
                Err(CommunicationError::ReadSocket { source: io_err })
                    if io_err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break Ok(());
                }
                Err(e) => {
                    let err: ChryzantemaError = e.into();
                    return Err(err);
                }
            };

            if let Err(send_err) = event_tx.send(event).await {
                let unsent = send_err.0;
                tracing::error!(
                    petal = %unsent.petal_name,
                    event = %unsent.event_name,
                    "Receiver dropped before response could be delivered."
                );
                break Ok(());
            }
        }
    });

    // Writer
    tokio::spawn(async move {
        while let Some(event) = event_response_rx.recv().await {
            match send_event(&mut writer, &event).await {
                Ok(()) => (),
                Err(e) => {
                    let err: ChryzantemaError = e.into();
                    return Err(err);
                }
            };
        }
        Ok(())
    });

    let mut handlers: JoinSet<Result<(), ChryzantemaError>> = JoinSet::new();
    let mut event_rx_closed = false;
    let mut special_event_rx_closed = false;

    loop {
        if event_rx_closed || special_event_rx_closed && handlers.is_empty() {
            break;
        }

        tokio::select! {
            msg = event_rx.recv(), if !event_rx_closed => {
                match msg {
                    Some(event) => {
                        handlers.spawn(handle_event(event, event_response_tx.clone(), special_event_tx.clone(), Arc::clone(&pm)));
                    }
                    None => event_rx_closed = true,
                }
            }
            msg = special_event_rx.recv(), if !special_event_rx_closed => {
                match msg {
                    Some(special_event) => {
                        handlers.spawn(handle_special_event(special_event, event_response_tx.clone()));
                    }
                    None => special_event_rx_closed = true,
                }
            }
            Some(joined) = handlers.join_next(), if !handlers.is_empty() => {
                match joined {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => return Err(e),
                    Err(join_err) => {
                        tracing::error!("Handler task failed: {join_err}");
                    }
                }
            }
        }
    }

    drop(event_response_tx);
    Ok(())
    /*
    loop {
        let petal_sender = pm.petal_senders.get(&event.petal_name);

        if let Some(tx) = petal_sender {
            let (res_tx, res_rx) = oneshot::channel();

            match tx.send((event.clone(), res_tx)).await {
                Ok(_) => (),
                Err(_) => tracing::warn!(
                    petal = %event.petal_name,
                    event = %event.event_name,
                    "Receiver dropped before response could be delivered."
                ),
            };

            let response_payload =
                res_rx
                    .await
                    .map_err(|_| ChryzantemaError::ResponseChannelClosed {
                        petal_name: event.petal_name.clone(),
                        event_name: event.event_name.clone(),
                    })?;

            let response_event = Event {
                id: 0,
                event_name: event.event_name,
                petal_name: event.petal_name,
                payload: response_payload,
            };

            // Send the final result back to the CLI
            send_event(&mut writer, &response_event).await?;
        } else {
            return Err(ChryzantemaError::PetalNotFound {
                petal_name: event.petal_name,
            });
        }
    }*/
}
async fn handle_event(
    event: Event,
    response_sender: mpsc::Sender<Event>,
    special_event_sender: mpsc::Sender<SpecialEvent>,
    pm: Arc<PetalManager>,
) -> Result<(), ChryzantemaError> {
    let Some(petal_sender) = pm.petal_senders.get(&event.petal_name) else {
        return Err(ChryzantemaError::PetalNotFound {
            petal_name: event.petal_name,
        });
    };

    let id = event.id;
    let event_name = event.event_name.clone();
    let petal_name = event.petal_name.clone();
    let is_special = event.is_special;

    let sem = SpecialEventManager::new(id, special_event_sender);
    let (res_tx, res_rx) = oneshot::channel();

    if let Err(send_err) = petal_sender.send((event, res_tx, sem)).await {
        let (unsent, _, _) = send_err.0;
        tracing::warn!(
            petal = %unsent.petal_name,
            event = %unsent.event_name,
            "Receiver dropped before response could be delivered."
        );
    }

    let response_payload = res_rx
        .await
        .map_err(|_| ChryzantemaError::ResponseChannelClosed {
            petal_name: petal_name.clone(),
            event_name: event_name.clone(),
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
            "Receiver dropped before response could be delivered."
        );
    }

    Ok(())
}

async fn handle_special_event(
    event: SpecialEvent,
    response_sender: mpsc::Sender<Event>,
) -> Result<(), ChryzantemaError> {
    todo!()
}
