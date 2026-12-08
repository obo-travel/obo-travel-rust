//! The protocol methods, call_tool, tolerant results, headers and settings.

use std::collections::BTreeSet;
use std::time::Duration;

use obo_travel::*;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::client;
use crate::mock::{tool_answer, MockServer};

#[tokio::test]
async fn initialize_ping_and_list_tools() {
    let mock = MockServer::start().await;
    let c = client(&mock.url);
    let info = c.initialize().await.unwrap();
    assert_eq!(info.protocol_version.as_deref(), Some("2025-06-18"));
    assert_eq!(
        info.server_info.as_ref().unwrap().name.as_deref(),
        Some("obo-travel-mock")
    );
    assert!(!info.instructions.as_deref().unwrap().is_empty());
    let request = mock.only_request();
    let params = &request.body.as_ref().unwrap()["params"];
    assert_eq!(params["protocolVersion"], "2025-06-18");
    assert_eq!(params["clientInfo"]["name"], "obo-travel-rust");
    assert_eq!(params["clientInfo"]["version"], VERSION);

    mock.reset();
    let older = c.initialize_with_version("2024-11-05").await.unwrap();
    assert_eq!(older.protocol_version.as_deref(), Some("2024-11-05"));

    mock.reset();
    c.ping().await.unwrap();
    assert_eq!(mock.only_request().rpc_method(), "ping");

    mock.reset();
    let tools = c.list_tools().await.unwrap();
    mock.only_request();
    assert_eq!(tools.len(), 14);
    let names: BTreeSet<&str> = tools.iter().filter_map(|t| t.name.as_deref()).collect();
    assert_eq!(names, TOOL_NAMES.into_iter().collect::<BTreeSet<_>>());
    assert!(tools
        .iter()
        .all(|t| t.input_schema.as_ref().is_some_and(|s| s.is_object())
            && !t.description.as_deref().unwrap_or("").is_empty()));
}

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct MyIdeas {
    #[serde(deserialize_with = "obo_travel::lenient::field")]
    theme: Option<String>,
}

#[tokio::test]
async fn call_tool_returns_structured_text_and_correlation_id() {
    let mock = MockServer::start().await;
    let c = client(&mock.url);
    let result = c
        .call_tool("get_trip_ideas", json!({"theme": "beach"}))
        .await
        .unwrap();
    assert_eq!(result.correlation_id.as_deref(), Some("corr_mock_0001"));
    assert_eq!(result.name, "get_trip_ideas");
    assert!(!result.text.is_empty());
    assert_eq!(result.raw["isError"], false);
    assert_eq!(result.structured["theme"], "city_break");
    assert_eq!(mock.only_request().arguments()["theme"], "beach");
    assert_eq!(
        result.decode::<MyIdeas>().unwrap(),
        MyIdeas {
            theme: Some("city_break".into())
        }
    );

    mock.reset();
    c.call_tool("get_trip_ideas", Value::Null).await.unwrap();
    assert!(mock.only_request().arguments().is_empty());
}

#[tokio::test]
async fn structured_content_is_read_from_the_text_when_missing() {
    let body = r#"{"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"{\"theme\":\"beach\",\"ideas\":[{\"city\":\"Faro\"}]}"}],"isError":false}}"#;
    let mock = MockServer::canned(200, body).await;
    let ideas = client(&mock.url)
        .get_trip_ideas(&GetTripIdeasParams::default())
        .await
        .unwrap();
    assert_eq!(ideas.theme.as_deref(), Some("beach"));
    assert_eq!(ideas.ideas[0].city.as_deref(), Some("Faro"));
}

