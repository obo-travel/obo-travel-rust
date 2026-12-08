//! Errors of a call, and the codes they carry.
//!
//! Nothing in this crate calls again by itself. When an error is retryable,
//! deciding whether and when to call again is yours, and `retry_after()`
//! carries the server's hint when it sent one.
//!
//! No error text contains the personal key: network failures get a fixed
//! text with the kind of failure (timeout, connect, request) and keep no
//! underlying error, and a server error code, message, suggested action,
//! detail or correlation id that repeats the key shows `[hidden]` in its
//! place.

use std::fmt;
use std::time::Duration;

use serde_json::{Map, Value};

/// The error codes of the server and of this crate.
pub mod codes {
    // Tool errors the server documents. Not retryable:
    /// An argument is missing or not valid.
    pub const INVALID_INPUT: &str = "INVALID_INPUT";
    /// The dates are not valid (format, order, past, more than 30 nights).
    pub const INVALID_DATES: &str = "INVALID_DATES";
    /// The occupancy is not valid.
    pub const INVALID_OCCUPANCY: &str = "INVALID_OCCUPANCY";
    /// No place matches the destination.
    pub const DESTINATION_NOT_FOUND: &str = "DESTINATION_NOT_FOUND";
    /// Several places match the destination; pick one by its id.
    pub const DESTINATION_AMBIGUOUS: &str = "DESTINATION_AMBIGUOUS";
    /// No hotel has this id.
    pub const HOTEL_NOT_FOUND: &str = "HOTEL_NOT_FOUND";
    /// The currency is not supported.
    pub const UNSUPPORTED_CURRENCY: &str = "UNSUPPORTED_CURRENCY";

    // Retryable:
    /// Nothing is available for this stay now.
    pub const NO_AVAILABILITY: &str = "NO_AVAILABILITY";
    /// A live price search took too long.
    pub const UPSTREAM_TIMEOUT: &str = "UPSTREAM_TIMEOUT";
    /// A live price search failed.
    pub const UPSTREAM_ERROR: &str = "UPSTREAM_ERROR";
    /// A limit was reached; see `retry_after()`.
    pub const RATE_LIMITED: &str = "RATE_LIMITED";
    /// The offer id expired (after about 30 minutes): fetch the offers again.
    pub const OFFER_EXPIRED: &str = "OFFER_EXPIRED";
    /// The price changed since the search.
    pub const PRICE_CHANGED: &str = "PRICE_CHANGED";
    /// The call needed more work than one call may do.
    pub const TOOL_BUDGET_EXCEEDED: &str = "TOOL_BUDGET_EXCEEDED";
    /// The server failed.
    pub const INTERNAL: &str = "INTERNAL";
    /// The offer is no longer available: fetch the offers again.
    pub const OFFER_NOT_AVAILABLE: &str = "OFFER_NOT_AVAILABLE";

    /// A tool error that carried no code at all.
    pub const UNKNOWN_ERROR: &str = "UNKNOWN_ERROR";

    // Codes of a TransportError. RATE_LIMITED is used there too, for a limit
    // hit on a method other than tools/call and for a plain HTTP 429.
    /// HTTP 401: the server did not accept the personal key.
    pub const INVALID_API_KEY: &str = "INVALID_API_KEY";
    /// HTTP 503: the server is unavailable.
    pub const UNAVAILABLE: &str = "UNAVAILABLE";
    /// The call took longer than the timeout.
    pub const TIMEOUT: &str = "TIMEOUT";
    /// The server could not be reached, or the connection failed.
    pub const NETWORK_ERROR: &str = "NETWORK_ERROR";
    /// The server answered with a redirect, which is never followed.
    pub const REDIRECT: &str = "REDIRECT";
    /// The answer is larger than the size cap.
    pub const RESPONSE_TOO_LARGE: &str = "RESPONSE_TOO_LARGE";
    /// The answer is not valid JSON, has no result object, or is empty.
    pub const INVALID_RESPONSE: &str = "INVALID_RESPONSE";
    /// Another HTTP status.
    pub const HTTP_ERROR: &str = "HTTP_ERROR";
    /// A JSON-RPC error, such as -32700 or -32601.
    pub const RPC_ERROR: &str = "RPC_ERROR";

