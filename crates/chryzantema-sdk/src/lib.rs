pub mod communication;
pub mod kind;
pub mod petal;
pub mod petal_reg;
pub mod traits;
pub mod wasm_petal;

pub use chryzantema_types::Types;
pub use communication::{Event, receive_event, send_event};
pub use kind::PetalKind;
pub use petal::PetalStruct;
pub use petal_reg::{PluginEntry, REGISTERED_PLUGINS};
pub use traits::{DynamicPetal, PetalCli};
pub use wasm_petal::WasmPetal;

pub const SOCKET_PATH: &'static str = "/tmp/chryzantema.sock";

pub static CONFIG_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

pub fn get_config_dir() -> std::path::PathBuf {
    CONFIG_DIR
        .get_or_init(|| {
            let proj_dirs =
                directories::ProjectDirs::from("com", "jsonmen", "chryzantema").unwrap();
            let config_dir = proj_dirs.config_dir();
            std::fs::create_dir_all(config_dir).unwrap();
            config_dir.to_path_buf()
        })
        .clone()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_message() {
        println!("{:?}", Types::Message(String::from("Hello")));
    }
}
