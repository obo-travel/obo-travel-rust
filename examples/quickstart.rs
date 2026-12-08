// Quickstart: catalogue tools only, no live price search.
//
// Resolves "Lisbon" to a destination, prints the lowest priced upcoming
// weekends and the search link. Pass links on exactly as received.
//
//   cargo run --example quickstart
//   cargo run --example quickstart -- --base-url URL   (another endpoint; the tests use a mock)

use std::io::Write;

use obo_travel::{Client, FindCheapestWeekendsParams, SearchDestinationsParams};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let base_url = args
        .iter()
        .position(|a| a == "--base-url")
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
        .unwrap_or(obo_travel::DEFAULT_BASE_URL);
    if let Err(e) = run(base_url, &mut std::io::stdout()).await {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

/// The whole example, writing to `out`.
pub async fn run<W: Write>(base_url: &str, out: &mut W) -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::builder().base_url(base_url).build()?;

    let found = client
        .search_destinations(&SearchDestinationsParams {
            limit: Some(3),
            ..SearchDestinationsParams::query("Lisbon")
        })
        .await?;
    let Some(place) = found.candidates.first() else {
        writeln!(out, "No destination found.")?;
        return Ok(());
    };
    let name = place.name.as_deref().unwrap_or("?");
    let id = place.destination_id.as_deref().unwrap_or("?");
    writeln!(out, "Destination: {name} ({id})")?;

    // Indicative totals from tracked prices: confirm with a live search.
    let weekends = client
        .find_cheapest_weekends(&FindCheapestWeekendsParams {
            destination_id: place.destination_id.clone(),
            weeks: Some(8),
            ..Default::default()
        })
        .await?;
    for weekend in &weekends.weekends {
        let check_in = weekend.check_in.as_deref().unwrap_or("?");
        let check_out = weekend.check_out.as_deref().unwrap_or("?");
        let price = weekend
            .price
            .as_ref()
            .map(|p| p.to_string())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| "no price".to_string());
        writeln!(out, "  {check_in} to {check_out}: {price}")?;
    }
    if let Some(link) = &place.search_url {
        writeln!(out, "Search link: {link}")?;
    }
    Ok(())
}
