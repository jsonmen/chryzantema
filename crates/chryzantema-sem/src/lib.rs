mod event;
mod manager;
mod ops;
mod stream_manager;

pub use event::{ApprovalEvent, SpecialEvent, SpecialEventKind, StreamEvent};
pub use manager::SpecialEventManager;
pub use ops::{request_approval, stream_init};
pub use stream_manager::{StreamAction, StreamBatch, StreamManager};

pub enum SpecialEventPayload {
    ApprovalEvent {
        message: String,
    },
    Stream {
        action: StreamAction,
        payload: chryzantema_types::Types,
    },
}

tokio::task_local! {
    pub static SPECIAL_EVENT_MANAGER: SpecialEventManager;
}
