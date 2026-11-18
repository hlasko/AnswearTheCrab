//! Google SERP as a research source: AI Overview, People Also Ask, competitors.
//!
//! Field paths here were read off real responses from the live API rather than
//! from documentation, and two behaviours are load-bearing:
//!
//! * `ai_overview` is present for roughly half of topics. Questions like "how to
//!   descale X" have one; shopping and brand queries usually do not.
//! * Content parsing succeeds for about 61% of pages. The rest return no
//!   structure at all, so a competitor without headings is expected.

use super::{Findings, ResearchSource};
use crate::domain::{Competitor, Heading};
use futures::stream::{self, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;

/// How many organic results to consider.
///
/// Deliberately more than we need: only about three in five pages parse, so
/// asking for five leaves too little structure to compare.
const COMPETITORS: usize = 8;

/// Parsing a page is slow (seconds) and the endpoint is rate-sensitive.
const PARSE_CONCURRENCY: usize = 4;

/// Pauses (seconds) before each retry when the AI overview is missing.
/// Two retries cost at most $0.004 more and add up to ~15 s to a brief that
/// already takes about a minute.
const AIO_RETRY_WAITS: [u64; 2] = [4, 10];

#[derive(Clone)]
pub struct SerpSource {
    client: reqwest::Client,
    login: String,
    password: String,
    base_url: String,
}

impl SerpSource {
    pub fn new(login: String, password: String, base_url: String) -> anyhow::Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(180))
            .build()?;
        Ok(Self {
            client,
            login,
            password,
            base_url: base_url.trim_end_matches('/').to_string(),
        })
    }

    /// Reads credentials the same way the suggestion provider does.
    pub fn from_env() -> anyhow::Result<Option<Self>> {
        let Some(login) = std::env::var("DATAFORSEO_LOGIN")
            .ok()
            .filter(|s| !s.is_empty())
        else {
            return Ok(None);
        };
        let Some(password) = std::env::var("DATAFORSEO_PASSWORD")
            .ok()
            .filter(|s| !s.is_empty())
        else {
            return Ok(None);
        };
        let base = std::env::var("DATAFORSEO_BASE_URL")
            .unwrap_or_else(|_| "https://api.dataforseo.com".into());
        Self::new(login, password, base).map(Some)
    }

    async fn post(&self, path: &str, body: Value) -> anyhow::Result<Value> {
        let resp = self
            .client
            .post(format!("{}{path}", self.base_url))
            .basic_auth(&self.login, Some(&self.password))
            .json(&body)
            .send()
            .await?;

        let status = resp.status();
        let value: Value = resp.json().await?;
        let code = value.get("status_code").and_then(Value::as_i64);
        let msg = value
            .get("status_message")
            .and_then(Value::as_str)
            .unwrap_or("unknown error")
            .trim()
            .trim_end_matches('.');

        if !status.is_success() {
            anyhow::bail!(
                "serp {path}: {msg} (http {}, code {:?})",
                status.as_u16(),
                code
            );
        }
        if code != Some(20000) {
            anyhow::bail!("serp {path}: {msg} (code {})", code.unwrap_or_default());
        }
        Ok(value)
    }

    /// Fetches the SERP and pulls out everything except page structure.
    /// [`Self::serp_once`] with retries for the AI overview.
    ///
    /// Google renders the AI overview non-deterministically: the same query
    /// can come back with it, without it, or with only an empty async slot.
    /// "fajny film na wieczor" had none in a brief and then had one in five of
    /// five direct calls minutes later. So a missing overview is retried, with
    /// a pause and `load_async_ai_overview` so DataForSEO waits for the
    /// late-loading block. The parameter is refunded when nothing is delivered.
    async fn serp(&self, topic: &str, language: &str, country: &str) -> anyhow::Result<Findings> {
        let mut findings = self.serp_once(topic, language, country, false).await?;
        for (attempt, wait) in AIO_RETRY_WAITS.iter().enumerate() {
            if findings.ai_overview.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_secs(*wait)).await;
            match self.serp_once(topic, language, country, true).await {
                Ok(retry) if retry.ai_overview.is_some() => {
                    tracing::info!(
                        "ai overview for `{topic}` arrived on retry {}",
                        attempt + 1
                    );
                    findings.ai_overview = retry.ai_overview;
                    findings.ai_sources = retry.ai_sources;
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("ai overview retry for `{topic}` failed: {e}"),
            }
        }
        Ok(findings)
    }

    async fn serp_once(
        &self,
        topic: &str,
        language: &str,
        country: &str,
        wait_for_ai: bool,
    ) -> anyhow::Result<Findings> {
        let mut body = json!([{
            "keyword": topic,
            "language_code": language,
            "location_code": crate::providers::dataforseo::location_code(country),
            "depth": 20,
            // People Also Ask expands as you click: the SERP shows four
            // questions, and opening one reveals more beneath it. Measured on
            // "kredyt hipoteczny": click depth 1 gives 6 questions, 2 gives 9,
            // 4 gives 15, against 4 without the parameter. The cost difference
            // is $0.0020 to $0.0026 for the whole request, which is nothing
            // against nearly four times the questions.
            //
            // Only the questions come back, never the answers beneath them.
            // Google now renders those as generated summaries loaded after the
            // page, and the API returns the slot with `items: null` and
            // `asynchronous_ai_overview: true`. Checked across 7 queries in
            // PL/US/UK, with and without an AI overview on the page, and with
            // `load_async_ai_overview: true`: 0 of 105 expansions carried text,
            // and the extra charge for that parameter was refunded, which is
            // what the docs say happens when nothing is delivered. So the
            // parameter is not sent.
            //
            // This costs us little. The answer under a PAA question is a
            // snippet from a page we already fetch and parse, and for AEO the
            // question is the asset: it tells us which heading to write, while
            // the answer has to be ours to be quotable.
            "people_also_ask_click_depth": 4,
        }]);
        if wait_for_ai {
            body[0]["load_async_ai_overview"] = json!(true);
        }
        let value = self
            .post("/v3/serp/google/organic/live/advanced", body)
            .await?;

        let mut out = Findings::default();
        for task in value
            .get("tasks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let code = task.get("status_code").and_then(Value::as_i64).unwrap_or(0);
            if code != 20000 {
                let m = task
                    .get("status_message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                anyhow::bail!("serp task status {code}: {m}");
            }
            for result in task
                .get("result")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let items = match result.get("items").and_then(Value::as_array) {
                    Some(i) => i,
                    None => continue,
                };
                for item in items {
                    match item.get("type").and_then(Value::as_str) {
                        Some("ai_overview") => {
                            // The answer arrives as a list of blocks; join their text.
                            let text: String = item
                                .get("items")
                                .and_then(Value::as_array)
                                .map(|blocks| {
                                    blocks
                                        .iter()
                                        .filter_map(|b| b.get("text").and_then(Value::as_str))
                                        .collect::<Vec<_>>()
                                        .join("\n\n")
                                })
                                .unwrap_or_default();
                            if !text.trim().is_empty() {
                                out.ai_overview = Some(text);
                            }
                            for r in item
                                .get("references")
                                .and_then(Value::as_array)
                                .into_iter()
                                .flatten()
                            {
                                if let Some(d) = r.get("domain").and_then(Value::as_str) {
                                    if !out.ai_sources.iter().any(|x| x == d) {
                                        out.ai_sources.push(d.to_string());
                                    }
                                }
                            }
                        }
                        Some("people_also_ask") => {
                            for q in item
                                .get("items")
                                .and_then(Value::as_array)
                                .into_iter()
                                .flatten()
                            {
                                if let Some(t) = q.get("title").and_then(Value::as_str) {
                                    out.questions.push(t.to_string());
                                }
                            }
                        }
                        Some("related_searches") => {
                            for r in item
                                .get("items")
                                .and_then(Value::as_array)
                                .into_iter()
                                .flatten()
                            {
                                if let Some(t) = r.as_str() {
                                    out.related.push(t.to_string());
                                }
                            }
                        }
                        Some("organic") => {
                            // Collect a wider pool; research() trims to
                            // COMPETITORS after dropping off-language pages.
                            if out.competitors.len() >= COMPETITORS * 2 {
                                continue;
                            }
                            let Some(url) = item.get("url").and_then(Value::as_str) else {
                                continue;
                            };
                            out.competitors.push(Competitor {
                                rank: item
                                    .get("rank_absolute")
                                    .and_then(Value::as_i64)
                                    .unwrap_or(0) as i32,
                                url: url.to_string(),
                                domain: {
                                    let d = item
                                        .get("domain")
                                        .and_then(Value::as_str)
                                        .unwrap_or_default()
                                        .to_string();
                                    // google.com/goto results still name the
                                    // real site in the breadcrumb
                                    // ("https://www.filmweb.pl › vod › ...").
                                    if is_google_redirect(url) {
                                        item.get("breadcrumb")
                                            .and_then(Value::as_str)
                                            .and_then(|b| host_of(b.split_whitespace().next().unwrap_or("")))
                                            .unwrap_or(d)
                                    } else {
                                        d
                                    }
                                },
                                title: item.get("title").and_then(Value::as_str).map(String::from),
                                description: item
                                    .get("description")
                                    .and_then(Value::as_str)
                                    .map(String::from),
                                headings: Vec::new(),
                                parsed: false,
                                content: None,
                                domain_rank: None,
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
        Ok(out)
    }

    /// Reads a page's heading structure. Returns an empty list when the page
    /// yields nothing, which happens for about two in five pages.
    #[cfg(test)]
    async fn headings(&self, url: &str) -> Vec<Heading> {
        self.page(url).await.0
    }

    /// Domain authority (0-1000) for a set of domains, in one request.
    ///
    /// `backlinks/bulk_ranks` costs $0.024 per call regardless of how many
    /// domains it carries, so all of a brief's competitors go in together.
    async fn domain_ranks(
        &self,
        domains: &[String],
    ) -> anyhow::Result<std::collections::HashMap<String, i32>> {
        if domains.is_empty() {
            return Ok(Default::default());
        }
        let body = json!([{ "targets": domains }]);
        let value = self.post("/v3/backlinks/bulk_ranks/live", body).await?;

        let mut out = std::collections::HashMap::new();
        for task in value
            .get("tasks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            for result in task
                .get("result")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                for item in result
                    .get("items")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if let (Some(t), Some(r)) = (
                        item.get("target").and_then(Value::as_str),
                        item.get("rank").and_then(Value::as_i64),
                    ) {
                        out.insert(t.to_string(), r as i32);
                    }
                }
            }
        }
        Ok(out)
    }

    /// Reads a page's heading structure and body text in one call.
    ///
    /// Both come from the same `content_parsing` response, so keeping the text
    /// costs nothing beyond storage. Returns empty values when the page yields
    /// nothing, which happens for about two in five pages.
    async fn page(&self, url: &str) -> (Vec<Heading>, Option<String>) {
        let body = json!([{ "url": url, "enable_javascript": true }]);
        let value = match self.post("/v3/on_page/content_parsing/live", body).await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("content parsing failed for {url}: {e}");
                return (Vec::new(), None);
            }
        };

        let mut out = Vec::new();
        let mut text = String::new();
        for task in value
            .get("tasks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            for result in task
                .get("result")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                for item in result
                    .get("items")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let page = item.get("page_content");
                    // `main_topic` is the article proper; `secondary_topic` holds
                    // page furniture such as "Latest posts", which would only add
                    // noise to a content brief.
                    for section in page
                        .and_then(|p| p.get("main_topic"))
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        if let Some(title) = section.get("h_title").and_then(Value::as_str) {
                            if title.trim().is_empty() {
                                continue;
                            }
                            out.push(Heading {
                                level: section.get("level").and_then(Value::as_i64).unwrap_or(2)
                                    as i32,
                                title: title.trim().to_string(),
                            });
                        }
                        // The prose under each heading. `primary_content` is
                        // the article body; secondary content is sidebars.
                        for block in section
                            .get("primary_content")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                        {
                            if let Some(t) = block.get("text").and_then(Value::as_str) {
                                let t = t.trim();
                                if !t.is_empty() {
                                    text.push_str(t);
                                    text.push('\n');
                                }
                            }
                        }
                    }
                }
            }
        }
        let text = if text.trim().is_empty() {
            None
        } else {
            Some(text)
        };
        (out, text)
    }
}

