use std::error::Error as StdError;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum PetalError {
    #[error(
        "Object serializaiton to json failed ({source}):\n--- Object ---\n{input}\n---------------"
    )]
    Serialization {
        input: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("JSON deserialization failed ({source}):\n--- Payload ---\n{input}\n---------------")]
    Deserialization {
        input: String,
        #[source]
        source: serde_json::Error,
    },

    #[error(
        "Failed to deserialize payload from Value ({source}):\n--- Payload ---\n{input}\n---------------"
    )]
    PayloadDeserialization {
        input: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("Host function failed [{operation}]: {message}")]
    HostFunction {
        operation: HostOperation,
        message: String,
    },

    #[error("Incorrect datatype for payload: supposed to get {should_receive:?}, got {received:?}")]
    IncorrectPayloadDataType {
        should_receive: String,
        received: String,
    },

    #[error("Storage I/O or file operation failed: {0}")]
    IO(#[from] std::io::Error),

    #[error("{0}")]
    Custom(String),
}

impl PetalError {
    pub fn json_de(input: &str, err: serde_json::Error) -> Self {
        Self::Deserialization {
            input: input.to_string(),
            source: err,
        }
    }

    pub fn json_ser<T: std::fmt::Debug>(value: &T, err: serde_json::Error) -> Self {
        Self::Serialization {
            input: format!("{value:?}"),
            source: err,
        }
    }

    pub fn payload_de(input: &serde_json::Value, err: serde_json::Error) -> Self {
        Self::PayloadDeserialization {
            input: format!("{}", input),
            source: err,
        }
    }
    pub fn incorrect_dt<T: ToString>(should_receive: T, received: T) -> Self {
        Self::IncorrectPayloadDataType {
            should_receive: should_receive.to_string(),
            received: received.to_string(),
        }
    }
    pub fn custom<T: ToString>(error_message: T) -> Self {
        Self::Custom(error_message.to_string())
    }
}

#[derive(Debug, Clone, Copy)]
pub enum SerializationAction {
    Serialize,
    Deserialize,
}

impl std::fmt::Display for SerializationAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Serialize => write!(f, "serialization"),
            Self::Deserialize => write!(f, "deserialization"),
        }
    }
}

#[derive(Debug)]
pub enum HostOperation {
    Http {
        method: String,
        url: String,
        source: Option<reqwest::Error>,
    },
    Read {
        path: String,
        source: Option<std::io::Error>,
    },
    Write {
        path: String,
        source: Option<std::io::Error>,
    },
    Execute {
        command: String,
        source: Option<std::io::Error>,
    },
    Delete {
        path: String,
        source: Option<std::io::Error>,
    },
    Custom {
        name: String,
        source: Option<Box<dyn StdError + Send + Sync>>,
    },
}

impl std::fmt::Display for HostOperation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http {
                method,
                url,
                source,
            } => {
                write!(f, "HTTP {} {} (source: {:?})", method, url, source)
            }
            Self::Read { path, source } => {
                write!(f, "Read file '{}' (source: {:?})", path, source)
            }
            Self::Write { path, source } => {
                write!(f, "Write file '{}' (source: {:?})", path, source)
            }
            Self::Execute { command, source } => {
                write!(f, "Execute command '{}' (source: {:?})", command, source)
            }
            Self::Delete { path, source } => {
                write!(f, "Delete resource '{}' (source: {:?})", path, source)
            }
            Self::Custom { name, source } => {
                write!(f, "Custom operation '{}' (source: {:?})", name, source)
            }
        }
    }
}
