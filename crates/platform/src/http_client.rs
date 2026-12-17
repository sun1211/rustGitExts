//! `HttpClient` (ARCHITECTURE 7.4): one blocking request with a body size cap and a timeout.
//!
//! `$SRC` has only the interface (`packages/core/src/interfaces/platform.ts`: method, url, headers, body in; status,
//! headers, body out) and no implementation, so the behaviour here comes from the plan: a size cap and a timeout, and a
//! non-2xx status is an answer, not an error (like `fetch`). Used for update checks and avatars; credentials are never put
//! in the URL by this layer and nothing about a request is logged.

use std::io;
use std::time::Duration;

use gx_contracts::CancelToken;

/// HTTP method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    /// GET.
    Get,
    /// POST.
    Post,
    /// PUT.
    Put,
    /// PATCH.
    Patch,
    /// DELETE.
    Delete,
}

/// One request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    /// Method.
    pub method: HttpMethod,
    /// Absolute `http://` or `https://` URL.
    pub url: String,
    /// Extra headers, in order.
    pub headers: Vec<(String, String)>,
    /// Request body (empty for none).
    pub body: Vec<u8>,
}

impl HttpRequest {
    /// A GET with no headers.
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: HttpMethod::Get,
            url: url.into(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }
}

/// An answer, whatever its status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// Status code.
    pub status: u16,
    /// Response headers with lower-case names.
    pub headers: Vec<(String, String)>,
    /// Body, at most `max_body_bytes` long.
    pub body: Vec<u8>,
}

/// Why a request produced no answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HttpError {
    /// The URL is not an absolute http(s) URL.
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
    /// The time limit passed.
    #[error("request timed out")]
    Timeout,
    /// The body is larger than the cap.
    #[error("response body larger than {0} bytes")]
    TooLarge(u64),
    /// The cancel token was set.
    #[error("request cancelled")]
    Cancelled,
    /// Connection, TLS or protocol failure.
    #[error("request failed: {0}")]
    Failed(String),
}

/// Limits of one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpLimits {
    /// The whole request, connect to last byte.
    pub timeout: Duration,
    /// The most response-body bytes accepted.
    pub max_body_bytes: u64,
}

impl Default for HttpLimits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(15),
            max_body_bytes: 10 * 1024 * 1024,
        }
    }
}

/// Sends HTTP requests.
pub trait HttpClient: Send + Sync {
    /// Sends the request; blocks until the answer, the limits or the cancel token ends it.
    fn request(
        &self,
        request: &HttpRequest,
        limits: &HttpLimits,
        cancel: &CancelToken,
    ) -> Result<HttpResponse, HttpError>;
}

/// The production client over `ureq`.
#[derive(Debug, Default, Clone, Copy)]
pub struct UreqHttpClient;

/// Maps a transport error to ours.
fn map_error(error: ureq::Error, limit: u64) -> HttpError {
    match error {
        ureq::Error::Timeout(_) => HttpError::Timeout,
        ureq::Error::BodyExceedsLimit(_) => HttpError::TooLarge(limit),
        // A timeout while reading the body arrives as an I/O error of kind TimedOut.
        ureq::Error::Io(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => {
            HttpError::Timeout
        }
        ureq::Error::BadUri(text) => HttpError::InvalidUrl(text),
        other => HttpError::Failed(other.to_string()),
    }
}

impl HttpClient for UreqHttpClient {
    fn request(
        &self,
        request: &HttpRequest,
        limits: &HttpLimits,
        cancel: &CancelToken,
    ) -> Result<HttpResponse, HttpError> {
        // 1. Only http(s): no `file:`, `ftp:` or scheme-less strings reach the network layer.
        let lower = request.url.to_ascii_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://")) {
            return Err(HttpError::InvalidUrl(request.url.clone()));
        }
        if cancel.is_cancelled() {
            return Err(HttpError::Cancelled);
        }
        // 2. A non-2xx status is an answer (`fetch` semantics), so `http_status_as_error` is off; one global timeout.
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(limits.timeout))
            .build()
            .into();
        // 3. Build the request with the chosen method, headers and body.
        let mut builder = ureq::http::Request::builder().uri(request.url.as_str());
        builder = builder.method(match request.method {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
        });
        for (name, value) in &request.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        let prepared = builder
            .body(request.body.clone())
            .map_err(|e| HttpError::InvalidUrl(e.to_string()))?;
        let response = agent
            .run(prepared)
            .map_err(|e| map_error(e, limits.max_body_bytes))?;
        // 4. Cancelled while waiting: drop the answer.
        if cancel.is_cancelled() {
            return Err(HttpError::Cancelled);
        }
        let status = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_owned(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect();
        // 5. The body, never more than the cap (a larger one is an error, not a silently cut answer).
        let body = response
            .into_body()
            .with_config()
            .limit(limits.max_body_bytes)
            .read_to_vec()
            .map_err(|e| map_error(e, limits.max_body_bytes))?;
        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}
