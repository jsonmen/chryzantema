use chryzantema_error::ChryzantemaError;
use chryzantema_proto::Event;
use chryzantema_sem::{
    ApprovalAction, ApprovalEvent, SpecialEventPayload, StreamAction, StreamEvent,
};
use chryzantema_types::Types;
use dashmap::DashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

pub type PendingApprovals = Arc<DashMap<u64, oneshot::Sender<Types>>>;

async fn send_special_event(
    sender: &mpsc::Sender<Event>,
    event_id: u64,
    event_name: &str,
    special_payload: SpecialEventPayload,
) -> Result<(), ChryzantemaError> {
    let value = serde_json::to_value(&special_payload).map_err(|err| {
        ChryzantemaError::serialization(&special_payload, "chryzantema-core", event_name, err)
    })?;

    let out_event = Event {
        id: event_id,
        petal_name: "chryzantema-core".to_string(),
        event_name: event_name.to_string(),
        is_special: true,
        payload: Types::Value(value),
    };

    sender
        .send(out_event)
        .await
        .map_err(|err| ChryzantemaError::Custom(format!("Failed to send {event_name}: {err}")))?;

    Ok(())
}

pub async fn handle_approval(
    event_id: u64,
    action: ApprovalAction,
    event: Option<ApprovalEvent>,
    sender: mpsc::Sender<Event>,
    pending_approvals: PendingApprovals,
) -> Result<(), ChryzantemaError> {
    match action {
        ApprovalAction::Ask => {
            let approval_event = event.ok_or_else(|| {
                ChryzantemaError::Custom(
                    "ApprovalEvent is required when action is ApprovalAction::Ask".to_string(),
                )
            })?;

            pending_approvals.insert(event_id, approval_event.approval_tx);

            let special_payload = SpecialEventPayload::ApprovalEvent {
                action: ApprovalAction::Ask,
                message: Some(approval_event.message),
            };

            send_special_event(&sender, event_id, "approval_event", special_payload).await
        }
        ApprovalAction::Yes | ApprovalAction::No => {
            let Some((_, tx)) = pending_approvals.remove(&event_id) else {
                return Err(ChryzantemaError::Custom(format!(
                    "No pending approval found for event_id {event_id}"
                )));
            };

            let response = match action {
                ApprovalAction::Yes => Types::Success,
                ApprovalAction::No => Types::Error("Approval denied".to_string()),
                ApprovalAction::Ask => unreachable!(),
            };

            tx.send(response)
                .map_err(|_| ChryzantemaError::ResponseChannelClosed {
                    petal_name: "chryzantema-core".to_string(),
                    event_name: "approval_event".to_string(),
                })?;

            Ok(())
        }
    }
}

pub async fn handle_stream(
    event_id: u64,
    mut event: StreamEvent,
    sender: mpsc::Sender<Event>,
) -> Result<(), ChryzantemaError> {
    send_special_event(
        &sender,
        event_id,
        "stream_event",
        SpecialEventPayload::Stream {
            action: StreamAction::Start,
            payload: None,
        },
    )
    .await?;

    while let Some(stream_batch) = event.receiver.recv().await {
        let batch_value = serde_json::to_value(&stream_batch).map_err(|err| {
            ChryzantemaError::serialization(&stream_batch, "chryzantema-core", "stream_event", err)
        })?;

        send_special_event(
            &sender,
            event_id,
            "stream_event",
            SpecialEventPayload::Stream {
                action: StreamAction::Continue,
                payload: Some(Types::Value(batch_value)),
            },
        )
        .await?;
    }

    send_special_event(
        &sender,
        event_id,
        "stream_event",
        SpecialEventPayload::Stream {
            action: StreamAction::End,
            payload: None,
        },
    )
    .await?;

    Ok(())
}
