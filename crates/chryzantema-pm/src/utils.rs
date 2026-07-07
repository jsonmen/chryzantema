use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub fn fetch_wasm_petals<P: AsRef<Path>>(dir: P) -> anyhow::Result<Vec<(String, PathBuf)>> {
    let mut wasm_details = Vec::new();

    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();

        if path.is_file() && path.extension().map_or(false, |ext| ext == "wasm") {
            // Extract file name stem without extension
            if let Some(file_stem) = path.file_stem().and_then(|s| s.to_str()) {
                let absolute_path = fs::canonicalize(&path)?;
                wasm_details.push((file_stem.to_string(), absolute_path));
            }
        }
    }

    Ok(wasm_details)
}
