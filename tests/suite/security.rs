//! The personal key: the header, refusal over remote plain http, control
//! characters, and never in Debug or an error text.

use obo_travel::{codes, Client, Error, GetHotelDetailsParams};
use serde_json::json;

use crate::mock::{canned, MockServer, Mode};
use crate::{client, client_with_key, tool_error, transport_error, KEY};

fn assert_no_key(where_: &str, text: &str) {
    assert!(!text.contains(KEY), "{where_} shows the key: {text}");
}

fn assert_no_key_in(e: &Error) {
    assert_no_key("Display", &e.to_string());
    assert_no_key("Debug", &format!("{e:?}"));
    assert_no_key("pretty Debug", &format!("{e:#?}"));
    assert!(
        std::error::Error::source(e).is_none(),
        "an error has a source"
    );
}

fn assert_no_key_in_accessors(
    code: &str,
    message: &str,
    suggested_action: Option<&str>,
    details: &serde_json::Map<String, serde_json::Value>,
    correlation_id: Option<&str>,
) {
    assert_no_key("code()", code);
    assert_no_key("message()", message);
    assert_no_key("suggested_action()", suggested_action.unwrap_or(""));
    assert_no_key(
        "details()",
        &serde_json::Value::Object(details.clone()).to_string(),
    );
    assert_no_key("correlation_id()", correlation_id.unwrap_or(""));
}

fn config_error(result: Result<Client, Error>) -> obo_travel::ConfigError {
    match result {
        Err(Error::Config(e)) => e,
        other => panic!("want a config error, got {other:?}"),
    }
}

#[tokio::test]
async fn the_key_is_sent_in_its_header() {
    let mock = MockServer::start().await;
    let c = client_with_key(&mock.url);
    assert!(c.has_api_key());
    c.get_hotel_details(&GetHotelDetailsParams::new("h_example_001"))
        .await
        .unwrap();
    assert_eq!(mock.only_request().header("X-OBO-Key"), Some(KEY));

    mock.reset();
    client(&mock.url).ping().await.unwrap();
    assert_eq!(mock.only_request().header("X-OBO-Key"), None);

    // An empty key counts as none.
    mock.reset();
    let empty = Client::builder()
        .base_url(&mock.url)
        .api_key("")
        .build()
        .unwrap();
    assert!(!empty.has_api_key());
    empty.ping().await.unwrap();
    assert_eq!(mock.only_request().header("X-OBO-Key"), None);
}

#[test]
fn the_key_is_refused_over_remote_plain_http() {
    for url in [
        "http://example.com/mcp",
        "http://10.0.0.1/mcp",
        "http://127.0.0.2/mcp",
        "http://localhost.example.com/mcp",
        "http://[::2]/mcp",
    ] {
        let result = Client::builder().base_url(url).api_key(KEY).build();
        let e = config_error(result.clone());
        assert_eq!(e.code(), codes::INVALID_CONFIG, "{url}");
        assert_eq!(
            e.message(),
            "an API key needs an https base URL (plain http is allowed only for localhost, 127.0.0.1 and ::1)"
        );
        assert_no_key_in(&result.unwrap_err());
    }
    for url in [
        "http://localhost:8080/mcp",
        "http://LOCALHOST/mcp",
        "http://127.0.0.1/mcp",
        "http://[::1]:9000/mcp",
        "https://example.com/mcp",
    ] {
        Client::builder()
            .base_url(url)
            .api_key(KEY)
            .build()
            .unwrap();
    }
    // Without a key, plain http is allowed anywhere.
    Client::builder()
        .base_url("http://example.com/mcp")
        .build()
        .unwrap();
}

#[test]
fn a_key_or_user_agent_with_a_control_character_is_refused() {
    for bad in [
        format!("{KEY}\n"),
        format!("{KEY}\r\n"),
        format!("{KEY}\t"),
        format!("{KEY}\u{7f}"),
        format!("{KEY}\u{e9}"),
        format!(" {KEY}"),
        format!("{KEY} "),
        " ".to_string(),
    ] {
        let result = Client::builder()
            .base_url("https://example.com/mcp")
            .api_key(bad)
            .build();
        let e = config_error(result.clone());
        assert_eq!(
            e.to_string(),
            "INVALID_CONFIG: the API key may hold only printable ASCII characters without spaces (is there a space or a line break at its end?)"
        );
        assert_no_key_in(&result.unwrap_err());
    }
    let e = config_error(
        Client::builder()
            .user_agent(Some("my-tool/1.0\r\nX-Other: 1"))
            .build(),
    );
    assert_eq!(
        e.message(),
        "the user agent may hold only visible ASCII characters"
    );
}

#[tokio::test]
async fn a_key_with_a_space_is_refused_and_nothing_is_sent() {
    let mock = MockServer::start().await;
    for bad in [format!(" {KEY}"), format!("{KEY} "), " ".to_string()] {
        let result = Client::builder().base_url(&mock.url).api_key(bad).build();
        let e = config_error(result.clone());
        assert_eq!(
            e.message(),
            "the API key may hold only printable ASCII characters without spaces (is there a space or a line break at its end?)"
        );
        assert_no_key_in(&result.unwrap_err());
    }
    assert_eq!(mock.count(), 0);

    Client::builder()
        .base_url(&mock.url)
        .api_key(KEY)
        .user_agent(Some("my tool/1.0 (test)"))
        .build()
        .unwrap()
        .ping()
        .await
        .unwrap();
    let request = mock.only_request();
    assert_eq!(request.header("User-Agent"), Some("my tool/1.0 (test)"));
    assert_eq!(request.header("X-OBO-Key"), Some(KEY));
}

