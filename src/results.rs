//! The result types.
//!
//! They describe the fields known today. Unknown fields are ignored, missing
//! fields keep their default (`None`, an empty list or map), a field whose
//! JSON type changes keeps its default instead of failing the call (see
//! [`lenient`](crate::lenient)), and every top level result keeps the
//! untouched structured answer in `raw`. Read new server fields from there.
//!
//! Results carry links to the website (`booking_url`, `hotel_url`,
//! `search_url`, `planner_url`): pass them on exactly as received.

use std::collections::BTreeMap;
use std::fmt;

use serde::de::{Deserializer, Error as _};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::lenient::Loose;

/// The JSON name of a field: its own name, or the one given after `=`.
macro_rules! wire {
    ($field:ident) => {
        stringify!($field)
    };
    ($field:ident $wire:literal) => {
        $wire
    };
}

/// A struct whose every field is read leniently. It reads only from a JSON
/// object (never from an array, as derived serde structs would); each field
/// is read with [`Loose`], so a value of the wrong JSON type gives the
/// field's default.
macro_rules! part {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $( $(#[$fmeta:meta])* pub $field:ident : $ty:ty $(= $wire:literal)?, )*
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Default, PartialEq)]
        #[non_exhaustive]
        pub struct $name {
            $( $(#[$fmeta])* pub $field: $ty, )*
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                #[allow(unused_mut, unused_variables)]
                let mut map = object(deserializer)?;
                Ok($name {
                    $( $field: Loose::from_loose(take(&mut map, wire!($field $($wire)?))), )*
                })
            }
        }
    };
}

/// A top level result: lenient fields plus `raw`, the structured answer.
macro_rules! top {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $( $(#[$fmeta:meta])* pub $field:ident : $ty:ty $(= $wire:literal)?, )*
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Default, PartialEq)]
        #[non_exhaustive]
        pub struct $name {
            $( $(#[$fmeta])* pub $field: $ty, )*
            /// The structured answer exactly as received.
            pub raw: Value,
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let mut map = object(deserializer)?;
                Ok($name {
                    $( $field: Loose::from_loose(take(&mut map, wire!($field $($wire)?))), )*
                    raw: Value::Null,
                })
            }
        }

        impl crate::results::WithRaw for $name {
            fn set_raw(&mut self, raw: Value) {
                self.raw = raw;
            }
        }
    };
}

fn object<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Map<String, Value>, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Object(map) => Ok(map),
        _ => Err(D::Error::custom("expected a JSON object")),
    }
}

fn take(map: &mut Map<String, Value>, name: &str) -> Value {
    map.remove(name).unwrap_or(Value::Null)
}

/// A result that keeps its raw answer.
pub(crate) trait WithRaw {
    fn set_raw(&mut self, raw: Value);
}

// ---------------------------------------------------------------------------
// Protocol results
// ---------------------------------------------------------------------------

top! {
    /// One tool as `tools/list` describes it.
    pub struct ServerTool {
        /// The tool's wire name.
        pub name: Option<String>,
        /// What the tool does, in the server's words.
        pub description: Option<String>,
        /// The JSON schema of its arguments.
        pub input_schema: Option<Value> = "inputSchema",
    }
}

part! {
    /// The server's name and version.
    pub struct ServerInfo {
        /// The server's name.
        pub name: Option<String>,
        /// The server's version.
        pub version: Option<String>,
    }
}

top! {
    /// What [`Client::initialize`](crate::Client::initialize) returns.
    pub struct InitializeResult {
        /// The protocol version the server chose.
        pub protocol_version: Option<String> = "protocolVersion",
        /// The server's name and version.
        pub server_info: Option<ServerInfo> = "serverInfo",
        /// Instructions for an assistant.
        pub instructions: Option<String>,
        /// The server's capabilities.
        pub capabilities: Option<Value>,
    }
}

// ---------------------------------------------------------------------------
// Shared parts
// ---------------------------------------------------------------------------

part! {
    /// An amount in a currency. Its `Display` gives such as `300 USD`, or
    /// nothing without an amount.
    pub struct Money {
        /// The amount.
        pub amount: Option<f64>,
        /// ISO 4217.
        pub currency: Option<String>,
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.amount, self.currency.as_deref()) {
            (None, _) => Ok(()),
            (Some(amount), Some(currency)) if !currency.is_empty() => {
                write!(f, "{amount} {currency}")
            }
            (Some(amount), _) => write!(f, "{amount}"),
        }
    }
}

