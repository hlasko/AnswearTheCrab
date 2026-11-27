#[cfg(feature = "ssr")]
use crate::domain::AiAnswer;
use crate::domain::{
    group, Brief, Category, Draft, ModifierGroup, SearchDiff, SearchResult, SearchSummary, Source,
    Suggestion,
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

mod brief_page;
use brief_page::BriefView;
mod research_page;
use research_page::ResearchPage;
mod result_page;
use result_page::ResultView;
mod crumbs;
mod gap_page;
mod briefs_page;
mod youtube_page;
use youtube_page::YoutubePage;
mod pages_page;
mod articles_page;
mod people_page;
mod calendar_page;
mod connectors_page;
mod editor;
use pages_page::PagesPage;
use articles_page::ArticlesPage;
use people_page::PeoplePage;
use calendar_page::CalendarPage;
use connectors_page::ConnectorsPage;
mod settings_page;
use settings_page::SettingsPage;
mod projects_page;
use projects_page::ProjectsPage;
use briefs_page::BriefsPage;
use gap_page::GapPage;
use crumbs::{name_page, Breadcrumbs, PageName};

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

    /// The caller's project, for scoping queries. A guest has no project-wide
    /// view: everything that asks for the project is closed to them.
    pub fn project() -> Result<uuid::Uuid, ServerFnError> {
        let c = ctx()?;
        if c.is_guest() {
            return Err(ServerFnError::new("you can open only the articles shared with you"));
        }
        Ok(c.project_id)
    }

    /// Fails unless the caller may change things in their project.
    pub fn writer() -> Result<uuid::Uuid, ServerFnError> {
        let c = ctx()?;
        if c.is_guest() || !c.can_write() {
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
    /// The access an article shared by email gives the caller on a brief:
    /// "edit", "comment", "view", or None.
    pub async fn shared_access(pool: &PgPool, brief: uuid::Uuid) -> Result<Option<String>, ServerFnError> {
        let c = ctx()?;
        let Some(user) = c.user_id else { return Ok(None) };
        sqlx::query_scalar(
            "select s.access from article_shares s
               join articles a on a.id = s.article_id
               join users u on lower(u.email) = lower(s.email)
              where a.brief_id = $1 and a.project_id = $2 and u.id = $3
              order by case s.access when 'edit' then 0 when 'comment' then 1 else 2 end
              limit 1",
        )
        .bind(brief)
        .bind(c.project_id)
        .bind(user)
        .fetch_optional(pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
    }

    /// A brief the caller may read (`edit` false) or change (`edit` true):
    /// through their project role, or through an article shared with them.
    pub async fn brief_access(pool: &PgPool, id: uuid::Uuid, edit: bool) -> Result<(), ServerFnError> {
        let c = ctx()?;
        if !c.is_guest() {
            own_brief(pool, id).await?;
            if edit {
                writer()?;
            }
            return Ok(());
        }
        match shared_access(pool, id).await?.as_deref() {
            Some("edit") => Ok(()),
            Some(_) if !edit => Ok(()),
            Some(_) => Err(ServerFnError::new("this article is shared with you to read, not to edit")),
            None => Err(ServerFnError::new("not found")),
        }
    }

    /// The same for a draft, through its brief.
    pub async fn draft_access(pool: &PgPool, id: uuid::Uuid, edit: bool) -> Result<(), ServerFnError> {
        let brief: Option<uuid::Uuid> = sqlx::query_scalar("select brief_id from drafts where id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
        match brief {
            Some(b) => brief_access(pool, b, edit).await,
            None => Err(ServerFnError::new("not found")),
        }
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
    market: Option<String>,
    search_id: Option<String>,
    stay: Option<String>,
) -> Result<String, ServerFnError> {
    use apalis::prelude::Storage;

    // A form that leaves the market out takes the research's own market, and
    // Poland when there is no research to ask
    let search_id = search_id.unwrap_or_default();
    let market = match market.filter(|m| !m.trim().is_empty()) {
        Some(m) => m,
        None => {
            let st = ssr::state()?;
            let found: Option<(String, String)> = match uuid::Uuid::parse_str(&search_id) {
                Ok(sid) => sqlx::query_as("select language, country from searches where id = $1")
                    .bind(sid)
                    .fetch_optional(&st.pool)
                    .await
                    .map_err(|e| ServerFnError::new(e.to_string()))?,
                Err(_) => None,
            };
            found.map_or_else(|| "pl-pl".to_string(), |(l, c)| format!("{l}-{c}"))
        }
    };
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
        ssr::draft_access(&st.pool, parent, true).await?;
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
    ssr::draft_access(&st.pool, parent, true).await?;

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
    ssr::brief_access(&st.pool, uid, false).await?;

    let rows: Vec<ssr::DraftRow> = sqlx::query_as(
        "select id, status, error, model, content, created_at, kind, instruction
           from drafts where brief_id = $1 order by created_at desc",
    )
    .bind(uid)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    let started: Vec<(uuid::Uuid, Option<i64>)> = sqlx::query_as(
        "select id, extract(epoch from now() - started_at)::bigint from drafts
          where brief_id = $1 and status = 'running'",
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
            elapsed: started.iter().find(|x| x.0 == r.0).and_then(|x| x.1),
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
    ssr::brief_access(&st.pool, uid, false).await?;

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

/// What the project already has on a topic, for the Topics table.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Covered {
    /// Lowercased topic it was made for
    pub topic: String,
    /// "page", "draft" or "brief"
    pub kind: String,
    /// The page's URL, or the brief's id
    pub at: String,
}

/// Briefs, finished drafts and tracked pages of the search's project.
#[server(TopicCoverage, "/api")]
pub async fn topic_coverage(id: String) -> Result<Vec<Covered>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_search(&st.pool, uid).await?;
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "with p as (select project_id from searches where id = $1)
         select lower(trim(t.topic)), 'page', t.url from tracked_pages t, p where t.project_id = p.project_id
         union all
         select lower(trim(b.topic)),
                case when exists(select 1 from drafts d where d.brief_id = b.id and d.status = 'done') then 'draft' else 'brief' end,
                b.id::text
           from briefs b, p where b.project_id = p.project_id",
    )
    .bind(uid)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(rows.into_iter().map(|(topic, kind, at)| Covered { topic, kind, at }).collect())
}

/// Who holds Google's top results for a topic, and where the project's site is.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct TopicTop {
    pub domains: Vec<String>,
    pub site: String,
    pub site_rank: Option<i32>,
}

/// Google's first ten organic results for a topic phrase. $0.002.
#[server(TopicTopCheck, "/api")]
pub async fn topic_top_check(id: String, topic: String) -> Result<TopicTop, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_search(&st.pool, uid).await?;
    let (language, country, site): (String, String, Option<String>) = sqlx::query_as(
        "select s.language, s.country,
                (select value from project_settings ps where ps.project_id = s.project_id and ps.key = 'domain')
           from searches s where s.id = $1",
    )
    .bind(uid)
    .fetch_one(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    let site = site.unwrap_or_default();
    let Some(p) = crate::providers::dataforseo_from_env().map_err(|e| ServerFnError::new(e.to_string()))? else {
        return Err(ServerFnError::new("Google results need DataForSEO credentials in Settings"));
    };
    let (domains, site_rank) = p
        .organic_top(&topic, &site, &language, &country)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(TopicTop { domains, site, site_rank })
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
/// What each engine added since its previous run of the same keyword.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct EngineChange {
    pub source: String,
    /// How long ago the previous run was
    pub since: String,
    pub added: Vec<(String, Option<i64>)>,
    pub removed: usize,
}

#[server(EnginesChange, "/api")]
pub async fn engines_change(id: String) -> Result<Vec<EngineChange>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::own_search(&st.pool, uid).await?;
    let err = |e: sqlx::Error| ServerFnError::new(e.to_string());
    let (keyword, language, country): (String, String, String) = sqlx::query_as("select keyword, language, country from searches where id = $1")
        .bind(uid).fetch_one(&st.pool).await.map_err(err)?;
    // the two newest finished runs per engine
    let runs: Vec<(String, uuid::Uuid, chrono::DateTime<chrono::Utc>, i64)> = sqlx::query_as(
        "select source, id, created_at, rn from (
             select source, id, created_at, row_number() over (partition by source order by created_at desc) rn
               from searches
              where lower(keyword) = lower($1) and language = $2 and country = $3 and status = 'done'
                and project_id = (select project_id from searches where id = $4)) x
          where rn <= 2",
    )
    .bind(&keyword).bind(&language).bind(&country).bind(uid)
    .fetch_all(&st.pool).await.map_err(err)?;
    let mut out = Vec::new();
    let mut sources: Vec<String> = runs.iter().map(|r| r.0.clone()).collect();
    sources.sort();
    sources.dedup();
    for src in sources {
        let (Some(new), Some(old)) = (runs.iter().find(|r| r.0 == src && r.3 == 1), runs.iter().find(|r| r.0 == src && r.3 == 2)) else { continue };
        let added: Vec<(String, Option<i64>)> = sqlx::query_as(
            "select text, search_volume from suggestions where search_id = $1
               and lower(trim(text)) not in (select lower(trim(text)) from suggestions where search_id = $2)
             order by search_volume desc nulls last, text",
        )
        .bind(new.1).bind(old.1).fetch_all(&st.pool).await.map_err(err)?;
        let removed: i64 = sqlx::query_scalar(
            "select count(*) from suggestions where search_id = $2
               and lower(trim(text)) not in (select lower(trim(text)) from suggestions where search_id = $1)",
        )
        .bind(new.1).bind(old.1).fetch_one(&st.pool).await.map_err(err)?;
        let added: Vec<(String, Option<i64>)> = added.into_iter().filter(|(t, v)| {
            let mut x = Suggestion::new(t.clone(), "", "");
            x.search_volume = *v;
            !crate::domain::is_noise(&keyword, &x)
        }).collect();
        out.push(EngineChange { source: src, since: ssr::humanise_age(old.2), added, removed: removed as usize });
    }
    Ok(out)
}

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

/// What the web says about one claim of a draft.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct ClaimFix {
    /// "correct", "wrong" or "unsure"
    pub verdict: String,
    /// The claim rewritten with the right figure, when it was wrong
    pub replacement: Option<String>,
    pub note: String,
    pub source: Option<String>,
}

/// Looks one claim up on the web through Perplexity (~$0.0065) and asks for
/// a corrected wording when the figure is wrong.
#[server(SearchClaim, "/api")]
pub async fn search_claim(draft_id: String, claim: String, sentence: String) -> Result<ClaimFix, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&draft_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::draft_access(&st.pool, uid, true).await?;
    let Some(p) = crate::providers::dataforseo_from_env().map_err(|e| ServerFnError::new(e.to_string()))? else {
        return Err(ServerFnError::new("Searching the web needs DataForSEO credentials in Settings"));
    };
    let prompt = format!(
        "Fact-check one claim from an article, using current sources on the web.\n\
         Sentence: «{sentence}»\nClaim to check: «{claim}»\n\n\
         Reply in exactly three lines, nothing else:\n\
         VERDICT: CORRECT or WRONG or UNSURE\n\
         REPLACEMENT: the claim «{claim}» rewritten with the correct fact, same language and about the same length; or - if it is correct or you are unsure\n\
         NOTE: one short sentence on what the sources say, in the language of the sentence"
    );
    let (answer, urls) = p.ask_perplexity(&prompt).await.map_err(|e| ServerFnError::new(e.to_string()))?;
    let field = |k: &str| answer.lines().find_map(|l| {
        let l = l.trim().trim_start_matches(['*', '-', ' ']);
        l.strip_prefix(k).map(|v| v.trim_start_matches([':', ' ', '*']).trim().trim_matches(['*', '«', '»', '"']).trim().to_string())
    });
    let verdict = match field("VERDICT").unwrap_or_default().to_uppercase() {
        v if v.starts_with("CORRECT") => "correct",
        v if v.starts_with("WRONG") => "wrong",
        _ => "unsure",
    }.to_string();
    let replacement = field("REPLACEMENT").filter(|r| !r.is_empty() && r != "-" && verdict == "wrong" && r != &claim);
    let note = field("NOTE").unwrap_or_else(|| answer.chars().take(200).collect());
    Ok(ClaimFix { verdict, replacement, note, source: urls.into_iter().next() })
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
    ssr::draft_access(&st.pool, uid, false).await?;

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
    // With nothing stored to compare against, every figure is unchecked
    // rather than unbacked; the page says so and offers the web instead.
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
    leptos_axum::redirect("/research");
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
    leptos_axum::redirect("/research");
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
/// Whether a section has anything for the model to read, without calling
/// it: None when it has, or the reason it has not ("nothing asked yet")
#[server(SummariseReady, "/api")]
pub async fn summarise_ready(kind: String, search_id: Option<String>) -> Result<Option<String>, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::project()?;
    let k = crate::summarise::parse(&kind)
        .ok_or_else(|| ServerFnError::new(format!("unknown section: {kind}")))?;
    let uid = match search_id.as_deref().filter(|s| !s.is_empty()) {
        Some(s) => Some(uuid::Uuid::parse_str(s).map_err(|_| ServerFnError::new("bad id"))?),
        None => None,
    };
    if let Some(id) = uid {
        ssr::own_search(&st.pool, id).await?;
    }
    Ok(crate::summarise::facts(&st.pool, k, uid, project).await.err().map(|e| e.to_string()))
}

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
                    day: c.3.format("%b %-d").to_string(),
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
                // Set the theme before anything paints, so a dark page never
                // flashes white. The choice lives in localStorage.
                <script>"try{var q=new URLSearchParams(location.search).get('theme');if(q==='dark'||q==='light')localStorage.setItem('atp.theme',q);if(localStorage.getItem('atp.theme')==='dark')document.documentElement.setAttribute('data-theme','dark')}catch(e){}"</script>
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
    provide_context(PageName(RwSignal::new(None)));

    view! {
        <Stylesheet id="leptos" href="/pkg/atp.css"/>
        <Title text="monoask - keyword question explorer"/>
        <Router>
            <Shell>
                <Routes fallback=|| view! { <p class="empty">"Page not found."</p> }.into_view()>
                    <Route path=StaticSegment("") view=LandingPage/>
                    <Route path=StaticSegment("research") view=ResearchPage/>
                    <Route path=(StaticSegment("search"), ParamSegment("id")) view=SearchPage/>
                    <Route path=StaticSegment("briefs") view=BriefsPage/>
                    <Route path=StaticSegment("articles") view=ArticlesPage/>
                    <Route path=StaticSegment("people") view=PeoplePage/>
                    <Route path=StaticSegment("calendar") view=CalendarPage/>
                    <Route path=StaticSegment("connectors") view=ConnectorsPage/>
                    <Route path=StaticSegment("gap") view=GapPage/>
                    <Route path=StaticSegment("youtube") view=YoutubePage/>
                    <Route path=StaticSegment("pages") view=PagesPage/>
                    <Route path=StaticSegment("radar") view=crate::radar::RadarPage/>
                    <Route path=(StaticSegment("brief"), ParamSegment("id")) view=BriefPage/>
                    <Route path=StaticSegment("settings") view=SettingsPage/>
                    <Route path=StaticSegment("projects") view=ProjectsPage/>
                    <Route path=StaticSegment("sign-in") view=SignInPage/>
                    <Route path=StaticSegment("welcome") view=LandingPage/>
                    <Route path=StaticSegment("sign-out") view=SignOutPage/>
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
    let public = move || matches!(location.pathname.get().as_str(), "/" | "/welcome" | "/sign-in" | "/sign-out" | "/projects");
    let content = children();
    // The sidebar folds to a rail of icons; remembered per browser. The
    // folding only animates once the remembered state is in place, so a
    // page load does not play it.
    let collapsed = RwSignal::new(false);
    let animate = RwSignal::new(false);
    provide_context(SidebarCollapsed(collapsed));
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let stored = web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item("atp.sidebar").ok().flatten());
        collapsed.set(stored.as_deref() == Some("collapsed"));
        set_timeout(move || animate.set(true), std::time::Duration::from_millis(120));
    });
    // A thin orange line along the top edge: how far down the page you are
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let update = || {
            let Some(w) = web_sys::window() else { return };
            let Some(d) = w.document() else { return };
            let Some(bar) = d.query_selector(".app-progress i").ok().flatten() else { return };
            let total = d.document_element().map_or(0.0, |e| e.scroll_height() as f64)
                - w.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
            let p = if total > 8.0 { (w.scroll_y().unwrap_or(0.0) / total).clamp(0.0, 1.0) } else { 0.0 };
            if let Some(h) = wasm_bindgen::JsCast::dyn_ref::<web_sys::HtmlElement>(&bar) {
                let _ = h.style().set_property("transform", &format!("scaleX({p:.4})"));
            }
        };
        update();
        let a = window_event_listener(leptos::ev::scroll, move |_| update());
        let b = window_event_listener(leptos::ev::resize, move |_| update());
        let h = send_wrapper::SendWrapper::new((a, b));
        on_cleanup(move || {
            let (a, b) = h.take();
            a.remove();
            b.remove();
        });
    });
    view! {
        <div class="app-layout" class:is-public=public class:is-collapsed=move || collapsed.get() && !public()
            data-anim=move || animate.get().then_some("")>
            {move || (!public()).then(|| view! { <div class="app-progress" aria-hidden="true"><i></i></div> })}
            {move || (!public()).then(|| view! { <AppSidebar/> })}
            <main class="app-main" id="main-content" tabindex="-1">
                <div class="app-body">
                    {move || (!public()).then(|| view! { <Breadcrumbs/> })}
                    {content}
                </div>
                {move || (!public()).then(|| view! { <AppFooter/> })}
            </main>
        </div>
    }
}

/// Whether the sidebar is folded to its rail of icons
#[derive(Clone, Copy)]
struct SidebarCollapsed(RwSignal<bool>);

/// The workspace footer: the name, the few places worth reaching from
/// anywhere, and the year
#[component]
fn AppFooter() -> impl IntoView {
    view! {
        <footer class="app-foot">
            <a class="app-foot__brand" href="/">"monoask"<i class="wm-dot">"."</i></a>
            <nav class="app-foot__links" aria-label="Footer">
                <a href="/projects">"Projects"</a>
                <a href="/settings">"Settings"</a>
                <a href="/v1/openapi.yaml">"API"</a>
                <a href="/">"Home page"</a>
            </nav>
            <span class="app-foot__c">"© 2026 monoask"</span>
        </footer>
    }
}

/// Where to send someone who wants in: Clerk's sign-in when it is on,
/// straight into the workspace when auth is off.
fn enter_href(clerk: bool) -> &'static str {
    if clerk { "/sign-in" } else { "/projects" }
}

/// Public product page with the way in: the monoask landing (src/landing).
/// It waits for the auth check so its calls to action lead to the right door.
#[component]
fn LandingPage() -> impl IntoView {
    let info = Resource::new(|| (), |_| auth_info());
    view! {
        <Title text="monoask: o co ludzie pytają wyszukiwarkę"/>
        <Suspense fallback=|| ()>
            {move || Suspend::new(async move {
                let clerk = info.await.ok().is_some_and(|i| i.clerk);
                view! { <crate::landing::CleanLanding enter=enter_href(clerk)/> }
            })}
        </Suspense>
    }
}

