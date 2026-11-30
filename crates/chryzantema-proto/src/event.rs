use chryzantema_types::Types;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Event {
    pub id: u64,
    pub petal_name: String,
    pub event_name: String,
    pub is_special: bool,
    pub payload: Types,
}
