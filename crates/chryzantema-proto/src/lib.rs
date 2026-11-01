mod communication;
mod event;
pub use communication::{receive_event, send_event};
pub use event::Event;
