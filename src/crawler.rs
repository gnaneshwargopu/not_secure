use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::thread::sleep;
use std::time::Duration;

use reqwest::blocking::Client;
use scraper::{Html, Selector};
use url::Url;

use crate::model::{CrawlReport, EndpointAccumulator, FetchFailure, PageRecord, Parameter};

pub struct Crawler {
    // Shared HTTP client reused across requests.
    client: Client,
    // Seed URL for the crawl.
    origin: Url,
    // Hard cap on the number of pages visited in one run.
    max_pages: usize,
    // Hard cap on traversal depth from the seed URL.
    max_depth: usize,
    // Fixed delay between requests to avoid hammering the target.
    request_delay: Duration,
    // Number of retries after the initial request attempt.
    max_retries: usize,
}

impl Crawler {
    pub fn new(target: &str, max_pages: usize, max_depth: usize) -> Result<Self, String> {
        let origin = Url::parse(target).map_err(|error| format!("invalid target URL: {error}"))?;
        if origin.scheme() != "http" && origin.scheme() != "https" {
            return Err("target URL must use http or https".to_string());
        }

        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::limited(5))
            .user_agent("not_secure-mapper/0.1")
            .build()
            .map_err(|error| format!("failed to build HTTP client: {error}"))?;

        Ok(Self {
            client,
            origin,
            // Prevent zero from turning the crawler into a no-op.
            max_pages: max_pages.max(1),
            max_depth,
            // Keep the politeness mechanism simple for the MVP.
            request_delay: Duration::from_millis(150),
            max_retries: 2,
        })
    }

    pub fn crawl(&self) -> Result<CrawlReport, String> {
        // BFS keeps traversal predictable and makes depth limiting straightforward.
        let mut queue = VecDeque::from([(self.origin.clone(), 0usize)]);
        // Track visited pages at a canonical path level so the crawler does not
        // revisit the same page just because the query string changed.
        let mut visited = BTreeSet::new();
        let mut pages = Vec::new();
        let mut failures = Vec::new();
        // Aggregate endpoint observations by (method, path).
        let mut endpoints: BTreeMap<(String, String), EndpointAccumulator> = BTreeMap::new();

        while let Some((url, depth)) = queue.pop_front() {
            let crawl_key = canonical_page_key(&url);
            if visited.contains(&crawl_key) {
                continue;
            }
            if visited.len() >= self.max_pages {
                break;
            }
            visited.insert(crawl_key);

            // Request the page with basic retry handling so one transient failure
            // does not stop the full crawl.
            let response = match self.fetch_with_retry(&url) {
                Ok(response) => response,
                Err(error) => {
                    // For reconnaissance, partial visibility is still useful. Record the miss and move on.
                    failures.push(FetchFailure {
                        url: url.to_string(),
                        depth,
                        attempts: self.max_retries + 1,
                        error,
                    });
                    continue;
                }
            };
            let status = response.status().as_u16();
            let body = response
                .text()
                .map_err(|error| format!("failed to read response body for {}: {error}", url))?;

            pages.push(PageRecord {
                url: url.to_string(),
                status,
                depth,
            });

            // Always record the current page as a GET endpoint because it is part
            // of the observed application surface even if it yields no child links.
            record_get_endpoint(&mut endpoints, &url, "seed", &url);

            // Skip parsing when the response is outside a basic successful/redirect range,
            // or when the current page is already at the depth boundary.
            if !(200..400).contains(&status) || depth >= self.max_depth {
                continue;
            }

            let document = Html::parse_document(&body);

            for link in extract_links(&document, &url) {
                record_get_endpoint(&mut endpoints, &link, "link", &url);
                let link_key = canonical_page_key(&link);
                if !visited.contains(&link_key) {
                    // Child links are explored one level deeper.
                    queue.push_back((link, depth + 1));
                }
            }

            for form in extract_forms(&document, &url) {
                // Forms can map to non-GET endpoints, so they are recorded separately
                // from link-based GET discovery.
                let key = (form.method.clone(), form.path.clone());
                let entry = endpoints.entry(key).or_insert_with(|| EndpointAccumulator {
                    method: form.method.clone(),
                    path: form.path.clone(),
                    ..EndpointAccumulator::default()
                });
                entry.sources.insert("form".to_string());
                entry.observed_on.insert(url.to_string());
                entry.parameters.extend(form.parameters);
            }
        }

        Ok(CrawlReport {
            target: self.origin.to_string(),
            pages_crawled: pages.len(),
            max_depth: self.max_depth,
            endpoints: endpoints
                .into_values()
                .map(EndpointAccumulator::into_endpoint)
                .collect(),
            pages,
            failures,
        })
    }

    fn fetch_with_retry(&self, url: &Url) -> Result<reqwest::blocking::Response, String> {
        let mut last_error = None;

        for attempt in 0..=self.max_retries {
            // A fixed delay is enough for an MVP; a real crawler would use adaptive backoff and rate policies.
            sleep(self.request_delay);

            match self.client.get(url.as_str()).send() {
                Ok(response) => return Ok(response),
                Err(error) => {
                    // Preserve the latest error so the final report shows what happened.
                    last_error = Some(format!("attempt {} failed: {error}", attempt + 1));
                }
            }
        }

        Err(last_error.unwrap_or_else(|| "request failed".to_string()))
    }
}

