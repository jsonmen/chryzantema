#[cfg(feature = "chryzantema-error")]
mod chryzantema_error;
#[cfg(feature = "client-error")]
mod client_error;
#[cfg(feature = "communication-error")]
mod communication_error;
#[cfg(feature = "event-error")]
mod event_error;
#[cfg(feature = "inference-error")]
mod inference_error;
#[cfg(feature = "petal-error")]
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

#[cfg(feature = "client-error")]
pub use client_error::ClientError;
