use crate::{PetalCliManager, PetalManager, fetch_wasm_petals};
use chryzantema_config::initialize_environment;
use chryzantema_petal::PETAL_REGISTRY;
use chryzantema_traits::DynamicPetal;
use chryzantema_wasm_petal::WasmPetal;

/// Initializes the backend system.
/// Automatically discovers and registers all petals using the compile-time linker slice.
pub async fn initialize_system() -> PetalManager {
    initialize_environment().unwrap();
    let pm = PetalManager::default();

    for entry in PETAL_REGISTRY {
        // Instantiate the type-erased Box<dyn DynamicPetal>
        let petal = (entry.create_petal)();

        // Register it directly into the manager
        pm.register_petal(petal).await;
    }

    let wasm_petals = fetch_wasm_petals(&pm.config.wasm_plugins_path).unwrap();
    for (name, path) in wasm_petals {
        let petal = WasmPetal::new(&name, path).unwrap();
        let trait_object: Box<dyn DynamicPetal> = Box::new(petal);
        // Register it directly into the manager
        pm.register_petal(trait_object).await;
    }

    pm
}

/// Initializes the CLI interface.
/// Automatically discovers and registers all terminal command definitions.
pub fn initialize_cli() -> PetalCliManager {
    let mut cli = PetalCliManager::default();

    for entry in PETAL_REGISTRY {
        let cli_handler = (entry.create_cli)();

        // Register via your boxed CLI interface method
        cli.register_petal(entry.name, cli_handler);
    }

    cli
}
