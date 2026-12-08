//! A client for the OBO Travel public MCP server, a read only hotel search
//! service run by One Booking Online.
//!
//! One `async fn` for each of the 14 public search tools, each taking a
//! params struct and returning a typed result, plus
//! [`Client::call_tool`], [`Client::list_tools`], [`Client::initialize`] and
//! [`Client::ping`].
//!
//! ```no_run
//! use obo_travel::{Client, FindCheapestWeekendsParams, SearchDestinationsParams};
//!
//! # async fn run() -> Result<(), obo_travel::Error> {
//! let client = Client::builder().build()?;
//! let found = client
//!     .search_destinations(&SearchDestinationsParams::query("Lisbon"))
//!     .await?;
//! if let Some(place) = found.candidates.first() {
//!     let weekends = client
//!         .find_cheapest_weekends(&FindCheapestWeekendsParams {
//!             destination_id: place.destination_id.clone(),
//!             weeks: Some(8),
//!             ..Default::default()
//!         })
//!         .await?;
//!     for weekend in &weekends.weekends {
//!         // Indicative totals from tracked prices: confirm with a live search.
//!         println!("{:?} {}", weekend.check_in, weekend.price.clone().unwrap_or_default());
//!     }
//! }
//! # Ok(())
//! # }
//! ```
//!
//! Every function sends exactly one HTTP request. Nothing retries, nothing
//! waits, nothing loops over dates or pages. Redirects are never followed and
//! answers are capped at 8 MB. This client has no booking, payment or account
//! function: booking happens on the website, through the links in each
//! result. Pass those links on exactly as received.
//!
//! The crate runs on reqwest (re-exported as [`reqwest`]), which needs a
//! Tokio runtime: call the client from inside one.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod client;
mod error;
pub mod lenient;
mod params;
mod results;

use std::time::Duration;

pub use client::{Client, ClientBuilder, ToolResult};
pub use error::{codes, ConfigError, Error, ToolError, TransportError};
pub use params::*;
pub use results::*;

/// The HTTP client crate this one runs on;
/// [`ClientBuilder::http_client_builder`] takes a `reqwest::ClientBuilder`
/// of this version.
pub use reqwest;

/// The version of this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The public MCP endpoint.
pub const DEFAULT_BASE_URL: &str = "https://onebookingonline.com/mcp";

/// What `get_booking_link` sends as `source_context` unless told otherwise.
pub const DEFAULT_SOURCE_CONTEXT: &str = "github-rust";

/// The default User-Agent header.
pub const DEFAULT_USER_AGENT: &str = concat!("obo-travel-rust/", env!("CARGO_PKG_VERSION"));

/// The largest answer the client reads by default: 8 MB.
pub const DEFAULT_MAX_RESPONSE_BYTES: u64 = 8 * 1024 * 1024;

/// The time one call may take by default.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// The MCP protocol versions the server speaks, newest first.
pub const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// The 14 public tools this client has a function for, by their wire name.
pub const TOOL_NAMES: [&str; 14] = [
    "search_destinations",
    "search_hotels",
    "get_hotel_details",
    "get_hotel_offers",
    "get_offer_policies",
    "get_price_calendar",
    "find_deals",
    "plan_trips",
    "get_trip_ideas",
    "list_brand_hotels",
    "compare_hotels",
    "search_flexible_dates",
    "find_cheapest_weekends",
    "get_booking_link",
];

const LIVE_TOOLS: [&str; 8] = [
    "search_hotels",
    "get_hotel_offers",
    "get_offer_policies",
    "get_price_calendar",
    "find_deals",
    "plan_trips",
    "compare_hotels",
    "search_flexible_dates",
];

/// True when a tool runs a live price search, which counts against the live
/// limits. The other tools answer from data the site already holds (a
/// landmark lookup in `search_destinations` can still count as one live call).
pub fn is_live_tool(name: &str) -> bool {
    LIVE_TOOLS.contains(&name)
}
