use crate::response_router::ResponseRouter;
use crate::running_stream_manager::RunningStreamManager;
use chryzantema_config::{CORE_VERSION, ClientConfig};
use chryzantema_error::{ClientError, CommunicationError};
use chryzantema_proto::{Event, receive_event, send_event};
use chryzantema_sem::{ApprovalAction, SpecialEventPayload, StreamAction};
use chryzantema_types::Types;
use std::path::Path;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinHandle;
use tokio::time::timeout;

pub struct Client {
    pub name: String,
    next_id: Arc<AtomicU64>,
    router: Arc<ResponseRouter>,
    running_stream_manager: Arc<Mutex<RunningStreamManager>>,
    event_tx: Option<mpsc::Sender<Event>>,
    read_handle: Option<JoinHandle<Result<(), ClientError>>>,
    write_handle: Option<JoinHandle<Result<(), ClientError>>>,
    pub config: ClientConfig,
    petals: Vec<String>,
}
#[derive(Debug)]
pub enum ReceivedEvent {
    Regular(Types),
    Approval { id: u64, message: String },
    Stream(u64),
}
pub enum RegularOrApproval {
    Regular(Types),
    Approval(u64),
}
impl Client {
    pub fn new_with_config<P: AsRef<Path>>(
        name: &str,
        config_path: P,
    ) -> Result<Self, ClientError> {
        let config = ClientConfig::from_file(config_path, &name.to_uppercase())?;
        Self::new(name, config)
    }
    pub fn new(name: &str, config: ClientConfig) -> Result<Self, ClientError> {
        Ok(Self {
            name: name.to_string(),
            next_id: Arc::new(AtomicU64::new(1)),
            router: Arc::new(ResponseRouter::new(
                config.event_cache_size,
                config.event_ttl_sec,
            )),
            running_stream_manager: Arc::new(Mutex::new(RunningStreamManager::new(
                config.concurrent_streams,
                config.stream_channel_size,
            ))),
            event_tx: None,
            read_handle: None,
            write_handle: None,
            config,
            petals: Vec::new(),
        })
    }

    pub async fn connect<P: AsRef<Path>>(&mut self, socket_path: P) -> Result<(), ClientError> {
        if self.read_handle.is_some() || self.write_handle.is_some() || self.event_tx.is_some() {
            self.disconnect().await?;
        }

        let socket = UnixStream::connect(socket_path).await?;
        let (reader, writer) = socket.into_split();
        let (event_tx, event_rx) = mpsc::channel(self.config.event_channel_size);

        self.read_handle = Some(self.read_loop(
            Arc::clone(&self.router),
            Arc::clone(&self.running_stream_manager),
            reader,
        ));
        self.write_handle = Some(self.write_loop(event_rx, writer));
        self.event_tx = Some(event_tx);
        self.petals = self.get_petals().await?;

        Ok(())
    }

    pub async fn disconnect(&mut self) -> Result<(), ClientError> {
        self.router = Arc::new(ResponseRouter::new(
            self.config.event_cache_size,
            self.config.event_ttl_sec,
        ));
        self.running_stream_manager = Arc::new(Mutex::new(RunningStreamManager::new(
            self.config.concurrent_streams,
            self.config.stream_channel_size,
        )));

        // 1. Close the write channel first so write_loop can exit cleanly.
        self.event_tx = None;

        // 2. Abort and await background tasks so sockets/handles aren't left dangling.
        if let Some(handle) = self.write_handle.take() {
            handle.abort();
            let _ = handle.await;
        }

        if let Some(handle) = self.read_handle.take() {
            handle.abort();
            let _ = handle.await;
        }

        Ok(())
    }