#[tokio::test]
async fn unknown_missing_and_changed_fields_are_tolerated() {
    let structured = r#"{"results":[{"hotel_id":"h1","name":"X","stars":"four","new_field":{"a":1},"price":{"total":{"amount":10,"currency":"USD"}},"guest_rating":[1]},"not an object"],"total":"many","offset":0.0,"nights":3.0,"next_offset":2.5,"freshness":7,"unrecognized_arguments":["a",1,"b"],"brand_new":true}"#;
    let mock = MockServer::canned(200, &tool_answer(structured)).await;
    let res = client(&mock.url)
        .search_hotels(&SearchHotelsParams::new("2027-05-12", "2027-05-13"))
        .await
        .unwrap();
    assert_eq!(res.results.len(), 1);
    let hotel = &res.results[0];
    assert_eq!(hotel.hotel_id.as_deref(), Some("h1"));
    assert_eq!(hotel.stars, None);
    assert_eq!(hotel.guest_rating, None);
    assert_eq!(hotel.price.as_ref().unwrap().to_string(), "10 USD");
    assert_eq!(res.total, None);
    assert_eq!(res.offset, Some(0));
    assert_eq!(res.nights, Some(3));
    assert_eq!(res.next_offset, None);
    assert_eq!(res.freshness, None);
    assert_eq!(res.unrecognized_arguments, vec!["a", "b"]);
    assert_eq!(res.raw["brand_new"], true);
    assert_eq!(res.raw["results"][0]["new_field"]["a"], 1);

    let mock = MockServer::canned(200, &tool_answer("{}")).await;
    let empty = client(&mock.url)
        .get_hotel_offers(&GetHotelOffersParams::new("h1", "2027-05-12", "2027-05-13"))
        .await
        .unwrap();
    assert!(empty.offers.is_empty());
    assert_eq!(empty.hotel, None);
    assert_eq!(empty.raw, json!({}));
}

#[test]
fn the_lenient_helper_on_its_own() {
    #[derive(Debug, Default, Deserialize)]
    #[serde(default)]
    struct Mine {
        #[serde(deserialize_with = "obo_travel::lenient::field")]
        count: Option<u32>,
        #[serde(deserialize_with = "obo_travel::lenient::field")]
        flag: Option<bool>,
        #[serde(deserialize_with = "obo_travel::lenient::field")]
        names: Vec<String>,
        #[serde(deserialize_with = "obo_travel::lenient::field")]
        scores: std::collections::BTreeMap<String, f64>,
        #[serde(deserialize_with = "obo_travel::lenient::field")]
        money: Option<Money>,
    }
    let read = |v: Value| serde_json::from_value::<Mine>(v).unwrap();

    let m = read(
        json!({"count": 3.0, "flag": "yes", "names": ["a", 2, null, "b"],
        "scores": {"x": 1, "y": "high"}, "money": {"amount": "ten", "currency": "EUR"}}),
    );
    assert_eq!(m.count, Some(3));
    assert_eq!(m.flag, None);
    assert_eq!(m.names, vec!["a", "b"]);
    assert_eq!(m.scores.len(), 1);
    assert_eq!(m.scores["x"], 1.0);
    let money = m.money.unwrap();
    assert_eq!(
        (money.amount, money.currency.as_deref()),
        (None, Some("EUR"))
    );

    let m = read(json!({"count": -1, "names": "a", "scores": [1], "money": [1]}));
    assert_eq!(m.count, None);
    assert!(m.names.is_empty());
    assert!(m.scores.is_empty());
    assert_eq!(m.money, None);

    let m = read(json!({"count": 2.5, "flag": true}));
    assert_eq!((m.count, m.flag), (None, Some(true)));

    let m = read(json!({}));
    assert_eq!((m.count, m.flag, m.names.len()), (None, None, 0));
}

#[test]
fn money_and_price_text() {
    let money: Money = serde_json::from_value(json!({"amount": 300, "currency": "USD"})).unwrap();
    assert_eq!(money.to_string(), "300 USD");
    let money: Money = serde_json::from_value(json!({"amount": 99.5})).unwrap();
    assert_eq!(money.to_string(), "99.5");
    assert_eq!(Money::default().to_string(), "");
    assert_eq!(Price::default().to_string(), "");
}

