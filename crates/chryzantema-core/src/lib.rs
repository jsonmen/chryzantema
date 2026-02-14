use chryzantema_pm::PetalManager;
use chryzantema_sdk::{Event, receive_event, send_event};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Mutex, oneshot};


pub async fn run_server<P: AsRef<Path>>(path: P, pm: Arc<Mutex<PetalManager>>) -> anyhow::Result<()> {
    if path.as_ref().exists() {
        fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;

    loop {
        let (stream, _) = listener.accept().await?;
        let pm_clone = Arc::clone(&pm);

        tokio::spawn(async move {
            if let Err(e) = handle_connection(stream, pm_clone).await {
                eprintln!("Error: {}", e);
            }
        });
    }
}

pub async fn handle_connection(
    mut stream: UnixStream,
    pm: Arc<Mutex<PetalManager>>,
) -> anyhow::Result<()> {
    let (mut reader, mut writer) = stream.split();
    
    loop {
        let event = receive_event(&mut reader).await?;
        
        let (res_tx, res_rx) = oneshot::channel();

        let petal_sender = {
            let pm_lock = pm.lock().await;
            pm_lock.petal_senders.get(&event.petal_name).cloned()
        };

        if let Some(tx) = petal_sender {
            tx.send((event.clone(), res_tx)).await?;

            let response_payload = res_rx.await?;

            let response_event = Event {
                petal_name: event.petal_name,
                event_name: event.event_name,
                payload: response_payload,
            };

            send_event(&mut writer, &response_event).await?;
        }
    }
}