part! {
    /// A charge not in the total, such as a city tax paid at the property.
    pub struct ExtraCharge {
        /// What it is.
        pub name: Option<String>,
        /// How much.
        pub amount: Option<Money>,
        /// Where it is paid, such as at the property.
        pub payable_at: Option<String>,
    }
}

part! {
    /// The price block used across results. Its `Display` gives the total,
    /// such as `300 USD`, or nothing when there is none.
    pub struct Price {
        /// The total for the stay.
        pub total: Option<Money>,
        /// The price per night.
        pub nightly: Option<Money>,
        /// The total in USD.
        pub total_usd: Option<f64>,
        /// The price per night in USD.
        pub nightly_usd: Option<f64>,
        /// `None` when unknown.
        pub taxes_included: Option<bool>,
        /// `None` when unknown.
        pub fees_included: Option<bool>,
        /// Charges not in the total.
        pub extra_charges: Vec<ExtraCharge>,
        /// What the total includes, in words.
        pub inclusions_note: Option<String>,
    }
}

impl fmt::Display for Price {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.total {
            Some(total) => total.fmt(f),
            None => Ok(()),
        }
    }
}

part! {
    /// How old a price is.
    pub struct Freshness {
        /// When the price was quoted.
        pub quoted_at: Option<String>,
        /// Its age in seconds.
        pub age_seconds: Option<f64>,
        /// `live` or `cache`.
        pub source: Option<String>,
    }
}

part! {
    /// A guest rating.
    pub struct GuestRating {
        /// The score.
        pub score: Option<f64>,
        /// The number of ratings.
        pub count: Option<u64>,
    }
}

part! {
    /// A hotel named in a result.
    pub struct HotelRef {
        /// The hotel id; pass it back exactly as received.
        pub hotel_id: Option<String>,
        /// The hotel name.
        pub name: Option<String>,
    }
}

part! {
    /// One step of a cancellation fee schedule.
    pub struct Penalty {
        /// From when the fee applies.
        pub from: Option<String>,
        /// The fee.
        pub amount: Option<Money>,
    }
}

part! {
    /// The cancellation terms of an offer.
    pub struct Cancellation {
        /// The kind of terms.
        pub kind: Option<String>,
        /// The free cancellation deadline.
        pub deadline: Option<String>,
        /// The terms in words.
        pub label: Option<String>,
        /// The fee schedule.
        pub penalties: Vec<Penalty>,
        /// Whether the offer can be cancelled for a refund.
        pub refundable: Option<bool>,
    }
}

part! {
    /// When an offer is paid.
    pub struct Payment {
        /// `pay_now` or `reserve_now_pay_later`.
        pub timing: Option<String>,
        /// When the charge is made.
        pub charge_at: Option<String>,
        /// The terms in words.
        pub note: Option<String>,
    }
}

part! {
    /// The availability of an offer.
    pub struct Availability {
        /// `available`, `on_request` or `limited`.
        pub status: Option<String>,
        /// Rooms left, when known.
        pub rooms_left: Option<u32>,
    }
}

part! {
    /// Why a result ranks where it does.
    pub struct Recommendation {
        /// The score.
        pub score: Option<f64>,
        /// The ranking mode.
        pub mode: Option<String>,
        /// The reasons, in words.
        pub reasons: Vec<String>,
    }
}

// ---------------------------------------------------------------------------
// search_destinations
// ---------------------------------------------------------------------------

part! {
    /// One place that matches.
    pub struct DestinationCandidate {
        /// Pass it to the next call as `destination_id`.
        pub destination_id: Option<String>,
        /// The name.
        pub name: Option<String>,
        /// `city`, `hotel`, `airport`, `landmark`, `region` or `neighbourhood` (sent as `type`).
        pub kind: Option<String> = "type",
        /// The city.
        pub city: Option<String>,
        /// The region.
        pub region: Option<String>,
        /// The country.
        pub country: Option<String>,
        /// ISO 3166-1 alpha-2.
        pub country_code: Option<String>,
        /// Other names.
        pub aliases: Vec<String>,
        /// Latitude.
        pub latitude: Option<f64>,
        /// Longitude.
        pub longitude: Option<f64>,
        /// Distance from the point searched, in km.
        pub distance_km: Option<f64>,
        /// How well it matches, 0 to 1.
        pub confidence: Option<f64>,
        /// The number of hotels.
        pub hotel_count: Option<u64>,
        /// A search link on the website.
        pub search_url: Option<String>,
        /// The hotel id, for a hotel.
        pub hotel_id: Option<String>,
        /// The star rating, for a hotel.
        pub stars: Option<f64>,
    }
}

