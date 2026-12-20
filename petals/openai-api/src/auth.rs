use chryzantema_error::InferenceError;
use keyring::Entry;
use std::env;

pub const OPENAI_API_KEY_ENV: &str = "OPENAI_API_KEY";
pub const KEYRING_SERVICE: &str = "chryzantema-openai-api";
pub const KEYRING_ACCOUNT: &str = "openai_api_key";

pub fn resolve_openai_api_key() -> Result<String, InferenceError> {
    if let Ok(key) = env::var(OPENAI_API_KEY_ENV) {
        let trimmed = key.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }

    let entry = Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
        .map_err(|e| InferenceError::custom(format!("Keyring entry error: {e}")))?;

    match entry.get_password() {
        Ok(secret) if !secret.trim().is_empty() => Ok(secret.trim().to_string()),
        Ok(_) => Err(InferenceError::custom("Keyring returned an empty API key")),
        Err(err) => Err(InferenceError::custom(format!(
            "No OpenAI API key in {OPENAI_API_KEY_ENV} or OS keyring: {err}"
        ))),
    }
}

pub fn save_openai_api_key(api_key: &str) -> Result<(), InferenceError> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        return Err(InferenceError::custom("API key cannot be empty"));
    }
    let entry = Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
        .map_err(|e| InferenceError::custom(format!("Keyring entry error: {e}")))?;
    entry
        .set_password(trimmed)
        .map_err(|e| InferenceError::custom(format!("Failed to write API key to keyring: {e}")))
}
