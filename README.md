# obo-travel-rust

A Rust client for the OBO Travel public MCP server, a read only hotel search service run by One Booking Online. It gives you one `async fn` for each of the 14 public search tools, with a params struct per tool and typed, tolerant results.

Use it from this GitHub repository, pinned to a tag, in your `Cargo.toml`:

```toml
[dependencies]
obo-travel = { git = "https://github.com/obo-travel/obo-travel-rust", tag = "v0.1.0" }
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }
```

> **Warning:** this crate is not on crates.io or any other registry. Use it only from the GitHub address shown above. A crate named `obo-travel` (or anything like it) on crates.io or another registry is not ours.

```rust
use obo_travel::{Client, FindCheapestWeekendsParams, SearchDestinationsParams};

#[tokio::main]
async fn main() -> Result<(), obo_travel::Error> {
    let client = Client::builder().build()?;
    let found = client
        .search_destinations(&SearchDestinationsParams::query("Lisbon"))
        .await?;
    let Some(place) = found.candidates.first() else {
        return Ok(());
    };
    println!(
        "{} {}",
        place.name.as_deref().unwrap_or("?"),
        place.destination_id.as_deref().unwrap_or("?")
    );

    let result = client
        .find_cheapest_weekends(&FindCheapestWeekendsParams {
            destination_id: place.destination_id.clone(),
            weeks: Some(8),
            ..Default::default()
        })
        .await?;
    for weekend in &result.weekends {
        // Indicative totals from tracked prices: confirm with search_hotels.
        let price = weekend.price.as_ref().map(|p| p.to_string()).unwrap_or_default();
        println!(
            "{} to {} {price}",
            weekend.check_in.as_deref().unwrap_or("?"),
            weekend.check_out.as_deref().unwrap_or("?")
        );
    }
    Ok(())
}
```

Against the mock server in the tests it prints (real answers differ). `examples/quickstart.rs` does the same with a little more output, and a test runs it against the mock:

```text
Lisbon d_example_lisbon
2027-05-14 to 2027-05-16 180 USD
2027-05-21 to 2027-05-23 200 USD
```

