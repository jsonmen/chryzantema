use chryzantema_core::run_server;
use chryzantema_pm::initialize_system;
use std::sync::Arc;
use tokio::sync::Mutex;

#[tokio::main]
async fn main() -> anyhow::Result<(), Box<dyn std::error::Error>> {
    let socket_path = "/tmp/chryzantema.sock";

    let pm = Arc::new(Mutex::new(initialize_system()));

    println!("--- Chryzantema Core Starting ---");

    if let Err(e) = run_server(socket_path, pm).await {
        eprintln!("Server Error: {}", e);
    }
    Ok(())
}