top! {
    /// The result of `search_destinations`. Without a query the server
    /// lists covered cities; they arrive in `candidates` too.
    pub struct DestinationSearch {
        /// The query.
        pub query: Option<String>,
        /// The query in English, when it was translated.
        pub translated_query: Option<String>,
        /// True when the list may be incomplete.
        pub incomplete: Option<bool>,
        /// The places that match.
        pub candidates: Vec<DestinationCandidate>,
        /// True when several places match equally.
        pub ambiguous: Option<bool>,
        /// The number of candidates.
        pub count: Option<u64>,
        /// A note.
        pub note: Option<String>,
    }
}

// ---------------------------------------------------------------------------
// search_hotels
// ---------------------------------------------------------------------------

part! {
    /// One hotel found by `search_hotels`.
    pub struct HotelResult {
        /// The hotel id; pass it back exactly as received.
        pub hotel_id: Option<String>,
        /// The name.
        pub name: Option<String>,
        /// The star rating.
        pub stars: Option<f64>,
        /// The city.
        pub city: Option<String>,
        /// The country.
        pub country: Option<String>,
        /// ISO 3166-1 alpha-2.
        pub country_code: Option<String>,
        /// Distance from the point searched, in km.
        pub distance_km: Option<f64>,
        /// The guest rating, when known.
        pub guest_rating: Option<GuestRating>,
        /// The lowest price for the stay.
        pub price: Option<Price>,
        /// The board of that price.
        pub board: Option<String>,
        /// The free cancellation deadline of that price.
        pub free_cancellation_until: Option<String>,
        /// True when a refundable rate exists.
        pub refundable_available: Option<bool>,
        /// True when a rate with breakfast exists.
        pub breakfast_available: Option<bool>,
        /// A link to book on the website.
        pub booking_url: Option<String>,
        /// The hotel page on the website.
        pub hotel_url: Option<String>,
        /// A photo.
        pub photo_url: Option<String>,
        /// How old the price is.
        pub freshness: Option<Freshness>,
        /// Why it ranks where it does.
        pub recommendation: Option<Recommendation>,
    }
}

top! {
    /// The result of `search_hotels`. `next_offset` is `None` on the last page.
    pub struct HotelSearch {
        /// One page of hotels.
        pub results: Vec<HotelResult>,
        /// The number of hotels found.
        pub total: Option<u64>,
        /// The offset of this page.
        pub offset: Option<u32>,
        /// The offset of the next page, `None` on the last.
        pub next_offset: Option<u32>,
        /// True when not every source answered in time.
        pub partial: Option<bool>,
        /// How old the prices are.
        pub freshness: Option<Freshness>,
        /// ISO 4217.
        pub currency: Option<String>,
        /// Nights of the stay.
        pub nights: Option<u32>,
        /// All results on the website.
        pub all_results_url: Option<String>,
        /// Arguments the server did not recognise.
        pub unrecognized_arguments: Vec<String>,
    }
}

// ---------------------------------------------------------------------------
// get_hotel_details
// ---------------------------------------------------------------------------

part! {
    /// A point on the map.
    pub struct Coordinates {
        /// Latitude.
        pub lat: Option<f64>,
        /// Longitude.
        pub lng: Option<f64>,
    }
}

part! {
    /// A room type of a hotel.
    pub struct HotelRoom {
        /// The name.
        pub name: Option<String>,
        /// The most guests.
        pub max_occupancy: Option<u32>,
    }
}

part! {
    /// The static details of a hotel.
    pub struct HotelInfo {
        /// The hotel id.
        pub hotel_id: Option<String>,
        /// The name.
        pub name: Option<String>,
        /// The star rating.
        pub stars: Option<f64>,
        /// The guest rating, when known.
        pub guest_rating: Option<GuestRating>,
        /// The address.
        pub address: Option<String>,
        /// The position.
        pub coordinates: Option<Coordinates>,
        /// The facilities.
        pub facilities: Vec<String>,
        /// The description.
        pub description: Option<String>,
        /// The number of photos.
        pub image_count: Option<u32>,
        /// The check-in time.
        pub check_in_time: Option<String>,
        /// The check-out time.
        pub check_out_time: Option<String>,
        /// The room types.
        pub rooms: Vec<HotelRoom>,
        /// The hotel page on the website.
        pub hotel_url: Option<String>,
    }
}

