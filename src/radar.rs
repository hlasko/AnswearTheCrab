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
    };
    let mut prompts = HashSet::new();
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
    Ok(SavedRadarSearch {
        search: history_summary(&row)?,
        results,
    })
}

#[cfg(feature = "ssr")]
pub async fn load_radar_history(
    pool: &sqlx::PgPool,
    project: uuid::Uuid,
    offset: i64,
    limit: i64,
) -> Result<RadarHistoryPage, sqlx::Error> {
    let limit = limit.clamp(1, 100);
    let rows = sqlx::query("select id, domain, engine, country, language, subdomains, created_at from radar_searches where project_id = $3 order by created_at desc, id desc limit $1 offset $2")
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
    let country = RwSignal::new(String::new());
    let language = RwSignal::new(String::new());
    let subdomains = RwSignal::new(false);
    let busy = move || action.pending().get() || open.pending().get();
    let restore = move |value: Result<SavedRadarSearch, ServerFnError>| {
        if let Ok(saved) = &value {
            domain.set(saved.search.domain.clone());
            engine.set(saved.search.engine.clone());
            country.set(saved.search.country.clone());
            language.set(saved.search.language.clone());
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
        history.dispatch(ListRadarHistory {
            offset: offset.get(),
        });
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
        Effect::new(move |_| {
            if let Some(Ok(saved)) = action.value().get() {
                navigate(
                    &format!("/radar?saved={}", saved.search.id),
                    leptos_router::NavigateOptions {
                        replace: true,
                        ..Default::default()
                    },
                );
            }
        });
    }
    view! {
        <div class="radar-page">
        <header class="radar-header">
            <div><h1>"Radar"</h1>
            <p>"Find a domain in answers recorded here."</p></div>
            <span class="radar-local-badge">"Local data"</span>
        </header>
        <section class="radar-form" aria-label="Search recorded answers">
            <ActionForm action=action>
                <label class="radar-domain">"Domain or HTTP(S) URL"<input name="domain" disabled=move || !ready.get() prop:value=move || domain.get() on:input=move |ev| domain.set(event_target_value(&ev)) type="text" required placeholder="example.com" maxlength="4096"/></label>
                <button type="submit" class="research" disabled=move || !ready.get() || busy()>{move || if action.pending().get() { "Searching local records…" } else { "Search local corpus" }}</button>
                <label>"Engine"<select name="engine" disabled=move || !ready.get() prop:value=move || engine.get() on:change=move |ev| engine.set(event_target_value(&ev))><option value="">"All recorded engines"</option><option value="perplexity">"Perplexity"</option><option value="google_aio">"Google AI Overview"</option></select></label>
                <label>"Country code"<input name="country" disabled=move || !ready.get() prop:value=move || country.get() on:input=move |ev| country.set(event_target_value(&ev)) placeholder="us" maxlength="32"/></label>
                <label>"Language code"<input name="language" disabled=move || !ready.get() prop:value=move || language.get() on:input=move |ev| language.set(event_target_value(&ev)) placeholder="en" maxlength="32"/></label>
                <label class="radar-subdomains"><input name="subdomains" disabled=move || !ready.get() prop:checked=move || subdomains.get() on:change=move |ev| subdomains.set(event_target_checked(&ev)) type="checkbox" value="1"/>" Include subdomains"</label>
            </ActionForm>
            <p class="radar-form-note">"Searches are saved automatically. No paid API calls or queued jobs."</p>
        </section>
        <details class="radar-scope">
            <summary>"About this local evidence"</summary>
            <p>"Local-only search. This is not global coverage, reach, or search volume."</p>
            <p>"Evidence limitation: legacy Perplexity records merge citations, annotations and web_search_results. Recorded sources do not establish a verified citation, endorsement or rank. Google AI Overview stores source domains only, not cited URLs. Text matching finds literal domain names, not brand-name mentions."</p>
        </details>
        <div class="radar-workspace">
        <div class="radar-result-status" aria-live="polite" aria-busy=move || if busy() { "true" } else { "false" }>
            {move || if busy() {
                view! { <p class="hint">{if open.pending().get() { "Loading saved snapshot…" } else { "Examining and saving the latest local records…" }}</p> }.into_any()
            } else { match selected.get() {
                None => view! { <div class="radar-empty"><h2>"Find your recorded evidence"</h2><p>"Enter a domain above to find literal mentions and matching sources in your local answers."</p><p class="hint">"Or open a saved search to revisit its snapshot."</p></div> }.into_any(),
                Some(Err(e)) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                Some(Ok(saved)) => {
                    let filters = saved.search.clone();
                    view! {
                        <div class="radar-saved radar-saved-result" data-search-id=saved.search.id>
                            <header class="radar-result-header"><div><h2>{saved.search.domain.clone()}</h2>
                            <p>"Saved "<time class="radar-saved-at" datetime=saved.search.created_at.clone()>{readable_date(&saved.search.created_at)}</time><span class="radar-snapshot-label">"Immutable local snapshot"</span></p></div>
                            <button type="button" class="radar-rerun" disabled=busy on:click=move |_| { action.dispatch(SearchRadar { domain: filters.domain.clone(), engine: filters.engine.clone(), country: filters.country.clone(), language: filters.language.clone(), subdomains: filters.subdomains.then(|| "1".into()) }); }>"Run again"</button></header>
                            <RadarResultView results=saved.results/>
                        </div>
                    }.into_any()
                },
            } }}
        </div>
        <section class="radar-history" aria-label="Saved Radar searches">
            <h2>"Saved searches"</h2>
            <p class="hint">"Latest first. Opening a saved snapshot does not search the corpus or call a provider."</p>
            <button type="button" class="radar-history-refresh" disabled=move || history.pending().get() on:click=move |_| refresh.update(|n| *n += 1)>"Refresh history"</button>
            <div aria-live="polite" aria-busy=move || history.pending().get().to_string()>
            {move || if history.pending().get() || history.value().get().is_none() {
                view! { <p class="hint">"Loading saved searches…"</p> }.into_any()
            } else { history.value().get().map(|result| match result {
                    Err(e) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                    Ok(page) => view! {
                        {page.entries.is_empty().then(|| view! { <p class="empty">"No saved searches on this page. Run a local search to save a snapshot."</p> })}
                        <ol class="radar-history-list">{page.entries.into_iter().map(|entry| {
                            let id = entry.id.clone();
                            let filters = format!("{} · country {} · language {} · {}", if entry.engine.is_empty() { "All engines" } else { &entry.engine }, if entry.country.is_empty() { "any" } else { &entry.country }, if entry.language.is_empty() { "any" } else { &entry.language }, if entry.subdomains { "Including subdomains" } else { "Exact domain" });
                            let active_id = id.clone();
                            view! { <li class="radar-history-item" class:radar-history-active=move || selected.get().and_then(Result::ok).is_some_and(|saved| saved.search.id == active_id) data-search-id=entry.id>
                                <strong>{entry.domain}</strong>
                                <time datetime=entry.created_at.clone()>{readable_date(&entry.created_at)}</time>
                                <div class="radar-filter-chips" aria-label=filters>
                                    <span>{engine_label(&entry.engine).to_owned()}</span>
                                    <span>{if entry.country.is_empty() { "Any country".into() } else { entry.country.to_uppercase() }}</span>
                                    <span>{if entry.language.is_empty() { "Any language".into() } else { entry.language.to_uppercase() }}</span>
                                    <span>{if entry.subdomains { "With subdomains" } else { "Exact domain" }}</span>
                                </div>
                                <a class="radar-history-open" href=format!("/radar?saved={id}")>"Open saved result"</a>
                            </li> }
                        }).collect_view()}</ol>
                        <nav class="radar-history-pagination" aria-label="Saved search pages">
                            <button type="button" class="radar-history-newer" disabled=move || offset.get() == 0 || history.pending().get() on:click=move |_| offset.update(|n| *n = (*n - HISTORY_PAGE_SIZE).max(0))>"Newer searches"</button>
                            <span>{move || format!("Page {}", offset.get() / HISTORY_PAGE_SIZE + 1)}</span>
                            <button type="button" class="radar-history-older" disabled=move || !page.has_more || history.pending().get() on:click=move |_| offset.update(|n| *n += HISTORY_PAGE_SIZE)>"Older searches"</button>
                        </nav>
                    }.into_any(),
                }).into_any() }}
            </div>
        </section>
        </div>
        </div>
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

#[component]
fn RadarResultView(results: RadarResults) -> impl IntoView {
    let summary = format!("{}: {} records available after engine/country/language filters; {} examined (latest-record cap {}). {} matching records across {} distinct exact prompts. Displaying {} of {} matches (display limit {}).", results.domain, results.total_available, results.examined, CORPUS_LIMIT, results.matching_records, results.distinct_prompts, results.matches.len(), results.matching_records, DISPLAY_LIMIT);
    let dates = match (&results.oldest_examined, &results.newest_examined) {
        (Some(a), Some(b)) => format!(
            "Examined record dates: {} through {}.",
            readable_date(a),
            readable_date(b)
        ),
        _ => "No recorded dates available.".into(),
    };
    view! {
        <section class="radar-results">
            <dl class="radar-metrics" aria-label="Local search counts">
                <div><dt>"Matching records"</dt><dd>{results.matching_records}</dd></div>
                <div><dt>"Exact prompts"</dt><dd>{results.distinct_prompts}</dd></div>
                <div><dt>"Records reviewed"</dt><dd>{results.examined}</dd></div>
            </dl>
            <div class="radar-evidence-heading"><h2>"Recorded evidence"</h2><span>{format!("Showing {} of {} matches", results.matches.len(), results.matching_records)}</span></div>
            <details class="radar-method"><summary>"Coverage, counting and timestamps"</summary><p>{summary}</p><p class="hint">{dates}</p>
            <p class="hint">"Repeated runs and brief snapshots count as separate records. Distinct prompts use exact text, not deduplicated intent. Dates below are record creation timestamps, not independently verified capture times."</p>
            {(results.total_available > results.examined).then(|| view! { <p class="hint">"Older records were not examined. Matching counts apply only to the examined subset."</p> })}
            </details>
            {(results.total_available == 0).then(|| view! { <p class="empty">"No local answer records are available for these filters. Radar does not collect new answers."</p> })}
            {(results.total_available > 0 && results.matching_records == 0).then(|| view! { <p class="empty">"No matching domain was found in the examined records. This does not prove absence from other answers or older records."</p> })}
            {results.matches.into_iter().map(|m| {
                let label = match (m.mentioned, m.recorded_source) { (true, true) => "Mentioned in text + present in recorded sources", (true, false) => "Mentioned in text only", _ => "Present in recorded sources only" };
                view! {
                    <article class="radar-record">
                        <h3>{m.record.prompt}</h3>
                        <div class="radar-record-meta"><span>{engine_label(&m.record.engine).to_owned()}</span><span>{format!("{} / {}", m.record.country.to_uppercase(), m.record.language.to_uppercase())}</span><time datetime=m.record.recorded_at.clone()>{readable_date(&m.record.recorded_at)}</time></div>
                        <p class="radar-evidence-label">{label}</p>
                        <details class="radar-provenance"><summary>"Timestamp provenance"</summary><p>{m.record.timestamp_basis}</p></details>
                        {m.record.internal_link.map(|href| view! { <a href=href>"Open original search / brief"</a> })}
                        <details class="radar-original">
                            <summary>"Original recorded answer"</summary>
                            <pre class="radar-answer" style="white-space: pre-wrap; overflow-wrap: anywhere; font: inherit;">{m.record.answer}</pre>
                        </details>
                        <h4>"Matching recorded sources"</h4>
                        {(!m.recorded_source).then(|| view! { <p class="hint">"No matching recorded source. This match is in the answer text only."</p> })}
                        <ul>{m.matching_urls.into_iter().map(|url| view! { <li><a href=url.clone() target="_blank" rel="noopener noreferrer">{url.clone()}</a></li> }).collect_view()}</ul>
                        <ul>{m.matching_domains.into_iter().map(|domain| view! { <li>{domain}" (recorded domain, not a verified URL)"</li> }).collect_view()}</ul>
                    </article>
                }
            }).collect_view()}
        </section>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod rendering_tests {
    use super::*;

    #[test]
    fn page_places_results_before_history_and_keeps_search_controls() {
        let html = Owner::new().with(|| view! { <RadarPage/> }.to_html());
        assert!(html.contains("class=\"radar-page\""));
        assert!(
            html.find("radar-result-status").unwrap()
                < html.find("class=\"radar-history\"").unwrap()
        );
        for name in ["domain", "engine", "country", "language", "subdomains"] {
            assert!(html.contains(&format!("name=\"{name}\"")));
        }
        assert!(html.contains("Search local corpus"));
        assert!(html.contains("Refresh history"));
        assert!(html.contains("About this local evidence"));
        assert!(html.contains("not global coverage, reach, or search volume"));
        assert!(html.contains("do not establish a verified citation"));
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
        let html = view! { <RadarResultView results=results/> }.to_html();
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(!html.contains("href=\"javascript:"));
        assert!(html.contains("https://example.com/a"));
        assert!(html.contains("Mentioned in text + present in recorded sources"));
        assert!(html.contains("<details class=\"radar-original\">"));
        assert!(!html.contains("<details open"));
        assert!(html.contains("6 Nov 2026, 06:00 UTC"));
        assert!(html.contains("datetime=\"2026-11-06T06:00:00.000000Z\""));
        assert!(html.contains("Records reviewed"));
        assert!(html.contains("Coverage, counting and timestamps"));
        assert!(html.contains("display limit 100"));
        assert!(html.contains("latest-record cap 5000"));
    }
}
