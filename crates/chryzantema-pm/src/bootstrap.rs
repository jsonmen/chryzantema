use crate::{PetalCliManager, PetalManager};
use llama_cpp::{LlamaCppCli, bootstrap_llama_cpp};
use ollama::{OllamaCli, bootstrap_ollama};

/// Initializes the backend system.
/// Registers petals that run as background workers in the Core.
pub fn initialize_system() -> PetalManager {
    let mut pm = PetalManager::default();

    pm.register_petal(bootstrap_llama_cpp());
    pm.register_petal(bootstrap_ollama());

    pm
}

/// Initializes the CLI interface.
/// Registers CLI handlers that define how commands look in the terminal.
pub fn initialize_cli() -> PetalCliManager {
    let mut cli = PetalCliManager::default();

    cli.register_petal("ollama", OllamaCli);
    cli.register_petal("llama-cpp", LlamaCppCli);

    cli
}
