mod event;
mod manager;
mod ops;
mod stream_manager;

pub use event::{
    ApprovalAction, ApprovalEvent, SpecialEvent, SpecialEventKind, SpecialEventPayload,
    StreamAction, StreamEvent,
};
pub use manager::SpecialEventManager;
pub use ops::{request_approval, stream_init};
pub use stream_manager::{StreamBatch, StreamManager};

tokio::task_local! {
    pub static SPECIAL_EVENT_MANAGER: SpecialEventManager;
}
