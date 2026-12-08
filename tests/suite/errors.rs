//! Every error code, one request per call, and the HTTP level answers.

use std::time::Duration;

use obo_travel::{codes, Error, GetHotelDetailsParams};
use serde_json::json;

use crate::mock::{canned, MockServer, Mode};
use crate::{client, tool_error, transport_error};

fn details() -> GetHotelDetailsParams {
    GetHotelDetailsParams::new("h_example_001")
}

#[tokio::test]
async fn every_tool_error_code_maps() {
    let mock = MockServer::start().await;
    let c = client(&mock.url);
    let cases = [
        (codes::INVALID_INPUT, false),
        (codes::INVALID_DATES, false),
        (codes::INVALID_OCCUPANCY, false),
        (codes::DESTINATION_NOT_FOUND, false),
        (codes::DESTINATION_AMBIGUOUS, false),
        (codes::HOTEL_NOT_FOUND, false),
        (codes::UNSUPPORTED_CURRENCY, false),
        (codes::NO_AVAILABILITY, true),
        (codes::UPSTREAM_TIMEOUT, true),
        (codes::UPSTREAM_ERROR, true),
        (codes::RATE_LIMITED, true),
        (codes::OFFER_EXPIRED, true),
        (codes::PRICE_CHANGED, true),
        (codes::TOOL_BUDGET_EXCEEDED, true),
        (codes::INTERNAL, true),
        (codes::OFFER_NOT_AVAILABLE, true),
        ("A_CODE_FROM_A_NEWER_SERVER", false),
    ];
    for (code, retryable) in cases {
        mock.reset();
        mock.set_mode(Mode::ToolError(
            code.to_string(),
            json!({"field": "check_in"}),
        ));
        let result = c.get_hotel_details(&details()).await;
        let e = tool_error(result);
        assert_eq!(e.code(), code);
        assert_eq!(e.is_retryable(), retryable, "{code}");
        assert_eq!(codes::is_retryable(code), retryable, "{code}");
        assert_eq!(e.correlation_id(), Some("corr_mock_error"));
        assert_eq!(e.suggested_action(), Some("Mock suggested action."));
        assert_eq!(e.details()["field"], "check_in");
        assert_eq!(e.message(), format!("Mock tool error {code}."));
        assert_eq!(
            e.to_string(),
            format!("tool error {code}: Mock tool error {code}.")
        );
        assert_eq!(e.status(), None);
        assert_eq!(e.rpc_code(), None);
        assert_eq!(e.retry_after(), None);
        mock.only_request();
    }
}