top! {
    /// The result of `get_hotel_details`.
    pub struct HotelDetails {
        /// The hotel.
        pub hotel: Option<HotelInfo>,
        /// A note.
        pub note: Option<String>,
    }
}

// ---------------------------------------------------------------------------
// get_hotel_offers
// ---------------------------------------------------------------------------

part! {
    /// One room offer. Its `offer_id` expires after about 30 minutes.
    pub struct RoomOffer {
        /// The offer id.
        pub offer_id: Option<String>,
        /// The room.
        pub room: Option<String>,
        /// The room name.
        pub room_name: Option<String>,
        /// The board.
        pub board: Option<String>,
        /// The meal plan.
        pub meal_plan: Option<String>,
        /// The price.
        pub price: Option<Price>,
        /// `None` when unknown.
        pub refundable: Option<bool>,
        /// The free cancellation deadline.
        pub free_cancellation_until: Option<String>,
        /// The cancellation terms.
        pub cancellation: Option<Cancellation>,
        /// When it is paid.
        pub payment: Option<Payment>,
        /// The availability.
        pub availability: Option<Availability>,
        /// How old the price is.
        pub freshness: Option<Freshness>,
        /// A link to book on the website.
        pub booking_url: Option<String>,
    }
}

part! {
    /// The lowest totals among the offers.
    pub struct OffersSummary {
        /// The lowest total.
        pub cheapest_total: Option<Money>,
        /// The lowest total with free cancellation.
        pub cheapest_refundable_total: Option<Money>,
    }
}

top! {
    /// The result of `get_hotel_offers`.
    pub struct HotelOffers {
        /// The hotel.
        pub hotel: Option<HotelRef>,
        /// The offers.
        pub offers: Vec<RoomOffer>,
        /// True when anything is available.
        pub available: Option<bool>,
        /// A link to the hotel on the website.
        pub booking_url: Option<String>,
        /// How old the prices are.
        pub freshness: Option<Freshness>,
        /// The lowest totals.
        pub summary: Option<OffersSummary>,
        /// When the offer ids expire.
        pub offer_expires_at: Option<String>,
    }
}

// ---------------------------------------------------------------------------
// get_offer_policies
// ---------------------------------------------------------------------------

part! {
    /// The price confirmed by a live check.
    pub struct ConfirmedPrice {
        /// The total.
        pub total_price: Option<f64>,
        /// The price per night.
        pub per_night: Option<f64>,
        /// ISO 4217.
        pub currency: Option<String>,
        /// The total in USD.
        pub total_price_usd: Option<f64>,
        /// The price per night in USD.
        pub per_night_usd: Option<f64>,
    }
}

part! {
    /// One step of a cancellation fee schedule. `kind` is `fixed`, `percent` or `nights`.
    pub struct PolicyPenalty {
        /// From when.
        pub from: Option<String>,
        /// Until when.
        pub to: Option<String>,
        /// `fixed`, `percent` or `nights`.
        pub kind: Option<String>,
        /// The fee in USD.
        pub fee_usd: Option<f64>,
        /// The fee in percent.
        pub fee_percent: Option<f64>,
        /// The fee in nights.
        pub fee_nights: Option<f64>,
        /// The fee.
        pub fee: Option<f64>,
        /// The currency of the fee.
        pub fee_currency: Option<String>,
        /// The fee as money.
        pub fee_money: Option<Money>,
    }
}