#[tokio::test]
async fn search_destinations_without_a_query_reads_destinations() {
    let structured = r#"{"destinations":[{"destination_id":"d1","name":"Faro"}],"count":1}"#;
    let mock = MockServer::canned(200, &tool_answer(structured)).await;
    let res = client(&mock.url)
        .search_destinations(&SearchDestinationsParams {
            country: Some("PT".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(res.candidates.len(), 1);
    assert_eq!(res.candidates[0].name.as_deref(), Some("Faro"));
    assert!(res.raw.get("candidates").is_none());
}

#[tokio::test]
async fn headers() {
    let mock = MockServer::start().await;
    client(&mock.url).ping().await.unwrap();
    let request = mock.only_request();
    assert_eq!(request.method, "POST");
    assert_eq!(request.header("Content-Type"), Some("application/json"));
    assert_eq!(request.header("Accept"), Some("application/json"));
    assert_eq!(request.header("User-Agent"), Some("obo-travel-rust/0.1.0"));
    assert_eq!(request.header("X-OBO-Key"), None);
    assert_eq!(request.header("Cookie"), None);

    mock.reset();
    Client::builder()
        .base_url(&mock.url)
        .user_agent(Some("my-tool/1.0"))
        .build()
        .unwrap()
        .ping()
        .await
        .unwrap();
    assert_eq!(
        mock.only_request().header("User-Agent"),
        Some("my-tool/1.0")
    );

    // None sends no User-Agent at all: reqwest adds none of its own.
    mock.reset();
    Client::builder()
        .base_url(&mock.url)
        .user_agent(None)
        .build()
        .unwrap()
        .ping()
        .await
        .unwrap();
    assert_eq!(mock.only_request().header("User-Agent"), None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_calls_use_unique_ids() {
    let mock = MockServer::start().await;
    let c = client(&mock.url);
    let mut handles = Vec::new();
    for _ in 0..8 {
        let c = c.clone();
        handles.push(tokio::spawn(async move {
            c.get_trip_ideas(&GetTripIdeasParams::default()).await
        }));
    }
    for h in handles {
        h.await.unwrap().unwrap();
    }
    let ids: BTreeSet<String> = mock
        .requests()
        .iter()
        .map(|r| r.body.as_ref().unwrap()["id"].to_string())
        .collect();
    assert_eq!(ids.len(), 8);
}

#[test]
fn the_builder_validates_and_has_defaults() {
    let bad = [
        Client::builder().base_url("ftp://example.com/mcp").build(),
        Client::builder().base_url("not a url").build(),
        Client::builder().base_url("file:///tmp/x").build(),
        Client::builder().timeout(Duration::ZERO).build(),
        Client::builder().max_response_bytes(0).build(),
    ];
    for result in bad {
        match result {
            Err(Error::Config(e)) => assert_eq!(e.code(), codes::INVALID_CONFIG),
            other => panic!("want a config error, got {other:?}"),
        }
    }

    let c = Client::builder().build().unwrap();
    assert_eq!(c.base_url(), "https://onebookingonline.com/mcp");
    assert_eq!(c.base_url(), DEFAULT_BASE_URL);
    assert_eq!(c.timeout(), Duration::from_secs(30));
    assert_eq!(c.source_context(), Some("github-rust"));
    assert!(!c.has_api_key());
    assert_eq!(DEFAULT_USER_AGENT, "obo-travel-rust/0.1.0");
    assert_eq!(DEFAULT_MAX_RESPONSE_BYTES, 8 * 1024 * 1024);
    assert_eq!(VERSION, "0.1.0");
    let text = format!("{c:?}");
    assert!(text.contains("max_response_bytes: 8388608"), "{text}");
}

#[test]
fn live_tools_are_marked() {
    assert!(is_live_tool("search_hotels"));
    assert!(!is_live_tool("find_cheapest_weekends"));
    assert_eq!(TOOL_NAMES.iter().filter(|t| is_live_tool(t)).count(), 8);
}
