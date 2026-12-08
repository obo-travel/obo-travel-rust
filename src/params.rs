//! The arguments of each tool.
//!
//! Every field is named after the server's argument (`check_in` is sent as
//! `check_in`). A `None` field is left out of the request; `false` and `0`
//! are sent. Build a params struct with struct update syntax:
//!
//! ```
//! use obo_travel::SearchHotelsParams;
//!
//! let params = SearchHotelsParams {
//!     destination: Some("Lisbon".into()),
//!     adults: Some(2),
//!     ..SearchHotelsParams::new("2027-05-12", "2027-05-15")
//! };
//! # let _ = params;
//! ```
//!
//! Dates are `YYYY-MM-DD` strings. Occupancy: `adults` (1 to 8 per room),
//! `children` (0 to 4 per room), `children_ages` (0 to 17) and `rooms`, a
//! number or one [`RoomSpec`] per room.

use serde::Serialize;

/// The `rooms` argument: a number of rooms with the same occupancy each, or
/// the occupancy of each room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Rooms {
    /// This many rooms (1 to 8), each with the `adults` and `children` of the call.
    Count(u32),
    /// One entry per room.
    PerRoom(Vec<RoomSpec>),
}

impl From<u32> for Rooms {
    fn from(count: u32) -> Self {
        Rooms::Count(count)
    }
}

impl From<Vec<RoomSpec>> for Rooms {
    fn from(rooms: Vec<RoomSpec>) -> Self {
        Rooms::PerRoom(rooms)
    }
}

/// One room: the adults in it and the age (0 to 17) of each child.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct RoomSpec {
    /// Adults in this room.
    pub adults: u32,
    /// The age of each child in this room; sent as `children`, left out when empty.
    #[serde(rename = "children", skip_serializing_if = "Vec::is_empty")]
    pub children_ages: Vec<u32>,
}

impl RoomSpec {
    /// A room with `adults` and no children.
    pub fn new(adults: u32) -> Self {
        RoomSpec {
            adults,
            children_ages: Vec::new(),
        }
    }

    /// A room with `adults` and children of these ages.
    pub fn with_children(adults: u32, children_ages: Vec<u32>) -> Self {
        RoomSpec {
            adults,
            children_ages,
        }
    }
}

/// Arguments of `search_destinations`. Without `query` the server lists covered cities.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct SearchDestinationsParams {
    /// A place, hotel, airport or landmark name (2 to 80 characters).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// An ISO 3166-1 alpha-2 country code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// Latitude of a point to search near.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    /// Longitude of a point to search near.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
    /// 1 to 12, default 8.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

impl SearchDestinationsParams {
    /// A search by name.
    pub fn query(query: impl Into<String>) -> Self {
        SearchDestinationsParams {
            query: Some(query.into()),
            ..Self::default()
        }
    }
}

/// Arguments of `search_hotels`: a live price search, one page per call.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct SearchHotelsParams {
    /// Check-in date, `YYYY-MM-DD`.
    pub check_in: String,
    /// Check-out date, `YYYY-MM-DD`; at most 30 nights after check-in.
    pub check_out: String,
    /// A place name; or give `destination_id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// A destination id from `search_destinations`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination_id: Option<String>,
    /// Latitude of a point to search around.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    /// Longitude of a point to search around.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
    /// The largest distance from the point, in km.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_distance_km: Option<f64>,
    /// The lowest star rating.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_stars: Option<u32>,
    /// Only these star ratings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub star_ratings: Option<Vec<u32>>,
    /// The highest total for the stay.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_total_price: Option<f64>,
    /// The lowest total for the stay.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_total_price: Option<f64>,
    /// The lowest guest rating.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guest_rating_min: Option<f64>,
    /// A meal plan, such as `breakfast`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meal_plan: Option<String>,
    /// Only rates with free cancellation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refundable_only: Option<bool>,
    /// Part of a hotel name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotel_name: Option<String>,
    /// A hotel brand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    /// A neighbourhood.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub neighborhood: Option<String>,
    /// Amenities every result must have.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amenities: Option<Vec<String>>,
    /// ISO 4217, default USD.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// An ISO 3166-1 alpha-2 country code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// The order of the results.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    /// 1 to 30, default 15.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// For the next page: the `next_offset` of the previous one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<u32>,
    /// Adults per room, 1 to 8.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adults: Option<u32>,
    /// Children per room, 0 to 4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<u32>,
    /// The age of each child, 0 to 17.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children_ages: Option<Vec<u32>>,
    /// A number of rooms, or one entry per room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rooms: Option<Rooms>,
}

impl SearchHotelsParams {
    /// The required dates; set the rest with struct update syntax.
    pub fn new(check_in: impl Into<String>, check_out: impl Into<String>) -> Self {
        SearchHotelsParams {
            check_in: check_in.into(),
            check_out: check_out.into(),
            ..Self::default()
        }
    }
}

/// Arguments of `get_hotel_details`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct GetHotelDetailsParams {
    /// The hotel id, exactly as received.
    pub hotel_id: String,
}

