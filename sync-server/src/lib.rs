use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use hmac::Hmac;
use pbkdf2::pbkdf2;
use rand::rngs::OsRng;
use rand::RngCore;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path as StdPath, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;
use tower_http::cors::{Any, CorsLayer};
use uuid::Uuid;

const PASSWORD_PBKDF2_ITERS: u32 = 200_000;
const MAX_EVENTS_BATCH: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RegisterMode {
  FirstOnly,
  True,
  False,
}

impl RegisterMode {
  pub fn parse(raw: &str) -> Self {
    match raw.trim().to_ascii_lowercase().as_str() {
      "true" | "1" | "yes" | "open" => Self::True,
      "false" | "0" | "no" | "closed" => Self::False,
      _ => Self::FirstOnly,
    }
  }
}

#[derive(Debug, Clone)]
pub struct ServerConfig {
  pub data_dir: PathBuf,
  pub allow_register: RegisterMode,
  pub invite_code: Option<String>,
  pub max_snapshot_bytes: usize,
  pub max_blob_bytes: usize,
}

impl ServerConfig {
  pub fn from_env() -> Self {
    let data_dir = std::env::var("DATA_DIR")
      .ok()
      .map(|s| s.trim().to_string())
      .filter(|s| !s.is_empty())
      .map(PathBuf::from)
      .unwrap_or_else(|| PathBuf::from("./data"));
    let allow_register = std::env::var("ALLOW_REGISTER")
      .ok()
      .as_deref()
      .map(RegisterMode::parse)
      .unwrap_or(RegisterMode::FirstOnly);
    let invite_code = std::env::var("INVITE_CODE")
      .ok()
      .map(|s| s.trim().to_string())
      .filter(|s| !s.is_empty());
    let max_snapshot_bytes = std::env::var("MAX_SNAPSHOT_BYTES")
      .ok()
      .and_then(|s| s.trim().parse::<usize>().ok())
      .filter(|&n| n >= 64 * 1024)
      .unwrap_or(16 * 1024 * 1024);
    let max_blob_bytes = std::env::var("MAX_BLOB_BYTES")
      .ok()
      .and_then(|s| s.trim().parse::<usize>().ok())
      .filter(|&n| n >= 64 * 1024)
      .unwrap_or(20 * 1024 * 1024);
    Self {
      data_dir,
      allow_register,
      invite_code,
      max_snapshot_bytes,
      max_blob_bytes,
    }
  }
}

#[derive(Clone)]
enum WsOutbound {
  Text(String),
  Close,
}

#[derive(Clone)]
struct WsClientHandle {
  conn_id: u64,
  device_id: String,
  tx: mpsc::UnboundedSender<WsOutbound>,
}

pub struct AppState {
  db: Mutex<Connection>,
  blobs_dir: PathBuf,
  config: ServerConfig,
  ws_clients: Mutex<HashMap<String, Vec<WsClientHandle>>>,
  next_conn_id: AtomicU64,
}

