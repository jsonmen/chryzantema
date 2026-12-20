use crate::{PetalManager, fetch_wasm_petals};
use chryzantema_error::ChryzantemaError;
use chryzantema_mcp_petal::{McpPetal, fetch_mcp_servers};
use chryzantema_petal::PETAL_REGISTRY;
use chryzantema_traits::DynamicPetal;
use chryzantema_wasm_petal::WasmPetal;
use std::path::Path;

/// Initializes the backend system.
/// Automatically discovers and registers all petals using the compile-time linker slice.
pub async fn initialize_system<P: AsRef<Path>>(
    config_path: P,
) -> Result<PetalManager, ChryzantemaError> {
    let pm = PetalManager::new(config_path, "CHRYZANTEMA")?;

    for entry in PETAL_REGISTRY {
        // Instantiate the type-erased Box<dyn DynamicPetal>
        let mut petal = (entry.create_petal)();
        let default_config = petal.config().await?;
        let resolved_config = pm.config.resolve_config(petal.name(), default_config);
        petal.apply_config(resolved_config).await?;

        // Register it directly into the manager
        pm.register_petal(petal).await?;
    }

    let wasm_petals = fetch_wasm_petals(&pm.config.server.wasm_plugins_path)?;
    for (name, path) in wasm_petals {
        let mut petal = WasmPetal::new(&name, path)?;
        let default_config = petal.config().await?;
        let resolved_config = pm.config.resolve_config(&name, default_config);
        petal.apply_config(resolved_config).await?;

        let trait_object: Box<dyn DynamicPetal> = Box::new(petal);

        // Register it directly into the manager
        pm.register_petal(trait_object).await?;
    }
    let mcp_servers = fetch_mcp_servers(&pm.config.server.mcp_config_path).await?;
    for (name, entry) in mcp_servers {
        let petal = McpPetal::run_server(&name, entry).await?;
        let trait_object: Box<dyn DynamicPetal> = Box::new(petal);

        // Register it directly into the manager
        pm.register_petal(trait_object).await?;
    }
    Ok(pm)
}
