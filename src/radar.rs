//! Local answer discovery with immutable saved search snapshots. No provider calls.
use leptos::form::ActionForm;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const CORPUS_LIMIT: usize = 5_000;
pub const DISPLAY_LIMIT: usize = 100;

/// Deliberately strict ASCII DNS input. International domains must use punycode.
/// Paths are ignored, but ambiguous authorities, credentials and unsafe schemes are not.
pub fn normalize_host(input: &str) -> Result<String, String> {
    let input = input.trim();
    if input.is_empty()
        || input.len() > 4096
        || input.chars().any(|c| c.is_whitespace() || c.is_control())
        || input.contains('\\')
    {
        return Err("Enter a valid domain or HTTP(S) URL.".into());
    }
    let lower = input.to_ascii_lowercase();
    let rest = if let Some(s) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    {
        s
    } else {
        if lower.contains("://") || lower.starts_with('/') {
            return Err("Only domain names and HTTP(S) URLs are supported.".into());
        }
        lower.as_str()
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return Err("URLs with credentials are not allowed.".into());
    }
    let host = if let Some((h, p)) = authority.split_once(':') {
        if p.is_empty()
            || !p.bytes().all(|b| b.is_ascii_digit())
            || p.parse::<u16>().ok().filter(|p| *p > 0).is_none()
        {
            return Err("Invalid host or port.".into());
        }
        h
    } else {
        authority
    };
    let host = host.strip_suffix('.').unwrap_or(host);
    let host = host.strip_prefix("www.").unwrap_or(host);
    if host.len() > 253
        || !host.contains('.')
        || host.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        || !host
            .rsplit('.')
            .next()
            .unwrap_or("")
            .bytes()
            .any(|b| b.is_ascii_alphabetic())
    {
        return Err("Enter a valid DNS domain (use punycode for international domains).".into());
    }
    Ok(host.to_owned())
}

pub fn host_matches(host: &str, domain: &str, subdomains: bool) -> bool {
    host == domain
        || (subdomains
            && host
                .strip_suffix(domain)
                .is_some_and(|prefix| prefix.ends_with('.')))
}

pub fn safe_source_url(value: &str) -> Option<String> {
    // Do not trim links: reject hidden control/whitespace and browser parser ambiguity.
    if value != value.trim() {
        return None;
    }
    let lower = value.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return None;
    }
    normalize_host(value).ok().map(|_| value.to_owned())
}

