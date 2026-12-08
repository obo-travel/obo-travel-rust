// Run this by hand only: it is a live price search and counts against the live limits.
//
// It finds a destination, runs one live hotel search for it and prints the
// first results with their links. Nothing here calls again or waits.
//
//   cargo run --example live_search -- 2027-05-12 2027-05-15
//
// The personal key is optional and read from OBO_KEY by this example, not
// by the library.

use obo_travel::{Client, SearchDestinationsParams, SearchHotelsParams};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [check_in, check_out] = args.as_slice() else {
        eprintln!("usage: live_search CHECK_IN CHECK_OUT   (dates as YYYY-MM-DD)");
        std::process::exit(2);
    };
    if let Err(e) = run(check_in, check_out).await {
        if e.is_retryable() {
            eprintln!(
                "{e} (you may try again later, server hint {:?})",
                e.retry_after()
            );
        } else {
            eprintln!("{e}");
        }
        std::process::exit(1);
    }
}

async fn run(check_in: &str, check_out: &str) -> Result<(), obo_travel::Error> {
    let mut builder = Client::builder();
    if let Ok(key) = std::env::var("OBO_KEY") {
        builder = builder.api_key(key);
    }
    let client = builder.build()?;

    let found = client
        .search_destinations(&SearchDestinationsParams::query("Lisbon"))
        .await?;
    let Some(place) = found.candidates.first() else {
        println!("No destination found.");
        return Ok(());
    };
    let hotels = client
        .search_hotels(&SearchHotelsParams {
            destination_id: place.destination_id.clone(),
            adults: Some(2),
            limit: Some(5),
            ..SearchHotelsParams::new(check_in, check_out)
        })
        .await?;
    for hotel in &hotels.results {
        let name = hotel.name.as_deref().unwrap_or("?");
        let price = hotel
            .price
            .as_ref()
            .map(|p| p.to_string())
            .unwrap_or_default();
        println!("{name}  {price}");
        if let Some(link) = &hotel.booking_url {
            println!("    {link}");
        }
    }
    Ok(())
}
