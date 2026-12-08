//! The client and its builder.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{HeaderValue, ACCEPT, CONTENT_TYPE, RETRY_AFTER, USER_AGENT};
use reqwest::Url;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::error::{codes, ConfigError, Error, Info, ToolError, TransportError};
use crate::params::*;
use crate::results::*;
use crate::{
    DEFAULT_BASE_URL, DEFAULT_MAX_RESPONSE_BYTES, DEFAULT_SOURCE_CONTEXT, DEFAULT_TIMEOUT,
    DEFAULT_USER_AGENT, PROTOCOL_VERSIONS, VERSION,
};

/// A client of the OBO Travel public MCP server: read only hotel search.
///
/// Every function sends exactly one HTTP request: nothing is sent twice,
/// nothing waits, nothing loops over dates or pages. Redirects are never
/// followed and answers are capped (8 MB by default). The timeout bounds the
/// whole call, from sending to the last byte of the body; dropping the
/// future ends the call and closes its connection.
///
/// A client is cheap to clone and safe to share between tasks. It runs on
/// reqwest, which needs a Tokio runtime (1.x, with I/O and time enabled):
/// call it from inside one.
///
/// Results carry links to the website (`booking_url`, `hotel_url`,
/// `search_url`, `planner_url`): pass them on exactly as received.
#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

struct Inner {
    base_url: String,
    endpoint: Url,
    api_key: Option<String>,
    timeout: Duration,
    user_agent: Option<String>,
    source_context: Option<String>,
    max_response_bytes: u64,
    http: reqwest::Client,
    ids: AtomicU64,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let inner = &self.inner;
        f.debug_struct("Client")
            .field("base_url", &inner.base_url)
            .field("api_key", &key_state(inner.api_key.is_some()))
            .field("timeout", &inner.timeout)
            .field("user_agent", &inner.user_agent)
            .field("source_context", &inner.source_context)
            .field("max_response_bytes", &inner.max_response_bytes)
            .finish()
    }
}

/// Builds a [`Client`]. Every setting has a default; `build()` checks them.
pub struct ClientBuilder {
    base_url: String,
    api_key: Option<String>,
    timeout: Duration,
    user_agent: Option<String>,
    source_context: Option<String>,
    max_response_bytes: u64,
    http_client_builder: Option<reqwest::ClientBuilder>,
}

impl fmt::Debug for ClientBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientBuilder")
            .field("base_url", &self.base_url)
            .field("api_key", &key_state(self.api_key.is_some()))
            .field("timeout", &self.timeout)
            .field("user_agent", &self.user_agent)
            .field("source_context", &self.source_context)
            .field("max_response_bytes", &self.max_response_bytes)
            .field(
                "http_client_builder",
                &self.http_client_builder.as_ref().map(|_| "yours"),
            )
            .finish()
    }
}

fn key_state(set: bool) -> &'static str {
    if set {
        "set"
    } else {
        "none"
    }
}

impl Default for ClientBuilder {
    fn default() -> Self {
        ClientBuilder {
            base_url: DEFAULT_BASE_URL.to_string(),
            api_key: None,
            timeout: DEFAULT_TIMEOUT,
            user_agent: Some(DEFAULT_USER_AGENT.to_string()),
            source_context: Some(DEFAULT_SOURCE_CONTEXT.to_string()),
            max_response_bytes: DEFAULT_MAX_RESPONSE_BYTES,
            http_client_builder: None,
        }
    }
}

impl ClientBuilder {
    /// The MCP endpoint, `https://onebookingonline.com/mcp` by default.
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// The optional personal key, sent as the `X-OBO-Key` header. An empty
    /// key counts as none. `build()` refuses it over plain http to a host
    /// other than localhost, 127.0.0.1 or ::1, and when it holds anything
    /// but printable ASCII characters without spaces (such as a space or a
    /// line break at its end).
    pub fn api_key(mut self, api_key: impl Into<String>) -> Self {
        let key = api_key.into();
        self.api_key = if key.is_empty() { None } else { Some(key) };
        self
    }