impl AppState {
  pub fn new(config: ServerConfig) -> Result<Arc<Self>, String> {
    std::fs::create_dir_all(&config.data_dir)
      .map_err(|e| format!("failed to create data dir: {e}"))?;
    let blobs_dir = config.data_dir.join("blobs");
    std::fs::create_dir_all(&blobs_dir)
      .map_err(|e| format!("failed to create blobs dir: {e}"))?;
    let db_path = config.data_dir.join("sync.db");
    let conn =
      Connection::open(&db_path).map_err(|e| format!("failed to open sqlite db: {e}"))?;
    conn
      .busy_timeout(Duration::from_millis(5000))
      .map_err(|e| format!("failed to set busy_timeout: {e}"))?;
    conn
      .execute_batch(
        r#"
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;
        PRAGMA foreign_keys = ON;

        CREATE TABLE IF NOT EXISTS users (
          id TEXT PRIMARY KEY,
          username TEXT UNIQUE NOT NULL,
          password_hash TEXT NOT NULL,
          created_at_ms INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS devices (
          id TEXT PRIMARY KEY,
          user_id TEXT NOT NULL,
          name TEXT NOT NULL,
          platform TEXT NOT NULL,
          token_hash TEXT UNIQUE NOT NULL,
          created_at_ms INTEGER NOT NULL,
          last_seen_ms INTEGER NOT NULL,
          FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE
        );

        CREATE INDEX IF NOT EXISTS idx_devices_user ON devices(user_id);

        CREATE TABLE IF NOT EXISTS snapshots (
          user_id TEXT PRIMARY KEY,
          revision INTEGER NOT NULL,
          payload TEXT NOT NULL,
          updated_at_ms INTEGER NOT NULL,
          FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS events (
          seq INTEGER PRIMARY KEY AUTOINCREMENT,
          user_id TEXT NOT NULL,
          event_id TEXT NOT NULL,
          device_id TEXT NOT NULL,
          kind TEXT NOT NULL,
          entity_id TEXT NOT NULL,
          ciphertext TEXT NOT NULL,
          created_at_ms INTEGER NOT NULL,
          UNIQUE(user_id, event_id),
          FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE
        );

        CREATE INDEX IF NOT EXISTS idx_events_user_seq ON events(user_id, seq);

        CREATE TABLE IF NOT EXISTS blobs (
          user_id TEXT NOT NULL,
          sha256 TEXT NOT NULL,
          size_bytes INTEGER NOT NULL,
          created_at_ms INTEGER NOT NULL,
          PRIMARY KEY(user_id, sha256),
          FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE
        );
        "#,
      )
      .map_err(|e| format!("failed to initialize sqlite schema: {e}"))?;

    Ok(Arc::new(Self {
      db: Mutex::new(conn),
      blobs_dir,
      config,
      ws_clients: Mutex::new(HashMap::new()),
      next_conn_id: AtomicU64::new(1),
    }))
  }

  fn broadcast_user(&self, user_id: &str, exclude_device_id: Option<&str>, text: &str) {
    let targets: Vec<mpsc::UnboundedSender<WsOutbound>> = {
      let guard = match self.ws_clients.lock() {
        Ok(g) => g,
        Err(_) => return,
      };
      guard
        .get(user_id)
        .map(|list| {
          list
            .iter()
            .filter(|c| exclude_device_id != Some(c.device_id.as_str()))
            .map(|c| c.tx.clone())
            .collect()
        })
        .unwrap_or_default()
    };
    for tx in targets {
      let _ = tx.send(WsOutbound::Text(text.to_string()));
    }
  }

  fn disconnect_device(&self, user_id: &str, device_id: &str) {
    let targets: Vec<mpsc::UnboundedSender<WsOutbound>> = {
      let guard = match self.ws_clients.lock() {
        Ok(g) => g,
        Err(_) => return,
      };
      guard
        .get(user_id)
        .map(|list| {
          list
            .iter()
            .filter(|c| c.device_id == device_id)
            .map(|c| c.tx.clone())
            .collect()
        })
        .unwrap_or_default()
    };
    for tx in targets {
      let _ = tx.send(WsOutbound::Close);
    }
  }
}

pub fn build_router(state: Arc<AppState>) -> Router {
  let max_body = state.config.max_blob_bytes.max(state.config.max_snapshot_bytes) + 1024 * 1024;
  let cors = CorsLayer::new()
    .allow_origin(Any)
    .allow_methods(Any)
    .allow_headers(Any);

  Router::new()
    .route("/health", get(health_handler))
    .route("/v1/auth/register", post(register_handler))
    .route("/v1/auth/login", post(login_handler))
    .route("/v1/auth/devices", get(list_devices_handler))
    .route("/v1/auth/devices/:device_id", delete(revoke_device_handler))
    .route("/v1/auth/logout", post(logout_handler))
    .route("/v1/snapshot", get(get_snapshot_handler).put(put_snapshot_handler))
    .route("/v1/events", get(get_events_handler).post(post_events_handler))
    .route("/v1/ws", get(ws_handler))
    .route(
      "/v1/blobs/:sha256",
      get(get_blob_handler).put(put_blob_handler).head(head_blob_handler),
    )
    .layer(DefaultBodyLimit::max(max_body))
    .layer(cors)
    .with_state(state)
}

fn now_ms() -> u64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|d| d.as_millis() as u64)
    .unwrap_or(0)
}

fn json_error(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
  (
    status,
    Json(json!({
      "error": code,
      "message": message.into(),
    })),
  )
    .into_response()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
  if a.len() != b.len() {
    return false;
  }
  let mut diff = 0u8;
  for (x, y) in a.iter().zip(b.iter()) {
    diff |= x ^ y;
  }
  diff == 0
}

fn sha256_hex(bytes: &[u8]) -> String {
  let digest = Sha256::digest(bytes);
  let mut hex = String::with_capacity(64);
  for b in digest {
    use std::fmt::Write as _;
    let _ = write!(&mut hex, "{b:02x}");
  }
  hex
}

fn hash_password(password: &str) -> String {
  let mut salt = [0u8; 16];
  OsRng.fill_bytes(&mut salt);
  let mut out = [0u8; 32];
  let _ = pbkdf2::<Hmac<Sha256>>(password.as_bytes(), &salt, PASSWORD_PBKDF2_ITERS, &mut out);
  format!("v1${}${}", URL_SAFE_NO_PAD.encode(salt), URL_SAFE_NO_PAD.encode(out))
}

fn verify_password(password: &str, encoded: &str) -> bool {
  let parts: Vec<&str> = encoded.split('$').collect();
  if parts.len() != 3 || parts[0] != "v1" {
    return false;
  }
  let Ok(salt) = URL_SAFE_NO_PAD.decode(parts[1]) else {
    return false;
  };
  let Ok(expected) = URL_SAFE_NO_PAD.decode(parts[2]) else {
    return false;
  };
  if expected.len() != 32 {
    return false;
  }
  let mut actual = [0u8; 32];
  let _ = pbkdf2::<Hmac<Sha256>>(password.as_bytes(), &salt, PASSWORD_PBKDF2_ITERS, &mut actual);
  constant_time_eq(&actual, &expected)
}

fn generate_access_token() -> String {
  let mut raw = [0u8; 32];
  OsRng.fill_bytes(&mut raw);
  URL_SAFE_NO_PAD.encode(raw)
}