#[tokio::test]
async fn a_tool_error_without_flag_or_code() {
    let no_flag = r#"{"jsonrpc":"2.0","id":1,"result":{"content":[],"structuredContent":{"error":{"code":"UPSTREAM_TIMEOUT","message":"slow"}},"isError":true}}"#;
    let mock = MockServer::canned(200, no_flag).await;
    let e = tool_error(client(&mock.url).get_hotel_details(&details()).await);
    assert!(e.is_retryable());
    assert!(e.details().is_empty());

    let mock =
        MockServer::canned(200, r#"{"jsonrpc":"2.0","id":1,"result":{"isError":true}}"#).await;
    let e = tool_error(client(&mock.url).get_hotel_details(&details()).await);
    assert_eq!(e.code(), codes::UNKNOWN_ERROR);
    assert!(!e.is_retryable());
}

#[tokio::test]
async fn a_rate_limited_tool() {
    let mock = MockServer::with_mode(Mode::RateLimited).await;
    let result = client(&mock.url).get_hotel_details(&details()).await;
    let err = result.as_ref().unwrap_err();
    assert_eq!(err.code(), codes::RATE_LIMITED);
    assert!(err.is_retryable());
    assert_eq!(err.retry_after(), Some(Duration::from_secs(30)));
    let e = tool_error(result);
    assert_eq!(e.retry_after(), Some(Duration::from_secs(30)));
    mock.only_request();
}

#[tokio::test]
async fn a_rate_limited_rpc_and_a_free_ping() {
    let mock = MockServer::with_mode(Mode::RateLimited).await;
    let c = client(&mock.url);
    let e = transport_error(c.list_tools().await);
    assert_eq!(e.code(), codes::RATE_LIMITED);
    assert_eq!(e.rpc_code(), Some(-32000));
    assert!(e.is_retryable());
    assert_eq!(e.retry_after(), Some(Duration::from_secs(42)));
    mock.only_request();

    mock.reset();
    mock.set_mode(Mode::RateLimited);
    c.ping().await.unwrap();
}

/// A mode and the code, status, JSON-RPC code, retryable flag and Retry-After it gives.
type ModeCase = (
    Mode,
    &'static str,
    Option<u16>,
    Option<i64>,
    bool,
    Option<u64>,
);

#[tokio::test]
async fn transport_error_modes() {
    let mock = MockServer::start().await;
    let c = client(&mock.url);
    let redirect_to = format!("{}/elsewhere", mock.url);
    let cases: Vec<ModeCase> = vec![
        (
            Mode::Http503,
            codes::UNAVAILABLE,
            Some(503),
            None,
            true,
            Some(90),
        ),
        (
            Mode::Http401,
            codes::INVALID_API_KEY,
            Some(401),
            None,
            false,
            None,
        ),
        (
            Mode::Malformed,
            codes::INVALID_RESPONSE,
            Some(200),
            None,
            false,
            None,
        ),
        (
            Mode::Http400,
            codes::RPC_ERROR,
            Some(400),
            Some(-32700),
            false,
            None,
        ),
        (
            Mode::Redirect(redirect_to),
            codes::REDIRECT,
            Some(302),
            None,
            false,
            None,
        ),
        (
            Mode::Oversized,
            codes::RESPONSE_TOO_LARGE,
            Some(200),
            None,
            false,
            None,
        ),
        (
            Mode::Accepted,
            codes::INVALID_RESPONSE,
            Some(202),
            None,
            false,
            None,
        ),
    ];
    for (mode, code, status, rpc_code, retryable, retry_after) in cases {
        mock.reset();
        let label = format!("{mode:?}");
        mock.set_mode(mode);
        let e = transport_error(c.get_hotel_details(&details()).await);
        assert_eq!(e.code(), code, "{label}");
        assert_eq!(e.status(), status, "{label}");
        assert_eq!(e.rpc_code(), rpc_code, "{label}");
        assert_eq!(e.is_retryable(), retryable, "{label}");
        assert_eq!(
            e.retry_after(),
            retry_after.map(Duration::from_secs),
            "{label}"
        );
        assert_eq!(e.suggested_action(), None, "{label}");
        assert_eq!(e.correlation_id(), None, "{label}");
        assert_eq!(mock.only_request().path, "/mcp", "{label}");
    }
}

#[tokio::test]
async fn fixed_texts() {
    let mock = MockServer::start().await;
    let c = client(&mock.url);
    let cases = [
        (
            Mode::Http401,
            "INVALID_API_KEY: the server did not accept the API key (HTTP 401)",
        ),
        (
            Mode::Http503,
            "UNAVAILABLE: the server is unavailable (HTTP 503)",
        ),
        (
            Mode::Oversized,
            "RESPONSE_TOO_LARGE: the server answer is larger than 8388608 bytes",
        ),
        (
            Mode::Accepted,
            "INVALID_RESPONSE: the server sent no answer to a request",
        ),
        (
            Mode::Malformed,
            "INVALID_RESPONSE: the server answered with invalid JSON",
        ),
    ];
    for (mode, text) in cases {
        mock.reset();
        mock.set_mode(mode);
        let e = c.get_hotel_details(&details()).await.unwrap_err();
        assert_eq!(e.to_string(), text);
        assert!(std::error::Error::source(&e).is_none());
    }
}

#[tokio::test]
async fn plain_bodies_and_other_statuses() {
    async fn fail(mode: Mode) -> (obo_travel::TransportError, usize) {
        let mock = MockServer::with_mode(mode).await;
        let e = transport_error(client(&mock.url).get_hotel_details(&details()).await);
        (e, mock.count())
    }

    let (e, n) = fail(canned(
        503,
        "Service unavailable",
        &[("Retry-After", "120")],
        None,
    ))
    .await;
    assert_eq!(
        (e.code(), e.retry_after(), e.is_retryable(), n),
        (codes::UNAVAILABLE, Some(Duration::from_secs(120)), true, 1)
    );

    let (e, _) = fail(canned(500, r#"{"oops":true}"#, &[], None)).await;
    assert_eq!(
        (e.code(), e.status(), e.is_retryable()),
        (codes::HTTP_ERROR, Some(500), true)
    );

    let (e, _) = fail(canned(418, "teapot", &[], None)).await;
    assert_eq!(
        (e.code(), e.status(), e.is_retryable()),
        (codes::HTTP_ERROR, Some(418), false)
    );
    assert_eq!(e.to_string(), "HTTP_ERROR: HTTP 418 from the server");

    let (e, _) = fail(canned(429, "slow down", &[("Retry-After", "5")], None)).await;
    assert_eq!(
        (e.code(), e.retry_after(), e.is_retryable()),
        (codes::RATE_LIMITED, Some(Duration::from_secs(5)), true)
    );

    // A Retry-After that is an HTTP date is ignored.
    let (e, _) = fail(canned(
        503,
        "x",
        &[("Retry-After", "Wed, 21 Oct 2026 07:28:00 GMT")],
        None,
    ))
    .await;
    assert_eq!((e.code(), e.retry_after()), (codes::UNAVAILABLE, None));

    // A plain JSON error body without "jsonrpc" or an integer code is not JSON-RPC.
    let (e, _) = fail(canned(
        503,
        r#"{"error":{"code":"UNAVAILABLE","message":"x"}}"#,
        &[],
        None,
    ))
    .await;
    assert_eq!((e.code(), e.rpc_code()), (codes::UNAVAILABLE, None));

    let (e, _) = fail(canned(
        400,
        r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Invalid Request"}}"#,
        &[],
        None,
    ))
    .await;
    assert_eq!(
        (e.code(), e.rpc_code(), e.status(), e.is_retryable()),
        (codes::RPC_ERROR, Some(-32600), Some(400), false)
    );

    // An integer code without "jsonrpc" still counts as JSON-RPC; with HTTP 5xx it is retryable.
    let (e, _) = fail(canned(
        502,
        r#"{"error":{"code":-32603,"message":"Internal error"}}"#,
        &[],
        None,
    ))
    .await;
    assert_eq!(
        (e.code(), e.rpc_code(), e.is_retryable()),
        (codes::RPC_ERROR, Some(-32603), true)
    );

    let (e, _) = fail(canned(
        200,
        r#"{"jsonrpc":"2.0","id":1,"result":[1,2]}"#,
        &[],
        None,
    ))
    .await;
    assert_eq!(e.code(), codes::INVALID_RESPONSE);
    assert_eq!(
        e.to_string(),
        "INVALID_RESPONSE: the server answer has no result object"
    );

    let (e, _) = fail(canned(200, "[1,2]", &[], None)).await;
    assert_eq!(e.code(), codes::INVALID_RESPONSE);

    let (e, n) = fail(canned(
        200,
        r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"Method not found"}}"#,
        &[],
        None,
    ))
    .await;
    assert_eq!(
        (e.code(), e.rpc_code(), e.status(), e.message(), n),
        (codes::RPC_ERROR, Some(-32601), None, "Method not found", 1)
    );
}

#[tokio::test]
async fn a_network_failure_is_retryable_with_a_fixed_text() {
    // Nothing listens on a port that a listener just gave back.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let e = transport_error(
        client(&format!("http://127.0.0.1:{port}/mcp"))
            .get_hotel_details(&details())
            .await,
    );
    assert_eq!(e.code(), codes::NETWORK_ERROR);
    assert_eq!(
        e.to_string(),
        "NETWORK_ERROR: could not reach the server (connect)"
    );
    assert!(e.is_retryable());
    assert_eq!(e.status(), None);
}

