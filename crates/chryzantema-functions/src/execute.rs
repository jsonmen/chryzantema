use chryzantema_error::{HostOperation, PetalError};
use std::path::Path;
use tokio::fs;
use tokio::process::Command;

// ============================================================================
// Bash Execution
// ============================================================================

#[derive(Debug, Clone)]
pub struct CommandOutputData {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Executes a bash script/command inside an optional canonicalized `working_dir`.
pub async fn execute_bash(
    command: &str,
    working_dir: Option<&Path>,
) -> Result<CommandOutputData, PetalError> {
    if command.trim().is_empty() {
        return Err(PetalError::Custom("Command cannot be empty".to_string()));
    }

    let mut cmd = Command::new("bash");
    cmd.arg("-c").arg(command);

    if let Some(dir) = working_dir {
        let safe_dir = fs::canonicalize(dir)
            .await
            .map_err(|e| PetalError::HostFunction {
                operation: HostOperation::Read {
                    path: dir.to_string_lossy().to_string(),
                    source: Some(e),
                },
                message: "Failed to canonicalize working directory".to_string(),
            })?;
        cmd.current_dir(safe_dir);
    }

    let output = cmd
        .output()
        .await
        .map_err(|e| PetalError::Custom(format!("Failed to execute bash command: {}", e)))?;

    Ok(CommandOutputData {
        exit_code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}