impl GetHotelDetailsParams {
    /// The details of this hotel.
    pub fn new(hotel_id: impl Into<String>) -> Self {
        GetHotelDetailsParams {
            hotel_id: hotel_id.into(),
        }
    }
}

/// Arguments of `get_hotel_offers`: a live price search.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct GetHotelOffersParams {
    /// The hotel id, exactly as received.
    pub hotel_id: String,
    /// Check-in date, `YYYY-MM-DD`.
    pub check_in: String,
    /// Check-out date, `YYYY-MM-DD`.
    pub check_out: String,
    /// Adults per room, 1 to 8.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adults: Option<u32>,
    /// Children per room, 0 to 4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<u32>,
    /// The age of each child, 0 to 17.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children_ages: Option<Vec<u32>>,
    /// A number of rooms, or one entry per room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rooms: Option<Rooms>,
    /// ISO 4217, default USD.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// Only rates with free cancellation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refundable_only: Option<bool>,
    /// A meal plan, such as `breakfast`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meal_plan: Option<String>,
}

impl GetHotelOffersParams {
    /// The required hotel and dates; set the rest with struct update syntax.
    pub fn new(
        hotel_id: impl Into<String>,
        check_in: impl Into<String>,
        check_out: impl Into<String>,
    ) -> Self {
        GetHotelOffersParams {
            hotel_id: hotel_id.into(),
            check_in: check_in.into(),
            check_out: check_out.into(),
            ..Self::default()
        }
    }
}

/// Arguments of `get_offer_policies`: a live check of one offer.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct GetOfferPoliciesParams {
    /// The offer id (24 hex characters); it expires after about 30 minutes.
    pub offer_id: String,
    /// ISO 4217, default USD.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
}

impl GetOfferPoliciesParams {
    /// The policies of this offer.
    pub fn new(offer_id: impl Into<String>) -> Self {
        GetOfferPoliciesParams {
            offer_id: offer_id.into(),
            currency: None,
        }
    }
}

/// Arguments of `get_price_calendar`: live nightly prices of one hotel.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct GetPriceCalendarParams {
    /// The hotel id, exactly as received.
    pub hotel_id: String,
    /// The first night, `YYYY-MM-DD`.
    pub start_date: String,
    /// The end of the range (exclusive), `YYYY-MM-DD`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_date: Option<String>,
    /// Adults, 1 to 8.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adults: Option<u32>,
    /// ISO 4217, default USD.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
}

impl GetPriceCalendarParams {
    /// The calendar of this hotel from `start_date`.
    pub fn new(hotel_id: impl Into<String>, start_date: impl Into<String>) -> Self {
        GetPriceCalendarParams {
            hotel_id: hotel_id.into(),
            start_date: start_date.into(),
            ..Self::default()
        }
    }
}

/// Arguments of `find_deals`: low priced short stays coming up in a place.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct FindDealsParams {
    /// A place name.
    pub destination: String,
    /// 1 to 7, default 2.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nights: Option<u32>,
    /// Adults per room, 1 to 8.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adults: Option<u32>,
    /// Children per room, 0 to 4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<u32>,
    /// The age of each child, 0 to 17.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children_ages: Option<Vec<u32>>,
    /// A number of rooms, or one entry per room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rooms: Option<Rooms>,
    /// ISO 4217, default USD.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
}

impl FindDealsParams {
    /// Deals in this place.
    pub fn new(destination: impl Into<String>) -> Self {
        FindDealsParams {
            destination: destination.into(),
            ..Self::default()
        }
    }
}

/// Arguments of `plan_trips`: stays that fit a total budget for the whole stay.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct PlanTripsParams {
    /// The total budget, 50 to 100000.
    pub budget: f64,
    /// ISO 4217, default USD.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// Travellers, 1 to 30.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub travellers: Option<u32>,
    /// Children among the travellers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<u32>,
    /// The age of each child.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub child_ages: Option<Vec<u32>>,
    /// Rooms.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rooms: Option<u32>,
    /// Nights, 1 to 30.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nights: Option<u32>,
    /// When, in the server's words (see its schema).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    /// 0, 3, 4 or 5.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_stars: Option<u32>,
    /// Whether the number of nights may change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flex_nights: Option<bool>,
    /// A board, such as `breakfast`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
    /// Only rates with free cancellation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refundable_only: Option<bool>,
    /// Vibes, such as `beach` or `spa`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vibes: Option<Vec<String>>,
    /// Places to consider.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destinations: Option<Vec<String>>,
    /// Latitude of a point to stay near.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub near_lat: Option<f64>,
    /// Longitude of a point to stay near.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub near_lng: Option<f64>,
    /// The radius around the point, in km.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius_km: Option<u32>,
    /// A label for the point.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub near_label: Option<String>,
    /// A wish in your own words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_text: Option<String>,
}

impl PlanTripsParams {
    /// Stays within this total budget.
    pub fn new(budget: f64) -> Self {
        PlanTripsParams {
            budget,
            ..Self::default()
        }
    }
}

/// Arguments of `get_trip_ideas`. Without a theme the answer lists the themes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct GetTripIdeasParams {
    /// A theme, such as `beach`, `city_break`, `luxury`, `budget`, `culture` or `family`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
}