fn is_google_redirect(url: &str) -> bool {
    host_of(url).is_some_and(|h| h == "google.com" || h.ends_with(".google.com"))
        && url.contains("/goto?")
}

/// Host without "www.", as the rest of the app stores domains.
fn host_of(url: &str) -> Option<String> {
    let rest = url.split("://").nth(1)?;
    let host = rest.split(['/', '?', '#']).next()?.to_lowercase();
    Some(host.trim_start_matches("www.").to_string()).filter(|h| !h.is_empty())
}

/// Follows Google's redirect hops (google.com -> www.google.com -> site)
/// without fetching the destination page itself.
async fn resolve_redirect(url: &str) -> Option<String> {
    let no_follow = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .user_agent("Mozilla/5.0")
        .build()
        .ok()?;
    let mut current = url.to_string();
    for _ in 0..4 {
        let resp = match no_follow.get(&current).send().await {
            Ok(r) => r,
            Err(e) => {
                tracing::debug!("redirect hop failed: {e}");
                return None;
            }
        };
        if !resp.status().is_redirection() {
            tracing::debug!("redirect hop returned {}", resp.status());
            return None;
        }
        let next = resp
            .headers()
            .get(reqwest::header::LOCATION)?
            .to_str()
            .ok()?
            .to_string();
        if !is_google_redirect(&next) && !next.contains("google.com/goto") {
            return Some(next);
        }
        current = next;
    }
    None
}

