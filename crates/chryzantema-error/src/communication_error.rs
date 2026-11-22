use thiserror::Error;

#[derive(Error, Debug)]
pub enum CommunicationError {
    #[error("Event serializaiton to JSON resulted in error; Error: {source}; Input: {input};")]
    SendSerialization {
        input: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("Event deserialization from JSON resulted in error; Error: {source}; Input: {input};")]
    ReceiveDeserialization {
        input: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("Reading socket while receiving event resulted in error; Error: {source};")]
    ReadSocket {
        #[source]
        source: std::io::Error,
    },
    #[error(
        "Writing to socket while sending event resulted in error; Error: {source}; Input: {input};"
    )]
    WriteSocket {
        input: String,
        #[source]
        source: std::io::Error,
    },
}

impl CommunicationError {
    pub fn event_json_de(input: &[u8], source: serde_json::Error) -> Self {
        Self::SendSerialization {
            input: (*String::from_utf8_lossy(input)).to_string(),
            source,
        }
    }

    pub fn event_json_ser<T: std::fmt::Debug>(event: &T, source: serde_json::Error) -> Self {
        Self::ReceiveDeserialization {
            input: format!("{event:?}"),
            source,
        }
    }
    pub fn r_sock(source: std::io::Error) -> Self {
        Self::ReadSocket { source }
    }
    pub fn w_sock(input: &str, source: std::io::Error) -> Self {
        Self::WriteSocket {
            input: input.to_string(),
            source,
        }
    }
}
