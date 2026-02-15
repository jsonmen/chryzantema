use crate::{PetalCliManager, PetalManager};
use ollama::{Ollama, OllamaCli};

pub fn initialize_system() -> PetalManager {
    let mut pm = PetalManager::new();

    pm.register_petal("ollama", Ollama::new());

    pm
}
pub fn initialize_cli() -> PetalCliManager {
    let mut cli = PetalCliManager::new();

    cli.register_petal("ollama", OllamaCli::new());

    cli
}
