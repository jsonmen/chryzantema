use crate::{PetalCliManager, PetalManager};
use chryzantema_sdk::REGISTERED_PLUGINS;

/// Initializes the backend system.
/// Automatically discovers and registers all petals using the compile-time linker slice.
pub fn initialize_system() -> PetalManager {
    let mut pm = PetalManager::default();

    for entry in REGISTERED_PLUGINS {
        // Instantiate the type-erased Box<dyn DynamicPetal>
        let petal = (entry.create_petal)();

        // Register it directly into the manager
        pm.register_petal(petal);
    }

    pm
}

/// Initializes the CLI interface.
/// Automatically discovers and registers all terminal command definitions.
pub fn initialize_cli() -> PetalCliManager {
    let mut cli = PetalCliManager::default();

    for entry in REGISTERED_PLUGINS {
        let cli_handler = (entry.create_cli)();

        // Register via your boxed CLI interface method
        cli.register_petal(entry.name, cli_handler);
    }

    cli
}
