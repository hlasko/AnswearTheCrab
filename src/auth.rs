//! Who is asking, and in which project.
//!
//! Every request is resolved to an [`AuthCtx`] once, by [`middleware`], and the
//! result rides along as a request extension. Server functions and the REST
//! API read it from there; nothing below this layer ever trusts a project id
//! from the client without checking membership.
//!
//! Three ways in:
//! * **API token** (`Authorization: Bearer atp_...`): bound to one project.
//!   This is how another app's UI uses this backend.
//! * **Clerk session** (`__session` cookie or a Clerk JWT as bearer), when
//!   `AUTH_MODE=clerk`. Built but off by default; see `docs/auth.md`.
//! * **Local** (`AUTH_MODE=none`, the default): everyone is the built-in local
//!   user, as before projects existed. The active project comes from the
//!   `atp_project` cookie, checked against membership.

use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

/// The built-in user and project created by migration 0026.
pub const LOCAL_USER: Uuid = Uuid::from_u128(1);
pub const DEFAULT_PROJECT: Uuid = Uuid::from_u128(1);

/// Cookie holding the active project in the browser UI.
pub const PROJECT_COOKIE: &str = "atp_project";

/// Prefix of every API token secret, so leaked ones are easy to grep for.
pub const TOKEN_PREFIX: &str = "atp_";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    Local,
    Clerk,
    Token,
}

/// The resolved caller.
#[derive(Debug, Clone)]
pub struct AuthCtx {
    pub user_id: Option<Uuid>,
    pub project_id: Uuid,
    pub role: String,
    pub via: Via,
}

impl AuthCtx {
    /// Owners and editors change things; reviewers, viewers and guests read.
    pub fn can_write(&self) -> bool {
        self.role == "owner" || self.role == "editor"
    }

    /// A guest sees only the articles shared with them, nothing else.
    pub fn is_guest(&self) -> bool {
        self.role == "guest"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    None,
    Clerk,
}

/// Auth configuration, read once at startup.
#[derive(Clone)]
pub struct AuthConfig {
    pub mode: Mode,
    /// PEM public key from the Clerk dashboard (API keys > JWT public key).
    /// Verifying with it needs no network call per request.
    pub clerk_pem: Option<String>,
    /// Allowed `azp` (authorised party) origins, comma-separated in env.
    pub clerk_parties: Vec<String>,
    /// Frontend values for the Clerk JS SDK, passed to the page.
    pub clerk_publishable_key: Option<String>,
}

impl AuthConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        let mode = match std::env::var("AUTH_MODE").unwrap_or_default().trim() {
            "clerk" => Mode::Clerk,
            "" | "none" => Mode::None,
            other => anyhow::bail!("AUTH_MODE must be none or clerk, got {other}"),
        };
        let clerk_pem = std::env::var("CLERK_JWT_PUBLIC_KEY")
            .ok()
            .map(|k| k.replace("\\n", "\n"))
            .filter(|k| !k.trim().is_empty());
        if mode == Mode::Clerk && clerk_pem.is_none() {
            anyhow::bail!("AUTH_MODE=clerk needs CLERK_JWT_PUBLIC_KEY");
        }
        Ok(Self {
            mode,
            clerk_pem,
            clerk_parties: std::env::var("CLERK_AUTHORIZED_PARTIES")
                .unwrap_or_default()
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            clerk_publishable_key: std::env::var("CLERK_PUBLISHABLE_KEY")
                .ok()
                .filter(|s| !s.is_empty()),
        })
    }
}

#[derive(Clone)]
pub struct AuthState {
    pub pool: PgPool,
    pub config: AuthConfig,
}

/// SHA-256 of a token secret, hex encoded. Tokens are random, so a plain
/// hash (no salt, no KDF) is the standard and sufficient choice.
pub fn hash_token(secret: &str) -> String {
    hex::encode(Sha256::digest(secret.as_bytes()))
}

/// A new token secret: prefix plus 32 random bytes.
pub fn new_token_secret() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    format!("{TOKEN_PREFIX}{}", hex::encode(bytes))
}

fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(|s| s.trim().to_string())
}