#[derive(Clone)]
struct SidebarResults {
    /// The researched keyword, shown as the section's name and tied to Research
    keyword: String,
    tabs: Vec<(String, usize)>,
    active: RwSignal<usize>,
    /// The result's open view (overview, phrases, …), switched from the sidebar too
    pane: RwSignal<usize>,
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
    let SidebarCollapsed(folded) = expect_context::<SidebarCollapsed>();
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
    // An orange bracket from the Research link down to this result's name in
    // the sidebar, so the result's sections read as belonging to Research.
    // Measured, because the space between depends on the nav above.
    let bracket = RwSignal::new(None::<(f64, f64)>);
    #[cfg(feature = "hydrate")]
    {
        let measure = move || {
            let found = (|| {
                let doc = web_sys::window()?.document()?;
                let wrap = doc.get_element_by_id("sidebar-navigation")?.get_bounding_client_rect();
                let link = doc.query_selector(".sidebar-global-nav a[href='/research']").ok()??.get_bounding_client_rect();
                let name = doc.query_selector(".cat-nav__name").ok()??.get_bounding_client_rect();
                if link.height() == 0.0 || name.height() == 0.0 {
                    return None;
                }
                let top = link.top() + link.height() / 2.0 - wrap.top();
                let bottom = name.top() + name.height() / 2.0 - wrap.top();
                (bottom > top).then_some((top, bottom - top))
            })();
            bracket.try_set(found);
        };
        Effect::new(move |_| {
            let _ = location.pathname.get();
            let _ = open.get();
            if results.with(|r| r.is_none()) {
                bracket.set(None);
                return;
            }
            request_animation_frame(measure);
        });
        let handle = window_event_listener(leptos::ev::resize, move |_| measure());
        on_cleanup(move || handle.remove());
    }
    let links = [
        (
            "/research",
            "Research",
            "M10 3a7 7 0 1 0 0 14 7 7 0 0 0 0-14M15 15l6 6",
        ),
        (
            "/briefs",
            "Content briefs",
            "M6 3h9l4 4v14H6zM14 3v5h5M9 12h7M9 16h5",
        ),
        ("/articles", "Articles", "M5 4h14v16H5zM8 8h8M8 12h8M8 16h5"),
        ("/calendar", "Calendar", "M4 6h16v14H4zM4 10h16M8 3v5M16 3v5"),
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
                <a class="sidebar-brand" href="/research" on:click=move |_| close_sidebar(open, true) aria-label="monoask">
                    <span class="sidebar-brand__full">"monoask"<i class="wm-dot">"."</i></span>
                    <span class="sidebar-brand__short" aria-hidden="true">"m"<i class="wm-dot">"."</i></span>
                </a>
                <button type="button" class="sidebar-collapse"
                    aria-label=move || if folded.get() { "Show sidebar" } else { "Hide sidebar" }
                    title=move || if folded.get() { "Show sidebar" } else { "Hide sidebar" }
                    aria-pressed=move || folded.get().to_string()
                    on:click=move |_| {
                        folded.update(|c| *c = !*c);
                        #[cfg(feature = "hydrate")]
                        if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
                            let _ = s.set_item("atp.sidebar", if folded.get_untracked() { "collapsed" } else { "open" });
                        }
                    }>
                    <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                        <rect x="3.5" y="4.5" width="17" height="15" rx="3"/>
                        <path class="sidebar-collapse__rail" d="M9.5 4.5v15"/>
                        <path class="sidebar-collapse__chev" d="M15.5 9.5 13 12l2.5 2.5"/>
                    </svg>
                </button>
                <button id="sidebar-menu-toggle" class="sidebar-menu-toggle" type="button"
                    aria-controls="sidebar-navigation" aria-expanded=move || open.get().to_string()
                    on:click=move |_| open.update(|value| *value = !*value)>
                    {move || if open.get() { "Close" } else { "Menu" }}
                </button>
            </div>
            <div id="sidebar-navigation" class="sidebar-navigation" class:is-open=move || open.get()>
                {move || bracket.get().map(|(top, height)| view! {
                    <span class="sub-link" aria-hidden="true" style=format!("top:{top:.1}px;height:{height:.1}px")></span>
                })}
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
                        <a href=href title=label aria-current=move || {
                            let pathname = location.pathname.get();
                            let active = match href {
                                "/research" => pathname == "/research" || pathname.starts_with("/search/"),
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
                    <a class="sidebar-settings-link" title="Connectors" aria-current=move || (location.pathname.get() == "/connectors").then_some("page") href="/connectors">
                        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                            <path d="M9 7V3M15 7V3M7 7h10v4a5 5 0 0 1-10 0zM12 16v5"/>
                        </svg>
                        <span>"Connectors"</span>
                    </a>
                    <a class="sidebar-settings-link" title="People" aria-current=move || (location.pathname.get() == "/people").then_some("page") href="/people">
                        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                            <circle cx="9" cy="8" r="3.5"/><path d="M2.5 20a6.5 6.5 0 0 1 13 0"/><path d="M16 4.5a3.5 3.5 0 0 1 0 7M18 14a6.5 6.5 0 0 1 3.5 6"/>
                        </svg>
                        <span>"People"</span>
                    </a>
                    <a class="sidebar-settings-link" title="Settings" aria-current=move || (location.pathname.get() == "/settings").then_some("page") href="/settings">
                        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                            <circle cx="12" cy="12" r="3"/>
                            <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h0a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51h0a1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v0a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>
                        </svg>
                        <span>"Settings"</span>
                    </a>
                    <a href="/" title="Home page">
                        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                            <path d="M3 10.5 12 3l9 7.5"/><path d="M5 9.5V21h14V9.5"/><path d="M10 21v-6h4v6"/>
                        </svg>
                        <span>"Home page"</span>
                    </a>
                    <ThemeToggle/>
                    <SignOutLink/>
                </nav>
            </div>
        </aside>
    }
}

#[component]
fn ResultNavigation(navigation: SidebarResults) -> impl IntoView {
    let SidebarDisclosure(open) = expect_context::<SidebarDisclosure>();
    let active_tab = navigation.active;
    let navigation_pane = navigation.pane;
    let tab_count = navigation.tabs.len();
    #[cfg(feature = "hydrate")]
    let tab_ids = StoredValue::new(
        navigation
            .tabs
            .iter()
            .map(|(label, _)| format!("tab-{}", label.to_lowercase()))
            .collect::<Vec<_>>(),
    );
    // The result's views as links; the marker on the rail slides to the open one
    let pane = navigation.pane;
    let marker = RwSignal::new(None::<(f64, f64)>);
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let i = pane.get();
        request_animation_frame(move || {
            use wasm_bindgen::JsCast;
            let m = document()
                .query_selector(&format!(".sidebar-section-links [data-pane='{i}']"))
                .ok()
                .flatten()
                .and_then(|l| l.dyn_into::<web_sys::HtmlElement>().ok())
                .map(|l| (l.offset_top() as f64, l.offset_height() as f64));
            marker.set(m);
        });
    });
    view! {
        <nav class="cat-nav" aria-label="Result navigation">
            <p class="sidebar-label cat-nav__name" title=navigation.keyword.clone()>{navigation.keyword.clone()}</p>
            <div class="category-tabs" role="tablist" aria-label="Wheel categories" aria-orientation="vertical">
                {navigation.tabs.into_iter().enumerate().map(|(index, (label, n))| {
                    let panel_id = format!("cat-{}", label.to_lowercase());
                    let tab_id = format!("tab-{}", label.to_lowercase());
                    view! {
                        <button type="button" role="tab" id=tab_id aria-controls=panel_id
                            aria-selected=move || (active_tab.get() == index).to_string()
                            data-inview=move || (active_tab.get() == index && pane.get() == 2).then_some("")
                            tabindex=move || if active_tab.get() == index { "0" } else { "-1" }
                            on:click=move |_| {
                                active_tab.set(index);
                                navigation_pane.set(2);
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
                <span class="section-marker" aria-hidden="true"
                    style=move || marker.get().map_or("opacity:0".to_string(), |(y, h)| format!("transform:translateY({y:.0}px);height:{h:.0}px"))></span>
                {result_page::PANES.iter().enumerate().map(|(i, name)| view! {
                    <button type="button" class="section-link" data-pane=i.to_string()
                        aria-current=move || (pane.get() == i).then_some("page")
                        on:click=move |_| {
                            pane.set(i);
                            close_sidebar(open, true);
                            #[cfg(feature = "hydrate")]
                            if let Some(w) = web_sys::window() {
                                if w.scroll_y().unwrap_or(0.0) > 400.0 {
                                    w.scroll_to_with_x_and_y(0.0, 0.0);
                                }
                            }
                        }>{*name}</button>
                }).collect_view()}
            </div>
        </nav>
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

/// Phrases grouped into the topics they belong to.
///
/// Each cluster carries a `pick` checkbox with its label as the value, so it
/// feeds the same brief form as an individual phrase does. Picking a cluster
/// asks for one brief on the topic, which is what a writer wants; the member
/// phrases are the long tail that brief will cover.
#[component]
fn Clusters(id: String, seed: String, items: Vec<Suggestion>) -> impl IntoView {
    use crate::aeo::clusters::{mix, outline, page_kind, trend};
    let all = crate::aeo::cluster(&seed, &items);
    let total = items.len();
    // Singletons are phrases, not topics; they stay in the lists below.
    let clusters: Vec<crate::aeo::Cluster> = all.into_iter().filter(|c| c.len() > 1).collect();
    let in_clusters: usize = clusters.iter().map(|c| c.len()).sum();
    let n = clusters.len();
    let has_cpc = clusters.iter().any(|c| c.cpc.is_some());
    let max_vol = clusters.iter().map(|c| c.volume).max().unwrap_or(1).max(1);
    // per topic, computed once: kind, mix, 12 months, change a year
    let facts: Vec<(&'static str, [usize; 4], Vec<i64>, Option<i32>)> = clusters
        .iter()
        .map(|c| {
            let (m, y) = trend(c);
            (page_kind(c), mix(c), m, y)
        })
        .collect();
    const PREVIEW: usize = 12;
    const GROWING: i32 = 10;
    let open = RwSignal::new(Vec::<usize>::new());
    let full = RwSignal::new(Vec::<usize>::new());
    let show_all = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    // 0 searches, 1 phrases, 2 CPC, 3 name, 4 growth
    let sort = RwSignal::new(0usize);
    // 0 all, 1 not covered, 2 growing
    let only = RwSignal::new(0usize);
    // false table, true map
    let map = RwSignal::new(false);

    // what the project already has, matched on the topic or any of its phrases
    let id_c = id.clone();
    let coverage = LocalResource::new(move || topic_coverage(id_c.clone()));
    let id_d = id.clone();
    let diff = LocalResource::new(move || compare_search(id_d.clone()));
    let data = StoredValue::new(clusters);
    let facts = StoredValue::new(facts);
    let seed_s = StoredValue::new(seed);
    let covered = Memo::new(move |_| {
        let list: Vec<Covered> = coverage.get().and_then(|r| r.ok()).unwrap_or_default();
        data.with_value(|c| {
            c.iter()
                .map(|t| {
                    let mut best: Option<Covered> = None;
                    for k in &list {
                        let hit = k.topic == t.label.to_lowercase() || t.phrases.iter().any(|p| p.text.to_lowercase() == k.topic);
                        let rank = |x: &str| match x { "page" => 3, "draft" => 2, _ => 1 };
                        if hit && best.as_ref().is_none_or(|b| rank(&k.kind) > rank(&b.kind)) {
                            best = Some(k.clone());
                        }
                    }
                    best
                })
                .collect::<Vec<_>>()
        })
    });
    let n_uncovered = Memo::new(move |_| covered.with(|c| c.iter().filter(|x| x.is_none()).count()));
    let n_growing = facts.with_value(|f| f.iter().filter(|x| x.3.is_some_and(|y| y >= GROWING)).count());

    let order = Memo::new(move |_| {
        let k = sort.get();
        data.with_value(|c| {
            facts.with_value(|f| {
                let mut idx: Vec<usize> = (0..c.len()).collect();
                idx.sort_by(|&a, &b| {
                    let (x, y) = (&c[a], &c[b]);
                    match k {
                        1 => y.len().cmp(&x.len()),
                        2 => y.cpc.unwrap_or(-1.0).total_cmp(&x.cpc.unwrap_or(-1.0)),
                        3 => x.label.cmp(&y.label),
                        4 => f[b].3.unwrap_or(i32::MIN).cmp(&f[a].3.unwrap_or(i32::MIN)),
                        _ => y.volume.cmp(&x.volume),
                    }
                });
                idx
            })
        })
    });
    let visible = Memo::new(move |_| {
        let q = query.get().trim().to_lowercase();
        let filt = only.get();
        let all = show_all.get() || !q.is_empty() || filt != 0;
        let ord = order.get();
        let cov = covered.get();
        data.with_value(|c| {
            facts.with_value(|f| {
                let mut v = vec![false; c.len()];
                let mut shown = 0;
                for i in ord {
                    let hit = q.is_empty() || c[i].label.to_lowercase().contains(&q) || c[i].phrases.iter().any(|p| p.text.to_lowercase().contains(&q));
                    let pass = match filt {
                        1 => cov.get(i).is_some_and(|x| x.is_none()),
                        2 => f[i].3.is_some_and(|y| y >= GROWING),
                        _ => true,
                    };
                    if hit && pass && (all || shown < PREVIEW) {
                        v[i] = true;
                        shown += 1;
                    }
                }
                v
            })
        })
    });
    let id_s = StoredValue::new(id);

    view! {
        <section class="clusters tp-table" id="topics">
            <div class="tt-hd">
                <h2>"Topics" <span class="count">{format!("{n}")}</span></h2>
                <span class="tt-k">{format!("{in_clusters} of {total} phrases · one article per topic; open one to see what it should cover")}</span>
            </div>
            <div class="tt-tools">
                <input type="search" class="pt-filter" placeholder="Filter topics" aria-label="Filter topics"
                    prop:value=move || query.get() on:input=move |e| query.set(event_target_value(&e))/>
                <div class="rs-seg" role="tablist" aria-label="Show">
                    <button type="button" class="rs-seg__o" data-on=move || (only.get() == 0).then_some("") on:click=move |_| only.set(0)>"All "<span class="rs-n">{n}</span></button>
                    <button type="button" class="rs-seg__o" data-on=move || (only.get() == 1).then_some("") on:click=move |_| only.set(1)>"Not covered "<span class="rs-n">{move || n_uncovered.get()}</span></button>
                    <button type="button" class="rs-seg__o" data-on=move || (only.get() == 2).then_some("") on:click=move |_| only.set(2)>"Growing "<span class="rs-n">{n_growing}</span></button>
                </div>
                <select class="pt-kind" aria-label="Sort topics" prop:value=move || sort.get().to_string()
                    on:change=move |e| sort.set(event_target_value(&e).parse().unwrap_or(0))>
                    <option value="0">"Sort: searches"</option>
                    <option value="4">"Sort: growth"</option>
                    <option value="1">"Sort: phrases"</option>
                    {has_cpc.then(|| view! { <option value="2">"Sort: CPC"</option> })}
                    <option value="3">"Sort: name"</option>
                </select>
                <div class="rs-seg" role="tablist" aria-label="View">
                    <button type="button" class="rs-seg__o" data-on=move || (!map.get()).then_some("") on:click=move |_| map.set(false)>"Table"</button>
                    <button type="button" class="rs-seg__o" data-on=move || map.get().then_some("") on:click=move |_| map.set(true)>"Map"</button>
                </div>
            </div>

            // ---- map: size is searches, colour is growth ----
            <div class="tm-wrap" hidden=move || !map.get()>
                <div class="tm-scale">"falling "<i data-g="0"></i><i data-g="1"></i><i data-g="2"></i><i data-g="3"></i><i data-g="4"></i>" growing · click a topic to open it"</div>
                <div class="tm">
                    {move || {
                        let vis = visible.get();
                        let ord = order.get();
                        let picked: Vec<usize> = ord.into_iter().filter(|i| vis.get(*i).copied().unwrap_or(false)).take(24).collect();
                        let tot: i64 = data.with_value(|c| picked.iter().map(|i| c[*i].volume.max(1)).sum::<i64>()).max(1);
                        picked.into_iter().map(|i| {
                            let (label, vol) = data.with_value(|c| (c[i].label.clone(), c[i].volume));
                            let y = facts.with_value(|f| f[i].3);
                            let g = match y { Some(v) if v >= 40 => 4, Some(v) if v >= GROWING => 3, Some(v) if v > -GROWING => 1, Some(_) => 0, None => 1 };
                            // area as a share of 12 columns x rows; the grid packs them
                            let share = vol.max(1) as f64 / tot as f64;
                            let cells = (share * 72.0).round().max(2.0) as usize;
                            let cols = cells.clamp(2, 6).min(12);
                            let rows = cells.div_ceil(cols).clamp(1, 4);
                            let short = label.to_lowercase().replace(&seed_s.get_value().to_lowercase(), "").trim().to_string();
                            let name = if short.is_empty() { label.clone() } else { short };
                            view! {
                                <button type="button" class="tm-c" data-g=g style=format!("grid-column:span {cols};grid-row:span {rows}") title=label.clone()
                                    on:click=move |_| { map.set(false); open.update(|o| if !o.contains(&i) { o.push(i) }); }>
                                    <b>{name}</b>
                                    <span>{format!("{}{}", format_volume(vol), y.map(|v| format!(" · {}{v}%", if v > 0 { "+" } else { "" })).unwrap_or_default())}</span>
                                </button>
                            }
                        }).collect_view()
                    }}
                </div>
            </div>

            // ---- table ----
            <div hidden=move || map.get()>
            <div class="tt-r tt-r--h"><span></span><span></span><span>"Topic"</span><span>"Type"</span><span>"Mix"</span><span class="tt-n">"Searches / mo"</span><span>"12 months"</span><span>"On your site"</span></div>
            <For each=move || order.get() key=|i| *i children=move |i| {
                let c = data.with_value(|d| d[i].clone());
                let (kind, mx, months, yoy) = facts.with_value(|f| f[i].clone());
                let is_open = move || open.with(|o| o.contains(&i));
                let width = format!("width:{:.0}%", c.volume as f64 / max_vol as f64 * 100.0);
                let first = c.volume == max_vol;
                let tot = mx.iter().sum::<usize>().max(1) as f64;
                let pick_ref = NodeRef::<leptos::html::Input>::new();
                let label_s = StoredValue::new(c.label.clone());
                let (sections, faq) = outline(&seed_s.get_value(), &c);
                let phrase_set: Vec<String> = c.phrases.iter().map(|p| p.text.clone()).collect();
                let top = RwSignal::new(None::<Result<TopicTop, String>>);
                let checking = RwSignal::new(false);
                view! {
                    <div class="tt-item" hidden=move || !visible.with(|v| v.get(i).copied().unwrap_or(false))>
                        <div class="tt-r" data-open=move || is_open().then_some("")>
                            <input type="checkbox" class="pick" node_ref=pick_ref value=c.label.clone() aria-label=format!("Brief the topic {}", c.label)/>
                            <button type="button" class="tt-chev" aria-expanded=move || is_open().to_string() aria-label="Open the topic"
                                on:click=move |_| open.update(|o| if let Some(p) = o.iter().position(|x| *x == i) { o.remove(p); } else { o.push(i); })>
                                <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M6 4l4 4-4 4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>
                            </button>
                            <span class="tt-name" title=c.label.clone()><b>{c.label.clone()}</b><em>{format!("{} phrases", c.len())}</em></span>
                            <span><span class="tt-type" data-k=kind>{kind}</span></span>
                            <span class="tt-mix" title=format!("{} questions · {} comparisons · {} with prepositions · {} other", mx[0], mx[1], mx[2], mx[3])>
                                {mx.iter().enumerate().filter(|(_, v)| **v > 0).map(|(k, v)| view! { <i data-m=k style=format!("width:{:.1}%", *v as f64 / tot * 100.0)></i> }).collect_view()}
                            </span>
                            <span class="tt-vol"><span class="tt-bar" data-top=first.then_some("")><i style=width></i></span><b>{format_volume(c.volume)}</b></span>
                            <span class="tt-tr">
                                {(!months.is_empty()).then(|| view! { <Sparkline values=months.clone()/> })}
                                {yoy.map(|y| view! { <em data-up=(y >= GROWING).then_some("")>{format!("{}{y}%", if y > 0 { "+" } else { "" })}</em> })}
                            </span>
                            <span class="tt-cov">{move || match covered.with(|c| c.get(i).cloned().flatten()) {
                                None if coverage.get().is_none() => view! { <span class="bf-k">"…"</span> }.into_any(),
                                None => view! { <span data-no="">"Not covered"</span> }.into_any(),
                                Some(k) if k.kind == "page" => view! { <span title=k.at.clone()>"Page"</span> }.into_any(),
                                Some(k) if k.kind == "draft" => view! { <a href=format!("/brief/{}", k.at)>"Draft written"</a> }.into_any(),
                                Some(k) => view! { <a href=format!("/brief/{}", k.at)>"Brief"</a> }.into_any(),
                            }}</span>
                        </div>
                        <div class="tt-ex tt-panel" hidden=move || !is_open()>
                            <div class="tt-pg">
                                <div class="tt-box">
                                    <h4>"What the article should cover" <span>{format!("{} phrases in {} sections{}", c.len(), sections.len(), c.cpc.map(|x| format!(" · CPC ${x:.2}")).unwrap_or_default())}</span></h4>
                                    <ul class="tt-ol">
                                        {sections.iter().map(|s| view! {
                                            <li><div><b><em>"H2"</em>{s.title.clone()}</b>
                                                <span>{s.phrases.iter().skip(1).take(4).cloned().collect::<Vec<_>>().join(" · ")}{(s.phrases.len() > 5).then(|| format!(" · +{}", s.phrases.len() - 5))}</span></div>
                                                <i>{if s.volume > 0 { format_volume(s.volume) } else { String::new() }}</i></li>
                                        }).collect_view()}
                                    </ul>
                                    {(!faq.is_empty()).then(|| view! {
                                        <div class="tt-faq"><span class="bf-k">{format!("FAQ · {} question{}", faq.len(), if faq.len() == 1 { "" } else { "s" })}</span>
                                            <ul>{faq.iter().take(6).map(|q| view! { <li>{q.clone()}</li> }).collect_view()}</ul></div>
                                    })}
                                </div>
                                <div class="tt-side">
                                    <div class="tt-box">
                                        <h4>"Top on Google" <span>"for the topic's name"</span></h4>
                                        {move || match top.get() {
                                            None => view! { <p class="bf-k">"Who ranks for it and whether your site is there. About $0.002."</p> }.into_any(),
                                            Some(Err(e)) => view! { <p class="error">{e}</p> }.into_any(),
                                            Some(Ok(t)) => view! {
                                                <ol class="tt-serp">
                                                    {t.domains.iter().take(3).map(|d| view! { <li data-you=(d == &t.site).then_some("")>{d.clone()}</li> }).collect_view()}
                                                </ol>
                                                <p class="tt-you" data-in=t.site_rank.is_some().then_some("")>{match (t.site.is_empty(), t.site_rank) {
                                                    (true, _) => "Set your site in Settings to see where it ranks.".to_string(),
                                                    (false, Some(r)) => format!("{} is #{r}", t.site),
                                                    (false, None) => format!("{} is not in the top 10", t.site),
                                                }}</p>
                                            }.into_any(),
                                        }}
                                        <button type="button" class="bf-btn tt-check" disabled=move || checking.get()
                                            on:click=move |_| {
                                                checking.set(true);
                                                let (id, t) = (id_s.get_value(), label_s.get_value());
                                                leptos::task::spawn_local(async move {
                                                    let r = topic_top_check(id, t).await.map_err(|e| plain_error(&e));
                                                    top.set(Some(r));
                                                    checking.set(false);
                                                });
                                            }>
                                            {move || if checking.get() { "Checking…" } else if top.get().is_some() { "Check again" } else { "Check Google" }}
                                        </button>
                                    </div>
                                    <div class="tt-box">
                                        <h4>"Since the last run"</h4>
                                        {move || {
                                            let d = diff.get().and_then(|r| r.ok()).flatten();
                                            match d {
                                                None => view! { <p class="bf-k">"Nothing to compare yet: this is the first run of the keyword."</p> }.into_any(),
                                                Some(d) => {
                                                    let new: Vec<Suggestion> = d.added.iter().filter(|p| phrase_set.contains(&p.text)).cloned().collect();
                                                    if new.is_empty() {
                                                        view! { <p class="bf-k">"No new phrases in this topic."</p> }.into_any()
                                                    } else {
                                                        view! { <ul class="tt-new">{new.into_iter().take(5).map(|p| view! {
                                                            <li><span><i>"new"</i>{p.text}</span><em>{p.search_volume.map(format_volume).unwrap_or_default()}</em></li>
                                                        }).collect_view()}</ul> }.into_any()
                                                    }
                                                }
                                            }
                                        }}
                                    </div>
                                </div>
                            </div>
                            <details class="tt-allp">
                                <summary>{format!("All {} phrases, to brief one by one", c.len())}</summary>
                                <div>
                                {c.phrases.iter().enumerate().map(|(j, p)| view! {
                                    <label class="tt-p" hidden={move || j > 7 && !full.with(|f| f.contains(&i))}>
                                        <input type="checkbox" class="pick" value=p.text.clone() aria-label=format!("Brief {}", p.text)/>
                                        <span>{p.text.clone()}</span>
                                        <em>{p.search_volume.map(format_volume).unwrap_or_default()}</em>
                                    </label>
                                }).collect_view()}
                                {(c.len() > 8).then(|| {
                                    let extra = c.len() - 8;
                                    view! {
                                        <button type="button" class="tt-more" on:click=move |_| full.update(|f| if let Some(p) = f.iter().position(|x| *x == i) { f.remove(p); } else { f.push(i); })>
                                            {move || if full.with(|f| f.contains(&i)) { "Show fewer".to_string() } else { format!("+{extra} more phrases") }}
                                        </button>
                                    }
                                })}
                                </div>
                            </details>
                            <div class="tt-acts">
                                <button type="button" class="bf-btn bf-btn--primary" on:click=move |_| {
                                    #[cfg(feature = "hydrate")]
                                    if let Some(el) = pick_ref.get() {
                                        // click() ticks it and fires the bubbling change the brief bar counts
                                        if !el.checked() {
                                            el.click();
                                        }
                                    }
                                    #[cfg(not(feature = "hydrate"))]
                                    let _ = pick_ref;
                                }>"Tick for a brief"</button>
                                <span class="bf-k">"Then Create brief at the bottom of the page."</span>
                            </div>
                        </div>
                    </div>
                }
            }/>
            {(n > PREVIEW).then(|| view! {
                <button type="button" class="tt-all" hidden=move || only.get() != 0 on:click=move |_| show_all.update(|v| *v = !*v)>
                    {move || if show_all.get() { "Show fewer".to_string() } else { format!("Show all {n} topics ›") }}
                </button>
            })}
            </div>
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
    let stroke = "stroke:var(--ink-3)";
    view! {
        <svg class="spark" viewBox=format!("0 0 {w} {h}") width=w height=h aria-hidden="true">
            <polyline points=points fill="none" style=stroke stroke-width="1.5"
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

    // One intent for every phrase says nothing per row: say it once instead
    let stats_n = stats.len();
    let one_intent = stats.first().map(|s| s.0.label()).unwrap_or_default().to_string();
    let show_intent = stats_n > 1;
    let _ = &search_id;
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
    // A column of zeros is noise: Asked shows only when someone asks
    let has_ai = classified.iter().any(|(_, s)| s.ai_volume.unwrap_or(0) > 0);
    let ai_fetched = classified.iter().any(|(_, s)| s.ai_volume.is_some());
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

    // the phrase open in the side pane
    let focus = RwSignal::new(None::<Suggestion>);
    let max_vol = classified.iter().filter_map(|(_, s)| s.search_volume).max().unwrap_or(1).max(1);
    let all_items = StoredValue::new(classified.iter().map(|(_, s)| s.clone()).collect::<Vec<_>>());
    let mix: Vec<(&'static str, &'static str, usize)> = stats.iter().map(|(i, n, _)| (i.slug(), i.label(), *n)).collect();
    let th = move |key: &'static str, label: &'static str, title: &'static str, num: bool| view! {
        <th class=if num { "num" } else { "" } title=title>
            <button type="button" class="pt2-sort" data-on=move || (sort.get() == key).then_some("") on:click=move |_| sort.set(key)>{label}</button>
        </th>
    };

    view! {
        <section class="intent pt2" id="intent">
            <div class="pt2-hd">
                <h2>"Phrases" <span class="count">{format!("{total}")}</span></h2>
                <span class="bf-k">"click a column to sort · click a phrase for its details · tick phrases to brief them"</span>
            </div>
            {(stats_n == 1).then(|| view! {
                <p class="hint">{format!("All {}: one kind of search, so no intent column.", one_intent.to_lowercase())}</p>
            })}
            {show_intent.then(|| view! {
                <div class="pt2-mix">
                    <div class="pt2-mix__l">{mix.iter().map(|(slug, label, n)| view! {
                        <span><i data-i=*slug></i><b>{format!("{}%", n * 100 / total.max(1))}</b>{*label}</span>
                    }).collect_view()}</div>
                    <div class="pt2-mix__bar">{mix.iter().map(|(slug, _, n)| view! {
                        <i data-i=*slug style=format!("flex:{} 1 0", (*n).max(1))></i>
                    }).collect_view()}</div>
                </div>
            })}

            <div class="pt2-bar">
                <input type="search" class="pt-filter" placeholder="Filter phrases"
                       aria-label="Filter phrases"
                       on:input=move |ev| { limit.set(25); query.set(event_target_value(&ev)) }
                       prop:value=move || query.get()/>
                {show_intent.then(|| view! {
                    <div class="rs-seg" role="tablist" aria-label="Intent">
                        <button type="button" class="rs-seg__o" data-on=move || active.get().is_none().then_some("") on:click=move |_| active.set(None)>"All "<span class="rs-n">{total}</span></button>
                        {stats.iter().map(|(intent, n, median)| {
                            let slug = intent.slug();
                            let tip = match median { Some(c) => format!("{} · median CPC ${c:.2}", intent.advice()), None => intent.advice().to_string() };
                            view! {
                                <button type="button" class="rs-seg__o" title=tip data-on=move || (active.get() == Some(slug)).then_some("")
                                    on:click=move |_| active.update(|a| *a = if *a == Some(slug) { None } else { Some(slug) })>
                                    {intent.label()}" "<span class="rs-n">{*n}</span>
                                </button>
                            }
                        }).collect_view()}
                    </div>
                })}
                {(has_trend && n_rising > 0).then(|| view! {
                    <button type="button" class="pt2-tg" data-on=move || rising.get().then_some("")
                            title="Search volume up at least 20% over the past year"
                            on:click=move |_| { limit.set(25); rising.update(|r| *r = !*r) }>"Rising "<span>{n_rising}</span></button>
                })}
                {(has_ai && n_asked > 0).then(|| view! {
                    <button type="button" class="pt2-tg" data-on=move || asked.get().then_some("")
                            title="Words of this phrase turn up in questions at least 5% as often as the phrase is googled. Asked of assistants, not typed into Google."
                            on:click=move |_| { limit.set(25); asked.update(|a| *a = !*a) }>"Asked, not googled "<span>{n_asked}</span></button>
                })}
                {(has_competition && n_overlooked > 0).then(|| view! {
                    <button type="button" class="pt2-tg" data-on=move || overlooked.get().then_some("")
                            title="Searched at least 100 times a month with a paid competition index under 30"
                            on:click=move |_| { limit.set(25); overlooked.update(|o| *o = !*o) }>"Overlooked "<span>{n_overlooked}</span></button>
                })}
                <span class="filter-count">
                    {move || {
                        let n = matched_bar();
                        if n == total { format!("{total} phrases") } else { format!("{n} of {total}") }
                    }}
                </span>
            </div>
            {move || active.get().and_then(|slug| {
                order.iter().find(|i| i.slug() == slug).map(|i| view! { <p class="intent-advice pt2-advice">{i.advice()}</p> })
            })}
            {(!has_trend).then(|| view! { <p class="hint pt2-pad">"No trend data for this run; Run again fetches it."</p> })}
            {(bing_possible && !has_bing && !is_bing_run).then(|| view! { <p class="hint pt2-pad">"No Bing numbers for this run; Run again fetches them."</p> })}
            {(!ai_fetched).then(|| view! { <p class="hint pt2-pad">"No Asked figures for this run; Run again fetches them."</p> })}

            <div class="pt2-split" data-pane=move || focus.with(|f| f.is_some()).then_some("")>
            <div class="phrase-table-scroll" role="region" tabindex="0" aria-label="Phrases and trends data">
            <table class="intent-table pt2-t" data-intent=show_intent.then_some("")>
                <thead>
                    <tr>
                        <th class="pick-col"><span class="visually-hidden">"Pick"</span></th>
                        {th("alpha", "Phrase", "", false)}
                        {th("volume", if is_bing_run { "Searches on Bing" } else { "Searches" }, "Monthly searches", true)}
                        {has_bing.then(|| th("bing", "Bing", "Monthly searches on Bing, from Microsoft Advertising", true))}
                        {has_trend.then(|| th("trend", "Trend, a year", "Twelve months of volume, and the change over the year", true))}
                        {has_ai.then(|| th("ai", "Asked", "How often this phrase's words appear in questions (DataForSEO, modelled from Google's People Also Ask). A relative figure, not a count of AI queries.", true))}
                        {th("cpc", "CPC", "Cost per click", true)}
                        {has_competition.then(|| th("competition", "Competition", "How many advertisers bid on this phrase, 0-100; sorted least first", false))}
                        {show_intent.then(|| view! { <th>"Intent"</th> })}
                    </tr>
                </thead>
                <tbody>
                    {move || {
                        let all = rows();
                        let shown = limit.get().min(all.len());
                        all.into_iter().take(shown).map(|(intent, s)| {
                            let s_f = s.clone();
                            let text_f = s.text.clone();
                            let is_focus = move || focus.with(|f| f.as_ref().is_some_and(|f| f.text == text_f));
                            let vol_w = s.search_volume.map(|v| v as f64 / max_vol as f64 * 100.0).unwrap_or(0.0);
                            view! {
                                <tr data-focus=move || is_focus().then_some("")>
                                    <td class="pick-col">
                                        <input type="checkbox" class="pick" value=s.text.clone() aria-label=format!("Pick {}", s.text)/>
                                    </td>
                                    <td>
                                        <button type="button" class="pt2-ph" on:click=move |_| focus.update(|f| {
                                            *f = if f.as_ref().is_some_and(|f| f.text == s_f.text) { None } else { Some(s_f.clone()) };
                                        })>{s.text.clone()}</button>
                                    </td>
                                    <td class="num">
                                        <span class="pt2-vol"><i style=format!("width:{:.1}%", vol_w.max(1.5))></i><b>{s.search_volume.map(format_volume).unwrap_or_default()}</b></span>
                                    </td>
                                    {has_bing.then(|| view! { <td class="num bing-cell">{s.bing_volume.map(format_volume).unwrap_or_default()}</td> })}
                                    {has_trend.then(|| {
                                        let monthly = s.monthly.clone();
                                        let t = s.trend_yearly;
                                        let up = t.is_some_and(|t| t >= 20);
                                        let label = t.map(|t| format!("{}{}%", if t > 0 { "+" } else { "" }, short_pct(t)));
                                        view! {
                                            <td class="num">
                                                <span class="pt2-tr" data-up=up.then_some("")><Sparkline values=monthly/>{label.map(|l| view! { <em>{l}</em> })}</span>
                                            </td>
                                        }
                                    })}
                                    {has_ai.then(|| {
                                        let ai = s.ai_volume.filter(|v| *v > 0);
                                        let hot = s.is_asked();
                                        view! { <td class="num"><span class="pt2-ask" data-hot=hot.then_some("")>{ai.map(format_volume).unwrap_or_else(|| "–".into())}</span></td> }
                                    })}
                                    <td class="num">{s.cpc.filter(|c| *c > 0.0).map(|c| format!("${c:.2}")).unwrap_or_else(|| "–".into())}</td>
                                    {has_competition.then(|| {
                                        let c = s.competition.unwrap_or(0);
                                        let low = is_overlooked(&s);
                                        view! {
                                            <td><span class="pt2-meter" data-low=low.then_some("") title=s.competition.map(|c| format!("competition {c} of 100")).unwrap_or_default()>
                                                {(0..5).map(|k| view! { <i data-f=(s.competition.is_some() && c > k * 20).then_some("")></i> }).collect_view()}
                                            </span></td>
                                        }
                                    })}
                                    {show_intent.then(|| view! {
                                        <td><span class="pt2-int" data-i=intent.slug()><i></i>{intent.label()}</span></td>
                                    })}
                                </tr>
                            }
                        }).collect_view()
                    }}
                </tbody>
            </table>
            </div>
            {move || focus.get().map(|f| view! { <PhrasePane s=f items=all_items.get_value() on_close=Callback::new(move |_| focus.set(None))/> })}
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

/// 246567 as "247K": a growth that big reads as a size, not a figure.
fn short_pct(t: i32) -> String {
    if t.abs() >= 10_000 { format!("{}K", (t as f64 / 1000.0).round() as i64) } else { group_thousands(t as i64) }
}

/// One phrase up close: its numbers, twelve months, and the phrases made of
/// the same words, with the links out.
#[component]
fn PhrasePane(s: Suggestion, items: Vec<Suggestion>, on_close: Callback<()>) -> impl IntoView {
    let words = |t: &str| { let mut w: Vec<String> = t.to_lowercase().split_whitespace().map(String::from).collect(); w.sort(); w.dedup(); w };
    let mine = words(&s.text);
    let same: Vec<Suggestion> = items.iter().filter(|o| o.text != s.text && words(&o.text) == mine).cloned().collect();
    // phrases that hold every word of this one and add a little
    let longer: Vec<Suggestion> = {
        let mut v: Vec<Suggestion> = items.iter().filter(|o| {
            let w = words(&o.text);
            o.text != s.text && w.len() > mine.len() && w.len() <= mine.len() + 2 && mine.iter().all(|m| w.contains(m))
        }).cloned().collect();
        v.sort_by_key(|o| std::cmp::Reverse(o.search_volume));
        v.truncate(8);
        v
    };
    let t = s.trend_yearly;
    let monthly = s.monthly.clone();
    let line = if monthly.len() > 1 {
        let max = monthly.iter().copied().max().unwrap_or(1).max(1) as f64;
        let n = (monthly.len() - 1) as f64;
        monthly.iter().enumerate().map(|(i, v)| format!("{:.1},{:.1}", i as f64 / n * 300.0, 56.0 - *v as f64 / max * 50.0)).collect::<Vec<_>>().join(" ")
    } else { String::new() };
    let google = format!("https://www.google.com/search?q={}", urlencode(&s.text));
    let comp = match s.competition { Some(c) if c >= 67 => "high", Some(c) if c >= 34 => "medium", Some(_) => "low", None => "unknown" };
    view! {
        <aside class="pt2-pane" aria-label=format!("Details for {}", s.text)>
            <div class="pt2-pane__hd">
                <h4>{s.text.clone()}</h4>
                <button type="button" class="pt2-x" aria-label="Close" on:click=move |_| on_close.run(())>"×"</button>
            </div>
            <span class="bf-k">{format!("{}{}", crate::aeo::classify(&s.text).label(), if same.is_empty() { String::new() } else { format!(" · {} other word order{}", same.len(), if same.len() == 1 { "" } else { "s" }) })}</span>
            <div class="pt2-st">
                <div><b>{s.search_volume.map(format_volume).unwrap_or_else(|| "–".into())}</b><span>"searches a month"</span></div>
                <div><b data-up=t.is_some_and(|t| t >= 20).then_some("")>{t.map(|t| format!("{}{}%", if t > 0 { "+" } else { "" }, group_thousands(t as i64))).unwrap_or_else(|| "–".into())}</b><span>"change over a year"</span></div>
                <div><b>{s.cpc.filter(|c| *c > 0.0).map(|c| format!("${c:.2}")).unwrap_or_else(|| "–".into())}</b><span>{format!("CPC · competition {comp}")}</span></div>
                <div><b>{s.ai_volume.filter(|v| *v > 0).map(format_volume).unwrap_or_else(|| "–".into())}</b><span>"asked of assistants"</span></div>
            </div>
            {(!line.is_empty()).then(|| view! {
                <div class="pt2-box"><h5>"12 months" <span>"Google searches"</span></h5>
                    <svg viewBox="0 0 300 60" preserveAspectRatio="none"><polyline points=line fill="none" stroke=if t.is_some_and(|t| t >= 20) { "var(--accent)" } else { "var(--ink)" } stroke-width="2" vector-effect="non-scaling-stroke"/></svg>
                </div>
            })}
            {(!same.is_empty() || !longer.is_empty()).then(|| view! {
                <div class="pt2-box">
                    {(!same.is_empty()).then(|| view! { <h5>"Same words, other order"</h5><div class="pt2-rel">{same.iter().map(|o| view! { <span>{o.text.clone()}<em>{o.search_volume.map(format_volume).unwrap_or_default()}</em></span> }).collect_view()}</div> })}
                    {(!longer.is_empty()).then(|| view! { <h5>"Longer versions"</h5><div class="pt2-rel">{longer.iter().map(|o| view! { <span>{o.text.clone()}<em>{o.search_volume.map(format_volume).unwrap_or_default()}</em></span> }).collect_view()}</div> })}
                </div>
            })}
            <div class="pt2-acts">
                <a class="bf-btn" href=google target="_blank" rel="noreferrer">"See it on Google ›"</a>
            </div>
        </aside>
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
                <p class="error">{plain_error(&e)}</p>
            })}
        </div>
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

/// Sign-in through Clerk's hosted component. Only reachable when
/// AUTH_MODE=clerk; with auth off, everyone is the local user.
#[component]
fn SignInPage() -> impl IntoView {
    let info = Resource::new(|| (), |_| auth_info());
    view! {
        <section class="signin-card">
            <a class="landing-brand" href="/">"monoask"<i class="wm-dot">"."</i></a>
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
                        <a href="/research">"Go to research"</a>
                    }.into_any(),
                })}
            </Suspense>
        </section>
    }
}

/// Light/dark switch. Flips `data-theme` on <html> and remembers it; the
/// icons swap through CSS, so the button needs no state of its own.
#[component]
pub(crate) fn ThemeToggle() -> impl IntoView {
    view! {
        <button type="button" class="theme-toggle" aria-label="Switch light or dark theme"
            onclick="var d=document.documentElement,k=d.getAttribute('data-theme')==='dark'?'light':'dark';if(k==='dark')d.setAttribute('data-theme','dark');else d.removeAttribute('data-theme');try{localStorage.setItem('atp.theme',k)}catch(e){}">
            <svg class="when-light" viewBox="0 0 24 24" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                <path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/>
            </svg>
            <svg class="when-dark" viewBox="0 0 24 24" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                <circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>
            </svg>
            <span class="when-light">"Dark mode"</span>
            <span class="when-dark">"Light mode"</span>
        </button>
    }
}

/// "Sign out" in the sidebar, only when there is a real sign-in to leave.
#[component]
fn SignOutLink() -> impl IntoView {
    let info = Resource::new(|| (), |_| auth_info());
    view! {
        <Suspense fallback=|| ()>
            {move || info.get().and_then(|r| r.ok()).filter(|i| i.clerk).map(|_| view! {
                <a href="/sign-out" rel="nofollow">
                    <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" focusable="false" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                        <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><path d="m16 17 5-5-5-5"/><path d="M21 12H9"/>
                    </svg>
                    <span>"Sign out"</span>
                </a>
            })}
        </Suspense>
    }
}

/// Ends the Clerk session (its cookies live with Clerk, so the browser SDK
/// has to do it) and lands on the product page. Without Clerk there is no
/// session to end, so it just goes home.
#[component]
fn SignOutPage() -> impl IntoView {
    let info = Resource::new(|| (), |_| auth_info());
    view! {
        <section class="signin-card">
            <a class="landing-brand" href="/">"monoask"<i class="wm-dot">"."</i></a>
            <h1>"Signing out…"</h1>
            <p class="meta"><a href="/">"Go to the home page"</a></p>
            <Suspense fallback=|| ()>
                {move || info.get().and_then(|r| r.ok()).map(|i| match (i.clerk, i.publishable_key) {
                    (true, Some(key)) => view! {
                        <script
                            async
                            crossorigin="anonymous"
                            data-clerk-publishable-key=key
                            src="https://cdn.jsdelivr.net/npm/@clerk/clerk-js@5/dist/clerk.browser.js"
                            onload="window.Clerk.load().then(function(){ return window.Clerk.signOut(); }).finally(function(){ location.replace('/welcome'); })"
                        ></script>
                    }.into_any(),
                    _ => view! { <script>"location.replace('/welcome')"</script> }.into_any(),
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


/// Ask for a change to a finished draft.
///
/// The alternative, writing again from the brief, throws away everything
/// that was fine. An instruction plus the previous text lets the model edit.
#[component]
fn ReviseForm(draft_id: String, open: RwSignal<bool>) -> impl IntoView {
    let action = ServerAction::<ReviseDraft>::new();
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
                ().into_any()
            }}
        </div>
    }
}

/// One doubt from the fact check and what became of it.
#[derive(Clone, Debug, PartialEq)]
struct ClaimSt {
    /// as it reads in the text now
    text: String,
    /// as the check found it
    was: String,
    /// 0 open, 1 searching, 2 searched, 3 resolved
    st: u8,
    fix: Option<ClaimFix>,
    err: Option<String>,
}

/// The sentence of `text` that holds `claim`, for the web search's context.
fn sentence_of(text: &str, claim: &str) -> String {
    let Some(at) = text.find(claim) else { return claim.to_string() };
    let start = text[..at].rfind(['.', '\n', '!', '?']).map(|i| i + 1).unwrap_or(0);
    let end = text[at..].find(['.', '\n', '!', '?']).map(|i| at + i + 1).unwrap_or(text.len());
    text[start..end].trim().to_string()
}

/// The article as an article, its doubtful claims marked in place, and a
/// list of them beside it. A mark opens a card: search the web, replace the
/// claim in the text, or keep it. Resolved marks turn grey.
#[component]
fn DraftFacts(text: RwSignal<Option<String>>, claims: RwSignal<Vec<ClaimSt>>, dirty: RwSignal<bool>, no_sources: RwSignal<bool>, draft_id: String) -> impl IntoView {
    let draft_id = StoredValue::new(draft_id);
    let pop = RwSignal::new(None::<(usize, f64, f64)>);
    let root = NodeRef::<leptos::html::Div>::new();
    // comments load in the browser after the page is up, so the server and
    // the browser render the same thing first
    let ctick = RwSignal::new(0u32);
    let comments = RwSignal::new(Vec::<editor::Comment>::new());
    Effect::new(move |_| {
        ctick.get();
        let id = draft_id.get_value();
        leptos::task::spawn_local(async move {
            if let Ok(c) = editor::list_comments(id).await {
                comments.set(c);
            }
        });
    });
    let html = Memo::new(move |_| {
        let md = text.get().unwrap_or_default();
        let mut h = crate::markdown::to_html(&md);
        let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        claims.with(|cs| {
            for (i, c) in cs.iter().enumerate() {
                let needle = esc(&c.text);
                if needle.is_empty() { continue; }
                // the first occurrence outside an earlier mark
                let mut from = 0;
                while let Some(off) = h[from..].find(&needle) {
                    let at = from + off;
                    let opened = h[..at].matches("<mark").count();
                    let closed = h[..at].matches("</mark>").count();
                    // whole words only: "0" must not light up inside "2024"
                    let before = h[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric());
                    let after = h[at + needle.len()..].chars().next().is_some_and(|c| c.is_alphanumeric());
                    let inside_tag = h[..at].rfind('<') > h[..at].rfind('>');
                    if opened == closed && !before && !after && !inside_tag {
                        let st = if c.st == 3 { "ok" } else { "open" };
                        h.replace_range(at..at + needle.len(), &format!("<mark class=\"dv-m\" data-i=\"{i}\" data-st=\"{st}\">{needle}</mark>"));
                        break;
                    }
                    from = at + needle.len();
                }
            }
        });
        // comments: the quoted passage, outlined in grey
        for c in comments.get().iter().filter(|c| !c.resolved) {
            let needle = esc(&c.quote);
            if needle.chars().count() < 3 { continue; }
            if let Some(at) = h.find(&needle) {
                let opened = h[..at].matches("<mark").count();
                let closed = h[..at].matches("</mark>").count();
                let inside_tag = h[..at].rfind('<') > h[..at].rfind('>');
                if opened == closed && !inside_tag {
                    h.replace_range(at..at + needle.len(), &format!("<mark class=\"dv-c\" title=\"{}: {}\">{needle}</mark>", esc(&c.author).replace('"', "&quot;"), esc(&c.body).replace('"', "&quot;")));
                }
            }
        }
        h
    });
    let open_at = move |i: usize| {
        #[cfg(feature = "hydrate")]
        {
            use wasm_bindgen::JsCast;
            let Some(r) = root.get() else { return };
            let Ok(Some(m)) = r.query_selector(&format!("mark[data-i=\"{i}\"]")) else { pop.set(Some((i, 16.0, 16.0))); return };
            if let Some(el) = m.dyn_ref::<web_sys::HtmlElement>() {
                let (a, b) = (el.get_bounding_client_rect(), r.get_bounding_client_rect());
                let x = (a.left() - b.left()).min(b.width() - 380.0).max(0.0);
                pop.set(Some((i, x, a.bottom() - b.top() + 8.0)));
                el.scroll_into_view_with_bool(false);
            }
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = (i, root);
    };
    let search = move |i: usize| {
        let Some(c) = claims.with(|cs| cs.get(i).cloned()) else { return };
        let sentence = sentence_of(&text.get_untracked().unwrap_or_default(), &c.text);
        claims.update(|cs| if let Some(x) = cs.get_mut(i) { x.st = 1; x.err = None; });
        let id = draft_id.get_value();
        leptos::task::spawn_local(async move {
            let r = search_claim(id, c.text.clone(), sentence).await;
            claims.update(|cs| if let Some(x) = cs.get_mut(i) {
                match r { Ok(f) => { x.fix = Some(f); x.st = 2; } Err(e) => { x.err = Some(plain_error(&e)); x.st = 0; } }
            });
        });
    };
    let replace = move |i: usize| {
        let Some(c) = claims.with(|cs| cs.get(i).cloned()) else { return };
        let Some(new) = c.fix.as_ref().and_then(|f| f.replacement.clone()) else { return };
        text.update(|t| if let Some(t) = t { if let Some(at) = t.find(&c.text) { t.replace_range(at..at + c.text.len(), &new); } });
        claims.update(|cs| if let Some(x) = cs.get_mut(i) { x.text = new.clone(); x.st = 3; });
        dirty.set(true);
        pop.set(None);
    };
    let keep = move |i: usize| { claims.update(|cs| if let Some(x) = cs.get_mut(i) { x.st = 3; }); pop.set(None); };
    let reopen = move |i: usize| { claims.update(|cs| if let Some(x) = cs.get_mut(i) { x.st = 0; x.fix = None; }); pop.set(None); };
    let n_open = move || claims.with(|cs| cs.iter().filter(|c| c.st != 3).count());
    let open_comments = move || comments.get();
    let has = move || claims.with(|cs| !cs.is_empty()) || !open_comments().is_empty();

    view! {
        <div class="dv" data-rail=move || has().then_some("")>
            <div class="dv-art" node_ref=root>
                <div class="dv-text" inner_html=move || html.get()
                    on:click=move |ev| {
                        #[cfg(feature = "hydrate")]
                        {
                            use wasm_bindgen::JsCast;
                            if let Some(m) = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()).and_then(|e| e.closest("mark[data-i]").ok().flatten()) {
                                if let Some(i) = m.get_attribute("data-i").and_then(|v| v.parse::<usize>().ok()) { open_at(i); }
                            }
                        }
                        #[cfg(not(feature = "hydrate"))]
                        let _ = ev;
                    }></div>
                {move || pop.get().and_then(|(i, x, y)| claims.with(|cs| cs.get(i).cloned()).map(|c| {
                    let f = c.fix.clone();
                    view! {
                        <div class="dv-pop" style=format!("left:{x:.0}px;top:{y:.0}px")>
                            <div class="dv-pop__h">
                                <b data-st=c.st>{match (c.st, f.as_ref().map(|f| f.verdict.as_str())) {
                                    (3, _) => "Resolved",
                                    (2, Some("correct")) => "The web agrees",
                                    (2, Some("wrong")) => "The web says otherwise",
                                    (2, _) => "Nothing certain found",
                                    (1, _) => "Searching the web…",
                                    _ if no_sources.get_untracked() => "Not checked: no sources stored",
                                    _ => "Not found in the sources",
                                }}</b>
                                <button type="button" class="dv-x" aria-label="Close" on:click=move |_| pop.set(None)>"×"</button>
                            </div>
                            <p class="dv-pop__q">{c.text.clone()}</p>
                            {(c.st == 0).then(|| view! { <p class="bf-k">{if no_sources.get_untracked() { "No ranking page was stored to compare it with. Check it before publishing." } else { "The pages that rank don't state it. Check it before publishing." }}</p> })}
                            {c.err.clone().map(|e| view! { <p class="error">{e}</p> })}
                            {f.clone().filter(|_| c.st == 2).map(|f| view! {
                                <div class="dv-found">
                                    {f.replacement.clone().map(|r| view! { <b>{r}</b> })}
                                    <span>{f.note.clone()}</span>
                                    {f.source.clone().map(|u| view! { <a href=u.clone() target="_blank" rel="noreferrer">{crate::aeo::normalise_domain(&u)}" ›"</a> })}
                                </div>
                            })}
                            <div class="dv-acts">
                                {match c.st {
                                    0 => view! {
                                        <button type="button" class="bf-btn bf-btn--primary" on:click=move |_| search(i)>"Search the web · $0.01"</button>
                                        <button type="button" class="bf-btn" on:click=move |_| keep(i)>"Keep, it's right"</button>
                                    }.into_any(),
                                    1 => view! { <span class="bf-k">"Asking Perplexity…"</span> }.into_any(),
                                    2 => {
                                        let can = f.as_ref().is_some_and(|f| f.replacement.is_some());
                                        view! {
                                            {can.then(|| view! { <button type="button" class="bf-btn bf-btn--primary" on:click=move |_| replace(i)>"Replace in the text"</button> })}
                                            <button type="button" class="bf-btn" on:click=move |_| keep(i)>{if can { "Keep mine" } else { "Keep it" }}</button>
                                        }.into_any()
                                    }
                                    _ => view! { <button type="button" class="bf-btn" on:click=move |_| reopen(i)>"Mark again"</button> }.into_any(),
                                }}
                            </div>
                        </div>
                    }
                }))}
            </div>
            {move || has().then(|| view! {
                <aside class="dv-rail">
                    {move || claims.with(|c| !c.is_empty()).then(|| view! {
                        <h4>"To check before publishing"</h4>
                        <span class="bf-k">{move || if no_sources.get() { format!("{} open of {} unchecked: no sources stored", n_open(), claims.with(|c| c.len())) } else { format!("{} open of {} not found in the sources", n_open(), claims.with(|c| c.len())) }}</span>
                    })}
                    <ul>
                        {move || claims.get().into_iter().enumerate().map(|(i, c)| view! {
                            <li data-st=c.st on:click=move |_| open_at(i)>
                                <i></i>
                                <span>{c.text.clone()}<em>{match c.st { 3 if c.text != c.was => "replaced".to_string(), 3 => "kept".into(), 2 => "searched · decide".into(), 1 => "searching…".into(), _ if no_sources.get_untracked() => "unchecked".into(), _ => "not found in the sources".into() }}</em></span>
                            </li>
                        }).collect_view()}
                    </ul>
                    {move || {
                        let fixes: Vec<usize> = claims.with(|cs| cs.iter().enumerate()
                            .filter(|(_, c)| c.st == 2 && c.fix.as_ref().is_some_and(|f| f.replacement.is_some()))
                            .map(|(i, _)| i).collect());
                        (!fixes.is_empty()).then(|| {
                            let n = fixes.len();
                            view! {
                                <button type="button" class="bf-btn bf-btn--primary dv-all"
                                    on:click=move |_| { for i in fixes.clone() { replace(i); } }>
                                    {format!("Replace all {n} the web corrected")}
                                </button>
                            }
                        })
                    }}
                    {move || {
                        let cs = open_comments();
                        (!cs.is_empty()).then(|| view! {
                            <h4 class="dv-ch">"Comments"</h4>
                            <ul class="dv-cm">
                                {cs.into_iter().map(|c| {
                                    let (id, done) = (c.id.clone(), c.resolved);
                                    view! {
                                        <li data-done=done.then_some("")>
                                            <q>{c.quote.chars().take(90).collect::<String>()}</q>
                                            <p>{c.body.clone()}</p>
                                            <span class="bf-k">{format!("{} · {}", c.author, c.age)}</span>
                                            <button type="button" class="bf-btn" on:click=move |_| {
                                                let id = id.clone();
                                                leptos::task::spawn_local(async move { let _ = editor::resolve_comment(id, !done).await; ctick.update(|t| *t += 1); });
                                            }>{if done { "Reopen" } else { "Resolve" }}</button>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        })
                    }}
                    <button type="button" class="bf-btn dv-all" disabled=move || n_open() == 0
                        on:click=move |_| { let ids: Vec<usize> = claims.with(|cs| cs.iter().enumerate().filter(|(_, c)| c.st == 0).map(|(i, _)| i).collect()); for i in ids { search(i); } }>
                        {move || { let n = claims.with(|cs| cs.iter().filter(|c| c.st == 0).count()); format!("Search all {n} on the web · ${:.2}", n as f64 * 0.0065) }}
                    </button>
                </aside>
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
    let revising = RwSignal::new(false);
    let save = ServerAction::<SaveDraft>::new();
    let draft_id = StoredValue::new(draft.id.clone());
    // the fact check, and what the reader has done with each doubt
    let check = ServerAction::<CheckDraft>::new();
    let claims = RwSignal::new(Vec::<ClaimSt>::new());
    let dirty = RwSignal::new(false);
    let no_sources = RwSignal::new(false);
    Effect::new(move |_| {
        if let Some(Ok(c)) = check.value().get() {
            no_sources.set(c.sources == 0);
            claims.set(c.unbacked.iter().map(|u| ClaimSt { text: u.text.clone(), was: u.text.clone(), st: 0, fix: None, err: None }).collect());
        }
    });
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
                <span class="dh-acts">
                {(draft.status == "done" && open).then(|| view! {
                    <button type="button" class="csv" data-on=move || editing.get().then_some("") on:click=move |_| editing.update(|e| *e = !*e)>
                        {move || if editing.get() { "Close editor" } else { "Edit" }}
                    </button>
                    <button type="button" class="csv" data-on=move || revising.get().then_some("") on:click=move |_| revising.update(|r| *r = !*r)>"Revise with AI"</button>
                    <button type="button" class="csv" disabled=move || check.pending().get()
                        title="Look for every figure and attribution in the pages that rank"
                        on:click=move |_| { check.dispatch(CheckDraft { draft_id: draft_id.get_value() }); }>
                        {move || if check.pending().get() { "Checking…" } else if check.value().get().is_some() { "Check again" } else { "Check facts" }}
                    </button>
                    <span class="dh-sep"></span>
                })}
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
                </span>
            </div>
            {draft.error.clone().map(|e| view! { <p class="error">{e}</p> })}
            {draft.instruction.clone().map(|i| view! {
                <p class="revision-note">
                    <span class="kind">"Revised:"</span>" "{i}
                </p>
            })}
            {(draft.status == "done").then(|| view! { <ReviseForm draft_id=draft.id.clone() open=revising/> })}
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
                let sourced = e.attributions + e.quotations;
                view! {
                    <div class="aeo-check dq">
                        <div class="dq-n">
                            <div><b>{format!("{}/{}", q.standalone(), q.total())}</b><span>"sections open with the answer"</span></div>
                            <div><b>{format!("{}%", e.number_share())}</b><span>"sentences carry a figure"</span></div>
                            <div><b data-warn=(sourced == 0).then_some("")>{sourced}</b><span>"sourced or quoted claims"</span></div>
                        </div>
                        {e.needs_attribution().then(|| view! {
                            <p class="dq-hint">"Nothing here is attributed. Named sources and direct quotes are the two changes with the largest measured effect on being cited."</p>
                        })}
                        {move || check.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{plain_error(&e)}</p> })}
                        {move || check.value().get().and_then(|r| r.ok()).map(|c| view! {
                            <p class="dq-hint" data-on="">{match (c.sources, c.total, c.unbacked.len()) {
                                (_, 0, _) => "No figures or attributed claims in this draft, so there is nothing to check.".to_string(),
                                (0, _, 1) => "No ranking page's text was stored for this brief, so nothing could be compared: the one claim with a figure is unchecked. Search it on the web from the list beside the article.".to_string(),
                                (0, _, n) => format!("No ranking page's text was stored for this brief, so nothing could be compared: all {n} claims with a figure are unchecked. Search them on the web from the list beside the article."),
                                (_, t, 0) => format!("All {t} claims were found in the {} pages that rank.", c.sources),
                                (_, t, n) => format!("{} of {t} claims found in the {} pages that rank. The other {n} are marked in the text.", c.backed, c.sources),
                            }}</p>
                        })}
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
            {working.then(|| {
                // the model reports nothing while it writes, so progress is
                // time against the measured duration: ~100 s for an article,
                // ~30 s for a FAQ; it slows near the end rather than lying
                let expected = if is_faq { 35.0 } else { 100.0 };
                let queued = draft.status == "pending";
                let base = draft.elapsed.unwrap_or(0) as f64;
                let secs = RwSignal::new(base);
                #[cfg(feature = "hydrate")]
                if !queued {
                    if let Ok(h) = leptos::leptos_dom::helpers::set_interval_with_handle(move || secs.update(|s| *s += 1.0), std::time::Duration::from_secs(1)) {
                        on_cleanup(move || h.clear());
                    }
                }
                let pct = move || if queued { 0.0 } else { 96.0 * (1.0 - (-secs.get() / (expected * 0.55)).exp()) + 2.0 };
                let stage = move || {
                    let p = pct();
                    if queued { "Waiting for the writer" }
                    else if p < 12.0 { "Reading the brief" }
                    else if p < 80.0 { if is_faq { "Answering the questions" } else { "Writing the sections" } }
                    else { "Finishing and checking" }
                };
                view! {
                    <div class="dp" data-wait=queued.then_some("")>
                        <div class="dp-t">
                            <span><b>{stage}</b><em>{waiting}</em></span>
                            <span class="dp-n">{move || if queued { "queued".to_string() } else { format!("{:.0}% · {}s", pct(), secs.get() as i64) }}</span>
                        </div>
                        <div class="dp-bar"><i style=move || format!("width:{:.1}%", pct())></i></div>
                    </div>
                }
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
                                <editor::DraftEditor text draft_id=draft_id.get_value() on_close=Callback::new(move |_saved: bool| editing.set(false))/>
                            }.into_any()
                        } else {
                            view! {
                                <DraftFacts text claims dirty no_sources draft_id=draft_id.get_value()/>
                                <div class="dv-edit">
                                    {move || dirty.get().then(|| view! {
                                        <button class="bf-btn bf-btn--primary" disabled=move || save.pending().get()
                                            on:click=move |_| { save.dispatch(SaveDraft { draft_id: draft_id.get_value(), content: text.get().unwrap_or_default() }); }>
                                            {move || if save.pending().get() { "Saving…" } else { "Save corrections as a new version" }}
                                        </button>
                                    })}
                                    {move || save.value().get().and_then(|r| r.ok()).map(|_| view! { <span class="hint">"Saved as a new version."</span> })}
                                </div>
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


/// Shows what changed since the previous run of the same keyword and source.
///
/// The keyword across engines: what every source agrees on, what only one has.
///
/// Hidden unless two or more sources have a finished run for this keyword.
#[component]
fn SourceOverlapView(id: String) -> impl IntoView {
    let sid = StoredValue::new(id.clone());
    let data = Resource::new(move || id.clone(), source_comparison);

    view! {
        <Suspense fallback=|| ()>
            {move || data.get().and_then(|r| r.ok()).flatten().map(|o| {
                let n = o.sources.len();
                let labels: Vec<&'static str> = o.sources.iter().map(|s| Source::parse(s).label()).collect();
                let ins = o.insight();
                let seed = o.keyword.clone();
                let pct = |a: f64, b: f64| if b > 0.0 { (a / b * 100.0).round() as i64 } else { 0 };
                let share = pct(ins.shared as f64, ins.phrases as f64);
                let dshare = pct(ins.shared_demand as f64, ins.demand as f64);
                let clean = |v: &[Suggestion]| -> Vec<Suggestion> { v.iter().filter(|x| !crate::domain::is_noise(&seed, x)).cloned().collect() };
                let by_vol = |mut v: Vec<Suggestion>| { v.sort_by_key(|x| std::cmp::Reverse(x.search_volume.unwrap_or(0))); v };
                let only_of = |k: &str| o.only.iter().find(|x| x.0 == k).map(|x| clean(&x.1)).unwrap_or_default();
                let has_yt = o.sources.iter().any(|x| x == "youtube");
                // where each engine leans: which one offers the most phrases of its own
                let lead = ins.only.iter().max_by_key(|x| x.1).map(|x| (Source::parse(&x.0).label(), x.1));
                let lead_txt = lead.map(|(l, k)| format!(" {l} adds the most of its own: {k} phrases no other engine suggests.")).unwrap_or_default();
                let noise_txt = if ins.noise > 0 { format!(" {} letter-by-letter completions without searches are set aside.", ins.noise) } else { String::new() };

                // opportunities, each a short list to tick for briefs
                let mut opps: Vec<(&'static str, String, Vec<Suggestion>)> = Vec::new();
                let safe: Vec<Suggestion> = by_vol(clean(&o.shared)).into_iter().take(5).collect();
                if !safe.is_empty() {
                    opps.push(("Safe bets", "Wanted on every engine, most searched first. Brief these first.".into(), safe));
                }
                if has_yt {
                    let vid: Vec<Suggestion> = only_of("youtube").into_iter().take(5).collect();
                    if !vid.is_empty() {
                        opps.push(("Video topics", "Suggested only on YouTube: people look for these to watch.".into(), vid));
                    }
                    let gap: Vec<Suggestion> = by_vol(only_of("google")).into_iter().filter(|x| x.search_volume.unwrap_or(0) > 0).take(5).collect();
                    if !gap.is_empty() {
                        opps.push(("Video gap", "Searched on Google, never suggested on YouTube: room for a video nobody made.".into(), gap));
                    }
                }
                if o.sources.iter().any(|x| x == "bing") {
                    let b: Vec<Suggestion> = only_of("bing").into_iter().take(5).collect();
                    if !b.is_empty() {
                        opps.push(("Only on Bing", "A different, often older and desktop audience; worth a line if it fits.".into(), b));
                    }
                }
                let seed_l = StoredValue::new(seed.clone());
                view! {
                    <section class="overlap ov2" id="engines">
                        <div class="ov2-vd">
                            <span class="bf-k">{format!("Across engines · {}", labels.join(" · "))}</span>
                            <p><em>{format!("{share}% of the phrases appear on all {n} engines")}</em>{format!(", and they carry {dshare}% of the measured demand.{lead_txt}{noise_txt}")}</p>
                        </div>
                        <div class="ov2-nums">
                            <div><b>{ins.shared}</b><span>{format!("on all {n} engines")}</span></div>
                            {ins.only.iter().map(|(k, c, _)| view! { <div><b>{*c}</b><span>{format!("only {}", Source::parse(k).label())}</span></div> }).collect_view()}
                            <div><b>{format_volume(ins.shared_demand)}</b><span>"searches a month, shared phrases"</span></div>
                        </div>
                        {(!opps.is_empty()).then(|| view! {
                            <div class="ov2-opps">
                                {opps.into_iter().map(|(t, why, list)| view! {
                                    <div class="ov2-o">
                                        <h4>{t}</h4>
                                        <p>{why}</p>
                                        <ul>{list.into_iter().map(|x| view! {
                                            <li><label>
                                                <input type="checkbox" class="pick" value=x.text.clone() aria-label=format!("Brief {}", x.text)/>
                                                <span>{x.text.clone()}</span>
                                                <em>{x.search_volume.filter(|v| *v > 0).map(format_volume).unwrap_or_default()}</em>
                                            </label></li>
                                        }).collect_view()}</ul>
                                    </div>
                                }).collect_view()}
                            </div>
                        })}
                        <EngineTopics o=o.clone()/>
                        <EngineChangeView id=sid.get_value() shared=o.shared.iter().map(|x| x.text.clone()).collect()/>
                        <h3 class="ov2-h">"Every phrase, by engine" <span class="bf-k">"tick any to brief it · Create brief at the bottom of the page"</span></h3>
                        <div class="overlap-grid">
                            <div class="overlap-col shared">
                                <h3>{format!("All {n} agree")}<span class="col-count">{o.shared.len()}</span></h3>
                                <OverlapList items=o.shared seed=seed_l.get_value()/>
                            </div>
                            {o.only.into_iter().map(|(source, items)| {
                                let label = Source::parse(&source).label();
                                view! {
                                    <div class=format!("overlap-col only-{source}")>
                                        <h3>{format!("Only {label}")}<span class="col-count">{items.len()}</span></h3>
                                        <OverlapList items seed=seed_l.get_value()/>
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
    // Fetched in the browser only. As a server-rendered resource, one created
    // after load (in the readings drawer) could pick up another section's
    // stored data and show it under the wrong heading.
    let cached = LocalResource::new(move || {
        let id = sid_for_resource.clone();
        let _ = run.version().get();
        async move {
            // Reading the cache must not create one: refresh false, and the
            // error when nothing is stored is the normal case, not a fault.
            summarise_section(kind.to_string(), Some(id), Some(false)).await.ok()
        }
    });
    let show_facts = RwSignal::new(false);
    let has = move || run.value().get().is_some_and(|r| r.is_ok()) || cached.get().flatten().is_some();
    // Whether there is anything to read; checked without calling the model
    let sid_ready = sid.clone();
    let ready = LocalResource::new(move || {
        let id = sid_ready.clone();
        async move { summarise_ready(kind.to_string(), Some(id)).await.ok().flatten() }
    });
    // An empty section says what would fill it, instead of offering a reading
    let empty = move || if has() { None } else { ready.get().flatten() };
    let fill_hint = move |reason: String| -> (String, Option<(&'static str, &'static str)>) {
        match kind {
            "youtube" => ("Nothing to read yet: this topic has not been compared on YouTube.".into(), Some(("Compare on YouTube ›", "/youtube"))),
            "answers" => ("Nothing to read yet: no questions have been put to the answer engine.".into(), Some(("Ask the answer engine ›", "#engine"))),
            _ => (format!("Nothing to read yet: {reason}."), None),
        }
    };

    view! {
        {move || empty().map(|reason| {
            let (text, link) = fill_hint(reason);
            view! {
                <p class="summarise-empty">{text}{link.map(|(l, href)| view! { " "<a href=href>{l}</a> })}</p>
            }
        })}
        <span class="summarise" class:is-hidden=move || empty().is_some()>
            <ActionForm action=run attr:class="summarise-form">
                <input type="hidden" name="kind" value=kind/>
                <input type="hidden" name="search_id" value=sid/>
                <input type="hidden" name="refresh" value="true"/>
                <button type="submit" class="brain" disabled=move || run.pending().get()
                        title="Read this section and say what to do about it">
                    {move || if run.pending().get() { "Reading…" } else if has() { "Read again" } else { "AI reading" }}
                </button>
            </ActionForm>
        </span>
        {move || run.value().get().and_then(|r| r.err()).map(|e| view! {
            <p class="error">{e.to_string().trim_start_matches("error running server function: ").to_string()}</p>
        })}
        <Suspense fallback=|| ()>
            {move || {
                let fresh = run.value().get().and_then(|r| r.ok());
                let stored = cached.get().flatten();
                fresh.or(stored).map(|sum| {
                    let facts = sum.facts.clone();
                    view! {
                        <div class="ai-summary">
                            <div class="ai-summary-body" inner_html=crate::markdown::to_html(&bullets(&sum.summary))></div>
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

/// A server error as a person reads it: without the framework's prefix
fn plain_error(e: &ServerFnError) -> String {
    let s = e.to_string();
    let s = s
        .trim_start_matches("error running server function: ")
        .trim_start_matches("error serializing server function arguments: ");
    if s.contains("missing field") || s.starts_with("Deserialization error") {
        "Something in the form was missing. Reload the page and try again.".to_string()
    } else {
        s.to_string()
    }
}

/// Models often run a list together in one paragraph, "• a • b • c"; this
/// puts each bullet on its own markdown line so it renders as a list
fn bullets(s: &str) -> String {
    s.lines()
        .map(|l| {
            let t = l.trim_start();
            // a line that is only a bold phrase ("**Kolejne kroki:**") is a heading
            if t.starts_with("**") && t.trim_end().trim_end_matches(':').ends_with("**") && t.matches("**").count() == 2 {
                return format!("#### {}", t.trim_end().trim_matches('*').trim_end_matches("**:").trim_end_matches(':').trim_matches('*'));
            }
            if t.contains('•') {
                t.split('•').map(str::trim).filter(|p| !p.is_empty()).map(|p| format!("- {p}")).collect::<Vec<_>>().join("\n")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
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
                    <h2>"Start here"</h2>
                    <span class="count" title="Ordered by how much of this run's demand a topic carries, \
                        how contested it is, how often it is asked as a question, and which way it is \
                        moving. Tick a topic to brief it.">
                        {format!("the three with the best odds · {n} topics in all")}
                    </span>
                </div>
                {
                    let pick = move |i: usize, topic: String| view! {
                        <input type="checkbox" class="pick" value=topic aria-label="pick this topic for a content brief"
                            on:change=move |ev| { let on = event_target_checked(&ev); picked.update(|v| v[i] = on); }/>
                    };
                    let tag = |p: &crate::aeo::Priority| -> Option<(String, bool)> {
                        if let Some(t) = p.trend.filter(|t| *t >= 20) {
                            Some((format!("+{}% a year", group_thousands(t as i64)), true))
                        } else if p.asked > 0 {
                            Some((format!("{} asked", format_volume(p.asked)), false))
                        } else if let Some(c) = p.competition {
                            Some((format!("bidding {c}/100"), c < 30))
                        } else {
                            p.trend.map(|t| (format!("{}% a year", group_thousands(t as i64)), false))
                        }
                    };
                    let (top, rest): (Vec<_>, Vec<_>) = ranked.into_iter().enumerate().partition(|(i, _)| *i < 3);
                    let rest_n = rest.len();
                    view! {
                        <div class="st3">
                            {top.into_iter().map(|(i, p)| {
                                let up = p.trend.filter(|t| *t >= 20);
                                view! {
                                    <label class="st3-c" data-on=move || picked.with(|v| v[i]).then_some("")>
                                        {pick(i, p.topic.clone())}
                                        <span class="st3-r">{format!("{} · {}", i + 1, p.format.label())}</span>
                                        <b class="st3-t">{p.topic.clone()}</b>
                                        <span class="st3-why">{p.why.clone()}</span>
                                        <span class="st3-n">
                                            <span><b>{format_volume(p.volume)}</b>"searches"</span>
                                            {match up {
                                                Some(t) => view! { <span><b data-up="">{format!("+{}%", group_thousands(t as i64))}</b>"a year"</span> }.into_any(),
                                                None if p.asked > 0 => view! { <span><b>{format_volume(p.asked)}</b>"asked"</span> }.into_any(),
                                                None => view! { <span><b>{p.trend.map(|t| format!("{t}%")).unwrap_or_else(|| "–".into())}</b>"a year"</span> }.into_any(),
                                            }}
                                            <span><b>{p.competition.map(|c| c.to_string()).unwrap_or_else(|| "–".into())}</b>"competition"</span>
                                        </span>
                                    </label>
                                }
                            }).collect_view()}
                        </div>
                        <div class="st3-list">
                            {rest.into_iter().map(|(i, p)| {
                                let hidden = move || i >= PREVIEW && !show_all.get();
                                let t = tag(&p);
                                view! {
                                    <label class="st3-l" class:hidden-item=hidden title=p.why.clone()>
                                        {pick(i, p.topic.clone())}
                                        <span class="st3-l__n">{i + 1}</span>
                                        <span class="st3-l__t">{p.topic.clone()}<em>{format!(" · {}", p.format.label())}</em></span>
                                        {t.map(|(t, hot)| view! { <span class="st3-tag" data-hot=hot.then_some("")>{t}</span> })}
                                        <b class="st3-l__v">{format_volume(p.volume)}</b>
                                    </label>
                                }
                            }).collect_view()}
                        </div>
                        {(rest_n + 3 > PREVIEW).then(|| view! {
                            <button type="button" class="expand st3-more" on:click=move |_| show_all.update(|s| *s = !*s)>
                                {move || if show_all.get() { "Show fewer".to_string() }
                                         else { format!("+{} more topics", n - PREVIEW) }}
                            </button>
                        })}
                    }
                }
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
    let total = discovery.candidates.len();
    let mut intents: Vec<(String, usize)> = Vec::new();
    for c in &discovery.candidates {
        match intents.iter_mut().find(|(i, _)| *i == c.intent) {
            Some(x) => x.1 += 1,
            None => intents.push((c.intent.clone(), 1)),
        }
    }
    let max_asked = discovery.candidates.iter().filter_map(|c| crate::prompt_discovery::metrics(c).0).max().unwrap_or(1).max(1);
    view! {
        <div class="prompt-discovery ae-pk">
        <fieldset disabled=move || approve.pending().get() || run.pending().get()>
            <div class="ae-pk__tools">
                <input type="search" class="pt-filter" placeholder="Filter prompts" aria-label="Filter prompt candidates"
                    prop:value=move || filter.get() on:input=move |ev| filter.set(event_target_value(&ev))/>
                <div class="rs-seg" role="tablist" aria-label="Intent">
                    <button type="button" class="rs-seg__o" data-on=move || filter.get().is_empty().then_some("") on:click=move |_| filter.set(String::new())>"All "<span class="rs-n">{total}</span></button>
                    {intents.into_iter().map(|(i, n)| {
                        let i2 = i.clone();
                        let i3 = i.clone();
                        view! { <button type="button" class="rs-seg__o" data-on=move || (filter.get() == i2).then_some("") on:click=move |_| filter.set(i3.clone())>{i}" "<span class="rs-n">{n}</span></button> }
                    }).collect_view()}
                </div>
                <button type="button" class="bf-btn" on:click=move |_| selected.set(suggestion.clone())>"Balanced 20"</button>
                <button type="button" class="bf-btn" on:click=move |_| selected.set(approved.get()) disabled=move || approved.get().is_empty()>"Restore approved"</button>
            </div>
            {(total == 0).then(|| view! { <p class="bf-k ae-pad">"No eligible questions, comparisons, recommendations or alternatives in this search yet."</p> })}
            <div class="ae-pk__scroll">
            <table class="ae-pk__t">
                <thead><tr><th></th><th>"Prompt"</th><th>"Intent"</th><th class="num">"Asked"</th><th class="num">"Google / mo"</th><th class="num">"Bing"</th><th class="num">"Source"</th></tr></thead>
                <tbody>
                {discovery.candidates.into_iter().map(|candidate| {
                    let text = candidate.text.clone();
                    let checked_text = text.clone();
                    let filter_candidate = candidate.clone();
                    let visible = Memo::new(move |_| crate::prompt_discovery::matches_filter(&filter_candidate, &filter.get()));
                    let (asked, google, bing) = crate::prompt_discovery::metrics(&candidate);
                    let m = |v: Option<i64>| v.map(format_volume).unwrap_or_else(|| "–".into());
                    let prov = candidate.provenance.iter().map(|p| format!("{} / {} · {} · original: {} · {} {}", p.provider, p.source, p.collected_at, p.original, p.category, p.modifier)).collect::<Vec<_>>().join("\n");
                    view! {
                        <tr hidden=move || !visible.get()>
                            <td><input type="checkbox" aria-label=format!("Use {}", candidate.text)
                                prop:checked=move || selected.with(|s| s.contains(&checked_text))
                                on:change=move |ev| {
                                    let checked = event_target_checked(&ev);
                                    selected.update(|s| {
                                        if checked && !s.contains(&text) { s.push(text.clone()); }
                                        else if !checked { s.retain(|v| v != &text); }
                                    });
                                }/></td>
                            <td class="ae-pk__p">{candidate.text.clone()}</td>
                            <td><span class="ae-chip">{candidate.intent.clone()}</span></td>
                            <td class="num"><span class="ae-mini"><i style=format!("width:{:.0}%", asked.unwrap_or(0) as f64 / max_asked as f64 * 100.0)></i></span>{m(asked)}</td>
                            <td class="num">{m(google)}</td>
                            <td class="num">{m(bing)}</td>
                            <td class="num bf-k" title=prov>{match candidate.provenance.len() { 1 => "1".to_string(), n => n.to_string() }}</td>
                        </tr>
                    }
                }).collect_view()}
                </tbody>
            </table>
            </div>
            <div class="ae-pk__foot">
                <span><b>{move || format!("{} of 20", selected.get().len())}</b>
                    <span class="bf-k">{move || if matches_approval.get() { " · approved: runs and the schedule use exactly this set" } else { " · not approved yet: save it before asking" }}</span></span>
                <span class="ae-pk__acts">
                    <AskAiToggle id=id_for_toggle/>
                    <ActionForm action=approve attr:class="ae-form">
                        <input type="hidden" name="search_id" value=approval_id/>
                        <input type="hidden" name="prompts" value=move || serde_json::to_string(&selected.get()).unwrap_or_default()/>
                        <button type="submit" class="bf-btn" disabled=move || { matches_approval.get() || selected.get().is_empty() || selected.get().len() > 20 }>
                            {move || if approve.pending().get() { "Saving…" } else { "Save as approved" }}
                        </button>
                    </ActionForm>
                    <ActionForm action=run attr:class="ae-form">
                        <input type="hidden" name="search_id" value=id/>
                        <button type="submit" class="bf-btn bf-btn--primary" disabled=move || !matches_approval.get() || approve.pending().get() || run.pending().get()>
                            {move || if run.pending().get() { "Asking…".to_string() }
                                else if approved.get().is_empty() { "Ask prompts".to_string() }
                                else { format!("Ask {} prompts · ${:.2}", approved.get().len(), approved.get().len() as f64 * 0.0065) }}
                        </button>
                    </ActionForm>
                </span>
            </div>
        </fieldset>
        {move || approve.value().get().and_then(|v| v.err()).map(|e| view! { <p class="error ae-pad">{plain_error(&e)}</p> })}
        <details class="how ae-how">
            <summary>"How prompts are picked"</summary>
            <p>"Taken from this search only, no AI-generated suggestions. Duplicates merge case, spacing, trailing question marks, versus/vs spellings, and exact English ‘how much does X cost’ / ‘what is the price of X’ templates. "
                "Intent labels are keyword heuristics. Balanced 20 rotates across intents. Within each intent, rank by Asked, then Google, then Bing, then alphabetically. Known zero ranks above unknown. For merged observations each metric uses its highest observed value, never a sum."</p>
            <p>"Google and Bing are monthly searches. Asked is DataForSEO's PAA-derived relative signal, not AI query counts. Unknown stays unknown, and the metrics are never added together."</p>
        </details>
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
    let id_for_status = id.clone();
    let runs = Resource::new(
        move || (id_for_status.clone(), run.version().get()),
        |(id, _)| ai_answer_runs(id),
    );
    let open = RwSignal::new(None::<String>);
    // 0 results, 1 matrix, 2 prompts; prompts until there is a run to show
    let tab = RwSignal::new(None::<u8>);
    let has_run = move || runs.get().and_then(|r| r.ok()).is_some_and(|l| !l.is_empty());
    let current = move || tab.get().unwrap_or(if has_run() { 0 } else { 2 });
    let id_ask = StoredValue::new(id.clone());
    Effect::new(move |_| {
        if run.value().get().is_some_and(|r| r.is_ok()) {
            tab.set(Some(0));
        }
    });
    let ask_button = move |label: &'static str| view! {
        <ActionForm action=run attr:class="ae-form">
            <input type="hidden" name="search_id" value=id_ask.get_value()/>
            <button type="submit" class="bf-btn bf-btn--primary" disabled=move || run.pending().get()>
                {move || if run.pending().get() { "Asking…" } else { label }}
            </button>
        </ActionForm>
    };

    view! {
        <section class="answer-engine ae" id="ai-answers">
            <div class="ae-hd">
                <div class="rs-seg" role="tablist" aria-label="View">
                    <button type="button" class="rs-seg__o" data-on=move || (current() == 0).then_some("") on:click=move |_| tab.set(Some(0)) disabled=move || !has_run()>"Results"</button>
                    <button type="button" class="rs-seg__o" data-on=move || (current() == 1).then_some("") on:click=move |_| tab.set(Some(1)) disabled=move || !has_run()>"Matrix"</button>
                    <button type="button" class="rs-seg__o" data-on=move || (current() == 2).then_some("") on:click=move |_| tab.set(Some(2))>"Prompts"</button>
                </div>
            </div>
            {move || run.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error ae-err">{plain_error(&e)}</p> })}

            <div hidden=move || current() != 2>
                <PromptPicker id run/>
            </div>

            <Suspense fallback=|| ()>
                {move || runs.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|l| {
                    let r = l[0].clone();
                    // oldest first, so the series reads left to right
                    let mut hist: Vec<(String, usize, usize)> = l.iter().take(8).map(|r| (r.created_at.clone(), r.hits(), r.answers.len())).collect();
                    hist.reverse();
                    let total = r.answers.len();
                    let hits = r.hits();
                    let board = r.leaderboard();
                    let open_qs: Vec<String> = r.open_questions().iter().map(|a| a.question.clone()).collect();
                    let regulars = r.regulars();
                    let domain = r.domain.clone();
                    let lead = board.first().cloned();
                    let (em, rest) = if domain.is_empty() {
                        ("Set your site in Settings".to_string(), " to see how often you are cited.".to_string())
                    } else if hits == 0 {
                        (format!("{domain} is cited in none of the {total} answers."), String::new())
                    } else {
                        (format!("{domain} is cited in {hits} of {total} answers."), String::new())
                    };
                    let rest = format!("{rest}{}", match &lead {
                        Some((d, n)) => format!(" {} sites share the citations; {d} leads with {n}.", board.len()),
                        None => " No answer cited any site.".to_string(),
                    });
                    let max_n = lead.as_ref().map(|x| x.1).unwrap_or(1).max(1);
                    let max_h = hist.iter().map(|h| h.2).max().unwrap_or(1).max(1);
                    // matrix columns: the most cited sites, and yours last
                    let mut cols: Vec<String> = board.iter().take(9).map(|(d, _)| d.clone()).collect();
                    if !domain.is_empty() {
                        cols.retain(|d| d != &domain);
                        cols.push(domain.clone());
                    }
                    let answers = r.answers.clone();
                    let answers_m = r.answers.clone();
                    let dom_m = domain.clone();
                    view! {
                        // ---- B: results ----
                        <div hidden=move || current() != 0>
                            <div class="ae-vd">
                                <div>
                                    <span class="bf-k">{format!("Perplexity · {total} prompts · {}", r.created_at)}</span>
                                    <p><em>{em}</em>{rest}</p>
                                </div>
                                <div class="ae-vd__r">
                                    {(hist.len() > 1).then(|| view! {
                                        <div class="ae-hist" title="Answers citing you, run by run">
                                            <span class="bf-k">{format!("last {} runs", hist.len())}</span>
                                            <div>{hist.iter().map(|(when, h, t)| view! {
                                                <i data-hit=(*h > 0).then_some("") style=format!("height:{}px", 4 + h * 22 / max_h) title=format!("{when}: {h} of {t}")></i>
                                            }).collect_view()}</div>
                                        </div>
                                    })}
                                    {ask_button("Ask again")}
                                    <span class="bf-k">{format!("about ${:.2}", total as f64 * 0.0065)}</span>
                                </div>
                            </div>
                            <div class="ae-nums">
                                <div><b data-hot=(hits == 0 && !domain.is_empty()).then_some("")>{format!("{hits} of {total}")}</b><span>"answers cite you"</span></div>
                                <div><b>{board.len()}</b><span>"sites cited in total"</span></div>
                                <div><b>{open_qs.len()}</b><span>"prompts the regulars skip: most room"</span></div>
                                <div><b>{regulars.len()}</b><span title=regulars.join(", ")>{if regulars.is_empty() { "no site in half the answers".to_string() } else { format!("regulars: {}", regulars.join(", ")) }}</span></div>
                            </div>
                            <div class="ae-two">
                                <div>
                                    <h4>"Who Perplexity cites" <span>"answers citing the site"</span></h4>
                                    <ol class="ae-lb">
                                        {board.iter().take(10).enumerate().map(|(i, (d, n))| {
                                            let mine = !domain.is_empty() && d == &domain;
                                            view! {
                                                <li data-you=mine.then_some("")>
                                                    <span class="ae-n">{i + 1}</span>
                                                    <a href=format!("https://{d}") target="_blank" rel="noreferrer">{d.clone()}</a>
                                                    <span class="ae-b"><i style=format!("width:{:.0}%", *n as f64 / max_n as f64 * 100.0)></i></span>
                                                    <b>{*n}</b>
                                                </li>
                                            }
                                        }).collect_view()}
                                        {(!domain.is_empty() && !board.iter().take(10).any(|(d, _)| d == &domain)).then(|| {
                                            let n = board.iter().find(|(d, _)| d == &domain).map(|x| x.1).unwrap_or(0);
                                            view! { <li data-you=""><span class="ae-n">"–"</span><span>{domain.clone()}</span><span class="ae-b"><i style=format!("width:{:.0}%", n as f64 / max_n as f64 * 100.0)></i></span><b>{n}</b></li> }
                                        })}
                                    </ol>
                                </div>
                                <div>
                                    <h4>"Prompts" <span>"a square per cited site · orange is you · open one for the answer"</span></h4>
                                    <ul class="ae-qs">
                                        {answers.into_iter().map(|a| {
                                            let q = a.question.clone();
                                            let q_t = q.clone();
                                            let q_o = q.clone();
                                            let is_open = open_qs.contains(&q);
                                            let answer = a.answer.clone();
                                            let urls = a.urls.clone();
                                            let squares: Vec<bool> = a.domains.iter().map(|d| !domain.is_empty() && d == &domain).collect();
                                            let doms = a.domains.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                                            let more = a.domains.len().saturating_sub(3);
                                            view! {
                                                <li>
                                                    <button type="button" class="ae-q" aria-expanded=move || (open.get().as_deref() == Some(&q_t)).to_string()
                                                        on:click=move |_| open.update(|o| *o = if o.as_deref() == Some(&q_o) { None } else { Some(q_o.clone()) })>
                                                        <span class="ae-q__t"><span>{q.clone()}{is_open.then(|| view! { <i class="ae-tag">"open"</i> })}{a.cited_rank.map(|r| view! { <i class="ae-tag" data-you="">{format!("you #{r}")}</i> })}</span>
                                                            <small>{if doms.is_empty() { "no sources cited".to_string() } else if more > 0 { format!("{doms} +{more}") } else { doms }}</small></span>
                                                        <span class="ae-sq">{squares.into_iter().map(|y| view! { <i data-you=y.then_some("")></i> }).collect_view()}</span>
                                                    </button>
                                                    {
                                                        let q_s = q.clone();
                                                        move || (open.get().as_deref() == Some(&q_s)).then(|| view! {
                                                            <div class="ae-ans">
                                                                <p>{answer.clone()}</p>
                                                                <ol>{urls.iter().map(|u| view! { <li><a href=u.clone() target="_blank" rel="noreferrer">{u.clone()}</a></li> }).collect_view()}</ol>
                                                            </div>
                                                        })
                                                    }
                                                </li>
                                            }
                                        }).collect_view()}
                                    </ul>
                                </div>
                            </div>
                        </div>

                        // ---- C: matrix ----
                        <div hidden=move || current() != 1>
                            <div class="ae-mx-lg"><span><i data-k="1"></i>"cited first"</span><span><i data-k="2"></i>"cited"</span><span><i data-k="3"></i>"your site"</span><span><i></i>"not cited"</span></div>
                            <div class="ae-mx">
                                <table>
                                    <thead><tr><th></th>{cols.iter().map(|d| view! { <th class="ae-mx__d" data-you=(d == &dom_m).then_some("")><span>{d.clone()}</span></th> }).collect_view()}</tr></thead>
                                    <tbody>
                                        {answers_m.iter().map(|a| view! {
                                            <tr>
                                                <td class="ae-mx__q" title=a.question.clone()>{a.question.clone()}</td>
                                                {cols.iter().map(|d| {
                                                    let pos = a.domains.iter().position(|x| x == d);
                                                    let k = match pos { None => "", Some(_) if d == &dom_m => "3", Some(0) => "1", Some(_) => "2" };
                                                    view! { <td class="ae-mx__c"><i data-k=k title=pos.map(|p| format!("{d}: source #{}", p + 1)).unwrap_or_default()></i></td> }
                                                }).collect_view()}
                                            </tr>
                                        }).collect_view()}
                                        <tr class="ae-mx__tot"><td>"cited in"</td>{cols.iter().map(|d| view! { <td class="ae-mx__c">{answers_m.iter().filter(|a| a.domains.contains(d)).count()}</td> }).collect_view()}</tr>
                                    </tbody>
                                </table>
                            </div>
                        </div>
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
    let id_for_status = id.clone();
    let status = Resource::new(
        move || (id_for_status.clone(), run.version().get()),
        |(id, _)| youtube_status(id),
    );
    let id_for_form = StoredValue::new(id.clone());
    // the one button that asks Trends, set in the verdict card
    let check_button = move |has: bool| view! {
        <ActionForm action=run attr:class="yt2-form">
            <input type="hidden" name="search_id" value=id_for_form.get_value()/>
            <button type="submit" class="bf-btn" disabled=move || run.pending().get()>
                {move || if run.pending().get() { "Asking Trends…" } else if has { "Check again" } else { "Check YouTube" }}
            </button>
        </ActionForm>
        <span class="bf-k">"about $0.02"</span>
    };

    view! {
        <section class="youtube yt2" id="youtube">
            <Suspense fallback=|| ()>
                {move || match status.get().and_then(|r| r.ok()).flatten() {
                    Some(c) => view! { <YoutubeCheckView check=c button=check_button(true).into_any()/> }.into_any(),
                    None => view! {
                        <div class="bf-card yt2-vd">
                            <span class="bf-k yt2-vd__k">"YouTube · Google Trends"</span>
                            <p>"Not checked yet. Is this a topic people would rather watch than read?"</p>
                            <div class="yt2-acts">{check_button(false)}</div>
                        </div>
                    }.into_any(),
                }}
            </Suspense>
            {move || run.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{plain_error(&e)}</p> })}
            <YoutubeAppetiteView id=id_for_appetite phrases=phrases/>
            <details class="yt2-how">
                <summary>"How this is measured"</summary>
                <p>{format!("YouTube publishes no search volume. Google Trends is the one first-party signal of what people search there: an index, not a count, each line scaled to its own 100. Enough to say whether \"{keyword}\" is a video topic, and which angles YouTube itself relates to it.")}</p>
                <p>"What gets watched: the views of the top ten videos YouTube ranks for each phrase. Audience and supply, not searches; most views come from recommendations. It says whether a video on the topic has anyone to watch it, and how fresh the videos serving them are."</p>
            </details>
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
        <div class="yt-appetite bf-card yt2-watch">
            <div class="yt2-watch__h">
                <h3>"What gets watched" <span class="bf-k">{format!("views of the top 10 videos · seed + {} topics · about $0.002 a phrase", n.saturating_sub(1))}</span></h3>
                <ActionForm action=run attr:class="yt2-form">
                    <input type="hidden" name="search_id" value=id.clone()/>
                    <input type="hidden" name="phrases" value=phrases.join("\n")/>
                    <Suspense fallback=|| ()>
                        {move || {
                            let has = status.get().and_then(|r| r.ok()).is_some_and(|l| !l.is_empty());
                            view! {
                                <button type="submit" class="bf-btn" disabled=move || run.pending().get()>
                                    {move || if run.pending().get() { "Asking YouTube…".to_string() }
                                             else if has { "Check again".to_string() }
                                             else { format!("Check {n} phrases") }}
                                </button>
                            }
                        }}
                    </Suspense>
                </ActionForm>
            </div>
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
                                                <VideoBoard videos=top.clone()/>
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
fn YoutubeCheckView(check: YoutubeCheck, button: AnyView) -> impl IntoView {
    let yt_mean = check.youtube_mean();
    let web_mean = check.web_mean();
    // a phrase YouTube never saw comes back with no weekly rows at all;
    // count the year from the Google line then, every week silent
    let weeks = check.weekly.len().max(check.weekly_web.len());
    let zero = check.youtube_zero_weeks() + weeks - check.weekly.len();
    let web_q = check.web_quarter_change();
    let yt_vals: Vec<i64> = check.weekly.iter().map(|p| p.v).collect();
    let web_vals: Vec<i64> = check.weekly_web.iter().map(|p| p.v).collect();

    // Trends scales each property to its own 100, so the two means are not
    // comparable as sizes; the count of silent weeks says how steady it is.
    let (lead, rest) = if weeks == 0 {
        ("No data.", "Trends returned nothing for this phrase.".to_string())
    } else if zero == 0 {
        ("A video topic.", "Searched on YouTube every week of the year.".to_string())
    } else if zero * 2 > weeks {
        ("Not a video topic.", format!("On YouTube {zero} of {weeks} weeks had no measurable searches; any interest comes around news."))
    } else {
        ("Searched in bursts.", format!("On YouTube in {} of {weeks} weeks. A video can work; the related queries say which angle.", weeks - zero))
    };
    let pct = |v: Option<i64>| match v {
        Some(v) if v > 0 => format!("+{v}% last quarter"),
        Some(v) => format!("{v}% last quarter"),
        None => "no earlier quarter".to_string(),
    };
    let breakout = |v: i64| if v >= 5000 { "breakout".to_string() } else { format!("+{v}%") };
    let top_rising = check.rising.first().cloned();
    // both lines on one chart, each on its own 0..100 index
    let line = |vals: &[i64]| -> String {
        let n = (vals.len().max(2) - 1) as f64;
        vals.iter().enumerate().map(|(i, v)| format!("{:.1},{:.1}", i as f64 / n * 520.0, 88.0 - (*v as f64 / 100.0) * 82.0)).collect::<Vec<_>>().join(" ")
    };
    let (g_line, y_line) = (line(&web_vals), line(&yt_vals));

    view! {
        <div class="bf-card yt2-vd">
            <span class="bf-k yt2-vd__k">{format!("YouTube · Google Trends · checked {}", check.checked_at)}</span>
            <p><em>{lead}</em>" "{rest}</p>
            <div class="yt2-acts">{button}</div>
        </div>
        <div class="bf-card yt2-nums">
            <div><span>"YouTube interest"</span><b data-hot=(zero * 2 > weeks).then_some("")>{format!("{yt_mean:.0}")}</b><span>"mean index, of its 100"</span></div>
            <div><span>"Google interest"</span><b>{format!("{web_mean:.0}")}</b><span>{pct(web_q)}</span></div>
            <div><span>"Weeks searched on YouTube"</span><b>{format!("{} of {weeks}", weeks - zero)}</b><span>{if zero == 0 { "every week" } else if zero == weeks { "none measurable" } else { "the rest silent" }}</span></div>
            <div><span>"Rising on YouTube"</span><b>{top_rising.as_ref().map(|q| breakout(q.value)).unwrap_or_else(|| "–".into())}</b>
                <span title=top_rising.as_ref().map(|q| q.query.clone()).unwrap_or_default()>{top_rising.as_ref().map(|q| q.query.clone()).unwrap_or_else(|| "nothing grew markedly".into())}</span></div>
        </div>
        <div class="bf-card yt2-chart">
            <h3>"Interest over 12 months" <span>"each line on its own index, 100 = its peak"</span></h3>
            <div class="yt2-lg"><span><i class="g"></i>"Google"</span><span><i class="y"></i>"YouTube"</span></div>
            <svg viewBox="0 0 520 92" preserveAspectRatio="none" aria-hidden="true">
                <polyline points=g_line fill="none" stroke="var(--ink)" stroke-width="1.6" stroke-linejoin="round" vector-effect="non-scaling-stroke"/>
                <polyline points=y_line fill="none" stroke="var(--accent)" stroke-width="2" stroke-linejoin="round" vector-effect="non-scaling-stroke"/>
            </svg>
        </div>
        {(!check.top.is_empty() || !check.rising.is_empty()).then(|| view! {
            <div class="bf-card yt2-rel">
                {(!check.top.is_empty()).then(|| view! {
                    <span class="bf-k">"Also searched on YouTube"</span>
                    {check.top.iter().map(|q| view! { <span class="yt2-chip">{q.query.clone()}<em>{q.value}</em></span> }).collect_view()}
                })}
                {(!check.rising.is_empty()).then(|| view! {
                    <span class="bf-k">"Rising"</span>
                    {check.rising.iter().map(|q| view! { <span class="yt2-chip" data-up="">{q.query.clone()}<em>{breakout(q.value)}</em></span> }).collect_view()}
                })}
            </div>
        })}
    }
}

/// The phrases grouped into topics, and which engine each topic lives on.
#[component]
fn EngineTopics(o: SourceOverlap) -> impl IntoView {
    let seed = o.keyword.clone();
    // phrase -> bucket: "all", or the one engine that offers it
    let mut bucket: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut items: Vec<Suggestion> = Vec::new();
    for s in o.shared.iter().filter(|s| !crate::domain::is_noise(&seed, s)) {
        bucket.insert(s.text.to_lowercase(), "all".into());
        items.push(s.clone());
    }
    for (k, v) in &o.only {
        for s in v.iter().filter(|s| !crate::domain::is_noise(&seed, s)) {
            bucket.insert(s.text.to_lowercase(), k.clone());
            items.push(s.clone());
        }
    }
    let mut keys: Vec<String> = vec!["all".into()];
    keys.extend(o.only.iter().map(|x| x.0.clone()));
    let mut clusters: Vec<crate::aeo::Cluster> = crate::aeo::cluster(&seed, &items).into_iter().filter(|c| c.len() >= 3).collect();
    clusters.sort_by_key(|c| std::cmp::Reverse(c.len()));
    clusters.truncate(10);
    let label = |k: &str| if k == "all" { "every engine".to_string() } else { Source::parse(k).label().to_string() };
    let rows: Vec<(String, usize, i64, Vec<(String, usize)>, String)> = clusters.iter().map(|c| {
        let counts: Vec<(String, usize)> = keys.iter().map(|k| (k.clone(), c.phrases.iter().filter(|p| bucket.get(&p.text.to_lowercase()) == Some(k)).count())).collect();
        let n = c.len().max(1);
        let top = counts.iter().max_by_key(|x| x.1).cloned().unwrap_or_default();
        let lean = if top.1 * 10 >= n * 6 { format!("mostly {}", label(&top.0)) } else { "spread across engines".to_string() };
        (c.label.clone(), c.len(), c.volume, counts, lean)
    }).collect();
    let keys_l = keys.clone();
    (!rows.is_empty()).then(|| view! {
        <div class="ov2-sec">
            <h3 class="ov2-h">"Topics by engine" <span class="bf-k">"the same phrases grouped into topics: where each topic is searched"</span></h3>
            <div class="ov2-lg">{keys_l.iter().map(|k| view! { <span><i data-k=k.clone()></i>{label(k)}</span> }).collect_view()}</div>
            <div class="ov2-tt">
                {rows.into_iter().map(|(name, n, vol, counts, lean)| view! {
                    <div class="ov2-tr">
                        <span class="ov2-tn" title=name.clone()><b>{name.clone()}</b><small>{format!("{n} phrases{}", if vol > 0 { format!(" · {} / mo", format_volume(vol)) } else { String::new() })}</small></span>
                        <span class="ov2-sb">{counts.into_iter().filter(|c| c.1 > 0).map(|(k, c)| view! { <i data-k=k style=format!("flex:{c} 1 0") title=format!("{c}")></i> }).collect_view()}</span>
                        <span class="ov2-lean">{lean}</span>
                    </div>
                }).collect_view()}
            </div>
        </div>
    })
}

/// What changed on each engine since its previous run, and which new
/// phrases are now offered everywhere: topics that are spreading.
#[component]
fn EngineChangeView(id: String, shared: Vec<String>) -> impl IntoView {
    let data = Resource::new(move || id.clone(), engines_change);
    view! {
        <Suspense fallback=|| ()>
            {move || data.get().and_then(|r| r.ok()).filter(|v| !v.is_empty()).map(|v| {
                let spread: Vec<String> = v.iter().flat_map(|c| c.added.iter().map(|a| a.0.clone()))
                    .filter(|t| shared.iter().any(|s| s.eq_ignore_ascii_case(t))).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
                view! {
                    <div class="ov2-sec">
                        <h3 class="ov2-h">"Since the last runs" <span class="bf-k">"new suggestions per engine, noise set aside"</span></h3>
                        {(!spread.is_empty()).then(|| view! {
                            <p class="ov2-spread"><em>{format!("{} new on all engines:", spread.len())}</em>" "{spread.iter().take(8).cloned().collect::<Vec<_>>().join(", ")}</p>
                        })}
                        <div class="ov2-ch">
                            {v.into_iter().map(|c| view! {
                                <div class="ov2-o">
                                    <h4>{Source::parse(&c.source).label()}<span class="bf-k">{format!(" · vs {}", c.since)}</span></h4>
                                    <p>{format!("{} new, {} gone", c.added.len(), c.removed)}</p>
                                    <ul>{c.added.iter().take(6).map(|(t, vol)| view! {
                                        <li><label><input type="checkbox" class="pick" value=t.clone()/><span>{t.clone()}</span><em>{vol.filter(|x| *x > 0).map(format_volume).unwrap_or_default()}</em></label></li>
                                    }).collect_view()}</ul>
                                    {(c.added.is_empty()).then(|| view! { <p class="bf-k">"No new phrases."</p> })}
                                </div>
                            }).collect_view()}
                        </div>
                    </div>
                }
            })}
        </Suspense>
    }
}

#[component]
fn OverlapList(items: Vec<Suggestion>, seed: String) -> impl IntoView {
    const PREVIEW: usize = 12;
    let open = RwSignal::new(false);
    let show_noise = RwSignal::new(false);
    // noise last and hidden until asked for: letter completions are not topics
    let (real, noise): (Vec<Suggestion>, Vec<Suggestion>) = items.into_iter().partition(|s| !crate::domain::is_noise(&seed, s));
    let total = real.len();
    let n_noise = noise.len();
    let row = |s: Suggestion, hidden: Box<dyn Fn() -> bool + Send + Sync>, noisy: bool| {
        let vol = s.search_volume.filter(|v| *v > 0).map(|v| view! { <span class="vol">{format_volume(v)}</span> });
        view! {
            <li class:hidden-item=hidden data-noise=noisy.then_some("")>
                <label class="ov2-row"><input type="checkbox" class="pick" value=s.text.clone() aria-label=format!("Brief {}", s.text)/><span>{s.text.clone()}</span></label>
                {vol}
            </li>
        }
    };
    view! {
        <ul class="q-list">
            {real.into_iter().enumerate().map(|(i, s)| row(s, Box::new(move || i >= PREVIEW && !open.get()), false)).collect_view()}
            {noise.into_iter().map(|s| row(s, Box::new(move || !show_noise.get()), true)).collect_view()}
        </ul>
        <div class="ov2-more">
            {(total > PREVIEW).then(|| view! {
                <button class="expand" on:click=move |_| open.update(|o| *o = !*o)>
                    {move || if open.get() { "Show less".to_string() } else { format!("+{} more", total - PREVIEW) }}
                </button>
            })}
            {(n_noise > 0).then(|| view! {
                <button class="ov2-noise" title="Completions of single letters with no measured searches" on:click=move |_| show_noise.update(|v| *v = !*v)>
                    {move || if show_noise.get() { "Hide noise".to_string() } else { format!("+{n_noise} noise") }}
                </button>
            })}
        </div>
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

/// Colours for the kinds of question, biggest first: the accent, its lighter
/// steps, then ink fading to grey
const DONUT: [&str; 10] = ["#ff5a3c", "#ff8a6e", "#ffb7a5", "var(--d4)", "var(--d5)", "var(--d6)", "var(--d7)", "var(--d8)", "var(--d9)", "var(--d10)"];

/// One kind of question per segment of a ring, its length the share of the
/// questions. The middle names the kind under the pointer (or the biggest);
/// the list under it opens each kind to its questions, several at once.
#[component]
fn QuestionDonut(groups: Vec<ModifierGroup>, pick: RwSignal<Option<String>>) -> impl IntoView {
    let total: usize = groups.iter().map(|(_, v)| v.len()).sum::<usize>().max(1);
    let n = groups.len();
    let focus = RwSignal::new(None::<usize>);
    let open = RwSignal::new(Vec::<usize>::new());
    let names = StoredValue::new(groups.iter().map(|(m, _)| m.clone()).collect::<Vec<_>>());
    // opening a kind also filters the phrase table to it
    let toggle = move |i: usize| {
        let opening = !open.with_untracked(|o| o.contains(&i));
        open.update(|o| if let Some(p) = o.iter().position(|x| *x == i) { o.remove(p); } else { o.push(i); });
        if opening {
            pick.set(names.with_value(|n| n.get(i).cloned()));
        }
    };
    let color = move |i: usize| DONUT[i.min(DONUT.len() - 1)];
    // arcs: a small gap between segments, round ends
    let (cx, cy, r) = (130.0_f64, 130.0_f64, 104.0_f64);
    let gap = if n > 1 { 2.6_f64.to_radians() } else { 0.0 };
    let mut start = -std::f64::consts::FRAC_PI_2;
    let arcs: Vec<(usize, String)> = groups
        .iter()
        .enumerate()
        .map(|(i, (_, v))| {
            let sweep = (v.len() as f64 / total as f64) * std::f64::consts::TAU;
            let a0 = start + gap / 2.0;
            let a1 = (start + sweep - gap / 2.0).max(a0 + 0.001);
            start += sweep;
            let (x0, y0) = (cx + r * a0.cos(), cy + r * a0.sin());
            let (x1, y1) = (cx + r * a1.cos(), cy + r * a1.sin());
            let large = if a1 - a0 > std::f64::consts::PI { 1 } else { 0 };
            (i, format!("M {x0:.2} {y0:.2} A {r} {r} 0 {large} 1 {x1:.2} {y1:.2}"))
        })
        .collect();
    let info = StoredValue::new(groups.iter().map(|(m, v)| (m.clone(), v.len())).collect::<Vec<_>>());
    let lists = StoredValue::new(groups);
    let shown = move || focus.get().or_else(|| open.with(|o| o.last().copied())).unwrap_or(0);
    view! {
        <div class="qd">
            <svg class="qd-ring" viewBox="0 0 260 260" role="img" aria-label="Questions by kind">
                {arcs.into_iter().map(|(i, d)| view! {
                    <path d=d class="qd-seg" style=format!("stroke:{}", color(i)) data-dim=move || (focus.get().is_some_and(|f| f != i)).then_some("")
                        on:mouseenter=move |_| focus.set(Some(i)) on:mouseleave=move |_| focus.set(None) on:click=move |_| toggle(i)>
                        <title>{info.with_value(|v| format!("{} · {}", v[i].0, v[i].1))}</title>
                    </path>
                }).collect_view()}
                {move || {
                    let i = shown();
                    let (name, k) = info.with_value(|v| v.get(i).cloned().unwrap_or_default());
                    let pct = (k as f64 / total as f64 * 100.0).round();
                    view! {
                        <text x="130" y="112" class="qd-c__k">{capitalise(&name)}</text>
                        <text x="130" y="146" class="qd-c__n">{k}</text>
                        <text x="130" y="170" class="qd-c__s">{format!("{pct:.0}% of questions")}</text>
                    }
                }}
            </svg>
            <div class="qd-list">
                {info.with_value(|v| v.clone()).into_iter().enumerate().map(|(i, (m, k))| {
                    let pct = (k as f64 / total as f64 * 100.0).round();
                    view! {
                        <button type="button" class="qd-row" aria-expanded=move || open.with(|o| o.contains(&i)).to_string()
                            data-focus=move || (focus.get() == Some(i)).then_some("")
                            on:mouseenter=move |_| focus.set(Some(i)) on:mouseleave=move |_| focus.set(None) on:click=move |_| toggle(i)>
                            <i class="qd-dot" style=format!("background:{}", color(i))></i>
                            <span class="qd-name">{capitalise(&m)}</span>
                            <span class="qd-k">{k}</span>
                            <span class="qd-pct">{format!("{pct:.0}%")}</span>
                            <svg class="qd-chev" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M4 6l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>
                        </button>
                        {move || open.with(|o| o.contains(&i)).then(|| view! {
                            <ul class="qd-qs">
                                {lists.with_value(|l| l[i].1.iter().map(|s| view! {
                                    <li><span>{s.text.clone()}</span><em>{s.search_volume.map(format_volume).unwrap_or_default()}</em></li>
                                }).collect_view())}
                            </ul>
                        })}
                    }
                }).collect_view()}
            </div>
        </div>
    }
}

/// The groups of one category without the wheel: a tree in box-drawing
/// characters, as the home page draws its map, or a ranking of the modifiers.
/// The three most searched phrases are set in orange; each branch shows its
/// strongest three and opens for the rest.
#[component]
fn QuestionViews(groups: Vec<ModifierGroup>, mode: usize, pick: RwSignal<Option<String>>) -> impl IntoView {
    let ranking = mode == 1;
    let mut gs = groups;
    for (_, v) in gs.iter_mut() {
        v.sort_by_key(|s| std::cmp::Reverse(s.search_volume.unwrap_or(0)));
    }
    gs.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    let mut vols: Vec<i64> = gs.iter().flat_map(|(_, v)| v.iter().filter_map(|s| s.search_volume)).collect();
    vols.sort_unstable_by(|a, b| b.cmp(a));
    let hot_from = vols.get(2).copied().unwrap_or(i64::MAX).max(1);
    let is_hot = move |s: &Suggestion| s.search_volume.is_some_and(|v| v >= hot_from);
    let open = RwSignal::new(Vec::<String>::new());
    let max_n = gs.iter().map(|(_, v)| v.len()).max().unwrap_or(1).max(1);
    let n_groups = gs.len();
    if mode == 2 {
        return view! { <QuestionDonut groups=gs pick=pick/> }.into_any();
    }
    if ranking {
        return view! {
            <div class="qv-rank">
                {gs.into_iter().map(|(m, v)| {
                    let n = v.len();
                    let key = m.clone();
                    let key2 = m.clone();
                    let width = format!("width:{:.0}%", n as f64 / max_n as f64 * 100.0);
                    let chips = StoredValue::new(v);
                    view! {
                        <div class="qv-r">
                            <button type="button" class="qv-r__m" title="Show these in the table" on:click={ let m = m.clone(); move |_| pick.set(Some(m.clone())) }>{m.clone()}</button>
                            <span class="qv-r__bar"><i style=width></i></span>
                            <span class="qv-r__n">{n}</span>
                            <span class="qv-r__q">
                                {move || {
                                    let all = open.with(|o| o.contains(&key));
                                    chips.with_value(|v| v.iter().take(if all { v.len() } else { 2 }).map(|s| view! {
                                        <span class="qv-chip" data-hot=is_hot(s).then_some("")>{s.text.clone()}
                                            {s.search_volume.map(|x| view! { <em>{format_volume(x)}</em> })}</span>
                                    }).collect_view())
                                }}
                                {(n > 2).then(|| view! {
                                    <button type="button" class="qv-more" on:click=move |_| open.update(|o| if let Some(i) = o.iter().position(|x| *x == key2) { o.remove(i); } else { o.push(key2.clone()); })>
                                        {move || if open.with(|o| o.contains(&m)) { "less".to_string() } else { format!("+{}", n - 2) }}
                                    </button>
                                })}
                            </span>
                        </div>
                    }
                }).collect_view()}
            </div>
        }.into_any();
    }
    view! {
        <div class="qv-tree" role="tree">
            {gs.into_iter().enumerate().map(|(gi, (m, v))| {
                let last = gi + 1 == n_groups;
                let n = v.len();
                let key = m.clone();
                let key2 = m.clone();
                let rows = StoredValue::new(v);
                let stem = if last { "    " } else { "│   " };
                view! {
                    <div class="qv-l qv-l--m" role="treeitem"><span class="qv-g">{if last { "└── " } else { "├── " }}</span><button type="button" class="qv-kind" title="Show these in the table" on:click={ let m = m.clone(); move |_| pick.set(Some(m.clone())) }>{m.clone()}</button>" "<span class="qv-n">{n}</span></div>
                    {move || {
                        let all = open.with(|o| o.contains(&key));
                        let shown = if all { n } else { n.min(3) };
                        rows.with_value(|v| v.iter().take(shown).enumerate().map(|(i, s)| {
                            let end = i + 1 == shown && n <= shown;
                            view! {
                                <div class="qv-l" data-hot=is_hot(s).then_some("")>
                                    <span class="qv-g">{stem}{if end { "└─ " } else { "├─ " }}</span>
                                    <span class="qv-t">{s.text.clone()}</span>
                                    <span class="qv-v">{s.search_volume.map(format_volume).unwrap_or_default()}</span>
                                </div>
                            }
                        }).collect_view())
                    }}
                    {(n > 3).then(|| view! {
                        <div class="qv-l"><span class="qv-g">{stem}"└─ "</span>
                            <button type="button" class="qv-more" on:click=move |_| open.update(|o| if let Some(i) = o.iter().position(|x| *x == key2) { o.remove(i); } else { o.push(key2.clone()); })>
                                {move || if open.with(|o| o.contains(&m)) { "show less".to_string() } else { format!("+{} more", n - 3) }}
                            </button>
                        </div>
                    })}
                }
            }).collect_view()}
        </div>
    }.into_any()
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
    let table_controls2 = StoredValue::new(table_id.clone());
    // The table: every phrase of the category, sortable and filterable. Rows
    // stay in the page when filtered out (only hidden), so ticks survive.
    let table_open = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let pick = RwSignal::new(None::<String>);
    // (column, descending): 0 group, 1 phrase, 2 Google, 3 Bing, 4 CPC, 5 competition
    let sort = RwSignal::new((2usize, true));
    let kinds: Vec<(String, usize)> = gs.iter().map(|(m, v)| (m.clone(), v.len())).collect();
    let rows = StoredValue::new(gs.iter().flat_map(|(_, v)| v.iter().cloned()).collect::<Vec<Suggestion>>());
    let mut cols: Vec<(usize, &'static str, bool)> = vec![(0, "Group", false), (1, "Keyword phrase", false)];
    if has_volume { cols.push((2, "Google / month", true)); }
    if has_bing { cols.push((3, "Bing / month", true)); }
    if has_cpc { cols.push((4, "CPC (USD)", true)); }
    if has_competition { cols.push((5, "Paid competition (0–100)", true)); }
    let order = Memo::new(move |_| {
        let (key, desc) = sort.get();
        rows.with_value(|r| {
            let mut idx: Vec<usize> = (0..r.len()).collect();
            idx.sort_by(|&a, &b| {
                let (x, y) = (&r[a], &r[b]);
                let o = match key {
                    0 => x.modifier.cmp(&y.modifier),
                    1 => x.text.cmp(&y.text),
                    2 => x.search_volume.unwrap_or(-1).cmp(&y.search_volume.unwrap_or(-1)),
                    3 => x.bing_volume.unwrap_or(-1).cmp(&y.bing_volume.unwrap_or(-1)),
                    4 => x.cpc.unwrap_or(-1.0).total_cmp(&y.cpc.unwrap_or(-1.0)),
                    _ => x.competition.unwrap_or(-1).cmp(&y.competition.unwrap_or(-1)),
                };
                if desc { o.reverse() } else { o }
            });
            idx
        })
    });
    let matches = move |s: &Suggestion, q: &str, k: &Option<String>| {
        (q.is_empty() || s.text.to_lowercase().contains(q)) && k.as_ref().is_none_or(|m| s.modifier.eq_ignore_ascii_case(m))
    };
    let matching_n = Memo::new(move |_| {
        let q = query.get().trim().to_lowercase();
        let k = pick.get();
        rows.with_value(|r| r.iter().filter(|s| matches(s, &q, &k)).count())
    });
    // which rows show: those that match, in sort order, the first few unless expanded
    let visible = Memo::new(move |_| {
        let q = query.get().trim().to_lowercase();
        let k = pick.get();
        let all = expanded.get();
        let ord = order.get();
        rows.with_value(|r| {
            let mut v = vec![false; r.len()];
            let mut shown = 0usize;
            for i in ord {
                if matches(&r[i], &q, &k) && (all || shown < TABLE_PREVIEW) {
                    v[i] = true;
                    shown += 1;
                }
            }
            v
        })
    });
    // picking a kind anywhere opens the table on it
    Effect::new(move |_| {
        if pick.get().is_some() {
            table_open.set(true);
        }
    });

    // How the groups are drawn: a tree (as on the home page), a ranking of
    // the modifiers, or the wheel. Remembered per browser.
    // 2 = donut (the main view), 0 = tree; ranking (1) and wheel (3) are off
    let mode = RwSignal::new(2usize);
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let stored = web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item("atp.qview").ok().flatten())
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|v| *v == 0 || *v == 2);
        if let Some(v) = stored {
            mode.set(v);
        }
    });
    let set_mode = move |v: usize| {
        mode.set(v);
        #[cfg(feature = "hydrate")]
        if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = s.set_item("atp.qview", &v.to_string());
        }
    };
    let view_groups = StoredValue::new(gs.clone());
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
        let active = active_tab.get() == index && mode.get() == 3;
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
                <span class="qv-modes" role="group" aria-label="Show as">
                    {[(2usize, "Donut"), (0, "Tree")].into_iter().map(|(i, l)| view! {
                        <button type="button" class="qv-mode" aria-pressed=move || (mode.get() == i).to_string()
                            on:click=move |_| set_mode(i)>{l}</button>
                    }).collect_view()}
                </span>
                <button class="png" on:click=save_png disabled=move || !chart_ready.get() hidden=move || mode.get() != 3
                        title="Download this wheel as PNG">
                    "PNG"
                </button>
            </h2>
            <div class="wheel-body">
            <div class="wheel-chart">
                {move || (mode.get() != 3).then(|| view! { <QuestionViews groups=view_groups.get_value() mode=mode.get() pick=pick/> })}
                <div class="wheel-stage" hidden=move || mode.get() != 3 aria-busy=move || (!chart_ready.get() && !chart_failed.get()).to_string()>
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
                        {move || (mode.get() == 3).then(|| view! {
                            <For each=move || vec![chart_attempt.get()] key=|attempt| *attempt
                                 children=move |_| view! { <Wheel groups=chart_groups.get_value()/> }/>
                        })}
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
            </div>
            // The phrases of this category as a table to tick from, in a card
            // of its own that folds away. Sort by any column, filter by text or
            // by kind of question; picking a kind in the views above filters it.
            <section class="pt-card">
                <button type="button" class="pt-head" aria-expanded=move || table_open.get().to_string() aria-controls=table_controls
                    on:click=move |_| table_open.update(|o| *o = !*o)>
                    <svg class="pt-chev" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M4 6l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>
                    <b>{format!("{} phrases", cat.label())}</b>
                    <span class="pt-sub">{move || {
                        let shown = visible.with(|v| v.iter().filter(|x| **x).count());
                        if shown == total { format!("{total} · tick to brief") } else { format!("{shown} of {total} · tick to brief") }
                    }}</span>
                </button>
                <div class="pt-body" hidden=move || !table_open.get()>
                    <div class="pt-tools">
                        <input type="search" class="pt-filter" placeholder="Filter phrases" aria-label="Filter phrases"
                            prop:value=move || query.get() on:input=move |e| query.set(event_target_value(&e))/>
                        <select class="pt-kind" aria-label="Kind of question" prop:value=move || pick.get().unwrap_or_default()
                            on:change=move |e| { let v = event_target_value(&e); pick.set((!v.is_empty()).then_some(v)); }>
                            <option value="">"Every kind"</option>
                            {kinds.into_iter().map(|(m, n)| view! { <option value=m.clone()>{format!("{m} · {n}")}</option> }).collect_view()}
                        </select>
                        {move || pick.get().map(|m| view! {
                            <button type="button" class="pt-chip" on:click=move |_| pick.set(None) title="Show every kind">{m}" ×"</button>
                        })}
                    </div>
                    <div class="wheel-table-scroll" role="region" tabindex="0" aria-label=format!("{} phrase data", cat.label())>
                        <table class="intent-table wheel-table pt-table" id=table_id>
                            <thead><tr>
                                <th scope="col">"Select"</th>
                                {cols.into_iter().map(|(key, label, num)| view! {
                                    <th scope="col" class:num=num aria-sort=move || match sort.get() { (k, true) if k == key => "descending", (k, false) if k == key => "ascending", _ => "none" }>
                                        <button type="button" class="pt-sort" on:click=move |_| sort.update(|(k, d)| if *k == key { *d = !*d } else { *k = key; *d = key != 1 && key != 0 })>
                                            {label}
                                            <span class="pt-arrow">{move || match sort.get() { (k, true) if k == key => "↓", (k, false) if k == key => "↑", _ => "" }}</span>
                                        </button>
                                    </th>
                                }).collect_view()}
                            </tr></thead>
                            <tbody>
                                <For each=move || order.get() key=|i| *i children=move |i| {
                                    let s = rows.with_value(|r| r[i].clone());
                                    let href = format!("https://www.google.com/search?q={}", urlencode(&s.text));
                                    let label = format!("Select {} for a content brief", s.text);
                                    view! {
                                        <tr hidden=move || !visible.with(|v| v.get(i).copied().unwrap_or(false))>
                                            <td class="select-cell"><input type="checkbox" class="pick" value=s.text.clone() aria-label=label/></td>
                                            <td class="group-cell">{s.modifier.clone()}</td>
                                            <td class="phrase-cell"><a href=href target="_blank" rel="noreferrer">{s.text.clone()}</a></td>
                                            {has_volume.then(|| view! { <td class="num">{s.search_volume.map(format_volume).unwrap_or_else(|| "–".into())}</td> })}
                                            {has_bing.then(|| view! { <td class="num">{s.bing_volume.map(format_volume).unwrap_or_else(|| "–".into())}</td> })}
                                            {has_cpc.then(|| view! { <td class="num cpc-cell">{s.cpc.map(|v| format!("${v:.2}")).unwrap_or_else(|| "–".into())}</td> })}
                                            {has_competition.then(|| view! { <td class="num">{s.competition.map(|v| v.to_string()).unwrap_or_else(|| "–".into())}</td> })}
                                        </tr>
                                    }
                                }/>
                            </tbody>
                        </table>
                    </div>
                    {move || {
                        let matching = matching_n.get();
                        (matching > TABLE_PREVIEW).then(|| view! {
                            <button class="expand" aria-controls=table_controls2.get_value() aria-expanded=move || expanded.get().to_string()
                                    on:click=move |_| expanded.update(|e| *e = !*e)>
                                {move || if expanded.get() { "Show less".to_string() } else { format!("Show all {}", matching_n.get()) }}
                            </button>
                        })
                    }}
                </div>
            </section>
        </section>
    }
}

/// Rows the phrase table shows before "Show all"
const TABLE_PREVIEW: usize = 25;

/// Days since a YouTube age label in the market's language, "2 miesiące
/// temu" or "9 months ago". Rough by design: a month is 30 days.
fn age_days(age: &str) -> Option<i64> {
    let a = age.to_lowercase();
    let n: i64 = a.split(|c: char| !c.is_ascii_digit()).find(|t| !t.is_empty()).and_then(|t| t.parse().ok()).unwrap_or(1);
    let units: [(&[&str], i64); 5] = [
        (&["second", "minute", "hour", "sekund", "minut", "godzin", "stunde", "heure", "hora"], 0),
        (&["year", "rok", "lat", "jahr", "año", " an", " ans"], 365),
        (&["month", "miesi", "monat", "mois", "mes"], 30),
        (&["week", "tygod", "woche", "semaine", "semana"], 7),
        (&["day", "dni", "dzień", "tag", "jour", "día", "dia"], 1),
    ];
    units.iter().find(|(w, _)| w.iter().any(|w| a.contains(w))).map(|(_, d)| n * d)
}

/// "2 tygodnie temu" as "2 tygodnie": the column already says how long ago.
fn short_age(age: &str) -> String {
    let a = age.trim();
    for tail in [" temu", " ago", " atrás", " il y a"] {
        if let Some(x) = a.strip_suffix(tail) {
            return x.to_string();
        }
    }
    a.strip_prefix("vor ").or_else(|| a.strip_prefix("hace ")).or_else(|| a.strip_prefix("il y a ")).unwrap_or(a).to_string()
}

/// The YouTube video id in a watch URL, for its thumbnail.
fn video_id(url: &str) -> Option<String> {
    url.split(['?', '&']).find_map(|p| p.strip_prefix("v=")).map(|v| v.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect())
}

/// The top videos of a phrase: who holds it, how old they are, and where a
/// new video would land. A summary, views against age, and the ranked list.
#[component]
fn VideoBoard(videos: Vec<crate::domain::YoutubeVideo>) -> impl IntoView {
    let n = videos.len();
    let total: i64 = videos.iter().map(|v| v.views).sum();
    let ages: Vec<Option<i64>> = videos.iter().map(|v| age_days(&v.age)).collect();
    let max = videos.iter().map(|v| v.views).max().unwrap_or(1).max(1);
    let young = ages.iter().filter(|a| a.is_some_and(|d| d < 365)).count();
    let lead = videos.iter().max_by_key(|v| v.views).cloned();
    let lead_share = lead.as_ref().map(|v| v.views * 100 / total.max(1)).unwrap_or(0);
    let mut chans: Vec<&str> = videos.iter().map(|v| v.channel.as_str()).collect();
    chans.sort();
    chans.dedup();
    let repeat: Vec<String> = chans.iter().filter(|c| videos.iter().filter(|v| v.channel == **c).count() > 1).map(|c| c.to_string()).collect();
    // new: under three months; that is the box a fresh video competes in
    let fresh: Vec<i64> = videos.iter().zip(&ages).filter(|(_, a)| a.is_some_and(|d| d <= 90)).map(|(v, _)| v.views).collect();
    let mut sorted: Vec<i64> = videos.iter().map(|v| v.views).collect();
    sorted.sort();
    let median = sorted.get(n / 2).copied().unwrap_or(0);
    let outliers: Vec<String> = videos.iter().filter(|v| v.views > median.max(1) * 5).map(|v| v.channel.clone()).collect();
    let (read_lead, read) = if n == 0 {
        (String::new(), String::new())
    } else if fresh.len() * 2 >= n {
        let (lo, hi) = (fresh.iter().min().copied().unwrap_or(0), fresh.iter().max().copied().unwrap_or(0));
        ("Room for a new video.".to_string(), format!("{} of {n} are under 3 months old, with {}–{} views.{}",
            fresh.len(), format_volume(lo), format_volume(hi),
            if outliers.is_empty() { String::new() } else { format!(" The big numbers ({}) are outliers, not the bar.", outliers.join(", ")) }))
    } else if !fresh.is_empty() {
        ("Needs a clear angle.".to_string(), format!("Only {} of {n} are under 3 months old; older videos hold most places.", fresh.len()))
    } else {
        ("Held by older videos.".to_string(), "No video under 3 months old ranks for this phrase.".to_string())
    };
    let n_fresh = fresh.len();

    // views on a log scale against age, a year wide
    let (w, h, l, b) = (980.0, 230.0, 48.0, 22.0);
    // decades from the smallest video to the biggest, not from 1
    let min = videos.iter().map(|v| v.views).min().unwrap_or(1).max(1);
    let top_v = (max as f64).log10().ceil().max(1.0);
    let low_v = ((min as f64).log10().floor()).min(top_v - 1.0).max(0.0);
    let x = move |d: i64| l + (d.clamp(0, 400) as f64 / 400.0) * (w - l - 10.0);
    let y = move |v: i64| (h - b) - (((v.max(1) as f64).log10() - low_v) / (top_v - low_v)) * (h - b - 24.0);
    let ticks: Vec<i64> = (low_v as u32..=top_v as u32).map(|e| 10i64.pow(e)).collect();
    let fresh_lo = fresh.iter().min().copied().unwrap_or(1000);
    let fresh_hi = fresh.iter().max().copied().unwrap_or(10_000);

    view! {
        <div class="vb">
            <div class="vb-sum">
                <div><b>{format_volume(total)}</b><span>{format!("views in the top {n}")}</span></div>
                <div><b>{format!("{young} of {n}")}</b><span>"under a year old"</span></div>
                {lead.clone().map(|v| view! { <div><b>{v.channel}</b><span>{format!("{lead_share}% of the views, one video")}</span></div> })}
                <div><b>{format!("{} channels", chans.len())}</b><span>{if repeat.is_empty() { "each with one video".to_string() } else { format!("twice: {}", repeat.join(", ")) }}</span></div>
            </div>
            <div class="vb-grid">
                <ol class="vb-list">
                    {videos.iter().zip(&ages).enumerate().map(|(i, (v, a))| {
                        let hot = a.is_some_and(|d| d <= 90);
                        let thumb = video_id(&v.url).map(|id| format!("background-image:url(https://i.ytimg.com/vi/{id}/mqdefault.jpg)")).unwrap_or_default();
                        view! {
                            <li>
                                <span class="vb-n">{i + 1}</span>
                                <a class="vb-th" href=v.url.clone() target="_blank" rel="noreferrer" style=thumb aria-label=v.title.clone()></a>
                                <div class="vb-t">
                                    <a href=v.url.clone() target="_blank" rel="noreferrer" title=v.title.clone()>{v.title.clone()}</a>
                                    <span>{v.channel.clone()}</span>
                                </div>
                                <span class="vb-v"><i style=format!("width:{:.1}%", (v.views as f64 / max as f64 * 100.0).max(2.0))></i><b>{format_volume(v.views)}</b></span>
                                <span class="vb-a" data-hot=hot.then_some("") title=v.age.clone()>{short_age(&v.age)}</span>
                            </li>
                        }
                    }).collect_view()}
                </ol>
                <div class="vb-plot">
                    <div class="vb-plot__hd">
                        <div class="vb-read">
                            <span class="bf-k">"Views against age"</span>
                            <p><em>{read_lead}</em>" "{read}</p>
                        </div>
                        <div class="vb-key"><span><i data-hot=""></i>{format!("under 3 months · {n_fresh}")}</span><span><i></i>{format!("older · {}", n - n_fresh)}</span><span class="bf-k">"views on a log scale"</span></div>
                    </div>
                    <svg viewBox=format!("0 0 {w} {h}") aria-hidden="true">
                        {ticks.iter().map(|t| view! {
                            <line x1=l x2=w - 10.0 y1=y(*t) y2=y(*t) style="stroke:var(--line)"/>
                            <text x=l - 6.0 y=y(*t) + 4.0 text-anchor="end">{format_volume(*t)}</text>
                        }).collect_view()}
                        {[(0, "today"), (90, "3 mo"), (180, "6 mo"), (270, "9 mo"), (365, "1 year")].into_iter().map(|(d, t)| view! {
                            <text x=x(d) y=h - 6.0 text-anchor="middle">{t}</text>
                        }).collect_view()}
                        {(!fresh.is_empty()).then(|| view! {
                            <rect x=x(0) - 6.0 y=y(fresh_hi) - 10.0 width=x(90) - x(0) + 12.0 height=y(fresh_lo) - y(fresh_hi) + 20.0 rx="7" fill="var(--accent-soft)"/>
                            <text x=x(0) y=y(fresh_hi) - 15.0 class="vb-zone">"where a new video lands"</text>
                        })}
                        {videos.iter().zip(&ages).filter_map(|(v, a)| a.map(|d| (v, d))).map(|(v, d)| {
                            let hot = d <= 90;
                            let big = v.views > median.max(1) * 5;
                            view! {
                                <circle cx=x(d) cy=y(v.views) r="5.5" fill=if hot { "var(--accent)" } else { "var(--ink)" } opacity="0.9"><title>{format!("{} · {} · {}", v.title, format_volume(v.views), v.age)}</title></circle>
                                {big.then(|| view! { <text x=x(d) - 9.0 y=y(v.views) + 4.0 text-anchor="end" class="vb-lab">{v.channel.clone()}</text> })}
                            }
                        }).collect_view()}
                    </svg>
                </div>
            </div>
        </div>
    }
}

#[cfg(any(feature = "ssr", test))]
/// Whether YouTube's relative date ("9 months ago", "2 lata temu", "vor 3
/// Jahren") is under a year. Only the unit word matters: "11 months" is
/// under, "1 year" is not. A year word anywhere means old; otherwise a
/// known sub-year unit means young; unknown wording counts as old, which
/// errs toward "settled topic" rather than "contested".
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
                              style="fill:var(--ink)">{l.clone()}</text>
                    }).collect_view()}
                    <text x=cx y=info_top + 12.0 * n_lines + 8.0 text-anchor="middle"
                          dominant-baseline="middle" font-size="14" font-weight="700"
                          font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                          style="fill:var(--accent)">{vol_line}</text>
                    <text x=cx y=info_top + 12.0 * n_lines + 26.0 text-anchor="middle"
                          dominant-baseline="middle" font-size="10"
                          font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                          style="fill:var(--ink-2)">{sub_line}</text>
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
                          style="stroke:var(--line)" stroke-width="1"/>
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
                          style="fill:var(--ink-soft)">{text}</text>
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
                    style="fill:var(--card);stroke:var(--line)" stroke-width="1.5"/>
            <text x=cx y=cy - 6.0 text-anchor="middle" dominant-baseline="middle"
                  font-size="17" font-weight="600" class="hub-text"
                  font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                  style="fill:var(--ink)">{format!("{total}")}</text>
            <text x=cx y=cy + 14.0 text-anchor="middle" dominant-baseline="middle"
                  font-size="10" class="hub-text"
                  font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                  style="fill:var(--ink-2)">"phrases"</text>
            {median_volume.map(|v| view! {
                <text x=cx y=cy + 34.0 text-anchor="middle" dominant-baseline="middle"
                      font-size="10" class="hub-text"
                      font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                      style="fill:var(--ink-2)">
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
                          style="fill:var(--ink-soft)">"Most searched"</text>
                    <circle cx="26" cy="42" r="5" fill="hsl(12 90% 70%)"/>
                    <text x="38" y="42" dominant-baseline="middle" font-size="11"
                          font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                          style="fill:var(--ink-soft)">"Average"</text>
                    <circle cx="26" cy="64" r="5" fill="hsl(12 90% 86%)"/>
                    <text x="38" y="64" dominant-baseline="middle" font-size="11"
                          font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                          style="fill:var(--ink-soft)">"Least searched"</text>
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
              style="fill:var(--ink)" stroke="none"/>
    };

    let arc_view = view! {
        <g class="sector" data-group=format!("g{index}")>
            {leptos::svg::title().child(format!("{}: {count} phrases", label.to_uppercase()))}
            <path d=d.clone() fill="none" style="stroke:var(--line-strong)" stroke-width="3"
                  stroke-linecap="round" class="arc"/>
            // Fat transparent copy: the visible arc is 5px and hard to hit.
            <path d=d fill="none" stroke="transparent" stroke-width="18"
                  stroke-linecap="round"/>
            <text x=lx y=ly text-anchor=anchor dominant-baseline="middle"
                  font-size="13" font-weight="600"
                  font-family="ui-sans-serif, -apple-system, Segoe UI, Inter, system-ui, sans-serif"
                  style="fill:var(--ink)" class="arc-label">
                {capitalise(&label)}
                <tspan font-weight="400" style="fill:var(--ink-3)">{format!(" {count}")}</tspan>
            </text>
        </g>
    };

    (wedge_view, arc_view)
}
