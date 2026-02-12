use tokio::net::{UnixListener, UnixStream};
use chryzantema_sdk::{Event, send_event, receive_event};
use chryzantema_pm::{PetalManager};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Mutex;

#[tokio::main]
async fn main() -> anyhow::Result<(), Box<dyn std::error::Error>> {
    let socket_path = "/tmp/chryzantema.sock";
    
    let pm = Arc::new(Mutex::new(PetalManager::new()));

    println!("--- Chryzantema Core Starting ---");
    
    if let Err(e) = run_server(socket_path, pm).await {
        eprintln!("Server Error: {}", e);
    }
    Ok(())
}

async fn run_server<P: AsRef<Path>>(path: P, pm: Arc<Mutex<PetalManager>>) -> anyhow::Result<()> {
    if path.as_ref().exists() { fs::remove_file(&path)?; }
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

async fn handle_connection(mut stream: UnixStream, pm: Arc<Mutex<PetalManager>>) -> anyhow::Result<()> {
    let (mut reader, mut writer) = stream.split();
    loop {
        let event = receive_event(&mut reader).await?;
        let mut pm_lock = pm.lock().await;
        if let Some(petal) = pm_lock.petals.get_mut(&event.petal_name) {
        let response_payload = petal.handle_event(event.payload).await?;
        
        let response_event = Event {
            petal_name: event.petal_name,
            event_name: event.event_name,
            payload: response_payload,
        };

        send_event(&mut writer, &response_event).await?;
    }
    }
}
