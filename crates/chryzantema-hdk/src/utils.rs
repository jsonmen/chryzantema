use crate::client::Client;
use chryzantema_error::ClientError;
use chryzantema_types::Types;
use serde::{Serialize, de::DeserializeOwned};

pub fn to_value_payload<T: Serialize>(value: &T) -> Result<Types, ClientError> {
    let json = serde_json::to_value(value).map_err(ClientError::payload_de)?;
    Ok(Types::Value(json))
}

pub fn decode_json_value<T: DeserializeOwned>(
    types_val: Types,
    expected_desc: &str,
) -> Result<T, ClientError> {
    match types_val {
        Types::Value(json) => serde_json::from_value::<T>(json).map_err(ClientError::payload_de),
        other => Err(ClientError::incorrect_dt(
            expected_desc,
            &format!("{other:?}"),
        )),
    }
}

pub async fn call_petal_expect_success(
    client: &Client,
    petal_name: &str,
    event_name: &str,
    payload: Types,
) -> Result<(), ClientError> {
    let event_id = client.send_event(petal_name, event_name, payload).await?;
    let response = client.receive_regular(event_id).await?;
    match response {
        Types::Success => Ok(()),
        other => Err(ClientError::incorrect_dt(
            "Types::Success",
            &format!("{other:?}"),
        )),
    }
}

pub async fn call_petal_expect_value<T: DeserializeOwned>(
    client: &Client,
    petal_name: &str,
    event_name: &str,
    payload: Types,
    expected_desc: &str,
) -> Result<T, ClientError> {
    let event_id = client.send_event(petal_name, event_name, payload).await?;
    let response = client.receive_regular(event_id).await?;
    decode_json_value::<T>(response, expected_desc)
}
