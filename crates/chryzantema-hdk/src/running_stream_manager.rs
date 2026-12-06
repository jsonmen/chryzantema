use crate::error::ClientError;
use chryzantema_proto::Event;
use chryzantema_sem::{SpecialEventPayload, StreamAction};
use chryzantema_types::Types;
use std::collections::{HashMap, HashSet};
use tokio::sync::mpsc;

const CONCURRENT_STREAMS: usize = 5;
const STREAM_CHANNEL_SIZE: usize = 64;

pub struct RunningStreamManager {
    running_streams: HashSet<u64>,
    senders: HashMap<u64, mpsc::Sender<Types>>,
    receivers: HashMap<u64, mpsc::Receiver<Types>>,
}

impl Default for RunningStreamManager {
    fn default() -> Self {
        Self::new()
    }
}

impl RunningStreamManager {
    pub fn new() -> Self {
        Self {
            running_streams: HashSet::with_capacity(CONCURRENT_STREAMS),
            senders: HashMap::new(),
            receivers: HashMap::new(),
        }
    }

    pub fn create_stream(&mut self, stream_id: u64) -> Result<(), ClientError> {
        if self.running_streams.contains(&stream_id) {
            return Err(ClientError::StreamAlreadyExists(stream_id));
        }

        let (tx, rx) = mpsc::channel(STREAM_CHANNEL_SIZE);
        self.running_streams.insert(stream_id);
        self.senders.insert(stream_id, tx);
        self.receivers.insert(stream_id, rx);
        Ok(())
    }

    pub fn is_running_stream(&self, stream_id: u64) -> bool {
        self.running_streams.contains(&stream_id)
    }

    pub async fn dispatch(&mut self, stream_id: u64, event: Event) -> Result<(), ClientError> {
        if !self.running_streams.contains(&stream_id) {
            return Err(ClientError::StreamNotFound(stream_id));
        }

        let payload = match event.payload {
            Types::Value(value) => value,
            other => {
                return Err(ClientError::incorrect_dt(
                    "Types::Value(SpecialEventPayload::Stream)",
                    &format!("{other:?}"),
                ));
            }
        };

        let special_event_payload = serde_json::from_value::<SpecialEventPayload>(payload)
            .map_err(ClientError::payload_de)?;

        match special_event_payload {
            SpecialEventPayload::Stream {
                action,
                payload: stream_payload,
            } => match action {
                StreamAction::Start => {}
                StreamAction::Continue => {
                    let tx = self
                        .senders
                        .get(&stream_id)
                        .ok_or(ClientError::StreamSender(stream_id))?;

                    let item = stream_payload.ok_or(ClientError::EmptyStreamPayload(stream_id))?;
                    tx.send(item)
                        .await
                        .map_err(|unsent| ClientError::StreamSend(unsent.0))?;
                }
                StreamAction::End => {
                    self.senders.remove(&stream_id);
                    self.running_streams.remove(&stream_id);
                }
            },
            other => {
                return Err(ClientError::incorrect_dt(
                    "SpecialEventPayload::Stream",
                    &format!("{other:?}"),
                ));
            }
        }

        Ok(())
    }

    pub fn consume(&mut self, stream_id: u64) -> Result<mpsc::Receiver<Types>, ClientError> {
        self.receivers
            .remove(&stream_id)
            .ok_or(ClientError::StreamReceiver(stream_id))
    }
}
