mod chryzantema_error;
mod communication_error;
mod event_error;
mod inference_error;
mod petal_error;

#[cfg(feature = "petal-error")]
pub use petal_error::{HostOperation, PetalError};

#[cfg(feature = "communication-error")]
pub use communication_error::CommunicationError;

#[cfg(feature = "inference-error")]
pub use inference_error::InferenceError;

#[cfg(feature = "chryzantema-error")]
pub use chryzantema_error::ChryzantemaError;

#[cfg(feature = "event-error")]
pub use event_error::EventError;
