use chryzantema_error::{ChryzantemaError, CommunicationError};
use chryzantema_pm::PetalManager;
use chryzantema_proto::{Event, receive_event, send_event}; // Ensure CommunicationError is imported
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::oneshot;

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
    mut stream: UnixStream,
    pm: Arc<PetalManager>,
) -> Result<(), ChryzantemaError> {
    let (mut reader, mut writer) = stream.split();

    loop {
        let event = match receive_event(&mut reader).await {
            Ok(e) => e,
            Err(e) => {
                if matches!(&e, CommunicationError::ReadSocket{source: io_err} if io_err.kind() == std::io::ErrorKind::UnexpectedEof)
                {
                    break Ok(());
                }

                return Err(e.into());
            }
        };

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
    }
}