async fn from_token(pool: &PgPool, secret: &str) -> anyhow::Result<Option<AuthCtx>> {
    let row: Option<(Uuid, Uuid)> = sqlx::query_as(
        "update api_tokens set last_used_at = now()
          where token_hash = $1 and revoked_at is null
            and (expires_at is null or expires_at > now())
          returning id, project_id",
    )
    .bind(hash_token(secret))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(_, project_id)| AuthCtx {
        user_id: None,
        project_id,
        // A token acts for its project; read-only tokens can come later.
        role: "editor".into(),
        via: Via::Token,
    }))
}

#[derive(Debug, serde::Deserialize)]
struct ClerkClaims {
    sub: String,
    #[serde(default)]
    azp: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

/// Verifies a Clerk session JWT with the instance's public key (RS256) and
/// returns the claims we use. Expiry and not-before are checked by the
/// library; `azp` against the configured origins when any are set.
fn verify_clerk(config: &AuthConfig, jwt: &str) -> anyhow::Result<ClerkClaims> {
    use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
    let pem = config
        .clerk_pem
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("clerk is not configured"))?;
    let key = DecodingKey::from_rsa_pem(pem.as_bytes())?;
    let mut v = Validation::new(Algorithm::RS256);
    v.validate_aud = false;
    v.leeway = 5;
    let claims = decode::<ClerkClaims>(jwt, &key, &v)?.claims;
    if !config.clerk_parties.is_empty() {
        let ok = claims
            .azp
            .as_deref()
            .is_some_and(|p| config.clerk_parties.iter().any(|a| a == p));
        anyhow::ensure!(ok, "token issued for another origin");
    }
    Ok(claims)
}

