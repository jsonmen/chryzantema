use tokio::net::TcpListener;
use tokio::io::AsyncReadExt;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // 1. Bind to the local address
    let listener = TcpListener::bind("127.0.0.1:8080").await?;
    println!("Tokio server listening on 8080...");

    loop {
        // 2. Accept the incoming netcat connection
        let (mut socket, addr) = listener.accept().await?;
        println!("New connection from: {}", addr);

        tokio::spawn(async move {
            let mut buf = [0; 1024];
            loop {
                // 3. Read data sent from netcat
                match socket.read(&mut buf).await {
                    Ok(0) => return, // Connection closed
                    Ok(n) => {
                        println!("Received: {:?}", String::from_utf8_lossy(&buf[..n]));
                    }
                    Err(e) => {
                        eprintln!("failed to read from socket; err = {:?}", e);
                        return;
                    }
                };
            }
        });
    }
}