Both calls are catalogue tools: they answer from data the site already holds instead of running a live price search (a landmark lookup in `search_destinations` can still count as one live call). [The tool reference](https://onebookingonline.com/mcp) gives an overview; `client.list_tools()` returns every tool with its full input schema. Rust 1.85 or newer.

## The client

```rust
use std::time::Duration;

let client = obo_travel::Client::builder()
    .api_key(my_key)                       // optional personal key, sent as X-OBO-Key
    .timeout(Duration::from_secs(30))      // the default; bounds the whole call
    .source_context(Some("github-rust"))   // sent by get_booking_link; None sends none
    // base_url, user_agent, max_response_bytes (default 8 MB) and http_client_builder too
    .build()?;
```

- One `async fn` per tool: `search_destinations`, `search_hotels`, `get_hotel_details`, `get_hotel_offers`, `get_offer_policies`, `get_price_calendar`, `find_deals`, `plan_trips`, `get_trip_ideas`, `list_brand_hotels`, `compare_hotels`, `search_flexible_dates`, `find_cheapest_weekends`, `get_booking_link`. Each takes a reference to its params struct (`SearchHotelsParams` and so on).
- Params fields are named after the server's arguments. Required ones are plain fields, set by `new(...)`; the rest are `Option` and default to `None`, and `None` is left out of the request. `Some(false)` and `Some(0)` are sent. Build them with struct update syntax: `SearchHotelsParams { destination: Some("Lisbon".into()), ..SearchHotelsParams::new("2027-05-12", "2027-05-15") }`.
- Dates are `YYYY-MM-DD` strings. Occupancy: `adults` (1 to 8 per room), `children` (0 to 4 per room), `children_ages`, and `rooms` as `Rooms::Count(2)` or `Rooms::PerRoom(vec![RoomSpec::with_children(2, vec![7]), RoomSpec::new(1)])`.
- Results (`HotelSearch`, `HotelOffers`, `Weekends`, `BookingLink` and so on) have `Option` fields; lists and maps are empty rather than missing. Unknown fields are ignored, missing ones are `None`, a field whose JSON type changed is `None` instead of failing the call, and `raw` holds the structured answer as a `serde_json::Value`. New server fields never break your code; read them from `raw`. `obo_travel::lenient::field` gives your own serde types the same tolerance.
- `Money` and `Price` implement `Display`: `300 USD`, or an empty string without an amount.
- `client.call_tool(name, serde_json::Value)` is the generic path. It returns a `ToolResult` with `structured`, `text`, `correlation_id` and `raw`; `decode::<T>()` reads a type of your own.
- `list_tools()`, `ping()` and `initialize()` are there too. You do not need to call `initialize()` first: the server is stateless.
- Results carry links to the website (`booking_url`, `hotel_url`, `search_url`, `planner_url`). Show them or pass them on exactly as received.
- `search_hotels` returns one page per call. For the next page, call it again yourself with `offset` set to the result's `next_offset` while that is `Some`.
- Each function sends exactly one HTTP request. A `Client` is cheap to clone and safe to share between tasks.
- `user_agent(None)` sends no User-Agent header at all: reqwest adds none of its own.

### Runtime and the HTTP client

The crate runs on [reqwest](https://docs.rs/reqwest) 0.12 with rustls and the bundled web PKI roots (no OpenSSL, no system TLS library). The library starts no runtime of its own, but reqwest needs a Tokio 1.x runtime with I/O and time enabled, so call the client from inside one (`#[tokio::main]` does that).

The timeout bounds the whole call, from sending the request to the last byte of the answer: a server that sends its headers and then stalls, or sends one byte at a time, still ends at the timeout. Dropping the future (for example in `tokio::select!` or `tokio::time::timeout`) ends the call and closes its connection.

`ClientBuilder::http_client_builder(reqwest::ClientBuilder)` sends through a client built from your own reqwest builder, for a proxy or your own TLS roots. The crate turns redirects off on that builder (`reqwest::redirect::Policy::none()`) and sets its connect timeout to the timeout, after your settings, so a redirect policy of yours cannot carry the key header to another address; any 3xx is an error. Your other settings (proxy, TLS roots, default headers, a cookie store if you enabled one) apply, and the timeout of the builder still bounds each whole call. Without `http_client_builder`, the crate builds its own client with redirects off, no cookie store and the connect timeout set to the timeout. reqwest is a public dependency and is re-exported as `obo_travel::reqwest`, so you can make that builder with the same version.

## Errors and limits

A failed call returns `obo_travel::Error`, a non exhaustive enum:

```rust
use obo_travel::{Error, SearchHotelsParams};

let params = SearchHotelsParams {
    destination: Some("Lisbon".into()),
    ..SearchHotelsParams::new("2027-05-12", "2027-05-15")
};
match client.search_hotels(&params).await {
    Ok(found) => println!("{} hotels on this page", found.results.len()),
    Err(Error::Tool(e)) => println!("{} {} {:?} {:?}", e.code(), e.message(), e.suggested_action(), e.retry_after()),
    Err(Error::Transport(e)) => println!("{} {:?} {:?}", e.code(), e.status(), e.retry_after()),
    Err(e) => println!("{e}"),
}
```

`ToolError` and `TransportError` both have `code()`, `message()`, `is_retryable()`, `retry_after()` (a `Duration`), `status()`, `rpc_code()`, `suggested_action()`, `details()` and `correlation_id()`; `Error` itself has `code()`, `is_retryable()`, `retry_after()` and `status()`. `is_retryable()` is the flag the server sent; without one it comes from the code. The codes are constants in `obo_travel::codes`. No error has a `source()`.

| Situation | Variant and code | Retryable |
| --- | --- | --- |
| `INVALID_INPUT`, `INVALID_DATES`, `INVALID_OCCUPANCY`, `DESTINATION_NOT_FOUND`, `DESTINATION_AMBIGUOUS`, `HOTEL_NOT_FOUND`, `UNSUPPORTED_CURRENCY` | `Error::Tool` | no |
| `NO_AVAILABILITY`, `UPSTREAM_TIMEOUT`, `UPSTREAM_ERROR`, `RATE_LIMITED`, `OFFER_EXPIRED`, `PRICE_CHANGED`, `TOOL_BUDGET_EXCEEDED`, `INTERNAL`, `OFFER_NOT_AVAILABLE` | `Error::Tool` | yes |
| A code this crate does not know yet | `Error::Tool`, the code as sent | as the server says, else no |
| A tool error that carried no code | `Error::Tool`, `UNKNOWN_ERROR` | as the server says, else no |
| HTTP 401: the server did not accept the personal key | `Error::Transport`, `INVALID_API_KEY` | no |
| A limit hit on `tools/list` or `initialize` (JSON-RPC -32000) | `Error::Transport`, `RATE_LIMITED` | yes |
| HTTP 429 without a JSON-RPC body | `Error::Transport`, `RATE_LIMITED` | yes |
| HTTP 503 | `Error::Transport`, `UNAVAILABLE` | yes |
| Another HTTP status | `Error::Transport`, `HTTP_ERROR` | yes for 5xx, no otherwise |
| JSON-RPC errors such as -32700 or -32601 | `Error::Transport`, `RPC_ERROR` | no (yes with HTTP 5xx) |
| The timeout ran out | `Error::Transport`, `TIMEOUT` | yes |
| Network failure (connect or request) | `Error::Transport`, `NETWORK_ERROR` | yes |
| A redirect | `Error::Transport`, `REDIRECT` | no |
| An answer over the size cap | `Error::Transport`, `RESPONSE_TOO_LARGE` | no |
| Bad JSON, no result object, no answer (HTTP 202) | `Error::Transport`, `INVALID_RESPONSE` | no |
| Arguments that are not a JSON object, an empty tool name; nothing was sent | `Error::Config`, `INVALID_ARGUMENTS` | no |
| Settings that are not valid (see the key below); nothing was sent | `Error::Config`, `INVALID_CONFIG` from `build()` | no |
| You drop the future | no error: the call ends and its connection is closed | yours to decide |

The limits count per IP address: all requests together and, separately, the live price tools, each per minute and per day; some live tools count as more than one call. The tool reference linked above has the figures. A personal key, created by a signed-in user on the website's developer page, makes the limits count per key instead.

The client never calls again by itself and never waits. When an error is retryable, deciding whether and when to call again is up to you; `retry_after()` carries the server's hint when it sent one.

## The personal key

The key is optional. It is taken only from `ClientBuilder::api_key`, kept in a private field that cannot be read back, and sent as the `X-OBO-Key` header, marked sensitive. `Debug` of the builder and the client shows only `api_key: "set"` or `api_key: "none"`. No error contains it: network failures get a fixed text with the kind of failure (such as `NETWORK_ERROR: could not reach the server (connect)`) and keep no underlying error, and a server error code, message, suggested action, detail or correlation id that repeats the key shows `[hidden]` instead. `build()` returns `Error::Config` when the base URL is plain http to anything other than localhost, 127.0.0.1 or ::1, and when the key holds anything but printable ASCII characters without spaces (such as a space or a line break left at its end); the message never repeats the key. Redirects are never followed, so the header is never sent to another address. The library never reads a key from a file or the environment.

## What this does not do

- This client has no booking, payment or account function. Booking happens on the website, [One Booking Online](https://onebookingonline.com), through the links in each result.
- No automatic retries, no waiting, no loops over dates or pages, no caching.
- It does not read keys or settings from files or the environment.

## Development

The official Rust images are all you need:

```bash
docker run --rm -v "$PWD":/w -w /w rust:1.85 bash -c 'rustup component add clippy rustfmt && cargo fmt --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked && cargo build --examples --locked'
```

CI runs the same steps in the `rust:1.85` and `rust:1.90` images. `Cargo.toml` asks for reqwest 0.12.28, serde 1.0.229 and serde_json 1.0.157 or newer within the same major version, so the crate fits beside the versions your other dependencies need. The committed `Cargo.lock`, which resolves for Rust 1.85, keeps our own builds exact when used with `--locked`.

The tests start a mock MCP server on 127.0.0.1, written by hand on a Tokio `TcpListener`, that answers from invented fixtures in `tests/fixtures`; they never reach the real server. `examples/live_search.rs` makes one real live price search: `cargo build --examples` compiles it, and it is run by hand only.

## Licence

MIT. See `LICENSE`.