top! {
    /// The result of `get_offer_policies`.
    pub struct OfferPolicies {
        /// The offer id.
        pub offer_id: Option<String>,
        /// The hotel.
        pub hotel: Option<HotelRef>,
        /// The room.
        pub room: Option<String>,
        /// The board.
        pub board: Option<String>,
        /// The meal plan.
        pub meal_plan: Option<String>,
        /// Check-in date.
        pub check_in: Option<String>,
        /// Check-out date.
        pub check_out: Option<String>,
        /// Nights.
        pub nights: Option<u32>,
        /// The confirmed price.
        pub confirmed_price: Option<ConfirmedPrice>,
        /// The price block.
        pub price: Option<Price>,
        /// True when the price changed since the search.
        pub price_changed_since_search: Option<bool>,
        /// ISO 4217.
        pub currency: Option<String>,
        /// True with free cancellation.
        pub free_cancellation: Option<bool>,
        /// The free cancellation deadline.
        pub free_cancellation_until: Option<String>,
        /// The cancellation terms.
        pub cancellation: Option<Cancellation>,
        /// The fee schedule.
        pub penalties: Vec<PolicyPenalty>,
        /// Restrictions, in words.
        pub restrictions: Vec<String>,
        /// When it is paid.
        pub payment: Option<Payment>,
        /// A note.
        pub note: Option<String>,
        /// A link to book on the website.
        pub booking_url: Option<String>,
    }
}

// ---------------------------------------------------------------------------
// get_price_calendar
// ---------------------------------------------------------------------------

part! {
    /// The lowest priced night.
    pub struct CheapestNight {
        /// The date.
        pub date: Option<String>,
        /// The amount.
        pub amount: Option<f64>,
    }
}

top! {
    /// The result of `get_price_calendar`. `nights` maps a date to the
    /// nightly amount, `None` when there is no price.
    pub struct PriceCalendar {
        /// The hotel.
        pub hotel: Option<HotelRef>,
        /// The first night.
        pub start_date: Option<String>,
        /// The end of the range.
        pub end_date: Option<String>,
        /// ISO 4217.
        pub currency: Option<String>,
        /// Date to nightly amount.
        pub nights: BTreeMap<String, Option<f64>>,
        /// The number of nights with a price.
        pub nights_with_prices: Option<u32>,
        /// The lowest priced night.
        pub cheapest_night: Option<CheapestNight>,
        /// How old the prices are.
        pub freshness: Option<Freshness>,
        /// True when not every night could be checked.
        pub partial: Option<bool>,
    }
}

// ---------------------------------------------------------------------------
// find_deals
// ---------------------------------------------------------------------------

part! {
    /// One deal.
    pub struct Deal {
        /// Check-in date.
        pub check_in: Option<String>,
        /// Check-out date.
        pub check_out: Option<String>,
        /// The hotel id.
        pub hotel_id: Option<String>,
        /// The hotel name.
        pub hotel: Option<String>,
        /// The star rating.
        pub stars: Option<f64>,
        /// The board.
        pub board: Option<String>,
        /// The meal plan.
        pub meal_plan: Option<String>,
        /// The free cancellation deadline.
        pub free_cancellation_until: Option<String>,
        /// The price.
        pub price: Option<Price>,
        /// A link to book on the website.
        pub booking_url: Option<String>,
    }
}

top! {
    /// The result of `find_deals`.
    pub struct Deals {
        /// The place.
        pub destination: Option<String>,
        /// Nights per stay.
        pub nights: Option<u32>,
        /// The deals.
        pub deals: Vec<Deal>,
        /// The check-in dates looked at.
        pub windows_checked: Vec<String>,
        /// The check-in dates not checked this time.
        pub windows_skipped: Vec<String>,
        /// ISO 4217.
        pub currency: Option<String>,
        /// True when not every window could be checked.
        pub partial: Option<bool>,
        /// A note.
        pub note: Option<String>,
    }
}

// ---------------------------------------------------------------------------
// plan_trips
// ---------------------------------------------------------------------------

part! {
    /// One stay that fits the budget.
    pub struct TripOffer {
        /// The hotel id.
        pub hotel_id: Option<String>,
        /// The hotel name.
        pub name: Option<String>,
        /// The city.
        pub city: Option<String>,
        /// The country.
        pub country: Option<String>,
        /// Check-in date.
        pub check_in: Option<String>,
        /// Check-out date.
        pub check_out: Option<String>,
        /// The total.
        pub total_price: Option<f64>,
        /// The price per night.
        pub per_night: Option<f64>,
        /// The price block.
        pub price: Option<Price>,
        /// What is left of the budget.
        pub leftover: Option<f64>,
        /// ISO 4217.
        pub currency: Option<String>,
        /// True when over the budget.
        pub over_budget: Option<bool>,
        /// Why it was picked.
        pub why: Option<String>,
        /// A photo.
        pub photo_url: Option<String>,
        /// A link to book on the website.
        pub booking_url: Option<String>,
    }
}