/// Arguments of `list_brand_hotels`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct ListBrandHotelsParams {
    /// A brand name.
    pub brand: String,
    /// An ISO 3166-1 alpha-2 country code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// A region, such as `europe`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// ISO 4217, default USD.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
}

impl ListBrandHotelsParams {
    /// The hotels of this brand.
    pub fn new(brand: impl Into<String>) -> Self {
        ListBrandHotelsParams {
            brand: brand.into(),
            ..Self::default()
        }
    }
}

/// Arguments of `compare_hotels`: 2 to 4 hotels for the same stay, live.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct CompareHotelsParams {
    /// 2 to 4 hotel ids, exactly as received.
    pub hotel_ids: Vec<String>,
    /// Check-in date, `YYYY-MM-DD`.
    pub check_in: String,
    /// Check-out date, `YYYY-MM-DD`.
    pub check_out: String,
    /// Adults per room, 1 to 8.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adults: Option<u32>,
    /// Children per room, 0 to 4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<u32>,
    /// The age of each child, 0 to 17.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children_ages: Option<Vec<u32>>,
    /// A number of rooms, or one entry per room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rooms: Option<Rooms>,
    /// ISO 4217, default USD.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// Only rates with free cancellation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refundable_only: Option<bool>,
    /// A meal plan, such as `breakfast`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meal_plan: Option<String>,
    /// Latitude of a point to measure distances from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    /// Longitude of that point.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
    /// A label for that point.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub point_label: Option<String>,
}

impl CompareHotelsParams {
    /// The required hotels and dates; set the rest with struct update syntax.
    pub fn new(
        hotel_ids: Vec<String>,
        check_in: impl Into<String>,
        check_out: impl Into<String>,
    ) -> Self {
        CompareHotelsParams {
            hotel_ids,
            check_in: check_in.into(),
            check_out: check_out.into(),
            ..Self::default()
        }
    }
}

/// Arguments of `search_flexible_dates`: the lowest priced dates inside a
/// window, for a hotel or a destination. The server picks the windows.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct SearchFlexibleDatesParams {
    /// The earliest check-in, `YYYY-MM-DD`.
    pub earliest_check_in: String,
    /// The latest check-out, `YYYY-MM-DD`.
    pub latest_check_out: String,
    /// A hotel id, exactly as received.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotel_id: Option<String>,
    /// The older name of `hotel_id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotel_token: Option<String>,
    /// A place name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// A destination id from `search_destinations`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination_id: Option<String>,
    /// Nights, 1 to 14.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nights: Option<u32>,
    /// Adults per room, 1 to 8.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adults: Option<u32>,
    /// Children per room, 0 to 4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<u32>,
    /// The age of each child, 0 to 17.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children_ages: Option<Vec<u32>>,
    /// A number of rooms, or one entry per room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rooms: Option<Rooms>,
    /// ISO 4217, default USD.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// The highest total for the stay.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_total_price: Option<f64>,
    /// Only weekend stays.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekends_only: Option<bool>,
    /// The lowest star rating.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_stars: Option<u32>,
    /// The lowest guest rating.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guest_rating_min: Option<f64>,
}

impl SearchFlexibleDatesParams {
    /// The required window; set the hotel or destination with struct update syntax.
    pub fn new(earliest_check_in: impl Into<String>, latest_check_out: impl Into<String>) -> Self {
        SearchFlexibleDatesParams {
            earliest_check_in: earliest_check_in.into(),
            latest_check_out: latest_check_out.into(),
            ..Self::default()
        }
    }
}

/// Arguments of `find_cheapest_weekends`. The totals are indicative, from
/// tracked prices: confirm them with a live search.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct FindCheapestWeekendsParams {
    /// A place name; or give `destination_id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// A destination id from `search_destinations`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination_id: Option<String>,
    /// 1 to 26, default 12.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weeks: Option<u32>,
    /// ISO 4217, default USD.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
}

/// Arguments of `get_booking_link`.
///
/// `source_context`: `None` sends the client's own (`github-rust` unless the
/// builder changed it or switched it off); `Some("")` sends none for this call.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct GetBookingLinkParams {
    /// An offer id from `get_hotel_offers`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offer_id: Option<String>,
    /// A hotel id, exactly as received.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotel_id: Option<String>,
    /// The older name of `hotel_id`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotel_token: Option<String>,
    /// A place name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// A destination id from `search_destinations`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination_id: Option<String>,
    /// Check-in date, `YYYY-MM-DD`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_in: Option<String>,
    /// Check-out date, `YYYY-MM-DD`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_out: Option<String>,
    /// Adults per room, 1 to 8.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adults: Option<u32>,
    /// Children per room, 0 to 4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<u32>,
    /// The age of each child, 0 to 17.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children_ages: Option<Vec<u32>>,
    /// A number of rooms, or one entry per room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rooms: Option<Rooms>,
    /// ISO 4217, default USD.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// At most 40 characters of `a` to `z`, `0` to `9`, `_`, `.` and `-`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_context: Option<String>,
}
