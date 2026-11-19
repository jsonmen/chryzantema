use crate::{InferenceError, PetalError};
#[derive(Debug)]
pub enum EventError {
    Inference(InferenceError),
    Petal(PetalError),
}

// Enable automatic conversion using `.into()` or the `?` operator
impl From<InferenceError> for EventError {
    fn from(err: InferenceError) -> Self {
        EventError::Inference(err)
    }
}

impl From<PetalError> for EventError {
    fn from(err: PetalError) -> Self {
        EventError::Petal(err)
    }
}