top! {
    /// The result of `plan_trips`. `budget` is a money object in current
    /// answers; older ones sent a number, so it is kept as JSON.
    pub struct TripPlan {
        /// The budget, as sent.
        pub budget: Option<Value>,
        /// The stays.
        pub offers: Vec<TripOffer>,
        /// The budget planner on the website.
        pub planner_url: Option<String>,
        /// The lowest price found.
        pub min_price_found: Option<f64>,
        /// True when the wishes were relaxed to find stays.
        pub relaxed: Option<bool>,
    }
}

// ---------------------------------------------------------------------------
// get_trip_ideas
// ---------------------------------------------------------------------------

part! {
    /// One destination idea.
    pub struct TripIdea {
        /// The city.
        pub city: Option<String>,
        /// Why, in words.
        pub why: Option<String>,
        /// The number of hotels on the website.
        pub hotels_on_obo: Option<u64>,
        /// A search link on the website.
        pub search_url: Option<String>,
        /// Pass it to the next call as `destination_id`.
        pub destination_id: Option<String>,
    }
}

top! {
    /// The result of `get_trip_ideas`.
    pub struct TripIdeas {
        /// The theme.
        pub theme: Option<String>,
        /// The ideas.
        pub ideas: Vec<TripIdea>,
        /// The themes there are.
        pub available_themes: Vec<String>,
    }
}

// ---------------------------------------------------------------------------
// list_brand_hotels
// ---------------------------------------------------------------------------

part! {
    /// A hotel brand.
    pub struct Brand {
        /// The name.
        pub name: Option<String>,
        /// The slug.
        pub slug: Option<String>,
        /// The brand family.
        pub family: Option<String>,
        /// The number of hotels on the website.
        pub hotels_on_obo: Option<u64>,
        /// The number of countries.
        pub countries: Option<u32>,
        /// True when the website has a worldwide page.
        pub has_worldwide_page: Option<bool>,
        /// That page.
        pub worldwide_page_url: Option<String>,
        /// The brand index on the website.
        pub index_url: Option<String>,
    }
}

part! {
    /// A region of a brand.
    pub struct BrandRegion {
        /// The region key.
        pub region: Option<String>,
        /// The region name.
        pub label: Option<String>,
        /// The number of hotels.
        pub hotels: Option<u64>,
        /// The number of countries.
        pub countries: Option<u32>,
        /// The lowest price.
        pub from_price: Option<Money>,
    }
}

part! {
    /// A country of a brand.
    pub struct BrandCountry {
        /// ISO 3166-1 alpha-2.
        pub code: Option<String>,
        /// The name.
        pub name: Option<String>,
        /// The region key.
        pub region: Option<String>,
        /// The number of hotels.
        pub hotels: Option<u64>,
        /// The lowest price.
        pub from_price: Option<Money>,
        /// The cities, as sent.
        pub cities: Option<Value>,
        /// The country page on the website.
        pub url: Option<String>,
    }
}

part! {
    /// A hotel of a brand.
    pub struct BrandHotel {
        /// The hotel page on the website.
        pub url: Option<String>,
        /// The lowest price.
        pub price: Option<Money>,
    }
}

top! {
    /// The result of `list_brand_hotels`.
    pub struct BrandHotels {
        /// The brand.
        pub brand: Option<Brand>,
        /// The price threshold, as sent.
        pub threshold: Option<String>,
        /// The lowest price.
        pub from_price: Option<Money>,
        /// The regions.
        pub regions: Vec<BrandRegion>,
        /// The countries.
        pub countries: Vec<BrandCountry>,
        /// The hotels.
        pub hotels: Vec<BrandHotel>,
        /// The brand page on the website.
        pub url: Option<String>,
        /// ISO 4217.
        pub currency: Option<String>,
    }
}

// ---------------------------------------------------------------------------
// compare_hotels
// ---------------------------------------------------------------------------

part! {
    /// One hotel in a comparison.
    pub struct ComparisonRow {
        /// The hotel id.
        pub hotel_id: Option<String>,
        /// True when available.
        pub available: Option<bool>,
        /// The lowest total.
        pub total: Option<Money>,
        /// The lowest price per night.
        pub nightly: Option<Money>,
        /// The lowest total in USD.
        pub total_usd: Option<f64>,
        /// The lowest total with free cancellation.
        pub cheapest_refundable_total: Option<Money>,
        /// The offer id of the lowest total.
        pub cheapest_offer_id: Option<String>,
        /// A link to book on the website.
        pub booking_url: Option<String>,
        /// How old the price is.
        pub freshness: Option<Freshness>,
    }
}