#[test]
fn debug_never_shows_the_key() {
    let builder = Client::builder()
        .base_url("https://example.com/mcp")
        .api_key(KEY);
    let text = format!("{builder:?}");
    assert_no_key("builder", &text);
    assert!(text.contains("api_key: \"set\""), "{text}");
    let c = builder.build().unwrap();
    for text in [
        format!("{c:?}"),
        format!("{c:#?}"),
        format!("{:?}", vec![c.clone()]),
    ] {
        assert_no_key("client", &text);
        assert!(text.contains("\"set\""), "{text}");
    }
    let none = Client::builder().build().unwrap();
    assert!(format!("{none:?}").contains("api_key: \"none\""));
}

#[tokio::test]
async fn no_error_shows_the_key() {
    let mock = MockServer::start().await;
    let c = client_with_key(&mock.url);
    let modes = [
        Mode::RateLimited,
        Mode::ToolError("INVALID_INPUT".into(), json!({})),
        Mode::Http503,
        Mode::Http401,
        Mode::Malformed,
        Mode::Http400,
        Mode::Redirect("/elsewhere".into()),
        Mode::Oversized,
        Mode::Accepted,
    ];
    let mut seen = 0;
    for mode in modes {
        mock.reset();
        mock.set_mode(mode);
        if let Err(e) = c.get_hotel_details(&GetHotelDetailsParams::new("h1")).await {
            assert_no_key_in(&e);
            seen += 1;
        }
        if let Err(e) = c.list_tools().await {
            assert_no_key_in(&e);
            seen += 1;
        }
    }
    assert!(seen >= 17, "only {seen} errors checked");

    // A network failure and a timeout: fixed texts.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let gone = client_with_key(&format!("http://127.0.0.1:{port}/mcp"));
    let e = gone.ping().await.unwrap_err();
    assert_no_key_in(&e);
    assert_eq!(
        e.to_string(),
        "NETWORK_ERROR: could not reach the server (connect)"
    );

    let stall = MockServer::with_mode(Mode::Stall).await;
    let slow = Client::builder()
        .base_url(&stall.url)
        .api_key(KEY)
        .timeout(std::time::Duration::from_millis(300))
        .build()
        .unwrap();
    let e = slow.ping().await.unwrap_err();
    assert_no_key_in(&e);
    assert_eq!(e.code(), codes::TIMEOUT);
}

#[tokio::test]
async fn a_server_that_echoes_the_key_does_not_leak_it() {
    let body = format!(
        r#"{{"jsonrpc":"2.0","id":1,"result":{{"_meta":{{"correlation_id":"c-{KEY}"}},"structuredContent":{{"error":{{"code":"E_{KEY}","message":"bad key {KEY}","suggested_action":"drop {KEY}","details":{{"key":"{KEY}","list":["x {KEY} y"]}}}}}},"isError":true}}}}"#
    );
    let mock = MockServer::canned(200, &body).await;
    let result = client_with_key(&mock.url)
        .get_hotel_details(&GetHotelDetailsParams::new("h1"))
        .await;
    assert_no_key_in(result.as_ref().unwrap_err());
    let e = tool_error(result);
    assert_no_key_in_accessors(
        e.code(),
        e.message(),
        e.suggested_action(),
        e.details(),
        e.correlation_id(),
    );
    assert_eq!(e.code(), "E_[hidden]");
    assert_eq!(e.correlation_id(), Some("c-[hidden]"));
    assert_eq!(e.message(), "bad key [hidden]");
    assert_eq!(e.suggested_action(), Some("drop [hidden]"));
    assert_eq!(e.details()["key"], "[hidden]");
    assert_eq!(e.details()["list"][0], "x [hidden] y");

    let rpc = format!(
        r#"{{"jsonrpc":"2.0","id":1,"error":{{"code":-32602,"message":"bad key {KEY}","data":{{"code":"E_{KEY}","echo":"{KEY}","suggested_action":"drop {KEY}"}}}}}}"#
    );
    let mock = MockServer::canned(200, &rpc).await;
    let result = client_with_key(&mock.url).ping().await;
    assert_no_key_in(result.as_ref().unwrap_err());
    let e = transport_error(result);
    assert_no_key_in_accessors(
        e.code(),
        e.message(),
        e.suggested_action(),
        e.details(),
        e.correlation_id(),
    );
    assert_eq!(e.code(), "E_[hidden]");
    assert_eq!(e.message(), "bad key [hidden]");
    assert_eq!(e.details()["echo"], "[hidden]");

    let http =
        format!(r#"{{"jsonrpc":"2.0","id":null,"error":{{"code":-32600,"message":"{KEY}"}}}}"#);
    let mock = MockServer::with_mode(canned(400, &http, &[], None)).await;
    let result = client_with_key(&mock.url).ping().await;
    assert_no_key_in(result.as_ref().unwrap_err());
    let e = transport_error(result);
    assert_no_key_in_accessors(
        e.code(),
        e.message(),
        e.suggested_action(),
        e.details(),
        e.correlation_id(),
    );
}
