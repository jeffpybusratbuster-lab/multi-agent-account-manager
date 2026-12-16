use diehao_sync_server::{build_router, AppState, ServerConfig};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
  let bind_addr = std::env::var("BIND_ADDR")
    .ok()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty())
    .unwrap_or_else(|| "0.0.0.0:8787".to_string());
  let config = ServerConfig::from_env();
  eprintln!(
    "[diehao-sync-server] starting on {} (data_dir={}, allow_register={:?})",
    bind_addr,
    config.data_dir.display(),
    config.allow_register
  );
  let state = AppState::new(config)?;
  let app = build_router(state);
  let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
  axum::serve(listener, app).await?;
  Ok(())
}