    pub async fn reconnect<P: AsRef<Path>>(&mut self, socket_path: P) -> Result<(), ClientError> {
        self.disconnect().await?;
        self.connect(socket_path).await
    }
    fn read_loop(
        &self,
        router: Arc<ResponseRouter>,
        running_stream_manager: Arc<Mutex<RunningStreamManager>>,
        mut read_half: OwnedReadHalf,
    ) -> JoinHandle<Result<(), ClientError>> {
        tokio::spawn(async move {
            loop {
                let event = match receive_event(&mut read_half).await {
                    Ok(e) => e,
                    Err(CommunicationError::ReadSocket { source: io_err })
                        if io_err.kind() == std::io::ErrorKind::UnexpectedEof =>
                    {
                        tracing::debug!("Client closed connection cleanly (EOF).");
                        break Ok(());
                    }
                    Err(e) => {
                        let err: ClientError = e.into();
                        tracing::error!(error = %err, "Socket reader failed.");
                        return Err(err);
                    }
                };

                let is_running_stream = {
                    let manager = running_stream_manager.lock().await;
                    manager.is_running_stream(event.id)
                };

                if is_running_stream {
                    let stream_id = event.id;
                    let mut manager = running_stream_manager.lock().await;
                    if let Err(err) = manager.dispatch(stream_id, event).await {
                        tracing::error!(stream_id, error = %err, "Failed to dispatch stream event.");
                        return Err(err);
                    }
                } else {
                    router.send_event(event).await;
                }
            }
        })
    }
    fn write_loop(
        &self,
        mut event_rx: mpsc::Receiver<Event>,
        mut write_half: OwnedWriteHalf,
    ) -> JoinHandle<Result<(), ClientError>> {
        tokio::spawn(async move {
            while let Some(event) = event_rx.recv().await {
                if let Err(e) = send_event(&mut write_half, &event).await {
                    let err: ClientError = e.into();
                    tracing::error!(error = %err, "Socket writer failed.");
                    return Err(err);
                }
            }
            Ok(())
        })
    }
    pub async fn get_petals(&self) -> Result<Vec<String>, ClientError> {
        let event_id = self
            .send_event("chryzantema-pm", "list", Types::Trigger)
            .await?;
        let value = self.receive_regular(event_id).await?;
        if let Types::Value(payload) = value {
            serde_json::from_value(payload).map_err(|e| ClientError::payload_de(e))
        } else {
            Err(ClientError::incorrect_dt(
                "Types::Value(Vec<String>)",
                &format!("{:?}", value),
            ))
        }
    }
    pub async fn ensure_installed(&self, petal_names: Vec<String>) -> Result<(), ClientError> {
        for petal in petal_names {
            self.check_petal(petal).await?;
        }
        Ok(())
    }

    pub async fn check_petal(&self, petal_name: String) -> Result<(), ClientError> {
        if self.petals.iter().any(|name| name == &petal_name) {
            Ok(())
        } else {
            Err(ClientError::custom(&format!(
                "Petal '{petal_name}' is not installed"
            )))
        }
    }

    pub async fn ensure_core_version(&self, desired_version: String) -> Result<(), ClientError> {
        if desired_version != CORE_VERSION {
            return Err(ClientError::IncompatibleCoreVersion {
                current_version: CORE_VERSION.to_string(),
                desired_version,
            });
        }
        Ok(())
    }
    pub async fn send_event<T: Into<Types>>(
        &self,
        petal_name: &str,
        event_name: &str,
        payload: T,
    ) -> Result<u64, ClientError> {
        let tx = self.event_tx.as_ref().ok_or(ClientError::NotConnected)?;
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let event = Event {
            id,
            petal_name: petal_name.to_string(),
            event_name: event_name.to_string(),
            is_special: false,
            payload: payload.into(),
        };

        tx.send(event)
            .await
            .map_err(|unsent| ClientError::send_err(unsent.0))?;

        Ok(id)
    }
    pub async fn receive_event(&self, event_id: u64) -> Result<ReceivedEvent, ClientError> {
        let event = self.router.recv_event(event_id).await?;

        if !event.is_special {
            return Ok(ReceivedEvent::Regular(event.payload));
        }

        let payload = match event.payload {
            Types::Value(value) => value,
            other => {
                return Err(ClientError::incorrect_dt(
                    "Types::Value(SpecialEventPayload::Approval | SpecialEventPayload::Stream)",
                    &format!("{other:?}"),
                ));
            }
        };

        let special_event_payload = serde_json::from_value::<SpecialEventPayload>(payload)
            .map_err(ClientError::payload_de)?;

        match special_event_payload {
            SpecialEventPayload::Approval { action, message } => match action {
                ApprovalAction::Ask => {
                    let message = message.ok_or(ClientError::EmptyApprovalMessage(event.id))?;
                    Ok(ReceivedEvent::Approval {
                        id: event.id,
                        message,
                    })
                }
                other => Err(ClientError::UnexpectedApprovalAction {
                    event_id: event.id,
                    action: format!("{other:?}"),
                }),
            },
            SpecialEventPayload::Stream { action, .. } => match action {
                StreamAction::Start => {
                    {
                        let mut manager = self.running_stream_manager.lock().await;
                        manager.create_stream(event.id)?;
                    }
                    Ok(ReceivedEvent::Stream(event.id))
                }
                other => Err(ClientError::StreamNotStarted {
                    event_id: event.id,
                    action: format!("{other:?}"),
                }),
            },
        }
    }
    pub async fn send_and_receive_event<T: Into<Types>>(
        &self,
        petal_name: &str,
        event_name: &str,
        payload: T,
    ) -> Result<ReceivedEvent, ClientError> {
        let event_id = self.send_event(petal_name, event_name, payload).await?;
        self.receive_event(event_id).await
    }
    pub async fn approve(&self, approval_id: u64) -> Result<(), ClientError> {
        self.respond_approval(approval_id, true).await
    }