#[tokio::test]
async fn invalid_arguments_send_nothing() {
    let mock = MockServer::start().await;
    let c = client(&mock.url);
    for (name, args) in [
        ("get_trip_ideas", json!([1])),
        ("get_trip_ideas", json!("x")),
        ("", json!({})),
    ] {
        match c.call_tool(name, args).await {
            Err(Error::Config(e)) => {
                assert_eq!(e.code(), codes::INVALID_ARGUMENTS);
                assert!(!e.message().is_empty());
            }
            other => panic!("want a config error, got {other:?}"),
        }
    }
    assert_eq!(mock.count(), 0);
}

#[test]
fn every_code_is_a_constant_and_the_retryable_set_is_the_documented_one() {
    let retryable = [
        codes::NO_AVAILABILITY,
        codes::UPSTREAM_TIMEOUT,
        codes::UPSTREAM_ERROR,
        codes::RATE_LIMITED,
        codes::OFFER_EXPIRED,
        codes::PRICE_CHANGED,
        codes::TOOL_BUDGET_EXCEEDED,
        codes::INTERNAL,
        codes::OFFER_NOT_AVAILABLE,
    ];
    let not = [
        codes::INVALID_INPUT,
        codes::INVALID_DATES,
        codes::INVALID_OCCUPANCY,
        codes::DESTINATION_NOT_FOUND,
        codes::DESTINATION_AMBIGUOUS,
        codes::HOTEL_NOT_FOUND,
        codes::UNSUPPORTED_CURRENCY,
        codes::UNKNOWN_ERROR,
        codes::INVALID_API_KEY,
        codes::UNAVAILABLE,
        codes::TIMEOUT,
        codes::NETWORK_ERROR,
        codes::REDIRECT,
        codes::RESPONSE_TOO_LARGE,
        codes::INVALID_RESPONSE,
        codes::HTTP_ERROR,
        codes::RPC_ERROR,
        codes::INVALID_CONFIG,
        codes::INVALID_ARGUMENTS,
    ];
    assert!(retryable.iter().all(|c| codes::is_retryable(c)));
    assert!(not.iter().all(|c| !codes::is_retryable(c)));
}