    /// The time one call may take, from sending to the last byte of the
    /// answer. 30 seconds by default. It is also the connect timeout of the
    /// HTTP client this crate builds.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The User-Agent header, `obo-travel-rust/0.1.0` by default. `None`
    /// sends no User-Agent header at all: reqwest adds none of its own.
    pub fn user_agent(mut self, user_agent: Option<&str>) -> Self {
        self.user_agent = user_agent.map(str::to_string);
        self
    }

    /// What `get_booking_link` sends as `source_context` when the call does
    /// not say, `github-rust` by default. `None` (or `Some("")`) sends none.
    pub fn source_context(mut self, source_context: Option<&str>) -> Self {
        self.source_context = source_context.filter(|s| !s.is_empty()).map(str::to_string);
        self
    }

    /// The largest answer the client reads, 8 MB by default.
    pub fn max_response_bytes(mut self, max_response_bytes: u64) -> Self {
        self.max_response_bytes = max_response_bytes;
        self
    }

    /// Sends through a reqwest client built from your own
    /// `reqwest::ClientBuilder`, for a proxy or your own TLS roots. `build()`
    /// turns redirects off on it (`reqwest::redirect::Policy::none()`) and
    /// sets its connect timeout to the timeout of this builder, after your
    /// settings, so they cannot be overridden: the key header never follows
    /// a redirect, and any 3xx is an error. Your other settings (proxy, TLS
    /// roots, default headers, a cookie store if you enabled one) apply. The
    /// timeout of this builder still bounds each whole call. Without this,
    /// the crate builds its own client with redirects off, no cookie store
    /// and the connect timeout set to the timeout.
    pub fn http_client_builder(mut self, http_client_builder: reqwest::ClientBuilder) -> Self {
        self.http_client_builder = Some(http_client_builder);
        self
    }

    /// Checks the settings and builds the client. Nothing is sent.
    pub fn build(self) -> Result<Client, Error> {
        let endpoint = Url::parse(&self.base_url)
            .ok()
            .filter(|u| matches!(u.scheme(), "http" | "https") && u.host().is_some())
            .ok_or(ConfigError::config(
                "the base URL must be an http or https URL with a host",
            ))?;
        if let Some(key) = &self.api_key {
            if !key.bytes().all(|b| (b'!'..=b'~').contains(&b)) {
                return Err(ConfigError::config(
                    "the API key may hold only printable ASCII characters without spaces (is there a space or a line break at its end?)",
                )
                .into());
            }
            if endpoint.scheme() != "https" && !is_loopback(&endpoint) {
                return Err(ConfigError::config(
                    "an API key needs an https base URL (plain http is allowed only for localhost, 127.0.0.1 and ::1)",
                )
                .into());
            }
        }
        if let Some(agent) = &self.user_agent {
            if !agent.bytes().all(|b| (b' '..=b'~').contains(&b)) {
                return Err(ConfigError::config(
                    "the user agent may hold only visible ASCII characters",
                )
                .into());
            }
        }
        if self.timeout.is_zero() {
            return Err(ConfigError::config("the timeout must be more than zero").into());
        }
        if self.max_response_bytes == 0 {
            return Err(ConfigError::config("the response size cap must be more than zero").into());
        }
        let http = self
            .http_client_builder
            .unwrap_or_default()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(self.timeout)
            .build()
            .map_err(|_| ConfigError::config("the HTTP client could not be built"))?;
        Ok(Client {
            inner: Arc::new(Inner {
                base_url: self.base_url,
                endpoint,
                api_key: self.api_key,
                timeout: self.timeout,
                user_agent: self.user_agent,
                source_context: self.source_context,
                max_response_bytes: self.max_response_bytes,
                http,
                ids: AtomicU64::new(0),
            }),
        })
    }
}

/// localhost, 127.0.0.1 or ::1 (the URL parser writes IPv6 hosts in brackets).
fn is_loopback(url: &Url) -> bool {
    match url.host_str() {
        Some(host) => {
            host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "[::1]"
        }
        None => false,
    }
}

