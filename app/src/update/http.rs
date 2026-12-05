use std::fmt;
use std::io::{self, Read};

/// Failures from update discovery, download, verify, or apply.
#[derive(Debug)]
pub enum UpdateError {
    Network(String),
    HttpStatus(u16),
    Parse(String),
    Integrity(String),
    UnsafePath(String),
    Io(io::Error),
    NotApplicable(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(msg) => write!(f, "update network error: {msg}"),
            Self::HttpStatus(code) => write!(f, "update HTTP status {code}"),
            Self::Parse(msg) => write!(f, "update parse error: {msg}"),
            Self::Integrity(msg) => write!(f, "update integrity error: {msg}"),
            Self::UnsafePath(msg) => write!(f, "update unsafe path: {msg}"),
            Self::Io(err) => write!(f, "update I/O error: {err}"),
            Self::NotApplicable(msg) => write!(f, "update not applicable: {msg}"),
        }
    }
}

impl std::error::Error for UpdateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for UpdateError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

/// Injectable HTTP for update checks and downloads (no live network in unit tests).
pub trait UpdateHttp {
    /// GET a URL and return the response body as UTF-8 text.
    fn get_text(&self, url: &str, accept: &str) -> Result<String, UpdateError>;

    /// GET a URL and return a streaming body reader (for large AppImage assets).
    fn get_binary(&self, url: &str) -> Result<Box<dyn Read + Send>, UpdateError>;
}

/// Production transport using `attohttpc` with GitHub-friendly headers.
#[cfg(any(
    feature = "gpui-app",
    feature = "telemetry",
    feature = "upscaler-downloads"
))]
pub struct AttohttpcUpdateHttp;

#[cfg(any(
    feature = "gpui-app",
    feature = "telemetry",
    feature = "upscaler-downloads"
))]
impl AttohttpcUpdateHttp {
    const CONNECT_TIMEOUT_SECS: u64 = 15;
    const READ_TIMEOUT_SECS: u64 = 60;
    const TOTAL_TIMEOUT_SECS: u64 = 600;

    fn user_agent() -> String {
        format!("protonbuddy/{}", env!("CARGO_PKG_VERSION"))
    }

    fn get(url: &str, accept: &str) -> Result<attohttpc::Response, UpdateError> {
        crate::update::download::assert_allowed_url(url, false)?;
        let response = attohttpc::get(url)
            .header("Accept", accept)
            .header("User-Agent", Self::user_agent())
            .connect_timeout(std::time::Duration::from_secs(Self::CONNECT_TIMEOUT_SECS))
            .read_timeout(std::time::Duration::from_secs(Self::READ_TIMEOUT_SECS))
            .timeout(std::time::Duration::from_secs(Self::TOTAL_TIMEOUT_SECS))
            .send()
            .map_err(|err| UpdateError::Network(err.to_string()))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(UpdateError::HttpStatus(status));
        }
        Ok(response)
    }
}

#[cfg(any(
    feature = "gpui-app",
    feature = "telemetry",
    feature = "upscaler-downloads"
))]
impl UpdateHttp for AttohttpcUpdateHttp {
    fn get_text(&self, url: &str, accept: &str) -> Result<String, UpdateError> {
        let response = Self::get(url, accept)?;
        response
            .text()
            .map_err(|err| UpdateError::Network(err.to_string()))
    }

    fn get_binary(&self, url: &str) -> Result<Box<dyn Read + Send>, UpdateError> {
        let response = Self::get(url, "application/octet-stream")?;
        Ok(Box::new(response))
    }
}
