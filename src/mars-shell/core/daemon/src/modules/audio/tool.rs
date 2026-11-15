use std::io;
use std::process::{ExitStatus, Stdio};
use std::time::Duration;

use thiserror::Error;
use tokio::process::Command;
use tokio::time;

use crate::mailbox::CmdError;

const TOOL_LIMIT: Duration = Duration::from_secs(3);

#[derive(Debug, Error)]
pub(super) enum ToolError {
    #[error("{program}: No such file or directory")]
    Missing { program: &'static str },
    #[error("{program} {verb}: {source}")]
    Spawn {
        program: &'static str,
        verb: String,
        source: io::Error,
    },
    #[error("{program} {verb} took longer than {} s", TOOL_LIMIT.as_secs())]
    Hung { program: &'static str, verb: String },
    #[error("{program} {verb} failed ({status})")]
    Failed {
        program: &'static str,
        verb: String,
        status: ExitStatus,
    },
}

impl From<ToolError> for CmdError {
    fn from(error: ToolError) -> CmdError {
        CmdError::new("failed", error.to_string())
    }
}

pub(super) async fn run(program: &'static str, args: &[String]) -> Result<(), ToolError> {
    let verb = args.first().cloned().unwrap_or_default();
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let status = match time::timeout(TOOL_LIMIT, command.status()).await {
        Err(_) => return Err(ToolError::Hung { program, verb }),
        Ok(Err(error)) if error.kind() == io::ErrorKind::NotFound => {
            return Err(ToolError::Missing { program });
        }
        Ok(Err(source)) => {
            return Err(ToolError::Spawn {
                program,
                verb,
                source,
            });
        }
        Ok(Ok(status)) => status,
    };
    if status.success() {
        Ok(())
    } else {
        Err(ToolError::Failed {
            program,
            verb,
            status,
        })
    }
}