pub fn text_mentions(answer: &str, domain: &str, subdomains: bool) -> bool {
    answer
        .split(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '@')))
        .filter_map(|token| normalize_host(token.trim_matches('.')).ok())
        .any(|host| host_matches(&host, domain, subdomains))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RadarRecord {
    pub prompt: String,
    pub answer: String,
    pub recorded_at: String,
    pub timestamp_basis: String,
    pub engine: String,
    pub language: String,
    pub country: String,
    pub internal_link: Option<String>,
    pub urls: Vec<String>,
    pub domains: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RadarMatch {
    pub record: RadarRecord,
    pub mentioned: bool,
    pub recorded_source: bool,
    pub matching_urls: Vec<String>,
    pub matching_domains: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RadarResults {
    pub domain: String,
    pub total_available: usize,
    pub examined: usize,
    pub matching_records: usize,
    pub distinct_prompts: usize,
    pub oldest_examined: Option<String>,
    pub newest_examined: Option<String>,
    pub matches: Vec<RadarMatch>,
    /// Matching records whose answer text names the domain; None in
    /// snapshots saved before this was counted
    #[serde(default)]
    pub mentioned_records: Option<usize>,
    /// For each matching prompt, how many examined records asked it, so a
    /// question can read "4 of 4". Empty in older snapshots
    #[serde(default)]
    pub prompt_runs: Vec<(String, usize)>,
}

pub fn match_corpus(
    records: Vec<RadarRecord>,
    total_available: usize,
    domain: String,
    subdomains: bool,
) -> RadarResults {
    let mut result = RadarResults {
        domain: domain.clone(),
        total_available,
        examined: records.len(),
        matching_records: 0,
        distinct_prompts: 0,
        oldest_examined: records.last().map(|r| r.recorded_at.clone()),
        newest_examined: records.first().map(|r| r.recorded_at.clone()),
        matches: Vec::new(),
        mentioned_records: Some(0),
        prompt_runs: Vec::new(),
    };
    let mut prompts = HashSet::new();
    let mut asked: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for record in &records {
        *asked.entry(record.prompt.clone()).or_default() += 1;
    }
    for record in records {
        let mentioned = text_mentions(&record.answer, &domain, subdomains);
        let mut matching_urls: Vec<String> = record
            .urls
            .iter()
            .filter_map(|url| {
                let safe = safe_source_url(url)?;
                host_matches(&normalize_host(&safe).ok()?, &domain, subdomains).then_some(safe)
            })
            .collect();
        matching_urls.sort();
        matching_urls.dedup();
        let mut matching_domains: Vec<String> = record
            .domains
            .iter()
            .filter_map(|d| normalize_host(d).ok())
            .filter(|d| host_matches(d, &domain, subdomains))
            .collect();
        matching_domains.sort();
        matching_domains.dedup();
        let recorded_source = !matching_urls.is_empty() || !matching_domains.is_empty();
        if mentioned || recorded_source {
            result.matching_records += 1;
            if mentioned {
                result.mentioned_records = result.mentioned_records.map(|n| n + 1);
            }
            prompts.insert(record.prompt.clone());
            if result.matches.len() < DISPLAY_LIMIT {
                result.matches.push(RadarMatch {
                    record,
                    mentioned,
                    recorded_source,
                    matching_urls,
                    matching_domains,
                });
            }
        }
    }
    result.distinct_prompts = prompts.len();
    let mut runs: Vec<(String, usize)> = prompts
        .into_iter()
        .map(|p| {
            let n = asked.get(&p).copied().unwrap_or(0);
            (p, n)
        })
        .collect();
    runs.sort();
    result.prompt_runs = runs;
    result
}

/// Filters apply before the latest-record cap. Window count is before LIMIT.
#[cfg(feature = "ssr")]
const CORPUS_SQL: &str = r#"
with corpus as (
 select 'run:' || r.id::text || ':' || a.question as record_key,
        a.question as prompt, a.answer, r.created_at as recorded_at,
        'Run creation time (answer capture time not stored)'::text as timestamp_basis,
        'perplexity'::text as engine, r.language, r.country,
        case when r.search_id is not null then '/search/' || r.search_id::text end as internal_link,
        a.urls, a.domains
 from ai_answers a join ai_answer_runs r on r.id = a.run_id
 where r.project_id = $5
 union all
 select 'brief-answer:' || b.id::text || ':' || e.n::text,
        coalesce(e.item->>'question', b.topic), e.item->>'answer', b.created_at,
        'Brief creation time (answer capture time not stored)', 'perplexity', b.language, b.country,
        '/brief/' || b.id::text,
        coalesce(e.item->'urls', '[]'::jsonb), coalesce(e.item->'domains', '[]'::jsonb)
 from briefs b cross join lateral jsonb_array_elements(
     case when jsonb_typeof(b.ai_answers) = 'array' then b.ai_answers else '[]'::jsonb end
 ) with ordinality e(item, n)
 where jsonb_typeof(e.item->'answer') = 'string' and b.project_id = $5
 union all
 select 'brief-aio:' || b.id::text, b.topic, b.ai_overview, b.created_at,
        'Brief creation time (overview capture time not stored)', 'google_aio', b.language, b.country,
        '/brief/' || b.id::text, '[]'::jsonb, b.ai_sources
 from briefs b where b.ai_overview is not null and b.project_id = $5
)
select prompt, answer, recorded_at, timestamp_basis, engine, language, country, internal_link,
       urls, domains, count(*) over() as total_available
from corpus
where answer ~ '[^[:space:]]'
  and ($1 = '' or engine = $1) and ($2 = '' or lower(country) = $2) and ($3 = '' or lower(language) = $3)
order by recorded_at desc, record_key asc limit $4
"#;

#[cfg(feature = "ssr")]
pub async fn load_corpus(
    pool: &sqlx::PgPool,
    project: uuid::Uuid,
    engine: &str,
    country: &str,
    language: &str,
) -> Result<(Vec<RadarRecord>, usize), sqlx::Error> {
    use sqlx::Row;
    let rows = sqlx::query(CORPUS_SQL)
        .bind(engine)
        .bind(country)
        .bind(language)
        .bind(CORPUS_LIMIT as i64)
        .bind(project)
        .fetch_all(pool)
        .await?;
    let total = rows
        .first()
        .map(|r| r.try_get::<i64, _>("total_available"))
        .transpose()?
        .unwrap_or(0);
    let total = usize::try_from(total).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let strings = |v: serde_json::Value| {
        v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    let records = rows
        .into_iter()
        .map(|r| {
            Ok(RadarRecord {
                prompt: r.try_get("prompt")?,
                answer: r.try_get("answer")?,
                recorded_at: r
                    .try_get::<chrono::DateTime<chrono::Utc>, _>("recorded_at")?
                    .to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
                timestamp_basis: r.try_get("timestamp_basis")?,
                engine: r.try_get("engine")?,
                language: r.try_get("language")?,
                country: r.try_get("country")?,
                internal_link: r.try_get("internal_link")?,
                urls: strings(r.try_get("urls")?),
                domains: strings(r.try_get("domains")?),
            })
        })
        .collect::<Result<Vec<_>, sqlx::Error>>()?;
    Ok((records, total))
}

pub const HISTORY_PAGE_SIZE: i64 = 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RadarSearchSummary {
    pub id: String,
    pub domain: String,
    pub engine: String,
    pub country: String,
    pub language: String,
    pub subdomains: bool,
    pub created_at: String,
    /// Matching records in the snapshot, for the history list
    #[serde(default)]
    pub matches: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedRadarSearch {
    pub search: RadarSearchSummary,
    pub results: RadarResults,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RadarHistoryPage {
    pub entries: Vec<RadarSearchSummary>,
    pub has_more: bool,
}

#[cfg(feature = "ssr")]
fn history_summary(row: &sqlx::postgres::PgRow) -> Result<RadarSearchSummary, sqlx::Error> {
    use sqlx::Row;
    Ok(RadarSearchSummary {
        id: row.try_get::<uuid::Uuid, _>("id")?.to_string(),
        domain: row.try_get("domain")?,
        engine: row.try_get("engine")?,
        country: row.try_get("country")?,
        language: row.try_get("language")?,
        subdomains: row.try_get("subdomains")?,
        created_at: row
            .try_get::<chrono::DateTime<chrono::Utc>, _>("created_at")?
            .to_rfc3339(),
        matches: row.try_get::<Option<i64>, _>("matches").ok().flatten(),
    })
}

#[cfg(feature = "ssr")]
pub async fn save_radar_search(
    pool: &sqlx::PgPool,
    project: uuid::Uuid,
    results: RadarResults,
    engine: &str,
    country: &str,
    language: &str,
    subdomains: bool,
) -> Result<SavedRadarSearch, sqlx::Error> {
    let snapshot = serde_json::to_string(&results).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let row = sqlx::query("insert into radar_searches (id, domain, engine, country, language, subdomains, result_snapshot, project_id) values ($1,$2,$3,$4,$5,$6,$7::jsonb,$8) returning *")
        .bind(uuid::Uuid::new_v4()).bind(&results.domain).bind(engine).bind(country)
        .bind(language).bind(subdomains).bind(snapshot).bind(project).fetch_one(pool).await?;
    let mut search = history_summary(&row)?;
    search.matches = i64::try_from(results.matching_records).ok();
    Ok(SavedRadarSearch { search, results })
}

#[cfg(feature = "ssr")]
pub async fn load_radar_history(
    pool: &sqlx::PgPool,
    project: uuid::Uuid,
    offset: i64,
    limit: i64,
) -> Result<RadarHistoryPage, sqlx::Error> {
    let limit = limit.clamp(1, 100);
    let rows = sqlx::query("select id, domain, engine, country, language, subdomains, created_at, (result_snapshot->>'matching_records')::bigint as matches from radar_searches where project_id = $3 order by created_at desc, id desc limit $1 offset $2")
        .bind(limit + 1).bind(offset.max(0)).bind(project).fetch_all(pool).await?;
    let has_more = rows.len() > limit as usize;
    let entries = rows
        .iter()
        .take(limit as usize)
        .map(history_summary)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(RadarHistoryPage { entries, has_more })
}

#[cfg(feature = "ssr")]
pub async fn load_radar_search(
    pool: &sqlx::PgPool,
    project: uuid::Uuid,
    id: &str,
) -> Result<Option<SavedRadarSearch>, sqlx::Error> {
    use sqlx::Row;
    let id = uuid::Uuid::parse_str(id)
        .map_err(|_| sqlx::Error::Protocol("Invalid saved search ID.".into()))?;
    let row = sqlx::query(
        "select *, result_snapshot::text as snapshot from radar_searches where id = $1 and project_id = $2",
    )
    .bind(id)
    .bind(project)
    .fetch_optional(pool)
    .await?;
    row.map(|row| {
        let results = serde_json::from_str(&row.try_get::<String, _>("snapshot")?)
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
        Ok(SavedRadarSearch {
            search: history_summary(&row)?,
            results,
        })
    })
    .transpose()
}

#[server]
pub async fn list_radar_history(offset: i64) -> Result<RadarHistoryPage, ServerFnError> {
    let state = crate::app::ssr::state()?;
    let project = crate::app::ssr::project()?;
    load_radar_history(&state.pool, project, offset, HISTORY_PAGE_SIZE)
        .await
        .map_err(|e| {
            tracing::warn!("Radar history: {e}");
            ServerFnError::new("Saved searches could not be loaded. Please try again.")
        })
}

#[server]
pub async fn get_radar_search(id: String) -> Result<SavedRadarSearch, ServerFnError> {
    uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("Invalid saved search ID."))?;
    let state = crate::app::ssr::state()?;
    let project = crate::app::ssr::project()?;
    load_radar_search(&state.pool, project, &id)
        .await
        .map_err(|e| {
            tracing::warn!("Radar snapshot: {e}");
            ServerFnError::new("The saved search could not be loaded. Please try again.")
        })?
        .ok_or_else(|| ServerFnError::new("Saved search not found. It may have been removed."))
}

#[server]
pub async fn search_radar(
    domain: String,
    engine: String,
    country: String,
    language: String,
    subdomains: Option<String>,
) -> Result<SavedRadarSearch, ServerFnError> {
    let domain = normalize_host(&domain).map_err(ServerFnError::new)?;
    if !matches!(engine.as_str(), "" | "perplexity" | "google_aio") {
        return Err(ServerFnError::new("Choose a supported engine."));
    }
    let country = country.trim().to_ascii_lowercase();
    let language = language.trim().to_ascii_lowercase();
    for value in [&country, &language] {
        if value.len() > 32 || !value.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') {
            return Err(ServerFnError::new(
                "Use a country/language code, or leave the filter empty.",
            ));
        }
    }
    let state = crate::app::ssr::state()?;
    let project = crate::app::ssr::writer()?;
    let (records, total) = load_corpus(&state.pool, project, &engine, &country, &language).await.map_err(|e| {
        tracing::warn!("Radar corpus query failed: {e}");
        ServerFnError::new("The local corpus could not be read. Please try again. No provider was called and no job was queued.")
    })?;
    let results = match_corpus(records, total, domain, subdomains.is_some());
    save_radar_search(&state.pool, project, results, &engine, &country, &language, subdomains.is_some()).await
        .map_err(|e| { tracing::warn!("Radar save failed: {e}"); ServerFnError::new("The search could not be saved. Please try again. No provider was called and no job was queued.") })
}

/// One question the domain shows up for, its matching records folded
#[derive(Clone, Debug)]
pub struct RadarQuestion {
    pub prompt: String,
    /// Matching records for this question
    pub answers: usize,
    /// Examined records that asked it, matching or not; None in older snapshots
    pub asked: Option<usize>,
    /// Records whose answer text names the domain
    pub named: usize,
    /// Records listing the domain among their sources
    pub sourced: usize,
    /// The domain's pages among the sources, first seen first
    pub pages: Vec<String>,
    /// Recorded dates, newest first
    pub dates: Vec<String>,
    pub link: Option<String>,
    /// The newest matching record, for reading the answer
    pub newest: RadarRecord,
}

/// The matches folded by exact question, the most often matched first
pub fn questions(r: &RadarResults) -> Vec<RadarQuestion> {
    let mut out: Vec<RadarQuestion> = Vec::new();
    // Matches arrive newest first
    for m in &r.matches {
        match out.iter_mut().find(|q| q.prompt == m.record.prompt) {
            Some(q) => {
                q.answers += 1;
                q.named += usize::from(m.mentioned);
                q.sourced += usize::from(m.recorded_source);
                for u in &m.matching_urls {
                    if !q.pages.contains(u) {
                        q.pages.push(u.clone());
                    }
                }
                q.dates.push(m.record.recorded_at.clone());
                if q.link.is_none() {
                    q.link = m.record.internal_link.clone();
                }
            }
            None => out.push(RadarQuestion {
                prompt: m.record.prompt.clone(),
                answers: 1,
                asked: r.prompt_runs.iter().find(|(p, _)| p == &m.record.prompt).map(|(_, n)| *n),
                named: usize::from(m.mentioned),
                sourced: usize::from(m.recorded_source),
                pages: m.matching_urls.clone(),
                dates: vec![m.record.recorded_at.clone()],
                link: m.record.internal_link.clone(),
                newest: m.record.clone(),
            }),
        }
    }
    out.sort_by(|a, b| b.answers.cmp(&a.answers).then_with(|| b.dates.first().cmp(&a.dates.first())));
    out
}

/// The domain's pages among the sources, each with how many questions list it
pub fn cited_pages(r: &RadarResults) -> Vec<(String, usize)> {
    let mut by: Vec<(String, HashSet<&str>)> = Vec::new();
    for m in &r.matches {
        for u in &m.matching_urls {
            match by.iter_mut().find(|(x, _)| x == u) {
                Some((_, s)) => {
                    s.insert(m.record.prompt.as_str());
                }
                None => by.push((u.clone(), HashSet::from([m.record.prompt.as_str()]))),
            }
        }
    }
    let mut out: Vec<(String, usize)> = by.into_iter().map(|(u, s)| (u, s.len())).collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

/// "/indywidualny/kredyty/" for a page on the searched domain itself, the
/// host kept for a subdomain
pub fn page_path(url: &str, domain: &str) -> String {
    let rest = url.trim_start_matches("https://").trim_start_matches("http://");
    let (host, path) = rest.split_once('/').map_or((rest, "/".to_string()), |(h, p)| (h, format!("/{p}")));
    let host = host.trim_start_matches("www.");
    if host.eq_ignore_ascii_case(domain) {
        path
    } else {
        format!("{host}{path}")
    }
}

/// "Oct 27" from a stored RFC3339 time; the value itself when unfamiliar
fn short_day(value: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    (|| {
        let month = value.get(5..7)?.parse::<usize>().ok()?;
        let day = value.get(8..10)?.parse::<u8>().ok()?;
        Some(format!("{} {day}", MONTHS.get(month.checked_sub(1)?)?))
    })()
    .unwrap_or_else(|| value.to_owned())
}

/// "Oct 27 · Oct 20 · Sep 11 ×2": days newest first, repeats counted
fn day_list(dates: &[String]) -> String {
    let mut out: Vec<(String, usize)> = Vec::new();
    for d in dates {
        let d = short_day(d);
        match out.last_mut() {
            Some((last, n)) if *last == d => *n += 1,
            _ => out.push((d, 1)),
        }
    }
    out.into_iter().map(|(d, n)| if n > 1 { format!("{d} ×{n}") } else { d }).collect::<Vec<_>>().join(" · ")
}

/// A sentence with one bold run and one orange run: the orange is what needs doing
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RadarSentence {
    pub pre: String,
    pub strong: String,
    pub mid: String,
    pub hot: String,
    pub post: String,
}

pub fn radar_sentence(r: &RadarResults) -> RadarSentence {
    let d = r.domain.clone();
    let n = r.matching_records;
    let q = r.distinct_prompts;
    if r.total_available == 0 {
        return RadarSentence { pre: "No answers are recorded for these filters yet. Radar reads only what research and briefs stored.".into(), ..Default::default() };
    }
    if n == 0 {
        return RadarSentence { pre: format!("{d} "), hot: "does not appear".into(), post: format!(" in any of the {} recorded answers, neither named nor among the sources.", r.examined), ..Default::default() };
    }
    let answers = format!("{n} {} to {q} {}", if n == 1 { "answer" } else { "answers" }, if q == 1 { "question" } else { "questions" });
    let named = r.mentioned_records.unwrap_or_else(|| r.matches.iter().filter(|m| m.mentioned).count());
    if named == 0 {
        RadarSentence { pre: format!("{d} is a source in "), strong: answers, mid: ", but ".into(), hot: "never named in the text".into(), post: ": the answers use its pages without saying whose they are.".into() }
    } else if named >= n {
        RadarSentence { pre: format!("{d} is named in the text of "), strong: if n == 1 { answers } else { format!("all {answers}") }, post: ".".into(), ..Default::default() }
    } else {
        RadarSentence { pre: format!("{d} shows up in "), strong: answers, post: format!(": named in the text in {named}, a source only in the other {}.", n - named), ..Default::default() }
    }
}

fn engine_short(engine: &str) -> &str {
    match engine {
        "" => "All engines",
        "google_aio" => "Google AI",
        "perplexity" => "Perplexity",
        other => other,
    }
}

fn market_label(country: &str, language: &str) -> String {
    match (country.is_empty(), language.is_empty()) {
        (true, true) => "any market".into(),
        (false, true) => country.to_uppercase(),
        (true, false) => language.to_uppercase(),
        (false, false) => format!("{} / {}", country.to_uppercase(), language.to_uppercase()),
    }
}

#[component]
pub fn RadarPage() -> impl IntoView {
    let action = ServerAction::<SearchRadar>::new();
    // Do not accept input before controlled values are attached during hydration.
    let ready = RwSignal::new(false);
    Effect::new(move |_| ready.set(true));
    let open = ServerAction::<GetRadarSearch>::new();
    let offset = RwSignal::new(0_i64);
    let refresh = RwSignal::new(0_u64);
    let selected = RwSignal::new(None::<Result<SavedRadarSearch, ServerFnError>>);
    let domain = RwSignal::new(String::new());
    let engine = RwSignal::new(String::new());
    // "pl-pl" as language-country, or empty for any market
    let market = RwSignal::new(String::new());
    let subdomains = RwSignal::new(false);
    let busy = move || action.pending().get() || open.pending().get();
    let restore = move |value: Result<SavedRadarSearch, ServerFnError>| {
        if let Ok(saved) = &value {
            domain.set(saved.search.domain.clone());
            engine.set(saved.search.engine.clone());
            market.set(if saved.search.country.is_empty() || saved.search.language.is_empty() {
                String::new()
            } else {
                format!("{}-{}", saved.search.language, saved.search.country)
            });
            subdomains.set(saved.search.subdomains);
        }
        selected.set(Some(value));
    };
    Effect::new(move |_| {
        if let Some(value) = action.value().get() {
            restore(value);
            offset.set(0);
            refresh.update(|n| *n += 1);
        }
    });
    Effect::new(move |_| {
        if let Some(value) = open.value().get() {
            restore(value);
        }
    });
    let history = ServerAction::<ListRadarHistory>::new();
    Effect::new(move |_| {
        refresh.get();
        history.dispatch(ListRadarHistory { offset: offset.get() });
    });
    #[cfg(feature = "hydrate")]
    {
        let query = leptos_router::hooks::use_query_map();
        let navigate = leptos_router::hooks::use_navigate();
        Effect::new(move |_| {
            if let Some(id) = query.read().get("saved") {
                let already_open = selected
                    .get_untracked()
                    .and_then(Result::ok)
                    .is_some_and(|saved| saved.search.id == id);
                if !already_open {
                    open.dispatch(GetRadarSearch { id });
                }
            }
        });
        // Nothing asked for: the newest saved search opens
        Effect::new(move |_| {
            if let Some(Ok(page)) = history.value().get() {
                let asked = query.read_untracked().get("saved").is_some();
                if !asked && selected.get_untracked().is_none() && !open.pending().get_untracked() {
                    if let Some(first) = page.entries.first() {
                        open.dispatch(GetRadarSearch { id: first.id.clone() });
                    }
                }
            }
        });
        Effect::new(move |_| {
            if let Some(Ok(saved)) = action.value().get() {
                navigate(
                    &format!("/radar?saved={}", saved.search.id),
                    leptos_router::NavigateOptions { replace: true, ..Default::default() },
                );
            }
        });
    }
    let split = move || {
        let m = market.get();
        m.split_once('-').map(|(l, c)| (l.to_string(), c.to_string())).unwrap_or_default()
    };

    view! {
        <div class="gp rd">
            <header class="gp-head">
                <h1>"Radar"</h1>
                <span class="bf-k">"Where a site shows up in the AI answers already recorded here: named in the text, or among the sources. It reads what is stored; no new calls, free."</span>
            </header>
            <section class="bf-card rd-form" aria-label="Search recorded answers">
                <ActionForm action=action attr:class="rd-form__f">
                    <label class="rd-dom"><span class="rd-sr">"Domain or page URL"</span>
                        <input name="domain" class="bf-in" type="text" required maxlength="4096" placeholder="Domain or page URL, e.g. mbank.pl"
                            disabled=move || !ready.get() prop:value=move || domain.get() on:input=move |ev| domain.set(event_target_value(&ev))/></label>
                    <label><span class="rd-sr">"Engine"</span>
                        <select name="engine" class="rs-market" disabled=move || !ready.get() prop:value=move || engine.get() on:change=move |ev| engine.set(event_target_value(&ev))>
                            <option value="">"All engines"</option>
                            <option value="perplexity">"Perplexity"</option>
                            <option value="google_aio">"Google AI Overview"</option>
                        </select></label>
                    <label><span class="rd-sr">"Market"</span>
                        <select class="rs-market" disabled=move || !ready.get() prop:value=move || market.get() on:change=move |ev| market.set(event_target_value(&ev))>
                            <option value="">"Any market"</option>
                            {crate::domain::MARKETS.iter().map(|m| view! {
                                <option value=format!("{}-{}", m.language, m.country)>{m.label}</option>
                            }).collect_view()}
                        </select></label>
                    <input type="hidden" name="country" prop:value=move || split().1/>
                    <input type="hidden" name="language" prop:value=move || split().0/>
                    <label class="rd-sub"><input name="subdomains" type="checkbox" value="1" disabled=move || !ready.get()
                        prop:checked=move || subdomains.get() on:change=move |ev| subdomains.set(event_target_checked(&ev))/>"Subdomains"</label>
                    <button type="submit" class="bf-btn bf-btn--primary gp-go" disabled=move || !ready.get() || busy()>
                        {move || if action.pending().get() { "Searching…" } else { "Search" }}
                    </button>
                </ActionForm>
            </section>

            <div class="gp-md">
                <nav class="bf-card gp-runs rd-runs" aria-label="Saved searches">
                    <h3>"Saved searches"</h3>
                    {move || match history.value().get() {
                        None => view! { <p class="bf-k rd-pad">"Loading…"</p> }.into_any(),
                        Some(Err(e)) => view! { <p class="error rd-pad">{e.to_string()}</p> }.into_any(),
                        Some(Ok(page)) if page.entries.is_empty() && offset.get_untracked() == 0 => view! {
                            <p class="bf-k rd-pad">"None yet. A search is saved as it runs."</p>
                        }.into_any(),
                        Some(Ok(page)) => {
                            let more = page.has_more;
                            view! {
                                {page.entries.into_iter().map(|e| {
                                    let id = e.id.clone();
                                    let meta = format!("{} · {} · {}", engine_short(&e.engine), if e.country.is_empty() { "Any".to_string() } else { e.country.to_uppercase() }, short_day(&e.created_at));
                                    let zero = e.matches == Some(0);
                                    view! {
                                        <a class="gp-run rd-run" href=format!("/radar?saved={}", e.id) data-zero=zero.then_some("")
                                            aria-current=move || selected.get().and_then(Result::ok).is_some_and(|s| s.search.id == id).then_some("true")>
                                            <b>{e.domain}</b>
                                            <span class="gp-run__v">{e.matches.map(|n| n.to_string()).unwrap_or_default()}</span>
                                            <span>{meta}</span>
                                        </a>
                                    }
                                }).collect_view()}
                                {(offset.get_untracked() > 0 || more).then(|| view! {
                                    <div class="rd-more">
                                        <button type="button" class="bf-btn rd-mini" disabled=move || offset.get() == 0 on:click=move |_| offset.update(|n| *n = (*n - HISTORY_PAGE_SIZE).max(0))>"Newer"</button>
                                        <button type="button" class="bf-btn rd-mini" disabled=!more on:click=move |_| offset.update(|n| *n += HISTORY_PAGE_SIZE)>"Older"</button>
                                    </div>
                                })}
                            }.into_any()
                        }
                    }}
                </nav>
                <div class="gp-det radar-result-status" aria-live="polite" aria-busy=move || if busy() { "true" } else { "false" }>
                    {move || match selected.get() {
                        _ if open.pending().get() && selected.get_untracked().is_none() => view! { <p class="bf-card bf-empty gp-empty">"Loading the saved search…"</p> }.into_any(),
                        None => view! {
                            <div class="bf-card gp-empty rd-empty">
                                <b>"Find a site in the recorded answers"</b>
                                <span class="bf-k">"Enter a domain above. Radar looks through the answers research and briefs already stored, for the domain named in the text or among the sources."</span>
                            </div>
                        }.into_any(),
                        Some(Err(e)) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                        Some(Ok(saved)) => view! { <RadarDetail saved=saved action=action/> }.into_any(),
                    }}
                </div>
            </div>
        </div>
    }
}

#[derive(Clone, Copy, PartialEq)]
enum RadarView {
    Questions,
    Pages,
}

#[component]
fn RadarDetail(saved: SavedRadarSearch, action: ServerAction<SearchRadar>) -> impl IntoView {
    let r = saved.results;
    let f = saved.search;
    let s = radar_sentence(&r);
    let qs = questions(&r);
    let pages = cited_pages(&r);
    let named = r.mentioned_records.unwrap_or_else(|| r.matches.iter().filter(|m| m.mentioned).count());
    let repeated = qs.iter().filter(|q| q.answers > 1).count();
    let dates = match (&r.oldest_examined, &r.newest_examined) {
        (Some(a), Some(b)) if short_day(a) != short_day(b) => format!(", {} – {}", short_day(a), short_day(b)),
        (Some(a), Some(_)) => format!(", {}", short_day(a)),
        _ => String::new(),
    };
    let kicker = format!(
        "{} · {} · {} recorded answers{} · saved {}",
        engine_label(&f.engine),
        market_label(&f.country, &f.language),
        r.examined,
        dates,
        short_day(&f.created_at)
    );
    let top_page = pages.first().map(|(u, _)| page_path(u, &r.domain));
    let view_as = RwSignal::new(RadarView::Questions);
    let open_q = RwSignal::new(if qs.is_empty() { None } else { Some(0usize) });
    let reading = RwSignal::new(None::<RadarQuestion>);
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        use wasm_bindgen::{closure::Closure, JsCast};
        if reading.with(Option::is_none) {
            return;
        }
        let Some(win) = web_sys::window() else { return };
        let cb = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
            if e.key() == "Escape" {
                reading.set(None);
            }
        });
        let _ = win.add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
        let cb = send_wrapper::SendWrapper::new(cb);
        on_cleanup(move || {
            if let Some(win) = web_sys::window() {
                let _ = win.remove_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
            }
            drop(cb);
        });
    });
    let rerun = f.clone();
    let method = format!(
        "{} answers recorded for these filters; the newest {} examined (at most {}). {} matching, across {} exact questions; the first {} are listed here.",
        r.total_available, r.examined, CORPUS_LIMIT, r.matching_records, r.distinct_prompts, DISPLAY_LIMIT
    );
    let older = r.total_available > r.examined;
    let n_q = qs.len();
    let n_p = pages.len();
    let max_p = pages.first().map_or(1, |p| p.1.max(1));
    let domain = StoredValue::new(r.domain.clone());
    let qs = StoredValue::new(qs);
    let pages = StoredValue::new(pages);
    let any = r.matching_records > 0;

    view! {
        <section class="bf-card rd-vd radar-saved-result" data-search-id=f.id.clone()>
            <span class="bf-k rd-vd__k">{kicker}</span>
            <p>{s.pre}{(!s.strong.is_empty()).then(|| view! { <b>{s.strong}</b> })}{s.mid}{(!s.hot.is_empty()).then(|| view! { <em>{s.hot}</em> })}{s.post}</p>
            <button type="button" class="bf-btn" disabled=move || action.pending().get()
                title="Search the recorded answers again with these filters; this one stays saved"
                on:click=move |_| { action.dispatch(SearchRadar { domain: rerun.domain.clone(), engine: rerun.engine.clone(), country: rerun.country.clone(), language: rerun.language.clone(), subdomains: rerun.subdomains.then(|| "1".into()) }); }>
                "Run again"
            </button>
        </section>

        {any.then(|| view! {
            <section class="bf-card pg-nums rd-nums">
                <div><span>{format!("Answers with {}", r.domain)}</span><b>{r.matching_records}</b><span>{format!("of {} recorded", r.examined)}</span></div>
                <div><span>"Questions"</span><b>{r.distinct_prompts}</b><span>{if repeated == 0 { "each matched once".to_string() } else { format!("{repeated} matched more than once") }}</span></div>
                <div><span>"Named in the text"</span><b data-hot=(named == 0).then_some("")>{named}</b><span>{if named == 0 { "a source only, every time".to_string() } else { format!("of {} answers", r.matching_records) }}</span></div>
                <div><span>"Pages cited"</span><b>{n_p}</b><span title=top_page.clone().unwrap_or_default()>{top_page.clone().map(|p| format!("top: {p}")).unwrap_or_else(|| "listed by domain only".into())}</span></div>
            </section>

            <section class="bf-card rd-tb">
                <div class="rd-tbh">
                    <div class="rs-seg" role="tablist" aria-label="Show">
                        {[(RadarView::Questions, "By question", n_q), (RadarView::Pages, "By page", n_p)].into_iter().map(|(v, l, n)| view! {
                            <button type="button" role="tab" class="rs-seg__o" aria-selected=move || (view_as.get() == v).to_string()
                                data-on=move || (view_as.get() == v).then_some("") on:click=move |_| view_as.set(v)>
                                {l}" "<span class="rs-n">{n}</span>
                            </button>
                        }).collect_view()}
                    </div>
                    <span class="bf-k rd-tbh__k">{move || if view_as.get() == RadarView::Questions { "each square is one recorded answer to the question" } else { "how many questions list the page among their sources" }}</span>
                </div>
                {move || if view_as.get() == RadarView::Questions {
                    view! {
                        <div class="rd-qr rd-qr--h"><span>"Question"</span><span>"In the answers"</span><span>"How"</span><span class="rd-r">"Your pages"</span><span class="rd-r">"Last"</span></div>
                        {qs.with_value(|l| l.clone()).into_iter().enumerate().map(|(i, q)| {
                            let total = q.asked.unwrap_or(q.answers).max(q.answers);
                            let shown = total.min(8);
                            let filled = q.answers.min(shown);
                            let squares = (0..shown).map(|k| view! { <i data-on=(k < filled).then_some("")></i> }).collect_view();
                            let of = q.asked.map(|a| format!("{} of {a}", q.answers)).unwrap_or_else(|| format!("{}×", q.answers));
                            let how = if q.named == 0 { "Source".to_string() } else if q.named >= q.answers { if q.sourced > 0 { "Named + source".into() } else { "Named".into() } } else { format!("Named {}×", q.named) };
                            let pg = match q.pages.len() { 0 if q.sourced > 0 => "domain only".to_string(), 0 => "–".into(), 1 => "1 page".into(), n => format!("{n} pages") };
                            let last = q.dates.first().map(|d| short_day(d)).unwrap_or_default();
                            let q2 = q.clone();
                            view! {
                                <button type="button" class="rd-qr" aria-expanded=move || (open_q.get() == Some(i)).to_string()
                                    on:click=move |_| open_q.update(|o| *o = if *o == Some(i) { None } else { Some(i) })>
                                    <span class="rd-qr__t" title=q.prompt.clone()>{q.prompt.clone()}</span>
                                    <span class="rd-sq">{squares}<em>{of}</em></span>
                                    <span class="rd-how">{how}</span>
                                    <span class="rd-r rd-dim">{pg}</span>
                                    <span class="rd-r rd-dim">{last}</span>
                                </button>
                                <Show when=move || open_q.get() == Some(i)>
                                    {
                                        let q = q2.clone();
                                        let q3 = q2.clone();
                                        view! {
                                            <div class="rd-qx">
                                                <div class="rd-qx__l">
                                                    <span class="bf-k">"Cited pages"</span>
                                                    {if q.pages.is_empty() {
                                                        view! { <p class="rd-dim">{if q.sourced > 0 { "Listed as a source domain, without a page address." } else { "Named in the text, not among the sources." }}</p> }.into_any()
                                                    } else {
                                                        q.pages.iter().filter_map(|u| safe_source_url(u)).map(|u| {
                                                            let label = domain.with_value(|d| page_path(&u, d));
                                                            view! { <a href=u.clone() target="_blank" rel="noopener noreferrer" title=u>{label}</a> }
                                                        }).collect_view().into_any()
                                                    }}
                                                </div>
                                                <div class="rd-qx__r">
                                                    <span class="bf-k">{format!("Recorded {}", day_list(&q.dates))}</span>
                                                    <button type="button" class="bf-btn" on:click=move |_| reading.set(Some(q3.clone()))>"Read the answer"</button>
                                                    {q.link.clone().map(|href| view! { <a class="rd-link" href=href>"Open the research ›"</a> })}
                                                </div>
                                            </div>
                                        }
                                    }
                                </Show>
                            }
                        }).collect_view()}
                    }.into_any()
                } else if pages.with_value(Vec::is_empty) {
                    view! { <p class="bf-empty rd-pad">"No page addresses: the sources list the domain only, or the answers name it in the text."</p> }.into_any()
                } else {
                    pages.with_value(|l| l.clone()).into_iter().map(|(u, n)| {
                        let label = domain.with_value(|d| page_path(&u, d));
                        let w = format!("width: {}%", (n * 100 / max_p).max(4));
                        view! {
                            <div class="rd-pr">
                                <a href=safe_source_url(&u).unwrap_or_default() target="_blank" rel="noopener noreferrer" title=u.clone()>{label}</a>
                                <span class="rd-bar"><i style=w></i></span>
                                <span class="rd-r rd-dim">{format!("{n} {}", if n == 1 { "question" } else { "questions" })}</span>
                            </div>
                        }
                    }).collect_view().into_any()
                }}
            </section>
        })}

        <div class="rd-note">
            <span>"Recorded answers only, not every answer the engines give. A page among the sources is what the engine listed, not proof it was quoted."</span>
            <details class="rd-about">
                <summary>"About this data"</summary>
                <p>{method}</p>
                {older.then(|| view! { <p>"Older records were not examined; the counts apply to the examined ones only."</p> })}
                <p>"Older Perplexity records merge citations, annotations and search results into one list. Google AI Overview stores source domains only, not page addresses. Text matching finds the literal domain name, not the brand name. Repeated runs count as separate answers; questions are matched by exact text. Dates are when the record was created, not verified capture times."</p>
            </details>
        </div>

        {move || reading.get().map(|q| {
            let rec = q.newest.clone();
            let kicker = format!("{} · {} · {}", engine_label(&rec.engine), market_label(&rec.country, &rec.language), readable_date(&rec.recorded_at));
            view! {
                <div class="bf-scrim" on:click=move |_| reading.set(None)></div>
                <aside class="bf-drawer" role="dialog" aria-modal="true" aria-label="Recorded answer">
                    <div class="bf-drawer__h">
                        <div class="bf-drawer__top"><span class="bf-k">{kicker}</span>
                            <button type="button" class="bf-x" aria-label="Close" on:click=move |_| reading.set(None)>"×"</button></div>
                        <h2>{q.prompt.clone()}</h2>
                    </div>
                    <div class="bf-drawer__b">
                        // Answers are stored as markdown: bold runs shown bold, the rest as text
                        <pre class="rd-answer">{rec.answer.split("**").enumerate().map(|(i, part)| {
                            let part = part.to_string();
                            if i % 2 == 1 { view! { <b>{part}</b> }.into_any() } else { view! { {part} }.into_any() }
                        }).collect_view()}</pre>
                    </div>
                    {q.link.clone().map(|href| view! { <div class="bf-drawer__f"><a class="bf-btn" href=href>"Open the research"</a></div> })}
                </aside>
            }
        })}
    }
}

