#[cfg(feature = "ssr")]
use crate::domain::AiAnswer;
use crate::domain::{
    group, Brief, Category, Draft, ModifierGroup, SearchDiff, SearchResult, SearchSummary, Source,
    Suggestion, MARKETS,
};
use crate::domain::{
    AiAnswerRun, CitationRecord, DraftCheck, GapRun, PageCheck, SourceOverlap, TrackedPage,
    WatchSummary, YoutubeAppetite, YoutubeCheck, YoutubeCompare,
};
#[cfg(feature = "ssr")]
use crate::prompt_discovery::{discover, validate_selection};
use crate::prompt_discovery::{recommended, Discovery};
use leptos::prelude::*;
use leptos_meta::{provide_meta_context, MetaTags, Stylesheet, Title};
use leptos_router::components::{Route, Router, Routes, A};
use leptos_router::hooks::{use_location, use_params_map};
use leptos_router::{ParamSegment, StaticSegment};

#[cfg(any(feature = "ssr", test))]
#[derive(Debug, PartialEq, Eq)]
struct DaysInterval(i32);

#[cfg(any(feature = "ssr", test))]
impl TryFrom<i32> for DaysInterval {
    type Error = &'static str;

    fn try_from(days: i32) -> Result<Self, Self::Error> {
        if (1..=3650).contains(&days) {
            Ok(Self(days))
        } else {
            Err("Schedule interval must be between 1 and 3650 days")
        }
    }
}

#[cfg(test)]
mod scheduling_input_tests {
    use super::DaysInterval;

    #[test]
    fn rejects_nonpositive_and_overflow_prone_intervals() {
        for days in [i32::MIN, -1, 0, 3651, i32::MAX] {
            assert!(DaysInterval::try_from(days).is_err());
        }
        for days in [1, 7, 3650] {
            assert_eq!(DaysInterval::try_from(days), Ok(DaysInterval(days)));
        }
    }
}

