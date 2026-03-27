# not_secure

`not_secure` is a small Rust CLI that crawls a web application and produces a structured endpoint map. It is intentionally scoped as an MVP for attack-surface discovery, not as a full scanner.

## What it does

- Starts from a target URL
- Crawls same-origin pages with breadth-first traversal
- Limits traversal by both page count and crawl depth
- Extracts:
  - link-discovered `GET` endpoints
  - form actions and methods
  - query parameters from URLs
  - named form fields from HTML forms
- Emits a JSON report containing:
  - visited pages
  - discovered endpoints
  - associated parameters
  - request failures that occurred during crawling

## Project layout

- `src/main.rs`: small CLI entrypoint
- `src/crawler.rs`: crawl logic, HTML parsing, normalization, endpoint aggregation
- `src/model.rs`: output/report data structures
- `DESIGN.md`: rationale, trade-offs, and extension path

## Prerequisites

- Rust toolchain installed
- `cargo` available in your shell

## How to run

```bash
cargo run -- <target_url> [max_pages] [max_depth]
```

Example:

```bash
cargo run -- https://example.com 20 2
```

Arguments:

- `target_url`: starting page for the crawl
- `max_pages`: maximum number of pages to visit, default `20`
- `max_depth`: maximum link depth from the seed page, default `2`

## How to test

```bash
cargo test
```

## Notes

- The crawler stays on the same origin to keep the exploration bounded.
- It uses a fixed `User-Agent`, a small delay between requests, and bounded retries.
- Failed requests are recorded in the output instead of aborting the full crawl.

## Current trade-offs

- HTML-focused only; JavaScript-rendered routes are out of scope
- Synchronous and single-worker; async parallel crawling would be the next scalability step
- No authentication/session handling yet
