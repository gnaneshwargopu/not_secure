use std::collections::BTreeSet;

use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct CrawlReport {
    // The original target passed by the user.
    pub target: String,
    // Number of pages that were fetched successfully.
    pub pages_crawled: usize,
    // Maximum traversal depth used for this run.
    pub max_depth: usize,
    // Aggregated endpoint view produced from links and forms.
    pub endpoints: Vec<Endpoint>,
    // Per-page fetch results, useful for debugging crawl coverage.
    pub pages: Vec<PageRecord>,
    // Requests that failed after retries, kept so the run remains debuggable.
    pub failures: Vec<FetchFailure>,
}

#[derive(Debug, Serialize)]
pub struct PageRecord {
    // Concrete page URL that was fetched.
    pub url: String,
    // HTTP status code returned by the server.
    pub status: u16,
    // Distance from the seed URL in BFS traversal.
    pub depth: usize,
}

#[derive(Debug, Serialize)]
pub struct FetchFailure {
    // URL that could not be fetched successfully.
    pub url: String,
    // Depth where the failure happened.
    pub depth: usize,
    // Total number of attempts made.
    pub attempts: usize,
    // Final error message captured from the HTTP client.
    pub error: String,
}

#[derive(Debug, Serialize)]
pub struct Endpoint {
    // Observed HTTP method. GET comes from links, other methods come from forms.
    pub method: String,
    // Normalized path used to group equivalent routes together.
    pub path: String,
    // Where this endpoint was discovered from: seed, link, or form.
    pub sources: Vec<String>,
    // Pages on which this endpoint was observed.
    pub observed_on: Vec<String>,
    // Known parameters attached to this endpoint.
    pub parameters: Vec<Parameter>,
}

#[derive(Debug, Serialize, Clone, Eq, Ord, PartialEq, PartialOrd)]
pub struct Parameter {
    // Parameter name as seen in the URL query string or form field.
    pub name: String,
    // Source location, for example "query" or "form".
    pub location: String,
}

#[derive(Debug, Default)]
pub struct EndpointAccumulator {
    // Internal builder used while the crawl is still discovering new observations.
    pub method: String,
    pub path: String,
    pub sources: BTreeSet<String>,
    pub observed_on: BTreeSet<String>,
    pub parameters: BTreeSet<Parameter>,
}

impl EndpointAccumulator {
    pub fn into_endpoint(self) -> Endpoint {
        // Convert the set-based accumulator into a stable, serializable structure.
        // BTreeSet keeps output deterministic, which helps when reviewing diffs.
        Endpoint {
            method: self.method,
            path: self.path,
            sources: self.sources.into_iter().collect(),
            observed_on: self.observed_on.into_iter().collect(),
            parameters: self.parameters.into_iter().collect(),
        }
    }
}
