# Design Notes

## Goal

This project implements the "crawler + endpoint mapper" option from the task. The intent is to build a small but real component that could sit at the front of a larger attack-simulation pipeline.

## Why this component

Attack simulation depends on a usable representation of the target. Before mutating inputs or chaining weaknesses, a system needs to know:

- what routes exist
- what methods they appear to use
- what parameters they accept
- where those routes were observed

That makes endpoint mapping a practical first piece for an MVP.

## Approach

The crawler works in three simple stages:

1. Start from a seed URL and traverse same-origin pages with BFS.
2. Parse each HTML page for links and forms.
3. Normalize discoveries into endpoint records with associated parameters.

The output is JSON because it is easy to inspect manually and easy to feed into a later analyzer.

## Key decisions

### Same-origin only

This keeps the crawl bounded and avoids wandering into unrelated third-party domains.

### BFS traversal

Breadth-first traversal is predictable and works naturally with depth limits. That makes the crawl easier to reason about in an MVP.

### Path-level endpoint aggregation

For `GET` routes, the endpoint key is the path without the query string. Query parameter names are stored separately. This avoids treating `/search?q=a` and `/search?q=b` as different endpoints.

### Partial-failure tolerance

A reconnaissance tool should keep collecting signal even if some requests fail. Instead of aborting the run, the crawler records failures in the final report.

## Practical limitations

- It does not execute JavaScript, so client-side rendered routes are invisible.
- It does not manage authentication, cookies, or multiple user roles.
- It does not yet crawl concurrently.
- It treats forms and links as the primary discovery surface, which is enough for a minimal version but not for broad production coverage.

## How I would extend it next

1. Move to `tokio` + async `reqwest`
2. Add concurrent workers with shared rate limiting
3. Add session support and authenticated crawling
4. Add response fingerprinting to detect route variants
5. Feed the endpoint map into a lightweight mutation/anomaly engine
