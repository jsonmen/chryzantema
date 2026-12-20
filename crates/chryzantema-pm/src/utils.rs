use chryzantema_error::{ChryzantemaError, PetalError};
use std::fs;
use std::path::{Path, PathBuf};

const PM_PETAL_NAME: &str = "chryzantema-pm";

fn pm_util_error(context: impl Into<String>, source: std::io::Error) -> ChryzantemaError {
    ChryzantemaError::Petal {
        petal_name: PM_PETAL_NAME.to_string(),
        event_name: "fetch_wasm_petals".to_string(),
        source: PetalError::Custom(format!("{}: {source}", context.into())),
    }
}

pub fn fetch_wasm_petals<P: AsRef<Path>>(
    dir: P,
) -> Result<Vec<(String, PathBuf)>, ChryzantemaError> {
    let mut wasm_details = Vec::new();

    for entry in
        fs::read_dir(dir).map_err(|e| pm_util_error("Failed to read wasm petals directory", e))?
    {
        let entry = entry.map_err(|e| pm_util_error("Failed to read directory entry", e))?;
        let path = entry.path();

        if path.is_file() && path.extension().is_some_and(|ext| ext == "wasm") {
            // Extract file name stem without extension
            if let Some(file_stem) = path.file_stem().and_then(|s| s.to_str()) {
                let absolute_path = fs::canonicalize(&path).map_err(|e| {
                    pm_util_error(format!("Failed to canonicalize {}", path.display()), e)
                })?;
                wasm_details.push((file_stem.to_string(), absolute_path));
            }
        }
    }

    Ok(wasm_details)
}
