//! Polana backend binary — a thin wrapper over the library's `run()`.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    polana_backend::run().await
}