fn record_get_endpoint(
    endpoints: &mut BTreeMap<(String, String), EndpointAccumulator>,
    url: &Url,
    source: &str,
    observed_on: &Url,
) {
    // Store GET routes without query strings in the key and track observed query params separately.
    let path = path_with_queryless_normalization(url);
    let key = ("GET".to_string(), path.clone());
    let entry = endpoints.entry(key).or_insert_with(|| EndpointAccumulator {
        method: "GET".to_string(),
        path,
        ..EndpointAccumulator::default()
    });

    entry.sources.insert(source.to_string());
    entry.observed_on.insert(observed_on.to_string());

    if let Some(query) = url.query() {
        for (name, _) in url::form_urlencoded::parse(query.as_bytes()) {
            // Only parameter names are tracked for this MVP. The values are not
            // persisted because the mapper is trying to model interface shape,
            // not capture potentially sensitive runtime data.
            entry.parameters.insert(Parameter {
                name: name.into_owned(),
                location: "query".to_string(),
            });
        }
    }
}

fn extract_links(document: &Html, base_url: &Url) -> Vec<Url> {
    let selector = Selector::parse("a[href]").expect("valid anchor selector");
    let mut discovered = Vec::new();

    for element in document.select(&selector) {
        if let Some(href) = element.value().attr("href") {
            if let Some(url) = normalize_url(base_url, href) {
                // Keep links as concrete URLs here; normalization into endpoint shape
                // happens later when the route is recorded.
                discovered.push(url);
            }
        }
    }

    discovered
}

fn extract_forms(document: &Html, base_url: &Url) -> Vec<FormEndpoint> {
    let form_selector = Selector::parse("form").expect("valid form selector");
    let input_selector = Selector::parse("input[name], textarea[name], select[name]")
        .expect("valid form field selector");
    let mut forms = Vec::new();

    for form in document.select(&form_selector) {
        // HTML forms default to GET when no method is specified.
        let action = form.value().attr("action").unwrap_or(base_url.path());
        let method = form.value().attr("method").unwrap_or("GET").to_uppercase();
        let Some(action_url) = normalize_url(base_url, action) else {
            continue;
        };

        let mut parameters = BTreeSet::new();
        for field in form.select(&input_selector) {
            if let Some(name) = field.value().attr("name") {
                // Only fields with a name contribute to the submitted parameter set.
                parameters.insert(Parameter {
                    name: name.to_string(),
                    location: "form".to_string(),
                });
            }
        }

        forms.push(FormEndpoint {
            method,
            path: path_with_queryless_normalization(&action_url),
            parameters,
        });
    }

    forms
}

