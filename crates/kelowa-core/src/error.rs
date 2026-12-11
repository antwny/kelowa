use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid configuration: {0}")]
    Config(String),
    #[error("command not available: {0}")]
    CommandMissing(String),
    #[error("command failed: {program} exited with {status}: {stderr}")]
    CommandFailed {
        program: String,
        status: String,
        stderr: String,
    },
    #[error("operation timed out after {0:?}")]
    Timeout(std::time::Duration),
    #[error("operation cancelled")]
    Cancelled,
    #[error("invalid package identifier: {0}")]
    InvalidId(String),
    #[error("unsafe path: {0}")]
    UnsafePath(String),
    #[error("network error: {0}")]
    Network(String),
    #[error("HTTP {status} from {url}")]
    Http { status: u16, url: String },
    #[error("verification failed: {0}")]
    Verification(String),
    #[error("not supported: {0}")]
    Unsupported(String),
    #[error("database error: {0}")]
    Database(String),
    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }

    /// A message that is safe and useful to show in the interface.
    pub fn user_message(&self) -> String {
        match self {
            Error::Io { path, source } => format!("{}: {source}", path.display()),
            Error::CommandMissing(p) => {
                if p == "pkexec" {
                    "Polkit (`pkexec`) is not available, so Kelowa cannot request administrator access. Install polkit for your distribution and retry.".into()
                } else {
                    format!("`{p}` is not installed on this system")
                }
            }
            Error::CommandFailed {
                program,
                status,
                stderr,
            } => {
                let detail = stderr.lines().last().unwrap_or("").trim();
                if detail.is_empty() {
                    format!("{program} failed ({status})")
                } else {
                    format!("{program} failed ({status}): {detail}")
                }
            }
            other => other.to_string(),
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