/// Finds or creates the user for an identity, giving a new user a first
/// project so they land somewhere usable.
pub async fn ensure_user(
    pool: &PgPool,
    external_id: &str,
    email: Option<&str>,
    name: Option<&str>,
) -> anyhow::Result<Uuid> {
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into users (external_id, email, name) values ($1, $2, $3)
         on conflict (external_id) do update
            set email = coalesce(excluded.email, users.email),
                name = coalesce(excluded.name, users.name)
         returning id",
    )
    .bind(external_id)
    .bind(email)
    .bind(name)
    .fetch_one(&mut *tx)
    .await?;
    // Invitations to this address become memberships on the first sign-in
    // with it, so an invited person lands in the project they were asked into.
    if let Some(email) = email.map(str::trim).filter(|e| !e.is_empty()) {
        sqlx::query(
            "insert into project_members (project_id, user_id, role)
             select project_id, $1, role from project_invites where lower(email) = lower($2)
             on conflict (project_id, user_id) do nothing",
        )
        .bind(id)
        .bind(email)
        .execute(&mut *tx)
        .await?;
        sqlx::query("delete from project_invites where lower(email) = lower($1)")
            .bind(email)
            .execute(&mut *tx)
            .await?;
    }
    let has: bool =
        sqlx::query_scalar("select exists(select 1 from project_members where user_id = $1)")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
    if !has {
        let p: Uuid = sqlx::query_scalar(
            "insert into projects (name, owner_id) values ('My project', $1) returning id",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("insert into project_members (project_id, user_id, role) values ($1, $2, 'owner')")
            .bind(p)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(id)
}

/// The user's role in a project, None when not a member.
pub async fn role_in(pool: &PgPool, user: Uuid, project: Uuid) -> anyhow::Result<Option<String>> {
    Ok(sqlx::query_scalar(
        "select role from project_members where user_id = $1 and project_id = $2",
    )
    .bind(user)
    .bind(project)
    .fetch_optional(pool)
    .await?)
}

/// The project a user acts in: the requested one when they belong to it,
/// otherwise their oldest membership.
async fn pick_project(
    pool: &PgPool,
    user: Uuid,
    wanted: Option<Uuid>,
) -> anyhow::Result<Option<(Uuid, String)>> {
    if let Some(p) = wanted {
        if let Some(role) = role_in(pool, user, p).await? {
            return Ok(Some((p, role)));
        }
    }
    Ok(sqlx::query_as(
        "select project_id, role from project_members where user_id = $1
          order by created_at limit 1",
    )
    .bind(user)
    .fetch_optional(pool)
    .await?)
}

/// Resolves the caller. `Ok(None)` means anonymous (only possible in Clerk
/// mode); an `Err` is an invalid credential and becomes a 401.
pub async fn resolve(state: &AuthState, headers: &HeaderMap) -> anyhow::Result<Option<AuthCtx>> {
    let wanted = headers
        .get("x-project-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .or_else(|| cookie(headers, PROJECT_COOKIE))
        .and_then(|v| Uuid::parse_str(&v).ok());

    if let Some(b) = bearer(headers) {
        if b.starts_with(TOKEN_PREFIX) {
            return match from_token(&state.pool, &b).await? {
                Some(ctx) => Ok(Some(ctx)),
                None => anyhow::bail!("invalid or revoked API token"),
            };
        }
    }

    match state.config.mode {
        Mode::None => {
            let (project_id, role) = pick_project(&state.pool, LOCAL_USER, wanted)
                .await?
                .unwrap_or((DEFAULT_PROJECT, "owner".into()));
            Ok(Some(AuthCtx {
                user_id: Some(LOCAL_USER),
                project_id,
                role,
                via: Via::Local,
            }))
        }
        Mode::Clerk => {
            let Some(jwt) = bearer(headers).or_else(|| cookie(headers, "__session")) else {
                return Ok(None);
            };
            let claims = verify_clerk(&state.config, &jwt)?;
            let user = ensure_user(
                &state.pool,
                &claims.sub,
                claims.email.as_deref(),
                claims.name.as_deref(),
            )
            .await?;
            Ok(pick_project(&state.pool, user, wanted)
                .await?
                .map(|(project_id, role)| AuthCtx {
                    user_id: Some(user),
                    project_id,
                    role,
                    via: Via::Clerk,
                }))
        }
    }
}

/// Paths reachable without signing in (Clerk mode): the sign-in page,
/// static assets and the health check.
fn is_public(path: &str) -> bool {
    path == "/"
        || path == "/sign-in"
        || path == "/sign-out"
        || path == "/welcome"
        || path == "/api/auth_info"
        || path.starts_with("/api/auth_info")
        || path == "/healthz"
        || path.starts_with("/pkg/")
        || path.starts_with("/v1/openapi")
        || path == "/favicon.ico"
        || path.ends_with(".css")
}

/// Resolves the caller for every request and stores it as an extension.
pub async fn middleware(State(state): State<AuthState>, mut req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let headers = req.headers().clone();
    match resolve(&state, &headers).await {
        Ok(Some(ctx)) => {
            req.extensions_mut().insert(ctx);
            next.run(req).await
        }
        Ok(None) if is_public(&path) => next.run(req).await,
        Ok(None) => {
            if path.starts_with("/v1/") || path.starts_with("/api/") || path.starts_with("/export/") {
                (StatusCode::UNAUTHORIZED, "sign in or send an API token").into_response()
            } else {
                // Signed-out visitors land on the product page, which
                // carries the sign-in button.
                axum::response::Redirect::to("/").into_response()
            }
        }
        Err(e) => {
            tracing::info!("auth rejected for {path}: {e}");
            (StatusCode::UNAUTHORIZED, e.to_string()).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_secrets_are_prefixed_unique_and_hash_stably() {
        let a = new_token_secret();
        let b = new_token_secret();
        assert!(a.starts_with(TOKEN_PREFIX));
        assert_ne!(a, b);
        assert_eq!(a.len(), TOKEN_PREFIX.len() + 64);
        assert_eq!(hash_token(&a), hash_token(&a));
        assert_ne!(hash_token(&a), hash_token(&b));
    }

    #[test]
    fn clerk_without_key_is_rejected_at_startup() {
        let cfg = AuthConfig {
            mode: Mode::Clerk,
            clerk_pem: None,
            clerk_parties: vec![],
            clerk_publishable_key: None,
        };
        assert!(verify_clerk(&cfg, "x.y.z").is_err());
    }
}
