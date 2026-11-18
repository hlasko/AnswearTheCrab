//! Public REST API, `/v1`, for driving this backend from another app.
//!
//! Authenticated by `Authorization: Bearer atp_...` (a project token) or a
//! Clerk session; the auth middleware has already resolved the caller. Each
//! handler calls the same server function the built-in UI uses, inside a
//! small reactive scope that carries the request and app state, so the API
//! and the UI cannot drift apart and project checks live in one place.
//!
//! Work is asynchronous: `POST` returns `202` with an id, and `GET` on that id
//! reports `status` (`pending`, `running`, `done`, `failed`) and the result.

use crate::app::ssr::AppState;
use crate::auth::AuthCtx;
use axum::{
    extract::{Path, Query, State},
    http::{request::Parts, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use leptos::prelude::{provide_context, Owner, ServerFnError};
use serde::Deserialize;
use serde_json::json;
use std::future::Future;

/// Runs a server function with this request's context available.
async fn call<T, F, Fut>(state: &AppState, parts: Parts, f: F) -> Result<T, ApiError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<T, ServerFnError>>,
{
    let owner = Owner::new();
    // The future must be wrapped while the owner is current: ScopedFuture
    // captures the owner at construction and restores it on every poll.
    let fut = owner.with(|| {
        provide_context(state.clone());
        provide_context(parts);
        provide_context(leptos_axum::ResponseOptions::default());
        leptos::reactive::computed::ScopedFuture::new(f())
    });
    let out = fut.await;
    drop(owner);
    out.map_err(ApiError::from)
}

pub struct ApiError(StatusCode, String);

impl From<ServerFnError> for ApiError {
    fn from(e: ServerFnError) -> Self {
        let msg = match &e {
            ServerFnError::ServerError(m) => m.clone(),
            other => other.to_string(),
        };
        let code = if msg == "not found" || msg.ends_with("not found") {
            StatusCode::NOT_FOUND
        } else if msg.contains("read-only") || msg.contains("only the project owner") {
            StatusCode::FORBIDDEN
        } else if msg.contains("not signed in") {
            StatusCode::UNAUTHORIZED
        } else {
            StatusCode::UNPROCESSABLE_ENTITY
        };
        ApiError(code, msg)
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> Self {
        let msg = e.to_string();
        let code = if msg == "not found" {
            StatusCode::NOT_FOUND
        } else if msg.contains("owner") || msg.contains("API token") {
            StatusCode::FORBIDDEN
        } else {
            StatusCode::UNPROCESSABLE_ENTITY
        };
        ApiError(code, msg)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

type ApiResult = Result<Response, ApiError>;

fn ok<T: serde::Serialize>(v: T) -> ApiResult {
    Ok(Json(v).into_response())
}

fn accepted(id: String, kind: &str) -> ApiResult {
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({ "id": id, "status": "pending", "poll": format!("/v1/{kind}/{id}") })),
    )
        .into_response())
}

// ---- me & projects --------------------------------------------------------

async fn me(axum::Extension(ctx): axum::Extension<AuthCtx>) -> ApiResult {
    ok(json!({
        "project_id": ctx.project_id,
        "user_id": ctx.user_id,
        "role": ctx.role,
        "via": format!("{:?}", ctx.via).to_lowercase(),
    }))
}

async fn list_projects(
    State(st): State<AppState>,
    axum::Extension(ctx): axum::Extension<AuthCtx>,
) -> ApiResult {
    ok(crate::projects::list(&st.pool, &ctx).await?)
}

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

#[derive(Deserialize)]
struct NewProjectBody {
    name: String,
    #[serde(default)]
    domain: Option<String>,
}

async fn create_project(
    State(st): State<AppState>,
    axum::Extension(ctx): axum::Extension<AuthCtx>,
    Json(b): Json<NewProjectBody>,
) -> ApiResult {
    let d = crate::aeo::normalise_domain(b.domain.as_deref().unwrap_or(""));
    if !d.is_empty() && !d.contains('.') {
        return Err(anyhow::anyhow!("enter a domain, for example kawa.pl").into());
    }
    let p = crate::projects::create(&st.pool, &ctx, &b.name).await?;
    if !d.is_empty() {
        if let Ok(pid) = uuid::Uuid::parse_str(&p.id) {
            sqlx::query(
                "insert into project_settings (project_id, key, value) values ($1, 'domain', $2)
                 on conflict (project_id, key) do update set value = excluded.value, updated_at = now()",
            )
            .bind(pid)
            .bind(&d)
            .execute(&st.pool)
            .await
            .map_err(anyhow::Error::from)?;
        }
    }
    Ok((StatusCode::CREATED, Json(p)).into_response())
}

async fn list_tokens(
    State(st): State<AppState>,
    axum::Extension(ctx): axum::Extension<AuthCtx>,
) -> ApiResult {
    ok(crate::projects::tokens(&st.pool, &ctx).await?)
}

async fn create_token(
    State(st): State<AppState>,
    axum::Extension(ctx): axum::Extension<AuthCtx>,
    Json(b): Json<NameBody>,
) -> ApiResult {
    let t = crate::projects::create_token(&st.pool, &ctx, &b.name).await?;
    Ok((StatusCode::CREATED, Json(t)).into_response())
}

async fn revoke_token(
    State(st): State<AppState>,
    axum::Extension(ctx): axum::Extension<AuthCtx>,
    Path(id): Path<uuid::Uuid>,
) -> ApiResult {
    crate::projects::revoke_token(&st.pool, &ctx, id).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

// ---- searches ---------------------------------------------------------------

#[derive(Deserialize)]
struct NewSearch {
    keyword: String,
    /// e.g. "pl-pl", "en-us"; see GET /v1/markets.
    market: String,
    #[serde(default = "google")]
    source: String,
    #[serde(default)]
    light: bool,
}

fn google() -> String {
    "google".into()
}

async fn markets() -> ApiResult {
    ok(crate::domain::MARKETS
        .iter()
        .map(|m| json!({ "market": format!("{}-{}", m.language, m.country), "label": m.label }))
        .collect::<Vec<_>>())
}

async fn create_search(State(st): State<AppState>, parts: Parts, Json(b): Json<NewSearch>) -> ApiResult {
    let id = call(&st, parts, || {
        crate::app::create_search(
            b.keyword,
            b.market,
            b.source,
            b.light.then(|| "on".to_string()),
        )
    })
    .await?;
    accepted(id, "searches")
}

async fn list_searches(State(st): State<AppState>, parts: Parts) -> ApiResult {
    ok(call(&st, parts, crate::app::recent_searches).await?)
}

async fn get_search(State(st): State<AppState>, parts: Parts, Path(id): Path<String>) -> ApiResult {
    let p2 = parts.clone();
    let result = call(&st, parts, || crate::app::get_search(id.clone())).await?;
    let light = call(&st, p2, || crate::app::get_light_info(id)).await?;
    ok(json!({
        "search": result.search,
        "suggestions": result.suggestions,
        "light": light,
    }))
}

async fn rerun_search(State(st): State<AppState>, parts: Parts, Path(id): Path<String>) -> ApiResult {
    let new_id = call(&st, parts, || crate::app::update_search(id)).await?;
    accepted(new_id, "searches")
}

async fn search_alphabet(State(st): State<AppState>, parts: Parts, Path(id): Path<String>) -> ApiResult {
    let added = call(&st, parts, || crate::app::fetch_alphabet(id)).await?;
    ok(json!({ "added": added }))
}

// ---- briefs -----------------------------------------------------------------

#[derive(Deserialize)]
struct NewBriefs {
    topics: Vec<String>,
    market: String,
    #[serde(default)]
    search_id: Option<String>,
}

async fn create_briefs(State(st): State<AppState>, parts: Parts, Json(b): Json<NewBriefs>) -> ApiResult {
    // Queue each topic on its own so every id comes back, not just the first.
    let mut ids = Vec::new();
    for t in b.topics.iter().take(20) {
        let id = call(&st, parts.clone(), || {
            crate::app::create_briefs(
                t.clone(),
                b.market.clone(),
                b.search_id.clone().unwrap_or_default(),
                Some("1".into()),
            )
        })
        .await?;
        ids.push(id);
    }
    if ids.is_empty() {
        return Err(ApiError(StatusCode::UNPROCESSABLE_ENTITY, "pick at least one topic".into()));
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "ids": ids,
            "status": "pending",
            "poll": ids.iter().map(|i| format!("/v1/briefs/{i}")).collect::<Vec<_>>(),
        })),
    )
        .into_response())
}

