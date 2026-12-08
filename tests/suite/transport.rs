//! Redirects, the size cap, the timeout over the whole call, a dropped
//! future and the HTTP client.

use std::time::{Duration, Instant};

use obo_travel::{codes, Client, GetHotelDetailsParams};

use crate::mock::{canned, tool_answer, MockServer, Mode};
use crate::{client, client_with_key, client_with_timeout, transport_error, KEY};

fn details() -> GetHotelDetailsParams {
    GetHotelDetailsParams::new("h_example_001")
}

#[tokio::test]
async fn a_redirect_is_not_followed_and_the_target_is_never_asked() {
    let target = MockServer::start().await;
    let mock = MockServer::with_mode(Mode::Redirect(target.url.clone())).await;
    let e = transport_error(
        client_with_key(&mock.url)
            .get_hotel_details(&details())
            .await,
    );
    assert_eq!(e.code(), codes::REDIRECT);
    assert_eq!(e.status(), Some(302));
    assert_eq!(mock.only_request().path, "/mcp");
    assert_eq!(target.count(), 0, "the redirect target was asked");

    // Every 3xx is an error.
    for status in [301, 303, 307, 308] {
        let location = target.url.clone();
        let mock =
            MockServer::with_mode(canned(status, "", &[("Location", &location)], None)).await;
        let e = transport_error(client(&mock.url).ping().await);
        assert_eq!((e.code(), e.status()), (codes::REDIRECT, Some(status)));
        assert_eq!(mock.count(), 1);
    }
    assert_eq!(target.count(), 0, "the redirect target was asked");
}

#[tokio::test]
async fn the_size_cap_holds_for_declared_and_chunked_answers() {
    // Chunked, no Content-Length, over the default 8 MB.
    let mock = MockServer::with_mode(Mode::Oversized).await;
    let e = transport_error(client(&mock.url).get_hotel_details(&details()).await);
    assert_eq!(e.code(), codes::RESPONSE_TOO_LARGE);
    assert!(!e.is_retryable());

    // A fixture answer over a small cap.
    let mock = MockServer::start().await;
    let small = Client::builder()
        .base_url(&mock.url)
        .max_response_bytes(1000)
        .build()
        .unwrap();
    let e = transport_error(small.get_hotel_details(&details()).await);
    assert_eq!(e.code(), codes::RESPONSE_TOO_LARGE);
    assert_eq!(
        e.to_string(),
        "RESPONSE_TOO_LARGE: the server answer is larger than 1000 bytes"
    );

    // A declared Content-Length over the cap fails before the body is read:
    // the mock declares 50000 bytes and sends 10, so a client that read the
    // body would wait for the timeout instead.
    let mock = MockServer::with_mode(canned(200, "          ", &[], Some(50_000))).await;
    let c = Client::builder()
        .base_url(&mock.url)
        .max_response_bytes(1000)
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let started = Instant::now();
    let e = transport_error(c.ping().await);
    assert_eq!(e.code(), codes::RESPONSE_TOO_LARGE);
    assert!(started.elapsed() < Duration::from_secs(2));

    // Exactly at the cap is fine.
    let body = tool_answer(r#"{"hotel":{"name":"X"}}"#);
    let mock = MockServer::canned(200, &body).await;
    let c = Client::builder()
        .base_url(&mock.url)
        .max_response_bytes(body.len() as u64)
        .build()
        .unwrap();
    let r = c.get_hotel_details(&details()).await.unwrap();
    assert_eq!(r.hotel.unwrap().name.as_deref(), Some("X"));
}

#[tokio::test]
async fn a_stalled_body_ends_at_the_timeout() {
    let mock = MockServer::with_mode(Mode::Stall).await;
    let c = client_with_timeout(&mock.url, Duration::from_millis(700));
    let started = Instant::now();
    let e = transport_error(c.get_hotel_details(&details()).await);
    let took = started.elapsed();
    assert_eq!(e.code(), codes::TIMEOUT);
    assert_eq!(e.to_string(), "TIMEOUT: the request timed out (timeout)");
    assert!(e.is_retryable());
    assert!(took >= Duration::from_millis(650), "ended after {took:?}");
    assert!(took < Duration::from_millis(3000), "ended after {took:?}");
    assert_eq!(mock.count(), 1);
}

#[tokio::test]
async fn a_drip_feed_ends_at_the_timeout_not_when_the_server_stops() {
    // The mock sends one byte every 200 ms for 8 seconds.
    let mock = MockServer::with_mode(Mode::Drip).await;
    let c = client_with_timeout(&mock.url, Duration::from_secs(1));
    let started = Instant::now();
    let e = transport_error(c.ping().await);
    let took = started.elapsed();
    assert_eq!(e.code(), codes::TIMEOUT);
    assert!(e.is_retryable());
    assert!(took >= Duration::from_millis(950), "ended after {took:?}");
    assert!(took < Duration::from_millis(2500), "ended after {took:?}");
    assert_eq!(mock.count(), 1);
}

#[tokio::test]
async fn dropping_the_future_ends_the_request() {
    for mode in [Mode::Stall, Mode::Drip] {
        let label = format!("{mode:?}");
        let mock = MockServer::with_mode(mode).await;
        let c = client(&mock.url);
        let call = tokio::spawn(async move { c.ping().await });
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!call.is_finished(), "{label}");
        call.abort();
        assert!(call.await.unwrap_err().is_cancelled(), "{label}");

        // The server sees the connection close soon after.
        let started = Instant::now();
        while mock.abandoned() == 0 && started.elapsed() < Duration::from_secs(3) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(mock.abandoned(), 1, "{label}: the connection stayed open");
        assert_eq!(mock.count(), 1, "{label}");
    }
}