    // Codes of a ConfigError: nothing was sent.
    /// A setting of the client builder is not valid.
    pub const INVALID_CONFIG: &str = "INVALID_CONFIG";
    /// The arguments of a call are not valid.
    pub const INVALID_ARGUMENTS: &str = "INVALID_ARGUMENTS";

    const RETRYABLE: [&str; 9] = [
        NO_AVAILABILITY,
        UPSTREAM_TIMEOUT,
        UPSTREAM_ERROR,
        RATE_LIMITED,
        OFFER_EXPIRED,
        PRICE_CHANGED,
        TOOL_BUDGET_EXCEEDED,
        INTERNAL,
        OFFER_NOT_AVAILABLE,
    ];

    /// True when a documented tool error code usually means a later call may
    /// succeed. Unknown codes give false.
    pub fn is_retryable(code: &str) -> bool {
        RETRYABLE.contains(&code)
    }
}

/// Every failure of a call or of building a client.
#[derive(Clone, PartialEq)]
#[non_exhaustive]
pub enum Error {
    /// A tool answered with `isError: true`.
    Tool(ToolError),
    /// An HTTP, network, JSON or JSON-RPC level failure.
    Transport(TransportError),
    /// A setting or an argument that is not valid. Nothing was sent.
    Config(ConfigError),
}

impl Error {
    /// A code of [`codes`], or a code the server sent that this crate does not know yet.
    pub fn code(&self) -> &str {
        match self {
            Error::Tool(e) => e.code(),
            Error::Transport(e) => e.code(),
            Error::Config(e) => e.code(),
        }
    }

    /// True when a later call may succeed. Nothing retries by itself.
    pub fn is_retryable(&self) -> bool {
        match self {
            Error::Tool(e) => e.is_retryable(),
            Error::Transport(e) => e.is_retryable(),
            Error::Config(_) => false,
        }
    }

    /// The server's hint of when to call again, when it sent one.
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            Error::Tool(e) => e.retry_after(),
            Error::Transport(e) => e.retry_after(),
            Error::Config(_) => None,
        }
    }

    /// The HTTP status, when the failure came with one.
    pub fn status(&self) -> Option<u16> {
        match self {
            Error::Tool(e) => e.status(),
            Error::Transport(e) => e.status(),
            Error::Config(_) => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Tool(e) => e.fmt(f),
            Error::Transport(e) => e.fmt(f),
            Error::Config(e) => e.fmt(f),
        }
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Tool(e) => f.debug_tuple("Tool").field(e).finish(),
            Error::Transport(e) => f.debug_tuple("Transport").field(e).finish(),
            Error::Config(e) => f.debug_tuple("Config").field(e).finish(),
        }
    }
}

/// No error of this crate has a source: the text is all there is.
impl std::error::Error for Error {}

impl From<ToolError> for Error {
    fn from(e: ToolError) -> Self {
        Error::Tool(e)
    }
}

impl From<TransportError> for Error {
    fn from(e: TransportError) -> Self {
        Error::Transport(e)
    }
}

impl From<ConfigError> for Error {
    fn from(e: ConfigError) -> Self {
        Error::Config(e)
    }
}

/// What a tool error and a transport error carry. Boxed, so `Error` stays small.
#[derive(Clone, PartialEq)]
pub(crate) struct Info {
    pub(crate) code: String,
    pub(crate) message: String,
    pub(crate) retryable: bool,
    pub(crate) retry_after: Option<Duration>,
    pub(crate) status: Option<u16>,
    pub(crate) rpc_code: Option<i64>,
    pub(crate) suggested_action: Option<String>,
    pub(crate) details: Map<String, Value>,
    pub(crate) correlation_id: Option<String>,
}

