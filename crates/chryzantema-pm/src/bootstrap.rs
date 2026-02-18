use crate::{PetalCliManager, PetalManager};
use candle::{Candle, CandleCli};
use ollama::{Ollama, OllamaCli};

/// Initializes the backend system.
/// Registers petals that run as background workers in the Core.
pub fn initialize_system() -> PetalManager {
    let mut pm = PetalManager::default();

    pm.register_petal("ollama", Ollama::default());
    pm.register_petal("candle", Candle::default());

    pm
}

/// Initializes the CLI interface.
/// Registers CLI handlers that define how commands look in the terminal.
pub fn initialize_cli() -> PetalCliManager {
    let mut cli = PetalCliManager::default();

    cli.register_petal("ollama", OllamaCli);
    cli.register_petal("candle", CandleCli);

    cli
}