/// A builder of yours whose redirect policy would follow: the crate turns
/// redirects off on it, so the key never reaches the redirect target.
async fn assert_your_builder_never_follows(http: obo_travel::reqwest::ClientBuilder) {
    let target = MockServer::start().await;
    let mock = MockServer::with_mode(Mode::Redirect(target.url.clone())).await;
    let c = Client::builder()
        .base_url(&mock.url)
        .api_key(KEY)
        .http_client_builder(http)
        .build()
        .unwrap();
    let e = transport_error(c.get_hotel_details(&details()).await);
    assert_eq!((e.code(), e.status()), (codes::REDIRECT, Some(302)));
    assert_eq!(mock.only_request().header("x-obo-key"), Some(KEY));
    assert_eq!(target.count(), 0, "the redirect target was asked");
}

#[tokio::test]
async fn your_builder_set_to_follow_redirects_still_does_not() {
    assert_your_builder_never_follows(
        obo_travel::reqwest::Client::builder()
            .redirect(obo_travel::reqwest::redirect::Policy::limited(10)),
    )
    .await;
}

#[tokio::test]
async fn a_plain_builder_of_yours_does_not_follow_redirects() {
    assert_your_builder_never_follows(obo_travel::reqwest::Client::builder()).await;
}

#[tokio::test]
async fn the_timeout_bounds_a_call_on_your_own_builder_too() {
    let mock = MockServer::with_mode(Mode::Stall).await;
    let mut headers = obo_travel::reqwest::header::HeaderMap::new();
    headers.insert("x-test", "yes".parse().unwrap());
    let http = obo_travel::reqwest::Client::builder().default_headers(headers);
    let c = Client::builder()
        .base_url(&mock.url)
        .timeout(Duration::from_millis(500))
        .http_client_builder(http)
        .build()
        .unwrap();
    let started = Instant::now();
    let e = transport_error(c.ping().await);
    assert_eq!(e.code(), codes::TIMEOUT);
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(mock.only_request().header("x-test"), Some("yes"));
}

#[tokio::test]
async fn one_request_per_call_whatever_the_answer() {
    let mock = MockServer::start().await;
    let c = client(&mock.url);
    let modes = [
        Mode::Ok,
        Mode::RateLimited,
        Mode::ToolError("UPSTREAM_ERROR".into(), serde_json::json!({})),
        Mode::Http503,
        Mode::Http401,
        Mode::Malformed,
        Mode::Http400,
        Mode::Redirect("/elsewhere".into()),
        Mode::Oversized,
        Mode::Accepted,
        canned(500, "x", &[], None),
        canned(429, "x", &[("Retry-After", "1")], None),
    ];
    for mode in modes {
        let label = format!("{mode:?}");
        for call in 0..4 {
            mock.reset();
            mock.set_mode(mode.clone());
            let _ = match call {
                0 => c.get_hotel_details(&details()).await.map(|_| ()),
                1 => c.ping().await,
                2 => c.list_tools().await.map(|_| ()),
                _ => c.initialize().await.map(|_| ()),
            };
            assert_eq!(mock.count(), 1, "{label}, call {call}");
        }
    }
}
