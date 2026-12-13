// VersionLoom by TheETR (https://github.com/TheETR/VersionLoom). MIT License, see LICENSE.

use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// A mistake in versionloom.toml or in a template. Exit code 2.
    Config(String),
    Http { url: String, status: Option<u16>, message: String },
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn status(&self) -> Option<u16> {
        match self {
            Error::Http { status, .. } => *status,
            _ => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Config(m) | Error::Other(m) => f.write_str(m),
            Error::Http { url, status, message } => match status {
                Some(code) => write!(f, "{url}: {code} {message}"),
                None => write!(f, "{url}: {message}"),
            },
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Other(e.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Other(format!("JSON: {e}"))
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        Error::Other(format!("jar: {e}"))
    }
}

#[macro_export]
macro_rules! fail {
    ($($t:tt)*) => { $crate::Error::Other(format!($($t)*)) };
}

#[macro_export]
macro_rules! config_error {
    ($($t:tt)*) => { $crate::Error::Config(format!($($t)*)) };
}