fn normalize_username(raw: &str) -> Result<String, Response> {
  let clean = raw.trim().to_ascii_lowercase();
  if clean.len() < 3 || clean.len() > 64 {
    return Err(json_error(
      StatusCode::BAD_REQUEST,
      "invalid_username",
      "用户名需为 3~64 个字符",
    ));
  }
  if !clean
    .bytes()
    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'@'))
  {
    return Err(json_error(
      StatusCode::BAD_REQUEST,
      "invalid_username",
      "用户名仅支持字母、数字及 . _ - @",
    ));
  }
  Ok(clean)
}

fn validate_password(raw: &str) -> Result<&str, Response> {
  if raw.chars().count() < 6 || raw.len() > 256 {
    return Err(json_error(
      StatusCode::BAD_REQUEST,
      "invalid_password",
      "密码长度需在 6~256 个字符之间",
    ));
  }
  Ok(raw)
}

fn extract_bearer_token(headers: &HeaderMap, query_token: Option<&str>) -> Option<String> {
  if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
    let trimmed = auth.trim();
    if let Some(rest) = trimmed.strip_prefix("Bearer ").or_else(|| trimmed.strip_prefix("bearer ")) {
      let tok = rest.trim();
      if !tok.is_empty() {
        return Some(tok.to_string());
      }
    }
  }
  query_token
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .map(ToString::to_string)
}

struct AuthedDevice {
  user_id: String,
  username: String,
  device_id: String,
}