#[server(PromptCandidates, "/api")]
pub async fn prompt_candidates(search_id: String) -> Result<Discovery, ServerFnError> {
    let result = get_search(search_id.clone()).await?;
    let uid = uuid::Uuid::parse_str(&search_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    let stored = crate::prompt_discovery::approved(&st.pool, uid)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    let approved = stored.iter().map(|c| c.text.clone()).collect();
    let mut candidates = discover(&result);
    // Preserve old approved wording AND its actual provenance when a newer
    // harvest no longer contains it. Never silently substitute a new variant.
    for old in stored {
        candidates.retain(|c| {
            crate::prompt_discovery::semantic_key(&c.text)
                != crate::prompt_discovery::semantic_key(&old.text)
        });
        candidates.push(old);
    }
    candidates.sort_by(|a, b| a.text.cmp(&b.text));
    Ok(Discovery {
        candidates,
        approved,
    })
}

#[server(ApprovePrompts, "/api")]
pub async fn approve_prompts(
    search_id: String,
    prompts: String,
) -> Result<Vec<String>, ServerFnError> {
    if prompts.len() > 256 * 1024 {
        return Err(ServerFnError::new("Prompt selection is too large"));
    }
    let selected: Vec<String> = serde_json::from_str(&prompts)
        .map_err(|_| ServerFnError::new("Invalid prompt selection"))?;
    let discovery = prompt_candidates(search_id.clone()).await?;
    let validated =
        validate_selection(&discovery.candidates, &selected).map_err(ServerFnError::new)?;
    let uid = uuid::Uuid::parse_str(&search_id).map_err(|_| ServerFnError::new("bad id"))?;
    ssr::writer()?;
    crate::prompt_discovery::save(&ssr::state()?.pool, uid, &validated)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(selected)
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use apalis_sql::postgres::PostgresStorage;
    use leptos::prelude::ServerFnError;
    use sqlx::PgPool;

    #[derive(Clone)]
    pub struct AppState {
        pub pool: PgPool,
        pub storage: PostgresStorage<crate::jobs::HarvestJob>,
        pub brief_storage: PostgresStorage<crate::brief_job::BriefJob>,
        pub draft_storage: PostgresStorage<crate::draft_job::DraftJob>,
        /// Whether a model is configured; the UI hides drafting without one.
        pub writing_enabled: bool,
    }

    /// Row shape of the `searches` table as selected by the server fns.
    pub type SearchRow = (
        uuid::Uuid,
        String,
        String,
        String,
        String,
        Option<String>,
        i32,
        chrono::DateTime<chrono::Utc>,
        String,
        String,
    );

    /// Row shape of the `suggestions` table as selected by the server fns.
    /// text, category, modifier, volume, cpc, competition, monthly, trend y,
    /// trend q, bing, ai volume, ai monthly
    pub type SuggestionRow = (
        String,
        String,
        String,
        Option<i64>,
        Option<f64>,
        Option<i32>,
        Option<serde_json::Value>,
        Option<i32>,
        Option<i32>,
        Option<i64>,
        Option<i64>,
        Option<serde_json::Value>,
    );

    /// One conversion for every place a suggestion row is read.
    pub fn suggestion(r: SuggestionRow) -> crate::domain::Suggestion {
        crate::domain::Suggestion {
            text: r.0,
            category: r.1,
            modifier: r.2,
            search_volume: r.3,
            cpc: r.4,
            competition: r.5,
            monthly: r
                .6
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default(),
            trend_yearly: r.7,
            trend_quarterly: r.8,
            bing_volume: r.9,
            ai_volume: r.10,
            ai_monthly: r
                .11
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default(),
        }
    }

    /// Age of a run in words. Rounded, because nobody acts differently on 47
    /// versus 49 hours; the only question is whether it is stale enough to
    /// refresh.
    pub fn humanise_age(then: chrono::DateTime<chrono::Utc>) -> String {
        let mins = (chrono::Utc::now() - then).num_minutes();
        match mins {
            m if m < 2 => "just now".into(),
            m if m < 60 => format!("{m} min ago"),
            m if m < 60 * 24 => {
                let h = m / 60;
                if h == 1 {
                    "1 hour ago".into()
                } else {
                    format!("{h} hours ago")
                }
            }
            m if m < 60 * 24 * 2 => "1 day ago".into(),
            m if m < 60 * 24 * 60 => format!("{} days ago", m / (60 * 24)),
            m => format!("{} months ago", m / (60 * 24 * 30)),
        }
    }

    pub fn summary(r: SearchRow) -> crate::domain::SearchSummary {
        crate::domain::SearchSummary {
            id: r.0.to_string(),
            keyword: r.1,
            language: r.2,
            country: r.3,
            status: r.4,
            error: r.5,
            suggestion_count: r.6,
            age: humanise_age(r.7),
            created_at: r.7.to_rfc3339(),
            provider: r.8,
            source: r.9,
        }
    }

    /// Row shape of `briefs` as selected above.
    pub type BriefRow = (
        uuid::Uuid,
        String,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        serde_json::Value,
        serde_json::Value,
        serde_json::Value,
        chrono::DateTime<chrono::Utc>,
        serde_json::Value,
        Option<serde_json::Value>,
    );

    /// id, status, error, model, content, created_at, kind, instruction
    pub type DraftRow = (
        uuid::Uuid,
        String,
        Option<String>,
        String,
        Option<String>,
        chrono::DateTime<chrono::Utc>,
        String,
        Option<String>,
    );

    /// Row shape of `brief_competitors`.
    pub type CompetitorRow = (
        i32,
        String,
        String,
        Option<String>,
        Option<String>,
        serde_json::Value,
        bool,
        Option<i32>,
    );

    fn strings(v: serde_json::Value) -> Vec<String> {
        serde_json::from_value(v).unwrap_or_default()
    }

    pub fn brief(r: BriefRow, comps: Vec<CompetitorRow>) -> crate::domain::Brief {
        crate::domain::Brief {
            id: r.0.to_string(),
            topic: r.1,
            language: r.2,
            country: r.3,
            status: r.4,
            error: r.5,
            ai_overview: r.6,
            ai_sources: strings(r.7),
            questions: strings(r.8),
            related: strings(r.9),
            ai_answers: serde_json::from_value(r.11).unwrap_or_default(),
            question_volumes: r
                .12
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default(),
            created_at: r.10.to_rfc3339(),
            competitors: comps
                .into_iter()
                .map(|c| crate::domain::Competitor {
                    rank: c.0,
                    url: c.1,
                    domain: c.2,
                    title: c.3,
                    description: c.4,
                    headings: serde_json::from_value(c.5).unwrap_or_default(),
                    parsed: c.6,
                    // The page view never needs the body text, and shipping
                    // ~10k characters per competitor to the browser for
                    // nothing would slow the brief page down.
                    content: None,
                    domain_rank: c.7,
                })
                .collect(),
        }
    }

    pub fn state() -> Result<AppState, ServerFnError> {
        leptos::prelude::use_context::<AppState>()
            .ok_or_else(|| ServerFnError::new("app state missing"))
    }

    /// The caller, as resolved by `auth::middleware` for this request.
    pub fn ctx() -> Result<crate::auth::AuthCtx, ServerFnError> {
        leptos::prelude::use_context::<axum::http::request::Parts>()
            .and_then(|p| p.extensions.get::<crate::auth::AuthCtx>().cloned())
            .ok_or_else(|| ServerFnError::new("not signed in"))
    }

    /// The caller's project, for scoping queries.
    pub fn project() -> Result<uuid::Uuid, ServerFnError> {
        Ok(ctx()?.project_id)
    }

    /// Fails unless the caller may change things in their project.
    pub fn writer() -> Result<uuid::Uuid, ServerFnError> {
        let c = ctx()?;
        if !c.can_write() {
            return Err(ServerFnError::new("read-only access to this project"));
        }
        Ok(c.project_id)
    }

    /// Ownership checks for records addressed by id. Each returns "not
    /// found" for another project's record, so ids from other tenants are
    /// indistinguishable from ids that do not exist.
    pub async fn own(
        pool: &PgPool,
        sql: &'static str,
        id: uuid::Uuid,
    ) -> Result<(), ServerFnError> {
        let project = project()?;
        let ok: bool = sqlx::query_scalar(sql)
            .bind(id)
            .bind(project)
            .fetch_one(pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
        if ok {
            Ok(())
        } else {
            Err(ServerFnError::new("not found"))
        }
    }

    pub async fn own_search(pool: &PgPool, id: uuid::Uuid) -> Result<(), ServerFnError> {
        own(pool, "select exists(select 1 from searches where id = $1 and project_id = $2)", id).await
    }
    pub async fn own_brief(pool: &PgPool, id: uuid::Uuid) -> Result<(), ServerFnError> {
        own(pool, "select exists(select 1 from briefs where id = $1 and project_id = $2)", id).await
    }
    pub async fn own_draft(pool: &PgPool, id: uuid::Uuid) -> Result<(), ServerFnError> {
        own(
            pool,
            "select exists(select 1 from drafts d join briefs b on b.id = d.brief_id
                            where d.id = $1 and b.project_id = $2)",
            id,
        )
        .await
    }
    pub async fn own_page(pool: &PgPool, id: uuid::Uuid) -> Result<(), ServerFnError> {
        own(pool, "select exists(select 1 from tracked_pages where id = $1 and project_id = $2)", id).await
    }
    pub async fn own_watch(pool: &PgPool, id: uuid::Uuid) -> Result<(), ServerFnError> {
        own(pool, "select exists(select 1 from watches where id = $1 and project_id = $2)", id).await
    }
}

#[server(CreateSearch, "/api")]
pub async fn create_search(
    keyword: String,
    market: String,
    source: String,
    /// "light" for the Light ATP run; the checkbox is absent when off.
    #[server(default)]
    light: Option<String>,
) -> Result<String, ServerFnError> {
    use apalis::prelude::Storage;

    let keyword = keyword.trim().to_string();
    if keyword.is_empty() {
        return Err(ServerFnError::new("keyword is empty"));
    }
    if keyword.chars().count() > 100 {
        return Err(ServerFnError::new("keyword too long"));
    }

    // Only known markets are accepted. Search engines do not serve every
    // language in every country, and DataForSEO rejects invalid pairs with an
    // opaque "Invalid Field: 'language_code'", so the pairing is validated here
    // instead of being discovered by a failed job.
    let market = crate::domain::market(&market)
        .ok_or_else(|| ServerFnError::new(format!("unsupported market: {market}")))?;
    let language = market.language.to_string();
    let country = market.country.to_string();
    let source = source
        .parse::<crate::domain::Source>()
        .map_err(ServerFnError::new)?;

    let mut st = ssr::state()?;
    let project = ssr::writer()?;

    // Light runs on DataForSEO's Google endpoints only, whatever the source
    // dropdown said, so the row is stored as a Google search.
    let mode = if light.is_some_and(|v| !v.is_empty() && v != "off") {
        "light"
    } else {
        "full"
    };
    let source = if mode == "light" {
        crate::domain::Source::Google
    } else {
        source
    };

    let id: uuid::Uuid = sqlx::query_scalar(
        "insert into searches (keyword, language, country, source, mode, project_id)
         values ($1, $2, $3, $4, $5, $6) returning id",
    )
    .bind(&keyword)
    .bind(&language)
    .bind(&country)
    .bind(source.as_str())
    .bind(mode)
    .bind(project)
    .fetch_one(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    st.storage
        .push(crate::jobs::HarvestJob {
            search_id: id,
            keyword,
            language,
            country,
            source: source.as_str().to_string(),
            mode: mode.to_string(),
        })
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    leptos_axum::redirect(&format!("/search/{id}"));
    Ok(id.to_string())
}

/// What the Light panel on a result page needs: the run's mode, its People
/// Also Ask questions and where the optional A-Z sweep stands.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct LightInfo {
    pub light: bool,
    pub paa: Vec<String>,
    /// None until asked for; then running, done or failed.
    pub az_status: Option<String>,
}

#[server(GetLightInfo, "/api")]
pub async fn get_light_info(id: String) -> Result<LightInfo, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_search(&st.pool, uid).await?;
    let row: Option<(String, Option<serde_json::Value>, Option<String>)> =
        sqlx::query_as("select mode, paa, az_status from searches where id = $1")
            .bind(uid)
            .fetch_optional(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
    let (mode, paa, az_status) = row.ok_or_else(|| ServerFnError::new("search not found"))?;
    Ok(LightInfo {
        light: mode == "light",
        paa: paa
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default(),
        az_status,
    })
}

/// The on-demand A-Z sweep for a Light run: 26 autocomplete calls, appended
/// to the same search. Runs inline (a few seconds at the usual concurrency)
/// and reloads the page when done.
#[server(FetchAlphabet, "/api")]
pub async fn fetch_alphabet(id: String) -> Result<usize, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::writer()?;
    ssr::own_search(&st.pool, uid).await?;
    let row: Option<(String, String, String, String, Option<String>)> = sqlx::query_as(
        "select keyword, language, country, mode, az_status from searches where id = $1",
    )
    .bind(uid)
    .fetch_optional(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    let (keyword, language, country, mode, az) =
        row.ok_or_else(|| ServerFnError::new("search not found"))?;
    if mode != "light" {
        return Err(ServerFnError::new("A-Z on demand is for Light searches"));
    }
    if az.as_deref() == Some("running") {
        return Err(ServerFnError::new("A-Z is already being fetched"));
    }
    let dfs = crate::providers::dataforseo_from_env()
        .map_err(|e| ServerFnError::new(e.to_string()))?
        .ok_or_else(|| ServerFnError::new("DataForSEO credentials are not set"))?;

    sqlx::query("update searches set az_status = 'running' where id = $1")
        .bind(uid)
        .execute(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    let items = crate::providers::light::alphabet(&dfs, &keyword, &language, &country).await;
    let mut added = 0usize;
    for s in &items {
        let r = sqlx::query(
            "insert into suggestions (search_id, text, category, modifier)
             values ($1, $2, $3, $4) on conflict (search_id, text) do nothing",
        )
        .bind(uid)
        .bind(&s.text)
        .bind(&s.category)
        .bind(&s.modifier)
        .execute(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
        added += r.rows_affected() as usize;
    }
    let status = if items.is_empty() { "failed" } else { "done" };
    sqlx::query(
        "update searches set az_status = $2,
                suggestion_count = (select count(*) from suggestions where search_id = $1)
          where id = $1",
    )
    .bind(uid)
    .bind(status)
    .execute(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    leptos_axum::redirect(&format!("/search/{id}"));
    Ok(added)
}

#[server(GetSearch, "/api")]
pub async fn get_search(id: String) -> Result<SearchResult, ServerFnError> {
    use ssr::{summary, SearchRow, SuggestionRow};
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_search(&st.pool, uid).await?;

    let row: Option<SearchRow> = sqlx::query_as(
        "select id, keyword, language, country, status, error, suggestion_count, created_at,
                provider, source
           from searches where id = $1",
    )
    .bind(uid)
    .fetch_optional(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let row = row.ok_or_else(|| ServerFnError::new("search not found"))?;

    let suggestions: Vec<SuggestionRow> = sqlx::query_as(
        "select text, category, modifier, search_volume, cpc, competition,
                monthly, trend_yearly, trend_quarterly, bing_volume, ai_volume, ai_monthly
           from suggestions where search_id = $1
          order by category, modifier, search_volume desc nulls last, text",
    )
    .bind(uid)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(SearchResult {
        search: summary(row),
        suggestions: suggestions.into_iter().map(ssr::suggestion).collect(),
    })
}

/// Compares a search against the previous run of the same keyword and source.
///
/// Every search is already its own row with a timestamp, so tracking how a topic
/// changes over time needs no new storage, only a set difference.
/// Queues content briefs for the picked topics.
///
/// Topics arrive as newline-separated text: the picker is a plain form, so this
/// works without client-side state and degrades gracefully.
#[server(CreateBriefs, "/api")]
pub async fn create_briefs(
    topics: String,
    market: String,
    search_id: String,
    stay: Option<String>,
) -> Result<String, ServerFnError> {
    use apalis::prelude::Storage;

    let market = crate::domain::market(&market)
        .ok_or_else(|| ServerFnError::new(format!("unsupported market: {market}")))?;

    let topics: Vec<String> = topics
        .lines()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty() && t.chars().count() <= 200)
        .collect();

    if topics.is_empty() {
        return Err(ServerFnError::new("pick at least one topic"));
    }
    // Each topic costs about a cent in API calls, so the batch is bounded.
    if topics.len() > 20 {
        return Err(ServerFnError::new("at most 20 topics at a time"));
    }

    let mut st = ssr::state()?;
    let project = ssr::writer()?;
    let search_uuid = uuid::Uuid::parse_str(&search_id).ok();
    if let Some(sid) = search_uuid {
        ssr::own_search(&st.pool, sid).await?;
    }
    let mut first = String::new();

    for topic in topics {
        let id: uuid::Uuid = sqlx::query_scalar(
            "insert into briefs (topic, language, country, search_id, project_id)
             values ($1, $2, $3, $4, $5) returning id",
        )
        .bind(&topic)
        .bind(market.language)
        .bind(market.country)
        .bind(search_uuid)
        .bind(project)
        .fetch_one(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

        st.brief_storage
            .push(crate::brief_job::BriefJob {
                brief_id: id,
                topic,
                language: market.language.to_string(),
                country: market.country.to_string(),
            })
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;

        if first.is_empty() {
            first = id.to_string();
        }
    }

    // From the results page the reader wants the briefs list next. From inside
    // a brief they are queueing a follow-up and want to stay where they are.
    if stay.as_deref() != Some("1") {
        leptos_axum::redirect("/briefs");
    }
    Ok(first)
}

/// Records how one site fared for a brief, and returns the history for it.
///
/// Writing the result down matters: `ai_sources` is overwritten whenever a
/// topic is researched again, so a check that is not stored cannot be compared
/// against later.
#[server(CheckCitation, "/api")]
pub async fn check_citation(
    brief_id: String,
    domain: String,
) -> Result<Vec<CitationRecord>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&brief_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::writer()?;
    ssr::own_brief(&st.pool, uid).await?;

    let want = crate::aeo::normalise_domain(&domain);
    if want.is_empty() || !want.contains('.') {
        return Err(ServerFnError::new(
            "enter a domain, for example kawa.pl or www.kawa.pl",
        ));
    }

    let brief = crate::draft_job::load_brief(&st.pool, uid)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    let c = crate::aeo::check(&brief, &want);

    sqlx::query(
        "insert into citation_checks (brief_id, domain, cited, citation_rank, organic_rank, mentions)
         values ($1, $2, $3, $4, $5, $6)
         on conflict (brief_id, domain) do update
            set cited = excluded.cited,
                citation_rank = excluded.citation_rank,
                organic_rank = excluded.organic_rank,
                mentions = excluded.mentions,
                created_at = now()",
    )
    .bind(uid)
    .bind(&c.domain)
    .bind(c.cited)
    .bind(c.citation_rank.map(|r| r as i32))
    .bind(c.organic_rank)
    .bind(c.mentions as i32)
    .execute(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    citation_history(want).await
}

/// Every recorded check for a domain, newest first.
#[server(CitationHistory, "/api")]
pub async fn citation_history(domain: String) -> Result<Vec<CitationRecord>, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::project()?;
    let want = crate::aeo::normalise_domain(&domain);

    type Row = (
        String,
        bool,
        Option<i32>,
        Option<i32>,
        chrono::DateTime<chrono::Utc>,
        i32,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "select b.topic, c.cited, c.citation_rank, c.organic_rank, c.created_at, c.mentions
           from citation_checks c join briefs b on b.id = c.brief_id
          where c.domain = $1 and b.project_id = $2
          order by c.created_at desc
          limit 50",
    )
    .bind(&want)
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(rows
        .into_iter()
        .map(|r| CitationRecord {
            domain: want.clone(),
            topic: r.0,
            cited: r.1,
            citation_rank: r.2,
            organic_rank: r.3,
            mentions: r.5,
            created_at: r.4.format("%Y-%m-%d %H:%M").to_string(),
        })
        .collect())
}

/// Queues a draft for a finished brief.
///
/// `kind` is "article" or "faq"; anything else is treated as an article so a
/// stale form cannot fail.
#[server(WriteDraft, "/api")]
pub async fn write_draft(brief_id: String, kind: Option<String>) -> Result<String, ServerFnError> {
    use apalis::prelude::Storage;

    let uid = uuid::Uuid::parse_str(&brief_id).map_err(|_| ServerFnError::new("bad id"))?;
    let mut st = ssr::state()?;
    ssr::writer()?;
    ssr::own_brief(&st.pool, uid).await?;

    if !st.writing_enabled {
        return Err(ServerFnError::new(
            "drafting is disabled: set OPENROUTER_API_KEY and restart",
        ));
    }

    let status: Option<String> = sqlx::query_scalar("select status from briefs where id = $1")
        .bind(uid)
        .fetch_optional(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    match status.as_deref() {
        None => return Err(ServerFnError::new("brief not found")),
        // Writing from an unfinished brief would use half the research.
        Some("done") => {}
        Some(s) => return Err(ServerFnError::new(format!("brief is {s}, not done yet"))),
    }

    let kind = kind
        .as_deref()
        .unwrap_or("article")
        .parse::<crate::writer::Kind>()
        .map_err(ServerFnError::new)?;

    // A FAQ without questions would be an empty document; say so rather than
    // spending a request to find out.
    if kind == crate::writer::Kind::Faq {
        // jsonb_array_length returns int4, so this must not be i64.
        let n: Option<i32> =
            sqlx::query_scalar("select jsonb_array_length(questions) from briefs where id = $1")
                .bind(uid)
                .fetch_optional(&st.pool)
                .await
                .map_err(|e| ServerFnError::new(e.to_string()))?
                .flatten();
        if n.unwrap_or(0) == 0 {
            return Err(ServerFnError::new(
                "this brief has no People Also Ask questions, so there is no FAQ to write",
            ));
        }
    }

    let id: uuid::Uuid =
        sqlx::query_scalar("insert into drafts (brief_id, kind) values ($1, $2) returning id")
            .bind(uid)
            .bind(kind.as_str())
            .fetch_one(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;

    st.draft_storage
        .push(crate::draft_job::DraftJob {
            draft_id: id,
            brief_id: uid,
            kind: kind.as_str().to_string(),
            revise: None,
        })
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(id.to_string())
}

/// Queues a revision of an existing draft.
#[server(ReviseDraft, "/api")]
pub async fn revise_draft(draft_id: String, instruction: String) -> Result<String, ServerFnError> {
    use apalis::prelude::Storage;

    let parent = uuid::Uuid::parse_str(&draft_id).map_err(|_| ServerFnError::new("bad id"))?;
    let instruction = instruction.trim().to_string();
    if instruction.chars().count() < 5 {
        return Err(ServerFnError::new("say what to change"));
    }
    if instruction.chars().count() > 2000 {
        return Err(ServerFnError::new(
            "keep the instruction under 2000 characters",
        ));
    }
    let mut st = ssr::state()?;
    ssr::writer()?;
    ssr::own_draft(&st.pool, parent).await?;
    if !st.writing_enabled {
        return Err(ServerFnError::new(
            "drafting is disabled: set OPENROUTER_API_KEY and restart",
        ));
    }

    let head: Option<(uuid::Uuid, String, String)> =
        sqlx::query_as("select brief_id, kind, status from drafts where id = $1")
            .bind(parent)
            .fetch_optional(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
    let Some((brief_id, kind, status)) = head else {
        return Err(ServerFnError::new("draft not found"));
    };
    if status != "done" {
        return Err(ServerFnError::new("only a finished draft can be revised"));
    }

    let id: uuid::Uuid = sqlx::query_scalar(
        "insert into drafts (brief_id, kind, parent_id, instruction)
         values ($1, $2, $3, $4) returning id",
    )
    .bind(brief_id)
    .bind(&kind)
    .bind(parent)
    .bind(&instruction)
    .fetch_one(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    st.draft_storage
        .push(crate::draft_job::DraftJob {
            draft_id: id,
            brief_id,
            kind,
            revise: Some(crate::draft_job::Revision {
                parent_id: parent,
                instruction,
            }),
        })
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(id.to_string())
}

/// Saves a hand-edited draft as a new version.
///
/// A new row rather than an update in place: the model's text stays, the
/// edit becomes a child of it with "Edited by hand" as its instruction, and
/// the chain reads like the revisions do. Nothing the reader wrote can be
/// lost to a later "Revise" that starts from the wrong parent.
#[server(SaveDraft, "/api")]
pub async fn save_draft(draft_id: String, content: String) -> Result<String, ServerFnError> {
    let parent = uuid::Uuid::parse_str(&draft_id).map_err(|_| ServerFnError::new("bad id"))?;
    let content = content.trim().to_string();
    if content.chars().count() < 20 {
        return Err(ServerFnError::new("the draft is empty"));
    }
    let st = ssr::state()?;
    ssr::writer()?;
    ssr::own_draft(&st.pool, parent).await?;

    let head: Option<(uuid::Uuid, String, Option<String>)> =
        sqlx::query_as("select brief_id, kind, content from drafts where id = $1")
            .bind(parent)
            .fetch_optional(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
    let Some((brief_id, kind, previous)) = head else {
        return Err(ServerFnError::new("draft not found"));
    };
    // Saving an unchanged text would add a version that says nothing.
    if previous.as_deref().map(str::trim) == Some(content.as_str()) {
        return Ok(draft_id);
    }

    let id: uuid::Uuid = sqlx::query_scalar(
        "insert into drafts (brief_id, kind, parent_id, instruction, status, model, content,
                             finished_at)
         values ($1, $2, $3, 'Edited by hand', 'done', 'you', $4, now()) returning id",
    )
    .bind(brief_id)
    .bind(&kind)
    .bind(parent)
    .bind(&content)
    .fetch_one(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(id.to_string())
}

#[server(ListDrafts, "/api")]
pub async fn list_drafts(brief_id: String) -> Result<Vec<Draft>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&brief_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_brief(&st.pool, uid).await?;

    let rows: Vec<ssr::DraftRow> = sqlx::query_as(
        "select id, status, error, model, content, created_at, kind, instruction
           from drafts where brief_id = $1 order by created_at desc",
    )
    .bind(uid)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(rows
        .into_iter()
        .map(|r| Draft {
            id: r.0.to_string(),
            brief_id: brief_id.clone(),
            status: r.1,
            error: r.2,
            model: r.3,
            content: r.4,
            created_at: r.5.to_rfc3339(),
            kind: r.6,
            instruction: r.7,
        })
        .collect())
}

/// Whether a model is configured, so the UI can hide what cannot work.
#[server(WritingEnabled, "/api")]
pub async fn writing_enabled() -> Result<bool, ServerFnError> {
    Ok(ssr::state()?.writing_enabled)
}

#[server(ListBriefs, "/api")]
pub async fn list_briefs() -> Result<Vec<Brief>, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::project()?;
    let rows: Vec<ssr::BriefRow> = sqlx::query_as(
        "select id, topic, language, country, status, error, ai_overview,
                ai_sources, questions, related, created_at, ai_answers, question_volumes
           from briefs where project_id = $1 order by created_at desc limit 40",
    )
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    // The list view only needs headline numbers, so competitors are not loaded.
    Ok(rows
        .into_iter()
        .map(|r| ssr::brief(r, Vec::new()))
        .collect())
}

#[server(GetBrief, "/api")]
pub async fn get_brief(id: String) -> Result<Brief, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_brief(&st.pool, uid).await?;

    let row: Option<ssr::BriefRow> = sqlx::query_as(
        "select id, topic, language, country, status, error, ai_overview,
                ai_sources, questions, related, created_at, ai_answers, question_volumes
           from briefs where id = $1",
    )
    .bind(uid)
    .fetch_optional(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let row = row.ok_or_else(|| ServerFnError::new("brief not found"))?;

    let comps: Vec<ssr::CompetitorRow> = sqlx::query_as(
        "select rank, url, domain, title, description, headings, parsed, domain_rank
           from brief_competitors where brief_id = $1 order by rank",
    )
    .bind(uid)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(ssr::brief(row, comps))
}

#[server(CompareSearch, "/api")]
pub async fn compare_search(id: String) -> Result<Option<SearchDiff>, ServerFnError> {
    use ssr::{summary, SearchRow, SuggestionRow};
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_search(&st.pool, uid).await?;

    let current: Option<SearchRow> = sqlx::query_as(
        "select id, keyword, language, country, status, error, suggestion_count, created_at,
                provider, source
           from searches where id = $1",
    )
    .bind(uid)
    .fetch_optional(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let Some(current) = current else {
        return Err(ServerFnError::new("search not found"));
    };

    // The most recent finished run of the same keyword/source before this one.
    let previous: Option<SearchRow> = sqlx::query_as(
        "select id, keyword, language, country, status, error, suggestion_count, created_at,
                provider, source
           from searches
          where lower(keyword) = lower($1) and source = $2 and status = 'done'
            and created_at < $3
            and project_id = (select project_id from searches where id = $4)
          order by created_at desc
          limit 1",
    )
    .bind(&current.1)
    .bind(&current.9)
    .bind(current.7)
    .bind(uid)
    .fetch_optional(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let Some(previous) = previous else {
        return Ok(None);
    };

    let fetch = |a: uuid::Uuid, b: uuid::Uuid| {
        let pool = st.pool.clone();
        async move {
            sqlx::query_as::<_, SuggestionRow>(
                "select text, category, modifier, search_volume, cpc, competition,
                        monthly, trend_yearly, trend_quarterly, bing_volume, ai_volume, ai_monthly
                   from suggestions
                  where search_id = $1
                    and text not in (select text from suggestions where search_id = $2)
                  order by search_volume desc nulls last, text",
            )
            .bind(a)
            .bind(b)
            .fetch_all(&pool)
            .await
        }
    };

    let added = fetch(current.0, previous.0)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    let removed = fetch(previous.0, current.0)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    let to_suggestions = |rows: Vec<SuggestionRow>| rows.into_iter().map(ssr::suggestion).collect();

    Ok(Some(SearchDiff {
        previous: summary(previous),
        current: summary(current),
        added: to_suggestions(added),
        removed: to_suggestions(removed),
    }))
}

/// Re-runs an existing search with the same keyword, market and source.
///
/// Paired with the comparison view this covers the practical half of trend
/// monitoring: run it again, see what moved. Scheduling and notifications would
/// need accounts and a mail path, which this single-user app does not have.
#[server(RerunSearch, "/api")]
pub async fn rerun_search(id: String) -> Result<String, ServerFnError> {
    use apalis::prelude::Storage;

    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let mut st = ssr::state()?;
    ssr::writer()?;
    ssr::own_search(&st.pool, uid).await?;

    let original: Option<(String, String, String, String, String)> =
        sqlx::query_as("select keyword, language, country, source, mode from searches where id = $1")
            .bind(uid)
            .fetch_optional(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;

    let Some((keyword, language, country, source, mode)) = original else {
        return Err(ServerFnError::new("search not found"));
    };

    let new_id: uuid::Uuid = sqlx::query_scalar(
        "insert into searches (keyword, language, country, source, mode, project_id)
         select $1, $2, $3, $4, $5, project_id from searches where id = $6 returning id",
    )
    .bind(&keyword)
    .bind(&language)
    .bind(&country)
    .bind(&source)
    .bind(&mode)
    .bind(uid)
    .fetch_one(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    st.storage
        .push(crate::jobs::HarvestJob {
            search_id: new_id,
            keyword,
            language,
            country,
            source,
            mode,
        })
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    leptos_axum::redirect(&format!("/search/{new_id}"));
    Ok(new_id.to_string())
}

/// Re-runs a search from the saved list, staying on the list.
///
/// Same work as [`rerun_search`] without the redirect: from a list of fifteen
/// searches, being thrown onto one result page is the wrong outcome. The
/// refreshed row appears in place once the job finishes.
#[server(UpdateSearch, "/api")]
pub async fn update_search(id: String) -> Result<String, ServerFnError> {
    use apalis::prelude::Storage;

    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let mut st = ssr::state()?;
    ssr::writer()?;
    ssr::own_search(&st.pool, uid).await?;

    let original: Option<(String, String, String, String, String)> =
        sqlx::query_as("select keyword, language, country, source, mode from searches where id = $1")
            .bind(uid)
            .fetch_optional(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;

    let Some((keyword, language, country, source, mode)) = original else {
        return Err(ServerFnError::new("search not found"));
    };

    let new_id: uuid::Uuid = sqlx::query_scalar(
        "insert into searches (keyword, language, country, source, mode, project_id)
         select $1, $2, $3, $4, $5, project_id from searches where id = $6 returning id",
    )
    .bind(&keyword)
    .bind(&language)
    .bind(&country)
    .bind(&source)
    .bind(&mode)
    .bind(uid)
    .fetch_one(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    st.storage
        .push(crate::jobs::HarvestJob {
            search_id: new_id,
            keyword,
            language,
            country,
            source,
            mode,
        })
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(new_id.to_string())
}

/// How the same keyword looks across the engines it has been run on.
///
/// Returns nothing unless at least two sources have a finished run, since a
/// comparison of one thing with itself is noise. Uses the newest run per
/// source, so re-running one engine refreshes its column without disturbing
/// the others.
#[server(SourceComparison, "/api")]
pub async fn source_comparison(id: String) -> Result<Option<SourceOverlap>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_search(&st.pool, uid).await?;

    let head: Option<(String, String, String)> =
        sqlx::query_as("select keyword, language, country from searches where id = $1")
            .bind(uid)
            .fetch_optional(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
    let Some((keyword, language, country)) = head else {
        return Ok(None);
    };

    type Row = (String, String, Option<i64>, Option<f64>, Option<i64>);
    let rows: Vec<Row> = sqlx::query_as(
        "with latest as (
             select distinct on (source) id, source
               from searches
              where lower(keyword) = lower($1) and language = $2 and country = $3
                and status = 'done'
                and project_id = (select project_id from searches where id = $4)
              order by source, created_at desc
         )
         select l.source, g.text, g.search_volume, g.cpc, g.bing_volume
           from latest l join suggestions g on g.search_id = l.id",
    )
    .bind(&keyword)
    .bind(&language)
    .bind(&country)
    .bind(uid)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let mut sources: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
    sources.sort();
    sources.dedup();
    if sources.len() < 2 {
        return Ok(None);
    }

    // Phrase -> which sources offer it, with the richest data kept (Google is
    // the only source carrying volume, so its copy wins when present).
    use std::collections::BTreeMap;
    let mut by_text: BTreeMap<String, (Vec<String>, Suggestion)> = BTreeMap::new();
    for (source, text, vol, cpc, bing) in rows {
        let key = text.trim().to_lowercase();
        let entry = by_text
            .entry(key)
            .or_insert_with(|| (Vec::new(), Suggestion::new(text.clone(), "", "")));
        if !entry.0.contains(&source) {
            entry.0.push(source);
        }
        if vol.is_some() {
            entry.1.search_volume = vol;
            entry.1.cpc = cpc;
        }
        if bing.is_some() {
            entry.1.bing_volume = bing;
        }
    }

    let n = sources.len();
    let mut shared = Vec::new();
    let mut only: BTreeMap<String, Vec<Suggestion>> = BTreeMap::new();
    for (_, (srcs, s)) in by_text {
        if srcs.len() == n {
            shared.push(s);
        } else if srcs.len() == 1 {
            only.entry(srcs[0].clone()).or_default().push(s);
        }
    }
    // Most searched first where volume exists. Bing and YouTube carry none, and
    // alphabetical order there put the oddest phrases on top ("acnh ile
    // kawaii"), so ties fall back to length: shorter phrases are the
    // established ones, long tails are the strays.
    let by_volume = |a: &Suggestion, b: &Suggestion| {
        b.search_volume
            .cmp(&a.search_volume)
            .then(a.text.len().cmp(&b.text.len()))
    };
    shared.sort_by(by_volume);
    for v in only.values_mut() {
        v.sort_by(by_volume);
    }

    Ok(Some(SourceOverlap {
        keyword,
        sources,
        shared,
        only: only.into_iter().collect(),
    }))
}

/// Checks a finished draft's figures and attributions against the competitor
/// pages and the AI answer stored for its brief.
///
/// Run on demand rather than on every page load: the corpus is ~130k
/// characters per brief and the scan is not free.
#[server(CheckDraft, "/api")]
pub async fn check_draft(draft_id: String) -> Result<DraftCheck, ServerFnError> {
    use crate::aeo::verify::{verify, ClaimKind, Source};
    use crate::domain::UncheckedClaim;

    let uid = uuid::Uuid::parse_str(&draft_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_draft(&st.pool, uid).await?;

    let head: Option<(uuid::Uuid, Option<String>)> =
        sqlx::query_as("select brief_id, content from drafts where id = $1")
            .bind(uid)
            .fetch_optional(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
    let Some((brief_id, Some(content))) = head else {
        return Err(ServerFnError::new("draft not found or not written yet"));
    };

    let comps: Vec<(String, String)> = sqlx::query_as(
        "select domain, content from brief_competitors
          where brief_id = $1 and content is not null",
    )
    .bind(brief_id)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    let ai: Option<String> = sqlx::query_scalar("select ai_overview from briefs where id = $1")
        .bind(brief_id)
        .fetch_one(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    let mut sources: Vec<Source> = comps
        .iter()
        .map(|(d, t)| Source { name: d, text: t })
        .collect();
    if let Some(a) = &ai {
        sources.push(Source {
            name: "AI overview",
            text: a,
        });
    }
    let n_sources = sources.len();
    if n_sources == 0 {
        // Briefs researched before competitor text was stored have nothing
        // to check against. Say so instead of reporting every claim as
        // unbacked, which would be the same number with the opposite meaning.
        return Ok(DraftCheck {
            total: 0,
            backed: 0,
            unbacked: vec![],
            sources: 0,
        });
    }

    let v = verify(&content, &sources);
    Ok(DraftCheck {
        total: v.total(),
        backed: v.backed(),
        unbacked: v
            .unbacked()
            .into_iter()
            .map(|c| UncheckedClaim {
                text: c.text.clone(),
                kind: match c.kind {
                    ClaimKind::Figure => "figure".into(),
                    ClaimKind::Attribution => "attribution".into(),
                },
            })
            .collect(),
        sources: n_sources,
    })
}

/// Starts or stops watching a search's keyword on a schedule.
#[server(ToggleWatch, "/api")]
pub async fn toggle_watch(
    search_id: String,
    every_days: Option<i32>,
) -> Result<bool, ServerFnError> {
    let interval = DaysInterval::try_from(every_days.unwrap_or(7)).map_err(ServerFnError::new)?;
    let uid = uuid::Uuid::parse_str(&search_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    let project = ssr::writer()?;
    ssr::own_search(&st.pool, uid).await?;

    let head: Option<(String, String, String, String)> =
        sqlx::query_as("select keyword, language, country, source from searches where id = $1")
            .bind(uid)
            .fetch_optional(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
    let Some((keyword, language, country, source)) = head else {
        return Err(ServerFnError::new("search not found"));
    };

    // The first run already happened (that is the search being watched), so
    // the clock starts now rather than firing immediately.
    let now_enabled: bool = sqlx::query_scalar(
        "insert into watches (keyword, language, country, source, every_days, last_run_at, project_id)
         values ($1, $2, $3, $4, $5, now(), $6)
         on conflict (project_id, lower(keyword), language, country, source) do update
            set enabled = not watches.enabled,
                every_days = coalesce($5, watches.every_days)
         returning enabled",
    )
    .bind(&keyword)
    .bind(&language)
    .bind(&country)
    .bind(&source)
    .bind(interval.0)
    .bind(project)
    .fetch_one(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(now_enabled)
}

/// Whether this search's keyword is being watched.
#[server(WatchStatus, "/api")]
pub async fn watch_status(search_id: String) -> Result<Option<i32>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&search_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_search(&st.pool, uid).await?;
    let days: Option<i32> = sqlx::query_scalar(
        "select w.every_days from watches w join searches s
             on lower(s.keyword) = lower(w.keyword) and s.language = w.language
            and s.country = w.country and s.source = w.source and s.project_id = w.project_id
          where s.id = $1 and w.enabled",
    )
    .bind(uid)
    .fetch_optional(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(days)
}

/// Every watch with what moved on its last run.
#[server(ListWatches, "/api")]
pub async fn list_watches() -> Result<Vec<WatchSummary>, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::project()?;

    type Row = (
        uuid::Uuid,
        String,
        String,
        String,
        String,
        i32,
        bool,
        Option<uuid::Uuid>,
        Option<uuid::Uuid>,
        Option<chrono::DateTime<chrono::Utc>>,
    );
    // The two newest finished runs per watch, so the diff is newest vs the
    // one before, which is what "what changed" means.
    let rows: Vec<Row> = sqlx::query_as(
        "select w.id, w.keyword, w.source, w.language, w.country, w.every_days, w.enabled,
                r.ids[1], r.ids[2], r.newest
           from watches w
           left join lateral (
                select array_agg(s.id order by s.created_at desc) ids,
                       max(s.created_at) newest
                  from (select id, created_at from searches s2
                         where lower(s2.keyword) = lower(w.keyword)
                           and s2.language = w.language and s2.country = w.country
                           and s2.source = w.source and s2.status = 'done'
                           and s2.project_id = w.project_id
                         order by created_at desc limit 2) s
           ) r on true
          where w.project_id = $1
          order by w.enabled desc, r.newest desc nulls last",
    )
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let mut out = Vec::new();
    for (id, keyword, source, language, country, every_days, enabled, newest, prev, at) in rows {
        let (added, removed) = match (newest, prev) {
            (Some(n), Some(p)) => {
                let a: i64 = sqlx::query_scalar(
                    "select count(*) from suggestions n where n.search_id = $1
                       and not exists (select 1 from suggestions p
                                        where p.search_id = $2 and lower(p.text) = lower(n.text))",
                )
                .bind(n)
                .bind(p)
                .fetch_one(&st.pool)
                .await
                .map_err(|e| ServerFnError::new(e.to_string()))?;
                let r: i64 = sqlx::query_scalar(
                    "select count(*) from suggestions p where p.search_id = $2
                       and not exists (select 1 from suggestions n
                                        where n.search_id = $1 and lower(n.text) = lower(p.text))",
                )
                .bind(n)
                .bind(p)
                .fetch_one(&st.pool)
                .await
                .map_err(|e| ServerFnError::new(e.to_string()))?;
                (a as i32, r as i32)
            }
            _ => (0, 0),
        };
        out.push(WatchSummary {
            id: id.to_string(),
            keyword,
            source,
            language,
            country,
            every_days,
            enabled,
            latest_search: newest.map(|u| u.to_string()),
            added,
            removed,
            age: at.map(ssr::humanise_age).unwrap_or_else(|| "never".into()),
        });
    }
    Ok(out)
}

/// The site the user is optimising, normalised. Empty when unset.

/// Projects the caller can open, the active one marked.
#[server(ListProjects, "/api")]
pub async fn list_projects() -> Result<Vec<crate::domain::ProjectInfo>, ServerFnError> {
    let st = ssr::state()?;
    let ctx = ssr::ctx()?;
    crate::projects::list(&st.pool, &ctx)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

#[server(ProjectCards, "/api")]
pub async fn project_cards() -> Result<Vec<crate::domain::ProjectCard>, ServerFnError> {
    let st = ssr::state()?;
    let ctx = ssr::ctx()?;
    crate::projects::cards(&st.pool, &ctx)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

/// Switches the active project by setting the cookie the auth layer reads.
/// Membership is checked here and again on every request.
#[server(SwitchProject, "/api")]
pub async fn switch_project(id: String) -> Result<(), ServerFnError> {
    let st = ssr::state()?;
    let ctx = ssr::ctx()?;
    let pid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let ok = crate::projects::can_open(&st.pool, &ctx, pid)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    if !ok {
        return Err(ServerFnError::new("not found"));
    }
    set_project_cookie(pid);
    leptos_axum::redirect("/");
    Ok(())
}

#[cfg(feature = "ssr")]
fn set_project_cookie(pid: uuid::Uuid) {
    if let Some(res) = use_context::<leptos_axum::ResponseOptions>() {
        if let Ok(v) = axum::http::HeaderValue::from_str(&format!(
            "{}={pid}; Path=/; Max-Age=31536000; SameSite=Lax; HttpOnly",
            crate::auth::PROJECT_COOKIE
        )) {
            res.append_header(axum::http::header::SET_COOKIE, v);
        }
    }
}

#[server(CreateProject, "/api")]
pub async fn create_project(name: String, domain: Option<String>) -> Result<(), ServerFnError> {
    let st = ssr::state()?;
    let ctx = ssr::ctx()?;
    // Check the optional site before creating anything, so a typo does not
    // leave a half-made project behind.
    let d = crate::aeo::normalise_domain(domain.as_deref().unwrap_or(""));
    if !d.is_empty() && !d.contains('.') {
        return Err(ServerFnError::new("enter a domain, for example kawa.pl"));
    }
    let p = crate::projects::create(&st.pool, &ctx, &name)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    if let Ok(pid) = uuid::Uuid::parse_str(&p.id) {
        if !d.is_empty() {
            sqlx::query(
                "insert into project_settings (project_id, key, value) values ($1, 'domain', $2)
                 on conflict (project_id, key) do update set value = excluded.value, updated_at = now()",
            )
            .bind(pid)
            .bind(&d)
            .execute(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
        }
        set_project_cookie(pid);
    }
    // Straight into the new, empty project.
    leptos_axum::redirect("/");
    Ok(())
}

#[server(RenameProject, "/api")]
pub async fn rename_project(name: String) -> Result<(), ServerFnError> {
    let st = ssr::state()?;
    let ctx = ssr::ctx()?;
    crate::projects::rename(&st.pool, &ctx, &name)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

#[server(ListTokens, "/api")]
pub async fn list_tokens() -> Result<Vec<crate::domain::TokenInfo>, ServerFnError> {
    let st = ssr::state()?;
    let ctx = ssr::ctx()?;
    crate::projects::tokens(&st.pool, &ctx)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

#[server(CreateToken, "/api")]
pub async fn create_token(name: String) -> Result<crate::domain::NewToken, ServerFnError> {
    let st = ssr::state()?;
    let ctx = ssr::ctx()?;
    crate::projects::create_token(&st.pool, &ctx, &name)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

#[server(RevokeToken, "/api")]
pub async fn revoke_token(id: String) -> Result<(), ServerFnError> {
    let st = ssr::state()?;
    let ctx = ssr::ctx()?;
    let tid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    crate::projects::revoke_token(&st.pool, &ctx, tid)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

/// What the sign-in page needs: whether Clerk is on and its frontend key.
#[server(AuthInfo, "/api")]
pub async fn auth_info() -> Result<crate::domain::AuthInfo, ServerFnError> {
    let cfg = use_context::<crate::auth::AuthConfig>();
    Ok(crate::domain::AuthInfo {
        clerk: cfg.as_ref().is_some_and(|c| c.mode == crate::auth::Mode::Clerk),
        publishable_key: cfg.and_then(|c| c.clerk_publishable_key),
    })
}

#[server(MyDomain, "/api")]
pub async fn my_domain() -> Result<String, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::project()?;
    let v: Option<String> = sqlx::query_scalar(
        "select value from project_settings where project_id = $1 and key = 'domain'",
    )
    .bind(project)
        .fetch_optional(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(v.unwrap_or_default())
}

/// Sets the user's site. An empty value clears it.
#[server(SetMyDomain, "/api")]
pub async fn set_my_domain(domain: String) -> Result<String, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::writer()?;
    let d = crate::aeo::normalise_domain(&domain);
    if d.is_empty() {
        sqlx::query("delete from project_settings where project_id = $1 and key = 'domain'")
            .bind(project)
            .execute(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
        return Ok(String::new());
    }
    if !d.contains('.') {
        return Err(ServerFnError::new("enter a domain, for example kawa.pl"));
    }
    sqlx::query(
        "insert into project_settings (project_id, key, value) values ($2, 'domain', $1)
         on conflict (project_id, key) do update set value = excluded.value, updated_at = now()",
    )
    .bind(&d)
    .bind(project)
    .execute(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(d)
}

/// Where the user's site stands for one brief, without a form.
///
/// Read-only. It used to record the check as the manual button does, but a
/// server function that writes is called once for SSR and once again on
/// hydration, and the second call's row had a newer timestamp than the first
/// rendered, so the two renders disagreed and hydration panicked (seen in 2 of
/// 5 loads). Recording now happens once, in the brief job, when the research
/// finishes.
#[server(MyStanding, "/api")]
pub async fn my_standing(brief_id: String) -> Result<Option<CitationRecord>, ServerFnError> {
    let domain = my_domain().await?;
    if domain.is_empty() {
        return Ok(None);
    }
    let uid = uuid::Uuid::parse_str(&brief_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_brief(&st.pool, uid).await?;
    let brief = crate::draft_job::load_brief(&st.pool, uid)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    let c = crate::aeo::check(&brief, &domain);
    Ok(Some(CitationRecord {
        domain: c.domain,
        topic: brief.topic,
        cited: c.cited,
        citation_rank: c.citation_rank.map(|r| r as i32),
        organic_rank: c.organic_rank,
        mentions: c.mentions as i32,
        created_at: String::new(),
    }))
}

/// Phrases a competitor ranks top 10 for that the user's site does not.
///
/// Costs one paid call ($0.013) and is stored, because the interesting
/// question later is whether the gap shrank.
#[server(RunKeywordGap, "/api")]
pub async fn run_keyword_gap(competitor: String, market: String) -> Result<GapRun, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::writer()?;
    let mine = my_domain().await?;
    if mine.is_empty() {
        return Err(ServerFnError::new("set your site in the header first"));
    }
    let competitor = crate::aeo::normalise_domain(&competitor);
    if competitor.is_empty() || !competitor.contains('.') {
        return Err(ServerFnError::new(
            "enter the competitor's domain, for example fitomed.pl",
        ));
    }
    if competitor == mine {
        return Err(ServerFnError::new("that is your own site"));
    }
    let m = crate::domain::market(&market)
        .ok_or_else(|| ServerFnError::new(format!("unsupported market: {market}")))?;

    let Some(provider) =
        crate::providers::dataforseo_from_env().map_err(|e| ServerFnError::new(e.to_string()))?
    else {
        return Err(ServerFnError::new(
            "keyword gap needs DataForSEO credentials",
        ));
    };
    let (mut phrases, total) = provider
        .keyword_gap(&competitor, &mine, m.language, m.country, 200)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    // Their own name is not a gap: "fitomed" ranking #1 for "fitomed" tells
    // nobody anything, and it sat in the first screenful of the first run.
    let brand = competitor
        .split('.')
        .next()
        .unwrap_or_default()
        .to_lowercase();
    if brand.len() >= 4 {
        phrases.retain(|p| !p.keyword.to_lowercase().contains(&brand));
    }

    let id: uuid::Uuid = sqlx::query_scalar(
        "insert into gap_runs (competitor, mine, language, country, phrases, total, project_id)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(&competitor)
    .bind(&mine)
    .bind(m.language)
    .bind(m.country)
    .bind(serde_json::to_value(&phrases).unwrap_or_default())
    .bind(total as i32)
    .bind(project)
    .fetch_one(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(GapRun {
        id: id.to_string(),
        competitor,
        mine,
        language: m.language.into(),
        country: m.country.into(),
        phrases,
        total: total as i32,
        created_at: "just now".into(),
    })
}

/// An AI reading of one section, from facts read out of the database.
///
/// The model is handed figures assembled by `summarise`, never the page and
/// never a query: it can only arrange what was measured. Both the answer
/// and the facts it was given are stored, so a reader can check one against
/// the other. Cached per section, because it costs a call and says the same
/// thing until the data moves.
#[server(SummariseSection, "/api")]
pub async fn summarise_section(
    kind: String,
    search_id: Option<String>,
    refresh: Option<bool>,
) -> Result<crate::domain::SectionSummary, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::writer()?;
    let k = crate::summarise::parse(&kind)
        .ok_or_else(|| ServerFnError::new(format!("unknown section: {kind}")))?;
    let uid = match search_id.as_deref().filter(|s| !s.is_empty()) {
        Some(s) => Some(uuid::Uuid::parse_str(s).map_err(|_| ServerFnError::new("bad id"))?),
        None => None,
    };
    if let Some(id) = uid {
        ssr::own_search(&st.pool, id).await?;
    }

    if !refresh.unwrap_or(false) {
        type Row = (String, String, String, chrono::DateTime<chrono::Utc>);
        let cached: Option<Row> = sqlx::query_as(
            "select summary, facts, model, created_at from summaries
              where coalesce(search_id, '00000000-0000-0000-0000-000000000000'::uuid)
                  = coalesce($1, '00000000-0000-0000-0000-000000000000'::uuid)
                and kind = $2 and project_id = $3",
        )
        .bind(uid)
        .bind(k.as_str())
        .bind(project)
        .fetch_optional(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
        if let Some(r) = cached {
            return Ok(crate::domain::SectionSummary {
                kind,
                summary: r.0,
                facts: r.1,
                model: r.2,
                created_at: ssr::humanise_age(r.3),
            });
        }
    }

    // Built here rather than held in AppState: AppState is cloned into every
    // request and a writer is only needed by the two server fns that write.
    let writer = crate::writer::Writers::from_env()
        .map_err(|e| ServerFnError::new(e.to_string()))?
        .0
        .ok_or_else(|| ServerFnError::new("summaries need OPENROUTER_API_KEY"))?;
    let (title, facts) = crate::summarise::facts(&st.pool, k, uid, project)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    let summary = writer
        .interpret(&title, &facts)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    let model = writer.model();

    sqlx::query(
        "insert into summaries (search_id, kind, facts, summary, model, project_id)
         values ($1, $2, $3, $4, $5, $6)
         on conflict (project_id, coalesce(search_id, '00000000-0000-0000-0000-000000000000'::uuid), kind)
         do update set facts = excluded.facts, summary = excluded.summary,
                       model = excluded.model, created_at = now()",
    )
    .bind(uid)
    .bind(k.as_str())
    .bind(&facts)
    .bind(&summary)
    .bind(&model)
    .bind(project)
    .execute(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(crate::domain::SectionSummary {
        kind,
        summary,
        facts,
        model,
        created_at: "just now".into(),
    })
}

/// Every tracked page with its checks, newest first./// Every tracked page with its checks, newest first.
#[server(ListTrackedPages, "/api")]
pub async fn list_tracked_pages() -> Result<Vec<TrackedPage>, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::project()?;
    type Row = (
        uuid::Uuid,
        String,
        String,
        String,
        String,
        serde_json::Value,
        bool,
        chrono::DateTime<chrono::Utc>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "select id, url, topic, language, country, phrases, enabled, created_at
           from tracked_pages where project_id = $1 order by created_at desc",
    )
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let mut out = Vec::new();
    for r in rows {
        type CheckRow = (
            Option<i32>,
            serde_json::Value,
            Option<bool>,
            chrono::DateTime<chrono::Utc>,
        );
        let checks: Vec<CheckRow> = sqlx::query_as(
            "select best_rank, ranks, cited, checked_at from page_checks
              where page_id = $1 order by checked_at desc limit 12",
        )
        .bind(r.0)
        .fetch_all(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
        out.push(TrackedPage {
            id: r.0.to_string(),
            url: r.1,
            topic: r.2,
            language: r.3,
            country: r.4,
            phrases: serde_json::from_value(r.5).unwrap_or_default(),
            enabled: r.6,
            created_at: ssr::humanise_age(r.7),
            checks: checks
                .into_iter()
                .map(|c| PageCheck {
                    best_rank: c.0,
                    ranks: serde_json::from_value(c.1).unwrap_or_default(),
                    cited: c.2,
                    checked_at: ssr::humanise_age(c.3),
                })
                .collect(),
        });
    }
    Ok(out)
}

/// Starts tracking a published page.
#[server(TrackPage, "/api")]
pub async fn track_page(
    url: String,
    topic: String,
    market: String,
    phrases: String,
) -> Result<String, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::writer()?;
    let url = url.trim().to_string();
    if url.is_empty() || !url.contains('.') {
        return Err(ServerFnError::new("enter the page's address"));
    }
    let url = if url.starts_with("http") {
        url
    } else {
        format!("https://{url}")
    };
    let topic = topic.trim().to_string();
    if topic.is_empty() {
        return Err(ServerFnError::new(
            "what topic is the page for? It is checked against that phrase",
        ));
    }
    let m = crate::domain::market(&market)
        .ok_or_else(|| ServerFnError::new(format!("unsupported market: {market}")))?;
    let mut list: Vec<String> = phrases
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    if list.is_empty() {
        list.push(topic.clone());
    }
    list.truncate(crate::pages::MAX_PHRASES);

    let id: uuid::Uuid = sqlx::query_scalar(
        "insert into tracked_pages (url, topic, language, country, phrases, project_id)
         values ($1, $2, $3, $4, $5, $6)
         on conflict (project_id, url) do update
            set topic = excluded.topic, phrases = excluded.phrases, enabled = true
         returning id",
    )
    .bind(&url)
    .bind(&topic)
    .bind(m.language)
    .bind(m.country)
    .bind(serde_json::to_value(&list).unwrap_or_default())
    .bind(project)
    .fetch_one(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(id.to_string())
}

/// Checks one tracked page now.
#[server(CheckTrackedPage, "/api")]
pub async fn check_tracked_page(page_id: String) -> Result<PageCheck, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&page_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::writer()?;
    ssr::own_page(&st.pool, uid).await?;
    let Some(provider) =
        crate::providers::dataforseo_from_env().map_err(|e| ServerFnError::new(e.to_string()))?
    else {
        return Err(ServerFnError::new(
            "checking a page needs DataForSEO credentials",
        ));
    };
    crate::pages::check_page(&st.pool, &provider, uid)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

/// Stops checking a page.
#[server(UntrackPage, "/api")]
pub async fn untrack_page(page_id: String) -> Result<(), ServerFnError> {
    let uid = uuid::Uuid::parse_str(&page_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::writer()?;
    ssr::own_page(&st.pool, uid).await?;
    sqlx::query("update tracked_pages set enabled = not enabled where id = $1")
        .bind(uid)
        .execute(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}

/// Past answer-engine runs for a search, newest first./// Past answer-engine runs for a search, newest first.
#[server(AiAnswerRuns, "/api")]
pub async fn ai_answer_runs(search_id: String) -> Result<Vec<AiAnswerRun>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&search_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_search(&st.pool, uid).await?;
    type RunRow = (
        uuid::Uuid,
        String,
        String,
        String,
        String,
        String,
        chrono::DateTime<chrono::Utc>,
    );
    let runs: Vec<RunRow> = sqlx::query_as(
        "select id, topic, language, country, domain, model, created_at
           from ai_answer_runs where search_id = $1 order by created_at desc limit 10",
    )
    .bind(uid)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    let mut out = Vec::new();
    for r in runs {
        type AnsRow = (
            String,
            String,
            serde_json::Value,
            serde_json::Value,
            bool,
            Option<i32>,
        );
        let answers: Vec<AnsRow> = sqlx::query_as(
            "select question, answer, domains, urls, cited, cited_rank
               from ai_answers where run_id = $1 order by cited desc, question",
        )
        .bind(r.0)
        .fetch_all(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
        out.push(AiAnswerRun {
            id: r.0.to_string(),
            topic: r.1,
            language: r.2,
            country: r.3,
            domain: r.4,
            model: r.5,
            created_at: ssr::humanise_age(r.6),
            answers: answers
                .into_iter()
                .map(|a| AiAnswer {
                    question: a.0,
                    answer: a.1,
                    domains: serde_json::from_value(a.2).unwrap_or_default(),
                    urls: serde_json::from_value(a.3).unwrap_or_default(),
                    cited: a.4,
                    cited_rank: a.5,
                })
                .collect(),
        });
    }
    Ok(out)
}

/// Puts the topic's real questions to Perplexity and records who it cites.
///
/// The one measurement that is about the answer engine rather than Google:
/// of the questions people ask an assistant about this topic, in how many
/// does it mention your site, and who does it mention instead. Questions
/// must first be explicitly approved and stored. Clients cannot submit prompts here.
#[server(AskAnswerEngine, "/api")]
pub async fn ask_answer_engine(search_id: String) -> Result<AiAnswerRun, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&search_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::writer()?;
    ssr::own_search(&st.pool, uid).await?;
    let Some(provider) =
        crate::providers::dataforseo_from_env().map_err(|e| ServerFnError::new(e.to_string()))?
    else {
        return Err(ServerFnError::new(
            "asking the answer engine needs DataForSEO credentials",
        ));
    };
    let domain = my_domain().await?;
    crate::ai_answers::ask_and_store(&st.pool, &provider, uid, &domain)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

/// Turns the answer-engine check on or off for this topic's watch.
///
/// Reuses the watch the "Track changes" button creates, so the questions
/// are re-asked on the same schedule and the citation count becomes a
/// series rather than a snapshot.
#[server(ToggleAskAi, "/api")]
pub async fn toggle_ask_ai(search_id: String) -> Result<bool, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&search_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::writer()?;
    ssr::own_search(&st.pool, uid).await?;
    let now_on: Option<bool> = sqlx::query_scalar(
        "update watches w set ask_ai = not w.ask_ai
           from searches s
          where s.id = $1 and lower(s.keyword) = lower(w.keyword)
            and s.language = w.language and s.country = w.country and s.source = w.source
            and s.project_id = w.project_id
            and (w.ask_ai or exists (
                select 1 from prompt_selections p where p.project_id = s.project_id
                  and p.topic = lower(s.keyword)
                  and p.language = s.language and p.country = s.country and p.source = s.source))
      returning w.ask_ai",
    )
    .bind(uid)
    .fetch_optional(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    match now_on {
        Some(v) => Ok(v),
        None => Err(ServerFnError::new(
            "Approve a prompt set and turn on Track changes first. Only the approved set is re-asked.",
        )),
    }
}

/// Whether this topic's watch re-asks the answer engine.
#[server(AskAiStatus, "/api")]
pub async fn ask_ai_status(search_id: String) -> Result<Option<bool>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&search_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_search(&st.pool, uid).await?;
    let v: Option<bool> = sqlx::query_scalar(
        "select w.ask_ai from watches w join searches s
             on lower(s.keyword) = lower(w.keyword) and s.language = w.language
            and s.country = w.country and s.source = w.source and s.project_id = w.project_id
          where s.id = $1 and w.enabled",
    )
    .bind(uid)
    .fetch_optional(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(v)
}

/// Stored appetite rows for a search, most watched first.
#[server(YoutubeAppetiteStatus, "/api")]
pub async fn youtube_appetite_status(
    search_id: String,
) -> Result<Vec<YoutubeAppetite>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&search_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_search(&st.pool, uid).await?;
    type Row = (
        String,
        i32,
        i64,
        i64,
        i32,
        serde_json::Value,
        chrono::DateTime<chrono::Utc>,
        i32,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "select phrase, videos, views_top10, views_median, fresh, top, checked_at, ads_dropped
           from youtube_appetite where search_id = $1
          order by views_top10 desc",
    )
    .bind(uid)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|r| YoutubeAppetite {
            phrase: r.0,
            videos: r.1,
            ads_dropped: r.7,
            views_top10: r.2,
            views_median: r.3,
            fresh: r.4,
            top: serde_json::from_value(r.5).unwrap_or_default(),
            checked_at: ssr::humanise_age(r.6),
        })
        .collect())
}

/// Asks YouTube what it ranks for the seed and the biggest topics, and
/// sums the views.
///
/// Phrases arrive newline-separated; the seed goes first. Capped at twelve
/// so a click costs about $0.02, not $1.40 for every phrase in the run. A
/// phrase that fails leaves no row rather than failing the rest.
#[server(YoutubeAppetiteRun, "/api")]
pub async fn youtube_appetite_run(
    search_id: String,
    phrases: String,
) -> Result<Vec<YoutubeAppetite>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&search_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::writer()?;
    ssr::own_search(&st.pool, uid).await?;
    let head: Option<(String, String)> =
        sqlx::query_as("select language, country from searches where id = $1")
            .bind(uid)
            .fetch_optional(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
    let Some((language, country)) = head else {
        return Err(ServerFnError::new("search not found"));
    };
    let Some(provider) =
        crate::providers::dataforseo_from_env().map_err(|e| ServerFnError::new(e.to_string()))?
    else {
        return Err(ServerFnError::new(
            "the YouTube check needs DataForSEO credentials",
        ));
    };
    let mut list: Vec<String> = phrases
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    list.dedup();
    list.truncate(12);
    if list.is_empty() {
        return Err(ServerFnError::new("no phrases to check"));
    }

    let fetches = list
        .iter()
        .map(|p| provider.youtube_serp(p, &language, &country));
    let results = futures::future::join_all(fetches).await;

    let mut out = Vec::new();
    for (phrase, res) in list.into_iter().zip(results) {
        let videos = match res {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("youtube serp for `{phrase}` skipped: {e}");
                continue;
            }
        };
        // A 15-second clip with millions of views is an advert, and a
        // brand's own adverts rank for the brand's phrases. Anything under a
        // minute is dropped before the top ten is taken; the count is kept
        // so the row can say so.
        let (clips, real): (Vec<_>, Vec<_>) = videos
            .iter()
            .cloned()
            .partition(|v| v.seconds > 0 && v.seconds < 60);
        let ads_dropped = clips.len() as i32;
        let top: Vec<crate::domain::YoutubeVideo> = real.into_iter().take(10).collect();
        let mut views: Vec<i64> = top.iter().map(|v| v.views).collect();
        views.sort_unstable();
        let median = views.get(views.len() / 2).copied().unwrap_or(0);
        let sum: i64 = views.iter().sum();
        // YouTube's age string is in the market's language; "days", "weeks"
        // and "months" are within a year in any of ours, "year"/"rok"/"lat"/
        // "Jahr"/"an" are not. Anything unparsed counts as old.
        let fresh = top.iter().filter(|v| is_within_a_year(&v.age)).count() as i32;

        sqlx::query(
            "insert into youtube_appetite
                 (search_id, phrase, videos, views_top10, views_median, fresh, top, ads_dropped)
             values ($1, $2, $3, $4, $5, $6, $7, $8)
             on conflict (search_id, phrase) do update
                set videos = excluded.videos, views_top10 = excluded.views_top10,
                    views_median = excluded.views_median, fresh = excluded.fresh,
                    top = excluded.top, ads_dropped = excluded.ads_dropped,
                    checked_at = now()",
        )
        .bind(uid)
        .bind(&phrase)
        .bind(videos.len() as i32)
        .bind(sum)
        .bind(median)
        .bind(fresh)
        .bind(serde_json::to_value(&top).unwrap_or_default())
        .bind(ads_dropped)
        .execute(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

        out.push(YoutubeAppetite {
            phrase,
            videos: videos.len() as i32,
            ads_dropped,
            views_top10: sum,
            views_median: median,
            fresh,
            top,
            checked_at: "just now".into(),
        });
    }
    out.sort_by_key(|b| std::cmp::Reverse(b.views_top10));
    Ok(out)
}

/// The stored YouTube check for a search, if one was run.
#[server(YoutubeStatus, "/api")]
pub async fn youtube_status(search_id: String) -> Result<Option<YoutubeCheck>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&search_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_search(&st.pool, uid).await?;
    type Row = (
        String,
        serde_json::Value,
        serde_json::Value,
        serde_json::Value,
        serde_json::Value,
        chrono::DateTime<chrono::Utc>,
    );
    let row: Option<Row> = sqlx::query_as(
        "select s.keyword, y.weekly, y.weekly_web, y.top, y.rising, y.checked_at
           from youtube_checks y join searches s on s.id = y.search_id
          where y.search_id = $1",
    )
    .bind(uid)
    .fetch_optional(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(row.map(|r| YoutubeCheck {
        keyword: r.0,
        weekly: serde_json::from_value(r.1).unwrap_or_default(),
        weekly_web: serde_json::from_value(r.2).unwrap_or_default(),
        top: serde_json::from_value(r.3).unwrap_or_default(),
        rising: serde_json::from_value(r.4).unwrap_or_default(),
        checked_at: ssr::humanise_age(r.5),
    }))
}

/// Asks Google Trends how this search's keyword does on YouTube.
///
/// Two calls, about $0.02: the YouTube property gives the weekly index and
/// the related queries, the web property gives the same weeks on Google so
/// the two shapes can be compared. Both are for the seed alone: measured
/// before building this, long-tail phrases are flat zero on YouTube Trends,
/// so asking about them would spend money to learn nothing.
#[server(YoutubeCheckRun, "/api")]
pub async fn youtube_check(search_id: String) -> Result<YoutubeCheck, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&search_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::writer()?;
    ssr::own_search(&st.pool, uid).await?;
    let head: Option<(String, String, String)> =
        sqlx::query_as("select keyword, language, country from searches where id = $1")
            .bind(uid)
            .fetch_optional(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
    let Some((keyword, language, country)) = head else {
        return Err(ServerFnError::new("search not found"));
    };
    let Some(provider) =
        crate::providers::dataforseo_from_env().map_err(|e| ServerFnError::new(e.to_string()))?
    else {
        return Err(ServerFnError::new(
            "the YouTube check needs DataForSEO credentials",
        ));
    };
    let kw = vec![keyword.clone()];
    let (yt, web) = tokio::join!(
        provider.trends(&kw, &language, &country, "youtube"),
        provider.trends(&kw, &language, &country, "web"),
    );
    let yt = yt.map_err(|e| ServerFnError::new(e.to_string()))?;
    let web = web.map_err(|e| ServerFnError::new(e.to_string()))?;
    let weekly = yt
        .series
        .into_iter()
        .next()
        .map(|s| s.1)
        .unwrap_or_default();
    let weekly_web = web
        .series
        .into_iter()
        .next()
        .map(|s| s.1)
        .unwrap_or_default();

    sqlx::query(
        "insert into youtube_checks (search_id, weekly, weekly_web, top, rising)
         values ($1, $2, $3, $4, $5)
         on conflict (search_id) do update
            set weekly = excluded.weekly, weekly_web = excluded.weekly_web,
                top = excluded.top, rising = excluded.rising, checked_at = now()",
    )
    .bind(uid)
    .bind(serde_json::to_value(&weekly).unwrap_or_default())
    .bind(serde_json::to_value(&weekly_web).unwrap_or_default())
    .bind(serde_json::to_value(&yt.top).unwrap_or_default())
    .bind(serde_json::to_value(&yt.rising).unwrap_or_default())
    .execute(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(YoutubeCheck {
        keyword,
        weekly,
        weekly_web,
        top: yt.top,
        rising: yt.rising,
        checked_at: "just now".into(),
    })
}

/// Several topics on YouTube against each other, optionally in real numbers.
///
/// Topics arrive newline-separated, at most five (a Trends limit). With an
/// anchor (a topic plus its known monthly YouTube searches) every other
/// topic's index scales to an estimate; without one the result is a ranking.
/// The estimate is honest to the extent the anchor is: Trends is relative,
/// so one wrong absolute makes every number wrong by the same factor.
#[server(YoutubeCompareRun, "/api")]
pub async fn youtube_compare(
    topics: String,
    market: String,
    anchor: Option<String>,
    anchor_volume: Option<i64>,
) -> Result<YoutubeCompare, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::writer()?;
    let m = crate::domain::market(&market)
        .ok_or_else(|| ServerFnError::new(format!("unsupported market: {market}")))?;
    let mut list: Vec<String> = topics
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    list.dedup();
    let anchor = anchor
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty());
    if let Some(a) = &anchor {
        if !list.iter().any(|t| t.eq_ignore_ascii_case(a)) {
            list.push(a.clone());
        }
    }
    if list.len() < 2 {
        return Err(ServerFnError::new("give at least two topics to compare"));
    }
    if list.len() > 5 {
        return Err(ServerFnError::new(
            "Google Trends compares at most five topics at a time",
        ));
    }
    let Some(provider) =
        crate::providers::dataforseo_from_env().map_err(|e| ServerFnError::new(e.to_string()))?
    else {
        return Err(ServerFnError::new(
            "the YouTube comparison needs DataForSEO credentials",
        ));
    };
    // Google volume comes along because it is the one real count available
    // for these topics. Its failure is not the comparison's failure: a batch
    // with a restricted term (Google Ads policy) returns nothing, and the
    // Trends ranking is still worth showing.
    let (yt, web, gv) = tokio::join!(
        provider.trends(&list, m.language, m.country, "youtube"),
        provider.trends(&list, m.language, m.country, "web"),
        provider.google_volume(&list, m.language, m.country),
    );
    let yt = yt.map_err(|e| ServerFnError::new(e.to_string()))?;
    let web = web.map_err(|e| ServerFnError::new(e.to_string()))?;
    let gv = gv.unwrap_or_default();

    let mean = |pts: &[crate::domain::TrendPoint]| -> f64 {
        if pts.is_empty() {
            0.0
        } else {
            pts.iter().map(|p| p.v as f64).sum::<f64>() / pts.len() as f64
        }
    };
    let mut rows: Vec<crate::domain::YoutubeCompareRow> = yt
        .series
        .iter()
        .enumerate()
        .map(|(i, (k, pts))| crate::domain::YoutubeCompareRow {
            keyword: k.clone(),
            youtube: (mean(pts) * 10.0).round() / 10.0,
            web: web
                .series
                .get(i)
                .map(|(_, p)| (mean(p) * 10.0).round() / 10.0)
                .unwrap_or(0.0),
            google_volume: gv.get(&k.to_lowercase()).copied(),
            estimate: None,
        })
        .collect();

    // Scale to the anchor when there is one and it has a signal. An anchor
    // with a zero index cannot scale anything; say nothing rather than divide
    // by it.
    let anchor_volume = anchor_volume.filter(|v| *v > 0);
    if let (Some(a), Some(vol)) = (&anchor, anchor_volume) {
        let base = rows
            .iter()
            .find(|r| r.keyword.eq_ignore_ascii_case(a))
            .map(|r| r.youtube)
            .unwrap_or(0.0);
        if base > 0.0 {
            for r in rows.iter_mut() {
                r.estimate = Some((r.youtube / base * vol as f64).round() as i64);
            }
        }
    }
    rows.sort_by(|a, b| {
        b.youtube
            .partial_cmp(&a.youtube)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let id: uuid::Uuid = sqlx::query_scalar(
        "insert into youtube_compares (language, country, rows, anchor, anchor_volume, project_id)
         values ($1, $2, $3, $4, $5, $6) returning id",
    )
    .bind(m.language)
    .bind(m.country)
    .bind(serde_json::to_value(&rows).unwrap_or_default())
    .bind(&anchor)
    .bind(anchor_volume.map(|v| v as i32))
    .bind(project)
    .fetch_one(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    Ok(YoutubeCompare {
        id: id.to_string(),
        language: m.language.into(),
        country: m.country.into(),
        rows,
        anchor,
        anchor_volume,
        created_at: "just now".into(),
    })
}

/// Past YouTube comparisons, newest first.
#[server(ListYoutubeCompares, "/api")]
pub async fn list_youtube_compares() -> Result<Vec<YoutubeCompare>, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::project()?;
    type Row = (
        uuid::Uuid,
        String,
        String,
        serde_json::Value,
        Option<String>,
        Option<i32>,
        chrono::DateTime<chrono::Utc>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "select id, language, country, rows, anchor, anchor_volume, created_at
           from youtube_compares where project_id = $1 order by created_at desc limit 20",
    )
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|r| YoutubeCompare {
            id: r.0.to_string(),
            language: r.1,
            country: r.2,
            rows: serde_json::from_value(r.3).unwrap_or_default(),
            anchor: r.4,
            anchor_volume: r.5.map(i64::from),
            created_at: ssr::humanise_age(r.6),
        })
        .collect())
}

/// Past gap comparisons, newest first.
#[server(ListGapRuns, "/api")]
pub async fn list_gap_runs() -> Result<Vec<GapRun>, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::project()?;
    type Row = (
        uuid::Uuid,
        String,
        String,
        String,
        String,
        serde_json::Value,
        i32,
        chrono::DateTime<chrono::Utc>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "select id, competitor, mine, language, country, phrases, total, created_at
           from gap_runs where project_id = $1 order by created_at desc limit 20",
    )
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|r| GapRun {
            id: r.0.to_string(),
            competitor: r.1,
            mine: r.2,
            language: r.3,
            country: r.4,
            phrases: serde_json::from_value(r.5).unwrap_or_default(),
            total: r.6,
            created_at: ssr::humanise_age(r.7),
        })
        .collect())
}

#[server(RecentSearches, "/api")]
pub async fn recent_searches() -> Result<Vec<SearchSummary>, ServerFnError> {
    use ssr::{summary, SearchRow};
    let st = ssr::state()?;
    let project = ssr::project()?;
    // One row per keyword+source+locale, newest first. Running the same search
    // seven times is normal (that is how the comparison view gets something to
    // compare) but a list of seven identical rows is useless: what a reader
    // wants is the current state of each thing they have researched.
    let rows: Vec<SearchRow> = sqlx::query_as(
        "select distinct on (lower(keyword), source, language, country)
                id, keyword, language, country, status, error, suggestion_count, created_at,
                provider, source
           from searches where project_id = $1
          order by lower(keyword), source, language, country, created_at desc",
    )
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    // `distinct on` dictates its own ordering, so sort for display here.
    let mut out: Vec<crate::domain::SearchSummary> = rows.into_iter().map(summary).collect();
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out.truncate(15);
    Ok(out)
}

pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <AutoReload options=options.clone() />
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    provide_context(RwSignal::new(None::<SidebarResults>));
    provide_context(SidebarDisclosure(RwSignal::new(false)));

    view! {
        <Stylesheet id="leptos" href="/pkg/atp.css"/>
        <Title text="Answer the Crab - keyword question explorer"/>
        <Router>
            <Shell>
                <Routes fallback=|| view! { <p class="empty">"Page not found."</p> }.into_view()>
                    <Route path=StaticSegment("") view=HomePage/>
                    <Route path=(StaticSegment("search"), ParamSegment("id")) view=SearchPage/>
                    <Route path=StaticSegment("briefs") view=BriefsPage/>
                    <Route path=StaticSegment("gap") view=GapPage/>
                    <Route path=StaticSegment("youtube") view=YoutubePage/>
                    <Route path=StaticSegment("pages") view=PagesPage/>
                    <Route path=StaticSegment("radar") view=crate::radar::RadarPage/>
                    <Route path=(StaticSegment("brief"), ParamSegment("id")) view=BriefPage/>
                    <Route path=StaticSegment("settings") view=SettingsPage/>
                    <Route path=StaticSegment("projects") view=ProjectsPage/>
                    <Route path=StaticSegment("sign-in") view=SignInPage/>
                    <Route path=StaticSegment("welcome") view=LandingPage/>
                </Routes>
            </Shell>
        </Router>
    }
}

/// Public pages (landing, sign-in) are full-bleed; the workspace keeps the
/// sidebar layout.
#[component]
fn Shell(children: Children) -> impl IntoView {
    let location = use_location();
    let public = move || matches!(location.pathname.get().as_str(), "/welcome" | "/sign-in" | "/projects");
    let content = children();
    view! {
        <div class="app-layout" class:is-public=public>
            {move || (!public()).then(|| view! { <AppSidebar/> })}
            <main class="app-main" id="main-content" tabindex="-1">{content}</main>
        </div>
    }
}

/// Where to send someone who wants in: Clerk's sign-in when it is on,
/// straight into the workspace when auth is off.
fn enter_href(clerk: bool) -> &'static str {
    if clerk { "/sign-in" } else { "/projects" }
}

/// Public product page with the way in.
#[component]
fn LandingPage() -> impl IntoView {
    let info = Resource::new(|| (), |_| auth_info());
    let cta = move |label: &'static str, class: &'static str| {
        view! {
            <Suspense fallback=move || view! { <a class=class href="/sign-in">{label}</a> }>
                {move || {
                    let clerk = info.get().and_then(|r| r.ok()).is_some_and(|i| i.clerk);
                    view! { <a class=class href=enter_href(clerk)>{label}</a> }
                }}
            </Suspense>
        }
    };
    view! {
        <div class="landing">
            <header class="landing-nav">
                <a class="landing-brand" href="/welcome"><span aria-hidden="true">"🦀"</span>" answer the crab"</a>
                <nav>
                    <a href="#how">"How it works"</a>
                    <a href="#api">"API"</a>
                    {cta("Sign in", "landing-link")}
                </nav>
            </header>

            <section class="landing-hero">
                <p class="landing-eyebrow">"Keyword questions · AI answers · content briefs"</p>
                <h1>"See every question people ask. Then write the page AI quotes."</h1>
                <p class="landing-sub">
                    "Type a topic. Get the questions, comparisons and long-tail phrases from Google, \
                     YouTube, Bing and Perplexity, with search and AI volume. Turn the best ones into \
                     briefs built from what already ranks and what Google's AI already says."
                </p>
                <div class="landing-actions">
                    {cta("Get started", "landing-cta")}
                    <a class="landing-secondary" href="#how">"See how it works"</a>
                </div>
                <div class="landing-wheel" aria-hidden="true">
                    <span style="--a:0deg">"jak"</span><span style="--a:45deg">"czy"</span>
                    <span style="--a:90deg">"dlaczego"</span><span style="--a:135deg">"ile"</span>
                    <span style="--a:180deg">"vs"</span><span style="--a:225deg">"dla"</span>
                    <span style="--a:270deg">"gdzie"</span><span style="--a:315deg">"kiedy"</span>
                    <b>"pompa ciepła"</b>
                </div>
            </section>

            <section class="landing-steps" id="how">
                <article>
                    <span class="landing-num">"1"</span>
                    <h3>"Research"</h3>
                    <p>"Questions, prepositions, comparisons and A–Z, with Google and AI search volume. Light mode for a quick, cheap pass."</p>
                </article>
                <article>
                    <span class="landing-num">"2"</span>
                    <h3>"Brief"</h3>
                    <p>"People Also Ask sorted by demand, the AI overview and who it cites, what ranking pages cover. Kept in your market's language."</p>
                </article>
                <article>
                    <span class="landing-num">"3"</span>
                    <h3>"Write and track"</h3>
                    <p>"Drafts and FAQ from the brief, then watch whether your site is cited or named in AI answers over time."</p>
                </article>
            </section>

            <section class="landing-api" id="api">
                <div>
                    <h2>"Use it from your own app"</h2>
                    <p>"Every project gets API tokens. Start a search, poll for the result, build your own UI on top."</p>
                </div>
                <pre><code>"curl -X POST /v1/searches \\\n  -H 'Authorization: Bearer atp_…' \\\n  -d '{\"keyword\":\"pompa ciepła\",\"market\":\"pl-pl\"}'"</code></pre>
            </section>

            <footer class="landing-foot">
                {cta("Sign in", "landing-link")}
                <a class="landing-link" href="/v1/openapi.yaml">"API reference"</a>
            </footer>
        </div>
    }
}

#[derive(Clone)]
struct SidebarResults {
    tabs: Vec<(String, usize)>,
    active: RwSignal<usize>,
}

#[derive(Clone, Copy)]
struct SidebarDisclosure(RwSignal<bool>);

fn close_sidebar(open: RwSignal<bool>, restore_focus: bool) {
    let was_open = open.get_untracked();
    open.set(false);
    #[cfg(feature = "hydrate")]
    if restore_focus && was_open {
        use wasm_bindgen::JsCast;
        if let Some(button) = document()
            .get_element_by_id("sidebar-menu-toggle")
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = button.focus();
        }
    }
    #[cfg(not(feature = "hydrate"))]
    let _ = (restore_focus, was_open);
}

#[component]
fn AppSidebar() -> impl IntoView {
    let location = use_location();
    let results = expect_context::<RwSignal<Option<SidebarResults>>>();
    let SidebarDisclosure(open) = expect_context::<SidebarDisclosure>();
    Effect::new(move |_| {
        let _ = location.pathname.get();
        open.set(false);
    });
    #[cfg(feature = "hydrate")]
    {
        // WebKit does not always focus a clicked button. Listen on the window
        // so Escape also closes a pointer-opened disclosure with body focus.
        let handle = window_event_listener(leptos::ev::keydown, move |ev| {
            if ev.key() == "Escape" && open.get_untracked() {
                ev.prevent_default();
                close_sidebar(open, true);
            }
        });
        on_cleanup(move || handle.remove());
    }
    let links = [
        (
            "/",
            "Research",
            "M10 3a7 7 0 1 0 0 14 7 7 0 0 0 0-14M15 15l6 6",
        ),
        (
            "/briefs",
            "Content briefs",
            "M6 3h9l4 4v14H6zM14 3v5h5M9 12h7M9 16h5",
        ),
        ("/gap", "Keyword gap", "M4 5h6v14H4zM14 9h6v10h-6z"),
        ("/youtube", "YouTube", "M4 5h16v14H4zM10 9l5 3-5 3z"),
        ("/pages", "Pages", "M3 4h18v16H3zM3 9h18M8 9v11"),
        (
            "/radar",
            "Radar",
            "M12 3a9 9 0 1 0 9 9M12 7a5 5 0 1 0 5 5M12 12l8-8",
        ),
    ];
    view! {
        <a class="skip-link" href="#main-content">"Skip to content"</a>
        <aside class="app-sidebar" aria-label="Workspace sidebar"
            on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                if ev.key() == "Escape" && open.get() {
                    ev.prevent_default();
                    close_sidebar(open, true);
                }
            }>
            <div class="sidebar-brand-row">
                <a class="sidebar-brand" href="/" on:click=move |_| close_sidebar(open, true)>
                    <span aria-hidden="true">"🦀"</span><span>"answer the crab"</span>
                </a>
                <button id="sidebar-menu-toggle" class="sidebar-menu-toggle" type="button"
                    aria-controls="sidebar-navigation" aria-expanded=move || open.get().to_string()
                    on:click=move |_| open.update(|value| *value = !*value)>
                    {move || if open.get() { "Close" } else { "Menu" }}
                </button>
            </div>
            <div id="sidebar-navigation" class="sidebar-navigation" class:is-open=move || open.get()>
                <div class="sidebar-project">
                    <div class="sidebar-project-head">
                        <p class="sidebar-label">"Project"</p>
                        <a class="sidebar-project-all" href="/projects">"All projects"</a>
                    </div>
                    <ProjectSwitcher/>
                </div>
                <nav class="site-nav sidebar-global-nav" aria-label="Workspace">
                    <p class="sidebar-label">"Workspace"</p>
                    {links.into_iter().map(|(href, label, path)| view! {
                        <a href=href aria-current=move || {
                            let pathname = location.pathname.get();
                            let active = match href {
                                "/" => pathname == "/" || pathname.starts_with("/search/"),
                                "/briefs" => pathname == "/briefs" || pathname.starts_with("/brief/"),
                                _ => pathname == href || pathname.starts_with(&format!("{href}/")),
                            };
                            active.then_some("page")
                        } on:click=move |_| close_sidebar(open, true)>
                            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none"
                                stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"
                                aria-hidden="true" focusable="false"><path d=path/></svg>
                            <span>{label}</span>
                        </a>
                    }).collect_view()}
                </nav>
                {move || results.get().map(|navigation| view! { <ResultNavigation navigation/> })}
                <div class="sidebar-site">
                    <MySite/>
                </div>
                <nav class="site-nav sidebar-global-nav sidebar-bottom-nav" aria-label="Settings">
                    <a class="sidebar-settings-link" aria-current=move || (location.pathname.get() == "/settings").then_some("page") href="/settings">
                        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                            <circle cx="12" cy="12" r="3"/>
                            <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h0a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51h0a1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v0a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>
                        </svg>
                        <span>"Settings"</span>
                    </a>
                </nav>
            </div>
        </aside>
    }
}

#[component]
fn ResultNavigation(navigation: SidebarResults) -> impl IntoView {
    let SidebarDisclosure(open) = expect_context::<SidebarDisclosure>();
    let active_tab = navigation.active;
    let tab_count = navigation.tabs.len();
    #[cfg(feature = "hydrate")]
    let tab_ids = StoredValue::new(
        navigation
            .tabs
            .iter()
            .map(|(label, _)| format!("tab-{}", label.to_lowercase()))
            .collect::<Vec<_>>(),
    );
    view! {
        <nav class="cat-nav" aria-label="Result navigation">
            <p class="sidebar-label">"This research"</p>
            <div class="category-tabs" role="tablist" aria-label="Wheel categories" aria-orientation="vertical">
                {navigation.tabs.into_iter().enumerate().map(|(index, (label, n))| {
                    let panel_id = format!("cat-{}", label.to_lowercase());
                    let tab_id = format!("tab-{}", label.to_lowercase());
                    view! {
                        <button type="button" role="tab" id=tab_id aria-controls=panel_id
                            aria-selected=move || (active_tab.get() == index).to_string()
                            tabindex=move || if active_tab.get() == index { "0" } else { "-1" }
                            on:click=move |_| {
                                active_tab.set(index);
                                close_sidebar(open, true);
                                #[cfg(feature = "hydrate")]
                                request_animation_frame(move || {
                                    // The sidebar stays visible while the wheel can be far below
                                    // the result summary. Reveal the selected panel after rendering.
                                    if let Ok(Some(panel)) = document().query_selector(".wheel[role='tabpanel']:not([hidden])") {
                                        panel.scroll_into_view();
                                    }
                                });
                            }
                            on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                                let next = match ev.key().as_str() {
                                    "ArrowDown" | "ArrowRight" => (index + 1) % tab_count,
                                    "ArrowUp" | "ArrowLeft" => (index + tab_count - 1) % tab_count,
                                    "Home" => 0,
                                    "End" => tab_count - 1,
                                    _ => return,
                                };
                                ev.prevent_default();
                                active_tab.set(next);
                                #[cfg(feature = "hydrate")]
                                {
                                    use wasm_bindgen::JsCast;
                                    if let Some(button) = document().get_element_by_id(&tab_ids.with_value(|ids| ids[next].clone()))
                                        .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) {
                                        let _ = button.focus();
                                    }
                                }
                            }>
                            <span>{label}</span><span class="count">{format!("{n}")}</span>
                        </button>
                    }
                }).collect_view()}
            </div>
            <div class="sidebar-section-links">
                <a href="#start" on:click=move |_| close_sidebar(open, true)>"Where to start"</a>
                <a href="#topics" on:click=move |_| close_sidebar(open, true)>"Topics"</a>
                <a href="#intent" title="Intent, competition, trend and CPC per phrase"
                    on:click=move |_| close_sidebar(open, true)>"Phrases & trends"</a>
                <a href="#engines" on:click=move |_| close_sidebar(open, true)>"Engines"</a>
                <a href="#youtube" on:click=move |_| close_sidebar(open, true)>"YouTube"</a>
                <a href="#ai-answers" on:click=move |_| close_sidebar(open, true)>"AI answers"</a>
            </div>
        </nav>
    }
}

#[component]
fn HomePage() -> impl IntoView {
    let submit = ServerAction::<CreateSearch>::new();
    // A shared tick so an update started from any row refreshes the whole list:
    // the refreshed run is a new row, and the old one should stop being shown.
    let refreshed = RwSignal::new(0u32);
    let recent = Resource::new(
        move || (submit.version().get(), refreshed.get()),
        |_| recent_searches(),
    );

    // While anything is running, poll: harvesting takes seconds, and a list that
    // needs a manual reload to show the result looks broken.
    #[cfg(feature = "hydrate")]
    {
        use leptos::leptos_dom::helpers::set_interval_with_handle;
        use std::time::Duration;
        if let Ok(handle) = set_interval_with_handle(
            move || {
                let busy = matches!(recent.get_untracked(), Some(Ok(ref l))
                    if l.iter().any(|s| s.status == "pending" || s.status == "running"));
                if busy {
                    refreshed.update(|t| *t += 1);
                }
            },
            Duration::from_millis(2500),
        ) {
            on_cleanup(move || handle.clear());
        }
    }

    view! {
        <section class="hero">
            <h1>"Find every question people ask"</h1>
            <p class="sub">"Type a keyword. We harvest autocomplete data and organise it into questions, prepositions, comparisons and alphabeticals."</p>
            <ActionForm action=submit>
                <div class="search-box">
                    <input type="text" name="keyword" placeholder="e.g. cold brew coffee" required autofocus/>
                    <LightToggle/>
                    <select name="source" aria-label="Source">
                        {Source::all().iter().map(|s| view! {
                            <option value=s.as_str()>{s.label()}</option>
                        }).collect_view()}
                    </select>
                    <select name="market" aria-label="Market">
                        {MARKETS.iter().map(|m| view! {
                            <option value=format!("{}-{}", m.language, m.country)>{m.label}</option>
                        }).collect_view()}
                    </select>
                    <button type="submit" disabled=move || submit.pending().get()>
                        {move || if submit.pending().get() { "Searching..." } else { "Search" }}
                    </button>
                </div>
            </ActionForm>
            <p class="hint">
                "Perplexity is read from its search box in a browser, about a minute a search: \
                 what people ask an assistant, in their own words. It has no volume; Google's is \
                 attached where the phrase exists there."
            </p>
            {move || submit.value().get().and_then(|r| r.err()).map(|e| view! {
                <p class="error">{e.to_string()}</p>
            })}
        </section>

        <Watches/>

        <section class="recent">
            <h2>"Recent searches"</h2>
            <Suspense fallback=move || view! { <p class="empty">"Loading..."</p> }>
                {move || recent.get().map(|res| match res {
                    Err(e) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                    Ok(list) if list.is_empty() =>
                        view! { <p class="empty">"Nothing yet. Run your first search."</p> }.into_any(),
                    Ok(list) => view! {
                        <ul class="recent-list saved">
                            {list.into_iter().map(|s| {
                                let done = s.status == "done";
                                let id = s.id.clone();
                                view! {
                                    <li>
                                        <A href=format!("/search/{}", s.id)>
                                            <span class="kw">{s.keyword.clone()}</span>
                                            <span class="locale">
                                                {format!("{} / {}",
                                                         s.country.to_uppercase(),
                                                         s.language.to_uppercase())}
                                            </span>
                                            <span class="source-badge">
                                                {Source::parse(&s.source).label()}
                                            </span>
                                            {(!done).then(|| view! {
                                                <span class=format!("badge badge-{}", s.status)>
                                                    {s.status.clone()}
                                                </span>
                                            })}
                                            <span class="count">
                                                {format!("{} results", s.suggestion_count)}
                                            </span>
                                            // How stale the data is. Autosuggest
                                            // drifts, so a result from two months
                                            // ago is a different answer to the
                                            // same question.
                                            <span class="age">{s.age.clone()}</span>
                                        </A>
                                        {done.then(|| view! { <UpdateButton id=id.clone() refreshed/> })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                })}
            </Suspense>
        </section>
    }
}

#[component]
fn SearchPage() -> impl IntoView {
    let params = use_params_map();
    let id = move || params.read().get("id").unwrap_or_default();

    // Poll while the job is pending so the page fills in when the worker finishes.
    let tick = RwSignal::new(0u32);
    let data = Resource::new(move || (id(), tick.get()), |(id, _)| get_search(id));

    // Tracks whether the job is still running. Reading the resource directly in
    // a Memo would happen outside <Suspense/>, which breaks SSR rendering, so an
    // Effect mirrors the status into a plain signal instead.
    let still_working = RwSignal::new(true);
    Effect::new(move |_| {
        if let Some(Ok(r)) = data.get() {
            still_working.set(r.search.status != "done" && r.search.status != "failed");
        }
    });

    #[cfg(feature = "hydrate")]
    {
        use leptos::leptos_dom::helpers::set_interval_with_handle;
        use std::time::Duration;
        if let Ok(handle) = set_interval_with_handle(
            move || {
                if still_working.get_untracked() {
                    tick.update(|t| *t += 1);
                }
            },
            Duration::from_millis(2000),
        ) {
            on_cleanup(move || handle.clear());
        }
    }

    view! {
        <Suspense fallback=move || view! {
            <div class="chart-loading search-loading" role="status" aria-live="polite">
                <span class="spinner" aria-hidden="true"></span>
                "Loading results and charts…"
            </div>
        }>
            {move || data.get().map(|res| match res {
                Err(e) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                Ok(result) => view! { <ResultView result/> }.into_any(),
            })}
        </Suspense>
    }
}

#[component]
fn ResultView(result: SearchResult) -> impl IntoView {
    let s = result.search.clone();
    let running = s.status == "pending" || s.status == "running";
    let csv_href = format!("/export/{}.csv", s.id);

    // Client-side filter. A finished search can hold 500+ phrases, which is far
    // too many to scan by eye, so narrowing them is the difference between a
    // demo and something usable.
    let filter = RwSignal::new(String::new());
    let all = StoredValue::new(result.suggestions.clone());
    let filtered = Memo::new(move |_| {
        let q = filter.get().trim().to_lowercase();
        all.with_value(|items| {
            if q.is_empty() {
                items.clone()
            } else {
                items
                    .iter()
                    .filter(|s| s.text.to_lowercase().contains(&q))
                    .cloned()
                    .collect::<Vec<_>>()
            }
        })
    });
    let total = result.suggestions.len();

    view! {
        // Laid out like an invoice header: a way back, the keyword with its
        // status beside it, one quiet line of facts under it, and the actions
        // on the right of the title row.
        <section class="result-head">
            <a class="back-link" href="/">"← Back to research"</a>
            <div class="head-row">
                <div class="head-title">
                    <div class="title-row">
                        <h1>{s.keyword.clone()}</h1>
                        <span class=format!("badge badge-{}", s.status)>{s.status.clone()}</span>
                    </div>
                    <p class="meta">
                        <span>{format!("{} suggestions", s.suggestion_count)}</span>
                        <span>{format!("{} / {}", s.language.to_uppercase(), s.country.to_uppercase())}</span>
                        <span class="source-badge" title="search engine">
                            {Source::parse(&s.source).label()}
                        </span>
                        <span class="provider" title="data source">{s.provider.clone()}</span>
                    </p>
                </div>
                <div class="head-actions">
                    <a class="csv" href=csv_href download>"Export CSV"</a>
                    <RerunButton id=s.id.clone()/>
                    <WatchToggle id=s.id.clone()/>
                </div>
            </div>
            {s.error.clone().map(|e| view! { <p class="error">{e}</p> })}
            {running.then(|| view! {
                <p class="working">
                    {if s.source == "perplexity" {
                        "Typing into Perplexity's search box, about a minute. This page refreshes itself..."
                    } else {
                        "Working on it, this page refreshes automatically..."
                    }}
                </p>
            })}
        </section>

        <LightPanel id=s.id.clone() running/>

        <ChangesSince id=s.id.clone()/>

        {(s.source != "bing").then(|| view! {
            <BingStrip items=result.suggestions.clone() country=s.country.clone()/>
        })}

        {(total > 0).then(|| view! {
            <div class="filter-bar">
                <input
                    type="search"
                    placeholder="Filter suggestions"
                    aria-label="Filter suggestions"
                    on:input=move |ev| filter.set(event_target_value(&ev))
                    prop:value=move || filter.get()
                />
                <span class="filter-count">
                    {move || {
                        let n = filtered.get().len();
                        if n == total { format!("{total} suggestions") }
                        else { format!("{n} of {total} suggestions") }
                    }}
                </span>
            </div>
        })}

        // Where to start is one card: the ticked topics end in what they add
        // up to and the one orange action on them. The AI reading sits beside
        // it as plain prose. With too few phrases to rank, the action stands
        // on its own so ticks in the wheels below can still be briefed.
        <div class="start-grid">
            <div class="start-main">
                {
                    let seed = s.keyword.clone();
                    let market = format!("{}-{}", s.language, s.country);
                    let id = s.id.clone();
                    move || {
                        let list = filtered.get();
                        if list.len() > 10 {
                            view! {
                                <Priorities seed=seed.clone() items=list market=market.clone() search_id=id.clone()/>
                            }.into_any()
                        } else {
                            view! { <BriefBar id=id.clone() market=market.clone()/> }.into_any()
                        }
                    }
                }
            </div>
            <aside class="start-side">
                <div class="side-block">
                    <h3 class="side-label">"AI reading"</h3>
                    <Summarise kind="priorities" search_id=s.id.clone()/>
                </div>
            </aside>
        </div>

        {move || {
            let groups = group(&filtered.get());
            if groups.is_empty() {
                let msg = if running {
                    "Working on it..."
                } else if total > 0 {
                    "No suggestions match that filter."
                } else {
                    // A finished search with no results means the search engine
                    // has nothing for this keyword, which is an answer, not a fault.
                    "The search engine has no suggestions for this keyword. Try a broader one."
                };
                view! { <p class="empty">{msg}</p> }.into_any()
            } else {
                // Keep every panel mounted so selection and expansion survive
                // tab changes. The first available group is deterministic on SSR.
                let active_tab = RwSignal::new(0usize);
                let tabs: Vec<(String, usize)> = groups
                    .iter()
                    .map(|(cat, gs)| (cat.label().to_string(), gs.iter().map(|(_, v)| v.len()).sum()))
                    .collect();
                let navigation = SidebarResults { tabs, active: active_tab };
                let sidebar = expect_context::<RwSignal<Option<SidebarResults>>>();
                // Effects run only after hydration. SSR and the first client render
                // both retain the inline navigation, then hand off to the sidebar.
                // Only the controller moves: wheel panels and checkbox state stay put.
                let registered = RwSignal::new(false);
                let sidebar_navigation = navigation.clone();
                Effect::new(move |_| {
                    sidebar.set(Some(sidebar_navigation.clone()));
                    registered.set(true);
                });
                on_cleanup(move || { sidebar.try_set(None); });
                view! {
                    {move || (!registered.get()).then(|| view! {
                        <div class="result-inline-nav"><ResultNavigation navigation=navigation.clone()/></div>
                    })}
                    <div class="wheels">
                        {groups.into_iter().enumerate().map(|(index, (cat, gs))| view! {
                            <CategoryBlock cat gs active_tab index/>
                        }).collect_view()}
                    </div>
                }.into_any()
            }
        }}

        // Analysis below the wheels, not above. The wheels are what this page
        // is for; when topics and the intent table sat first, the first wheel
        // landed 2244px down and read as missing.
        {
            let seed = s.keyword.clone();
            move || {
                let list = filtered.get();
                (list.len() > 10).then(|| view! { <Clusters seed=seed.clone() items=list/> })
            }
        }
        {
            let language = s.language.clone();
            let country = s.country.clone();
            let source = s.source.clone();
            let id_for_intent = s.id.clone();
            move || {
                let list = filtered.get();
                (!list.is_empty()).then(|| view! {
                    <IntentBreakdown items=list language=language.clone() country=country.clone()
                                     source=source.clone() search_id=id_for_intent.clone()/>
                })
            }
        }
        <SourceOverlapView id=s.id.clone()/>
        <AnswerEngine id=s.id.clone()/>
        {
            // Seed first, then the biggest topics by volume, so one click
            // covers what a video strategy would actually consider.
            let seed = s.keyword.clone();
            let clusters = crate::aeo::cluster(&seed, &result.suggestions);
            let mut phrases = vec![seed.clone()];
            phrases.extend(
                clusters.iter()
                    .filter(|c| c.len() > 1 && !c.label.eq_ignore_ascii_case(&seed))
                    .take(9)
                    .map(|c| c.label.clone()),
            );
            view! { <YoutubeSection id=s.id.clone() keyword=seed phrases=phrases/> }
        }
    }
}

/// Phrases grouped into the topics they belong to.
///
/// Each cluster carries a `pick` checkbox with its label as the value, so it
/// feeds the same brief form as an individual phrase does. Picking a cluster
/// asks for one brief on the topic, which is what a writer wants; the member
/// phrases are the long tail that brief will cover.
#[component]
fn Clusters(seed: String, items: Vec<Suggestion>) -> impl IntoView {
    let all = crate::aeo::cluster(&seed, &items);
    let total = items.len();
    // Singletons are phrases, not topics; they stay in the lists below.
    let clusters: Vec<crate::aeo::Cluster> = all.into_iter().filter(|c| c.len() > 1).collect();
    let in_clusters: usize = clusters.iter().map(|c| c.len()).sum();
    let n = clusters.len();
    let has_volume = clusters.iter().any(|c| c.volume > 0);
    let open = RwSignal::new(None::<String>);
    let show_all = RwSignal::new(false);
    const PREVIEW: usize = 12;

    view! {
        <section class="clusters" id="topics">
            <h2>
                "Topics" <span class="count">{format!("{n}")}</span>
            </h2>
            <p class="hint">
                {format!(
                    "{in_clusters} of {total} phrases fall into {n} topics; the rest are one-offs. \
                     Tick a topic to brief it as a whole."
                )}
            </p>
            <div class="cluster-grid">
                {clusters.into_iter().enumerate().map(|(i, c)| {
                    let stem = c.stem.clone();
                    let stem_for_toggle = stem.clone();
                    let stem_for_open = stem.clone();
                    let label = c.label.clone();
                    let size = c.len();
                    let vol = c.volume;
                    let cpc = c.cpc;
                    let bing = c.bing_volume;
                    let phrases = c.phrases.clone();
                    view! {
                        <div class="cluster" class:hidden-item=move || { i >= PREVIEW && !show_all.get() }>
                            <label class="cluster-head">
                                <input type="checkbox" class="pick" value=label.clone()
                                       aria-label="pick this topic for a content brief"/>
                                <span class="cluster-label">{label.clone()}</span>
                            </label>
                            <div class="cluster-meta">
                                <span class="count">{format!("{size} phrases")}</span>
                                {has_volume.then(|| view! {
                                    <span class="vol" title="summed monthly searches on Google">
                                        {format_volume(vol)}
                                    </span>
                                })}
                                // Not when it is the same number: on a Bing run the
                                // volume already is Bing's.
                                {bing.filter(|b| *b > 0 && *b != vol).map(|b| view! {
                                    <span class="vol bing" title="summed monthly searches on Bing">
                                        {format!("{} Bing", format_volume(b))}
                                    </span>
                                })}
                                {cpc.map(|c| view! { <span class="cpc">{format!("${c:.2}")}</span> })}
                                <button class="cluster-toggle"
                                        on:click=move |_| open.update(|o| {
                                            *o = if o.as_deref() == Some(&stem_for_toggle) { None }
                                                 else { Some(stem_for_toggle.clone()) };
                                        })>
                                    {move || if open.get().as_deref() == Some(&stem_for_open) { "hide" } else { "show" }}
                                </button>
                            </div>
                            {
                                let stem_for_list = stem.clone();
                                move || (open.get().as_deref() == Some(&stem_for_list)).then(|| view! {
                                    <ul class="q-list cluster-list">
                                        {phrases.iter().map(|p| {
                                            let v = p.search_volume.map(|v| view! {
                                                <span class="vol">{format_volume(v)}</span>
                                            });
                                            view! { <li>{p.text.clone()} {v}</li> }
                                        }).collect_view()}
                                    </ul>
                                })
                            }
                        </div>
                    }
                }).collect_view()}
            </div>
            {(n > PREVIEW).then(|| view! {
                <button class="expand" on:click=move |_| show_all.update(|s| *s = !*s)>
                    {move || if show_all.get() { "Show fewer topics".to_string() }
                             else { format!("+{} more topics", n - PREVIEW) }}
                </button>
            })}
        </section>
    }
}

/// Twelve months of volume as a tiny inline chart.
///
/// Drawn as an SVG polyline scaled to its own max, so the shape (seasonal
/// peak, steady climb, collapse) is readable at 60x18 pixels regardless of
/// absolute volume. The number next to it carries the scale; the line
/// carries the shape.
#[component]
fn Sparkline(values: Vec<i64>) -> impl IntoView {
    if values.len() < 2 {
        return ().into_any();
    }
    let w = 60.0;
    let h = 18.0;
    let max = values.iter().copied().max().unwrap_or(1).max(1) as f64;
    let n = (values.len() - 1) as f64;
    let points: String = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = i as f64 / n * w;
            let y = h - (*v as f64 / max) * (h - 2.0) - 1.0;
            format!("{x:.1},{y:.1}")
        })
        .collect::<Vec<_>>()
        .join(" ");
    // Colour by direction of the last quarter against the one before it.
    let recent: i64 = values.iter().rev().take(3).sum();
    let before: i64 = values.iter().rev().skip(3).take(3).sum();
    // One neutral ink: the figure beside the line says which way it went,
    // so a column of red and green lines is noise, not information.
    let _ = (recent, before);
    let stroke = "#b4b4b8";
    view! {
        <svg class="spark" viewBox=format!("0 0 {w} {h}") width=w height=h aria-hidden="true">
            <polyline points=points fill="none" stroke=stroke stroke-width="1.5"
                      stroke-linejoin="round" stroke-linecap="round"/>
        </svg>
    }
    .into_any()
}

/// Real demand with few advertisers: worth writing for before someone else does.
///
/// Thresholds are deliberately plain. 100 searches a month is where a phrase
/// stops being noise, and a competition index under 30 means fewer than a
/// third of the possible bidders are there.
fn is_overlooked(s: &Suggestion) -> bool {
    s.search_volume.is_some_and(|v| v >= 100) && s.competition.is_some_and(|c| c < 30)
}

/// Demand that grew by a fifth or more over the year, on a base worth having.
fn is_rising(s: &Suggestion) -> bool {
    s.search_volume.is_some_and(|v| v >= 50) && s.trend_yearly.is_some_and(|t| t >= 20)
}

/// Phrases split by what the searcher wants.
///
/// Shows the median CPC per group rather than a made-up score: it is measured,
/// and it is the evidence that the split means anything. Across our database
/// the medians run $0.39 informational to $2.66 navigational.
#[component]
fn IntentBreakdown(
    items: Vec<Suggestion>,
    language: String,
    country: String,
    source: String,
    search_id: String,
) -> impl IntoView {
    use crate::aeo::Intent;

    // A sortable, filterable table rather than four stacked lists. The lists
    // were honest but unusable: four columns each hundreds of rows long, with
    // no way to ask "the expensive commercial phrases" without reading all of
    // them. Intent is a filter here, not a layout.
    let order = [
        Intent::Informational,
        Intent::Commercial,
        Intent::Transactional,
        Intent::Navigational,
    ];

    let classified: Vec<(Intent, Suggestion)> = items
        .iter()
        .map(|s| (crate::aeo::classify(&s.text), s.clone()))
        .collect();
    let total = classified.len();

    // Counts and median CPC per intent, computed once.
    let stats: Vec<(Intent, usize, Option<f64>)> = order
        .iter()
        .map(|want| {
            let mine: Vec<&(Intent, Suggestion)> =
                classified.iter().filter(|(i, _)| i == want).collect();
            let mut cpcs: Vec<f64> = mine
                .iter()
                .filter_map(|(_, s)| s.cpc)
                .filter(|c| *c > 0.0)
                .collect();
            cpcs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let median = cpcs.get(cpcs.len() / 2).copied();
            (*want, mine.len(), median)
        })
        .filter(|(_, n, _)| *n > 0)
        .collect();

    // None means "everything"; clicking the active chip clears it.
    let active = RwSignal::new(None::<&'static str>);
    let query = RwSignal::new(String::new());
    let sort = RwSignal::new("volume");
    let limit = RwSignal::new(25usize);
    // Wanted but not fought over: real volume and few advertisers. Measured
    // on the database: 1025 such phrases across 12 searches, led by "rozwód
    // a kredyt hipoteczny" at 1900 searches and a competition index of 4.
    let overlooked = RwSignal::new(false);
    let has_competition = classified.iter().any(|(_, s)| s.competition.is_some());
    // Growing demand: up at least a fifth over the year. Trend data arrives
    // with the same call as volume, so it costs nothing to show.
    let rising = RwSignal::new(false);
    let has_trend = classified.iter().any(|(_, s)| s.trend_yearly.is_some());
    // On a Bing run the volume column already is Bing's number; a second
    // identical column would say nothing.
    let is_bing_run = source == "bing";
    let has_bing = !is_bing_run && classified.iter().any(|(_, s)| s.bing_volume.is_some());
    let has_ai = classified.iter().any(|(_, s)| s.ai_volume.is_some());
    let n_asked = classified.iter().filter(|(_, s)| s.is_asked()).count();
    let asked = RwSignal::new(false);
    // Three states: the market has Bing numbers and this run fetched them;
    // the market has them but the run predates the column; the market has
    // none (Bing publishes for six countries). Each gets its own line, since
    // "no Bing column" would otherwise read as the same thing in all three.
    let bing_possible = crate::domain::bing_volume_available(&language, &country);
    let n_rising = classified.iter().filter(|(_, s)| is_rising(s)).count();
    let n_overlooked = classified.iter().filter(|(_, s)| is_overlooked(s)).count();

    let rows = {
        let classified = classified.clone();
        move || {
            let q = query.get().trim().to_lowercase();
            let want = active.get();
            let only_overlooked = overlooked.get();
            let only_rising = rising.get();
            let only_asked = asked.get();
            let mut v: Vec<(Intent, Suggestion)> = classified
                .iter()
                .filter(|(i, s)| {
                    want.is_none_or(|w| i.slug() == w)
                        && (q.is_empty() || s.text.to_lowercase().contains(&q))
                        && (!only_overlooked || is_overlooked(s))
                        && (!only_rising || is_rising(s))
                        && (!only_asked || s.is_asked())
                })
                .cloned()
                .collect();
            match sort.get() {
                "cpc" => v.sort_by(|a, b| {
                    b.1.cpc
                        .unwrap_or(0.0)
                        .partial_cmp(&a.1.cpc.unwrap_or(0.0))
                        .unwrap_or(std::cmp::Ordering::Equal)
                }),
                // Least fought over first, ties by volume so the top of the
                // list is both quiet and wanted.
                "competition" => v.sort_by(|a, b| {
                    a.1.competition
                        .unwrap_or(101)
                        .cmp(&b.1.competition.unwrap_or(101))
                        .then(b.1.search_volume.cmp(&a.1.search_volume))
                }),
                "trend" => v.sort_by(|a, b| {
                    b.1.trend_yearly
                        .unwrap_or(i32::MIN)
                        .cmp(&a.1.trend_yearly.unwrap_or(i32::MIN))
                        .then(b.1.search_volume.cmp(&a.1.search_volume))
                }),
                "alpha" => v.sort_by(|a, b| a.1.text.cmp(&b.1.text)),
                "bing" => v.sort_by(|a, b| {
                    b.1.bing_volume
                        .cmp(&a.1.bing_volume)
                        .then(b.1.search_volume.cmp(&a.1.search_volume))
                }),
                "ai" => v.sort_by(|a, b| {
                    b.1.ai_volume
                        .cmp(&a.1.ai_volume)
                        .then(b.1.search_volume.cmp(&a.1.search_volume))
                }),
                _ => v.sort_by_key(|b| std::cmp::Reverse(b.1.search_volume)),
            }
            v
        }
    };

    // Cloned per use: closures are not Copy, and this count is needed in three
    // separate reactive blocks.
    let matched = {
        let rows = rows.clone();
        move || rows().len()
    };
    let matched_bar = matched.clone();
    let matched_more = matched.clone();

    view! {
        <section class="intent" id="intent">
            <h2>
                "Phrases: intent, competition, trend" <span class="count">{format!("{total}")}</span>
                <Summarise kind="phrases" search_id=search_id.clone()/>
            </h2>
            <p class="hint">
                "Median CPC is shown because advertisers bid for intent: it is the check \
                 that these groups are real and not just word matching. Click a group to \
                 filter."
            </p>

            <div class="intent-chips">
                {stats.into_iter().map(|(intent, n, median)| {
                    let slug = intent.slug();
                    let share = n * 100 / total.max(1);
                    view! {
                        <button
                            class=format!("chip chip-{slug}")
                            class:on=move || active.get() == Some(slug)
                            title=intent.advice()
                            on:click=move |_| active.update(|a| {
                                *a = if *a == Some(slug) { None } else { Some(slug) };
                            })>
                            <span class="chip-label">{intent.label()}</span>
                            <span class="chip-n">{format!("{n}")}</span>
                            <span class="chip-meta">
                                {match median {
                                    Some(c) => format!("{share}% · ${c:.2}"),
                                    None => format!("{share}%"),
                                }}
                            </span>
                        </button>
                    }
                }).collect_view()}
            </div>

            // The advice for whichever group is selected, instead of repeating
            // all four paragraphs whether or not they are relevant.
            {move || active.get().and_then(|slug| {
                order.iter().find(|i| i.slug() == slug).map(|i| view! {
                    <p class="intent-advice">{i.advice()}</p>
                })
            })}

            <div class="table-bar">
                <input type="search" class="domain-input" placeholder="Filter phrases"
                       aria-label="Filter phrases"
                       on:input=move |ev| { limit.set(25); query.set(event_target_value(&ev)) }
                       prop:value=move || query.get()/>
                <select class="sort-select" aria-label="Sort by"
                        on:change=move |ev| sort.set(match event_target_value(&ev).as_str() {
                            "cpc" => "cpc",
                            "competition" => "competition",
                            "trend" => "trend",
                            "bing" => "bing",
                            "ai" => "ai",
                            "alpha" => "alpha",
                            _ => "volume",
                        })>
                    <option value="volume">"Most searched"</option>
                    {has_bing.then(|| view! { <option value="bing">"Most searched on Bing"</option> })}
                    {has_ai.then(|| view! { <option value="ai">"Most asked"</option> })}
                    <option value="cpc">"Highest CPC"</option>
                    <option value="competition">"Least competition"</option>
                    <option value="trend">"Fastest growing"</option>
                    <option value="alpha">"A-Z"</option>
                </select>
                {(!has_trend).then(|| view! {
                    <span class="hint">
                        "No trend data for this run. Runs made before trend was stored have none; \
                         Update results on the home page fetches it."
                    </span>
                })}
                {(bing_possible && !has_bing && !is_bing_run).then(|| view! {
                    <span class="hint">
                        "No Bing numbers for this run; Update results on the home page fetches them."
                    </span>
                })}
                {(!has_ai).then(|| view! {
                    <span class="hint">
                        "No Asked figures for this run; Update results on the home page fetches them."
                    </span>
                })}
                {(!bing_possible).then(|| view! {
                    <span class="hint" title="Microsoft Advertising publishes volume for US, GB, CA, AU, DE and FR only">
                        {format!("Bing publishes no search volume for {}.", country.to_uppercase())}
                    </span>
                })}
                {(has_trend && n_rising > 0).then(|| view! {
                    <button class="chip chip-rising" class:on=move || rising.get()
                            title="Search volume up at least 20% over the past year"
                            on:click=move |_| { limit.set(25); rising.update(|r| *r = !*r) }>
                        <span class="chip-label">"Rising"</span>
                        <span class="chip-meta">{format!("{n_rising} phrases")}</span>
                    </button>
                })}
                {(has_ai && n_asked > 0).then(|| view! {
                    <button class="chip chip-asked" class:on=move || asked.get()
                            title="Words of this phrase turn up in questions at least 5% as often as the phrase is googled. Asked of assistants, not typed into Google."
                            on:click=move |_| { limit.set(25); asked.update(|a| *a = !*a) }>
                        <span class="chip-label">"Asked, not googled"</span>
                        <span class="chip-meta">{format!("{n_asked} phrases")}</span>
                    </button>
                })}
                {(has_competition && n_overlooked > 0).then(|| view! {
                    <button class="chip chip-overlooked" class:on=move || overlooked.get()
                            title="Searched at least 100 times a month with a paid competition index under 30"
                            on:click=move |_| { limit.set(25); overlooked.update(|o| *o = !*o) }>
                        <span class="chip-label">"Overlooked"</span>
                        <span class="chip-meta">{format!("{n_overlooked} phrases")}</span>
                    </button>
                })}
                <span class="filter-count">
                    {move || {
                        let n = matched_bar();
                        if n == total { format!("{total} phrases") }
                        else { format!("{n} of {total}") }
                    }}
                </span>
            </div>

            <div class="phrase-table-scroll" role="region" tabindex="0" aria-label="Phrases and trends data">
            <table class="intent-table">
                <thead>
                    <tr>
                        <th>"Phrase"</th>
                        <th class="num">{if is_bing_run { "Searches on Bing" } else { "Searches" }}</th>
                        {has_bing.then(|| view! {
                            <th class="num" title="Monthly searches on Bing, from Microsoft Advertising">
                                "Bing"
                            </th>
                        })}
                        <th class="num">"CPC"</th>
                        {has_competition.then(|| view! {
                            <th class="num" title="How many advertisers bid on this phrase, 0-100">
                                "Competition"
                            </th>
                        })}
                        {has_trend.then(|| view! {
                            <th class="num" title="Twelve months of volume, and the change over the year">
                                "Trend"
                            </th>
                        })}
                        {has_ai.then(|| view! {
                            <th class="num" title="How often this phrase's words appear in questions (DataForSEO, modelled from Google's People Also Ask). A relative figure, not a count of AI queries; twelve months alongside.">
                                "Asked"
                            </th>
                        })}
                        <th>"Intent"</th>
                    </tr>
                </thead>
                <tbody>
                    {move || {
                        let all = rows();
                        let shown = limit.get().min(all.len());
                        all.into_iter().take(shown).map(|(intent, s)| {
                            let href = format!(
                                "https://www.google.com/search?q={}",
                                urlencode(&s.text)
                            );
                            view! {
                                <tr>
                                    <td>
                                        <a href=href target="_blank" rel="noreferrer">
                                            {s.text.clone()}
                                        </a>
                                    </td>
                                    <td class="num">
                                        {s.search_volume.map(format_volume).unwrap_or_default()}
                                    </td>
                                    {has_bing.then(|| view! {
                                        <td class="num bing-cell">
                                            {s.bing_volume.map(format_volume).unwrap_or_default()}
                                        </td>
                                    })}
                                    <td class="num cpc-cell">
                                        {s.cpc.filter(|c| *c > 0.0)
                                            .map(|c| format!("${c:.2}"))
                                            .unwrap_or_default()}
                                    </td>
                                    {has_competition.then(|| {
                                        let c = s.competition;
                                        let low = is_overlooked(&s);
                                        view! {
                                            <td class="num">
                                                <span class=if low { "comp comp-low" } else { "comp" }>
                                                    {c.map(|c| c.to_string()).unwrap_or_default()}
                                                </span>
                                            </td>
                                        }
                                    })}
                                    {has_trend.then(|| {
                                        let monthly = s.monthly.clone();
                                        let t = s.trend_yearly;
                                        // Class and sign decided here: the view
                                        // macro reads ">=" as the end of a tag.
                                        let cls = match t {
                                            Some(t) if t >= 20 => "trend up",
                                            Some(t) if t <= -20 => "trend down",
                                            _ => "trend",
                                        };
                                        let label = t.map(|t| format!("{}{}%", if t > 0 { "+" } else { "" }, group_thousands(t as i64)));
                                        view! {
                                            <td class="num trend-cell">
                                                <Sparkline values=monthly/>
                                                {label.map(|l| view! { <span class=cls>{l}</span> })}
                                            </td>
                                        }
                                    })}
                                    {has_ai.then(|| {
                                        let ai = s.ai_volume;
                                        let months = s.ai_monthly.clone();
                                        let hot = s.is_asked();
                                        view! {
                                            <td class="num trend-cell">
                                                <Sparkline values=months/>
                                                <span class=if hot { "comp comp-low" } else { "comp" }>
                                                    {ai.map(format_volume).unwrap_or_default()}
                                                </span>
                                            </td>
                                        }
                                    })}
                                    <td>
                                        <span class=format!("tag tag-{}", intent.slug())>
                                            {intent.label()}
                                        </span>
                                    </td>
                                </tr>
                            }
                        }).collect_view()
                    }}
                </tbody>
            </table>
            </div>

            {move || {
                let n = matched_more();
                let shown = limit.get();
                (n > shown).then(|| view! {
                    <button class="expand" on:click=move |_| limit.update(|l| *l += 50)>
                        {format!("Show more ({} left)", n - shown)}
                    </button>
                })
            }}
            {move || (matched() == 0).then(|| view! {
                <p class="empty">"No phrases match that filter."</p>
            })}
        </section>
    }
}

/// Re-runs a saved search from the list, without leaving the page.
///
/// Separate from [`RerunButton`] only in wording and size: on the list the
/// point is freshness ("update this"), on a result page it is comparison.
#[component]
fn UpdateButton(id: String, refreshed: RwSignal<u32>) -> impl IntoView {
    let rerun = ServerAction::<UpdateSearch>::new();
    // Nudge the list as soon as the job is queued, so the new row appears at
    // once rather than after the next poll.
    Effect::new(move |_| {
        if rerun.value().get().is_some() {
            refreshed.update(|t| *t += 1);
        }
    });
    view! {
        <ActionForm action=rerun attr:class="update-form">
            <input type="hidden" name="id" value=id/>
            <button type="submit" class="update" disabled=move || rerun.pending().get()
                    title="Fetch today's suggestions for this keyword">
                {move || if rerun.pending().get() { "Updating..." } else { "Update results" }}
            </button>
        </ActionForm>
    }
}

/// Watch or stop watching this search's keyword.
///
/// Mirrors AnswerThePublic's "Updates in N days" switch: the point is that
/// autosuggest drifts, and a topic worth researching once is worth knowing
/// about when it moves.
#[component]
fn WatchToggle(id: String) -> impl IntoView {
    let toggle = ServerAction::<ToggleWatch>::new();
    let id_for_status = id.clone();
    let status = Resource::new(
        move || (id_for_status.clone(), toggle.version().get()),
        |(id, _)| watch_status(id),
    );

    view! {
        <ActionForm action=toggle attr:class="watch-form">
            <input type="hidden" name="search_id" value=id/>
            <input type="hidden" name="every_days" value="7"/>
            <Suspense fallback=|| ()>
                {move || {
                    let days = status.get().and_then(|r| r.ok()).flatten();
                    let on = days.is_some();
                    view! {
                        <button type="submit" class="watch" class:on=on
                                disabled=move || toggle.pending().get()
                                title=if on { "Stop re-running this search" }
                                      else { "Re-run this search every 7 days and show what changed" }>
                            <span class="watch-dot"></span>
                            {match days {
                                Some(d) => format!("Updates every {d} days"),
                                None => "Track changes".to_string(),
                            }}
                        </button>
                    }
                }}
            </Suspense>
        </ActionForm>
    }
}

/// Watched topics and what moved on their last run, on the home page.
///
/// This is the alert: not an email, but the first thing seen on opening the
/// app. Hidden entirely when nothing is watched.
#[component]
fn Watches() -> impl IntoView {
    let list = Resource::new(|| (), |_| list_watches());
    view! {
        <Suspense fallback=|| ()>
            {move || list.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|l| view! {
                <section class="watches">
                    <h2>"Watched topics" <span class="count">{format!("{}", l.len())}</span></h2>
                    <ul class="recent-list saved">
                        {l.into_iter().map(|w| {
                            let moved = w.added + w.removed;
                            let href = w.latest_search.clone().map(|s| format!("/search/{s}"));
                            view! {
                                <li class:off=!w.enabled>
                                    {match href {
                                        Some(h) => view! {
                                            <A href=h>
                                                <span class="kw">{w.keyword.clone()}</span>
                                                <span class="locale">
                                                    {format!("{} / {}", w.country.to_uppercase(), w.language.to_uppercase())}
                                                </span>
                                                <span class="source-badge">{Source::parse(&w.source).label()}</span>
                                                {(moved > 0).then(|| view! {
                                                    <span class="delta">
                                                        <span class="plus">{format!("+{}", w.added)}</span>
                                                        <span class="minus">{format!("-{}", w.removed)}</span>
                                                    </span>
                                                })}
                                                {(moved == 0 && w.enabled).then(|| view! {
                                                    <span class="count">"no change yet"</span>
                                                })}
                                                <span class="age">{w.age.clone()}</span>
                                                <span class="count">
                                                    {if w.enabled { format!("every {} days", w.every_days) }
                                                     else { "paused".to_string() }}
                                                </span>
                                            </A>
                                        }.into_any(),
                                        None => view! {
                                            <span class="kw">{w.keyword.clone()}</span>
                                        }.into_any(),
                                    }}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            })}
        </Suspense>
    }
}

/// Runs the same search again so the comparison view has something to compare.
/// The Light switch beside the keyword. Remembers the last choice in
/// localStorage; off by default, so the original flow is what a new visitor gets.
#[component]
fn LightToggle() -> impl IntoView {
    let on = RwSignal::new(false);
    #[cfg(feature = "hydrate")]
    {
        Effect::new(move |_| {
            let saved = web_sys::window()
                .and_then(|w| w.local_storage().ok().flatten())
                .and_then(|st| st.get_item("atp.light").ok().flatten());
            if saved.as_deref() == Some("1") {
                on.set(true);
            }
        });
    }
    let toggle = move |ev: leptos::ev::Event| {
        let v = event_target_checked(&ev);
        on.set(v);
        #[cfg(feature = "hydrate")]
        if let Some(st) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = st.set_item("atp.light", if v { "1" } else { "0" });
        }
    };
    view! {
        <label class="light-toggle" title="Light: ~14 autocomplete queries, People Also Ask and 150 Labs phrases. A-Z on demand.">
            <input type="checkbox" name="light" value="on"
                prop:checked=move || on.get() on:change=toggle/>
            <span class="light-switch" aria-hidden="true"></span>
            <span>"Light"</span>
        </label>
    }
}

/// Light-only block on a result page: People Also Ask and the A-Z button.
/// Renders nothing for the original mode.
#[component]
fn LightPanel(id: String, running: bool) -> impl IntoView {
    let key = id.clone();
    let info = Resource::new(move || key.clone(), get_light_info);
    let fetch = ServerAction::<FetchAlphabet>::new();
    view! {
        <Suspense fallback=|| ()>
            {move || info.get().and_then(|r| r.ok()).filter(|i| i.light).map(|i| {
                let id = id.clone();
                let az_done = i.az_status.as_deref() == Some("done");
                view! {
                    <section class="light-panel">
                        <div class="light-head">
                            <span class="light-badge">"Light"</span>
                            {(!running).then(|| if az_done {
                                view! { <span class="light-note">"A-Z added to Alphabeticals"</span> }.into_any()
                            } else {
                                view! {
                                    <ActionForm action=fetch attr:class="az-form">
                                        <input type="hidden" name="id" value=id.clone()/>
                                        <button type="submit" class="rerun" disabled=move || fetch.pending().get()>
                                            {move || if fetch.pending().get() { "Fetching A-Z (26 queries)..." } else { "Fetch A-Z" }}
                                        </button>
                                    </ActionForm>
                                }.into_any()
                            })}
                            {move || fetch.value().get().and_then(|r| r.err()).map(|e| view! {
                                <span class="error">{e.to_string()}</span>
                            })}
                        </div>
                        <h3>"People also ask"</h3>
                        {if i.paa.is_empty() {
                            view! { <p class="empty">{if running { "Working on it..." } else { "Google showed no People Also Ask block for this keyword." }}</p> }.into_any()
                        } else {
                            view! {
                                <ul class="paa-list">
                                    {i.paa.iter().map(|q| view! { <li>{q.clone()}</li> }).collect_view()}
                                </ul>
                            }.into_any()
                        }}
                    </section>
                }
            })}
        </Suspense>
    }
}

/// Re-researches a brief's topic as a new brief and opens it. Used when the
/// AI overview did not show up, since Google renders it inconsistently.
#[component]
fn RetryBrief(topic: String, market: String) -> impl IntoView {
    let action = ServerAction::<CreateBriefs>::new();
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        if let Some(Ok(id)) = action.value().get() {
            if !id.is_empty() {
                let nav = leptos_router::hooks::use_navigate();
                nav(&format!("/brief/{id}"), Default::default());
            }
        }
    });
    view! {
        <ActionForm action=action attr:class="rerun-form">
            <input type="hidden" name="topics" value=topic/>
            <input type="hidden" name="market" value=market/>
            <input type="hidden" name="search_id" value=""/>
            <input type="hidden" name="stay" value="1"/>
            <button type="submit" class="rerun" disabled=move || action.pending().get()>
                {move || if action.pending().get() { "Queuing..." } else { "Try again" }}
            </button>
        </ActionForm>
    }
}

#[component]
fn RerunButton(id: String) -> impl IntoView {
    let rerun = ServerAction::<RerunSearch>::new();
    view! {
        <ActionForm action=rerun attr:class="rerun-form">
            <input type="hidden" name="id" value=id/>
            <button type="submit" class="rerun" disabled=move || rerun.pending().get()>
                {move || if rerun.pending().get() { "Running..." } else { "Run again" }}
            </button>
        </ActionForm>
    }
}

/// Turns picked topics into content briefs.
///
/// A plain form wrapping the checkboxes rendered next to each suggestion, so the
/// selection survives without any client-side bookkeeping.
#[component]
fn BriefBar(id: String, market: String) -> impl IntoView {
    let action = ServerAction::<CreateBriefs>::new();
    let picked = RwSignal::new(0usize);
    let topics = RwSignal::new(String::new());

    // Collect the ticked phrases on submit. The checkboxes live inside the
    // category blocks rather than this form, so they are gathered from the DOM.
    // Keep the button's count live: any tick anywhere on the page bubbles a
    // change event up to the window.
    #[cfg(feature = "hydrate")]
    {
        let handle = window_event_listener(leptos::ev::change, move |_| {
            if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
                if let Ok(nodes) = doc.query_selector_all("input.pick:checked") {
                    use wasm_bindgen::JsCast;
                    let mut seen: Vec<String> = Vec::new();
                    for i in 0..nodes.length() {
                        if let Some(el) = nodes
                            .item(i)
                            .and_then(|n| n.dyn_into::<web_sys::HtmlInputElement>().ok())
                        {
                            let v = el.value();
                            if !v.trim().is_empty() && !seen.contains(&v) {
                                seen.push(v);
                            }
                        }
                    }
                    picked.set(seen.len());
                }
            }
        });
        on_cleanup(move || handle.remove());
    }

    let collect = move |_| {
        #[cfg(feature = "hydrate")]
        {
            use wasm_bindgen::JsCast;
            let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
                return;
            };
            let Ok(nodes) = doc.query_selector_all("input.pick:checked") else {
                return;
            };
            let mut out: Vec<String> = Vec::new();
            for i in 0..nodes.length() {
                if let Some(el) = nodes
                    .item(i)
                    .and_then(|n| n.dyn_into::<web_sys::HtmlInputElement>().ok())
                {
                    let v = el.value();
                    if !v.trim().is_empty() && !out.contains(&v) {
                        out.push(v);
                    }
                }
            }
            picked.set(out.len());
            topics.set(out.join("\n"));
        }
    };

    view! {
        <div class="brief-bar">
            <ActionForm action=action attr:id="brief-form">
                <input type="hidden" name="search_id" value=id/>
                <input type="hidden" name="market" value=market/>
                <textarea name="topics" class="hidden-item" prop:value=move || topics.get()></textarea>
                <button type="submit" class="brief-submit" on:click=collect
                        title="Tick topics or phrases below, then create a brief for each"
                        disabled=move || action.pending().get()>
                    {move || match (action.pending().get(), picked.get()) {
                        (true, _) => "Creating...".to_string(),
                        (false, 0) => "Create briefs".to_string(),
                        (false, 1) => "Create 1 brief".to_string(),
                        (false, k) => format!("Create {k} briefs"),
                    }}
                </button>
            </ActionForm>
            {move || action.value().get().and_then(|r| r.err()).map(|e| view! {
                <p class="error">{e.to_string()}</p>
            })}
        </div>
    }
}

/// Drafts written from this brief.
///
/// Hidden entirely when no model is configured: the prompt export covers that
/// case, and a button that can only fail is worse than no button.
#[component]
fn Drafts(brief_id: String, ready: bool, has_questions: bool) -> impl IntoView {
    let enabled = Resource::new(|| (), |_| writing_enabled());
    let action = ServerAction::<WriteDraft>::new();
    let tick = RwSignal::new(0u32);
    let id_for_list = brief_id.clone();
    let drafts = Resource::new(
        move || (id_for_list.clone(), tick.get(), action.version().get()),
        |(id, _, _)| list_drafts(id),
    );

    let working = RwSignal::new(false);
    Effect::new(move |_| {
        if let Some(Ok(list)) = drafts.get() {
            working.set(
                list.iter()
                    .any(|d| d.status == "pending" || d.status == "running"),
            );
        }
    });

    #[cfg(feature = "hydrate")]
    {
        use leptos::leptos_dom::helpers::set_interval_with_handle;
        use std::time::Duration;
        if let Ok(handle) = set_interval_with_handle(
            move || {
                if working.get_untracked() {
                    tick.update(|t| *t += 1);
                }
            },
            Duration::from_millis(3000),
        ) {
            on_cleanup(move || handle.clear());
        }
    }

    view! {
        // Transition throughout: this subtree re-renders every 3s while a draft
        // is being written, and a Suspense would tear it down each time, which
        // sent the reader back to the top of the page mid-generation.
        <Transition fallback=|| ()>
            {move || enabled.get().and_then(|r| r.ok()).filter(|on| *on).map(|_| {
                let brief_id = brief_id.clone();
                view! {
                    <section class="brief-block drafts">
                        <h2>"Write"</h2>
                        {if ready {
                            let faq_id = brief_id.clone();
                            view! {
                                <div class="write-buttons">
                                    <ActionForm action=action>
                                        <input type="hidden" name="brief_id" value=brief_id/>
                                        <input type="hidden" name="kind" value="article"/>
                                        <button type="submit" class="brief-submit"
                                                disabled=move || action.pending().get() || working.get()>
                                            {move || if action.pending().get() || working.get() {
                                                "Writing..."
                                            } else {
                                                "Write the full article"
                                            }}
                                        </button>
                                    </ActionForm>
                                    // The FAQ is a separate, much cheaper job: the
                                    // questions are already usable as headings, so
                                    // only the answers are missing.
                                    {has_questions.then(|| view! {
                                        <ActionForm action=action>
                                            <input type="hidden" name="brief_id" value=faq_id/>
                                            <input type="hidden" name="kind" value="faq"/>
                                            <button type="submit" class="brief-submit secondary"
                                                    disabled=move || action.pending().get() || working.get()>
                                                {move || if action.pending().get() || working.get() {
                                                    "Writing..."
                                                } else {
                                                    "Write just the FAQ answers"
                                                }}
                                            </button>
                                        </ActionForm>
                                    })}
                                </div>
                            }.into_any()
                        } else {
                            view! { <p class="hint">"Available once the research finishes."</p> }.into_any()
                        }}
                        {move || action.value().get().and_then(|r| r.err()).map(|e| view! {
                            <p class="error">{e.to_string()}</p>
                        })}

                        // Transition, not Suspense: polling every 3s while a draft
                        // is being written must not tear the list down and rebuild
                        // it, which threw the reader back to the top of the page.
                        <Transition fallback=|| ()>
                            {move || drafts.get().and_then(|r| r.ok()).map(|list| {
                                // Only the newest draft is expanded. Several
                                // full articles at once made the page thousands
                                // of pixels long and buried everything under it.
                                list.into_iter().enumerate().map(|(i, d)| view! {
                                    <DraftView draft=d open=i == 0/>
                                }).collect_view()
                            })}
                        </Transition>
                    </section>
                }
            })}
        </Transition>
    }
}

/// Copies markdown to the clipboard as rich text.
///
/// Google Docs and Notion read `text/html` from the clipboard and keep the
/// headings and lists; markdown pasted there arrives as literal `#` and `-`.
/// A plain-text copy of the markdown goes alongside for editors that prefer
/// it, so nothing is lost whichever the target picks.
#[component]
fn CopyRich(markdown: String, label: &'static str) -> impl IntoView {
    let done = RwSignal::new(false);
    let md = StoredValue::new(markdown);

    let copy = move |_| {
        // Only the browser has a clipboard; on the server this is inert.
        #[cfg(not(feature = "hydrate"))]
        let _ = md;
        #[cfg(feature = "hydrate")]
        {
            let html = crate::markdown::to_html(&md.get_value());
            let text = md.get_value();
            // ClipboardItem with two flavours. web-sys does not expose
            // ClipboardItem stably, so this is a few lines of JS instead of a
            // feature flag and an unstable binding.
            let script = format!(
                "(async () => {{ try {{ const h = new Blob([{h}], {{type: 'text/html'}}); \
                 const t = new Blob([{t}], {{type: 'text/plain'}}); \
                 await navigator.clipboard.write([new ClipboardItem({{'text/html': h, 'text/plain': t}})]); \
                 }} catch (e) {{ await navigator.clipboard.writeText({t}); }} }})()",
                h = serde_json::to_string(&html).unwrap_or_default(),
                t = serde_json::to_string(&text).unwrap_or_default(),
            );
            let _ = js_sys::eval(&script);
            done.set(true);
            leptos::leptos_dom::helpers::set_timeout(
                move || done.set(false),
                std::time::Duration::from_millis(1800),
            );
        }
    };

    view! {
        <button class="csv copy-rich" on:click=copy
                title="Copy with headings and lists intact, for Google Docs or Notion">
            {move || if done.get() { "Copied" } else { label }}
        </button>
    }
}

/// One-click research from inside a brief.
///
/// `kind = "brief"` makes a content brief for the topic (a question is a piece
/// to write); `kind = "search"` runs a keyword search (a related phrase is a
/// topic to explore). Both reuse the existing server functions unchanged.
#[component]
fn ResearchButton(topic: String, market: String, kind: &'static str) -> impl IntoView {
    let brief = ServerAction::<CreateBriefs>::new();
    let search = ServerAction::<CreateSearch>::new();
    let topic = StoredValue::new(topic);
    let market = StoredValue::new(market);
    let pending = move || brief.pending().get() || search.pending().get();

    // Once queued the button turns into a link to what it made, so the click
    // has a visible result and cannot be repeated by accident. create_briefs
    // returns the first brief's id; create_search returns the search id.
    let made = move || -> Option<(String, &'static str)> {
        if let Some(Ok(id)) = brief.value().get() {
            let href = if id.is_empty() {
                "/briefs".to_string()
            } else {
                format!("/brief/{id}")
            };
            return Some((href, "Brief queued"));
        }
        if let Some(Ok(id)) = search.value().get() {
            return Some((format!("/search/{id}"), "Search queued"));
        }
        None
    };

    view! {
        {move || match made() {
            Some((href, label)) => view! {
                <A href=href attr:class="research-done">{label}</A>
            }.into_any(),
            None => if kind == "brief" {
                view! {
                    <ActionForm action=brief attr:class="research-form">
                        <input type="hidden" name="search_id" value=""/>
                        <input type="hidden" name="stay" value="1"/>
                        <input type="hidden" name="market" value=market.get_value()/>
                        <input type="hidden" name="topics" value=topic.get_value()/>
                        <button type="submit" class="research" disabled=pending>
                            {move || if pending() { "..." } else { "Brief this" }}
                        </button>
                    </ActionForm>
                }.into_any()
            } else {
                view! {
                    <ActionForm action=search attr:class="research-form">
                        <input type="hidden" name="keyword" value=topic.get_value()/>
                        <input type="hidden" name="market" value=market.get_value()/>
                        <input type="hidden" name="source" value="google"/>
                        <button type="submit" class="research" disabled=pending>
                            {move || if pending() { "..." } else { "Research this" }}
                        </button>
                    </ActionForm>
                }.into_any()
            },
        }}
    }
}


/// Active project, with a menu to switch. Lives in the sidebar.
#[component]
fn ProjectSwitcher() -> impl IntoView {
    let switch = ServerAction::<SwitchProject>::new();
    let list = Resource::new(|| (), |_| list_projects());
    view! {
        <Suspense fallback=|| ()>
            {move || list.get().and_then(|r| r.ok()).map(|ps| {
                let current = ps.iter().find(|p| p.current).map(|p| p.name.clone()).unwrap_or_default();
                if ps.len() < 2 {
                    view! { <p class="project-current">{current}</p> }.into_any()
                } else {
                    view! {
                        <ActionForm action=switch attr:class="project-switch">
                            <select name="id" aria-label="Active project"
                                onchange="this.form.requestSubmit()">
                                {ps.into_iter().map(|p| view! {
                                    <option value=p.id.clone() selected=p.current>{p.name.clone()}</option>
                                }).collect_view()}
                            </select>
                            <noscript><button type="submit">"Open"</button></noscript>
                        </ActionForm>
                    }.into_any()
                }
            })}
        </Suspense>
    }
}

/// All projects as cards: create one, or step into one.
#[component]
fn ProjectsPage() -> impl IntoView {
    let create = ServerAction::<CreateProject>::new();
    let open = ServerAction::<SwitchProject>::new();
    let cards = Resource::new(|| (), |_| project_cards());
    view! {
        <div class="projects-page">
            <header class="projects-head">
                <a class="landing-brand" href="/welcome"><span aria-hidden="true">"🦀"</span>" answer the crab"</a>
                <h1>"Your projects"</h1>
                <p class="meta">"Each project keeps its own searches, briefs, drafts, domain and API tokens."</p>
            </header>
            <ActionForm action=create attr:class="project-new">
                <input type="text" name="name" class="domain-input" placeholder="Project name, e.g. client" required maxlength="80" aria-label="Project name"/>
                <input type="text" name="domain" class="domain-input project-new-site" placeholder="Site, e.g. kawa.pl (optional)" autocomplete="off" aria-label="Site domain (optional)"/>
                <button type="submit" class="brief-submit">"Create and open"</button>
            </ActionForm>
            {move || create.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}
            <Suspense fallback=|| view! { <p class="meta">"Loading…"</p> }>
                {move || cards.get().map(|r| match r {
                    Err(e) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                    Ok(ps) => view! {
                        <ul class="project-grid">
                            {ps.into_iter().map(|p| {
                                let id = p.id.clone();
                                view! {
                                    <li class="project-card" class:is-current=p.current>
                                        <div class="project-card-top">
                                            <h2>{p.name.clone()}</h2>
                                            {p.current.then(|| view! { <span class="badge">"open now"</span> })}
                                        </div>
                                        {p.domain.clone().map(|d| view! {
                                            <p class="project-site"><span class="mysite-dot"></span>{d}</p>
                                        })}
                                        <p class="project-stats">
                                            <span><b>{p.searches}</b>" searches"</span>
                                            <span><b>{p.briefs}</b>" briefs"</span>
                                            <span><b>{p.drafts}</b>" drafts"</span>
                                        </p>
                                        <p class="meta">
                                            {p.role.clone()}
                                            {p.last_activity.clone().map(|d| format!(" · last activity {d}"))}
                                        </p>
                                        <ActionForm action=open>
                                            <input type="hidden" name="id" value=id/>
                                            <button type="submit" class="brief-submit">"Open project"</button>
                                        </ActionForm>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                })}
            </Suspense>
        </div>
    }
}

/// Settings of the active project: its name and API tokens.
#[component]
fn SettingsPage() -> impl IntoView {
    let rename = ServerAction::<RenameProject>::new();
    let mint = ServerAction::<CreateToken>::new();
    let revoke = ServerAction::<RevokeToken>::new();
    let projects = Resource::new(move || rename.version().get(), |_| list_projects());
    let tokens = Resource::new(
        move || (mint.version().get(), revoke.version().get()),
        |_| list_tokens(),
    );
    let current = move || {
        projects
            .get()
            .and_then(|r| r.ok())
            .and_then(|ps| ps.into_iter().find(|p| p.current))
    };
    view! {
        <div class="settings-page">
            <header class="settings-head">
                <h1>"Settings"</h1>
                <p class="meta">
                    "For the project you have open. "
                    <a href="/projects">"Switch or create projects"</a>
                </p>
            </header>

            <section class="settings-card">
                <div class="settings-card-head">
                    <h2>"Project"</h2>
                    <Suspense fallback=|| ()>
                        {move || current().map(|p| view! { <span class="settings-chip">{p.role}</span> })}
                    </Suspense>
                </div>
                <ActionForm action=rename attr:class="settings-row">
                    <label class="settings-field">
                        <span>"Name"</span>
                        <Suspense fallback=|| view! { <input type="text" name="name" required/> }>
                            {move || {
                                let name = current().map(|p| p.name).unwrap_or_default();
                                view! { <input type="text" name="name" value=name required maxlength="80"/> }
                            }}
                        </Suspense>
                    </label>
                    <button type="submit" class="settings-btn">"Save"</button>
                </ActionForm>
                {move || rename.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}
            </section>

            <section class="settings-card">
                <div class="settings-card-head">
                    <h2>"API tokens"</h2>
                    <a class="settings-aside" href="/v1/openapi.yaml">"API reference"</a>
                </div>
                <p class="settings-hint">
                    "Send as " <code>"Authorization: Bearer atp_…"</code>
                    ". A token works only in this project."
                </p>
                <ActionForm action=mint attr:class="settings-row">
                    <label class="settings-field">
                        <span>"New token"</span>
                        <input type="text" name="name" placeholder="e.g. marketing app" required/>
                    </label>
                    <button type="submit" class="settings-btn primary">"Create token"</button>
                </ActionForm>
                {move || mint.value().get().map(|r| match r {
                    Ok(t) => view! {
                        <div class="token-secret">
                            <p><strong>"Copy this token now. It will not be shown again."</strong></p>
                            <code class="token-value">{t.secret}</code>
                        </div>
                    }.into_any(),
                    Err(e) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                })}
                <Suspense fallback=|| ()>
                    {move || tokens.get().map(|r| match r {
                        Err(e) => view! { <p class="settings-hint">{e.to_string()}</p> }.into_any(),
                        Ok(ts) if ts.is_empty() => view! { <p class="settings-empty">"No tokens yet."</p> }.into_any(),
                        Ok(ts) => view! {
                            <ul class="token-list">
                                {ts.into_iter().map(|t| {
                                    let id = t.id.clone();
                                    let used = t.last_used_at.clone()
                                        .map(|u| format!("used {}", &u[..10.min(u.len())]))
                                        .unwrap_or_else(|| "never used".into());
                                    view! {
                                        <li class:is-revoked=t.revoked>
                                            <div class="token-main">
                                                <strong>{t.name.clone()}</strong>
                                                <code>{format!("{}…", t.prefix)}</code>
                                            </div>
                                            <span class="token-used">{used}</span>
                                            {if t.revoked {
                                                view! { <span class="settings-chip">"revoked"</span> }.into_any()
                                            } else {
                                                view! {
                                                    <ActionForm action=revoke>
                                                        <input type="hidden" name="id" value=id/>
                                                        <button type="submit" class="settings-btn danger">"Revoke"</button>
                                                    </ActionForm>
                                                }.into_any()
                                            }}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any(),
                    })}
                </Suspense>
            </section>
        </div>
    }
}

/// Sign-in through Clerk's hosted component. Only reachable when
/// AUTH_MODE=clerk; with auth off, everyone is the local user.
#[component]
fn SignInPage() -> impl IntoView {
    let info = Resource::new(|| (), |_| auth_info());
    view! {
        <section class="signin-card">
            <a class="landing-brand" href="/welcome"><span aria-hidden="true">"🦀"</span>" answer the crab"</a>
            <h1>"Sign in"</h1>
            <Suspense fallback=|| ()>
                {move || info.get().and_then(|r| r.ok()).map(|i| match (i.clerk, i.publishable_key) {
                    (true, Some(key)) => view! {
                        <div id="clerk-sign-in"></div>
                        <script
                            async
                            crossorigin="anonymous"
                            data-clerk-publishable-key=key
                            src="https://cdn.jsdelivr.net/npm/@clerk/clerk-js@5/dist/clerk.browser.js"
                            onload="window.Clerk.load().then(function(){ if (window.Clerk.user) { location.href='/projects'; } else { window.Clerk.mountSignIn(document.getElementById('clerk-sign-in'), {forceRedirectUrl: '/projects'}); } })"
                        ></script>
                    }.into_any(),
                    (true, None) => view! {
                        <p class="error">"Clerk is on but CLERK_PUBLISHABLE_KEY is not set."</p>
                    }.into_any(),
                    _ => view! {
                        <p class="meta">"Sign-in is off on this instance (AUTH_MODE=none). You are the local user."</p>
                        <a href="/">"Go to research"</a>
                    }.into_any(),
                })}
            </Suspense>
        </section>
    }
}

/// The site being optimised, set once and used everywhere a domain is needed.
#[component]
fn MySite() -> impl IntoView {
    let set = ServerAction::<SetMyDomain>::new();
    let current = Resource::new(move || set.version().get(), |_| my_domain());
    let editing = RwSignal::new(false);
    // Closing the editor from the Save button's click handler re-rendered the
    // view and detached the form before its submit event fired, so nothing was
    // ever sent. Close it only once the action has come back successfully.
    Effect::new(move |_| {
        if let Some(Ok(_)) = set.value().get() {
            editing.set(false);
        }
    });
    let error = move || match set.value().get() {
        Some(Err(e)) => Some(e.to_string()),
        _ => None,
    };

    view! {
        <Suspense fallback=|| ()>
            {move || {
                let d = current.get().and_then(|r| r.ok()).unwrap_or_default();
                let has = !d.is_empty();
                if editing.get() || !has {
                    view! {
                        <ActionForm action=set attr:class="mysite-form">
                            <input type="text" name="domain" class="mysite-input"
                                   placeholder="your site, e.g. kawa.pl" aria-label="Your site domain"
                                   value=d autocomplete="off"
                                   on:keydown=move |ev| if ev.key() == "Escape" { editing.set(false) }/>
                            <button type="submit" class="mysite-save"
                                    disabled=move || set.pending().get()>
                                "Save"
                            </button>
                            {move || error().map(|e| view! {
                                <span class="mysite-error" title=e.clone()>{e.clone()}</span>
                            })}
                        </ActionForm>
                    }.into_any()
                } else {
                    view! {
                        <button class="mysite has-tip" aria-describedby="mysite-tip"
                                on:click=move |_| editing.set(true)>
                            <span class="mysite-dot"></span>
                            {d}
                            <span class="mysite-tip" id="mysite-tip" role="tooltip">
                                <strong>"My site"</strong>
                                "The site this project optimises. Used to spot your pages in results and AI answers. Click to change."
                            </span>
                        </button>
                    }.into_any()
                }
            }}
        </Suspense>
    }
}

/// One line on how often the brand is named in the AI answer text.
fn mention_line(n: i32) -> String {
    match n {
        0 => "Brand not named in the AI answer text.".to_string(),
        1 => "Brand named once in the AI answer text (no link needed to be seen).".to_string(),
        n => format!("Brand named {n} times in the AI answer text (no link needed to be seen)."),
    }
}

/// Whether a site is being cited for this topic, and how that has changed.
///
/// This is the only honest check on whether any AEO work is doing anything, so
/// it deliberately reports the unflattering cases plainly rather than showing a
/// score that always looks like progress.
#[component]
fn CitationTracker(brief_id: String) -> impl IntoView {
    let action = ServerAction::<CheckCitation>::new();
    // With a site configured the answer is already known; show it before
    // anyone has to type a domain into a box.
    let mine = Resource::new(
        {
            let id = brief_id.clone();
            move || id.clone()
        },
        my_standing,
    );

    view! {
        <section class="brief-block tracker">
            <h2>"Are you being cited?"</h2>
            <Suspense fallback=|| ()>
                {move || mine.get().and_then(|r| r.ok()).flatten().map(|c| {
                    let verdict = if c.cited {
                        format!("{}: cited by the AI answer (source {}).",
                                c.domain, c.citation_rank.unwrap_or(0))
                    } else if let Some(r) = c.organic_rank {
                        format!("{}: ranking at {r} but not cited. The page is found, its \
                                 answers are not quoted.", c.domain)
                    } else {
                        format!("{}: not in the top results for this topic.", c.domain)
                    };
                    let named = mention_line(c.mentions);
                    let named_class = if c.mentions >= 1 { "verdict cited mentions" } else { "verdict mentions" };
                    view! {
                        <p class=if c.cited { "verdict cited mine" } else { "verdict mine" }>{verdict}</p>
                        <p class=named_class>{named}</p>
                    }
                })}
            </Suspense>
            <p class="hint">
                "Check any site against this topic's AI answer. Each check is saved, so \
                 running the research again later shows whether anything moved."
            </p>
            <ActionForm action=action>
                <input type="hidden" name="brief_id" value=brief_id/>
                <input type="text" name="domain" class="domain-input"
                       placeholder="kawa.pl" autocomplete="off"/>
                <button type="submit" class="brief-submit secondary"
                        disabled=move || action.pending().get()>
                    {move || if action.pending().get() { "Checking..." } else { "Check" }}
                </button>
            </ActionForm>

            {move || action.value().get().and_then(|r| r.err()).map(|e| view! {
                <p class="error">{e.to_string()}</p>
            })}

            {move || action.value().get().and_then(|r| r.ok()).map(|history| {
                let latest = history.first().cloned();
                view! {
                    {latest.map(|c| {
                        // The verdict is computed server-side from the same rule
                        // the check uses, so the wording cannot drift from it.
                        let verdict = if c.cited {
                            format!("Cited by the AI answer (source {}).",
                                    c.citation_rank.unwrap_or(0))
                        } else if c.organic_rank.is_some() {
                            format!("Ranking at {} but not cited. That gap is what AEO work \
                                     addresses: the page is found, its answers are not quoted.",
                                    c.organic_rank.unwrap_or(0))
                        } else {
                            "Not in the top results for this topic. Citation almost always \
                             follows ranking, so classic visibility comes first here.".to_string()
                        };
                        let named = mention_line(c.mentions);
                    let named_class = if c.mentions >= 1 { "verdict cited mentions" } else { "verdict mentions" };
                        view! {
                            <p class=if c.cited { "verdict cited" } else { "verdict" }>{verdict}</p>
                            <p class=named_class>{named}</p>
                        }
                    })}
                    {(history.len() > 1).then(|| view! {
                        <div class="history">
                            <h3>"Earlier checks"</h3>
                            <ul class="q-list">
                                {history.into_iter().map(|h| view! {
                                    <li>
                                        {h.topic}
                                        <span class="vol">
                                            {if h.cited { "cited".to_string() }
                                             else { "not cited".to_string() }}
                                        </span>
                                        <span class="vol">{format!("named {}×", h.mentions)}</span>
                                        <span class="count">{h.created_at}</span>
                                    </li>
                                }).collect_view()}
                            </ul>
                        </div>
                    })}
                }
            })}
        </section>
    }
}

/// Ask for a change to a finished draft.
///
/// The alternative, writing again from the brief, throws away everything
/// that was fine. An instruction plus the previous text lets the model edit.
#[component]
fn ReviseForm(draft_id: String) -> impl IntoView {
    let action = ServerAction::<ReviseDraft>::new();
    let open = RwSignal::new(false);
    view! {
        <div class="revise">
            {move || if open.get() {
                let id = draft_id.clone();
                view! {
                    <ActionForm action=action attr:class="revise-form">
                        <input type="hidden" name="draft_id" value=id/>
                        <textarea name="instruction" class="revise-input" rows="3"
                                  placeholder="What should change? e.g. shorten the section on instalments, add a source for the 37% figure"></textarea>
                        <div class="revise-actions">
                            <button type="submit" class="brief-submit"
                                    disabled=move || action.pending().get()>
                                {move || if action.pending().get() { "Queuing..." } else { "Revise" }}
                            </button>
                            <button type="button" class="research" on:click=move |_| open.set(false)>
                                "Cancel"
                            </button>
                        </div>
                        {move || action.value().get().and_then(|r| r.err()).map(|e| view! {
                            <p class="error">{e.to_string()}</p>
                        })}
                        {move || action.value().get().and_then(|r| r.ok()).map(|_| view! {
                            <p class="hint">"Queued. The revision appears above once written."</p>
                        })}
                    </ActionForm>
                }.into_any()
            } else {
                view! {
                    <button class="research" on:click=move |_| open.set(true)>"Revise"</button>
                }.into_any()
            }}
        </div>
    }
}

/// On-demand check of a draft's figures against the pages that rank.
///
/// A button rather than automatic, because the scan reads ~130k characters
/// and most drafts are looked at more often than they are published.
#[component]
fn FactCheck(draft_id: String) -> impl IntoView {
    let action = ServerAction::<CheckDraft>::new();
    let show_all = RwSignal::new(false);

    view! {
        <div class="factcheck">
            <ActionForm action=action>
                <input type="hidden" name="draft_id" value=draft_id/>
                <button type="submit" class="check-btn" disabled=move || action.pending().get()
                        title="Look for every figure and attribution in the pages that rank">
                    {move || if action.pending().get() { "Checking..." } else { "Check facts" }}
                </button>
            </ActionForm>
            {move || action.value().get().and_then(|r| r.err()).map(|e| view! {
                <p class="error">{e.to_string()}</p>
            })}
            {move || action.value().get().and_then(|r| r.ok()).map(|c| {
                if c.sources == 0 {
                    return view! {
                        <p class="hint">
                            "No competitor text stored for this brief. Research it again \
                             and the check will have something to compare against."
                        </p>
                    }.into_any();
                }
                let share = c.backed.saturating_mul(100).checked_div(c.total).unwrap_or(0);
                let n_un = c.unbacked.len();
                view! {
                    <p class="fact-summary">
                        <b>{format!("{}/{}", c.backed, c.total)}</b>
                        {format!(" claims found in the {} sources ({share}%). ", c.sources)}
                        {(n_un > 0).then(|| format!(
                            "{n_un} to verify before publishing:"
                        ))}
                    </p>
                    {(n_un > 0).then(|| view! {
                        <ul class="unbacked">
                            {c.unbacked.iter().enumerate().map(|(i, u)| {
                                let cls = if u.kind == "attribution" { "claim attr" } else { "claim" };
                                view! {
                                    <li class=cls class:hidden-item=move || { i >= 10 && !show_all.get() }>
                                        {u.text.clone()}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        {(n_un > 10).then(|| view! {
                            <button class="expand" on:click=move |_| show_all.update(|s| *s = !*s)>
                                {move || if show_all.get() { "Show fewer".to_string() }
                                         else { format!("+{} more", n_un - 10) }}
                            </button>
                        })}
                    })}
                }.into_any()
            })}
        </div>
    }
}

#[component]
fn DraftView(draft: Draft, open: bool) -> impl IntoView {
    let href = format!("/export/draft/{}.md", draft.id);
    let working = draft.status == "pending" || draft.status == "running";
    let is_faq = draft.kind == "faq";
    let label = if is_faq { "FAQ" } else { "Article" };
    // A FAQ is a handful of short answers, an article is thousands of words,
    // so one shared estimate would be wrong for both.
    let waiting = if is_faq {
        "Answering the questions. Takes about half a minute."
    } else {
        "Writing the full article from this brief. Takes a minute or two."
    };

    // The text as currently shown: the stored content until the reader edits,
    // then whatever is in the editor. Everything derived from the draft reads
    // this so it stays true while typing.
    let text = RwSignal::new(draft.content.clone());
    let editing = RwSignal::new(false);
    let save = ServerAction::<SaveDraft>::new();
    let draft_id = StoredValue::new(draft.id.clone());
    // The model name is only known once the job picks the draft up.
    let model = if draft.model.is_empty() {
        "queued".to_string()
    } else {
        draft.model.clone()
    };

    view! {
        <article class="draft" class:draft-working=move || working>
            <div class="draft-head">
                <span class="kind">{label}</span>
                <span class=format!("badge badge-{}", draft.status)>{draft.status.clone()}</span>
                <span class="count">{model}</span>
                {(draft.status == "done").then(|| view! {
                    <a class="csv" href=href download>"Download"</a>
                })}
                {draft.content.clone().filter(|_| draft.status == "done").map(|c| view! {
                    <CopyRich markdown=c label="Copy for Docs"/>
                })}
                // FAQPage markup is what turns a FAQ into an answer-box
                // candidate; only meaningful for the FAQ kind.
                {(draft.status == "done" && is_faq).then(|| view! {
                    <a class="csv" href=format!("/export/schema/{}.html", draft.id) download
                       title="FAQPage JSON-LD, ready to paste into the page">
                        "Schema"
                    </a>
                })}
            </div>
            {draft.error.clone().map(|e| view! { <p class="error">{e}</p> })}
            {draft.instruction.clone().map(|i| view! {
                <p class="revision-note">
                    <span class="kind">"Revised:"</span>" "{i}
                </p>
            })}
            {(draft.status == "done").then(|| view! { <ReviseForm draft_id=draft.id.clone()/> })}
            // What an answer engine can do with this text. Reported as counts
            // rather than a score: a score invites writing for the number, which
            // is the keyword-density mistake in a new costume.
            // Below a few hundred characters there is nothing to measure, and
            // "0% of sentences carry a figure" on a two-line test draft is noise
            // that makes the real numbers harder to trust.
            // Computed from `text`, the live signal, not from the stored draft:
            // while editing the numbers follow the keystrokes, which is the
            // point of editing here rather than elsewhere.
            {move || text.get().filter(|c| c.chars().count() > 400).map(|c| {
                let e = crate::aeo::evidence(&c);
                let q = crate::aeo::quotability(&c);
                let weak: Vec<_> = q.weak().into_iter().cloned().collect();
                view! {
                    <div class="aeo-check">
                        <span class="metric">
                            <b>{q.standalone()}</b>"/"{q.total()}" sections open with the answer"
                        </span>
                        <span class="metric">
                            <b>{e.number_share()}"%"</b>" of sentences carry a figure"
                        </span>
                        <span class=if e.attributions + e.quotations == 0 { "metric warn" } else { "metric" }>
                            <b>{e.attributions + e.quotations}</b>" sourced or quoted claims"
                        </span>
                        {e.needs_attribution().then(|| view! {
                            <p class="hint">
                                "Nothing here is attributed. Named sources and direct quotes are \
                                 the two changes with the largest measured effect on being cited."
                            </p>
                        })}
                        <FactCheck draft_id=draft.id.clone()/>
                        {(!weak.is_empty()).then(|| view! {
                            <ul class="weak-list">
                                {weak.into_iter().take(5).map(|w| view! {
                                    <li>
                                        <b>{w.heading}</b>
                                        " - "{w.problem.unwrap_or("")}
                                    </li>
                                }).collect_view()}
                            </ul>
                        })}
                    </div>
                }
            })}
            // A full article takes a minute or two on a real model (measured at
            // 98s for ~11k characters), so an empty box would read as a broken
            // page. Say what is happening and give an honest duration.
            {working.then(|| view! {
                <p class="draft-waiting">
                    <span class="spinner"></span>
                    {waiting}
                </p>
            })}
            // Older drafts collapse to a summary line: they are kept for
            // comparison, not for re-reading, and expanding them all pushed the
            // research below them out of reach.
            {draft.content.clone().map(|c| {
                let chars = c.chars().count();
                if open {
                    view! {
                        {move || if editing.get() {
                            view! {
                                <textarea class="draft-editor"
                                          prop:value=move || text.get().unwrap_or_default()
                                          on:input=move |ev| text.set(Some(event_target_value(&ev)))
                                          rows="24" spellcheck="true"></textarea>
                                <div class="revise-actions">
                                    <button class="brief-submit"
                                            disabled=move || save.pending().get()
                                            on:click=move |_| {
                                                save.dispatch(SaveDraft {
                                                    draft_id: draft_id.get_value(),
                                                    content: text.get().unwrap_or_default(),
                                                });
                                            }>
                                        {move || if save.pending().get() { "Saving..." } else { "Save as new version" }}
                                    </button>
                                    <button class="research" on:click=move |_| editing.set(false)>"Done"</button>
                                    <span class="hint">
                                        "Saving keeps the original and adds an edited version above it."
                                    </span>
                                </div>
                                {move || save.value().get().and_then(|r| r.err()).map(|e| view! {
                                    <p class="error">{e.to_string()}</p>
                                })}
                                {move || save.value().get().and_then(|r| r.ok()).map(|_| view! {
                                    <p class="hint">"Saved."</p>
                                })}
                            }.into_any()
                        } else {
                            view! {
                                <pre class="draft-body">{move || text.get().unwrap_or_default()}</pre>
                                <button class="research edit-btn" on:click=move |_| editing.set(true)>
                                    "Edit"
                                </button>
                            }.into_any()
                        }}
                    }.into_any()
                } else {
                    view! {
                        <details class="draft-old">
                            <summary>{format!("Show this draft ({chars} characters)")}</summary>
                            <pre class="draft-body">{c}</pre>
                        </details>
                    }.into_any()
                }
            })}
        </article>
    }
}

/// List of content briefs.
#[component]
fn BriefsPage() -> impl IntoView {
    // Briefs take a while to research, so keep polling until none are running.
    let tick = RwSignal::new(0u32);
    let briefs = Resource::new(move || tick.get(), |_| list_briefs());
    let site = Resource::new(|| (), |_| my_domain());
    let working = RwSignal::new(true);
    Effect::new(move |_| {
        if let Some(Ok(list)) = briefs.get() {
            working.set(
                list.iter()
                    .any(|b| b.status == "pending" || b.status == "running"),
            );
        }
    });

    #[cfg(feature = "hydrate")]
    {
        use leptos::leptos_dom::helpers::set_interval_with_handle;
        use std::time::Duration;
        if let Ok(handle) = set_interval_with_handle(
            move || {
                if working.get_untracked() {
                    tick.update(|t| *t += 1);
                }
            },
            Duration::from_millis(3000),
        ) {
            on_cleanup(move || handle.clear());
        }
    }

    view! {
        <section class="hero">
            <h1>"Content briefs"</h1>
            <p class="sub">
                "What Google already answers, who it cites, and how the pages that rank are structured. \
                 Pick topics on a research page to create one."
            </p>
        </section>
        // Transition so the list is not rebuilt on every poll.
        <Transition fallback=move || view! { <p class="empty">"Loading..."</p> }>
            {move || briefs.get().map(|res| match res {
                Err(e) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                Ok(list) if list.is_empty() => view! {
                    <p class="empty">"No briefs yet. Open a finished search and pick some topics."</p>
                }.into_any(),
                Ok(list) => view! {
                    <ul class="recent-list">
                        {list.into_iter().map(|b| {
                            // Cited-or-not per brief, from data already in
                            // hand: no extra query, and the whole list reads
                            // as a scoreboard once a site is set.
                            let mine = site.get().and_then(|r| r.ok()).unwrap_or_default();
                            let cited = !mine.is_empty()
                                && b.ai_sources.iter().any(|d| crate::aeo::normalise_domain(d) == mine);
                            let has_ai = b.ai_overview.is_some();
                            view! {
                                <li>
                                    <A href=format!("/brief/{}", b.id)>
                                        <span class="kw">{b.topic.clone()}</span>
                                        {(!mine.is_empty() && b.status == "done").then(|| view! {
                                            <span class=if cited { "cite cite-yes" }
                                                        else if has_ai { "cite cite-no" }
                                                        else { "cite cite-none" }>
                                                {if cited { "[cited]" } else if has_ai { "not cited" } else { "no AI answer" }}
                                            </span>
                                        })}
                                        // Done is the normal state; only say something when it is not.
                                        {(b.status != "done").then(|| view! {
                                            <span class=format!("badge badge-{}", b.status)>{b.status.clone()}</span>
                                        })}
                                        <span class="count">
                                            {format!("{} / {}", b.country.to_uppercase(), b.language.to_uppercase())}
                                        </span>
                                    </A>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            })}
        </Transition>
    }
}

/// What a competitor ranks for that you do not.
///
/// The reverse of the brief's view (phrase -> who ranks): domain -> which
/// phrases. Answers "where is the competitor winning" across their whole
/// site, not one topic.
#[component]
fn GapPage() -> impl IntoView {
    let run = ServerAction::<RunKeywordGap>::new();
    let site = Resource::new(|| (), |_| my_domain());
    let history = Resource::new(move || run.version().get(), |_| list_gap_runs());
    let show = RwSignal::new(None::<String>);

    view! {
        <section class="hero">
            <h1>"Keyword gap"</h1>
            <p class="sub">
                "Phrases a competitor ranks in the top 10 for that your site does not rank for \
                 at all. Each is a page they have and you lack, with their page linked so \
                 you can see what to beat."
            </p>
        </section>

        <Suspense fallback=|| ()>
            {move || site.get().and_then(|r| r.ok()).map(|mine| {
                if mine.is_empty() {
                    view! {
                        <p class="empty">"Set your site in the header first; the gap is measured against it."</p>
                    }.into_any()
                } else {
                    view! {
                        <ActionForm action=run attr:class="gap-form">
                            <input type="text" name="competitor" class="domain-input"
                                   placeholder="competitor, e.g. fitomed.pl" autocomplete="off"/>
                            <select name="market" class="sort-select" aria-label="Market">
                                {MARKETS.iter().map(|m| view! {
                                    <option value=format!("{}-{}", m.language, m.country)>{m.label}</option>
                                }).collect_view()}
                            </select>
                            <button type="submit" class="brief-submit" disabled=move || run.pending().get()>
                                {move || if run.pending().get() { "Comparing..." } else { "Compare" }}
                            </button>
                            <span class="hint">{format!("against {mine}")}</span>
                        </ActionForm>
                    }.into_any()
                }
            })}
        </Suspense>
        {move || run.value().get().and_then(|r| r.err()).map(|e| view! {
            <p class="error">{e.to_string()}</p>
        })}

        <Transition fallback=|| ()>
            {move || history.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|runs| {
                // The newest run opens by default; older ones are one click.
                let first = runs.first().map(|r| r.id.clone());
                view! {
                    {runs.into_iter().map(|g| {
                        let id = g.id.clone();
                        // Stored so two closures can read it; closures are not Copy.
                        let id_for_open = StoredValue::new(id.clone());
                        let first_for_open = StoredValue::new(first.clone());
                        let is_open = move || {
                            let id = id_for_open.get_value();
                            show.get().as_deref().map_or(
                                first_for_open.get_value().as_deref() == Some(id.as_str()),
                                |s| s == id,
                            )
                        };
                        let n = g.phrases.len();
                        let sum: i64 = g.phrases.iter().filter_map(|p| p.volume).sum();
                        view! {
                            <section class="brief-block gap-run">
                                <h2>
                                    {g.competitor.clone()}
                                    <span class="count">{format!(" vs {} · {} / {}", g.mine, g.country.to_uppercase(), g.language.to_uppercase())}</span>
                                </h2>
                                <p class="advice-headline">
                                    {format!("{} phrases they rank top 10 for and you do not", g.total)}
                                </p>
                                <p class="hint">
                                    {format!("Top {n} shown, {} searches a month between them. {}",
                                             format_volume(sum), g.created_at)}
                                    {
                                        let id = id.clone();
                                        move || (!is_open()).then(|| {
                                            let id = id.clone();
                                            view! {
                                                " "
                                                <button class="cluster-toggle" on:click=move |_| show.update(|s| *s = Some(id.clone()))>"show"</button>
                                            }
                                        })
                                    }
                                </p>
                                {move || is_open().then(|| view! {
                                    <table class="intent-table">
                                        <thead><tr>
                                            <th>"Phrase"</th><th class="num">"Searches"</th>
                                            <th class="num">"CPC"</th><th class="num">"Their rank"</th><th>"Their page"</th>
                                        </tr></thead>
                                        <tbody>
                                            {g.phrases.iter().map(|p| {
                                                let short = p.competitor_url
                                                    .trim_start_matches("https://").trim_start_matches("http://")
                                                    .trim_start_matches("www.").to_string();
                                                view! {
                                                    <tr>
                                                        <td>
                                                            <a href=format!("https://www.google.com/search?q={}", urlencode(&p.keyword))
                                                               target="_blank" rel="noreferrer">{p.keyword.clone()}</a>
                                                        </td>
                                                        <td class="num">{p.volume.map(format_volume).unwrap_or_default()}</td>
                                                        <td class="num cpc-cell">{p.cpc.filter(|c| *c > 0.0).map(|c| format!("${c:.2}")).unwrap_or_default()}</td>
                                                        <td class="num">{format!("#{}", p.competitor_rank)}</td>
                                                        <td class="gap-url">
                                                            <a href=p.competitor_url.clone() target="_blank" rel="noreferrer">{short}</a>
                                                        </td>
                                                    </tr>
                                                }
                                            }).collect_view()}
                                        </tbody>
                                    </table>
                                })}
                            </section>
                        }
                    }).collect_view()}
                }
            })}
        </Transition>
    }
}

/// A single content brief.
#[component]
fn BriefPage() -> impl IntoView {
    let params = use_params_map();
    let id = move || params.read().get("id").unwrap_or_default();
    let tick = RwSignal::new(0u32);
    let data = Resource::new(move || (id(), tick.get()), |(id, _)| get_brief(id));
    let working = RwSignal::new(true);
    Effect::new(move |_| {
        if let Some(Ok(b)) = data.get() {
            working.set(b.status != "done" && b.status != "failed");
        }
    });

    #[cfg(feature = "hydrate")]
    {
        use leptos::leptos_dom::helpers::set_interval_with_handle;
        use std::time::Duration;
        if let Ok(handle) = set_interval_with_handle(
            move || {
                if working.get_untracked() {
                    tick.update(|t| *t += 1);
                }
            },
            Duration::from_millis(3000),
        ) {
            on_cleanup(move || handle.clear());
        }
    }

    view! {
        <Transition fallback=move || view! { <p class="empty">"Loading..."</p> }>
            {move || data.get().map(|res| match res {
                Err(e) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                Ok(b) => view! { <BriefView brief=b/> }.into_any(),
            })}
        </Transition>
    }
}

#[component]
fn BriefView(brief: Brief) -> impl IntoView {
    let running = brief.status == "pending" || brief.status == "running";
    let sections = brief.common_sections();
    let parsed = brief.parsed_count();
    let total = brief.competitors.len();
    let md_href = format!("/export/brief/{}.md", brief.id);
    let prompt_href = format!("/export/brief/{}.txt", brief.id);

    view! {
        <section class="result-head">
            <h1>{brief.topic.clone()}</h1>
            <div class="meta">
                <span class=format!("badge badge-{}", brief.status)>{brief.status.clone()}</span>
                <span>{format!("{} / {}", brief.language.to_uppercase(), brief.country.to_uppercase())}</span>
                <span>{format!("{total} competitors, {parsed} readable")}</span>
                <a class="csv" href=prompt_href download>"Download prompt"</a>
                <a class="csv" href=md_href download>"Download markdown"</a>
                <CopyRich markdown=crate::domain::brief_markdown(&brief) label="Copy for Docs"/>
            </div>
            {brief.error.clone().map(|e| view! { <p class="error">{e}</p> })}
            {running.then(|| view! {
                <p class="working">"Researching, this page refreshes automatically..."</p>
            })}
        </section>

        // Difficulty before format: whether to write this at all comes
        // before how to write it.
        {brief.difficulty().map(|d| {
            let median = brief.median_domain_rank().unwrap_or(0);
            let mut ranked: Vec<(String, i32)> = brief
                .competitors
                .iter()
                .filter_map(|c| c.domain_rank.map(|r| (c.domain.clone(), r)))
                .collect();
            ranked.sort_by_key(|b| std::cmp::Reverse(b.1));
            view! {
                <section class=format!("brief-block difficulty diff-{}", d.slug())>
                    <h2>
                        "Who you are up against"
                        <span class=format!("tag tag-diff-{}", d.slug())>{d.label()}</span>
                    </h2>
                    <p class="advice-headline">
                        {format!("Median domain authority {median} of 1000")}
                    </p>
                    <p class="hint">{d.advice()}</p>
                    <ul class="auth-list">
                        {ranked.into_iter().map(|(dom, r)| view! {
                            <li>
                                <span class="auth-bar" style=format!("width: {}%", r / 10)></span>
                                <span class="auth-dom">{dom}</span>
                                <span class="vol">{format!("{r}")}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                </section>
            }
        })}

        {brief.format_advice().map(|a| view! {
            <section class="brief-block advice">
                <h2>"What to write"</h2>
                <p class="advice-headline">{a.headline}</p>
                <p class="hint">{a.detail}</p>
            </section>
        })}

        {match brief.ai_overview.clone() {
            Some(text) => view! {
                <section class="brief-block ai">
                    <h2>"Google's AI answer"</h2>
                    <p class="ai-text">{text.clone()}</p>
                    {
                        // Brands named in the answer: cited sources, ranking
                        // pages, and the user's own site (loaded separately).
                        let mut domains = brief.ai_sources.clone();
                        domains.extend(brief.competitors.iter().map(|c| c.domain.clone()));
                        let named = crate::aeo::mentions::brands_in(&text, &domains);
                        (!named.is_empty()).then(|| view! {
                            <div class="ai-sources ai-mentions">
                                <h3>"Brands named in the answer"</h3>
                                <p class="hint">"Counted in the answer text, inflected forms included (Netflix, Netflixa, Netflixie). Covers cited sources and ranking sites; check any other site below."</p>
                                <ul>
                                    {named.into_iter().map(|(b, n)| view! {
                                        <li>{b}<span class="vol">{format!(" {n}×")}</span></li>
                                    }).collect_view()}
                                </ul>
                            </div>
                        })
                    }
                    {(!brief.ai_sources.is_empty()).then(|| view! {
                        <div class="ai-sources">
                            <h3>"Cited sources"</h3>
                            <p class="hint">"To be quoted by the AI answer you have to compete with these."</p>
                            <ul>
                                {brief.ai_sources.clone().into_iter()
                                    .map(|d| view! { <li>{d}</li> }).collect_view()}
                            </ul>
                        </div>
                    })}
                </section>
            }.into_any(),
            None if !running => view! {
                <section class="brief-block muted">
                    <h2>"No AI answer"</h2>
                    <p class="hint">
                        "Google did not show an AI overview when this brief was fetched (tried 3 times). \
                         Google shows it inconsistently, so it may appear on another try. Without one, \
                         classic ranking decides visibility here."
                    </p>
                    <RetryBrief topic=brief.topic.clone()
                        market=format!("{}-{}", brief.language, brief.country)/>
                </section>
            }.into_any(),
            None => ().into_any(),
        }}

        // The gap is the actionable half of the AI answer: not "Google said
        // this" but "and here is what it left for you".
        {{
            let gap = crate::aeo::topic_gap(&brief);
            (!gap.is_empty()).then(|| view! {
                <section class="brief-block gap">
                    <h2>"What the AI answer leaves out"</h2>
                    <p class="hint">
                        "Subjects the ranking pages give a section to and Google's summary \
                         never mentions. This is the ground where a reader gains something \
                         by clicking through to you."
                    </p>
                    <ul class="q-list">
                        {gap.into_iter().map(|g| view! {
                            <li>{g.title} <span class="vol">{format!("{}x", g.competitors)}</span></li>
                        }).collect_view()}
                    </ul>
                </section>
            })
        }}

        {(brief.status == "done").then(|| view! {
            <CitationTracker brief_id=brief.id.clone()/>
        })}

        // Writing sits below the research it is based on. It used to come
        // first, but a page with several past drafts pushed the analysis 6700
        // pixels down, where nobody would find it.
        <Drafts brief_id=brief.id.clone() ready=brief.status == "done"
                has_questions=!brief.questions.is_empty()/>

        // What the assistant already says, so the writer can see the text
        // the new page has to be better than rather than guess at it.
        {(!brief.ai_answers.is_empty()).then(|| {
            let answers = brief.ai_answers.clone();
            let open = RwSignal::new(None::<String>);
            view! {
                <section class="brief-block">
                    <h2>"What an assistant already replies" <span class="count">{answers.len()}</span></h2>
                    <p class="hint">
                        "Perplexity's answers to this topic, with the sites they lean on. A \
                         reader who asked an assistant has been told this much already, so \
                         the page has to carry what a short answer cannot. This text is in \
                         the writing prompt."
                    </p>
                    <ul class="q-list">
                        {answers.into_iter().map(|a| {
                            let q = a.question.clone();
                            let q_toggle = q.clone();
                            let q_open = q.clone();
                            let text = a.answer.clone();
                            let doms = a.domains.iter().take(6).cloned().collect::<Vec<_>>().join(", ");
                            view! {
                                <li class="with-action">
                                    <span>
                                        <button class="cluster-toggle" on:click=move |_| open.update(|o| {
                                            *o = if o.as_deref() == Some(&q_toggle) { None }
                                                 else { Some(q_toggle.clone()) };
                                        })>{q.clone()}</button>
                                        <span class="vol">{doms}</span>
                                    </span>
                                </li>
                                {move || (open.get().as_deref() == Some(&q_open)).then(|| view! {
                                    <li><div class="answer-text">{text.clone()}</div></li>
                                })}
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }
        })}

        {(!brief.questions.is_empty()).then(|| view! {
            <section class="brief-block">
                <h2>"Questions to answer" <span class="count">{brief.questions.len()}</span></h2>
                <p class="hint">
                    "Taken from People Also Ask; usable as FAQ headings as they are. A question \
                     big enough for its own piece can be briefed on its own."
                </p>
                <p class="hint">
                    "Sorted by demand. AI = monthly questions put to AI assistants (DataForSEO \
                     AI search volume); Google = monthly Google searches, shown when Google knows \
                     the exact phrase, which is rare for full questions."
                </p>
                <ul class="q-list">
                    {brief.questions_by_volume().into_iter().map(|(q, v)| {
                        let market = format!("{}-{}", brief.language, brief.country);
                        let ai = v.ai.map(|n| format!("AI {}", format_volume(n))).unwrap_or_else(|| "AI –".into());
                        let google = v.google.map(|n| format!("Google {}", format_volume(n)));
                        view! {
                            <li class="with-action">
                                <span>{q.clone()}</span>
                                <span class="vol q-vol" title="Monthly volume">
                                    {ai}{google.map(|g| format!(" · {g}"))}
                                </span>
                                <ResearchButton topic=q market kind="brief"/>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })}

        // Related searches were stored and never shown. They are the phrases
        // Google offers next, so a brief on one topic is where the next
        // search starts.
        {(!brief.related.is_empty()).then(|| view! {
            <section class="brief-block">
                <h2>"Related searches" <span class="count">{brief.related.len()}</span></h2>
                <p class="hint">
                    "What Google suggests next to this topic. Research one to get its own \
                     wheels, questions and topics."
                </p>
                <ul class="q-list">
                    {brief.related.clone().into_iter().map(|r| {
                        let market = format!("{}-{}", brief.language, brief.country);
                        view! {
                            <li class="with-action">
                                <span>{r.clone()}</span>
                                <ResearchButton topic=r market kind="search"/>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })}

        {(!sections.is_empty()).then(|| view! {
            <section class="brief-block">
                <h2>"Sections the ranking pages agree on"</h2>
                <p class="hint">"Headings used by more than one competitor, most common first."</p>
                <ul class="q-list">
                    {sections.into_iter().map(|(title, n)| view! {
                        <li>{title} <span class="vol">{format!("{n}x")}</span></li>
                    }).collect_view()}
                </ul>
            </section>
        })}

        {(!brief.competitors.is_empty()).then(|| view! {
            <section class="brief-block">
                <h2>"Competitors"</h2>
                <div class="competitors">
                    {brief.competitors.clone().into_iter().map(|c| view! {
                        <div class="competitor">
                            <h3>
                                <span class="rank">{format!("#{}", c.rank)}</span>
                                <a href=c.url.clone() target="_blank" rel="noreferrer">{c.domain.clone()}</a>
                            </h3>
                            {c.title.clone().map(|t| view! { <p class="c-title">{t}</p> })}
                            {if c.headings.is_empty() {
                                view! { <p class="hint">"structure unavailable"</p> }.into_any()
                            } else {
                                view! {
                                    <ul class="headings">
                                        {c.headings.clone().into_iter().map(|h| view! {
                                            <li class=format!("h{}", h.level)>{h.title}</li>
                                        }).collect_view()}
                                    </ul>
                                }.into_any()
                            }}
                        </div>
                    }).collect_view()}
                </div>
            </section>
        })}
    }
}

/// Shows what changed since the previous run of the same keyword and source.
///
/// The keyword across engines: what every source agrees on, what only one has.
///
/// Hidden unless two or more sources have a finished run for this keyword.
#[component]
fn SourceOverlapView(id: String) -> impl IntoView {
    let data = Resource::new(move || id.clone(), source_comparison);

    view! {
        <Suspense fallback=|| ()>
            {move || data.get().and_then(|r| r.ok()).flatten().map(|o| {
                let n = o.sources.len();
                let labels: Vec<&'static str> =
                    o.sources.iter().map(|s| Source::parse(s).label()).collect();
                view! {
                    <section class="overlap" id="engines">
                        <h2>
                            "Across engines"
                            <span class="count">{labels.join(" · ")}</span>
                        </h2>
                        <p class="hint">
                            "Each engine's suggestions reflect its own audience. A phrase all \
                             of them offer has demand everywhere; one only YouTube offers is a \
                             video topic."
                        </p>
                        <div class="overlap-grid">
                            <div class="overlap-col shared">
                                <h3>
                                    {format!("All {n} agree")}
                                    <span class="col-count">{o.shared.len()}</span>
                                </h3>
                                <OverlapList items=o.shared/>
                            </div>
                            {o.only.into_iter().map(|(source, items)| {
                                let label = Source::parse(&source).label();
                                view! {
                                    <div class=format!("overlap-col only-{source}")>
                                        <h3>
                                            {format!("Only {label}")}
                                            <span class="col-count">{items.len()}</span>
                                        </h3>
                                        <OverlapList items/>
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                    </section>
                }
            })}
        </Suspense>
    }
}

/// Google against Bing for the whole run, at the top, where it can be seen.
///
/// The Bing numbers first landed only as a column in the phrase table, ten
/// thousand pixels down, and read as absent. This is the comparison in one
/// line: the two totals, Bing's share, and the phrases where that share is
/// highest, which is where Bing's audience (desktop, work, older) differs
/// from Google's. Hidden when the run has no Bing numbers at all.
#[component]
fn BingStrip(items: Vec<Suggestion>, country: String) -> impl IntoView {
    let with: Vec<&Suggestion> = items
        .iter()
        .filter(|s| s.bing_volume.is_some() && s.search_volume.is_some())
        .collect();
    if with.is_empty() {
        return ().into_any();
    }
    let google: i64 = with.iter().filter_map(|s| s.search_volume).sum();
    let bing: i64 = with.iter().filter_map(|s| s.bing_volume).sum();
    let n_bing = with
        .iter()
        .filter(|s| s.bing_volume.unwrap_or(0) > 0)
        .count();
    let share = if google > 0 {
        bing as f64 / google as f64 * 100.0
    } else {
        0.0
    };

    // Phrases where Bing is an unusually large share of Google. A floor on
    // both counts, else a phrase with 10 Google and 10 Bing searches "wins"
    // at 100% and says nothing.
    let mut skew: Vec<(Suggestion, f64)> = with
        .iter()
        .filter(|s| s.search_volume.unwrap_or(0) >= 100 && s.bing_volume.unwrap_or(0) >= 50)
        .map(|s| {
            (
                (*s).clone(),
                s.bing_volume.unwrap_or(0) as f64 / s.search_volume.unwrap_or(1) as f64 * 100.0,
            )
        })
        .collect();
    skew.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    skew.truncate(6);
    let n_with = with.len();
    let open = RwSignal::new(false);

    view! {
        <section class="bing-strip">
            <div class="bing-totals">
                <span class="bing-head">"Google vs Bing"</span>
                <span class="bing-num">
                    <b>{format_volume(google)}</b> " Google"
                </span>
                <span class="bing-num">
                    <b>{format_volume(bing)}</b> " Bing"
                </span>
                <span class="bing-share" title="Bing searches as a share of Google searches, summed over every phrase">
                    {format!("Bing is {share:.1}% of Google here")}
                </span>
                <span class="hint">
                    {format!("{n_bing} of {n_with} phrases have any Bing searches, {}",
                             country.to_uppercase())}
                </span>
                {(!skew.is_empty()).then(|| view! {
                    <button class="cluster-toggle" on:click=move |_| open.update(|o| *o = !*o)>
                        {move || if open.get() { "hide" } else { "where Bing is strongest" }}
                    </button>
                })}
            </div>
            {move || open.get().then(|| view! {
                <ul class="q-list bing-skew">
                    {skew.iter().map(|(s, pct)| view! {
                        <li>
                            {s.text.clone()}
                            <span class="vol">{format_volume(s.search_volume.unwrap_or(0))} " Google"</span>
                            <span class="vol bing">{format_volume(s.bing_volume.unwrap_or(0))} " Bing"</span>
                            <span class="vol share">{format!("{pct:.0}%")}</span>
                        </li>
                    }).collect_view()}
                </ul>
            })}
        </section>
    }
    .into_any()
}

/// A small brain button that reads the section and says what to do.
///
/// The icon sits in the section's heading. Clicking it asks the model to
/// read figures this app measured, never the page: the facts are assembled
/// server-side from the same tables the section renders, and shown under
/// "what the model was given" so the reading can be checked rather than
/// believed.
#[component]
fn Summarise(kind: &'static str, #[prop(optional)] search_id: Option<String>) -> impl IntoView {
    let run = ServerAction::<SummariseSection>::new();
    let sid = search_id.clone().unwrap_or_default();
    let sid_for_resource = sid.clone();
    let cached = Resource::new(
        move || (sid_for_resource.clone(), run.version().get()),
        move |(id, _)| async move {
            // Reading the cache must not create one: refresh false, and the
            // error when nothing is stored is the normal case, not a fault.
            summarise_section(kind.to_string(), Some(id), Some(false))
                .await
                .ok()
        },
    );
    let show_facts = RwSignal::new(false);

    view! {
        <span class="summarise">
            <ActionForm action=run attr:class="summarise-form">
                <input type="hidden" name="kind" value=kind/>
                <input type="hidden" name="search_id" value=sid/>
                <input type="hidden" name="refresh" value="true"/>
                <button type="submit" class="brain" disabled=move || run.pending().get()
                        title="Read this section and say what to do about it">
                    {move || if run.pending().get() { "thinking..." } else { "AI reading" }}
                </button>
            </ActionForm>
        </span>
        {move || run.value().get().and_then(|r| r.err()).map(|e| view! {
            <p class="error">{e.to_string()}</p>
        })}
        <Suspense fallback=|| ()>
            {move || {
                let fresh = run.value().get().and_then(|r| r.ok());
                let stored = cached.get().flatten();
                fresh.or(stored).map(|sum| {
                    let facts = sum.facts.clone();
                    view! {
                        <div class="ai-summary">
                            <div class="ai-summary-body" inner_html=crate::markdown::to_html(&sum.summary)></div>
                            <p class="hint">
                                {format!("{} · {}", sum.model, sum.created_at)}
                                " · "
                                <button class="cluster-toggle" on:click=move |_| show_facts.update(|f| *f = !*f)>
                                    {move || if show_facts.get() { "hide the data" } else { "what the model was given" }}
                                </button>
                            </p>
                            {move || show_facts.get().then(|| view! {
                                <pre class="ai-facts">{facts.clone()}</pre>
                            })}
                        </div>
                    }
                })
            }}
        </Suspense>
    }
}

/// Published pages and whether the work paid off.
///
/// The app stops at the draft; this is what happens after. A page, the
/// phrases it was written for, its position, and whether the assistant
/// cites it. Checked weekly by the same loop that runs the watches.
#[component]
fn PagesPage() -> impl IntoView {
    let track = ServerAction::<TrackPage>::new();
    let check = ServerAction::<CheckTrackedPage>::new();
    let toggle = ServerAction::<UntrackPage>::new();
    let pages = Resource::new(
        move || {
            (
                track.version().get(),
                check.version().get(),
                toggle.version().get(),
            )
        },
        |_| list_tracked_pages(),
    );

    view! {
        <section class="tp-hero">
            <h1>"Published pages"</h1>
            <p class="sub">
                "Where a published page ranks for the phrases it was written for, and whether \
                 the assistant cites it. Checked weekly or on demand, about $0.02 a check."
            </p>
        </section>

        <div class="tp-grid">
            <div class="tp-main">
                <Transition fallback=|| ()>
                    {move || pages.get().and_then(|r| r.ok()).map(|list| {
                        if list.is_empty() {
                            return view! {
                                <p class="tp-empty">"No pages tracked yet. Add one after you publish."</p>
                            }.into_any();
                        }
                        list.into_iter().map(|p| view! {
                            <PageCard page=p check=check toggle=toggle/>
                        }).collect_view().into_any()
                    })}
                </Transition>
                {move || check.value().get().and_then(|r| r.err()).map(|e| view! {
                    <p class="error">{e.to_string()}</p>
                })}

                <ActionForm action=track attr:class="tp-add">
                    <h2>"Track a page"</h2>
                    <div class="tp-add-row">
                        <label class="tp-field tp-field-url">
                            <span>"Page URL"</span>
                            <input type="url" name="url" placeholder="https://yoursite.pl/the-article"
                                   autocomplete="off" required/>
                        </label>
                        <label class="tp-field">
                            <span>"Topic it was written for"</span>
                            <input type="text" name="topic" placeholder="kredyt hipoteczny"
                                   autocomplete="off" required/>
                        </label>
                    </div>
                    <label class="tp-field">
                        <span>"Phrases to check " <small>"one per line, optional: the topic is used if empty"</small></span>
                        <textarea name="phrases" rows="2" placeholder="ranking kredytów hipotecznych"></textarea>
                    </label>
                    <div class="tp-add-foot">
                        <label class="tp-field tp-field-inline">
                            <span>"Market"</span>
                            <select name="market" aria-label="Market">
                                {MARKETS.iter().map(|m| view! {
                                    <option value=format!("{}-{}", m.language, m.country)
                                            selected=m.country == "pl">{m.label}</option>
                                }).collect_view()}
                            </select>
                        </label>
                        <button type="submit" class="brief-submit" disabled=move || track.pending().get()>
                            {move || if track.pending().get() { "Adding..." } else { "Track this page" }}
                        </button>
                    </div>
                    {move || track.value().get().and_then(|r| r.err()).map(|e| view! {
                        <p class="error">{e.to_string()}</p>
                    })}
                </ActionForm>
            </div>
            <aside class="start-side tp-side">
                <div class="side-block">
                    <h3 class="side-label">"AI reading"</h3>
                    <Summarise kind="pages"/>
                </div>
            </aside>
        </div>
    }
}

/// One tracked page: what it is, a sentence on where it stands, the numbers
/// that sentence rests on, each phrase's position, and the checks over time.
#[component]
fn PageCard(
    page: TrackedPage,
    check: ServerAction<CheckTrackedPage>,
    toggle: ServerAction<UntrackPage>,
) -> impl IntoView {
    let p = page;
    let verdict = p.verdict();
    let movement = p.movement().filter(|m| *m != 0);
    let latest = p.latest().cloned();
    let best = latest.as_ref().and_then(|c| c.best_rank);
    let cited = latest.as_ref().and_then(|c| c.cited);
    let checked = latest.as_ref().map(|c| c.checked_at.clone()).unwrap_or_else(|| "never".into());
    let good = best.is_some_and(|r| r <= 10) || matches!(cited, Some(true)) && best.is_some();
    let lost = best.is_none() && p.checks.iter().skip(1).any(|c| c.best_rank.is_some());
    // Oldest first, so the strip reads left to right.
    let history: Vec<PageCheck> = p.checks.iter().rev().cloned().collect();
    let host = p.url
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.")
        .trim_end_matches('/')
        .to_string();
    let id = p.id.clone();
    let id_for_toggle = p.id.clone();

    view! {
        <article class="tp-card" class:off=!p.enabled>
            <header class="tp-head">
                <div class="tp-title">
                    <div class="tp-name">
                        <h2>{p.topic.clone()}</h2>
                        <span class="tp-market">{format!("{} / {}", p.country.to_uppercase(), p.language.to_uppercase())}</span>
                    </div>
                    <a class="tp-url" href=p.url.clone() target="_blank" rel="noreferrer">{host}" ↗"</a>
                </div>
                <div class="tp-actions">
                    <ActionForm action=toggle attr:class="watch-form">
                        <input type="hidden" name="page_id" value=id_for_toggle/>
                        <button type="submit" class="watch" class:on=p.enabled
                                title=if p.enabled { "Click to pause the weekly check" } else { "Click to check weekly again" }>
                            <span class="watch-dot"></span>
                            {if p.enabled { "Weekly" } else { "Paused" }}
                        </button>
                    </ActionForm>
                    <ActionForm action=check attr:class="youtube-form">
                        <input type="hidden" name="page_id" value=id/>
                        <button type="submit" class="tp-btn" disabled=move || check.pending().get()>
                            {move || if check.pending().get() { "Checking..." } else { "Check now" }}
                        </button>
                    </ActionForm>
                </div>
            </header>

            <p class="tp-verdict" class:good=good class:lost=lost>{verdict}</p>

            <div class="tp-stats">
                <div class="tp-stat">
                    <span>"Best position"</span>
                    <b>
                        {best.map(|r| format!("#{r}")).unwrap_or_else(|| "–".into())}
                        {movement.map(|m| {
                            let better = m < 0;
                            view! {
                                <small class=if better { "trend up" } else { "trend down" }>
                                    {if better { format!("▲ {}", -m) } else { format!("▼ {m}") }}
                                </small>
                            }
                        })}
                    </b>
                    <small>{if best.is_some() { "of the top 100" } else { "not in the top 100" }}</small>
                </div>
                <div class="tp-stat">
                    <span>"Cited by the assistant"</span>
                    <b class:yes=matches!(cited, Some(true))>
                        {match cited { Some(true) => "Yes", Some(false) => "No", None => "–" }}
                    </b>
                    <small>"Perplexity"</small>
                </div>
                <div class="tp-stat">
                    <span>"Last checked"</span>
                    <b class="tp-stat-text">{checked}</b>
                    <small>{format!("{} checks so far", p.checks.len())}</small>
                </div>
            </div>

            {latest.map(|c| view! {
                <div class="tp-section">
                    <h3>"Phrases"</h3>
                    <ul class="tp-phrases">
                        {c.ranks.into_iter().map(|r| view! {
                            <li>
                                <span>{r.phrase}</span>
                                {match r.rank {
                                    Some(v) => view! { <b class:top=v <= 10>{format!("#{v}")}</b> }.into_any(),
                                    None => view! { <em>"not in top 100"</em> }.into_any(),
                                }}
                            </li>
                        }).collect_view()}
                    </ul>
                </div>
            })}

            {(history.len() > 1).then(|| view! {
                <div class="tp-section">
                    <h3>"History" <small>"best position at each check, oldest first"</small></h3>
                    <ol class="tp-history">
                        {history.into_iter().map(|c| {
                            let ranked = c.best_rank.is_some();
                            view! {
                                <li class:miss=!ranked title=c.checked_at.clone()>
                                    <b>{c.best_rank.map(|r| format!("#{r}")).unwrap_or_else(|| "–".into())}</b>
                                    <span class="tp-cited" class:on=matches!(c.cited, Some(true))>
                                        {if matches!(c.cited, Some(true)) { "[cited]" } else { "not cited" }}
                                    </span>
                                    <small>{c.checked_at.clone()}</small>
                                </li>
                            }
                        }).collect_view()}
                    </ol>
                </div>
            })}
        </article>
    }
}

/// What to write first: every signal in the run, reduced to an order./// What to write first: every signal in the run, reduced to an order.
///
/// The page accumulated seven numbers per phrase and told nobody what to do
/// with them. This ranks the topics by demand, how contested they are, how
/// question-shaped, and where the trend points, and says in a sentence why
/// each sits where it does. Every part is measured; the weighting is a
/// judgement, which is why the reason is spelled out rather than hidden
/// behind a score out of a hundred.
#[component]
fn Priorities(seed: String, items: Vec<Suggestion>, market: String, search_id: String) -> impl IntoView {
    let clusters = crate::aeo::cluster(&seed, &items);
    let ranked = crate::aeo::rank(&clusters);
    if ranked.len() < 2 {
        return view! { <BriefBar id=search_id market=market/> }.into_any();
    }
    let show_all = RwSignal::new(false);
    const PREVIEW: usize = 8;
    let n = ranked.len();

    // What is ticked here, so the sum under the lines can follow it. The
    // brief form still gathers every ticked box on the page from the DOM.
    let picked = RwSignal::new(vec![false; n]);
    let volumes = StoredValue::new(ranked.iter().map(|p| p.volume).collect::<Vec<_>>());
    let comps = StoredValue::new(ranked.iter().map(|p| p.competition).collect::<Vec<_>>());
    let picked_n = move || picked.with(|v| v.iter().filter(|x| **x).count());
    let demand = move || {
        picked.with(|v| {
            volumes.with_value(|vol| {
                v.iter()
                    .zip(vol)
                    .filter(|(on, _)| **on)
                    .map(|(_, x)| *x)
                    .sum::<i64>()
            })
        })
    };
    let bidding = move || {
        picked.with(|v| {
            comps.with_value(|c| {
                let xs: Vec<i32> = v
                    .iter()
                    .zip(c)
                    .filter(|(on, _)| **on)
                    .filter_map(|(_, x)| *x)
                    .collect();
                match (xs.iter().min(), xs.iter().max()) {
                    (Some(lo), Some(hi)) if lo == hi => format!("{lo} / 100"),
                    (Some(lo), Some(hi)) => format!("{lo}–{hi} / 100"),
                    _ => "–".to_string(),
                }
            })
        })
    };

    view! {
        <section class="priorities" id="start">
            <div class="start-card">
                <div class="start-head">
                    <h2>"Where to start"</h2>
                    <span class="count" title="Ordered by how much of this run's demand a topic carries, \
                        how contested it is, how often it is asked as a question, and which way it is \
                        moving. Tick a topic to brief it.">
                        {format!("{n} topics, by opportunity")}
                    </span>
                </div>
                <div class="lines">
                    {ranked.into_iter().enumerate().map(|(i, p)| {
                        let hidden = move || i >= PREVIEW && !show_all.get();
                        let fmt = p.format.label();
                        // One signal per line, the strongest: rising, asked, then bidding.
                        let rising = p.trend.filter(|t| *t >= 20);
                        let falling = p.trend.filter(|t| *t <= -20);
                        let signal = if let Some(t) = rising {
                            Some(view! { <span class="up">{format!("+{}% YoY", group_thousands(t as i64))}</span> }.into_any())
                        } else if p.asked > 0 {
                            Some(view! { <span>{format!("{} asked", format_volume(p.asked))}</span> }.into_any())
                        } else if let Some(c) = p.competition {
                            Some(view! { <span>{format!("Bidding {c}/100")}</span> }.into_any())
                        } else {
                            falling.map(|t| view! { <span>{format!("{}% YoY", group_thousands(t as i64))}</span> }.into_any())
                        };
                        view! {
                            <label class="line" class:hidden-item=hidden title=p.why.clone()>
                                <input type="checkbox" class="pick" value=p.topic.clone()
                                       aria-label="pick this topic for a content brief"
                                       on:change=move |ev| {
                                           let on = event_target_checked(&ev);
                                           picked.update(|v| v[i] = on);
                                       }/>
                                <span class="line-main">
                                    <span class="line-name">{p.topic.clone()}</span>
                                    <span class="line-meta">
                                        <span>{fmt}</span>
                                        {signal}
                                    </span>
                                </span>
                                <span class="line-vol"><b>{format_volume(p.volume)}</b></span>
                            </label>
                        }
                    }).collect_view()}
                </div>
                {(n > PREVIEW).then(|| view! {
                    <button type="button" class="expand" on:click=move |_| show_all.update(|s| *s = !*s)>
                        {move || if show_all.get() { "Show fewer".to_string() }
                                 else { format!("+{} more topics", n - PREVIEW) }}
                    </button>
                })}
                <div class="start-foot">
                    <div class="start-total">
                        {move || if picked_n() == 0 {
                            view! { <span class="start-empty">"Tick topics to brief them"</span> }.into_any()
                        } else {
                            view! {
                                <b>{format_volume(demand())}</b>
                                <span>{format!("searches a month · {} of {n} topics · bidding {}", picked_n(), bidding())}</span>
                            }.into_any()
                        }}
                    </div>
                    <BriefBar id=search_id market=market/>
                </div>
            </div>
        </section>
    }
    .into_any()
}

/// Repeat the answer-engine check on the watch's schedule.
///
/// Hangs off the existing watch rather than inventing a second schedule:
/// a topic worth re-researching is the topic worth re-asking, and one
/// citation count is a snapshot while six are a trend.
#[component]
fn AskAiToggle(id: String) -> impl IntoView {
    let toggle = ServerAction::<ToggleAskAi>::new();
    let id_for_status = id.clone();
    let status = Resource::new(
        move || (id_for_status.clone(), toggle.version().get()),
        |(id, _)| ask_ai_status(id),
    );
    view! {
        <ActionForm action=toggle attr:class="watch-form">
            <input type="hidden" name="search_id" value=id/>
            <Suspense fallback=|| ()>
                {move || {
                    let on = status.get().and_then(|r| r.ok()).flatten().unwrap_or(false);
                    view! {
                        <button type="submit" class="watch" class:on=on
                                disabled=move || toggle.pending().get()
                                title="Re-ask only the stored approved prompt set, never unsaved edits">
                            <span class="watch-dot"></span>
                            {if on { "Approved set re-asked with the watch" } else { "Schedule the approved set" }}
                        </button>
                    }
                }}
            </Suspense>
        </ActionForm>
        {move || toggle.value().get().and_then(|r| r.err()).map(|e| view! {
            <p class="hint">{e.to_string()}</p>
        })}
    }
}

#[component]
fn PromptPicker(id: String, run: ServerAction<AskAnswerEngine>) -> impl IntoView {
    let lookup_id = id.clone();
    let id = StoredValue::new(id);
    let data = Resource::new(move || lookup_id.clone(), prompt_candidates);
    view! {
        <Suspense fallback=|| view! { <p>"Loading prompt discovery..."</p> }>
            {move || data.get().map(|result| match result {
                Ok(discovery) => view! { <PromptSelection id=id.get_value() discovery run/> }.into_any(),
                Err(error) => view! { <p class="error">{error.to_string()}</p> }.into_any(),
            })}
        </Suspense>
    }
}

#[component]
fn PromptSelection(
    id: String,
    discovery: Discovery,
    run: ServerAction<AskAnswerEngine>,
) -> impl IntoView {
    let approve = ServerAction::<ApprovePrompts>::new();
    let suggestion = recommended(&discovery.candidates);
    let filter = RwSignal::new(String::new());
    let filter_candidates = StoredValue::new(discovery.candidates.clone());
    let selected = RwSignal::new(if discovery.approved.is_empty() {
        suggestion.clone()
    } else {
        discovery.approved.clone()
    });
    let approved = RwSignal::new(discovery.approved);
    let matches_approval = Memo::new(move |_| {
        crate::prompt_discovery::matches_approved(&selected.get(), &approved.get())
    });
    Effect::new(move |_| {
        if let Some(Ok(saved)) = approve.value().get() {
            approved.set(saved);
        }
    });
    let id_for_toggle = id.clone();
    let approval_id = id.clone();
    view! {
        <div class="prompt-discovery">
        <h3>"Discover and approve prompts"</h3>
        <p class="hint">"Questions, comparisons and recommendations from this search, ranked by how often they are asked. Pick up to 20."</p>
        <details class="how">
            <summary>"How prompts are picked"</summary>
            <p class="hint">"Taken from this search only, no AI-generated suggestions. Duplicates merge case, spacing, trailing question marks, versus/vs spellings, and exact English ‘how much does X cost’ / ‘what is the price of X’ templates. "
                "Intent labels are keyword heuristics. Recommendations rotate across intents, up to 20. Within each intent, rank by Asked, then Google, then Bing, then alphabetically. Known zero ranks above unknown. For merged observations each metric uses its highest observed value, never a sum."
            </p>
            <p class="hint">"Google and Bing are monthly searches. Asked is DataForSEO's PAA-derived relative signal, not AI query counts. Unknown stays unknown, and the metrics are never added together."</p>
        </details>
        <fieldset disabled=move || approve.pending().get() || run.pending().get()>
            <legend>"Choose 1 to 20 prompts"</legend>
            <label>"Filter candidates"
                <input type="search" placeholder="Filter prompts or intent" aria-label="Filter prompt candidates"
                    prop:value=move || filter.get() on:input=move |ev| filter.set(event_target_value(&ev))/>
            </label>
            <p class="hint" aria-live="polite">{move || {
                let query = filter.get();
                filter_candidates.with_value(|candidates| format!("{} of {} candidates shown. Filtering does not change your selection or approval.",
                    candidates.iter().filter(|c| crate::prompt_discovery::matches_filter(c, &query)).count(), candidates.len()))
            }}</p>
            <button type="button" on:click=move |_| selected.set(suggestion.clone())>"Use balanced recommendation"</button>
            <button type="button" on:click=move |_| selected.set(approved.get()) disabled=move || approved.get().is_empty()>"Restore approved set"</button>
            <p aria-live="polite">{move || format!("{} selected / 20", selected.get().len())}</p>
            {discovery.candidates.is_empty().then(|| view! { <p class="hint">"No eligible questions, comparisons, recommendations or alternatives in this search yet."</p> })}
            <ul class="q-list">
                {discovery.candidates.into_iter().map(|candidate| {
                    let text = candidate.text.clone();
                    let checked_text = text.clone();
                    let filter_candidate = candidate.clone();
                    let visible = Memo::new(move |_| crate::prompt_discovery::matches_filter(&filter_candidate, &filter.get()));
                    let (asked, google, bing) = crate::prompt_discovery::metrics(&candidate);
                    let metric_text = |v: Option<i64>| v.map(|n| n.to_string()).unwrap_or_else(|| "unknown".into());
                    view! {
                        <li hidden=move || !visible.get() style:display=move || if visible.get() { "" } else { "none" }>
                            <label>
                                <input type="checkbox"
                                    prop:checked=move || selected.with(|s| s.contains(&checked_text))
                                    on:change=move |ev| {
                                        let checked = event_target_checked(&ev);
                                        selected.update(|s| {
                                            if checked && !s.contains(&text) { s.push(text.clone()); }
                                            else if !checked { s.retain(|v| v != &text); }
                                        });
                                    }/>
                                {candidate.text.clone()} " · " {candidate.intent}
                            </label>
                            <span class="hint">{format!("Asked: {} · Google: {} · Bing: {}", metric_text(asked), metric_text(google), metric_text(bing))}</span>
                            <details>
                                <summary>{match candidate.provenance.len() { 1 => "1 source".to_string(), n => format!("{n} sources") }}</summary>
                                <ul>
                                    {candidate.provenance.into_iter().map(|p| view! {
                                        <li>
                                            <a href=format!("/search/{}", p.search_id)>{format!("{} / {} · {}", p.provider, p.source, p.collected_at)}</a>
                                            {format!(" · Original: {} · Category: {} · Modifier: {} · Google: {} · Bing: {} · Asked: {}",
                                                p.original, p.category, p.modifier,
                                                p.google_volume.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into()),
                                                p.bing_volume.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into()),
                                                p.asked_signal.map(|v| v.to_string()).unwrap_or_else(|| "unknown".into()))}
                                        </li>
                                    }).collect_view()}
                                </ul>
                            </details>
                        </li>
                    }
                }).collect_view()}
            </ul>
            <ActionForm action=approve>
                <input type="hidden" name="search_id" value=approval_id/>
                <input type="hidden" name="prompts" value=move || serde_json::to_string(&selected.get()).unwrap_or_default()/>
                <button type="submit" class="brief-submit" disabled=move || { matches_approval.get() || selected.get().is_empty() || selected.get().len() > 20 }>
                    {move || if approve.pending().get() { "Saving approval..." } else { "Approve this prompt set" }}
                </button>
            </ActionForm>
        </fieldset>
        {move || approve.value().get().and_then(|v| v.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}
        <p class="hint" aria-live="polite">{move || if matches_approval.get() {
            "Approved. On-demand and scheduled runs use exactly this stored set, even after new searches."
        } else {
            "This selection is not approved. Approve it before running. Unsaved edits do not replace the previously approved schedule."
        }}</p>
        <ActionForm action=run attr:class="youtube-form">
            <input type="hidden" name="search_id" value=id/>
            <button type="submit" class="brief-submit" disabled=move || !matches_approval.get() || approve.pending().get() || run.pending().get()>
                {move || if run.pending().get() { "Asking approved prompts...".to_string() }
                    else { format!("Ask {} approved prompts", approved.get().len()) }}
            </button>
        </ActionForm>
        <AskAiToggle id=id_for_toggle/>
        </div>
    }
}

/// What the answer engine says about this topic, and who it cites.
///
/// Everything else on this page measures Google. This measures the thing
/// people increasingly ask instead: real questions put to Perplexity,
/// with the sources its answers lean on. The number that matters is how
/// many of those questions mention your site, and who is mentioned in the
/// ones that do not.
#[component]
fn AnswerEngine(id: String) -> impl IntoView {
    let run = ServerAction::<AskAnswerEngine>::new();
    let id_for_summary = id.clone();
    let id_for_status = id.clone();
    let runs = Resource::new(
        move || (id_for_status.clone(), run.version().get()),
        |(id, _)| ai_answer_runs(id),
    );
    let open = RwSignal::new(None::<String>);

    view! {
        <section class="answer-engine" id="ai-answers">
            <h2>
                "Ask the answer engine" <span class="count">"Perplexity"</span>
                <Summarise kind="answers" search_id=id_for_summary/>
            </h2>
            <p class="hint">"Approve a reproducible prompt set first. Running it sends paid requests to Perplexity through DataForSEO and records citations."</p>
            <PromptPicker id run/>
            {move || run.value().get().and_then(|r| r.err()).map(|e| view! {
                <p class="error">{e.to_string()}</p>
            })}
            <Suspense fallback=|| ()>
                {move || runs.get().and_then(|r| r.ok()).filter(|l| l.len() > 1).map(|l| {
                    // Oldest first, so the series reads left to right.
                    let mut hist: Vec<(String, usize, usize)> = l.iter()
                        .map(|r| (r.created_at.clone(), r.hits(), r.answers.len()))
                        .collect();
                    hist.reverse();
                    view! {
                        <div class="ai-history">
                            <span class="hint">"Cited in:"</span>
                            {hist.into_iter().map(|(when, hits, total)| view! {
                                <span class="ai-point" class:zero=hits == 0 title=when>
                                    {format!("{hits}/{total}")}
                                </span>
                            }).collect_view()}
                        </div>
                    }
                })}
                {move || runs.get().and_then(|r| r.ok()).and_then(|l| l.into_iter().next()).map(|r| {
                    let total = r.answers.len();
                    let hits = r.hits();
                    let board = r.leaderboard();
                    let open_qs = r.open_questions().len();
                    let regulars = r.regulars();
                    let domain = r.domain.clone();
                    let headline = if domain.is_empty() {
                        "Set your site in the header to see how often you are cited.".to_string()
                    } else if hits == 0 {
                        format!("{domain} is cited in none of the {total} answers.")
                    } else {
                        format!("{domain} is cited in {hits} of {total} answers.")
                    };
                    view! {
                        <p class="advice-headline">{headline}</p>
                        <div class="yt-grid">
                            <div class="yt-card">
                                <h3>"Who the assistant cites" <span class="count">{board.len()}</span></h3>
                                <p class="hint">{format!("Across {total} answers. This is the source list to beat.")}</p>
                                <ul class="q-list">
                                    {board.iter().take(12).map(|(d, n)| {
                                        let mine = !domain.is_empty() && d == &domain;
                                        let pct = (*n as f64 / total.max(1) as f64 * 100.0).round() as i64;
                                        view! {
                                            <li class:mine=mine>
                                                <a href=format!("https://{d}") target="_blank" rel="noreferrer">{d.clone()}</a>
                                                <span class="num">
                                                    <span class="bar" style=format!("--w:{pct}%")></span>
                                                    {format!("{n}/{total}")}
                                                </span>
                                            </li>
                                        }
                                    }).collect_view()}
                                </ul>
                            </div>
                            <div class="yt-card">
                                <h3>"Thinnest coverage" <span class="count">{open_qs}</span></h3>
                                <p class="hint">
                                    {if regulars.is_empty() {
                                        "No site is cited in half the answers: the topic has no \
                                         established source at all.".to_string()
                                    } else {
                                        format!(
                                            "{} answer most of this topic. These are the questions \
                                             they show up in least, so a page has the most room here.",
                                            regulars.join(", ")
                                        )
                                    }}
                                </p>
                                <ul class="q-list">
                                    {r.open_questions().iter().take(10).map(|a| view! {
                                        <li>{a.question.clone()}</li>
                                    }).collect_view()}
                                </ul>
                            </div>
                        </div>
                        <table class="intent-table">
                            <thead><tr>
                                <th>"Question"</th>
                                <th class="num">"You"</th>
                                <th>"Cited"</th>
                            </tr></thead>
                            <tbody>
                                {r.answers.iter().map(|a| {
                                    let q = a.question.clone();
                                    let q_toggle = q.clone();
                                    let q_open = q.clone();
                                    let answer = a.answer.clone();
                                    let urls = a.urls.clone();
                                    let cited = a.cited;
                                    let rank = a.cited_rank;
                                    let doms = a.domains.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
                                    view! {
                                        <tr>
                                            <td>
                                                <button class="cluster-toggle" on:click=move |_| open.update(|o| {
                                                    *o = if o.as_deref() == Some(&q_toggle) { None }
                                                         else { Some(q_toggle.clone()) };
                                                })>{q.clone()}</button>
                                            </td>
                                            <td class="num">
                                                {match (cited, rank) {
                                                    (true, Some(r)) => view! { <span class="tag tag-transactional">{format!("#{r}")}</span> }.into_any(),
                                                    _ => view! { <span class="comp">"-"</span> }.into_any(),
                                                }}
                                            </td>
                                            <td class="gap-url">{doms}</td>
                                        </tr>
                                        {move || (open.get().as_deref() == Some(&q_open)).then(|| view! {
                                            <tr class="appetite-detail"><td colspan="3">
                                                <div class="answer-text">{answer.clone()}</div>
                                                <ul class="q-list">
                                                    {urls.iter().map(|u| view! {
                                                        <li><a href=u.clone() target="_blank" rel="noreferrer">{u.clone()}</a></li>
                                                    }).collect_view()}
                                                </ul>
                                            </td></tr>
                                        })}
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                        <p class="hint">{format!("Asked {} via {}.", r.created_at, r.model)}</p>
                    }
                })}
            </Suspense>
        </section>
    }
}

/// The topic on YouTube, from Google Trends, on demand./// The topic on YouTube, from Google Trends, on demand.
///
/// Hidden behind a button because it costs money (~$0.02) and answers one
/// question: is this a video topic. The answer is the seed's YouTube index
/// next to its web index, both as twelve-month shapes, and the queries
/// YouTube itself relates to it, which is where the long tail shows up on
/// YouTube: ranked, never counted.
#[component]
fn YoutubeSection(id: String, keyword: String, phrases: Vec<String>) -> impl IntoView {
    let run = ServerAction::<YoutubeCheckRun>::new();
    let id_for_appetite = id.clone();
    let id_for_summary = id.clone();
    let id_for_status = id.clone();
    let status = Resource::new(
        move || (id_for_status.clone(), run.version().get()),
        |(id, _)| youtube_status(id),
    );

    view! {
        <section class="youtube" id="youtube">
            <h2>
                "On YouTube " <span class="count">"Google Trends"</span>
                <Summarise kind="youtube" search_id=id_for_summary/>
            </h2>
            <p class="hint">
                "YouTube publishes no search volume. Google Trends is the one first-party \
                 signal of what people search there: an index, not a count. Enough to say \
                 whether \""{keyword.clone()}"\" is a video topic, and which angles YouTube \
                 itself relates to it. Two Trends calls, about $0.02."
            </p>
            <ActionForm action=run attr:class="youtube-form">
                <input type="hidden" name="search_id" value=id.clone()/>
                <Suspense fallback=|| ()>
                    {move || {
                        let has = status.get().and_then(|r| r.ok()).flatten().is_some();
                        view! {
                            <button type="submit" class="brief-submit" disabled=move || run.pending().get()>
                                {move || if run.pending().get() { "Asking Trends...".to_string() }
                                         else if has { "Check again".to_string() }
                                         else { "Check YouTube".to_string() }}
                            </button>
                        }
                    }}
                </Suspense>
            </ActionForm>
            {move || run.value().get().and_then(|r| r.err()).map(|e| view! {
                <p class="error">{e.to_string()}</p>
            })}
            <Suspense fallback=|| ()>
                {move || status.get().and_then(|r| r.ok()).flatten().map(|c| view! {
                    <YoutubeCheckView check=c/>
                })}
            </Suspense>
            <YoutubeAppetiteView id=id_for_appetite phrases=phrases/>
        </section>
    }
}

/// What already gets watched: the top ten videos' views for the seed and
/// the biggest topics.
///
/// Not a search volume, and the copy says so: most views on a video come
/// from recommendations, not the search box. What it answers is whether a
/// video on this topic has an audience at all, and whether that audience
/// is already served by fresh videos or by three-year-old ones.
#[component]
fn YoutubeAppetiteView(id: String, phrases: Vec<String>) -> impl IntoView {
    let run = ServerAction::<YoutubeAppetiteRun>::new();
    let id_for_status = id.clone();
    let status = Resource::new(
        move || (id_for_status.clone(), run.version().get()),
        |(id, _)| youtube_appetite_status(id),
    );
    let n = phrases.len();
    let open = RwSignal::new(None::<String>);

    view! {
        <div class="yt-appetite">
            <h3>"What gets watched" <span class="count">{format!("seed + {} topics", n.saturating_sub(1))}</span></h3>
            <p class="hint">
                "The views of the top ten videos YouTube ranks for each phrase. Audience and \
                 supply, not searches: most views come from recommendations. It says whether a \
                 video on the topic has anyone to watch it, and how fresh the videos serving \
                 them are. About $0.002 a phrase."
            </p>
            <ActionForm action=run attr:class="youtube-form">
                <input type="hidden" name="search_id" value=id.clone()/>
                <input type="hidden" name="phrases" value=phrases.join("\n")/>
                <Suspense fallback=|| ()>
                    {move || {
                        let has = status.get().and_then(|r| r.ok()).is_some_and(|l| !l.is_empty());
                        view! {
                            <button type="submit" class="brief-submit" disabled=move || run.pending().get()>
                                {move || if run.pending().get() { "Asking YouTube...".to_string() }
                                         else if has { "Check again".to_string() }
                                         else { format!("Check {n} phrases") }}
                            </button>
                        }
                    }}
                </Suspense>
            </ActionForm>
            {move || run.value().get().and_then(|r| r.err()).map(|e| view! {
                <p class="error">{e.to_string()}</p>
            })}
            <Suspense fallback=|| ()>
                {move || status.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|rows| {
                    let max = rows.iter().map(|r| r.views_top10).max().unwrap_or(1).max(1);
                    view! {
                        <table class="intent-table appetite-table">
                            <thead><tr>
                                <th>"Phrase"</th>
                                <th class="num" title="Summed views of the top ten videos">"Views, top 10"</th>
                                <th class="num" title="Median views of the top ten; one viral video should not carry a topic">"Median"</th>
                                <th class="num" title="Of the top ten, how many were published within the last year">"Fresh"</th>
                                <th>"Read"</th>
                            </tr></thead>
                            <tbody>
                                {rows.into_iter().map(|r| {
                                    let phrase = r.phrase.clone();
                                    let phrase_for_toggle = phrase.clone();
                                    let phrase_for_open = phrase.clone();
                                    let pct = (r.views_top10 as f64 / max as f64 * 100.0).round() as i64;
                                    // Settled: old videos hold the top; a new one must beat
                                    // years of accumulated views. Contested: fresh videos
                                    // rank, so a new one can too. Empty: nobody watches.
                                    let n_top = r.top.len() as i32;
                                    let read = if n_top == 0 {
                                        "nothing but clips"
                                    } else if r.views_median < 2_000 {
                                        "small audience"
                                    } else if r.fresh * 10 >= n_top * 6 {
                                        "contested, fresh videos rank"
                                    } else if r.fresh * 10 <= n_top * 2 {
                                        "settled, old videos hold it"
                                    } else {
                                        "open"
                                    };
                                    let top = r.top.clone();
                                    view! {
                                        <tr>
                                            <td>
                                                <button class="cluster-toggle" on:click=move |_| open.update(|o| {
                                                    *o = if o.as_deref() == Some(&phrase_for_toggle) { None }
                                                         else { Some(phrase_for_toggle.clone()) };
                                                })>{phrase.clone()}</button>
                                            </td>
                                            <td class="num">
                                                <span class="bar" style=format!("--w:{pct}%")></span>
                                                {format_volume(r.views_top10)}
                                            </td>
                                            <td class="num">{format_volume(r.views_median)}</td>
                                            <td class="num">{format!("{}/{}", r.fresh, r.top.len())}</td>
                                            <td>
                                                {read}
                                                {(r.ads_dropped > 0).then(|| view! {
                                                    <span class="hint" title="Clips under a minute, dropped: adverts with bought views, not an audience">
                                                        {format!(" · {} clips dropped", r.ads_dropped)}
                                                    </span>
                                                })}
                                            </td>
                                        </tr>
                                        {move || (open.get().as_deref() == Some(&phrase_for_open)).then(|| view! {
                                            <tr class="appetite-detail"><td colspan="5">
                                                <ul class="q-list">
                                                    {top.iter().map(|v| view! {
                                                        <li>
                                                            <a href=v.url.clone() target="_blank" rel="noreferrer">{v.title.clone()}</a>
                                                            <span class="vol">{format!("{} · {} · {}", v.channel, format_volume(v.views), v.age)}</span>
                                                        </li>
                                                    }).collect_view()}
                                                </ul>
                                            </td></tr>
                                        })}
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    }
                })}
            </Suspense>
        </div>
    }
}

#[component]
fn YoutubeCheckView(check: YoutubeCheck) -> impl IntoView {
    let yt_mean = check.youtube_mean();
    let web_mean = check.web_mean();
    let zero = check.youtube_zero_weeks();
    let weeks = check.weekly.len();
    let yt_q = check.youtube_quarter_change();
    let web_q = check.web_quarter_change();
    let yt_vals: Vec<i64> = check.weekly.iter().map(|p| p.v).collect();
    let web_vals: Vec<i64> = check.weekly_web.iter().map(|p| p.v).collect();

    // Trends scales each property to its own 100, so the two means are not
    // comparable as sizes. What they do tell is steadiness: a topic people
    // search for every week scores a high mean; a topic that spikes and dies
    // scores low with many silent weeks.
    // The first live run scored "kredyt hipoteczny" mean 47 and the verdict
    // said "every week of the year", while the chart under it showed a zero
    // every other week. The mean is dragged up by the loud weeks; the count of
    // silent weeks is what says how steady the interest is.
    let verdict = if weeks == 0 {
        "Trends returned nothing for this phrase.".to_string()
    } else if zero == 0 {
        "Searched on YouTube every week of the year. A video topic.".to_string()
    } else if zero * 2 > weeks {
        format!(
            "Mostly silent on YouTube: {zero} of {weeks} weeks had no measurable searches. \
             Not a video topic, or only around news."
        )
    } else {
        format!(
            "Searched on YouTube in {} of {weeks} weeks, in bursts. A video can work; the \
             related queries below say which angle.",
            weeks - zero
        )
    };
    let pct = |v: Option<i64>| match v {
        Some(v) if v > 0 => format!("+{v}%"),
        Some(v) => format!("{v}%"),
        None => "n/a".to_string(),
    };
    let breakout = |v: i64| {
        if v >= 5000 {
            "breakout".to_string()
        } else {
            format!("+{v}%")
        }
    };

    view! {
        <p class="advice-headline">{verdict}</p>
        <div class="yt-grid">
            <div class="yt-card">
                <h3>"YouTube" <span class="count">"12 months"</span></h3>
                <TrendChart values=yt_vals/>
                <p class="hint">
                    {format!("Mean index {yt_mean:.0}, last quarter {} vs the one before.", pct(yt_q))}
                </p>
            </div>
            <div class="yt-card">
                <h3>"Google search" <span class="count">"same weeks"</span></h3>
                <TrendChart values=web_vals/>
                <p class="hint">
                    {format!("Mean index {web_mean:.0}, last quarter {} vs the one before.", pct(web_q))}
                </p>
            </div>
        </div>
        {(!check.top.is_empty() || !check.rising.is_empty()).then(|| view! {
            <div class="yt-grid">
                {(check.rising.is_empty() && !check.top.is_empty()).then(|| view! {
                    <p class="hint yt-note">"Nothing rising: no related query grew markedly against last year."</p>
                })}
                <div class="yt-card">
                    <h3>"Top related on YouTube" <span class="count">{check.top.len()}</span></h3>
                    <p class="hint">"What YouTube searchers of this topic also search, loudest first. Index 100 is the loudest."</p>
                    <ul class="q-list">
                        {check.top.iter().map(|q| view! {
                            <li>{q.query.clone()} <span class="vol">{format!("{}", q.value)}</span></li>
                        }).collect_view()}
                    </ul>
                </div>
                {(!check.rising.is_empty()).then(|| view! {
                <div class="yt-card">
                    <h3>"Rising on YouTube" <span class="count">{check.rising.len()}</span></h3>
                    <p class="hint">"Growing fastest against last year. Breakout means it barely existed then."</p>
                    <ul class="q-list">
                        {check.rising.iter().map(|q| view! {
                            <li>{q.query.clone()} <span class="vol rising">{breakout(q.value)}</span></li>
                        }).collect_view()}
                    </ul>
                </div>
                })}
            </div>
        })}
        <p class="hint">{format!("Checked {}.", check.checked_at)}</p>
    }
}

/// A wider sparkline for a whole year of weekly index values.
#[component]
fn TrendChart(values: Vec<i64>) -> impl IntoView {
    if values.len() < 2 {
        return view! { <p class="empty">"no data"</p> }.into_any();
    }
    let w = 320.0;
    let h = 64.0;
    let n = (values.len() - 1) as f64;
    let points: String = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = i as f64 / n * w;
            let y = h - (*v as f64 / 100.0) * (h - 4.0) - 2.0;
            format!("{x:.1},{y:.1}")
        })
        .collect::<Vec<_>>()
        .join(" ");
    let area = format!("0,{h} {points} {w},{h}");
    view! {
        <svg class="trend-chart" viewBox=format!("0 0 {w} {h}") width="100%" height=h aria-hidden="true"
             preserveAspectRatio="none">
            <polygon points=area fill="var(--accent-soft)"/>
            <polyline points=points fill="none" stroke="var(--accent)" stroke-width="1.5"
                      stroke-linejoin="round" stroke-linecap="round"/>
        </svg>
    }
    .into_any()
}

/// Compare topics on YouTube, optionally scaled to real numbers.
#[component]
fn YoutubePage() -> impl IntoView {
    let run = ServerAction::<YoutubeCompareRun>::new();
    let history = Resource::new(move || run.version().get(), |_| list_youtube_compares());

    view! {
        <section class="hero">
            <h1>"Topics on YouTube"</h1>
            <p class="sub">
                "Which of these deserves a video. Google Trends ranks up to five topics by \
                 YouTube searches, relative to the loudest, next to the same ranking on \
                 Google search and Google's real monthly volume. A topic high on YouTube \
                 and low on Google is one people would rather watch than read."
            </p>
        </section>
        <ActionForm action=run attr:class="youtube-compare-form">
            <textarea name="topics" rows="5" class="topics-input"
                      placeholder="one topic per line, up to five\nkredyt hipoteczny\njak inwestować\nobligacje skarbowe"></textarea>
            <div class="yt-anchor">
                // Polish topics went to the US market on the first live run
                // because the first option won by default, and the numbers
                // came back plausible-looking and wrong. Default to the same
                // market as the last comparison, or Poland.
                <select name="market" class="sort-select" aria-label="Market">
                    {MARKETS.iter().map(|m| view! {
                        <option value=format!("{}-{}", m.language, m.country)
                                selected=m.country == "pl">{m.label}</option>
                    }).collect_view()}
                </select>
                <button type="submit" class="brief-submit" disabled=move || run.pending().get()>
                    {move || if run.pending().get() { "Asking Trends and Google Ads, about 30 s..." } else { "Compare on YouTube" }}
                </button>
                <span class="hint">"about $0.10: two Trends calls and Google volume"</span>
            </div>
            // The first version asked for "its monthly YouTube searches" as if
            // that were a number one could look up. It is not: YouTube Studio
            // shows low/medium/high, Google Ads counts Google, no API sells a
            // measured one. So the anchor is folded away and says so.
            <details class="yt-advanced">
                <summary>"Scale to real numbers (if you have one)"</summary>
                <p class="hint">
                    "Nobody publishes monthly YouTube searches for a phrase. If you have a \
                     figure for one of these topics from somewhere you trust (a paid tool's \
                     estimate, an agency report), enter it and the other topics scale to it. \
                     Every estimate then inherits that figure's error. Leave empty for a \
                     ranking, which is what Trends actually measures."
                </p>
                <div class="yt-anchor">
                    <input type="text" name="anchor" class="domain-input" placeholder="one of the topics above" autocomplete="off"/>
                    <input type="number" name="anchor_volume" class="domain-input num-input" min="1"
                           placeholder="its monthly YouTube searches"/>
                </div>
            </details>
        </ActionForm>
        {move || run.value().get().and_then(|r| r.err()).map(|e| view! {
            <p class="error">{e.to_string()}</p>
        })}
        <Transition fallback=|| ()>
            {move || history.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|runs| view! {
                {runs.into_iter().map(|c| {
                    let has_est = c.rows.iter().any(|r| r.estimate.is_some());
                    let names: Vec<String> = c.rows.iter().map(|r| r.keyword.clone()).collect();
                    let anchor_note = match (&c.anchor, c.anchor_volume) {
                        (Some(a), Some(v)) if has_est => format!("Scaled to {a} = {} YouTube searches a month.", format_volume(v)),
                        (Some(a), Some(_)) => format!("{a} had no YouTube signal, so nothing could be scaled to it."),
                        _ => "Relative index, not search counts.".to_string(),
                    };
                    view! {
                        <section class="brief-block gap-run">
                            <h2>
                                {names.join(" · ")}
                                <span class="count">{format!(" {} / {}", c.country.to_uppercase(), c.language.to_uppercase())}</span>
                            </h2>
                            <p class="hint">{anchor_note} " " {c.created_at.clone()}</p>
                            <table class="intent-table">
                                <thead><tr>
                                    <th>"Topic"</th>
                                    <th class="num">"YouTube index"</th>
                                    <th class="num">"Google index"</th>
                                    <th class="num">"Google searches / month"</th>
                                    {has_est.then(|| view! { <th class="num">"Est. YouTube / month"</th> })}
                                    <th>"Where it lives"</th>
                                </tr></thead>
                                <tbody>
                                    {c.rows.iter().map(|r| {
                                        // Same set, same weeks, but each property has its
                                        // own 100, so only the ratio between the two says
                                        // something: high YouTube, low Google is a topic
                                        // people would rather watch than read.
                                        let lean = if r.youtube < 1.0 && r.web < 1.0 { "neither" }
                                            else if r.youtube >= r.web * 1.5 { "watched more than read" }
                                            else if r.web >= r.youtube * 1.5 { "read more than watched" }
                                            else { "both" };
                                        view! {
                                            <tr>
                                                <td>{r.keyword.clone()}</td>
                                                <td class="num">{format!("{:.1}", r.youtube)}</td>
                                                <td class="num">{format!("{:.1}", r.web)}</td>
                                                <td class="num">{r.google_volume.map(format_volume).unwrap_or_default()}</td>
                                                {has_est.then(|| view! {
                                                    <td class="num">{r.estimate.map(format_volume).unwrap_or_default()}</td>
                                                })}
                                                <td>{lean}</td>
                                            </tr>
                                        }
                                    }).collect_view()}
                                </tbody>
                            </table>
                        </section>
                    }
                }).collect_view()}
            })}
        </Transition>
    }
}

#[component]
fn OverlapList(items: Vec<Suggestion>) -> impl IntoView {
    const PREVIEW: usize = 12;
    let open = RwSignal::new(false);
    let total = items.len();
    view! {
        <ul class="q-list">
            {items.into_iter().enumerate().map(|(i, s)| {
                let vol = s.search_volume.map(|v| view! {
                    <span class="vol">{format_volume(v)}</span>
                });
                let bing = s.bing_volume.map(|v| view! {
                    <span class="vol bing" title="on Bing">{format!("{} Bing", format_volume(v))}</span>
                });
                view! {
                    <li class:hidden-item=move || { i >= PREVIEW && !open.get() }>
                        {s.text.clone()} {vol} {bing}
                    </li>
                }
            }).collect_view()}
        </ul>
        {(total > PREVIEW).then(|| view! {
            <button class="expand" on:click=move |_| open.update(|o| *o = !*o)>
                {move || if open.get() { "Show less".to_string() }
                         else { format!("+{} more", total - PREVIEW) }}
            </button>
        })}
    }
}

/// Hidden entirely when there is no earlier run, so a first search stays clean.
#[component]
fn ChangesSince(id: String) -> impl IntoView {
    let diff = Resource::new(move || id.clone(), compare_search);

    view! {
        <Suspense fallback=|| ()>
            {move || diff.get().and_then(|r| r.ok()).flatten().map(|d| {
                let added = d.added.len();
                let removed = d.removed.len();
                let since = d.previous.created_at.get(..10).unwrap_or("").to_string();
                let show = RwSignal::new(false);

                view! {
                    <section class="changes">
                        <button class="changes-toggle" on:click=move |_| show.update(|v| *v = !*v)>
                            <span class="delta-up">{format!("+{added}")}</span>
                            <span class="delta-down">{format!("-{removed}")}</span>
                            <span class="changes-label">
                                {format!("since {since}")}
                            </span>
                            <span class="chev">{move || if show.get() { "▾" } else { "▸" }}</span>
                        </button>
                        <div class:hidden-item=move || !show.get()>
                            <div class="changes-cols">
                                <ChangeList title="New" items=d.added.clone() kind="added"/>
                                <ChangeList title="Gone" items=d.removed.clone() kind="removed"/>
                            </div>
                        </div>
                    </section>
                }
            })}
        </Suspense>
    }
}

#[component]
fn ChangeList(title: &'static str, items: Vec<Suggestion>, kind: &'static str) -> impl IntoView {
    const PREVIEW: usize = 12;
    let total = items.len();
    view! {
        <div class=format!("change-col change-{kind}")>
            <h3>{title} <span class="col-count">{total}</span></h3>
            {if total == 0 {
                view! { <p class="empty">"nothing"</p> }.into_any()
            } else {
                view! {
                    <ul>
                        {items.into_iter().take(PREVIEW).map(|s| {
                            let vol = s.search_volume.map(|v| view! {
                                <span class="vol">{format_volume(v)}</span>
                            });
                            let cpc = s.cpc.filter(|c| *c > 0.0).map(|c| view! {
                                <span class="cpc">{format!("${c:.2}")}</span>
                            });
                            view! { <li>{s.text.clone()} {vol} {cpc}</li> }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}
            {(total > PREVIEW).then(|| view! {
                <p class="col-more">{format!("+{} more", total - PREVIEW)}</p>
            })}
        </div>
    }
}

#[component]
fn CategoryBlock(
    cat: Category,
    gs: Vec<ModifierGroup>,
    active_tab: RwSignal<usize>,
    index: usize,
) -> impl IntoView {
    let total: usize = gs.iter().map(|(_, v)| v.len()).sum();

    // A single category can hold hundreds of phrases; rendering all of them made
    // one result page ~21 screens tall. Show the strongest few per modifier and
    // let the reader open the rest.
    let expanded = RwSignal::new(false);
    let hidden: usize = gs
        .iter()
        .map(|(_, v)| v.len().saturating_sub(PREVIEW_PER_MODIFIER))
        .sum();

    // Three facts under the wheel, so the chart says something before the
    // reader has to hover it.
    let biggest = gs
        .iter()
        .max_by_key(|(_, v)| v.len())
        .map(|(m, v)| (capitalise(m), format!("{} of {total}", v.len())));
    let top = gs
        .iter()
        .flat_map(|(_, v)| v.iter())
        .filter(|s| s.search_volume.is_some())
        .max_by_key(|s| s.search_volume.unwrap_or(0))
        .map(|s| (s.text.clone(), format_volume(s.search_volume.unwrap_or(0))));
    let dear = gs
        .iter()
        .flat_map(|(_, v)| v.iter())
        .filter(|s| s.cpc.is_some_and(|c| c > 0.0))
        .max_by(|a, b| a.cpc.unwrap_or(0.0).total_cmp(&b.cpc.unwrap_or(0.0)))
        .map(|s| (s.text.clone(), format!("${:.2}", s.cpc.unwrap_or(0.0))));
    let facts: Vec<(&'static str, String, String)> = [
        biggest.map(|(a, b)| ("Biggest group", a, b)),
        top.map(|(a, b)| ("Most searched", a, b)),
        dear.map(|(a, b)| ("Highest CPC", a, b)),
    ]
    .into_iter()
    .flatten()
    .collect();
    // Only expose metric columns supplied by this category's provider.
    let has_volume = gs
        .iter()
        .flat_map(|(_, v)| v)
        .any(|s| s.search_volume.is_some());
    let has_bing = gs
        .iter()
        .flat_map(|(_, v)| v)
        .any(|s| s.bing_volume.is_some());
    let has_cpc = gs.iter().flat_map(|(_, v)| v).any(|s| s.cpc.is_some());
    let has_competition = gs
        .iter()
        .flat_map(|(_, v)| v)
        .any(|s| s.competition.is_some());
    let table_id = format!("phrases-{}", cat.label().to_lowercase());
    let table_controls = table_id.clone();

    let wheel_ref = NodeRef::<leptos::html::Div>::new();
    let chart_ready = RwSignal::new(false);
    let chart_failed = RwSignal::new(false);
    let chart_attempt = RwSignal::new(0u32);
    let chart_groups = StoredValue::new(gs.clone());
    #[cfg(feature = "hydrate")]
    let chart_generation = RwSignal::new(0u64);

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        chart_attempt.track();
        let active = active_tab.get() == index;
        let generation = chart_generation.get_untracked().wrapping_add(1);
        chart_generation.set(generation);
        chart_ready.set(false);
        chart_failed.set(false);
        if !active {
            return;
        }
        // Both frames must still belong to this activation/retry. In particular,
        // an old callback cannot publish a zero-size error after a fast switch.
        let is_current = move || {
            active_tab.try_get_untracked() == Some(index)
                && chart_generation.try_get_untracked() == Some(generation)
        };
        if let Some(container) = wheel_ref.get() {
            // Let the mounted SVG reach layout before exposing it. Two frames
            // also allow the loading state to paint during client navigation.
            // Callbacks can outlive navigation: try_set avoids disposed signals.
            use leptos::leptos_dom::helpers::request_animation_frame_with_handle;
            if request_animation_frame_with_handle(move || {
                if !is_current() {
                    return;
                }
                if request_animation_frame_with_handle(move || {
                    if !is_current() {
                        return;
                    }
                    use wasm_bindgen::JsCast;
                    let el: &web_sys::Element = container.unchecked_ref();
                    let ready = el.query_selector("svg").ok().flatten().is_some_and(|svg| {
                        svg.is_connected()
                            && svg.client_width() > 0
                            && svg.client_height() > 0
                            && svg.query_selector_all("*").is_ok_and(|nodes| {
                                (0..nodes.length()).all(|i| {
                                    nodes
                                        .item(i)
                                        .and_then(|n| n.dyn_into::<web_sys::Element>().ok())
                                        .is_some_and(|n| {
                                            n.namespace_uri().as_deref()
                                                == Some("http://www.w3.org/2000/svg")
                                        })
                                })
                            })
                    });
                    let _ = chart_ready.try_set(ready);
                    let _ = chart_failed.try_set(!ready);
                })
                .is_err() && is_current()
                {
                    let _ = chart_failed.try_set(true);
                }
            })
            .is_err() && is_current()
            {
                chart_failed.set(true);
            }
        }
    });
    // Only read on the client, where the PNG export runs.
    let _label = cat.label();

    let save_png = move |_| {
        #[cfg(feature = "hydrate")]
        if let Some(container) = wheel_ref.get() {
            use wasm_bindgen::JsCast;
            let el: &web_sys::Element = container.unchecked_ref();
            if let Some(svg) = el.query_selector("svg").ok().flatten() {
                download_wheel_png(svg, format!("{}.png", _label.to_lowercase()));
            }
        }
    };

    view! {
        <section class="wheel" id=format!("cat-{}", cat.label().to_lowercase())
                 role="tabpanel" aria-labelledby=format!("tab-{}", cat.label().to_lowercase())
                 tabindex="0" hidden=move || active_tab.get() != index>
            <h2>
                {cat.label()} <span class="count">{format!("{total}")}</span>
                <button class="png" on:click=save_png disabled=move || !chart_ready.get()
                        title="Download this wheel as PNG">
                    "PNG"
                </button>
            </h2>
            <div class="wheel-body">
            <div class="wheel-chart">
                <div class="wheel-stage" aria-busy=move || (!chart_ready.get() && !chart_failed.get()).to_string()>
                    <div class="chart-loading" role="status" aria-live="polite"
                         hidden=move || chart_ready.get() || chart_failed.get()>
                        <span class="spinner" aria-hidden="true"></span>
                        "Preparing chart…"
                    </div>
                    <div class="chart-error" role="alert" hidden=move || !chart_failed.get()>
                        <p>"The chart could not be displayed. Your results are still available below."</p>
                        <button on:click=move |_| {
                            chart_ready.set(false);
                            chart_failed.set(false);
                            chart_attempt.update(|n| *n = n.wrapping_add(1));
                        }>"Retry chart"</button>
                    </div>
                    <div node_ref=wheel_ref class="wheel-content" class:chart-ready=move || chart_ready.get()>
                        <For each=move || vec![chart_attempt.get()] key=|attempt| *attempt
                             children=move |_| view! { <Wheel groups=chart_groups.get_value()/> }/>
                    </div>
                    <noscript inner_html="<style>.wheel-content { visibility: visible !important; } .chart-loading { display: none !important; }</style>"/>
                </div>
                {(!facts.is_empty()).then(|| view! {
                    <dl class="wheel-facts">
                        {facts.into_iter().map(|(k, v, n)| view! {
                            <div><dt>{k}</dt><dd title=v.clone()>{v.clone()}</dd><dd class="n">{n}</dd></div>
                        }).collect_view()}
                    </dl>
                })}
            </div>
            <div class="wheel-table-scroll" role="region" tabindex="0"
                 aria-label=format!("{} phrase data", cat.label())>
                <table class="intent-table wheel-table" id=table_id>
                    <caption>{move || if expanded.get() || hidden == 0 {
                        format!("All {total} phrases. Select phrases for a content brief.")
                    } else {
                        format!("Showing {} of {total} phrases. Select phrases for a content brief.", total - hidden)
                    }}</caption>
                    <thead><tr>
                        <th scope="col">"Select"</th>
                        <th scope="col">"Group"</th>
                        <th scope="col">"Keyword phrase"</th>
                        {has_volume.then(|| view! { <th scope="col" class="num">"Google / month"</th> })}
                        {has_bing.then(|| view! { <th scope="col" class="num">"Bing / month"</th> })}
                        {has_cpc.then(|| view! { <th scope="col" class="num">"CPC (USD)"</th> })}
                        {has_competition.then(|| view! { <th scope="col" class="num">"Paid competition (0–100)"</th> })}
                    </tr></thead>
                    <tbody>
                        {gs.into_iter().flat_map(|(_, items)| items.into_iter().enumerate()).map(|(i, s)| {
                            let href = format!("https://www.google.com/search?q={}", urlencode(&s.text));
                            let beyond_preview = i >= PREVIEW_PER_MODIFIER;
                            let label = format!("Select {} for a content brief", s.text);
                            view! {
                                <tr class:hidden-item=move || beyond_preview && !expanded.get()>
                                    <td class="select-cell">
                                        <input type="checkbox" class="pick" value=s.text.clone() aria-label=label/>
                                    </td>
                                    <td class="group-cell">{s.modifier}</td>
                                    <td class="phrase-cell"><a href=href target="_blank" rel="noreferrer">{s.text}</a></td>
                                    {has_volume.then(|| view! { <td class="num">{s.search_volume.map(format_volume).unwrap_or_else(|| "–".into())}</td> })}
                                    {has_bing.then(|| view! { <td class="num">{s.bing_volume.map(format_volume).unwrap_or_else(|| "–".into())}</td> })}
                                    {has_cpc.then(|| view! { <td class="num cpc-cell">{s.cpc.map(|v| format!("${v:.2}")).unwrap_or_else(|| "–".into())}</td> })}
                                    {has_competition.then(|| view! { <td class="num">{s.competition.map(|v| v.to_string()).unwrap_or_else(|| "–".into())}</td> })}
                                </tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table>
            </div>
            </div>
            {(hidden > 0).then(|| view! {
                <button class="expand" aria-controls=table_controls aria-expanded=move || expanded.get().to_string()
                        on:click=move |_| expanded.update(|e| *e = !*e)>
                    {move || if expanded.get() {
                        "Show less".to_string()
                    } else {
                        format!("Show all {total}")
                    }}
                </button>
            })}
        </section>
    }
}

/// Phrases shown per modifier before the category has to be expanded.
const PREVIEW_PER_MODIFIER: usize = 6;

/// Whether YouTube's relative date ("9 months ago", "2 lata temu", "vor 3
/// Jahren") is under a year. Only the unit word matters: "11 months" is
/// under, "1 year" is not. A year word anywhere means old; otherwise a
/// known sub-year unit means young; unknown wording counts as old, which
/// errs toward "settled topic" rather than "contested".
#[cfg(any(feature = "ssr", test))]
fn is_within_a_year(age: &str) -> bool {
    let a = age.to_lowercase();
    // "an" alone would match "an hour ago", so the French year is matched
    // with its digit spacing ("1 an", "2 ans") rather than bare.
    let year = ["year", "rok", "lat", "jahr", "año", " an", " ans"];
    if year.iter().any(|w| a.contains(w)) {
        return false;
    }
    let young = [
        "second", "minute", "hour", "day", "week", "month", // en
        "sekund", "minut", "godzin", "dni", "dzień", "tygod", "miesi", // pl
        "stunde", "tag", "woche", "monat", // de
        "heure", "jour", "semaine", "mois", // fr
        "hora", "día", "dia", "semana", "mes", // es
    ];
    young.iter().any(|w| a.contains(w))
}

#[cfg(test)]
mod appetite_tests {
    use super::is_within_a_year;

    #[test]
    fn youtube_ages_split_at_a_year_in_every_market_language() {
        for y in [
            "9 months ago",
            "3 weeks ago",
            "1 hour ago",
            "an hour ago",
            "2 miesiące temu",
            "5 dni temu",
            "11 miesięcy temu",
            "vor 3 Monaten",
            "il y a 6 mois",
            "hace 2 semanas",
        ] {
            assert!(is_within_a_year(y), "{y} should be young");
        }
        for o in [
            "1 year ago",
            "3 years ago",
            "rok temu",
            "2 lata temu",
            "12 lat temu",
            "vor 1 Jahr",
            "il y a 2 ans",
            "il y a 1 an",
            "hace 3 años",
            "",
        ] {
            assert!(!is_within_a_year(o), "{o} should be old");
        }
    }
}

/// Greedy word wrap for SVG text, which has no wrapping of its own.
fn wrap_words(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for w in text.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + w.chars().count() > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// 65900 as "65,900", the same grouping the volumes use.
fn group_thousands(v: i64) -> String {
    let digits = v.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if v < 0 { format!("−{out}") } else { out }
}

fn format_volume(v: i64) -> String {
    if v >= 1_000_000 {
        format!("{:.1}M", v as f64 / 1_000_000.0)
    } else if v >= 1_000 {
        format!("{:.1}K", v as f64 / 1_000.0)
    } else {
        v.to_string()
    }
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// SVG spoke chart, the visual signature of the original service.
/// Rasterises a wheel to PNG and downloads it, entirely in the browser.
///
/// The SVG is serialised, drawn onto a canvas at 2x for a usable resolution,
/// and handed to the user as a blob. Nothing round-trips through the server.
#[cfg(feature = "hydrate")]
fn download_wheel_png(svg: web_sys::Element, filename: String) {
    use wasm_bindgen::{closure::Closure, JsCast};

    let Some(win) = web_sys::window() else { return };
    let Some(doc) = win.document() else { return };

    let Ok(serialiser) = web_sys::XmlSerializer::new() else {
        return;
    };
    let Ok(markup) = serialiser.serialize_to_string(&svg) else {
        return;
    };

    // A data URL avoids the canvas tainting that a blob URL can trigger.
    let encoded = js_sys::encode_uri_component(&markup);
    let src = format!("data:image/svg+xml;charset=utf-8,{}", String::from(encoded));

    let Some(img) = doc
        .create_element("img")
        .ok()
        .and_then(|e| e.dyn_into::<web_sys::HtmlImageElement>().ok())
    else {
        return;
    };

    let img_for_load = img.clone();
    let onload = Closure::<dyn FnMut()>::new(move || {
        let scale = 2.0;
        let w = 560.0 * scale;
        let h = 560.0 * scale;

        let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let Some(canvas) = doc
            .create_element("canvas")
            .ok()
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        else {
            return;
        };
        canvas.set_width(w as u32);
        canvas.set_height(h as u32);

        let Ok(Some(ctx)) = canvas.get_context("2d") else {
            return;
        };
        let Ok(ctx) = ctx.dyn_into::<web_sys::CanvasRenderingContext2d>() else {
            return;
        };

        // Wheels are drawn for a light page; without this the PNG is transparent
        // and unreadable in most viewers.
        ctx.set_fill_style_str("#ffffff");
        ctx.fill_rect(0.0, 0.0, w, h);
        let _ = ctx.draw_image_with_html_image_element_and_dw_and_dh(&img_for_load, 0.0, 0.0, w, h);

        if let Ok(url) = canvas.to_data_url_with_type("image/png") {
            if let Some(a) = doc
                .create_element("a")
                .ok()
                .and_then(|e| e.dyn_into::<web_sys::HtmlAnchorElement>().ok())
            {
                a.set_href(&url);
                a.set_download(&filename);
                a.click();
            }
        }
    });
    img.set_onload(Some(onload.as_ref().unchecked_ref()));
    onload.forget();
    img.set_src(&src);
}

#[component]
fn Wheel(groups: Vec<ModifierGroup>) -> impl IntoView {
    // The wheel exists to show the phrases themselves. It used to plot one dot
    // per modifier labelled "d (93)", which told a reader the alphabet exists
    // but nothing about what people search for. AnswerThePublic's own wheels
    // put every phrase on its own spoke, and that is the useful shape.
    // Derived from the geometry rather than picked. Labels sit at 9px type and
    // need about 11px of arc between them to stay apart. The innermost label
    // ring is at r=208, so the circumference there is 2*pi*208 = 1307px, which
    // fits 1307/11 = 118 phrases. At 136 the gap falls to 9.2px and the labels
    // collide, which is exactly what the prepositions wheel showed.
    const MAX_PER_GROUP: usize = 12;
    const MAX_TOTAL: usize = 118;

    // Keep the highest-volume phrases in each group, then flatten. Sorting by
    // volume matters more than completeness: a wheel with 700 spokes is a grey
    // disc, and the phrases worth writing about are the searched ones.
    let mut sectors: Vec<(String, Vec<Suggestion>)> = Vec::new();
    let mut budget = MAX_TOTAL;
    for (modifier, items) in groups {
        if budget == 0 {
            break;
        }
        let take = items.len().min(MAX_PER_GROUP).min(budget);
        if take == 0 {
            continue;
        }
        budget -= take;
        sectors.push((modifier, items.into_iter().take(take).collect()));
    }
    if sectors.is_empty() {
        return view! { <svg class="wheel-svg" viewBox="0 0 900 900"></svg> }.into_any();
    }

    // Volume drives dot brightness, as in the reference: darker means searched
    // more. The scale is by rank rather than by value, because volumes are
    // heavily skewed (90 to 33,100 in our data) and a linear scale would leave
    // everything but the top phrase invisible.
    let mut volumes: Vec<i64> = sectors
        .iter()
        .flat_map(|(_, items)| items.iter().filter_map(|s| s.search_volume))
        .collect();
    volumes.sort_unstable();
    let rank_of = move |v: i64, sorted: &[i64]| -> f64 {
        if sorted.is_empty() {
            return 0.5;
        }
        let below = sorted.partition_point(|x| *x < v) as f64;
        below / sorted.len() as f64
    };

    // Sized from the longest label, not by taste. Phrase labels start just
    // outside the dots and run outwards at roughly 5.7px per character at 11px
    // type, so a 45-character phrase like "kawa dla pracowników a odliczenie
    // vat" reaches ~410px from the centre. The group arcs used to sit at 214,
    // straight through the middle of that text.
    let phrase_count: usize = sectors.iter().map(|(_, v)| v.len()).sum();
    let longest = sectors
        .iter()
        .flat_map(|(_, items)| items.iter())
        .map(|s| s.text.chars().count())
        .max()
        .unwrap_or(20) as f64;
    let r_hub = 92.0;
    let r_dot_min = 128.0;
    let r_dot_max = 196.0;
    // Labels need roughly 13.5px of arc each at 11px type. Solving
    // 2*pi*r/count >= 11 for r gives the radius where they stop colliding,
    // floored so a short list does not push the ring outwards needlessly.
    let r_labels_start = (phrase_count as f64 * 13.5 / std::f64::consts::TAU).max(r_dot_max + 12.0);
    // Where the longest label ends, plus room for the arc and its own label.
    let r_labels_end = r_labels_start + longest * 5.7;
    let r_arc = r_labels_end + 26.0;
    let size = (r_arc + 96.0) * 2.0;
    let cx = size / 2.0;
    let cy = size / 2.0;

    let total: usize = sectors.iter().map(|(_, v)| v.len()).sum();
    let total_f = total as f64;
    let has_volume = !volumes.is_empty();
    // The median, not the mean: volumes span 90 to 33,100 in our data and one
    // popular phrase would otherwise speak for the whole wheel.
    let median_volume = if volumes.is_empty() {
        None
    } else {
        Some(volumes[volumes.len() / 2])
    };
    let mut cpcs: Vec<f64> = sectors
        .iter()
        .flat_map(|(_, items)| items.iter().filter_map(|s| s.cpc))
        .filter(|c| *c > 0.0)
        .collect();
    cpcs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median_cpc = cpcs.get(cpcs.len() / 2).copied();

    let mut spokes = Vec::new();
    let mut arcs = Vec::new();
    let mut wedges = Vec::new();
    let mut index = 0usize;

    for (si, (modifier, items)) in sectors.iter().enumerate() {
        let hue = (si as f64 / sectors.len() as f64 * 330.0) as i32;
        let start_frac = index as f64 / total_f;
        let end_frac = (index + items.len()) as f64 / total_f;

        for s in items {
            // A small gap between sectors keeps groups visually separate.
            let frac = (index as f64 + 0.5) / total_f;
            let angle = frac * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
            let (sin, cos) = angle.sin_cos();

            let share = match s.search_volume {
                Some(v) => rank_of(v, &volumes),
                None => 0.0,
            };
            // Unsearched phrases stay faint but visible; searched ones darken.
            let light = 88.0 - share * 40.0;
            let r_dot = r_dot_min + share * (r_dot_max - r_dot_min);

            let dx = cx + r_dot * cos;
            let dy = cy + r_dot * sin;

            // Text runs along the spoke, flipped on the left half so it never
            // reads upside down.
            let deg = angle.to_degrees();
            let flip = cos < 0.0;
            // Labels start on a shared radius, not next to their own dot.
            // Anchoring them to the dot puts the low-volume ones at r=136,
            // where 118 labels have 7.2px of arc each and overlap; on the
            // common ring they all get the same, adequate spacing.
            let (label_r, rot, anchor) = if flip {
                (r_labels_start, deg + 180.0, "end")
            } else {
                (r_labels_start, deg, "start")
            };
            let lx = cx + label_r * cos;
            let ly = cy + label_r * sin;

            let text = s.text.clone();
            let mut title = match (s.search_volume, s.cpc) {
                (Some(v), Some(c)) => {
                    format!("{text} - {} searches/mo, ${c:.2} CPC", format_volume(v))
                }
                (Some(v), None) => format!("{text} - {} searches/mo", format_volume(v)),
                _ => text.clone(),
            };
            if let Some(b) = s.bing_volume.filter(|b| Some(*b) != s.search_volume) {
                title.push_str(&format!(", {} on Bing", format_volume(b)));
            }

            let href = format!("https://www.google.com/search?q={}", urlencode(&text));

            // The numbers, in the hub, while this phrase is hovered. The
            // native <title> tooltip carries them too, but it appears after
            // a second and off to the side, and the user asked where the
            // numbers were. Pure SVG + CSS so the exported PNG stays honest
            // and nothing needs JavaScript.
            // 20 chars at 10px is ~110px, inside a 168px hub; 24 clipped.
            let info_lines: Vec<String> = wrap_words(&text, 20);
            let vol_line = s
                .search_volume
                .map(|v| format!("{} searches/mo", format_volume(v)))
                .unwrap_or_default();
            let mut sub = Vec::new();
            if let Some(b) = s.bing_volume.filter(|b| Some(*b) != s.search_volume) {
                sub.push(format!("{} on Bing", format_volume(b)));
            }
            if let Some(c) = s.cpc.filter(|c| *c > 0.0) {
                sub.push(format!("${c:.2} CPC"));
            }
            if let Some(a) = s.ai_volume.filter(|a| *a > 0) {
                sub.push(format!("{} asked", format_volume(a)));
            }
            let sub_line = sub.join(" - ");
            let n_lines = info_lines.len() as f64;
            let info_top = cy - 10.0 * n_lines - 4.0;
            let info = view! {
                <g class="info" pointer-events="none">
                    {info_lines.iter().enumerate().map(|(i, l)| view! {
                        <text x=cx y=info_top + 12.0 * i as f64 text-anchor="middle"
                              dominant-baseline="middle" font-size="10" font-weight="600"
                              font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                              fill="#1f1b18">{l.clone()}</text>
                    }).collect_view()}
                    <text x=cx y=info_top + 12.0 * n_lines + 8.0 text-anchor="middle"
                          dominant-baseline="middle" font-size="14" font-weight="700"
                          font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                          fill="#ff5a3c">{vol_line}</text>
                    <text x=cx y=info_top + 12.0 * n_lines + 26.0 text-anchor="middle"
                          dominant-baseline="middle" font-size="10"
                          font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                          fill="#8a8078">{sub_line}</text>
                </g>
            };

            // Explicit SVG builders are essential for ambiguous tags (a,
            // title, style). Detached view! fragments otherwise create HTML
            // nodes on SPA navigation, although SSR parsing masks the bug.
            spokes.push(leptos::svg::a()
                .class("spoke")
                .attr("href", href)
                .attr("target", "_blank")
                .attr("rel", "noreferrer")
                .attr("data-group", format!("g{si}"))
                .child(view! {
                // A link, not a bare group: these phrases are searches, and the
                // obvious thing to want on clicking one is to see the results.
                    {leptos::svg::title().child(title)}
                    {info}
                    <line x1=cx + r_hub * cos y1=cy + r_hub * sin x2=dx y2=dy
                          stroke="#e7e2de" stroke-width="1"/>
                    // A wide invisible line under the visible one, so the mouse
                    // has something to hit: a 1px stroke is nearly unhittable.
                    <line x1=cx + r_hub * cos y1=cy + r_hub * sin x2=dx y2=dy
                          stroke="transparent" stroke-width="9"/>
                    <circle cx=dx cy=dy r="4.5" class="dot"
                            fill=format!("hsl(12 90% {light}%)")/>
                    <text x=lx y=ly text-anchor=anchor class="lbl"
                          transform=format!("rotate({rot} {lx} {ly})")
                          font-size="11" dominant-baseline="middle"
                          font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                          fill="#3d3733">{text}</text>
            }));
            index += 1;
        }

        // An outer arc per modifier, labelled, so the groups stay readable.
        let (wedge, arc) = sector_arc(
            cx,
            cy,
            r_arc,
            start_frac,
            end_frac,
            hue,
            modifier.clone(),
            si,
            items.len(),
            r_hub,
        );
        wedges.push(wedge);
        arcs.push(arc);
    }

    view! {
        // Presentation lives in attributes rather than the stylesheet: a PNG
        // export rasterises the serialised SVG on its own, with no access to the
        // page's CSS, so anything styled externally would come out invisible.
        <svg class="wheel-svg" viewBox=format!("0 0 {size} {size}") width=format!("{size:.0}") height=format!("{size:.0}") role="img"
             xmlns="http://www.w3.org/2000/svg">
            // Interaction styles live inside the SVG, not in the stylesheet.
            // The PNG export serialises this element on its own and rasterises
            // it with no access to the page's CSS, so external rules would be
            // silently dropped from the image. Only hover states are here, and
            // hover never applies during export, so the PNG is unaffected.
            {leptos::svg::style().child(r#"
                .spoke { cursor: pointer; }
                .spoke .info { display: none; }
                .spoke:hover .info { display: block; }
                /* The hub's own count gives way to the hovered phrase's numbers. */
                .wheel-svg:has(.spoke:hover) .hub-text { display: none; }
                .spoke .dot, .spoke .lbl { transition: all 120ms ease-out; }
                .spoke:hover .dot { r: 9.6; fill: #ff5a3c; }
                /* 14.4px against 9px at rest: large enough to read across the
                   wheel without the neighbours having to move. */
                .spoke:hover .lbl { font-size: 14.4px; font-weight: 700; fill: #1d1d1f; }
                /* Fade everything else so one phrase can be read out of 140. */
                .wheel-svg:hover .spoke { opacity: 0.35; }
                .wheel-svg:hover .spoke:hover { opacity: 1; }
                /* Purely decorative, and it lies under every phrase: taking
                   pointer events here would block clicking the spokes. */
                .wedge { opacity: 0.035; pointer-events: none; transition: opacity 120ms ease-out; }
                .sector .arc, .sector .arc-label { transition: all 120ms ease-out; }
                .sector:hover .arc { stroke-width: 6; stroke: #ff5a3c; }
                .sector:hover .arc-label { font-size: 14px; }
                .wheel-svg:hover .sector { opacity: 0.45; }
                .wheel-svg:hover .sector:hover { opacity: 1; }
                /* Hovering a group lights up the phrases inside it. */
                .wheel-svg:has(.sector[data-group="g0"]:hover) .wedge[data-group="g0"],
                .wheel-svg:has(.sector[data-group="g1"]:hover) .wedge[data-group="g1"],
                .wheel-svg:has(.sector[data-group="g2"]:hover) .wedge[data-group="g2"],
                .wheel-svg:has(.sector[data-group="g3"]:hover) .wedge[data-group="g3"],
                .wheel-svg:has(.sector[data-group="g4"]:hover) .wedge[data-group="g4"],
                .wheel-svg:has(.sector[data-group="g5"]:hover) .wedge[data-group="g5"],
                .wheel-svg:has(.sector[data-group="g6"]:hover) .wedge[data-group="g6"],
                .wheel-svg:has(.sector[data-group="g7"]:hover) .wedge[data-group="g7"],
                .wheel-svg:has(.sector[data-group="g8"]:hover) .wedge[data-group="g8"],
                .wheel-svg:has(.sector[data-group="g9"]:hover) .wedge[data-group="g9"],
                .wheel-svg:has(.sector[data-group="g10"]:hover) .wedge[data-group="g10"],
                .wheel-svg:has(.sector[data-group="g11"]:hover) .wedge[data-group="g11"] {
                    opacity: 0.12;
                }
                .wheel-svg:has(.sector[data-group="g0"]:hover) .spoke[data-group="g0"],
                .wheel-svg:has(.sector[data-group="g1"]:hover) .spoke[data-group="g1"],
                .wheel-svg:has(.sector[data-group="g2"]:hover) .spoke[data-group="g2"],
                .wheel-svg:has(.sector[data-group="g3"]:hover) .spoke[data-group="g3"],
                .wheel-svg:has(.sector[data-group="g4"]:hover) .spoke[data-group="g4"],
                .wheel-svg:has(.sector[data-group="g5"]:hover) .spoke[data-group="g5"],
                .wheel-svg:has(.sector[data-group="g6"]:hover) .spoke[data-group="g6"],
                .wheel-svg:has(.sector[data-group="g7"]:hover) .spoke[data-group="g7"],
                .wheel-svg:has(.sector[data-group="g8"]:hover) .spoke[data-group="g8"],
                .wheel-svg:has(.sector[data-group="g9"]:hover) .spoke[data-group="g9"],
                .wheel-svg:has(.sector[data-group="g10"]:hover) .spoke[data-group="g10"],
                .wheel-svg:has(.sector[data-group="g11"]:hover) .spoke[data-group="g11"] {
                    opacity: 1;
                }
                @media (prefers-reduced-motion: reduce) {
                    .spoke .dot, .spoke .lbl, .sector .arc, .sector .arc-label {
                        transition: none;
                    }
                }
                "#)}
            <circle cx=cx cy=cy r=r_hub - 8.0 class="hub"
                    fill="#ffffff" stroke="#e6e6e5" stroke-width="1.5"/>
            <text x=cx y=cy - 6.0 text-anchor="middle" dominant-baseline="middle"
                  font-size="17" font-weight="600" class="hub-text"
                  font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                  fill="#1f1b18">{format!("{total}")}</text>
            <text x=cx y=cy + 14.0 text-anchor="middle" dominant-baseline="middle"
                  font-size="10" class="hub-text"
                  font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                  fill="#8a8078">"phrases"</text>
            {median_volume.map(|v| view! {
                <text x=cx y=cy + 34.0 text-anchor="middle" dominant-baseline="middle"
                      font-size="10" class="hub-text"
                      font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                      fill="#8a8078">
                    {match median_cpc {
                        Some(c) => format!("median {}/mo - ${c:.2} CPC", format_volume(v)),
                        None => format!("median {}/mo", format_volume(v)),
                    }}
                </text>
            })}
            // A legend, because a shade that means nothing to the reader is
            // just decoration. Only shown when volumes exist at all.
            {has_volume.then(|| view! {
                <g>
                    <circle cx="26" cy="20" r="5" fill="hsl(12 90% 52%)"/>
                    <text x="38" y="20" dominant-baseline="middle" font-size="11"
                          font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                          fill="#3d3733">"Most searched"</text>
                    <circle cx="26" cy="42" r="5" fill="hsl(12 90% 70%)"/>
                    <text x="38" y="42" dominant-baseline="middle" font-size="11"
                          font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                          fill="#3d3733">"Average"</text>
                    <circle cx="26" cy="64" r="5" fill="hsl(12 90% 86%)"/>
                    <text x="38" y="64" dominant-baseline="middle" font-size="11"
                          font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                          fill="#3d3733">"Least searched"</text>
                </g>
            })}
            // Painting order matters: tinted wedges underneath everything, then
            // the phrases, then the arcs. Arcs must come after the phrases
            // because the rotated labels reach past the arc radius and, drawn
            // last, they swallowed the pointer events meant for the group.
            {wedges}
            {spokes}
            {arcs}
        </svg>
    }
    .into_any()
}

/// "jak" -> "Jak": group labels read as words, not shouted codes.
fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// One labelled arc around the outside of the wheel, marking a modifier's span.
#[allow(clippy::too_many_arguments)]
fn sector_arc(
    cx: f64,
    cy: f64,
    r: f64,
    start_frac: f64,
    end_frac: f64,
    hue: i32,
    label: String,
    index: usize,
    count: usize,
    r_inner: f64,
) -> (impl IntoView, impl IntoView) {
    let quarter = std::f64::consts::FRAC_PI_2;
    // Leave a hairline gap so neighbouring groups do not merge into one ring.
    let pad = 0.004_f64.min((end_frac - start_frac) / 4.0);
    let a0 = (start_frac + pad) * std::f64::consts::TAU - quarter;
    let a1 = (end_frac - pad) * std::f64::consts::TAU - quarter;
    let large = if a1 - a0 > std::f64::consts::PI { 1 } else { 0 };

    let d = format!(
        "M {} {} A {r} {r} 0 {large} 1 {} {}",
        cx + r * a0.cos(),
        cy + r * a0.sin(),
        cx + r * a1.cos(),
        cy + r * a1.sin()
    );

    // A faint wedge behind the phrases, so a group reads as one block rather
    // than as a run of unrelated spokes. Kept very light: it has to sit under
    // 9px text without competing with it.
    let wedge = format!(
        "M {} {} L {} {} A {r} {r} 0 {large} 1 {} {} L {} {} A {r_inner} {r_inner} 0 {large} 0 {} {} Z",
        cx + r_inner * a0.cos(),
        cy + r_inner * a0.sin(),
        cx + r * a0.cos(),
        cy + r * a0.sin(),
        cx + r * a1.cos(),
        cy + r * a1.sin(),
        cx + r_inner * a1.cos(),
        cy + r_inner * a1.sin(),
        cx + r_inner * a0.cos(),
        cy + r_inner * a0.sin(),
    );

    // The label sits outside the arc, upright, at the middle of the span.
    let mid = (a0 + a1) / 2.0;
    let lr = r + 14.0;
    let lx = cx + lr * mid.cos();
    let ly = cy + lr * mid.sin();
    let anchor = if mid.cos() < -0.2 {
        "end"
    } else if mid.cos() > 0.2 {
        "start"
    } else {
        "middle"
    };

    // The wedge is returned separately because it has to be painted beneath the
    // phrases while the arc has to sit above them.
    // One neutral gray for every group: the dots carry the only color, so a
    // rainbow of groups would compete with what the wheel is for.
    let _ = hue;
    let wedge_view = view! {
        <path d=wedge class="wedge" data-group=format!("g{index}")
              fill="#1d1d1f" stroke="none"/>
    };

    let arc_view = view! {
        <g class="sector" data-group=format!("g{index}")>
            {leptos::svg::title().child(format!("{}: {count} phrases", label.to_uppercase()))}
            <path d=d.clone() fill="none" stroke="#d6d6d5" stroke-width="3"
                  stroke-linecap="round" class="arc"/>
            // Fat transparent copy: the visible arc is 5px and hard to hit.
            <path d=d fill="none" stroke="transparent" stroke-width="18"
                  stroke-linecap="round"/>
            <text x=lx y=ly text-anchor=anchor dominant-baseline="middle"
                  font-size="13" font-weight="600"
                  font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                  fill="#1d1d1f" class="arc-label">
                {capitalise(&label)}
                <tspan font-weight="400" fill="#9a9a9f">{format!(" {count}")}</tspan>
            </text>
        </g>
    };

    (wedge_view, arc_view)
}
