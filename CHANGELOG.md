# Changelog

## 0.1.0

First release.

- `Client`, built with `Client::builder()`: one `async fn` for each of the 14 public search tools of the MCP server, each taking a params struct, plus `call_tool`, `list_tools`, `initialize` and `ping`.
- Result structs with `Option` fields. Unknown fields are ignored, missing ones are `None`, a field whose JSON type changes is `None` instead of failing the call, and every result keeps the structured answer in `raw`. `lenient::field` gives your own serde types the same tolerance.
- Errors as `Error` with `Tool`, `Transport` and `Config`, carrying `code`, `is_retryable` and `retry_after`; the codes are constants in `codes`. Nothing retries or waits.
- Optional personal key sent in `X-OBO-Key`: refused over plain http to a remote host and when it holds anything but printable ASCII characters without spaces, never shown by `Debug` or in an error text.
- Redirects are never followed, answers are capped at 8 MB, and the timeout bounds the whole call including the body. `ClientBuilder::http_client_builder` takes your own `reqwest::ClientBuilder` (proxy, TLS roots, default headers); the crate turns redirects off on it and sets its connect timeout. Built on reqwest 0.12 with rustls, no OpenSSL. The crate asks for reqwest 0.12.28, serde 1.0.229 and serde_json 1.0.157 or newer within the same major version; the committed `Cargo.lock`, used with `--locked`, keeps our own builds and CI exact.
- `examples/quickstart.rs` (run by a test against the mock) and `examples/live_search.rs` (compiled, run by hand only).
- A test suite that runs against an in-repo mock server.