fn authenticate_request(state: &AppState, headers: &HeaderMap, query_token: Option<&str>) -> Result<AuthedDevice, Response> {
  let Some(token) = extract_bearer_token(headers, query_token) else {
    return Err(json_error(
      StatusCode::UNAUTHORIZED,
      "missing_token",
      "缺少访问令牌",
    ));
  };
  let token_hash = sha256_hex(token.as_bytes());
  let conn = state.db.lock().map_err(|_| {
    json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_lock", "服务内部繁忙")
  })?;
  let row: Option<(String, String, String)> = conn
    .query_row(
      r#"
      SELECT d.id, d.user_id, u.username
      FROM devices d
      JOIN users u ON u.id = d.user_id
      WHERE d.token_hash = ?1
      "#,
      params![token_hash],
      |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()
    .map_err(|_| json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_error", "数据库读取失败"))?;
  let Some((device_id, user_id, username)) = row else {
    return Err(json_error(
      StatusCode::UNAUTHORIZED,
      "invalid_token",
      "登录令牌已失效或设备已被下线",
    ));
  };
  let _ = conn.execute(
    "UPDATE devices SET last_seen_ms = ?1 WHERE id = ?2",
    params![now_ms() as i64, device_id],
  );
  Ok(AuthedDevice {
    user_id,
    username,
    device_id,
  })
}

fn normalize_requested_device_id(raw: Option<&str>) -> Option<String> {
  let clean = raw.map(str::trim).unwrap_or("");
  if (8..=64).contains(&clean.len())
    && clean
      .bytes()
      .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
  {
    Some(clean.to_string())
  } else {
    None
  }
}

fn active_device_ids_for_user(state: &AppState, user_id: &str) -> HashSet<String> {
  state
    .ws_clients
    .lock()
    .ok()
    .and_then(|clients| {
      clients
        .get(user_id)
        .map(|list| list.iter().map(|c| c.device_id.clone()).collect())
    })
    .unwrap_or_default()
}

fn upsert_device_session(
  conn: &Connection,
  active_device_ids: &HashSet<String>,
  user_id: &str,
  device_name: Option<&str>,
  platform: Option<&str>,
  requested_device_id: Option<&str>,
) -> Result<(String, String), rusqlite::Error> {
  let token = generate_access_token();
  let token_hash = sha256_hex(token.as_bytes());
  let clean_name = device_name
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .unwrap_or("Diehao Client")
    .chars()
    .take(80)
    .collect::<String>();
  let clean_platform = platform
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .unwrap_or("unknown")
    .chars()
    .take(32)
    .collect::<String>();
  let ts = now_ms() as i64;
  let req_id = normalize_requested_device_id(requested_device_id);

  if let Some(ref existing_id) = req_id {
    let updated = conn.execute(
      "UPDATE devices SET name = ?1, platform = ?2, token_hash = ?3, last_seen_ms = ?4 WHERE id = ?5 AND user_id = ?6",
      params![clean_name, clean_platform, token_hash, ts, existing_id, user_id],
    )?;
    if updated > 0 {
      return Ok((existing_id.clone(), token));
    }
  }

  let stale_cutoff = ts - 7 * 86_400_000;
  let same_kind_ids: Vec<String> = {
    let mut stmt = conn.prepare(
      "SELECT id FROM devices WHERE user_id = ?1 AND name = ?2 AND platform = ?3 AND last_seen_ms < ?4",
    )?;
    let rows = stmt.query_map(
      params![user_id, clean_name, clean_platform, stale_cutoff],
      |r| r.get(0),
    )?;
    rows.flatten().collect()
  };
  for stale_id in same_kind_ids {
    if !active_device_ids.contains(&stale_id) {
      let _ = conn.execute(
        "DELETE FROM devices WHERE id = ?1 AND user_id = ?2",
        params![stale_id, user_id],
      );
    }
  }

  let device_id = match req_id {
    Some(id) => {
      let occupied: Option<String> = conn
        .query_row("SELECT id FROM devices WHERE id = ?1", params![id], |r| r.get(0))
        .optional()?;
      if occupied.is_none() {
        id
      } else {
        Uuid::new_v4().to_string()
      }
    }
    None => Uuid::new_v4().to_string(),
  };

  conn.execute(
    "INSERT INTO devices (id, user_id, name, platform, token_hash, created_at_ms, last_seen_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    params![device_id, user_id, clean_name, clean_platform, token_hash, ts, ts],
  )?;
  Ok((device_id, token))
}

async fn health_handler(State(state): State<Arc<AppState>>) -> Response {
  let has_users = state
    .db
    .lock()
    .ok()
    .and_then(|c| c.query_row("SELECT EXISTS(SELECT 1 FROM users LIMIT 1)", [], |r| r.get::<_, i64>(0)).ok())
    .map(|v| v != 0)
    .unwrap_or(false);
  let registration_open = match state.config.allow_register {
    RegisterMode::True => true,
    RegisterMode::False => false,
    RegisterMode::FirstOnly => !has_users,
  };
  Json(json!({
    "ok": true,
    "version": env!("CARGO_PKG_VERSION"),
    "allowRegister": state.config.allow_register,
    "registrationOpen": registration_open,
    "hasUsers": has_users,
    "requiresInviteCode": state.config.invite_code.is_some(),
  }))
  .into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegisterReq {
  username: String,
  password: String,
  device_id: Option<String>,
  device_name: Option<String>,
  platform: Option<String>,
  invite_code: Option<String>,
}

async fn register_handler(
  State(state): State<Arc<AppState>>,
  Json(req): Json<RegisterReq>,
) -> Response {
  let username = match normalize_username(&req.username) {
    Ok(u) => u,
    Err(resp) => return resp,
  };
  let password = match validate_password(&req.password) {
    Ok(p) => p.to_string(),
    Err(resp) => return resp,
  };
  if let Some(expected_invite) = &state.config.invite_code {
    let provided = req.invite_code.as_deref().unwrap_or("").trim();
    if !constant_time_eq(provided.as_bytes(), expected_invite.as_bytes()) {
      return json_error(StatusCode::FORBIDDEN, "invalid_invite_code", "注册邀请码无效");
    }
  }

  let pwd_hash = hash_password(&password);
  let mut conn = match state.db.lock() {
    Ok(c) => c,
    Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_lock", "服务繁忙"),
  };
  let tx = match conn.transaction() {
    Ok(t) => t,
    Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_tx", "事务开启失败"),
  };
  let user_count: i64 = tx
    .query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))
    .unwrap_or(0);
  match state.config.allow_register {
    RegisterMode::False => {
      return json_error(StatusCode::FORBIDDEN, "register_disabled", "服务端已关闭注册");
    }
    RegisterMode::FirstOnly if user_count > 0 => {
      return json_error(
        StatusCode::FORBIDDEN,
        "register_locked",
        "已存在管理员账号，服务端已自动关闭公开注册",
      );
    }
    _ => {}
  }

  let exists: i64 = tx
    .query_row(
      "SELECT COUNT(*) FROM users WHERE username = ?1",
      params![username],
      |r| r.get(0),
    )
    .unwrap_or(0);
  if exists > 0 {
    return json_error(StatusCode::CONFLICT, "username_taken", "用户名已存在");
  }

  let user_id = Uuid::new_v4().to_string();
  let ts = now_ms() as i64;
  if tx
    .execute(
      "INSERT INTO users (id, username, password_hash, created_at_ms) VALUES (?1, ?2, ?3, ?4)",
      params![user_id, username, pwd_hash, ts],
    )
    .is_err()
  {
    return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_insert", "创建用户失败");
  }
  let empty_active = HashSet::new();
  let Ok((device_id, token)) = upsert_device_session(
    &tx,
    &empty_active,
    &user_id,
    req.device_name.as_deref(),
    req.platform.as_deref(),
    req.device_id.as_deref(),
  ) else {
    return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_device", "签发设备令牌失败");
  };
  if tx.commit().is_err() {
    return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_commit", "提交失败");
  }

  Json(json!({
    "userId": user_id,
    "username": username,
    "deviceId": device_id,
    "accessToken": token,
  }))
  .into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginReq {
  username: String,
  password: String,
  device_id: Option<String>,
  device_name: Option<String>,
  platform: Option<String>,
}

async fn login_handler(
  State(state): State<Arc<AppState>>,
  Json(req): Json<LoginReq>,
) -> Response {
  let username = match normalize_username(&req.username) {
    Ok(u) => u,
    Err(resp) => return resp,
  };
  let conn = match state.db.lock() {
    Ok(c) => c,
    Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_lock", "服务繁忙"),
  };
  let row: Option<(String, String)> = conn
    .query_row(
      "SELECT id, password_hash FROM users WHERE username = ?1",
      params![username],
      |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .ok()
    .flatten();
  let Some((user_id, pwd_hash)) = row else {
    return json_error(StatusCode::UNAUTHORIZED, "invalid_credentials", "用户名或密码错误");
  };
  if !verify_password(&req.password, &pwd_hash) {
    return json_error(StatusCode::UNAUTHORIZED, "invalid_credentials", "用户名或密码错误");
  }
  let active_ids = active_device_ids_for_user(&state, &user_id);
  let Ok((device_id, token)) = upsert_device_session(
    &conn,
    &active_ids,
    &user_id,
    req.device_name.as_deref(),
    req.platform.as_deref(),
    req.device_id.as_deref(),
  ) else {
    return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_device", "签发设备令牌失败");
  };
  Json(json!({
    "userId": user_id,
    "username": username,
    "deviceId": device_id,
    "accessToken": token,
  }))
  .into_response()
}

async fn list_devices_handler(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
  let authed = match authenticate_request(&state, &headers, None) {
    Ok(a) => a,
    Err(resp) => return resp,
  };
  let conn = match state.db.lock() {
    Ok(c) => c,
    Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_lock", "服务繁忙"),
  };
  let mut stmt = match conn.prepare(
    "SELECT id, name, platform, created_at_ms, last_seen_ms FROM devices WHERE user_id = ?1 ORDER BY last_seen_ms DESC",
  ) {
    Ok(s) => s,
    Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_query", "查询失败"),
  };
  let rows = stmt.query_map(params![authed.user_id], |r| {
    let id: String = r.get(0)?;
    let name: String = r.get(1)?;
    let platform: String = r.get(2)?;
    let created_at_ms: i64 = r.get(3)?;
    let last_seen_ms: i64 = r.get(4)?;
    Ok(json!({
      "deviceId": id,
      "deviceName": name,
      "platform": platform,
      "createdAtMs": created_at_ms,
      "lastSeenMs": last_seen_ms,
      "current": id == authed.device_id,
    }))
  });
  let Ok(mapped) = rows else {
    return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_query", "查询设备失败");
  };
  let devices: Vec<Value> = mapped.flatten().collect();
  Json(json!({
    "username": authed.username,
    "devices": devices,
  }))
  .into_response()
}

async fn revoke_device_handler(
  State(state): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(device_id): Path<String>,
) -> Response {
  let authed = match authenticate_request(&state, &headers, None) {
    Ok(a) => a,
    Err(resp) => return resp,
  };
  let clean_target = device_id.trim().to_string();
  let changed = {
    let conn = match state.db.lock() {
      Ok(c) => c,
      Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_lock", "服务繁忙"),
    };
    conn
      .execute(
        "DELETE FROM devices WHERE id = ?1 AND user_id = ?2",
        params![clean_target, authed.user_id],
      )
      .unwrap_or(0)
  };
  if changed == 0 {
    return json_error(StatusCode::NOT_FOUND, "device_not_found", "未找到目标设备");
  }
  state.disconnect_device(&authed.user_id, &clean_target);
  Json(json!({ "ok": true, "revokedDeviceId": clean_target })).into_response()
}

async fn logout_handler(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
  let authed = match authenticate_request(&state, &headers, None) {
    Ok(a) => a,
    Err(resp) => return resp,
  };
  if let Ok(conn) = state.db.lock() {
    let _ = conn.execute(
      "DELETE FROM devices WHERE id = ?1 AND user_id = ?2",
      params![authed.device_id, authed.user_id],
    );
  }
  state.disconnect_device(&authed.user_id, &authed.device_id);
  Json(json!({ "ok": true })).into_response()
}

async fn get_snapshot_handler(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
  let authed = match authenticate_request(&state, &headers, None) {
    Ok(a) => a,
    Err(resp) => return resp,
  };
  let conn = match state.db.lock() {
    Ok(c) => c,
    Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_lock", "服务繁忙"),
  };
  let row: Option<(i64, String, i64)> = conn
    .query_row(
      "SELECT revision, payload, updated_at_ms FROM snapshots WHERE user_id = ?1",
      params![authed.user_id],
      |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()
    .ok()
    .flatten();
  match row {
    Some((revision, payload, updated_at_ms)) => Json(json!({
      "exists": true,
      "revision": revision,
      "updatedAtMs": updated_at_ms,
      "sizeBytes": payload.len(),
      "payload": payload,
    }))
    .into_response(),
    None => Json(json!({
      "exists": false,
      "revision": 0,
      "updatedAtMs": 0,
      "sizeBytes": 0,
      "payload": "",
    }))
    .into_response(),
  }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PutSnapshotReq {
  payload: String,
  expected_revision: Option<i64>,
}

async fn put_snapshot_handler(
  State(state): State<Arc<AppState>>,
  headers: HeaderMap,
  Json(req): Json<PutSnapshotReq>,
) -> Response {
  let authed = match authenticate_request(&state, &headers, None) {
    Ok(a) => a,
    Err(resp) => return resp,
  };
  let clean_payload = req.payload.trim().to_string();
  if clean_payload.is_empty() {
    return json_error(StatusCode::BAD_REQUEST, "empty_payload", "快照密文不能为空");
  }
  if clean_payload.len() > state.config.max_snapshot_bytes {
    return json_error(
      StatusCode::PAYLOAD_TOO_LARGE,
      "payload_too_large",
      "快照体积超出服务端限制",
    );
  }

  let (new_revision, updated_at_ms) = {
    let mut conn = match state.db.lock() {
      Ok(c) => c,
      Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_lock", "服务繁忙"),
    };
    let tx = match conn.transaction() {
      Ok(t) => t,
      Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_tx", "事务开启失败"),
    };
    let current_rev: i64 = tx
      .query_row(
        "SELECT revision FROM snapshots WHERE user_id = ?1",
        params![authed.user_id],
        |r| r.get(0),
      )
      .optional()
      .ok()
      .flatten()
      .unwrap_or(0);
    if let Some(exp) = req.expected_revision {
      if exp != current_rev {
        return (
          StatusCode::CONFLICT,
          Json(json!({
            "error": "revision_conflict",
            "message": "云端快照已被其他设备更新，请先拉取合并后重试",
            "currentRevision": current_rev,
          })),
        )
          .into_response();
      }
    }
    let next_rev = current_rev + 1;
    let ts = now_ms() as i64;
    if tx
      .execute(
        r#"
        INSERT INTO snapshots (user_id, revision, payload, updated_at_ms)
        VALUES (?1, ?2, ?3, ?4)
        ON CONFLICT(user_id) DO UPDATE SET
          revision = excluded.revision,
          payload = excluded.payload,
          updated_at_ms = excluded.updated_at_ms
        "#,
        params![authed.user_id, next_rev, clean_payload, ts],
      )
      .is_err()
    {
      return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_write", "写入快照失败");
    }
    if tx.commit().is_err() {
      return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_commit", "提交失败");
    }
    (next_rev, ts)
  };

  let notify = json!({
    "type": "snapshot_updated",
    "revision": new_revision,
    "updatedAtMs": updated_at_ms,
    "sourceDeviceId": authed.device_id,
  })
  .to_string();
  state.broadcast_user(&authed.user_id, Some(&authed.device_id), &notify);

  Json(json!({
    "ok": true,
    "revision": new_revision,
    "updatedAtMs": updated_at_ms,
    "sizeBytes": clean_payload.len(),
  }))
  .into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PostEventsReq {
  events: Vec<IncomingEventItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IncomingEventItem {
  event_id: String,
  kind: String,
  entity_id: String,
  ciphertext: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredEventDto {
  seq: i64,
  event_id: String,
  device_id: String,
  kind: String,
  entity_id: String,
  ciphertext: String,
  created_at_ms: i64,
}

async fn post_events_handler(
  State(state): State<Arc<AppState>>,
  headers: HeaderMap,
  Json(req): Json<PostEventsReq>,
) -> Response {
  let authed = match authenticate_request(&state, &headers, None) {
    Ok(a) => a,
    Err(resp) => return resp,
  };
  if req.events.is_empty() {
    return json_error(StatusCode::BAD_REQUEST, "empty_events", "事件列表不能为空");
  }
  if req.events.len() > MAX_EVENTS_BATCH {
    return json_error(
      StatusCode::BAD_REQUEST,
      "too_many_events",
      "单次最多提交 200 条增量事件",
    );
  }
  for ev in &req.events {
    if ev.kind.trim().to_ascii_lowercase().starts_with("remote_") {
      return json_error(
        StatusCode::FORBIDDEN,
        "remote_control_unsupported",
        "自建同步服务仅支持同步账号、Cookie、代理池与聊天记录，不支持远程指令控制电脑",
      );
    }
    if ev.event_id.trim().is_empty()
      || ev.event_id.len() > 128
      || ev.kind.trim().is_empty()
      || ev.kind.len() > 64
      || ev.entity_id.trim().is_empty()
      || ev.entity_id.len() > 192
      || ev.ciphertext.trim().is_empty()
      || ev.ciphertext.len() > 2 * 1024 * 1024
    {
      return json_error(StatusCode::BAD_REQUEST, "invalid_event", "事件字段无效或超出大小限制");
    }
  }

  let (inserted_events, latest_seq) = {
    let mut conn = match state.db.lock() {
      Ok(c) => c,
      Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_lock", "服务繁忙"),
    };
    let tx = match conn.transaction() {
      Ok(t) => t,
      Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_tx", "事务开启失败"),
    };
    let ts = now_ms() as i64;
    let mut inserted = Vec::new();
    for ev in &req.events {
      let clean_id = ev.event_id.trim();
      let clean_kind = ev.kind.trim();
      let clean_entity = ev.entity_id.trim();
      let clean_ct = ev.ciphertext.trim();
      let changes = tx
        .execute(
          "INSERT OR IGNORE INTO events (user_id, event_id, device_id, kind, entity_id, ciphertext, created_at_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
          params![authed.user_id, clean_id, authed.device_id, clean_kind, clean_entity, clean_ct, ts],
        )
        .unwrap_or(0);
      if changes > 0 {
        let seq = tx.last_insert_rowid();
        inserted.push(StoredEventDto {
          seq,
          event_id: clean_id.to_string(),
          device_id: authed.device_id.clone(),
          kind: clean_kind.to_string(),
          entity_id: clean_entity.to_string(),
          ciphertext: clean_ct.to_string(),
          created_at_ms: ts,
        });
      }
    }
    let latest_seq: i64 = tx
      .query_row(
        "SELECT COALESCE(MAX(seq), 0) FROM events WHERE user_id = ?1",
        params![authed.user_id],
        |r| r.get(0),
      )
      .unwrap_or(0);
    if tx.commit().is_err() {
      return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_commit", "提交事件失败");
    }
    (inserted, latest_seq)
  };

  let accepted = inserted_events.len();
  if !inserted_events.is_empty() {
    let push_msg = json!({
      "type": "events",
      "latestSeq": latest_seq,
      "sourceDeviceId": authed.device_id,
      "events": inserted_events,
    })
    .to_string();
    state.broadcast_user(&authed.user_id, Some(&authed.device_id), &push_msg);
  }

  Json(json!({
    "accepted": accepted,
    "latestSeq": latest_seq,
  }))
  .into_response()
}

#[derive(Deserialize)]
struct EventsQuery {
  since: Option<i64>,
  limit: Option<usize>,
}

async fn get_events_handler(
  State(state): State<Arc<AppState>>,
  headers: HeaderMap,
  Query(query): Query<EventsQuery>,
) -> Response {
  let authed = match authenticate_request(&state, &headers, None) {
    Ok(a) => a,
    Err(resp) => return resp,
  };
  let since = query.since.unwrap_or(0).max(0);
  let limit = query.limit.unwrap_or(100).clamp(1, 200);
  let conn = match state.db.lock() {
    Ok(c) => c,
    Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_lock", "服务繁忙"),
  };
  let latest_seq: i64 = conn
    .query_row(
      "SELECT COALESCE(MAX(seq), 0) FROM events WHERE user_id = ?1",
      params![authed.user_id],
      |r| r.get(0),
    )
    .unwrap_or(0);
  let mut stmt = match conn.prepare(
    "SELECT seq, event_id, device_id, kind, entity_id, ciphertext, created_at_ms FROM events WHERE user_id = ?1 AND seq > ?2 AND LOWER(TRIM(kind)) NOT LIKE 'remote_%' ORDER BY seq ASC LIMIT ?3",
  ) {
    Ok(s) => s,
    Err(_) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_query", "查询失败"),
  };
  let rows = stmt.query_map(
    params![authed.user_id, since, (limit + 1) as i64],
    |r| {
      Ok(StoredEventDto {
        seq: r.get(0)?,
        event_id: r.get(1)?,
        device_id: r.get(2)?,
        kind: r.get(3)?,
        entity_id: r.get(4)?,
        ciphertext: r.get(5)?,
        created_at_ms: r.get(6)?,
      })
    },
  );
  let Ok(mapped) = rows else {
    return json_error(StatusCode::INTERNAL_SERVER_ERROR, "db_query", "读取事件失败");
  };
  let mut events: Vec<StoredEventDto> = mapped.flatten().collect();
  let has_more = events.len() > limit;
  if has_more {
    events.truncate(limit);
  }
  Json(json!({
    "latestSeq": latest_seq,
    "hasMore": has_more,
    "events": events,
  }))
  .into_response()
}

#[derive(Deserialize)]
struct WsQuery {
  token: Option<String>,
}

async fn ws_handler(
  State(state): State<Arc<AppState>>,
  headers: HeaderMap,
  Query(query): Query<WsQuery>,
  ws: WebSocketUpgrade,
) -> Response {
  let authed = match authenticate_request(&state, &headers, query.token.as_deref()) {
    Ok(a) => a,
    Err(resp) => return resp,
  };
  ws.on_upgrade(move |socket| handle_ws_socket(state, authed, socket))
}

async fn handle_ws_socket(state: Arc<AppState>, authed: AuthedDevice, socket: WebSocket) {
  let conn_id = state.next_conn_id.fetch_add(1, Ordering::SeqCst);
  let (tx, mut rx) = mpsc::unbounded_channel::<WsOutbound>();

  if let Ok(mut clients) = state.ws_clients.lock() {
    clients.entry(authed.user_id.clone()).or_default().push(WsClientHandle {
      conn_id,
      device_id: authed.device_id.clone(),
      tx: tx.clone(),
    });
  }

  let (latest_seq, snapshot_revision) = state
    .db
    .lock()
    .ok()
    .map(|conn| {
      let seq: i64 = conn
        .query_row(
          "SELECT COALESCE(MAX(seq), 0) FROM events WHERE user_id = ?1",
          params![authed.user_id],
          |r| r.get(0),
        )
        .unwrap_or(0);
      let rev: i64 = conn
        .query_row(
          "SELECT revision FROM snapshots WHERE user_id = ?1",
          params![authed.user_id],
          |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or(0);
      (seq, rev)
    })
    .unwrap_or((0, 0));

  let welcome = json!({
    "type": "welcome",
    "deviceId": authed.device_id,
    "latestSeq": latest_seq,
    "snapshotRevision": snapshot_revision,
  })
  .to_string();
  let _ = tx.send(WsOutbound::Text(welcome));

  let (mut ws_tx, mut ws_rx) = socket.split();
  let write_task = tokio::spawn(async move {
    while let Some(item) = rx.recv().await {
      match item {
        WsOutbound::Text(txt) => {
          if ws_tx.send(Message::Text(txt)).await.is_err() {
            break;
          }
        }
        WsOutbound::Close => {
          let _ = ws_tx.send(Message::Close(None)).await;
          break;
        }
      }
    }
  });

  while let Some(Ok(msg)) = ws_rx.next().await {
    match msg {
      Message::Text(txt) => {
        if let Ok(val) = serde_json::from_str::<Value>(&txt) {
          if val.get("type").and_then(|v| v.as_str()) == Some("ping") {
            let pong = json!({ "type": "pong", "ts": now_ms() }).to_string();
            let _ = tx.send(WsOutbound::Text(pong));
          }
        }
      }
      Message::Ping(data) => {
        let _ = data;
      }
      Message::Close(_) => break,
      _ => {}
    }
  }

  write_task.abort();
  if let Ok(mut clients) = state.ws_clients.lock() {
    if let Some(list) = clients.get_mut(&authed.user_id) {
      list.retain(|c| c.conn_id != conn_id);
      if list.is_empty() {
        clients.remove(&authed.user_id);
      }
    }
  }
}

fn validate_blob_sha256(raw: &str) -> Result<String, Response> {
  let clean = raw.trim().to_ascii_lowercase();
  if clean.len() != 64 || !clean.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
    return Err(json_error(
      StatusCode::BAD_REQUEST,
      "invalid_sha256",
      "Blob 标识必须为 64 位小写十六进制 SHA-256",
    ));
  }
  Ok(clean)
}

fn blob_path_for(blobs_dir: &StdPath, user_id: &str, sha256: &str) -> PathBuf {
  let safe_user = user_id
    .chars()
    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    .collect::<String>();
  blobs_dir.join(safe_user).join(sha256)
}

async fn head_blob_handler(
  State(state): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(sha256): Path<String>,
) -> Response {
  let authed = match authenticate_request(&state, &headers, None) {
    Ok(a) => a,
    Err(resp) => return resp,
  };
  let hash = match validate_blob_sha256(&sha256) {
    Ok(h) => h,
    Err(resp) => return resp,
  };
  let path = blob_path_for(&state.blobs_dir, &authed.user_id, &hash);
  if path.exists() {
    StatusCode::OK.into_response()
  } else {
    StatusCode::NOT_FOUND.into_response()
  }
}

async fn put_blob_handler(
  State(state): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(sha256): Path<String>,
  body: Bytes,
) -> Response {
  let authed = match authenticate_request(&state, &headers, None) {
    Ok(a) => a,
    Err(resp) => return resp,
  };
  let hash = match validate_blob_sha256(&sha256) {
    Ok(h) => h,
    Err(resp) => return resp,
  };
  if body.is_empty() {
    return json_error(StatusCode::BAD_REQUEST, "empty_blob", "Blob 内容不能为空");
  }
  if body.len() > state.config.max_blob_bytes {
    return json_error(StatusCode::PAYLOAD_TOO_LARGE, "blob_too_large", "Blob 超出体积限制");
  }
  let actual = sha256_hex(&body);
  if actual != hash {
    return json_error(StatusCode::BAD_REQUEST, "sha256_mismatch", "内容 SHA-256 与路径不一致");
  }
  let path = blob_path_for(&state.blobs_dir, &authed.user_id, &hash);
  if let Some(parent) = path.parent() {
    if tokio::fs::create_dir_all(parent).await.is_err() {
      return json_error(StatusCode::INTERNAL_SERVER_ERROR, "fs_mkdir", "创建 Blob 目录失败");
    }
  }
  if !path.exists() {
    let tmp = path.with_extension(format!("tmp.{}", Uuid::new_v4().simple()));
    if tokio::fs::write(&tmp, &body).await.is_err() {
      let _ = tokio::fs::remove_file(&tmp).await;
      return json_error(StatusCode::INTERNAL_SERVER_ERROR, "fs_write", "写入 Blob 失败");
    }
    if tokio::fs::rename(&tmp, &path).await.is_err() {
      let _ = tokio::fs::remove_file(&tmp).await;
      return json_error(StatusCode::INTERNAL_SERVER_ERROR, "fs_rename", "保存 Blob 失败");
    }
  }
  if let Ok(conn) = state.db.lock() {
    let _ = conn.execute(
      "INSERT OR IGNORE INTO blobs (user_id, sha256, size_bytes, created_at_ms) VALUES (?1, ?2, ?3, ?4)",
      params![authed.user_id, hash, body.len() as i64, now_ms() as i64],
    );
  }
  Json(json!({ "ok": true, "sha256": hash, "sizeBytes": body.len() })).into_response()
}

async fn get_blob_handler(
  State(state): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(sha256): Path<String>,
) -> Response {
  let authed = match authenticate_request(&state, &headers, None) {
    Ok(a) => a,
    Err(resp) => return resp,
  };
  let hash = match validate_blob_sha256(&sha256) {
    Ok(h) => h,
    Err(resp) => return resp,
  };
  let path = blob_path_for(&state.blobs_dir, &authed.user_id, &hash);
  let Ok(bytes) = tokio::fs::read(&path).await else {
    return json_error(StatusCode::NOT_FOUND, "blob_not_found", "未找到目标 Blob");
  };
  ([(header::CONTENT_TYPE, "application/octet-stream")], bytes).into_response()
}
