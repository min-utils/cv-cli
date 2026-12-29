use thiserror::Error;

#[derive(Debug, Error)]
pub enum CvError {
    #[error("{message}")]
    Cli { message: String, exit_code: i32 },

    #[error("Command failed (exit {exit_code}): {command}\n{stderr}")]
    CommandExecution {
        command: String,
        stderr: String,
        exit_code: i32,
    },

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

impl CvError {
    pub fn cli(message: impl Into<String>) -> Self {
        Self::Cli {
            message: message.into(),
            exit_code: 1,
        }
    }

    pub fn command(command: impl Into<String>, stderr: impl Into<String>, exit_code: i32) -> Self {
        Self::CommandExecution {
            command: command.into(),
            stderr: stderr.into(),
            exit_code,
        }
    }

    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Cli { exit_code, .. } => *exit_code,
            Self::CommandExecution { exit_code, .. } => *exit_code,
            Self::Io(_) => 1,
        }
    }
}
