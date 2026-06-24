//! Database pool setup and migrations.

use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

/// Connect to Postgres and apply any pending migrations.
///
/// Migrations are embedded at compile time from `./migrations` and applied at
/// startup; the chain remains the source of truth, Postgres is the cache (§6).
pub async fn connect_and_migrate(database_url: &str) -> anyhow::Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(database_url)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;
    tracing::info!("database connected and migrations applied");

    Ok(pool)
}
