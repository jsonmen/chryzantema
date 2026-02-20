use chryzantema_pm::PetalManager;
use chryzantema_sdk::{Event, receive_event, send_event};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Mutex, oneshot};

/// Starts the Unix Domain Socket server.
/// Handles socket cleanup and listens for incoming CLI connections.
pub async fn run_server<P: AsRef<Path>>(
    path: P,
    pm: Arc<Mutex<PetalManager>>,
) -> anyhow::Result<()> {
    // Remove existing socket file to prevent "Address already in use" errors
    if path.as_ref().exists() {
        fs::remove_file(&path)?;
    }

    let listener = UnixListener::bind(&path)?;

    loop {
        // Accept new connection from the CLI
        let (stream, _) = listener.accept().await?;
        let pm_clone = Arc::clone(&pm);

        // Spawn a new task for every connection to allow concurrent requests
        tokio::spawn(async move {
            if let Err(e) = handle_connection(stream, pm_clone).await {
                eprintln!("Connection Error: {}", e);
            }
        });
    }
}

/// Handles the communication lifecycle for a single connection.
/// Routes events to petals and returns their responses back to the socket.
pub async fn handle_connection(
    mut stream: UnixStream,
    pm: Arc<Mutex<PetalManager>>,
) -> anyhow::Result<()> {
    let (mut reader, mut writer) = stream.split();

    loop {
        // Wait for an event from the CLI client
        let event = match receive_event(&mut reader).await {
            Ok(e) => e,
            Err(e) => {
                if let Some(io_err) = e.downcast_ref::<std::io::Error>()
                    && io_err.kind() == std::io::ErrorKind::UnexpectedEof
                {
                    break Ok(());
                }
                return Err(e);
            }
        };
        // Create a oneshot channel to receive the response from the petal worker
        let (res_tx, res_rx) = oneshot::channel();

        // Scope the lock to release it as soon as we have the sender
        let petal_sender = {
            let pm_lock = pm.lock().await;
            pm_lock.petal_senders.get(&event.petal_name).cloned()
        };

        if let Some(tx) = petal_sender {
            // Forward the event and the response producer to the petal's dedicated task
            tx.send((event.clone(), res_tx)).await?;

            // Wait for the petal to process the event and provide a result
            let response_payload = res_rx.await?;

            let response_event = Event {
                petal_name: event.petal_name,
                event_name: event.event_name,
                model_name: event.model_name,
                payload: response_payload,
            };

            // Send the final result back to the CLI
            send_event(&mut writer, &response_event).await?;
        } else {
            // Log if a requested petal is not registered in the system
            eprintln!("Warning: Requested petal '{}' not found", event.petal_name);
        }
    }
}
