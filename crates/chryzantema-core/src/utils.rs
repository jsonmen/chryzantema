use chryzantema_error::ChryzantemaError;
use chryzantema_proto::Event;
use chryzantema_sem::{SpecialEvent, SpecialEventKind, SpecialEventPayload};
use chryzantema_types::Types;

pub fn into_special_event(event: Event) -> Result<SpecialEvent, ChryzantemaError> {
    let Types::Value(value) = &event.payload else {
        return Err(ChryzantemaError::Custom(format!(
            "Expected Types::Value for special event {}, got {:?}",
            event.id, event.payload
        )));
    };

    let payload: SpecialEventPayload = serde_json::from_value(value.clone()).map_err(|err| {
        ChryzantemaError::deserialization(
            &value.to_string(),
            &event.petal_name,
            &event.event_name,
            err,
        )
    })?;

    let SpecialEventPayload::ApprovalEvent { action, .. } = payload else {
        return Err(ChryzantemaError::Custom(
            "Core shouldn't receive from socket any other special tvent than ApprovalEvent"
                .to_string(),
        ));
    };

    Ok(SpecialEvent {
        event_id: event.id,
        kind: SpecialEventKind::Approval(action, None),
    })
}
