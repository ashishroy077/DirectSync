use std::path::PathBuf;
use thiserror::Error;

/// Domain errors produced by the DirectSync core backup engine.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("I/O error at {path:?}: {source}")]
    Io {
        path: Option<PathBuf>,
        #[source]
        source: std::io::Error,
    },

    #[error("device connection error: {0}")]
    Device(String),

    #[error("device locked or untrusted: {0}")]
    DeviceLockedOrUntrusted(String),

    #[error("usbmuxd unavailable: {0}")]
    UsbmuxdUnavailable(String),

    #[error("transfer interrupted for {remote_path}: expected {expected_bytes} bytes, got {actual_bytes}")]
    TransferSizeMismatch {
        remote_path: String,
        expected_bytes: u64,
        actual_bytes: u64,
    },

    #[error("simulated disconnect triggered at {0}")]
    SimulatedDisconnect(String),

    #[error("sync cancelled by user")]
    Cancelled,

    #[error("sync paused by user")]
    Paused,

    #[error("invalid configuration: {0}")]
    Config(String),
}

impl From<std::io::Error> for CoreError {
    fn from(source: std::io::Error) -> Self {
        Self::Io { path: None, source }
    }
}

pub type CoreResult<T> = Result<T, CoreError>;