async fn list_briefs(State(st): State<AppState>, parts: Parts) -> ApiResult {
    ok(call(&st, parts, crate::app::list_briefs).await?)
}

async fn get_brief(State(st): State<AppState>, parts: Parts, Path(id): Path<String>) -> ApiResult {
    ok(call(&st, parts, || crate::app::get_brief(id)).await?)
}

// ---- drafts -----------------------------------------------------------------

#[derive(Deserialize)]
struct NewDraft {
    /// "article" (default) or "faq".
    #[serde(default)]
    kind: Option<String>,
}

async fn create_draft(
    State(st): State<AppState>,
    parts: Parts,
    Path(brief_id): Path<String>,
    body: Option<Json<NewDraft>>,
) -> ApiResult {
    let kind = body.and_then(|b| b.0.kind);
    let id = call(&st, parts, || crate::app::write_draft(brief_id, kind)).await?;
    accepted(id, "drafts")
}

async fn list_drafts(State(st): State<AppState>, parts: Parts, Path(brief_id): Path<String>) -> ApiResult {
    ok(call(&st, parts, || crate::app::list_drafts(brief_id)).await?)
}

#[derive(Deserialize)]
struct DraftQuery {
    brief_id: String,
}

/// One draft. Drafts are listed per brief, so the brief id is required.
async fn get_draft(
    State(st): State<AppState>,
    parts: Parts,
    Path(id): Path<String>,
    Query(q): Query<DraftQuery>,
) -> ApiResult {
    let all = call(&st, parts, || crate::app::list_drafts(q.brief_id)).await?;
    match all.into_iter().find(|d| d.id == id) {
        Some(d) => ok(d),
        None => Err(ApiError(StatusCode::NOT_FOUND, "not found".into())),
    }
}