top! {
    /// The result of `compare_hotels`. `winners` maps a category such as
    /// `cheapest` to a hotel id.
    pub struct HotelComparison {
        /// One row per hotel.
        pub comparison: Vec<ComparisonRow>,
        /// Category to hotel id.
        pub winners: BTreeMap<String, Option<String>>,
        /// Amenities every hotel has.
        pub shared_amenities: Vec<String>,
    }
}

// ---------------------------------------------------------------------------
// search_flexible_dates
// ---------------------------------------------------------------------------

part! {
    /// One date window.
    pub struct FlexibleDateResult {
        /// Check-in date.
        pub check_in: Option<String>,
        /// Check-out date.
        pub check_out: Option<String>,
        /// Nights.
        pub nights: Option<u32>,
        /// The price.
        pub price: Option<Price>,
        /// The saving against the median, in percent.
        pub savings_vs_median: Option<f64>,
        /// The hotel.
        pub hotel: Option<HotelRef>,
        /// A search link on the website.
        pub search_url: Option<String>,
        /// A link to book on the website.
        pub booking_url: Option<String>,
        /// How old the price is.
        pub freshness: Option<Freshness>,
    }
}

top! {
    /// The result of `search_flexible_dates`.
    pub struct FlexibleDates {
        /// `hotel` or `destination`.
        pub mode: Option<String>,
        /// The windows, lowest first.
        pub results: Vec<FlexibleDateResult>,
        /// The median total.
        pub median_total: Option<f64>,
        /// How old the prices are.
        pub freshness: Option<Freshness>,
        /// True when not every window could be checked.
        pub partial: Option<bool>,
    }
}

// ---------------------------------------------------------------------------
// find_cheapest_weekends
// ---------------------------------------------------------------------------

part! {
    /// One upcoming weekend. Its price is indicative, from tracked prices:
    /// confirm it with a live search.
    pub struct Weekend {
        /// Check-in date.
        pub check_in: Option<String>,
        /// Check-out date.
        pub check_out: Option<String>,
        /// The weekend in words.
        pub label: Option<String>,
        /// The indicative price.
        pub price: Option<Price>,
        /// The saving, in percent.
        pub saving_pct: Option<f64>,
        /// A search link on the website.
        pub search_url: Option<String>,
    }
}

top! {
    /// The result of `find_cheapest_weekends`.
    pub struct Weekends {
        /// The place.
        pub destination: Option<String>,
        /// The country.
        pub country: Option<String>,
        /// True when the site tracks prices for this place.
        pub tracked: Option<bool>,
        /// The weeks looked at.
        pub weeks: Option<u32>,
        /// ISO 4217.
        pub currency: Option<String>,
        /// A note.
        pub note: Option<String>,
        /// The weekends, lowest first.
        pub weekends: Vec<Weekend>,
    }
}

// ---------------------------------------------------------------------------
// get_booking_link
// ---------------------------------------------------------------------------

part! {
    /// The link and its terms.
    pub struct LinkInfo {
        /// The link; pass it on exactly as received.
        pub url: Option<String>,
        /// When it expires.
        pub expires_at: Option<String>,
        /// True when the price is checked again on opening.
        pub revalidate: Option<bool>,
        /// The room name.
        pub room_name: Option<String>,
        /// A note.
        pub note: Option<String>,
    }
}

part! {
    /// An offer named in a result.
    pub struct OfferRef {
        /// The offer id.
        pub offer_id: Option<String>,
    }
}

top! {
    /// The result of `get_booking_link`. Pass `url` on exactly as received.
    pub struct BookingLink {
        /// The link.
        pub url: Option<String>,
        /// When it expires.
        pub expires_at: Option<String>,
        /// True when the price is checked again on opening.
        pub revalidate: Option<bool>,
        /// The link and its terms.
        pub link: Option<LinkInfo>,
        /// The hotel.
        pub hotel: Option<HotelRef>,
        /// The offer.
        pub offer: Option<OfferRef>,
        /// An object or a string, as the server sends it.
        pub destination: Option<Value>,
        /// The stay, as the server sends it.
        pub stay: Option<Value>,
    }
}
