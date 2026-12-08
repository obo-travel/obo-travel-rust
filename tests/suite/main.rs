//! The test suite. Every test runs against the mock in `mock.rs` on
//! 127.0.0.1 and invented fixtures; nothing reaches the real server.

mod mock;

mod errors;
mod hygiene;
mod protocol;
mod quickstart;
mod security;
mod tools;
mod transport;

use std::time::Duration;

use obo_travel::{Client, Error};

/// The examples/quickstart.rs source, compiled into the suite so a test can
/// run it against the mock.
#[path = "../../examples/quickstart.rs"]
#[allow(dead_code)]
mod quickstart_example;

/// An obviously fake key: it only has to be recognisable in a text.
pub const KEY: &str = "fake-key-for-tests-only";

pub fn client(url: &str) -> Client {
    Client::builder().base_url(url).build().unwrap()
}

pub fn client_with_key(url: &str) -> Client {
    Client::builder()
        .base_url(url)
        .api_key(KEY)
        .build()
        .unwrap()
}

pub fn client_with_timeout(url: &str, timeout: Duration) -> Client {
    Client::builder()
        .base_url(url)
        .timeout(timeout)
        .build()
        .unwrap()
}

/// The transport error of a result that must have failed with one.
pub fn transport_error<T: std::fmt::Debug>(result: Result<T, Error>) -> obo_travel::TransportError {
    match result {
        Err(Error::Transport(e)) => e,
        other => panic!("want a transport error, got {other:?}"),
    }
}

/// The tool error of a result that must have failed with one.
pub fn tool_error<T: std::fmt::Debug>(result: Result<T, Error>) -> obo_travel::ToolError {
    match result {
        Err(Error::Tool(e)) => e,
        other => panic!("want a tool error, got {other:?}"),
    }
}

/// Numbers compared by value, so 3 and 3.0 are equal.
pub fn normalize(value: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::Object(map) => {
            Value::Object(map.iter().map(|(k, v)| (k.clone(), normalize(v))).collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(normalize).collect()),
        Value::Number(n) => serde_json::json!(n.as_f64().unwrap()),
        other => other.clone(),
    }
}
