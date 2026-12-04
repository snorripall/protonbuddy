use std::{fmt, io};

#[derive(Debug)]
pub enum StoreError {
    DataDirectoryUnavailable,
    InvalidPath,
    FutureSchema(i64),
    InvalidRecord,
    ForeignCapture,
    IdentityConflict,
    MissingRun,
    Import(super::super::ImportError),
    Io(io::ErrorKind),
    Sql(rusqlite::Error),
    Json(serde_json::Error),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DataDirectoryUnavailable => {
                f.write_str("An absolute user data directory is required.")
            }
            Self::InvalidPath => {
                f.write_str("Benchmark storage requires a normalized private path without links.")
            }
            Self::FutureSchema(version) => {
                write!(f, "Unsupported benchmark schema version {version}.")
            }
            Self::InvalidRecord => f.write_str("Invalid benchmark record."),
            Self::ForeignCapture => f.write_str("Capture and run ownership do not match."),
            Self::IdentityConflict => {
                f.write_str("An immutable benchmark identity is already in use.")
            }
            Self::MissingRun => f.write_str("The selected benchmark run is unavailable."),
            Self::Import(error) => error.fmt(f),
            Self::Io(kind) => write!(f, "Benchmark storage I/O failed: {kind:?}."),
            Self::Sql(_) => f.write_str("Benchmark database operation failed."),
            Self::Json(_) => f.write_str("Benchmark record encoding failed."),
        }
    }
}
impl std::error::Error for StoreError {}
impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.kind())
    }
}
impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sql(error)
    }
}
impl From<serde_json::Error> for StoreError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}
impl From<super::super::ImportError> for StoreError {
    fn from(error: super::super::ImportError) -> Self {
        Self::Import(error)
    }
}
