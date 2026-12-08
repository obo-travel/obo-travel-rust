//! The examples: quickstart runs against the mock, live_search is marked as
//! manual and is never run.

use crate::mock::MockServer;
use crate::quickstart_example;

#[tokio::test]
async fn quickstart_runs_against_the_mock() {
    let mock = MockServer::start().await;
    let mut out = Vec::new();
    quickstart_example::run(&mock.url, &mut out).await.unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(
        out.contains("Destination: Lisbon (d_example_lisbon)\n"),
        "{out}"
    );
    assert!(
        out.contains("  2027-05-14 to 2027-05-16: 180 USD\n"),
        "{out}"
    );
    assert!(
        out.contains("  2027-05-21 to 2027-05-23: 200 USD\n"),
        "{out}"
    );
    assert!(out.contains("Search link: https://"), "{out}");
    let tools: Vec<String> = mock
        .requests()
        .iter()
        .map(|r| r.tool_name().to_string())
        .collect();
    assert_eq!(tools, ["search_destinations", "find_cheapest_weekends"]);
}

#[test]
fn live_search_is_marked_as_manual() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/live_search.rs");
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(
        text.lines().next().unwrap(),
        "// Run this by hand only: it is a live price search and counts against the live limits."
    );
}