#[async_trait::async_trait]
impl ResearchSource for SerpSource {
    fn name(&self) -> &'static str {
        "google-serp"
    }

    async fn research(
        &self,
        topic: &str,
        language: &str,
        country: &str,
    ) -> anyhow::Result<Findings> {
        let mut findings = self.serp(topic, language, country).await?;

        // Google now hands some results out as google.com/goto redirects,
        // which made every competitor read "google.com". Follow them to the
        // real page so domains, parsing and citation checks see the site.
        let resolved: Vec<(usize, Option<String>)> = stream::iter(
            findings
                .competitors
                .iter()
                .enumerate()
                .filter(|(_, c)| is_google_redirect(&c.url))
                .map(|(i, c)| (i, c.url.clone()))
                .collect::<Vec<_>>(),
        )
        .map(|(i, url)| async move {
            // Google throttles bursts of /goto hits, so retry with a pause.
            let mut got = None;
            for attempt in 0..3u64 {
                if attempt > 0 {
                    tokio::time::sleep(Duration::from_millis(700 * attempt)).await;
                }
                got = resolve_redirect(&url).await;
                if got.is_some() {
                    break;
                }
            }
            if got.is_none() {
                tracing::warn!("could not resolve google redirect {}", &url[..url.len().min(80)]);
            }
            (i, got)
        })
        .buffer_unordered(2)
        .collect()
        .await;
        for (i, real) in resolved {
            if let Some(real) = real {
                let c = &mut findings.competitors[i];
                c.domain = host_of(&real).unwrap_or_else(|| c.domain.clone());
                c.url = real;
            }
        }

        // Keep the brief in the market's language: brand queries pull in
        // Portuguese, Turkish and Russian pages whose headings then leaked
        // into the brief and drafts.
        let before = findings.competitors.len();
        findings.competitors.retain(|c| {
            let text = format!(
                "{} {}",
                c.title.as_deref().unwrap_or(""),
                c.description.as_deref().unwrap_or("")
            );
            // A title that is a bare URL ("https://kinootsev.ru/...") says
            // where the page lives even when the redirect did not resolve.
            let title_host = c.title.as_deref().and_then(host_of);
            let off_market = super::lang::foreign_tld(&c.domain, country)
                || title_host.is_some_and(|h| super::lang::foreign_tld(&h, country));
            !off_market && !super::lang::is_foreign(&text, language)
        });
        let dropped = before - findings.competitors.len();
        if dropped > 0 {
            tracing::info!("dropped {dropped} off-language results for `{topic}` ({language})");
        }
        findings.competitors.truncate(COMPETITORS);

        // Parse competitors in parallel. Failures are absorbed per page so one
        // unreadable site cannot cost us the whole brief.
        let parsed: Vec<(String, (Vec<Heading>, Option<String>))> = stream::iter(
            findings
                .competitors
                .iter()
                .map(|c| c.url.clone())
                .collect::<Vec<_>>(),
        )
        .map(|url| {
            let this = self.clone();
            async move {
                let page = this.page(&url).await;
                (url, page)
            }
        })
        .buffer_unordered(PARSE_CONCURRENCY)
        .collect()
        .await;

        for (url, (headings, content)) in parsed {
            if let Some(c) = findings.competitors.iter_mut().find(|c| c.url == url) {
                c.parsed = !headings.is_empty();
                c.headings = headings;
                c.content = content;
            }
        }

        // Authority of each competing domain, one bulk call for all of them.
        // Failure here is not failure of the brief: the ranks are a hint about
        // difficulty, and a brief without them is still a brief.
        let domains: Vec<String> = findings
            .competitors
            .iter()
            .map(|c| c.domain.trim_start_matches("www.").to_string())
            .collect();
        match self.domain_ranks(&domains).await {
            Ok(ranks) => {
                for c in findings.competitors.iter_mut() {
                    let key = c.domain.trim_start_matches("www.");
                    c.domain_rank = ranks.get(key).copied();
                }
            }
            Err(e) => tracing::warn!("domain ranks unavailable: {e}"),
        }

        Ok(findings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shapes below are trimmed from real API responses.
    fn serp_body() -> Value {
        json!({
            "status_code": 20000,
            "tasks": [{
                "status_code": 20000,
                "result": [{
                    "items": [
                        {
                            "type": "ai_overview",
                            "items": [
                                {"text": "Aby odkamienić ekspres, użyj płynu."},
                                {"text": "Uruchom program odkamieniania."}
                            ],
                            "references": [
                                {"domain": "cleangang.pl"},
                                {"domain": "delonghi.com"},
                                {"domain": "cleangang.pl"}
                            ]
                        },
                        {
                            "type": "people_also_ask",
                            "items": [
                                {"title": "Czy octem można odkamieniać ekspres?"},
                                {"title": "Jak często odkamieniać?"}
                            ]
                        },
                        {"type": "related_searches", "items": ["odkamieniacz do ekspresu"]},
                        {
                            "type": "organic", "rank_absolute": 5,
                            "url": "https://cleangang.pl/a", "domain": "cleangang.pl",
                            "title": "Jak odkamienić", "description": "Poradnik"
                        },
                        {
                            "type": "organic", "rank_absolute": 6,
                            "url": "https://coffeedesk.pl/b", "domain": "coffeedesk.pl",
                            "title": "Odkamienianie", "description": null
                        },
                        {"type": "video", "url": "https://youtube.com/x"}
                    ]
                }]
            }]
        })
    }

    #[tokio::test]
    async fn extracts_ai_overview_questions_and_competitors() -> anyhow::Result<()> {
        let body = serp_body();
        let app = axum::Router::new().route(
            "/v3/serp/google/organic/live/advanced",
            axum::routing::post(move || {
                let body = body.clone();
                async move { axum::Json(body) }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let (shutdown, stopped) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await
        });

        let src = SerpSource::new("l".into(), "p".into(), format!("http://{addr}"))?;
        let f = src.serp("jak odkamienić ekspres", "pl", "pl").await?;

        // Blocks are joined into one answer.
        assert!(f
            .ai_overview
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("missing AI overview"))?
            .contains("płynu"));
        assert!(f
            .ai_overview
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("missing AI overview"))?
            .contains("program"));
        // Cited domains are deduplicated: this is the AEO target list.
        assert_eq!(f.ai_sources, ["cleangang.pl", "delonghi.com"]);
        assert_eq!(f.questions.len(), 2);
        assert_eq!(f.related, ["odkamieniacz do ekspresu"]);
        // Only organic results become competitors; videos are ignored.
        assert_eq!(f.competitors.len(), 2);
        assert_eq!(f.competitors[0].rank, 5);
        assert!(!f.competitors[0].parsed);
        let _ = shutdown.send(());
        server.await??;
        Ok(())
    }

    #[tokio::test]
    async fn a_serp_without_ai_overview_is_not_an_error() -> anyhow::Result<()> {
        // Measured: roughly half of topics have no AI answer. Shopping and brand
        // queries in particular. The brief must still be produced.
        let body = json!({
            "status_code": 20000,
            "tasks": [{"status_code": 20000, "result": [{"items": [
                {"type": "organic", "rank_absolute": 1,
                 "url": "https://x.example/a", "domain": "x.example", "title": "T"}
            ]}]}]
        });
        let app = axum::Router::new().route(
            "/v3/serp/google/organic/live/advanced",
            axum::routing::post(move || {
                let body = body.clone();
                async move { axum::Json(body) }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let (shutdown, stopped) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await
        });

        let src = SerpSource::new("l".into(), "p".into(), format!("http://{addr}"))?;
        let f = src.serp("ekspres delonghi", "pl", "pl").await?;
        assert!(f.ai_overview.is_none());
        assert!(f.ai_sources.is_empty());
        assert_eq!(f.competitors.len(), 1);
        let _ = shutdown.send(());
        server.await??;
        Ok(())
    }

    #[tokio::test]
    async fn unparseable_page_yields_no_headings_rather_than_failing() -> anyhow::Result<()> {
        // About 39% of pages return no structure at all.
        let app = axum::Router::new().route(
            "/v3/on_page/content_parsing/live",
            axum::routing::post(|| async {
                axum::Json(json!({
                    "status_code": 20000,
                    "tasks": [{"status_code": 20000, "result": [{"items": null}]}]
                }))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let (shutdown, stopped) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await
        });

        let src = SerpSource::new("l".into(), "p".into(), format!("http://{addr}"))?;
        assert!(src.headings("https://x.example").await.is_empty());
        let _ = shutdown.send(());
        server.await??;
        Ok(())
    }

    #[tokio::test]
    async fn keeps_only_the_article_headings() -> anyhow::Result<()> {
        // `secondary_topic` holds page furniture ("Latest posts", "Newsletter"),
        // which would pollute a content brief.
        let app = axum::Router::new().route(
            "/v3/on_page/content_parsing/live",
            axum::routing::post(|| async {
                axum::Json(json!({
                    "status_code": 20000,
                    "tasks": [{"status_code": 20000, "result": [{"items": [{
                        "page_content": {
                            "main_topic": [
                                {"level": 1, "h_title": "Jak odkamienić ekspres"},
                                {"level": 2, "h_title": "Dlaczego to ważne"},
                                {"level": 2, "h_title": "   "}
                            ],
                            "secondary_topic": [
                                {"level": 2, "h_title": "Latest Blog Posts"}
                            ]
                        }
                    }]}]}]
                }))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let (shutdown, stopped) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = stopped.await;
                })
                .await
        });

        let src = SerpSource::new("l".into(), "p".into(), format!("http://{addr}"))?;
        let h = src.headings("https://x.example").await;
        assert_eq!(
            h.len(),
            2,
            "blank titles and page furniture must be dropped"
        );
        assert_eq!(h[0].title, "Jak odkamienić ekspres");
        let _ = shutdown.send(());
        server.await??;
        Ok(())
    }
}

#[cfg(test)]
mod redirect_tests {
    use super::*;

    #[test]
    fn spots_google_redirects_and_reads_hosts() {
        assert!(is_google_redirect("https://google.com/goto?url=CAES"));
        assert!(is_google_redirect("https://www.google.com/goto?url=CAES"));
        assert!(!is_google_redirect("https://www.filmweb.pl/goto?x"));
        assert_eq!(host_of("https://www.filmweb.pl").as_deref(), Some("filmweb.pl"));
        assert_eq!(host_of("Komentarzy: 1"), None);
    }
}