/// What [`Client::call_tool`] returns.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ToolResult {
    /// The tool's wire name.
    pub name: String,
    /// `result.structuredContent`, or the JSON object in the text content
    /// when that is missing, or an empty object.
    pub structured: Map<String, Value>,
    /// The text content parts joined by line breaks.
    pub text: String,
    /// `result._meta.correlation_id`; quote it when you report a problem.
    pub correlation_id: Option<String>,
    /// The whole JSON-RPC result object.
    pub raw: Value,
}

impl ToolResult {
    /// Reads `structured` as a type of your own. Use
    /// [`lenient::field`](crate::lenient::field) on its fields for the
    /// tolerance of this crate's own result types.
    pub fn decode<T: DeserializeOwned>(&self) -> Result<T, Error> {
        serde_json::from_value(Value::Object(self.structured.clone())).map_err(|_| unreadable())
    }
}

/// One HTTP answer, read whole and under the cap.
struct Answer {
    status: u16,
    body: Vec<u8>,
    retry_after: Option<Duration>,
}

impl Client {
    /// A builder with the defaults.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// The MCP endpoint.
    pub fn base_url(&self) -> &str {
        &self.inner.base_url
    }

    /// True when a personal key was given. The key itself is never exposed.
    pub fn has_api_key(&self) -> bool {
        self.inner.api_key.is_some()
    }

    /// What `get_booking_link` sends by default, `None` for none.
    pub fn source_context(&self) -> Option<&str> {
        self.inner.source_context.as_deref()
    }

    /// The time one call may take.
    pub fn timeout(&self) -> Duration {
        self.inner.timeout
    }

    // -----------------------------------------------------------------------
    // Protocol methods
    // -----------------------------------------------------------------------

    /// The optional MCP handshake with the newest protocol version. The
    /// server is stateless, so the tools work without it.
    pub async fn initialize(&self) -> Result<InitializeResult, Error> {
        self.initialize_with_version(PROTOCOL_VERSIONS[0]).await
    }

    /// The MCP handshake asking for a protocol version of
    /// [`PROTOCOL_VERSIONS`](crate::PROTOCOL_VERSIONS).
    pub async fn initialize_with_version(
        &self,
        protocol_version: &str,
    ) -> Result<InitializeResult, Error> {
        let params = json!({
            "protocolVersion": protocol_version,
            "capabilities": {},
            "clientInfo": {"name": "obo-travel-rust", "version": VERSION},
        });
        let (result, _) = self.rpc("initialize", Some(params)).await?;
        decode_result(result)
    }

    /// Checks that the server answers. It does not count against the limits.
    pub async fn ping(&self) -> Result<(), Error> {
        self.rpc("ping", None).await.map(|_| ())
    }

    /// The server's own tool list, each with its input schema.
    pub async fn list_tools(&self) -> Result<Vec<ServerTool>, Error> {
        let (mut result, _) = self.rpc("tools/list", None).await?;
        let tools = match result.remove("tools") {
            Some(Value::Array(tools)) => tools,
            _ => return Ok(Vec::new()),
        };
        let mut out = Vec::new();
        for tool in tools {
            if let Value::Object(tool) = tool {
                let tool: ServerTool = decode_result(tool)?;
                if tool.name.as_deref().is_some_and(|n| !n.is_empty()) {
                    out.push(tool);
                }
            }
        }
        Ok(out)
    }

