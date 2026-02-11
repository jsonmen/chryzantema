use tokio::net::{UnixListener, UnixStream};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use chryzantema_sdk::{Types, Petal};
use ollama::Ollama;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Mutex;
use anyhow::Result;
// temporal solution just to test the concept

struct Root {
    petals: std::collections::HashMap<String, Box<dyn Petal>>,
}

impl Root {
    fn new() -> Self {
        let mut petals: std::collections::HashMap<String, Box<dyn Petal>> = std::collections::HashMap::new();
        petals.insert("ollama".to_string(), Box::new(Ollama::new()));
        Self { petals }
    }
}

// Later i'll implement separate module for cli handle
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path = "/tmp/chryzantema.sock";
    
    // Створюємо Root один раз і загортаємо в Arc + Mutex
    let root = Arc::new(Mutex::new(Root::new()));

    println!("--- Chryzantema Core Starting ---");
    
    if let Err(e) = run_server(socket_path, root).await {
        eprintln!("Server Error: {}", e);
    }
    Ok(())
}

async fn run_server<P: AsRef<Path>>(path: P, root: Arc<Mutex<Root>>) -> tokio::io::Result<()> {
    if path.as_ref().exists() { fs::remove_file(&path)?; }
    let listener = UnixListener::bind(&path)?;

    loop {
        let (stream, _) = listener.accept().await?;
        let root_clone = Arc::clone(&root); // Клонуємо вказівник для нового потоку

        tokio::spawn(async move {
            if let Err(e) = handle_connection(stream, root_clone).await {
                eprintln!("Error: {}", e);
            }
        });
    }
}

async fn handle_connection(mut stream: UnixStream, root: Arc<Mutex<Root>>) -> Result<()> {
    let mut buf = [0; 1024];
    loop {
        let n = stream.read(&mut buf).await?;
        if n == 0 { return Ok(()); }

        if let Ok(text) = std::str::from_utf8(&buf[..n]) {
            let parts: Vec<&str> = text.trim().splitn(2, ' ').collect();
            if parts.len() < 2 { continue; }

            let target = parts[0];
            let payload = parts[1];

            // Блокуємо доступ до Root на час обробки
            let mut root_lock = root.lock().await;
            
            let response = match root_lock.petals.get_mut(target) {
                Some(petal) => { 
                    let Types::Message(res) = petal.handle_event(Types::Message(payload.to_string())).await?;
                    res
                },
                None => "Petal not found".to_string(),
            };

            stream.write_all(response.as_bytes()).await?;
        }
    }
}
