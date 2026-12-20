use chryzantema_traits::DynamicPetal;
use linkme::distributed_slice;

pub struct PetalEntry {
    pub name: &'static str,
    pub create_petal: fn() -> Box<dyn DynamicPetal>,
}

#[distributed_slice]
pub static PETAL_REGISTRY: [PetalEntry];