fn normalize_url(base_url: &Url, raw: &str) -> Option<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with("javascript:")
        || trimmed.starts_with("mailto:")
    {
        return None;
    }

    let mut resolved = base_url.join(trimmed).ok()?;
    // Keep the crawl bounded to the original application boundary.
    if resolved.domain() != base_url.domain() || resolved.scheme() != base_url.scheme() {
        return None;
    }
    // Fragments do not identify different server-side resources for crawling.
    resolved.set_fragment(None);
    Some(resolved)
}

fn canonical_page_key(url: &Url) -> String {
    // Deduplicate pages at the path level. This is a deliberate compromise:
    // it avoids re-fetching minor query variants, but it may merge distinct
    // server behavior that depends on the query string.
    format!(
        "{}://{}{}",
        url.scheme(),
        url.host_str().unwrap_or_default(),
        url.path()
    )
}

fn path_with_queryless_normalization(url: &Url) -> String {
    let path = url.path();
    if path.is_empty() {
        // Treat an empty path as the root for consistency.
        "/".to_string()
    } else {
        path.to_string()
    }
}

struct FormEndpoint {
    method: String,
    path: String,
    parameters: BTreeSet<Parameter>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_same_origin_links_and_discards_external_targets() {
        let base = Url::parse("https://example.com/app/index.html").unwrap();

        let same_origin = normalize_url(&base, "/users?id=42#details").unwrap();
        assert_eq!(same_origin.as_str(), "https://example.com/users?id=42");

        assert!(normalize_url(&base, "https://other.example.com/admin").is_none());
        assert!(normalize_url(&base, "javascript:void(0)").is_none());
    }

    #[test]
    fn extracts_links_and_form_parameters_from_html() {
        let base = Url::parse("https://example.com").unwrap();
        let document = Html::parse_document(
            r#"
            <html>
                <body>
                    <a href="/search?q=rust">Search</a>
                    <a href="https://example.com/profile">Profile</a>
                    <a href="mailto:test@example.com">Mail</a>
                    <form action="/login" method="post">
                        <input name="email" />
                        <input name="password" type="password" />
                    </form>
                </body>
            </html>
            "#,
        );

        let links = extract_links(&document, &base);
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].as_str(), "https://example.com/search?q=rust");
        assert_eq!(links[1].as_str(), "https://example.com/profile");

        let forms = extract_forms(&document, &base);
        assert_eq!(forms.len(), 1);
        assert_eq!(forms[0].method, "POST");
        assert_eq!(forms[0].path, "/login");
        assert!(forms[0].parameters.contains(&Parameter {
            name: "email".to_string(),
            location: "form".to_string(),
        }));
        assert!(forms[0].parameters.contains(&Parameter {
            name: "password".to_string(),
            location: "form".to_string(),
        }));
    }

    #[test]
    fn records_query_parameters_on_get_endpoints() {
        let mut endpoints = BTreeMap::new();
        let url = Url::parse("https://example.com/search?q=rust&sort=asc").unwrap();
        let observed_on = Url::parse("https://example.com").unwrap();

        record_get_endpoint(&mut endpoints, &url, "link", &observed_on);

        let endpoint = endpoints
            .get(&(String::from("GET"), String::from("/search")))
            .unwrap();

        assert!(endpoint.parameters.contains(&Parameter {
            name: "q".to_string(),
            location: "query".to_string(),
        }));
        assert!(endpoint.parameters.contains(&Parameter {
            name: "sort".to_string(),
            location: "query".to_string(),
        }));
    }

    #[test]
    fn defaults_form_method_to_get_when_method_is_missing() {
        let base = Url::parse("https://example.com/app").unwrap();
        let document = Html::parse_document(
            r#"
            <form action="/reset-password">
                <input name="email" />
            </form>
            "#,
        );

        let forms = extract_forms(&document, &base);
        assert_eq!(forms.len(), 1);
        assert_eq!(forms[0].method, "GET");
        assert_eq!(forms[0].path, "/reset-password");
    }

    #[test]
    fn canonical_page_key_ignores_query_string_for_visit_deduplication() {
        let first = Url::parse("https://example.com/users?page=1").unwrap();
        let second = Url::parse("https://example.com/users?page=2").unwrap();

        assert_eq!(canonical_page_key(&first), canonical_page_key(&second));
    }
}
