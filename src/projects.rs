//! Projects and API tokens: the operations behind the project switcher and
//! the token screen, shared by the UI's server functions and the REST API.

use crate::auth::{hash_token, new_token_secret, AuthCtx, Via};
use sqlx::PgPool;
use uuid::Uuid;

pub use crate::domain::{NewToken, ProjectInfo, TokenInfo};

fn user_of(ctx: &AuthCtx) -> anyhow::Result<Uuid> {
    match (ctx.via, ctx.user_id) {
        (Via::Token, _) | (_, None) => {
            anyhow::bail!("this needs a signed-in user, not an API token")
        }
        (_, Some(u)) => Ok(u),
    }
}

fn require_owner(ctx: &AuthCtx) -> anyhow::Result<()> {
    anyhow::ensure!(ctx.role == "owner", "only the project owner can do this");
    Ok(())
}

/// Projects the caller can open. A token sees only its own project.
pub async fn list(pool: &PgPool, ctx: &AuthCtx) -> anyhow::Result<Vec<ProjectInfo>> {
    let rows: Vec<(Uuid, String, String)> = match (ctx.via, ctx.user_id) {
        (Via::Token, _) | (_, None) => {
            sqlx::query_as("select id, name, 'editor' from projects where id = $1")
                .bind(ctx.project_id)
                .fetch_all(pool)
                .await?
        }
        (_, Some(user)) => {
            sqlx::query_as(
                "select p.id, p.name, m.role from projects p
                   join project_members m on m.project_id = p.id
                  where m.user_id = $1 order by p.created_at",
            )
            .bind(user)
            .fetch_all(pool)
            .await?
        }
    };
    Ok(rows
        .into_iter()
        .map(|(id, name, role)| ProjectInfo {
            current: id == ctx.project_id,
            id: id.to_string(),
            name,
            role,
        })
        .collect())
}

pub async fn create(pool: &PgPool, ctx: &AuthCtx, name: &str) -> anyhow::Result<ProjectInfo> {
    let user = user_of(ctx)?;
    let name = name.trim();
    anyhow::ensure!(
        (1..=80).contains(&name.chars().count()),
        "a project name is 1 to 80 characters"
    );
    let mut tx = pool.begin().await?;
    let id: Uuid =
        sqlx::query_scalar("insert into projects (name, owner_id) values ($1, $2) returning id")
            .bind(name)
            .bind(user)
            .fetch_one(&mut *tx)
            .await?;
    sqlx::query("insert into project_members (project_id, user_id, role) values ($1, $2, 'owner')")
        .bind(id)
        .bind(user)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(ProjectInfo {
        id: id.to_string(),
        name: name.to_string(),
        role: "owner".into(),
        current: false,
    })
}

pub async fn rename(pool: &PgPool, ctx: &AuthCtx, name: &str) -> anyhow::Result<()> {
    require_owner(ctx)?;
    let name = name.trim();
    anyhow::ensure!(
        (1..=80).contains(&name.chars().count()),
        "a project name is 1 to 80 characters"
    );
    sqlx::query("update projects set name = $1 where id = $2")
        .bind(name)
        .bind(ctx.project_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// Whether the caller's user may open `project`; used before switching.
pub async fn can_open(pool: &PgPool, ctx: &AuthCtx, project: Uuid) -> anyhow::Result<bool> {
    let user = user_of(ctx)?;
    Ok(crate::auth::role_in(pool, user, project).await?.is_some())
}

fn token_info(r: (Uuid, String, String, chrono::DateTime<chrono::Utc>, Option<chrono::DateTime<chrono::Utc>>, bool)) -> TokenInfo {
    TokenInfo {
        id: r.0.to_string(),
        name: r.1,
        prefix: r.2,
        created_at: r.3.to_rfc3339(),
        last_used_at: r.4.map(|t| t.to_rfc3339()),
        revoked: r.5,
    }
}

pub async fn tokens(pool: &PgPool, ctx: &AuthCtx) -> anyhow::Result<Vec<TokenInfo>> {
    user_of(ctx)?;
    require_owner(ctx)?;
    let rows = sqlx::query_as(
        "select id, name, prefix, created_at, last_used_at, revoked_at is not null
           from api_tokens where project_id = $1 order by created_at desc",
    )
    .bind(ctx.project_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(token_info).collect())
}

/// Creates a token for the caller's project. Tokens cannot mint tokens:
/// a leaked one must not be able to entrench itself.
pub async fn create_token(pool: &PgPool, ctx: &AuthCtx, name: &str) -> anyhow::Result<NewToken> {
    let user = user_of(ctx)?;
    require_owner(ctx)?;
    let name = name.trim();
    anyhow::ensure!(
        (1..=80).contains(&name.chars().count()),
        "a token name is 1 to 80 characters"
    );
    let secret = new_token_secret();
    let prefix: String = secret.chars().take(12).collect();
    let row = sqlx::query_as(
        "insert into api_tokens (project_id, created_by, name, token_hash, prefix)
         values ($1, $2, $3, $4, $5)
         returning id, name, prefix, created_at, last_used_at, revoked_at is not null",
    )
    .bind(ctx.project_id)
    .bind(user)
    .bind(name)
    .bind(hash_token(&secret))
    .bind(&prefix)
    .fetch_one(pool)
    .await?;
    Ok(NewToken {
        token: token_info(row),
        secret,
    })
}

pub async fn revoke_token(pool: &PgPool, ctx: &AuthCtx, id: Uuid) -> anyhow::Result<()> {
    user_of(ctx)?;
    require_owner(ctx)?;
    let n = sqlx::query(
        "update api_tokens set revoked_at = now()
          where id = $1 and project_id = $2 and revoked_at is null",
    )
    .bind(id)
    .bind(ctx.project_id)
    .execute(pool)
    .await?
    .rows_affected();
    anyhow::ensure!(n == 1, "not found");
    Ok(())
}