    pub async fn reject(&self, approval_id: u64) -> Result<(), ClientError> {
        self.respond_approval(approval_id, false).await
    }
    pub async fn respond_approval(
        &self,
        approval_id: u64,
        decision: bool,
    ) -> Result<(), ClientError> {
        let tx = self.event_tx.as_ref().ok_or(ClientError::NotConnected)?;
        let payload = if decision {
            SpecialEventPayload::Approval {
                action: ApprovalAction::Yes,
                message: None,
            }
        } else {
            SpecialEventPayload::Approval {
                action: ApprovalAction::No,
                message: None,
            }
        };
        let event = Event {
            id: approval_id,
            petal_name: String::from("chryzantema-core"),
            event_name: String::from("approval_event"),
            is_special: true,
            // Safe because variants are pre defined
            payload: Types::Value(serde_json::to_value(payload).unwrap()),
        };
        tx.send(event)
            .await
            .map_err(|unsent| ClientError::send_err(unsent.0))?;
        Ok(())
    }
    pub async fn respond_approval_with_message(
        &self,
        approval_id: u64,
        message: String,
        func: fn(String) -> bool,
    ) -> Result<(), ClientError> {
        let decision = func(message);
        self.respond_approval(approval_id, decision).await
    }
    pub async fn receive_regular(&self, event_id: u64) -> Result<Types, ClientError> {
        match self.receive_event(event_id).await? {
            ReceivedEvent::Regular(payload) => Ok(payload),
            other => Err(ClientError::incorrect_dt(
                "ReceivedEvent::Regular",
                &format!("{other:?}"),
            )),
        }
    }
    pub async fn receive_regular_or_approve(&self, event_id: u64) -> Result<Types, ClientError> {
        loop {
            match self.receive_event(event_id).await? {
                ReceivedEvent::Regular(payload) => return Ok(payload),
                ReceivedEvent::Approval { id, message: _ } => {
                    self.approve(id).await?;
                }
                other => {
                    return Err(ClientError::incorrect_dt(
                        "ReceivedEvent::Regular | ReceivedEvent::Approval",
                        &format!("{other:?}"),
                    ));
                }
            }
        }
    }
    pub async fn receive_regular_converting_stream(
        &self,
        event_id: u64,
    ) -> Result<RegularOrApproval, ClientError> {
        match self.receive_event(event_id).await? {
            ReceivedEvent::Regular(payload) => Ok(RegularOrApproval::Regular(payload)),
            ReceivedEvent::Approval { id, .. } => Ok(RegularOrApproval::Approval(id)),
            ReceivedEvent::Stream(stream_id) => {
                let payload = self.convert_stream_to_regular(stream_id).await?;
                Ok(RegularOrApproval::Regular(payload))
            }
        }
    }

    pub async fn collect_stream(
        &self,
        stream_id: u64,
    ) -> Result<mpsc::Receiver<Types>, ClientError> {
        let mut manager = self.running_stream_manager.lock().await;
        manager.consume(stream_id)
    }

    pub async fn collect_stream_vec(&self, stream_id: u64) -> Result<Vec<Types>, ClientError> {
        let mut rx = self.collect_stream(stream_id).await?;
        let mut items = Vec::new();
        while let Some(item) = rx.recv().await {
            items.push(item);
        }
        Ok(items)
    }

    pub async fn convert_stream_to_regular(&self, stream_id: u64) -> Result<Types, ClientError> {
        let items = self.collect_stream_vec(stream_id).await?;
        let json_value = serde_json::to_value(items).map_err(ClientError::payload_de)?;
        Ok(Types::Value(json_value))
    }

    pub async fn send_and_receive_timeout<T: Into<Types>>(
        &self,
        petal_name: &str,
        event_name: &str,
        payload: T,
        req_timeout: Duration,
    ) -> Result<ReceivedEvent, ClientError> {
        let event_id = self.send_event(petal_name, event_name, payload).await?;
        match timeout(req_timeout, self.receive_event(event_id)).await {
            Ok(res) => res,
            Err(_elapsed) => Err(ClientError::EventReceiveTimeout),
        }
    }
}