impl Info {
    pub(crate) fn new(code: &str, message: impl Into<String>) -> Self {
        Info {
            code: code.to_string(),
            message: message.into(),
            retryable: false,
            retry_after: None,
            status: None,
            rpc_code: None,
            suggested_action: None,
            details: Map::new(),
            correlation_id: None,
        }
    }

    fn debug(&self, name: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(name)
            .field("code", &self.code)
            .field("message", &self.message)
            .field("retryable", &self.retryable)
            .field("retry_after", &self.retry_after)
            .field("status", &self.status)
            .field("rpc_code", &self.rpc_code)
            .field("suggested_action", &self.suggested_action)
            .field("details", &self.details)
            .field("correlation_id", &self.correlation_id)
            .finish()
    }
}

macro_rules! accessors {
    ($name:ident) => {
        impl $name {
            /// A code of [`codes`], or a code the server sent that this crate does not know yet.
            pub fn code(&self) -> &str {
                &self.0.code
            }

            /// The message, with the personal key replaced by `[hidden]` should the server repeat it.
            pub fn message(&self) -> &str {
                &self.0.message
            }

            /// The flag the server sent; without one it comes from the code.
            pub fn is_retryable(&self) -> bool {
                self.0.retryable
            }

            /// The server's hint of when to call again (`retry_after_seconds` or `Retry-After`).
            pub fn retry_after(&self) -> Option<Duration> {
                self.0.retry_after
            }

            /// The HTTP status, or `None` when there was no answer or the call answered normally.
            pub fn status(&self) -> Option<u16> {
                self.0.status
            }

            /// The JSON-RPC error code, or `None` when the server sent none.
            pub fn rpc_code(&self) -> Option<i64> {
                self.0.rpc_code
            }

            /// What the server suggests doing next, when it said.
            pub fn suggested_action(&self) -> Option<&str> {
                self.0.suggested_action.as_deref()
            }

            /// The `details` (tool errors) or `data` (JSON-RPC errors) object; empty when none was sent.
            pub fn details(&self) -> &Map<String, Value> {
                &self.0.details
            }

            /// `_meta.correlation_id` of the answer: quote it when you report a problem.
            pub fn correlation_id(&self) -> Option<&str> {
                self.0.correlation_id.as_deref()
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.debug(stringify!($name), f)
            }
        }

        impl std::error::Error for $name {}
    };
}

/// A tool answered with `isError: true`. A code this crate does not know
/// still arrives here, with the code as sent.
#[derive(Clone, PartialEq)]
pub struct ToolError(pub(crate) Box<Info>);

accessors!(ToolError);

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "tool error {}: {}", self.0.code, self.0.message)
    }
}

/// An HTTP, network, JSON or JSON-RPC level failure. It never carries an
/// underlying error: `source()` is `None`.
#[derive(Clone, PartialEq)]
pub struct TransportError(pub(crate) Box<Info>);

accessors!(TransportError);

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.0.code, self.0.message)
    }
}

/// A setting or an argument that is not valid; nothing was sent. The code
/// is [`codes::INVALID_CONFIG`] or [`codes::INVALID_ARGUMENTS`] and the
/// message is a fixed text that never repeats a value you gave.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ConfigError {
    code: &'static str,
    message: &'static str,
}

impl ConfigError {
    pub(crate) fn config(message: &'static str) -> Self {
        ConfigError {
            code: codes::INVALID_CONFIG,
            message,
        }
    }

    pub(crate) fn arguments(message: &'static str) -> Self {
        ConfigError {
            code: codes::INVALID_ARGUMENTS,
            message,
        }
    }

    /// [`codes::INVALID_CONFIG`] or [`codes::INVALID_ARGUMENTS`].
    pub fn code(&self) -> &'static str {
        self.code
    }

    /// A fixed text.
    pub fn message(&self) -> &'static str {
        self.message
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for ConfigError {}