// Stored timestamps are UTC RFC3339 values. Preserve unfamiliar values rather
// than silently assigning them a timezone or losing evidence precision.
fn readable_date(value: &str) -> String {
    let parts = (|| {
        if !value.is_ascii()
            || value.len() < 20
            || !(value.ends_with('Z') || value.ends_with("+00:00"))
        {
            return None;
        }
        if value.get(4..5)? != "-"
            || value.get(7..8)? != "-"
            || value.get(10..11)? != "T"
            || value.get(13..14)? != ":"
            || value.get(16..17)? != ":"
        {
            return None;
        }
        let year = value.get(..4)?.parse::<u32>().ok()?;
        let month = value.get(5..7)?.parse::<usize>().ok()?;
        let day = value.get(8..10)?.parse::<u8>().ok()?;
        let hour = value.get(11..13)?.parse::<u8>().ok()?;
        let minute = value.get(14..16)?.parse::<u8>().ok()?;
        let second = value.get(17..19)?.parse::<u8>().ok()?;
        let months = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = [
            31,
            if leap { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        let max_day = *days.get(month.checked_sub(1)?)?;
        if day == 0 || day > max_day || hour > 23 || minute > 59 || second > 60 {
            return None;
        }
        let name = months.get(month.checked_sub(1)?)?;
        Some(format!(
            "{day} {name} {}, {hour:02}:{minute:02} UTC",
            value.get(..4)?
        ))
    })();
    parts.unwrap_or_else(|| value.to_owned())
}

fn engine_label(engine: &str) -> &str {
    match engine {
        "" => "All engines",
        "google_aio" => "Google AI Overview",
        "perplexity" => "Perplexity",
        other => other,
    }
}

#[cfg(all(test, feature = "ssr"))]
mod rendering_tests {
    use super::*;

    #[test]
    fn page_keeps_search_controls_and_a_live_result_region() {
        let html = Owner::new().with(|| view! { <RadarPage/> }.to_html());
        assert!(html.contains("class=\"gp rd\""));
        assert!(html.contains("radar-result-status"));
        assert!(html.contains("rd-runs"));
        for name in ["domain", "engine", "country", "language", "subdomains"] {
            assert!(html.contains(&format!("name=\"{name}\"")));
        }
        assert!(html.contains("Saved searches"));
        assert!(html.contains("no new calls"));
    }

    #[test]
    fn dates_are_readable_and_unknown_formats_are_preserved() {
        assert_eq!(
            readable_date("2026-11-06T06:00:00.000000Z"),
            "6 Nov 2026, 06:00 UTC"
        );
        assert_eq!(
            readable_date("2026-01-02T03:04:05+00:00"),
            "2 Jan 2026, 03:04 UTC"
        );
        for value in [
            "",
            "unknown",
            "2026-00-06T06:00:00Z",
            "2026-13-06T06:00:00Z",
            "2026-02-30T06:00:00Z",
            "2026-11-06T25:00:00Z",
            "2026/11/06T06:00:00Z",
            "2026-11-06T06:00:00+02:00",
            "éééééééééééééééé",
        ] {
            assert_eq!(readable_date(value), value);
        }
    }

    fn rec(prompt: &str, answer: &str, at: &str, urls: &[&str]) -> RadarRecord {
        RadarRecord {
            prompt: prompt.into(),
            answer: answer.into(),
            recorded_at: at.into(),
            timestamp_basis: "Run creation time".into(),
            engine: "perplexity".into(),
            language: "pl".into(),
            country: "pl".into(),
            internal_link: Some("/search/1".into()),
            urls: urls.iter().map(|u| u.to_string()).collect(),
            domains: vec![],
        }
    }

    #[test]
    fn matches_fold_by_question_with_runs_and_pages() {
        let records = vec![
            rec("jak przenieść kredyt", "x", "2026-10-27T11:28:00Z", &["https://www.mbank.pl/a/", "https://www.mbank.pl/b/"]),
            rec("co to konto", "nothing here", "2026-10-27T11:28:00Z", &["https://other.pl/"]),
            rec("jak przenieść kredyt", "x", "2026-10-20T10:46:00Z", &["https://www.mbank.pl/a/"]),
            rec("co to konto", "x", "2026-10-20T10:46:00Z", &["https://www.mbank.pl/konto"]),
        ];
        let r = match_corpus(records, 4, "mbank.pl".into(), false);
        assert_eq!(r.mentioned_records, Some(0));
        let qs = questions(&r);
        assert_eq!(qs.len(), 2);
        assert_eq!(qs[0].prompt, "jak przenieść kredyt");
        assert_eq!((qs[0].answers, qs[0].asked), (2, Some(2)));
        assert_eq!(qs[1].asked, Some(2));
        assert_eq!(qs[0].pages.len(), 2);
        assert_eq!(day_list(&qs[0].dates), "Oct 27 · Oct 20");
        let pages = cited_pages(&r);
        assert_eq!(pages[0], ("https://www.mbank.pl/a/".to_string(), 1));
        assert_eq!(page_path(&pages[0].0, "mbank.pl"), "/a/");
        assert_eq!(page_path("https://oferta.mbank.pl/x", "mbank.pl"), "oferta.mbank.pl/x");
        let s = radar_sentence(&r);
        assert_eq!(s.hot, "never named in the text");
        assert_eq!(s.strong, "3 answers to 2 questions");
    }

    #[test]
    fn original_answer_is_escaped_and_unsafe_sources_are_not_linked() {
        let record = RadarRecord {
            prompt: "<script>prompt</script>".into(),
            answer: "<script>alert(1)</script> example.com".into(),
            recorded_at: "2026-11-06T06:00:00.000000Z".into(),
            timestamp_basis: "Run creation time".into(),
            engine: "perplexity".into(),
            language: "en".into(),
            country: "us".into(),
            internal_link: None,
            urls: vec!["javascript:alert(1)".into(), "https://example.com/a".into()],
            domains: vec![],
        };
        let results = match_corpus(vec![record], 1, "example.com".into(), false);
        let saved = SavedRadarSearch {
            search: RadarSearchSummary {
                id: "1".into(),
                domain: "example.com".into(),
                engine: "perplexity".into(),
                country: "us".into(),
                language: "en".into(),
                subdomains: false,
                created_at: "2026-11-07T20:50:00Z".into(),
                matches: Some(1),
            },
            results,
        };
        let html = Owner::new().with(|| {
            let action = ServerAction::<SearchRadar>::new();
            view! { <RadarDetail saved=saved action=action/> }.to_html()
        });
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("href=\"javascript:"));
        assert!(html.contains("https://example.com/a"));
        assert!(html.contains("is named in the text of"));
        assert!(html.contains("Named + source"));
        assert!(html.contains("About this data"));
        assert!(html.contains("(at most 5000)"));
        assert!(html.contains("Nov 6"));
    }
}
