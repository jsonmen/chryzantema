mod communication;
mod event;
mod petal_metadata;
#[cfg(test)]
mod tests;
pub use communication::{receive_event, send_event};
pub use event::Event;
pub use petal_metadata::{EventDescription, PetalMetadata, PropertyDescription};
