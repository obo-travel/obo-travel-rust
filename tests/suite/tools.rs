//! Request bodies and parsed fixtures for all 14 tools, argument names,
//! None left out, rooms and the source context.

use std::collections::BTreeSet;

use obo_travel::*;
use serde::Serialize;
use serde_json::{json, Value};

use crate::mock::{fixture, MockServer};
use crate::{client, normalize};

/// Checks the single request of the last call and that `raw` is the fixture.
fn check(mock: &MockServer, tool: &str, expected_args: Value, raw: &Value) {
    let request = mock.only_request();
    let body = request.body.as_ref().unwrap();
    assert_eq!(body["jsonrpc"], "2.0");
    assert_eq!(request.rpc_method(), "tools/call");
    assert_eq!(request.tool_name(), tool);
    assert_eq!(
        normalize(&Value::Object(request.arguments())),
        normalize(&expected_args),
        "arguments of {tool}"
    );
    assert_eq!(raw, &fixture(tool), "raw of {tool}");
    mock.reset();
}

#[tokio::test]
async fn every_tool_sends_its_arguments_and_parses_its_fixture() {
    let mock = MockServer::start().await;
    let c = client(&mock.url);
    let mut seen = BTreeSet::new();

    let r = c
        .search_destinations(&SearchDestinationsParams {
            limit: Some(3),
            ..SearchDestinationsParams::query("Lisbon")
        })
        .await
        .unwrap();
    check(
        &mock,
        "search_destinations",
        json!({"query": "Lisbon", "limit": 3}),
        &r.raw,
    );
    seen.insert("search_destinations");
    assert_eq!(r.candidates.len(), 2);
    assert_eq!(
        r.candidates[0].destination_id.as_deref(),
        Some("d_example_lisbon")
    );
    assert_eq!(r.candidates[0].kind.as_deref(), Some("city"));
    assert_eq!(r.candidates[0].aliases, vec!["Lisboa"]);
    assert_eq!(r.candidates[1].hotel_id.as_deref(), Some("h_example_001"));
    assert_eq!(r.candidates[1].stars, Some(4.0));
    assert_eq!(r.translated_query, None);
    assert_eq!(r.incomplete, Some(false));

    let r = c
        .search_hotels(&SearchHotelsParams {
            destination: Some("Lisbon".into()),
            adults: Some(2),
            rooms: Some(Rooms::Count(1)),
            ..SearchHotelsParams::new("2027-05-12", "2027-05-15")
        })
        .await
        .unwrap();
    check(
        &mock,
        "search_hotels",
        json!({"destination": "Lisbon", "check_in": "2027-05-12", "check_out": "2027-05-15", "adults": 2, "rooms": 1}),
        &r.raw,
    );
    seen.insert("search_hotels");
    assert_eq!(r.results.len(), 2);
    let first = &r.results[0];
    assert_eq!(first.price.as_ref().unwrap().to_string(), "300 USD");
    assert_eq!(r.next_offset, None);
    assert_eq!(first.guest_rating.as_ref().unwrap().score, Some(8.5));
    assert_eq!(
        first.recommendation.as_ref().unwrap().reasons[0],
        "Lowest price with free cancellation."
    );
    let second = &r.results[1];
    assert_eq!(second.guest_rating, None);
    assert_eq!(second.freshness.as_ref().unwrap().quoted_at, None);
    assert_eq!(second.freshness.as_ref().unwrap().age_seconds, None);
    assert_eq!(second.recommendation, None);

    let r = c
        .get_hotel_details(&GetHotelDetailsParams::new("h_example_001"))
        .await
        .unwrap();
    check(
        &mock,
        "get_hotel_details",
        json!({"hotel_id": "h_example_001"}),
        &r.raw,
    );
    seen.insert("get_hotel_details");
    let hotel = r.hotel.as_ref().unwrap();
    assert_eq!(hotel.name.as_deref(), Some("Harbour View Hotel"));
    assert_eq!(hotel.rooms.len(), 2);
    assert_eq!(hotel.coordinates.as_ref().unwrap().lat, Some(38.7));
    assert_eq!(hotel.check_in_time, None);

    let r = c
        .get_hotel_offers(&GetHotelOffersParams {
            currency: Some("EUR".into()),
            ..GetHotelOffersParams::new("h_example_001", "2027-05-12", "2027-05-15")
        })
        .await
        .unwrap();
    check(
        &mock,
        "get_hotel_offers",
        json!({"hotel_id": "h_example_001", "check_in": "2027-05-12", "check_out": "2027-05-15", "currency": "EUR"}),
        &r.raw,
    );
    seen.insert("get_hotel_offers");
    let offer = &r.offers[0];
    assert_eq!(offer.offer_id.as_deref(), Some("0123456789abcdef01234567"));
    assert_eq!(
        offer.payment.as_ref().unwrap().timing.as_deref(),
        Some("reserve_now_pay_later")
    );
    assert_eq!(
        offer.cancellation.as_ref().unwrap().penalties[0]
            .amount
            .as_ref()
            .unwrap()
            .amount,
        Some(100.0)
    );
    let price = offer.price.as_ref().unwrap();
    assert_eq!(price.taxes_included, Some(false));
    assert_eq!(
        price.extra_charges[0]
            .amount
            .as_ref()
            .unwrap()
            .currency
            .as_deref(),
        Some("EUR")
    );
    assert_eq!(offer.availability.as_ref().unwrap().rooms_left, None);
    assert_eq!(r.offers[1].price.as_ref().unwrap().taxes_included, None);
    assert_eq!(
        r.offers[1].availability.as_ref().unwrap().rooms_left,
        Some(2)
    );
    assert_eq!(
        r.summary
            .as_ref()
            .unwrap()
            .cheapest_total
            .as_ref()
            .unwrap()
            .amount,
        Some(300.0)
    );

    let r = c
        .get_offer_policies(&GetOfferPoliciesParams::new("0123456789abcdef01234567"))
        .await
        .unwrap();
    check(
        &mock,
        "get_offer_policies",
        json!({"offer_id": "0123456789abcdef01234567"}),
        &r.raw,
    );
    seen.insert("get_offer_policies");
    assert_eq!(r.confirmed_price.as_ref().unwrap().total_price, Some(300.0));
    assert_eq!(r.penalties[0].kind.as_deref(), Some("percent"));
    assert_eq!(r.penalties[1].fee_money, None);
    assert_eq!(r.price_changed_since_search, Some(false));
    assert_eq!(r.restrictions[0], "Photo ID required at check in.");

    let r = c
        .get_price_calendar(&GetPriceCalendarParams {
            end_date: Some("2027-05-05".into()),
            ..GetPriceCalendarParams::new("h_example_001", "2027-05-01")
        })
        .await
        .unwrap();
    check(
        &mock,
        "get_price_calendar",
        json!({"hotel_id": "h_example_001", "start_date": "2027-05-01", "end_date": "2027-05-05"}),
        &r.raw,
    );
    seen.insert("get_price_calendar");
    assert_eq!(r.nights.len(), 4);
    assert_eq!(r.nights["2027-05-03"], Some(90.0));
    assert_eq!(r.nights.get("2027-05-04"), Some(&None));
    assert_eq!(
        r.cheapest_night.as_ref().unwrap().date.as_deref(),
        Some("2027-05-03")
    );

    let r = c
        .find_deals(&FindDealsParams {
            nights: Some(2),
            ..FindDealsParams::new("Lisbon")
        })
        .await
        .unwrap();
    check(
        &mock,
        "find_deals",
        json!({"destination": "Lisbon", "nights": 2}),
        &r.raw,
    );
    seen.insert("find_deals");
    assert_eq!(r.deals[0].hotel.as_deref(), Some("Harbour View Hotel"));
    assert_eq!(r.windows_checked.len(), 2);
    assert_eq!(r.windows_skipped[0], "2027-05-26");

    let r = c
        .plan_trips(&PlanTripsParams {
            vibes: Some(vec!["beach".into()]),
            min_stars: Some(0),
            ..PlanTripsParams::new(1000.0)
        })
        .await
        .unwrap();
    check(
        &mock,
        "plan_trips",
        json!({"budget": 1000, "vibes": ["beach"], "min_stars": 0}),
        &r.raw,
    );
    seen.insert("plan_trips");
    assert_eq!(r.budget.as_ref().unwrap()["amount"], 1000);
    assert_eq!(r.offers[0].leftover, Some(760.0));
    assert!(!r.planner_url.as_deref().unwrap().is_empty());
    assert_eq!(r.offers[0].photo_url, None);

    let r = c
        .get_trip_ideas(&GetTripIdeasParams::default())
        .await
        .unwrap();
    check(&mock, "get_trip_ideas", json!({}), &r.raw);
    seen.insert("get_trip_ideas");
    assert_eq!(r.ideas.len(), 1);
    assert_eq!(r.available_themes, vec!["city_break", "beach", "family"]);

    let r = c
        .list_brand_hotels(&ListBrandHotelsParams {
            region: Some("europe".into()),
            ..ListBrandHotelsParams::new("Example Collection")
        })
        .await
        .unwrap();
    check(
        &mock,
        "list_brand_hotels",
        json!({"brand": "Example Collection", "region": "europe"}),
        &r.raw,
    );
    seen.insert("list_brand_hotels");
    let brand = r.brand.as_ref().unwrap();
    assert_eq!(brand.slug.as_deref(), Some("example-collection"));
    assert_eq!(brand.worldwide_page_url, None);
    assert_eq!(r.from_price.as_ref().unwrap().to_string(), "80 USD");
    assert_eq!(r.countries[0].code.as_deref(), Some("PT"));
    assert_eq!(r.hotels.len(), 1);

    let r = c
        .compare_hotels(&CompareHotelsParams::new(
            vec!["h_example_001".into(), "h_example_002".into()],
            "2027-05-12",
            "2027-05-15",
        ))
        .await
        .unwrap();
    check(
        &mock,
        "compare_hotels",
        json!({"hotel_ids": ["h_example_001", "h_example_002"], "check_in": "2027-05-12", "check_out": "2027-05-15"}),
        &r.raw,
    );
    seen.insert("compare_hotels");
    assert_eq!(r.comparison.len(), 2);
    assert_eq!(r.comparison[1].cheapest_refundable_total, None);
    assert_eq!(r.winners["cheapest"].as_deref(), Some("h_example_002"));
    assert_eq!(r.shared_amenities, vec!["Free WiFi"]);

    let r = c
        .search_flexible_dates(&SearchFlexibleDatesParams {
            hotel_id: Some("h_example_001".into()),
            nights: Some(3),
            ..SearchFlexibleDatesParams::new("2027-05-01", "2027-05-31")
        })
        .await
        .unwrap();
    check(
        &mock,
        "search_flexible_dates",
        json!({"earliest_check_in": "2027-05-01", "latest_check_out": "2027-05-31", "hotel_id": "h_example_001", "nights": 3}),
        &r.raw,
    );
    seen.insert("search_flexible_dates");
    assert_eq!(r.mode.as_deref(), Some("hotel"));
    assert_eq!(r.results[0].savings_vs_median, Some(30.0));
    assert_eq!(r.median_total, Some(330.0));

    let r = c
        .find_cheapest_weekends(&FindCheapestWeekendsParams {
            destination: Some("Lisbon".into()),
            weeks: Some(8),
            ..Default::default()
        })
        .await
        .unwrap();
    check(
        &mock,
        "find_cheapest_weekends",
        json!({"destination": "Lisbon", "weeks": 8}),
        &r.raw,
    );
    seen.insert("find_cheapest_weekends");
    assert_eq!(r.destination.as_deref(), Some("Lisbon"));
    assert_eq!(r.country.as_deref(), Some("Portugal"));
    assert_eq!(r.weekends[0].price.as_ref().unwrap().to_string(), "180 USD");
    assert_eq!(r.weekends[0].saving_pct, Some(20.0));

    let r = c
        .get_booking_link(&GetBookingLinkParams {
            offer_id: Some("0123456789abcdef01234567".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    check(
        &mock,
        "get_booking_link",
        json!({"offer_id": "0123456789abcdef01234567", "source_context": "github-rust"}),
        &r.raw,
    );
    seen.insert("get_booking_link");
    let link = r.link.as_ref().unwrap();
    assert_eq!(r.url, link.url);
    assert_eq!(link.room_name.as_deref(), Some("Double Room"));
    assert_eq!(
        r.offer.as_ref().unwrap().offer_id.as_deref(),
        Some("0123456789abcdef01234567")
    );
    assert_eq!(r.destination, None);
    assert_eq!(r.revalidate, Some(true));
    assert!(r.stay.as_ref().unwrap().is_object());

    assert_eq!(seen, TOOL_NAMES.into_iter().collect::<BTreeSet<_>>());
}

/// The property names of each tool in tools_list.json.
fn schema_names() -> Vec<(String, BTreeSet<String>)> {
    fixture("tools_list")["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| {
            let names = tool["inputSchema"]["properties"]
                .as_object()
                .unwrap()
                .keys()
                .cloned()
                .collect();
            (tool["name"].as_str().unwrap().to_string(), names)
        })
        .collect()
}

fn keys<P: Serialize>(params: &P) -> BTreeSet<String> {
    serde_json::to_value(params)
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect()
}

/// Each params struct is written out field by field, without `..`, so the
/// compiler fails this test when a field is added and not set here. Every
/// field set, the names sent must equal the schema's property names.
#[test]
fn the_argument_names_of_every_params_struct_equal_the_schema() {
    let rooms = || Some(Rooms::Count(1));
    let s = || Some("x".to_string());
    let mut written: Vec<(&str, BTreeSet<String>)> = vec![
        (
            "search_destinations",
            keys(&SearchDestinationsParams {
                query: s(),
                country: s(),
                latitude: Some(1.0),
                longitude: Some(1.0),
                limit: Some(3),
            }),
        ),
        (
            "search_hotels",
            keys(&SearchHotelsParams {
                check_in: "a".into(),
                check_out: "b".into(),
                destination: s(),
                destination_id: s(),
                latitude: Some(1.0),
                longitude: Some(1.0),
                max_distance_km: Some(1.0),
                min_stars: Some(3),
                star_ratings: Some(vec![4]),
                max_total_price: Some(1.0),
                min_total_price: Some(1.0),
                guest_rating_min: Some(1.0),
                meal_plan: s(),
                refundable_only: Some(true),
                hotel_name: s(),
                brand: s(),
                neighborhood: s(),
                amenities: Some(vec!["pool".into()]),
                currency: s(),
                country: s(),
                sort: s(),
                limit: Some(1),
                offset: Some(0),
                adults: Some(2),
                children: Some(1),
                children_ages: Some(vec![7]),
                rooms: rooms(),
            }),
        ),
        (
            "get_hotel_details",
            keys(&GetHotelDetailsParams {
                hotel_id: "h".into(),
            }),
        ),
        (
            "get_hotel_offers",
            keys(&GetHotelOffersParams {
                hotel_id: "h".into(),
                check_in: "a".into(),
                check_out: "b".into(),
                adults: Some(2),
                children: Some(1),
                children_ages: Some(vec![7]),
                rooms: rooms(),
                currency: s(),
                refundable_only: Some(true),
                meal_plan: s(),
            }),
        ),
        (
            "get_offer_policies",
            keys(&GetOfferPoliciesParams {
                offer_id: "o".into(),
                currency: s(),
            }),
        ),
        (
            "get_price_calendar",
            keys(&GetPriceCalendarParams {
                hotel_id: "h".into(),
                start_date: "a".into(),
                end_date: s(),
                adults: Some(2),
                currency: s(),
            }),
        ),
        (
            "find_deals",
            keys(&FindDealsParams {
                destination: "d".into(),
                nights: Some(2),
                adults: Some(2),
                children: Some(1),
                children_ages: Some(vec![7]),
                rooms: rooms(),
                currency: s(),
            }),
        ),
        (
            "plan_trips",
            keys(&PlanTripsParams {
                budget: 1000.0,
                currency: s(),
                travellers: Some(2),
                children: Some(1),
                child_ages: Some(vec![7]),
                rooms: Some(1),
                nights: Some(3),
                when: s(),
                min_stars: Some(4),
                flex_nights: Some(true),
                board: s(),
                refundable_only: Some(true),
                vibes: Some(vec!["beach".into()]),
                destinations: Some(vec!["Lisbon".into()]),
                near_lat: Some(1.0),
                near_lng: Some(1.0),
                radius_km: Some(10),
                near_label: s(),
                free_text: s(),
            }),
        ),
        ("get_trip_ideas", keys(&GetTripIdeasParams { theme: s() })),
        (
            "list_brand_hotels",
            keys(&ListBrandHotelsParams {
                brand: "b".into(),
                country: s(),
                region: s(),
                currency: s(),
            }),
        ),
        (
            "compare_hotels",
            keys(&CompareHotelsParams {
                hotel_ids: vec!["h1".into(), "h2".into()],
                check_in: "a".into(),
                check_out: "b".into(),
                adults: Some(2),
                children: Some(1),
                children_ages: Some(vec![7]),
                rooms: rooms(),
                currency: s(),
                refundable_only: Some(true),
                meal_plan: s(),
                latitude: Some(1.0),
                longitude: Some(1.0),
                point_label: s(),
            }),
        ),
        (
            "search_flexible_dates",
            keys(&SearchFlexibleDatesParams {
                earliest_check_in: "a".into(),
                latest_check_out: "b".into(),
                hotel_id: s(),
                hotel_token: s(),
                destination: s(),
                destination_id: s(),
                nights: Some(3),
                adults: Some(2),
                children: Some(1),
                children_ages: Some(vec![7]),
                rooms: rooms(),
                currency: s(),
                max_total_price: Some(1.0),
                weekends_only: Some(true),
                min_stars: Some(3),
                guest_rating_min: Some(1.0),
            }),
        ),
        (
            "find_cheapest_weekends",
            keys(&FindCheapestWeekendsParams {
                destination: s(),
                destination_id: s(),
                weeks: Some(8),
                currency: s(),
            }),
        ),
        (
            "get_booking_link",
            keys(&GetBookingLinkParams {
                offer_id: s(),
                hotel_id: s(),
                hotel_token: s(),
                destination: s(),
                destination_id: s(),
                check_in: s(),
                check_out: s(),
                adults: Some(2),
                children: Some(1),
                children_ages: Some(vec![7]),
                rooms: rooms(),
                currency: s(),
                source_context: s(),
            }),
        ),
    ];
    written.sort();
    let mut schemas = schema_names();
    schemas.sort();
    assert_eq!(schemas.len(), 14);
    assert_eq!(written.len(), 14);
    for ((tool, sent), (name, schema)) in written.iter().zip(schemas.iter()) {
        assert_eq!(*tool, name.as_str());
        assert_eq!(sent, schema, "argument names of {tool}");
    }
    let names: BTreeSet<&str> = schemas.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, TOOL_NAMES.into_iter().collect::<BTreeSet<_>>());
}

#[tokio::test]
async fn none_is_left_out_and_false_and_zero_are_kept() {
    let mock = MockServer::start().await;
    let c = client(&mock.url);
    c.search_hotels(&SearchHotelsParams::new("2027-05-12", "2027-05-15"))
        .await
        .unwrap();
    assert_eq!(
        Value::Object(mock.only_request().arguments()),
        json!({"check_in": "2027-05-12", "check_out": "2027-05-15"})
    );

    mock.reset();
    c.search_hotels(&SearchHotelsParams {
        refundable_only: Some(false),
        min_stars: Some(0),
        offset: Some(0),
        latitude: Some(0.0),
        longitude: Some(0.0),
        children: Some(0),
        ..SearchHotelsParams::new("2027-05-12", "2027-05-15")
    })
    .await
    .unwrap();
    assert_eq!(
        normalize(&Value::Object(mock.only_request().arguments())),
        normalize(&json!({
            "check_in": "2027-05-12", "check_out": "2027-05-15", "refundable_only": false,
            "min_stars": 0, "offset": 0, "latitude": 0, "longitude": 0, "children": 0
        }))
    );
}

#[tokio::test]
async fn rooms_as_a_list() {
    let mock = MockServer::start().await;
    client(&mock.url)
        .get_hotel_offers(&GetHotelOffersParams {
            rooms: Some(Rooms::PerRoom(vec![
                RoomSpec::with_children(2, vec![7]),
                RoomSpec::new(1),
            ])),
            ..GetHotelOffersParams::new("h_example_001", "2027-05-12", "2027-05-15")
        })
        .await
        .unwrap();
    assert_eq!(
        mock.only_request().arguments()["rooms"],
        json!([{"adults": 2, "children": [7]}, {"adults": 1}])
    );
}

#[tokio::test]
async fn source_context_default_override_and_off() {
    let mock = MockServer::start().await;
    async fn sent(mock: &MockServer, c: &Client, source_context: Option<&str>) -> Option<Value> {
        mock.reset();
        c.get_booking_link(&GetBookingLinkParams {
            hotel_id: Some("h1".into()),
            source_context: source_context.map(str::to_string),
            ..Default::default()
        })
        .await
        .unwrap();
        mock.only_request()
            .arguments()
            .get("source_context")
            .cloned()
    }

    let default = client(&mock.url);
    assert_eq!(default.source_context(), Some("github-rust"));
    assert_eq!(
        sent(&mock, &default, None).await,
        Some(json!("github-rust"))
    );
    assert_eq!(
        sent(&mock, &default, Some("call.ctx")).await,
        Some(json!("call.ctx"))
    );
    assert_eq!(sent(&mock, &default, Some("")).await, None);

    let mine = Client::builder()
        .base_url(&mock.url)
        .source_context(Some("my-app"))
        .build()
        .unwrap();
    assert_eq!(sent(&mock, &mine, None).await, Some(json!("my-app")));

    let off = Client::builder()
        .base_url(&mock.url)
        .source_context(None)
        .build()
        .unwrap();
    assert_eq!(off.source_context(), None);
    assert_eq!(sent(&mock, &off, None).await, None);
    assert_eq!(
        sent(&mock, &off, Some("override")).await,
        Some(json!("override"))
    );

    // Only get_booking_link sends it.
    mock.reset();
    default
        .find_cheapest_weekends(&FindCheapestWeekendsParams {
            destination: Some("Lisbon".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(!mock
        .only_request()
        .arguments()
        .contains_key("source_context"));
}
