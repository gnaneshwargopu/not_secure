mod crawler;
mod model;

use std::env;
use std::process;

use crawler::Crawler;

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let target = args.next().ok_or_else(usage)?;

    // Keep the CLI intentionally small for the exercise:
    // 1. target URL
    // 2. page budget
    // 3. depth budget
    //
    // That keeps the tool easy to run during review without introducing a large
    // argument parser dependency or configuration layer.
    let max_pages = match args.next() {
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| "max_pages must be a positive integer".to_string())?,
        None => 20,
    };
    let max_depth = match args.next() {
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| "max_depth must be a non-negative integer".to_string())?,
        None => 2,
    };

    // Build the crawler from the CLI config, run it, and print the JSON report.
    // JSON is a practical output format here because it is easy to inspect by hand
    // and easy to pipe into another tool later.
    let crawler = Crawler::new(&target, max_pages, max_depth)?;
    let report = crawler.crawl()?;
    let json = serde_json::to_string_pretty(&report)
        .map_err(|error| format!("failed to serialize report: {error}"))?;

    println!("{json}");
    Ok(())
}

fn usage() -> String {
    "usage: cargo run -- <target_url> [max_pages] [max_depth]".to_string()
}
