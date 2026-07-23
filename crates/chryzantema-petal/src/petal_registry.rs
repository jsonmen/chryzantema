use chryzantema_traits::{DynamicPetal, PetalCli};
use linkme::distributed_slice;

pub struct PetalEntry {
    pub name: &'static str,
    pub create_petal: fn() -> Box<dyn DynamicPetal>,
    pub create_cli: fn() -> Box<dyn PetalCli>,
}

#[distributed_slice]
pub static PETAL_REGISTRY: [PetalEntry];
