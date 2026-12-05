pub mod auth;
pub mod dynamo;
pub mod http;
pub mod protocol;
pub mod service;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    Invalid,
    Unauthorized,
    Conflict,
    TooLarge,
    Unavailable,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            match self {
                Self::Invalid => "invalid_request",
                Self::Unauthorized => "unauthorized",
                Self::Conflict => "conflict",
                Self::TooLarge => "payload_too_large",
                Self::Unavailable => "service_unavailable",
            }
        )
    }
}
impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
