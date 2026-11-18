#![cfg(feature = "ssr")]

use atp::radar::*;
use futures::FutureExt;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::str::FromStr;

#[tokio::test]
async fn invalid_saved_id_is_rejected_before_database_context() {
    for id in ["", "not-a-uuid", "' OR true --"] {
        let result = get_radar_search(id.into()).await;
        assert!(
            matches!(result, Err(error) if error.to_string().contains("Invalid saved search ID"))
        );
    }
}

#[tokio::test]
#[ignore = "requires local PostgreSQL with CREATE DATABASE permission"]
async fn isolated_database_history_roundtrip_pagination_and_immutability() -> anyhow::Result<()> {
    let url = std::env::var("RADAR_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgresql:///postgres".into());
    let options = PgConnectOptions::from_str(&url)?;
    anyhow::ensure!(
        matches!(options.get_host(), "localhost" | "127.0.0.1" | "::1")
            || options.get_host().starts_with('/'),
        "local PostgreSQL only"
    );
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options.clone())
        .await?;
    let database = format!("radar_history_test_{}", uuid::Uuid::new_v4().simple());
    sqlx::query(&format!("create database {database}"))
        .execute(&admin)
        .await?;
    let result = std::panic::AssertUnwindSafe(async {
        let pool = PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options.database(&database))
            .await?;
        let result = checks(&pool).await;
        pool.close().await;
        result
    })
    .catch_unwind()
    .await;
    let cleanup = sqlx::query(&format!("drop database {database} with (force)"))
        .execute(&admin)
        .await;
    admin.close().await;
    match result {
        Ok(result) => {
            result?;
            cleanup?;
            Ok(())
        }
        Err(panic) => {
            cleanup?;
            std::panic::resume_unwind(panic)
        }
    }
}

async fn checks(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    for _ in 0..2 {
        sqlx::raw_sql(include_str!("../migrations/0022_radar_searches.sql"))
            .execute(pool)
            .await?;
    }
    assert!(load_radar_history(pool, atp::auth::DEFAULT_PROJECT, 0, 20).await?.entries.is_empty());
    let record = RadarRecord {
        prompt: "Original prompt <>&".into(),
        answer: "example.com original answer".into(),
        recorded_at: "2026-11-06T06:00:00Z".into(),
        timestamp_basis: "Snapshot time".into(),
        engine: "google_aio".into(),
        country: "pl".into(),
        language: "en".into(),
        internal_link: Some("/brief/00000000-0000-0000-0000-000000000001".into()),
        urls: vec!["https://example.com/evidence".into()],
        domains: vec!["example.com".into()],
    };
    let result = match_corpus(
        vec![record],
        3,
        normalize_host("HTTPS://WWW.Example.com/path").map_err(anyhow::Error::msg)?,
        true,
    );
    let original = serde_json::to_value(&result)?;
    let first = save_radar_search(pool, atp::auth::DEFAULT_PROJECT, result.clone(), "google_aio", "pl", "en", true).await?;
    let loaded = load_radar_search(pool, atp::auth::DEFAULT_PROJECT, &first.search.id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("missing saved result"))?;
    assert_eq!(serde_json::to_value(loaded.results)?, original);
    assert_eq!(loaded.search.domain, "example.com");
    assert_eq!(loaded.search.engine, "google_aio");
    assert_eq!(loaded.search.country, "pl");
    assert_eq!(loaded.search.language, "en");
    assert!(loaded.search.subdomains);
    assert!(!loaded.search.created_at.is_empty());
    // No corpus tables exist: opening history can only read the saved snapshot.
    assert!(load_radar_search(pool, atp::auth::DEFAULT_PROJECT, "not-a-uuid").await.is_err());
    assert!(load_radar_search(pool, atp::auth::DEFAULT_PROJECT, "' OR true --").await.is_err());
    assert!(load_radar_search(pool, atp::auth::DEFAULT_PROJECT, &uuid::Uuid::new_v4().to_string())
        .await?
        .is_none());
    assert!(
        sqlx::query("update radar_searches set domain = 'changed.example'")
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("update radar_searches set result_snapshot = '{}'::jsonb")
            .execute(pool)
            .await
            .is_err()
    );
    let second = save_radar_search(pool, atp::auth::DEFAULT_PROJECT, result.clone(), "", "", "", false).await?;
    assert_ne!(first.search.id, second.search.id);
    let newest = load_radar_history(pool, atp::auth::DEFAULT_PROJECT, 0, 1).await?;
    assert!(newest.has_more);
    assert_eq!(newest.entries[0].id, second.search.id);
    assert!(!newest.entries[0].subdomains);
    assert!(newest.entries[0].engine.is_empty());
    let older = load_radar_history(pool, atp::auth::DEFAULT_PROJECT, 1, 1).await?;
    assert!(!older.has_more);
    assert_eq!(older.entries[0].id, first.search.id);
    assert!(load_radar_history(pool, atp::auth::DEFAULT_PROJECT, 2, 1).await?.entries.is_empty());
    assert_eq!(load_radar_history(pool, atp::auth::DEFAULT_PROJECT, -10, 0).await?.entries.len(), 1);
    for _ in 0..101 {
        save_radar_search(pool, atp::auth::DEFAULT_PROJECT, result.clone(), "perplexity", "us", "en", false).await?;
    }
    let capped = load_radar_history(pool, atp::auth::DEFAULT_PROJECT, 0, i64::MAX).await?;
    assert_eq!(capped.entries.len(), 100);
    assert!(capped.has_more);
    let tail = load_radar_history(pool, atp::auth::DEFAULT_PROJECT, 100, 100).await?;
    assert_eq!(tail.entries.len(), 3);
    assert!(!tail.has_more);
    let mut ids = std::collections::HashSet::new();
    for entry in capped.entries.into_iter().chain(tail.entries) {
        assert!(ids.insert(entry.id));
    }
    assert_eq!(ids.len(), 103);
    assert_eq!(
        serde_json::to_value(
            load_radar_search(pool, atp::auth::DEFAULT_PROJECT, &first.search.id)
                .await?
                .ok_or_else(|| anyhow::anyhow!("snapshot disappeared"))?
                .results
        )?,
        original
    );
    Ok(())
}