#[derive(Deserialize)]
struct Revise {
    instruction: String,
}

async fn revise_draft(
    State(st): State<AppState>,
    parts: Parts,
    Path(id): Path<String>,
    Json(b): Json<Revise>,
) -> ApiResult {
    let new_id = call(&st, parts, || crate::app::revise_draft(id, b.instruction)).await?;
    accepted(new_id, "drafts")
}

// ---- settings & watches ---------------------------------------------------

async fn get_settings(State(st): State<AppState>, parts: Parts) -> ApiResult {
    let domain = call(&st, parts, crate::app::my_domain).await?;
    ok(json!({ "domain": domain }))
}

#[derive(Deserialize)]
struct SettingsBody {
    domain: String,
}

async fn put_settings(State(st): State<AppState>, parts: Parts, Json(b): Json<SettingsBody>) -> ApiResult {
    let domain = call(&st, parts, || crate::app::set_my_domain(b.domain)).await?;
    ok(json!({ "domain": domain }))
}

async fn list_watches(State(st): State<AppState>, parts: Parts) -> ApiResult {
    ok(call(&st, parts, crate::app::list_watches).await?)
}

#[derive(Deserialize)]
struct WatchBody {
    search_id: String,
    #[serde(default)]
    every_days: Option<i32>,
}

async fn toggle_watch(State(st): State<AppState>, parts: Parts, Json(b): Json<WatchBody>) -> ApiResult {
    let on = call(&st, parts, || crate::app::toggle_watch(b.search_id, b.every_days)).await?;
    ok(json!({ "enabled": on }))
}

async fn openapi() -> impl IntoResponse {
    (
        [("content-type", "application/yaml")],
        include_str!("../docs/openapi.yaml"),
    )
}

async fn health() -> &'static str {
    "ok"
}

pub fn router<S: Clone + Send + Sync + 'static>(state: AppState) -> Router<S> {
    Router::new()
        .route("/healthz", get(health))
        .route("/v1/openapi.yaml", get(openapi))
        .route("/v1/me", get(me))
        .route("/v1/markets", get(markets))
        .route("/v1/projects", get(list_projects).post(create_project))
        .route("/v1/tokens", get(list_tokens).post(create_token))
        .route("/v1/tokens/{id}", axum::routing::delete(revoke_token))
        .route("/v1/settings", get(get_settings).put(put_settings))
        .route("/v1/searches", get(list_searches).post(create_search))
        .route("/v1/searches/{id}", get(get_search))
        .route("/v1/searches/{id}/rerun", post(rerun_search))
        .route("/v1/searches/{id}/alphabet", post(search_alphabet))
        .route("/v1/briefs", get(list_briefs).post(create_briefs))
        .route("/v1/briefs/{id}", get(get_brief))
        .route("/v1/briefs/{id}/drafts", get(list_drafts).post(create_draft))
        .route("/v1/drafts/{id}", get(get_draft))
        .route("/v1/drafts/{id}/revise", post(revise_draft))
        .route("/v1/watches", get(list_watches).post(toggle_watch))
        .with_state(state)
}
