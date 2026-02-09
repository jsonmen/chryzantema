use tokio::net::UnixListener;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use std::fs;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = "/tmp/tokio_socket.sock";
    
    // 1. Clean up existing socket file before binding
    let _ = fs::remove_file(path); 

    // 2. Bind the listener to the file path
    let listener = UnixListener::bind(path)?;
    println!("Listening on Unix socket: {}", path);

    loop {
        // 3. Accept incoming netcat connection
        let (mut stream, _) = listener.accept().await?;
        
        tokio::spawn(async move {
            let mut buf = [0; 1024];
            loop {
                // Read from netcat and write back (echo)
                match stream.read(&mut buf).await {
                    Ok(0) => break, // Socket closed
                    Ok(n) => {
                        let _ = stream.write_all(&buf[..n]).await;
                    }
                    Err(_) => break,
                }
            }
        });
    }
}

