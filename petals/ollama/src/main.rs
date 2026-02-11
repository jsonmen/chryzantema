mod ollama;
use chryzantema_sdk::{Petal, Types};
use ollama::Ollama;

fn main() {
    let mut test_ollama = Ollama {};
    let result = test_ollama.handle_event(Types::Message("Hello, World!".to_string()));
    if let Types::Message(message) = result { 
        println!("{:?}", message);
    }
}