    /// Calls any tool by name with a JSON object of arguments (`null` counts
    /// as an empty object), sent as given. A tool answer with `isError: true`
    /// is an [`Error::Tool`]. Arguments that are not an object, or an empty
    /// name, give [`Error::Config`] and nothing is sent.
    pub async fn call_tool(&self, name: &str, arguments: Value) -> Result<ToolResult, Error> {
        if name.is_empty() {
            return Err(ConfigError::arguments("the tool name is empty").into());
        }
        let arguments = match arguments {
            Value::Object(map) => map,
            Value::Null => Map::new(),
            _ => {
                return Err(
                    ConfigError::arguments("the tool arguments must be a JSON object").into(),
                )
            }
        };
        let params = json!({"name": name, "arguments": arguments});
        let (result, retry_after) = self.rpc("tools/call", Some(params)).await?;

        let text = match result.get("content") {
            Some(Value::Array(parts)) => parts
                .iter()
                .filter(|p| p.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };
        let structured = match result.get("structuredContent") {
            Some(Value::Object(map)) => map.clone(),
            _ => match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(map)) => map,
                _ => Map::new(),
            },
        };
        let correlation_id = result
            .get("_meta")
            .and_then(|m| m.get("correlation_id"))
            .and_then(Value::as_str)
            .map(str::to_string);
        if result.get("isError").and_then(Value::as_bool) == Some(true) {
            return Err(self
                .tool_error(structured.get("error"), correlation_id, retry_after)
                .into());
        }
        Ok(ToolResult {
            name: name.to_string(),
            structured,
            text,
            correlation_id,
            raw: Value::Object(result),
        })
    }

    // -----------------------------------------------------------------------
    // Catalogue tools: they answer from data the site already holds
    // -----------------------------------------------------------------------

    /// Finds places by name or point, each with a destination id. Without a
    /// query it lists covered cities. A landmark lookup can count as one
    /// live call.
    pub async fn search_destinations(
        &self,
        params: &SearchDestinationsParams,
    ) -> Result<DestinationSearch, Error> {
        let structured = self
            .call_tool("search_destinations", to_args(params)?)
            .await?
            .structured;
        // Without a query the server lists covered cities under "destinations".
        let mut shaped = structured.clone();
        if !shaped.contains_key("candidates") {
            if let Some(list @ Value::Array(_)) = shaped.get("destinations").cloned() {
                shaped.insert("candidates".into(), list);
            }
        }
        let mut result: DestinationSearch =
            serde_json::from_value(Value::Object(shaped)).map_err(|_| unreadable())?;
        result.raw = Value::Object(structured);
        Ok(result)
    }

    /// The static details of one hotel.
    pub async fn get_hotel_details(
        &self,
        params: &GetHotelDetailsParams,
    ) -> Result<HotelDetails, Error> {
        self.tool("get_hotel_details", to_args(params)?).await
    }

    /// Destination ideas for a theme; without one, the themes.
    pub async fn get_trip_ideas(&self, params: &GetTripIdeasParams) -> Result<TripIdeas, Error> {
        self.tool("get_trip_ideas", to_args(params)?).await
    }

    /// The hotels of one brand with from prices.
    pub async fn list_brand_hotels(
        &self,
        params: &ListBrandHotelsParams,
    ) -> Result<BrandHotels, Error> {
        self.tool("list_brand_hotels", to_args(params)?).await
    }

    /// The lowest priced upcoming weekends of a place. The totals are
    /// indicative, from tracked prices: confirm them with a live search.
    pub async fn find_cheapest_weekends(
        &self,
        params: &FindCheapestWeekendsParams,
    ) -> Result<Weekends, Error> {
        self.tool("find_cheapest_weekends", to_args(params)?).await
    }

    /// A link to book on the website; pass it on exactly as received. When
    /// `params.source_context` is `None` the client's own is sent (see
    /// [`ClientBuilder::source_context`]); `Some("")` sends none.
    pub async fn get_booking_link(
        &self,
        params: &GetBookingLinkParams,
    ) -> Result<BookingLink, Error> {
        let mut args = to_args(params)?;
        if let Value::Object(map) = &mut args {
            match map.get("source_context") {
                None => {
                    if let Some(default) = &self.inner.source_context {
                        map.insert("source_context".into(), Value::from(default.as_str()));
                    }
                }
                Some(Value::String(s)) if s.is_empty() => {
                    map.remove("source_context");
                }
                Some(_) => {}
            }
        }
        self.tool("get_booking_link", args).await
    }

    // -----------------------------------------------------------------------
    // Live tools: each call runs a live price search and counts against the
    // live limits
    // -----------------------------------------------------------------------

    /// A live hotel search, one page per call. For the next page call it
    /// again yourself with `offset` set to the result's `next_offset`.
    pub async fn search_hotels(&self, params: &SearchHotelsParams) -> Result<HotelSearch, Error> {
        self.tool("search_hotels", to_args(params)?).await
    }

    /// The live room offers of one hotel. Offer ids expire after about 30 minutes.
    pub async fn get_hotel_offers(
        &self,
        params: &GetHotelOffersParams,
    ) -> Result<HotelOffers, Error> {
        self.tool("get_hotel_offers", to_args(params)?).await
    }

    /// Checks one offer live: confirmed price, cancellation and payment terms.
    pub async fn get_offer_policies(
        &self,
        params: &GetOfferPoliciesParams,
    ) -> Result<OfferPolicies, Error> {
        self.tool("get_offer_policies", to_args(params)?).await
    }

    /// Live nightly prices of one hotel.
    pub async fn get_price_calendar(
        &self,
        params: &GetPriceCalendarParams,
    ) -> Result<PriceCalendar, Error> {
        self.tool("get_price_calendar", to_args(params)?).await
    }

    /// Low priced short stays coming up in a place.
    pub async fn find_deals(&self, params: &FindDealsParams) -> Result<Deals, Error> {
        self.tool("find_deals", to_args(params)?).await
    }

    /// Stays that fit a total budget for the whole stay.
    pub async fn plan_trips(&self, params: &PlanTripsParams) -> Result<TripPlan, Error> {
        self.tool("plan_trips", to_args(params)?).await
    }

    /// Compares 2 to 4 hotels for the same stay.
    pub async fn compare_hotels(
        &self,
        params: &CompareHotelsParams,
    ) -> Result<HotelComparison, Error> {
        self.tool("compare_hotels", to_args(params)?).await
    }

    /// The lowest priced dates inside a window, for a hotel or a destination.
    pub async fn search_flexible_dates(
        &self,
        params: &SearchFlexibleDatesParams,
    ) -> Result<FlexibleDates, Error> {
        self.tool("search_flexible_dates", to_args(params)?).await
    }

    // -----------------------------------------------------------------------
    // Plumbing
    // -----------------------------------------------------------------------

    async fn tool<R: DeserializeOwned + WithRaw>(
        &self,
        name: &str,
        arguments: Value,
    ) -> Result<R, Error> {
        decode_result(self.call_tool(name, arguments).await?.structured)
    }

    /// Sends one JSON-RPC request and returns its result object.
    async fn rpc(
        &self,
        method: &str,
        params: Option<Value>,
    ) -> Result<(Map<String, Value>, Option<Duration>), Error> {
        let id = self.inner.ids.fetch_add(1, Ordering::Relaxed) + 1;
        let mut message = json!({"jsonrpc": "2.0", "id": id, "method": method});
        if let Some(params) = params {
            message["params"] = params;
        }
        let answer = self.post(message.to_string().into_bytes()).await?;

        if answer.status == 202 || answer.body.iter().all(u8::is_ascii_whitespace) {
            return Err(invalid_response(
                "the server sent no answer to a request",
                answer.status,
            ));
        }
        let mut payload = match serde_json::from_slice::<Value>(&answer.body) {
            Ok(Value::Object(map)) => map,
            _ => {
                return Err(invalid_response(
                    "the server answered with invalid JSON",
                    answer.status,
                ))
            }
        };
        if let Some(Value::Object(error)) = payload.get("error") {
            return Err(self.rpc_error(error, None, answer.retry_after).into());
        }
        match payload.remove("result") {
            Some(Value::Object(result)) => Ok((result, answer.retry_after)),
            _ => Err(invalid_response(
                "the server answer has no result object",
                answer.status,
            )),
        }
    }

    /// One HTTP request. Every failure becomes a fixed text; no underlying
    /// error is kept.
    async fn post(&self, body: Vec<u8>) -> Result<Answer, Error> {
        let inner = &self.inner;
        let mut request = inner
            .http
            .post(inner.endpoint.clone())
            .timeout(inner.timeout)
            .header(CONTENT_TYPE, "application/json")
            .header(ACCEPT, "application/json")
            .body(body);
        if let Some(agent) = &inner.user_agent {
            request = request.header(USER_AGENT, agent.as_str());
        }
        if let Some(key) = &inner.api_key {
            let mut value = HeaderValue::from_str(key)
                .map_err(|_| ConfigError::config("the API key is not a valid header value"))?;
            value.set_sensitive(true);
            request = request.header("X-OBO-Key", value);
        }

        let mut response = request.send().await.map_err(network_error)?;
        let status = response.status().as_u16();
        if (300..400).contains(&status) {
            return Err(transport(
                Info {
                    status: Some(status),
                    ..Info::new(
                        codes::REDIRECT,
                        format!(
                            "the server answered with a redirect (HTTP {status}); redirects are not followed"
                        ),
                    )
                },
            ));
        }
        if status == 401 {
            return Err(transport(Info {
                status: Some(status),
                ..Info::new(
                    codes::INVALID_API_KEY,
                    "the server did not accept the API key (HTTP 401)",
                )
            }));
        }
        let retry_after = response
            .headers()
            .get(RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(seconds_from_text);

        let cap = inner.max_response_bytes;
        if response.content_length().is_some_and(|n| n > cap) {
            return Err(self.too_large(status));
        }
        let mut data: Vec<u8> = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network_error)? {
            if (data.len() + chunk.len()) as u64 > cap {
                return Err(self.too_large(status));
            }
            data.extend_from_slice(&chunk);
        }

        if !(200..300).contains(&status) {
            return Err(self.http_error(status, &data, retry_after).into());
        }
        Ok(Answer {
            status,
            body: data,
            retry_after,
        })
    }

    fn too_large(&self, status: u16) -> Error {
        transport(Info {
            status: Some(status),
            ..Info::new(
                codes::RESPONSE_TOO_LARGE,
                format!(
                    "the server answer is larger than {} bytes",
                    self.inner.max_response_bytes
                ),
            )
        })
    }

    /// Hides the key, should a server ever repeat it.
    fn hide(&self, text: &str) -> String {
        match &self.inner.api_key {
            Some(key) => text.replace(key.as_str(), "[hidden]"),
            None => text.to_string(),
        }
    }

    fn hide_value(&self, value: &mut Value) {
        match value {
            Value::String(s) => {
                if let Some(key) = &self.inner.api_key {
                    if s.contains(key.as_str()) {
                        *s = s.replace(key.as_str(), "[hidden]");
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|v| self.hide_value(v)),
            Value::Object(map) => map.values_mut().for_each(|v| self.hide_value(v)),
            _ => {}
        }
    }

    fn hidden_object(&self, value: Option<&Value>) -> Map<String, Value> {
        match value {
            Some(Value::Object(map)) => {
                let mut value = Value::Object(map.clone());
                self.hide_value(&mut value);
                match value {
                    Value::Object(map) => map,
                    _ => Map::new(),
                }
            }
            _ => Map::new(),
        }
    }

    fn tool_error(
        &self,
        error: Option<&Value>,
        correlation_id: Option<String>,
        retry_after_header: Option<Duration>,
    ) -> ToolError {
        let empty = Map::new();
        let error = match error {
            Some(Value::Object(map)) => map,
            _ => &empty,
        };
        let sent_code = text_of(error, "code").unwrap_or(codes::UNKNOWN_ERROR);
        let code = self.hide(sent_code);
        let details = self.hidden_object(error.get("details"));
        let message = text_of(error, "message").unwrap_or("the tool returned an error");
        ToolError(Box::new(Info {
            retryable: error
                .get("retryable")
                .and_then(Value::as_bool)
                .unwrap_or_else(|| codes::is_retryable(sent_code)),
            suggested_action: error
                .get("suggested_action")
                .and_then(Value::as_str)
                .map(|s| self.hide(s)),
            retry_after: details
                .get("retry_after_seconds")
                .and_then(seconds_from_json)
                .or(retry_after_header),
            details,
            correlation_id: correlation_id.map(|id| self.hide(&id)),
            ..Info::new(&code, self.hide(message))
        }))
    }

    fn rpc_error(
        &self,
        error: &Map<String, Value>,
        status: Option<u16>,
        retry_after_header: Option<Duration>,
    ) -> TransportError {
        let rpc_code = error.get("code").and_then(Value::as_i64);
        let message = self.hide(text_of(error, "message").unwrap_or("JSON-RPC error"));
        let data = self.hidden_object(error.get("data"));
        let retry_after = data
            .get("retry_after_seconds")
            .and_then(seconds_from_json)
            .or(retry_after_header);
        let code = text_of(&data, "code")
            .unwrap_or(codes::RPC_ERROR)
            .to_string();
        let retryable = code == codes::RATE_LIMITED || status.is_some_and(|s| s >= 500);
        TransportError(Box::new(Info {
            retryable,
            status,
            rpc_code,
            retry_after,
            details: data,
            ..Info::new(&code, message)
        }))
    }

    /// A non 2xx answer. Its body counts as JSON-RPC only with a "jsonrpc"
    /// member or an integer error code.
    fn http_error(
        &self,
        status: u16,
        body: &[u8],
        retry_after: Option<Duration>,
    ) -> TransportError {
        if let Ok(Value::Object(payload)) = serde_json::from_slice::<Value>(body) {
            if let Some(Value::Object(error)) = payload.get("error") {
                let integer_code = error.get("code").is_some_and(Value::is_i64);
                if payload.contains_key("jsonrpc") || integer_code {
                    return self.rpc_error(error, Some(status), retry_after);
                }
            }
        }
        let (code, message, retryable) = match status {
            503 => (
                codes::UNAVAILABLE,
                "the server is unavailable (HTTP 503)".to_string(),
                true,
            ),
            429 => (
                codes::RATE_LIMITED,
                "too many requests (HTTP 429)".to_string(),
                true,
            ),
            _ => (
                codes::HTTP_ERROR,
                format!("HTTP {status} from the server"),
                status >= 500,
            ),
        };
        TransportError(Box::new(Info {
            retryable,
            status: Some(status),
            retry_after,
            ..Info::new(code, message)
        }))
    }
}

fn to_args<P: Serialize>(params: &P) -> Result<Value, Error> {
    match serde_json::to_value(params) {
        Ok(value @ Value::Object(_)) => Ok(value),
        _ => Err(
            ConfigError::arguments("the arguments could not be written as a JSON object").into(),
        ),
    }
}

fn decode_result<R: DeserializeOwned + WithRaw>(
    structured: Map<String, Value>,
) -> Result<R, Error> {
    let raw = Value::Object(structured);
    let mut result: R = serde_json::from_value(raw.clone()).map_err(|_| unreadable())?;
    result.set_raw(raw);
    Ok(result)
}

fn unreadable() -> Error {
    transport(Info::new(
        codes::INVALID_RESPONSE,
        "the server answer could not be read as a result",
    ))
}

fn invalid_response(message: &str, status: u16) -> Error {
    transport(Info {
        status: Some(status),
        ..Info::new(codes::INVALID_RESPONSE, message)
    })
}

fn transport(info: Info) -> Error {
    Error::Transport(TransportError(Box::new(info)))
}

/// The underlying error is dropped on purpose: its text can repeat request
/// details. Only the kind of failure is kept.
fn network_error(e: reqwest::Error) -> Error {
    let info = if e.is_timeout() {
        Info::new(codes::TIMEOUT, "the request timed out (timeout)")
    } else if e.is_connect() {
        Info::new(codes::NETWORK_ERROR, "could not reach the server (connect)")
    } else {
        Info::new(codes::NETWORK_ERROR, "the request failed (request)")
    };
    transport(Info {
        retryable: true,
        ..info
    })
}

fn text_of<'a>(map: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    map.get(name)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// Whole seconds from a JSON number or a numeric string.
fn seconds_from_json(value: &Value) -> Option<Duration> {
    let n = match value {
        Value::Number(n) => n
            .as_u64()
            .or_else(|| n.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }?;
    (n <= 1_000_000_000).then(|| Duration::from_secs(n))
}

/// Whole seconds from a Retry-After header; an HTTP date is ignored.
fn seconds_from_text(text: &str) -> Option<Duration> {
    let n: u64 = text.trim().parse().ok()?;
    (n <= 1_000_000_000).then(|| Duration::from_secs(n))
}
