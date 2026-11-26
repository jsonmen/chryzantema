mod special_event;
mod special_event_manager;
mod special_functions;
mod stream_manager;

pub use special_event::{ApprovalEvent, SpecialEvent, StreamEvent};
pub use special_event_manager::SpecialEventManager;
pub use special_functions::{request_approval, stream_init};
pub use stream_manager::{StreamAction, StreamBatch, StreamManager};

tokio::task_local! {
    pub static SPECIAL_EVENT_MANAGER: SpecialEventManager;
}
