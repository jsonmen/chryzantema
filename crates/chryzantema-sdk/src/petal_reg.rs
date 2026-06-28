// chryzantema_sdk/src/plugin_reg.rs
use crate::{DynamicPetal, PetalCli};
use linkme::distributed_slice;

pub struct PluginEntry {
    pub name: &'static str,
    pub create_petal: fn() -> Box<dyn DynamicPetal>,
    pub create_cli: fn() -> Box<dyn PetalCli>,
}

#[distributed_slice]
pub static REGISTERED_PLUGINS: [PluginEntry];
