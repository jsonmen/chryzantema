use crate::PetalManager;
use ollama::Ollama;

pub fn initialize_system() -> PetalManager {
    let mut pm = PetalManager::new();
    
    pm.register_petal("ollama", Ollama::new());

    println!("--- Chryzantema Petals Initialized ---");
    pm
}
