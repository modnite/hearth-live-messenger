//! Errors. [`ApiError`] is the server saying no (the C# `HearthException`); [`Error`] wraps it together with
//! transport, encryption and backup failures.

use crate::backup::BackupError;
use crate::models::ErrorBody;

/// The server answered with a non-success status. `message` is the best sentence to show a person.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    pub status: u16,
    pub message: String,
    pub body: Option<ErrorBody>,
    pub retry_after_seconds: Option<i64>,
}

impl ApiError {
    pub fn new(message: impl Into<String>, status: u16, body: Option<ErrorBody>, retry_after_seconds: Option<i64>) -> Self {
        ApiError { status, message: message.into(), body, retry_after_seconds }
    }

    /// Builds the error from a status code and the raw response text (JSON or not).
    pub fn from_body(status: u16, text: &str) -> Self {
        Self::from_response(status, text, None, None)
    }

    pub(crate) fn from_response(status: u16, text: &str, reason: Option<&str>, retry_after: Option<i64>) -> Self {
        let body: Option<ErrorBody> = if text.trim().is_empty() {
            None
        } else {
            match serde_json::from_str::<serde_json::Value>(text) {
                Ok(v @ serde_json::Value::Object(_)) => serde_json::from_value(v).ok(),
                _ => None,
            }
        };
        let mut message = body.as_ref().and_then(|b| b.best_message()).map(str::to_string).unwrap_or_default();
        if message.trim().is_empty() {
            message = text.to_string();
        }
        if message.trim().is_empty() {
            message = reason.unwrap_or("").to_string();
        }
        ApiError::new(message, status, body, retry_after)
    }

    /// The server wants a two-step code: ask for it and sign in again with `code`.
    pub fn needs_two_factor(&self) -> bool {
        self.body.as_ref().and_then(|b| b.needs2fa) == Some(true)
    }
    /// Non-writable cluster node: retry against [`serving_url`](Self::serving_url) after `retry_after_seconds`.
    pub fn is_standby(&self) -> bool {
        self.status == 503 && self.body.as_ref().and_then(|b| b.error.as_deref()) == Some("standby")
    }
    pub fn serving_url(&self) -> Option<&str> {
        self.body.as_ref()?.serving.as_deref()
    }
    pub fn main_url(&self) -> Option<&str> {
        self.body.as_ref()?.main.as_deref()
    }
    pub fn is_rate_limited(&self) -> bool {
        self.status == 429
    }
    pub fn is_unauthorized(&self) -> bool {
        self.status == 401
    }
    pub fn is_not_found(&self) -> bool {
        self.status == 404
    }
    pub fn is_conflict(&self) -> bool {
        self.status == 409
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ApiError {}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The server refused the request.
    #[error("{0}")]
    Api(#[from] ApiError),
    /// Could not reach the server, or the connection broke.
    #[error("connection problem: {0}")]
    Http(#[from] reqwest::Error),
    #[error("unexpected answer from the server: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Backup(#[from] BackupError),
    /// Encryption failed: a damaged key, a message that does not open, or no key yet.
    #[error("{0}")]
    Crypto(String),
    /// The call does not make sense right now (for example the realtime channel is not open).
    #[error("{0}")]
    InvalidOperation(String),
    #[error("{0}")]
    InvalidArgument(String),
    #[error("{0}")]
    Timeout(String),
    #[error("cancelled")]
    Cancelled,
    /// The system's key store could not be reached. What is sealed with its key is still good: try again later.
    #[error("The system's key store did not answer ({0}). Unlock it and try again.")]
    KeyStore(String),
    /// The server no longer accepts this session.
    #[error("the server ended this session")]
    SignedOut,
    #[error("realtime channel: {0}")]
    WebSocket(String),
}

impl Error {
    /// The server's refusal, when that is what this is.
    pub fn api(&self) -> Option<&ApiError> {
        match self {
            Error::Api(e) => Some(e),
            _ => None,
        }
    }
    pub fn is_unauthorized(&self) -> bool {
        self.api().map(ApiError::is_unauthorized).unwrap_or(false)
    }
    pub fn is_not_found(&self) -> bool {
        matches!(self, Error::Api(e) if e.is_not_found())
    }
    pub fn needs_two_factor(&self) -> bool {
        self.api().map(ApiError::needs_two_factor).unwrap_or(false)
    }
    pub fn is_rate_limited(&self) -> bool {
        self.api().map(ApiError::is_rate_limited).unwrap_or(false)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_factor_challenge_is_recognised() {
        let ex = ApiError::from_body(401, r#"{"error":"two-step code needed","needs2fa":true}"#);
        assert_eq!(ex.status, 401);
        assert_eq!(ex.message, "two-step code needed");
        assert!(ex.needs_two_factor());
        assert!(ex.is_unauthorized());
        assert!(!ex.is_rate_limited());
    }

    #[test]
    fn ordinary_unauthorized_is_not_a_two_factor_challenge() {
        let ex = ApiError::from_body(401, r#"{"error":"wrong username or password"}"#);
        assert_eq!(ex.message, "wrong username or password");
        assert!(!ex.needs_two_factor());
    }

    #[test]
    fn standby_is_a_handoff_not_a_failure() {
        let body: ErrorBody = serde_json::from_str(r#"{"error":"standby","moving":true,"main":null,"serving":"https://c2.example"}"#).unwrap();
        let ex = ApiError::new("standby", 503, Some(body.clone()), Some(5));
        assert!(ex.is_standby());
        assert_eq!(ex.retry_after_seconds, Some(5));
        assert_eq!(ex.serving_url(), Some("https://c2.example"));
        assert!(ex.main_url().is_none());
        assert_eq!(body.moving, Some(true));
    }

    #[test]
    fn non_json_error_body_keeps_raw_text() {
        let ex = ApiError::from_body(502, "<html>bad gateway</html>");
        assert_eq!(ex.message, "<html>bad gateway</html>");
        assert!(ex.body.is_none());
        assert!(!ex.needs_two_factor());
    }

    #[test]
    fn fastify_default_shape_prefers_its_detail_message() {
        let ex = ApiError::from_body(400, r#"{"statusCode":400,"error":"Bad Request","message":"body must be object"}"#);
        let body = ex.body.as_ref().unwrap();
        assert_eq!(body.error.as_deref(), Some("Bad Request"));
        assert_eq!(body.status_code, Some(400));
        assert_eq!(ex.message, "body must be object");
    }

    #[test]
    fn hearth_error_sentence_wins_when_there_is_no_detail() {
        let ex = ApiError::from_body(403, r#"{"error":"this person is not receiving your messages"}"#);
        assert_eq!(ex.message, "this person is not receiving your messages");
    }

    #[test]
    fn rate_limit_carries_retry_after() {
        let body: ErrorBody = serde_json::from_str(r#"{"error":"too many tries, wait a bit"}"#).unwrap();
        let ex = ApiError::new("too many tries, wait a bit", 429, Some(body), Some(42));
        assert!(ex.is_rate_limited());
        assert_eq!(ex.retry_after_seconds, Some(42));
    }

    #[test]
    fn reused_password_flag_is_readable() {
        let body: ErrorBody = serde_json::from_str(r#"{"error":"you have used that password before","reused":true}"#).unwrap();
        assert_eq!(body.reused, Some(true));
    }
}
