use crate::providers::ProviderId;
use crate::session_manager::SessionManager;
use crate::storage::{
  CloudSyncProvider, GroupChatMessage, GroupChatRecord, NoteRecord, WebDavConfig,
};
use crate::sync_bundle::{
  cloud_http_request, normalize_http_sync_url, CloudSyncTestResult, MAX_SYNC_BODY_BYTES,
};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::time::Duration;
use tauri::AppHandle;
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::{header, HeaderValue, StatusCode};
use tokio_tungstenite::tungstenite::Message;
use url::Url;

const EVENT_SCOPE_DEFAULT: &str = "diehao-self-hosted-v1";
const RAW_OFFICIAL_SERVER_URL: &str = match option_env!("DIEHAO_SERVER_URL") {
  Some(v) => v,
  None => "",
};

pub fn official_server_url() -> Option<String> {
  let clean = RAW_OFFICIAL_SERVER_URL.trim().trim_end_matches('/');
  if clean.starts_with("https://") || clean.starts_with("http://") {
    Some(clean.to_string())
  } else {
    None
  }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfHostedAuthResult {
  pub user_id: String,
  pub username: String,
  pub device_id: String,
  pub access_token: String,
  #[serde(default)]
  pub plan: String,
  #[serde(default)]
  pub plan_expires_at_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfHostedDevicesResponse {
  #[serde(default)]
  pub username: String,
  #[serde(default)]
  pub plan: String,
  #[serde(default)]
  pub plan_expires_at_ms: u64,
  #[serde(default)]
  pub max_devices: u32,
  #[serde(default)]
  pub devices: Vec<SelfHostedDeviceInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfHostedDeviceInfo {
  pub device_id: String,
  pub device_name: String,
  pub platform: String,
  pub created_at_ms: u64,
  pub last_seen_ms: u64,
  pub current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfHostedEventEnvelope {
  pub seq: u64,
  pub event_id: String,
  pub device_id: String,
  pub kind: String,
  pub entity_id: String,
  pub ciphertext: String,
  pub created_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SyncEventPayload {
  GroupUpsert {
    group: GroupChatRecord,
  },
  GroupMessageUpsert {
    #[serde(rename = "groupId")]
    group_id: String,
    message: GroupChatMessage,
  },
  GroupDelete {
    #[serde(rename = "groupId")]
    group_id: String,
    #[serde(rename = "deletedAtMs")]
    deleted_at_ms: u64,
  },
  DirectMessageUpsert {
    #[serde(rename = "providerId")]
    provider_id: ProviderId,
    #[serde(rename = "accountUuid")]
    account_uuid: String,
    #[serde(default, rename = "threadUrl")]
    thread_url: Option<String>,
    message: GroupChatMessage,
  },
  NoteUpsert {
    note: NoteRecord,
  },
  NoteDelete {
    #[serde(rename = "noteId")]
    note_id: String,
    #[serde(rename = "deletedAtMs")]
    deleted_at_ms: u64,
  },
  RemoteHostPresence {
    #[serde(rename = "deviceId")]
    device_id: String,
    #[serde(rename = "deviceName")]
    device_name: String,
    platform: String,
    #[serde(rename = "remoteControlEnabled")]
    remote_control_enabled: bool,
    #[serde(default, rename = "hostedAgentIds")]
    hosted_agent_ids: Vec<String>,
    #[serde(rename = "updatedAtMs")]
    updated_at_ms: u64,
  },
  RemoteTaskDispatch {
    #[serde(rename = "targetDeviceId")]
    target_device_id: String,
    #[serde(rename = "sourceDeviceId")]
    source_device_id: String,
    #[serde(rename = "providerId")]
    provider_id: ProviderId,
    #[serde(rename = "accountUuid")]
    account_uuid: String,
    #[serde(rename = "userMsgId")]
    user_msg_id: String,
    #[serde(rename = "assistantMsgId")]
    assistant_msg_id: String,
    content: String,
    #[serde(default)]
    attachments: Vec<crate::protocol_client::DirectUploadAttachment>,
    #[serde(rename = "createdAtMs")]
    created_at_ms: u64,
  },
  RemoteApprovalDecision {
    #[serde(rename = "targetDeviceId")]
    target_device_id: String,
    #[serde(rename = "providerId")]
    provider_id: ProviderId,
    #[serde(rename = "accountUuid")]
    account_uuid: String,
    #[serde(rename = "msgId")]
    msg_id: String,
    #[serde(rename = "approvalId")]
    approval_id: String,
    decision: String,
  },
  RemoteTaskCancel {
    #[serde(rename = "targetDeviceId")]
    target_device_id: String,
    #[serde(rename = "providerId")]
    provider_id: ProviderId,
    #[serde(rename = "accountUuid")]
    account_uuid: String,
    #[serde(rename = "msgId")]
    msg_id: String,
  },
  RemoteToolCall {
    #[serde(rename = "callId")]
    call_id: String,
    #[serde(rename = "targetDeviceId")]
    target_device_id: String,
    #[serde(rename = "sourceDeviceId")]
    source_device_id: String,
    tool: String,
    args: serde_json::Value,
    #[serde(rename = "callerName")]
    caller_name: String,
    #[serde(rename = "approvedByUser")]
    approved_by_user: bool,
  },
  RemoteToolResult {
    #[serde(rename = "callId")]
    call_id: String,
    #[serde(rename = "targetDeviceId")]
    target_device_id: String,
    #[serde(rename = "sourceDeviceId")]
    source_device_id: String,
    ok: bool,
    text: String,
    #[serde(rename = "screenshotJpegB64")]
    screenshot_jpeg_b64: Option<String>,
    #[serde(rename = "outboundFileName")]
    outbound_file_name: Option<String>,
    #[serde(rename = "outboundFileBlobSha256")]
    outbound_file_blob_sha256: Option<String>,
    #[serde(rename = "outboundFileMime")]
    outbound_file_mime: Option<String>,
    #[serde(rename = "outboundFileSizeBytes")]
    outbound_file_size_bytes: Option<u64>,
  },
}

impl SyncEventPayload {
  pub fn expected_kind(&self) -> &'static str {
    match self {
      Self::GroupUpsert { .. } => "group_upsert",
      Self::GroupMessageUpsert { .. } => "group_message_upsert",
      Self::GroupDelete { .. } => "group_delete",
      Self::DirectMessageUpsert { .. } => "direct_message_upsert",
      Self::NoteUpsert { .. } => "note_upsert",
      Self::NoteDelete { .. } => "note_delete",
      Self::RemoteHostPresence { .. } => "remote_host_presence",
      Self::RemoteTaskDispatch { .. } => "remote_task_dispatch",
      Self::RemoteApprovalDecision { .. } => "remote_approval_decision",
      Self::RemoteTaskCancel { .. } => "remote_task_cancel",
      Self::RemoteToolCall { .. } => "remote_tool_call",
      Self::RemoteToolResult { .. } => "remote_tool_result",
    }
  }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SelfHostedSyncStatus {
  pub connected: bool,
  pub connecting: bool,
  pub latest_seq: u64,
  pub last_error: Option<String>,
}

pub fn same_server_origin(a: &str, b: &str) -> bool {
  let Ok(ua) = Url::parse(a.trim()) else {
    return false;
  };
  let Ok(ub) = Url::parse(b.trim()) else {
    return false;
  };
  ua.scheme().eq_ignore_ascii_case(ub.scheme())
    && ua
      .host_str()
      .zip(ub.host_str())
      .is_some_and(|(ha, hb)| ha.eq_ignore_ascii_case(hb))
    && ua.port_or_known_default() == ub.port_or_known_default()
}

pub fn normalize_self_hosted_url(raw_url: &str) -> Result<String, String> {
  let clean = normalize_http_sync_url(raw_url, "self-hosted sync service")?;
  let mut parsed = Url::parse(&clean).map_err(|_| "Invalid self-hosted sync service address".to_string())?;
  parsed.set_query(None);
  parsed.set_fragment(None);
  Ok(parsed.as_str().trim_end_matches('/').to_string())
}

pub fn build_ws_url(base_http_url: &str) -> Result<String, String> {
  let clean_base = normalize_self_hosted_url(base_http_url)?;
  let mut parsed = Url::parse(&clean_base).map_err(|_| "Invalid self-hosted sync service address".to_string())?;
  let ws_scheme = match parsed.scheme().to_ascii_lowercase().as_str() {
    "https" => "wss",
    "http" => "ws",
    _ => return Err("Invalid self-hosted sync service protocol".to_string()),
  };
  let _ = parsed.set_scheme(ws_scheme);
  let base_path = parsed.path().trim_end_matches('/');
  parsed.set_path(&format!("{base_path}/v1/ws"));
  Ok(parsed.to_string())
}

fn bearer_headers(token: &str, json_body: bool) -> Result<HashMap<String, String>, String> {
  let tok = token.trim();
  if tok.is_empty() {
    return Err("Please log in or register a self-hosted sync account first".to_string());
  }
  if tok.contains('\r') || tok.contains('\n') {
    return Err("Access token contains illegal line breaks".to_string());
  }
  let mut headers = HashMap::new();
  headers.insert("Authorization".to_string(), format!("Bearer {tok}"));
  if json_body {
    headers.insert(
      "Content-Type".to_string(),
      "application/json; charset=utf-8".to_string(),
    );
  }
  Ok(headers)
}

fn parse_error_message(body: &str, fallback: String) -> String {
  if let Ok(val) = serde_json::from_str::<Value>(body) {
    if let Some(msg) = val.get("message").and_then(|v| v.as_str()).map(str::trim) {
      if !msg.is_empty() {
        return msg.to_string();
      }
    }
  }
  fallback
}

static STABLE_HW_ID_CACHE: OnceLock<Option<String>> = OnceLock::new();
static DESKTOP_DEVICE_NAME_CACHE: OnceLock<String> = OnceLock::new();
#[cfg(mobile)]
static MOBILE_DEVICE_IDENTITY_CACHE: StdMutex<Option<(String, String)>> = StdMutex::new(None);

fn format_stable_device_id(prefix: &str, seed: &str) -> String {
  let mut hasher = Sha256::new();
  hasher.update(b"diehao-dev-v1:");
  hasher.update(prefix.as_bytes());
  hasher.update(b":");
  hasher.update(seed.trim().as_bytes());
  let digest = hasher.finalize();
  let mut hex = String::with_capacity(24);
  for b in &digest[..12] {
    hex.push_str(&format!("{b:02x}"));
  }
  format!("dev_{prefix}_{hex}")
}

#[cfg(target_os = "macos")]
fn read_platform_hardware_seed() -> Option<(&'static str, String)> {
  let out = std::process::Command::new("ioreg")
    .args(["-rd1", "-c", "IOPlatformExpertDevice"])
    .output()
    .ok()?;
  if !out.status.success() {
    return None;
  }
  let stdout = String::from_utf8_lossy(&out.stdout);
  for line in stdout.lines() {
    if !line.contains("IOPlatformUUID") {
      continue;
    }
    if let Some((_, rhs)) = line.split_once('=') {
      let cleaned = rhs
        .trim()
        .trim_matches('"')
        .trim()
        .to_ascii_lowercase();
      if cleaned.len() >= 8 {
        return Some(("mac", cleaned));
      }
    }
  }
  None
}

#[cfg(windows)]
fn read_platform_hardware_seed() -> Option<(&'static str, String)> {
  use std::os::windows::process::CommandExt;
  const CREATE_NO_WINDOW: u32 = 0x0800_0000;
  let out = std::process::Command::new("reg")
    .args([
      "query",
      r"HKLM\SOFTWARE\Microsoft\Cryptography",
      "/v",
      "MachineGuid",
    ])
    .creation_flags(CREATE_NO_WINDOW)
    .output()
    .ok()?;
  if !out.status.success() {
    return None;
  }
  let stdout = String::from_utf8_lossy(&out.stdout);
  for line in stdout.lines() {
    if !line.contains("MachineGuid") {
      continue;
    }
    if let Some(val) = line.split_whitespace().last() {
      let cleaned = val.trim().to_ascii_lowercase();
      if cleaned.len() >= 8 {
        return Some(("win", cleaned));
      }
    }
  }
  None
}

#[cfg(all(not(target_os = "macos"), not(windows), not(mobile)))]
fn read_platform_hardware_seed() -> Option<(&'static str, String)> {
  for path in ["/etc/machine-id", "/var/lib/dbus/machine-id"] {
    if let Ok(raw) = std::fs::read_to_string(path) {
      let cleaned = raw.trim().to_ascii_lowercase();
      if cleaned.len() >= 8 {
        return Some(("lin", cleaned));
      }
    }
  }
  None
}

#[cfg(mobile)]
fn read_platform_hardware_seed() -> Option<(&'static str, String)> {
  None
}

pub fn stable_hardware_device_id() -> Option<String> {
  if let Some(cached) = STABLE_HW_ID_CACHE.get() {
    if cached.is_some() {
      return cached.clone();
    }
  }
  let computed = read_platform_hardware_seed().map(|(prefix, seed)| format_stable_device_id(prefix, &seed));
  if computed.is_some() {
    let _ = STABLE_HW_ID_CACHE.set(computed.clone());
    return computed;
  }
  #[cfg(mobile)]
  if let Ok(guard) = MOBILE_DEVICE_IDENTITY_CACHE.lock() {
    if let Some((id, _)) = guard.as_ref() {
      if id.trim().len() >= 8 {
        return Some(id.trim().to_string());
      }
    }
  }
  None
}

fn read_desktop_os_device_name() -> String {
  #[cfg(target_os = "macos")]
  {
    for key in ["ComputerName", "LocalHostName"] {
      if let Ok(out) = std::process::Command::new("scutil").args(["--get", key]).output() {
        if out.status.success() {
          let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
          if !name.is_empty() {
            return name;
          }
        }
      }
    }
    if let Ok(host) = std::env::var("HOSTNAME") {
      let clean = host.trim().trim_end_matches(".local").trim();
      if !clean.is_empty() {
        return clean.to_string();
      }
    }
    return "macOS".to_string();
  }
  #[cfg(windows)]
  {
    if let Ok(host) = std::env::var("COMPUTERNAME") {
      let clean = host.trim();
      if !clean.is_empty() {
        return clean.to_string();
      }
    }
    return "Windows".to_string();
  }
  #[cfg(all(not(target_os = "macos"), not(windows), not(mobile)))]
  {
    if let Ok(raw) = std::fs::read_to_string("/etc/hostname") {
      let clean = raw.trim();
      if !clean.is_empty() {
        return clean.to_string();
      }
    }
    if let Ok(host) = std::env::var("HOSTNAME") {
      let clean = host.trim();
      if !clean.is_empty() {
        return clean.to_string();
      }
    }
    return "Linux".to_string();
  }
  #[cfg(mobile)]
  {
    match crate::platform::current_platform_name() {
      "android" => "Android".to_string(),
      "ios" => "iOS".to_string(),
      _ => "Mobile".to_string(),
    }
  }
}

pub fn default_device_name() -> String {
  #[cfg(mobile)]
  if let Ok(guard) = MOBILE_DEVICE_IDENTITY_CACHE.lock() {
    if let Some((_, name)) = guard.as_ref() {
      let clean = name.trim();
      if !clean.is_empty() {
        return clean.to_string();
      }
    }
  }
  DESKTOP_DEVICE_NAME_CACHE
    .get_or_init(read_desktop_os_device_name)
    .clone()
}

pub async fn resolve_stable_device_identity(app: &AppHandle, fallback_id: &str) -> (String, String) {
  #[cfg(mobile)]
  {
    if let Ok(ident) = crate::platform::mobile::get_device_identity(app).await {
      let id = ident.device_id.trim().to_string();
      let name = ident.device_name.trim().to_string();
      let resolved_id = if id.len() >= 8 {
        id
      } else {
        fallback_id.to_string()
      };
      let resolved_name = if !name.is_empty() {
        name
      } else {
        default_device_name()
      };
      if let Ok(mut guard) = MOBILE_DEVICE_IDENTITY_CACHE.lock() {
        *guard = Some((resolved_id.clone(), resolved_name.clone()));
      }
      return (resolved_id, resolved_name);
    }
  }
  #[cfg(not(mobile))]
  let _ = app;
  let id = stable_hardware_device_id().unwrap_or_else(|| fallback_id.to_string());
  let name = default_device_name();
  (id, name)
}

pub async fn auth_register_or_login(
  app: &AppHandle,
  base_url: &str,
  username: &str,
  password: &str,
  invite_code: Option<&str>,
  device_id: Option<&str>,
  is_register: bool,
) -> Result<(String, SelfHostedAuthResult), String> {
  let clean_base = normalize_self_hosted_url(base_url)?;
  let clean_user = username.trim();
  if clean_user.len() < 3 || clean_user.len() > 64 {
    return Err("Username must be 3-64 characters".to_string());
  }
  if password.chars().count() < 6 || password.len() > 256 {
    return Err("Login password must be 6-256 characters".to_string());
  }
  let endpoint = if is_register {
    format!("{clean_base}/v1/auth/register")
  } else {
    format!("{clean_base}/v1/auth/login")
  };
  let fallback_id = device_id.map(str::trim).unwrap_or("");
  let (resolved_device_id, resolved_device_name) =
    resolve_stable_device_identity(app, fallback_id).await;
  let mut body = json!({
    "username": clean_user,
    "password": password,
    "deviceName": resolved_device_name,
    "platform": crate::platform::current_platform_name(),
  });
  let effective_did = if resolved_device_id.trim().len() >= 8 {
    resolved_device_id.trim()
  } else {
    fallback_id
  };
  if effective_did.len() >= 8 {
    body["deviceId"] = Value::String(effective_did.to_string());
  }
  if is_register {
    if let Some(code) = invite_code.map(str::trim).filter(|s| !s.is_empty()) {
      body["inviteCode"] = Value::String(code.to_string());
    }
  }
  let mut headers = HashMap::new();
  headers.insert(
    "Content-Type".to_string(),
    "application/json; charset=utf-8".to_string(),
  );
  let (status, resp_body) =
    cloud_http_request(app, "POST", &endpoint, headers, Some(body.to_string()), false).await?;
  if !(200..300).contains(&status) {
    return Err(parse_error_message(
      &resp_body,
      format!(
        "{} failed (HTTP {status})",
        if is_register { "Registration" } else { "Login" }
      ),
    ));
  }
  let parsed: SelfHostedAuthResult = serde_json::from_str(&resp_body)
    .map_err(|_| "Failed to parse the self-hosted sync login response".to_string())?;
  Ok((clean_base, parsed))
}

pub async fn list_devices_with_profile(
  app: &AppHandle,
  base_url: &str,
  token: &str,
) -> Result<SelfHostedDevicesResponse, String> {
  let clean_base = normalize_self_hosted_url(base_url)?;
  let headers = bearer_headers(token, false)?;
  let url = format!("{clean_base}/v1/auth/devices");
  let (status, body) = cloud_http_request(app, "GET", &url, headers, None, false).await?;
  if status == 401 {
    return Err("Login session expired; please log in again".to_string());
  }
  if status == 403 {
    return Err(parse_error_message(&body, "This account is not authorized for this action (HTTP 403)".to_string()));
  }
  if !(200..300).contains(&status) {
    return Err(parse_error_message(&body, format!("Failed to get the device list (HTTP {status})")));
  }
  serde_json::from_str::<SelfHostedDevicesResponse>(&body)
    .map_err(|_| "Failed to parse the account and device list response".to_string())
}

pub async fn list_devices(
  app: &AppHandle,
  base_url: &str,
  token: &str,
) -> Result<Vec<SelfHostedDeviceInfo>, String> {
  Ok(list_devices_with_profile(app, base_url, token).await?.devices)
}

pub async fn revoke_device(
  app: &AppHandle,
  base_url: &str,
  token: &str,
  device_id: &str,
) -> Result<(), String> {
  let clean_base = normalize_self_hosted_url(base_url)?;
  let clean_id = device_id.trim();
  if clean_id.is_empty()
    || !clean_id
      .bytes()
      .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
  {
    return Err("Invalid target device ID".to_string());
  }
  let headers = bearer_headers(token, false)?;
  let url = format!("{clean_base}/v1/auth/devices/{clean_id}");
  let (status, body) = cloud_http_request(app, "DELETE", &url, headers, None, false).await?;
  if !(200..300).contains(&status) {
    return Err(parse_error_message(&body, format!("Failed to sign out the device (HTTP {status})")));
  }
  Ok(())
}

pub async fn logout(app: &AppHandle, base_url: &str, token: &str) -> Result<(), String> {
  let clean_base = normalize_self_hosted_url(base_url)?;
  let headers = bearer_headers(token, false)?;
  let url = format!("{clean_base}/v1/auth/logout");
  let _ = cloud_http_request(app, "POST", &url, headers, None, false).await;
  Ok(())
}

pub async fn test_connection(
  app: &AppHandle,
  base_url: &str,
  token: &str,
) -> Result<CloudSyncTestResult, String> {
  let clean_base = normalize_self_hosted_url(base_url)?;
  let health_url = format!("{clean_base}/health");
  let (h_status, h_body) =
    cloud_http_request(app, "GET", &health_url, HashMap::new(), None, false).await?;
  if !(200..300).contains(&h_status) {
    return Err(format!("Self-hosted sync service unreachable (HTTP {h_status})"));
  }
  let health_val = serde_json::from_str::<Value>(&h_body).ok();
  if token.trim().is_empty() {
    let reg_open = health_val
      .as_ref()
      .and_then(|v| v.get("registrationOpen").and_then(|b| b.as_bool()))
      .unwrap_or(false);
    let hint = if reg_open {
      "Self-hosted sync service reachable, not logged in yet (registration is open; please register or log in)"
    } else {
      "Self-hosted sync service reachable, not logged in yet (please log in with your existing account)"
    };
    return Ok(CloudSyncTestResult {
      ok: true,
      remote_url: clean_base,
      file_exists: false,
      resolved_gist_id: None,
      message: hint.to_string(),
    });
  }

  let headers = bearer_headers(token, false)?;
  let snap_url = format!("{clean_base}/v1/snapshot");
  let (status, body) = cloud_http_request(app, "GET", &snap_url, headers, None, false).await?;
  if status == 401 {
    return Err("Self-hosted sync login expired or was signed out; please log in again".to_string());
  }
  if status == 403 {
    return Err(parse_error_message(&body, "This account has no access to the cloud sync service (HTTP 403)".to_string()));
  }
  if !(200..300).contains(&status) {
    return Err(parse_error_message(&body, format!("Self-hosted sync test failed (HTTP {status})")));
  }
  let val = serde_json::from_str::<Value>(&body).ok();
  let exists = val
    .as_ref()
    .and_then(|v| v.get("exists").and_then(|b| b.as_bool()))
    .unwrap_or(false);
  let rev = val
    .as_ref()
    .and_then(|v| v.get("revision").and_then(|r| r.as_u64()))
    .unwrap_or(0);
  Ok(CloudSyncTestResult {
    ok: true,
    remote_url: clean_base,
    file_exists: exists,
    resolved_gist_id: None,
    message: if exists {
      format!("Self-hosted sync connected; a cloud snapshot already exists (version #{rev})")
    } else {
      "Self-hosted sync account is ready (no snapshot yet; it will sync automatically after upload)".to_string()
    },
  })
}

pub async fn push_snapshot(
  app: &AppHandle,
  base_url: &str,
  token: &str,
  encrypted_json: &str,
  expected_revision: Option<u64>,
) -> Result<String, String> {
  let clean_base = normalize_self_hosted_url(base_url)?;
  let headers = bearer_headers(token, true)?;
  let url = format!("{clean_base}/v1/snapshot");
  let mut req_body = json!({ "payload": encrypted_json });
  if let Some(rev) = expected_revision {
    req_body["expectedRevision"] = json!(rev);
  }
  let (status, body) =
    cloud_http_request(app, "PUT", &url, headers, Some(req_body.to_string()), false).await?;
  if status == 401 {
    return Err("Self-hosted sync login expired; please log in again".to_string());
  }
  if status == 403 {
    return Err(parse_error_message(&body, "Snapshot upload not authorized (HTTP 403)".to_string()));
  }
  if status == 409 {
    return Err("The cloud snapshot was updated by another device; please pull once before uploading".to_string());
  }
  if !(200..300).contains(&status) {
    return Err(parse_error_message(&body, format!("Failed to upload the snapshot to the self-hosted service (HTTP {status})")));
  }
  Ok(clean_base)
}

pub async fn pull_snapshot(
  app: &AppHandle,
  base_url: &str,
  token: &str,
) -> Result<String, String> {
  let clean_base = normalize_self_hosted_url(base_url)?;
  let headers = bearer_headers(token, false)?;
  let url = format!("{clean_base}/v1/snapshot");
  let (status, body) = cloud_http_request(app, "GET", &url, headers, None, false).await?;
  if status == 401 {
    return Err("Self-hosted sync login expired; please log in again".to_string());
  }
  if status == 403 {
    return Err(parse_error_message(&body, "Snapshot pull not authorized (HTTP 403)".to_string()));
  }
  if !(200..300).contains(&status) {
    return Err(parse_error_message(&body, format!("Failed to pull the snapshot from the self-hosted service (HTTP {status})")));
  }
  #[derive(Deserialize)]
  #[serde(rename_all = "camelCase")]
  struct SnapResp {
    #[serde(default)]
    exists: bool,
    #[serde(default)]
    payload: String,
  }
  let parsed: SnapResp =
    serde_json::from_str(&body).map_err(|_| "Failed to parse the self-hosted service snapshot".to_string())?;
  let trimmed = parsed.payload.trim().to_string();
  if !parsed.exists || trimmed.is_empty() {
    return Err("The self-hosted sync service has no cloud snapshot yet".to_string());
  }
  if trimmed.len() > MAX_SYNC_BODY_BYTES {
    return Err("Self-hosted sync snapshot exceeds the size limit".to_string());
  }
  Ok(trimmed)
}

pub async fn push_single_event(
  app: &AppHandle,
  base_url: &str,
  token: &str,
  passphrase: &str,
  event_id: &str,
  kind: &str,
  entity_id: &str,
  payload: &SyncEventPayload,
) -> Result<u64, String> {
  let clean_base = normalize_self_hosted_url(base_url)?;
  let headers = bearer_headers(token, true)?;
  let ciphertext =
    crate::sync_bundle::encrypt_sync_event_json(payload, passphrase, EVENT_SCOPE_DEFAULT)?;
  let url = format!("{clean_base}/v1/events");
  let body = json!({
    "events": [{
      "eventId": event_id,
      "kind": kind,
      "entityId": entity_id,
      "ciphertext": ciphertext,
    }]
  })
  .to_string();
  let (status, resp_body) =
    cloud_http_request(app, "POST", &url, headers, Some(body), false).await?;
  if status == 401 {
    return Err("Self-hosted sync login expired".to_string());
  }
  if status == 403 {
    return Err(parse_error_message(&resp_body, "This incremental event was not authorized by the server (HTTP 403)".to_string()));
  }
  if !(200..300).contains(&status) {
    return Err(parse_error_message(&resp_body, format!("Failed to push the incremental event (HTTP {status})")));
  }
  let latest_seq = serde_json::from_str::<Value>(&resp_body)
    .ok()
    .and_then(|v| v.get("latestSeq").and_then(|n| n.as_u64()))
    .unwrap_or(0);
  Ok(latest_seq)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullEventsResult {
  #[serde(default)]
  pub latest_seq: u64,
  #[serde(default)]
  pub has_more: bool,
  #[serde(default)]
  pub events: Vec<SelfHostedEventEnvelope>,
}

pub async fn pull_events(
  app: &AppHandle,
  base_url: &str,
  token: &str,
  since_seq: u64,
  limit: usize,
) -> Result<PullEventsResult, String> {
  let clean_base = normalize_self_hosted_url(base_url)?;
  let headers = bearer_headers(token, false)?;
  let url = format!(
    "{clean_base}/v1/events?since={since_seq}&limit={}",
    limit.clamp(1, 200)
  );
  let (status, body) = cloud_http_request(app, "GET", &url, headers, None, false).await?;
  if status == 401 {
    return Err("Self-hosted sync login expired; please log in again".to_string());
  }
  if status == 403 {
    return Err(parse_error_message(&body, "Incremental event pull not authorized (HTTP 403)".to_string()));
  }
  if !(200..300).contains(&status) {
    return Err(parse_error_message(&body, format!("Failed to pull incremental events (HTTP {status})")));
  }
  serde_json::from_str::<PullEventsResult>(&body)
    .map_err(|_| "Failed to parse self-hosted service incremental events".to_string())
}

pub fn decrypt_event_payload(
  ciphertext: &str,
  passphrase: &str,
) -> Result<SyncEventPayload, String> {
  crate::sync_bundle::decrypt_sync_event_json(ciphertext, passphrase, EVENT_SCOPE_DEFAULT)
}

fn validate_blob_sha256_hex(raw: &str) -> Result<String, String> {
  let clean = raw.trim().to_ascii_lowercase();
  if clean.len() != 64 || !clean.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
    return Err("Invalid sync attachment SHA-256 identifier".to_string());
  }
  Ok(clean)
}

pub async fn upload_encrypted_blob(
  app: &AppHandle,
  base_url: &str,
  token: &str,
  passphrase: &str,
  plaintext: &[u8],
) -> Result<String, String> {
  let clean_base = normalize_self_hosted_url(base_url)?;
  let (sha256, envelope_json) =
    crate::sync_bundle::encrypt_sync_blob_envelope(plaintext, passphrase, EVENT_SCOPE_DEFAULT)?;
  let head_headers = bearer_headers(token, false)?;
  let url = format!("{clean_base}/v1/blobs/{sha256}");
  if let Ok((head_status, _)) = cloud_http_request(app, "HEAD", &url, head_headers, None, false).await {
    if head_status == 200 {
      return Ok(sha256);
    }
  }
  let mut put_headers = bearer_headers(token, false)?;
  put_headers.insert(
    "Content-Type".to_string(),
    "application/octet-stream".to_string(),
  );
  let (status, resp_body) =
    cloud_http_request(app, "PUT", &url, put_headers, Some(envelope_json), false).await?;
  if status == 401 {
    return Err("Self-hosted sync login expired; please log in again".to_string());
  }
  if status == 403 {
    return Err(parse_error_message(&resp_body, "Encrypted attachment upload not authorized (HTTP 403)".to_string()));
  }
  if !(200..300).contains(&status) {
    return Err(parse_error_message(&resp_body, format!("Failed to upload the encrypted attachment (HTTP {status})")));
  }
  Ok(sha256)
}

pub async fn download_encrypted_blob(
  app: &AppHandle,
  base_url: &str,
  token: &str,
  passphrase: &str,
  sha256: &str,
) -> Result<Vec<u8>, String> {
  let clean_base = normalize_self_hosted_url(base_url)?;
  let clean_hash = validate_blob_sha256_hex(sha256)?;
  let headers = bearer_headers(token, false)?;
  let url = format!("{clean_base}/v1/blobs/{clean_hash}");
  let (status, resp_body) =
    cloud_http_request(app, "GET", &url, headers, None, false).await?;
  if status == 401 {
    return Err("Self-hosted sync login expired; please log in again".to_string());
  }
  if status == 403 {
    return Err(parse_error_message(&resp_body, "Encrypted attachment download not authorized (HTTP 403)".to_string()));
  }
  if status == 404 {
    return Err("This attachment has not been synced to the cloud yet (please upload and sync it from the original device first)".to_string());
  }
  if !(200..300).contains(&status) {
    return Err(parse_error_message(&resp_body, format!("Failed to download the encrypted attachment (HTTP {status})")));
  }
  let actual = crate::sync_bundle::sha256_hex_bytes(resp_body.as_bytes());
  if actual != clean_hash {
    return Err("Sync attachment hash verification failed".to_string());
  }
  crate::sync_bundle::decrypt_sync_blob_envelope(&resp_body, passphrase, EVENT_SCOPE_DEFAULT)
}

pub struct SelfHostedRealtimeRuntime {
  stop_tx: watch::Sender<u64>,
  generation: AtomicU64,
  status: StdMutex<SelfHostedSyncStatus>,
}

impl SelfHostedRealtimeRuntime {
  pub fn new() -> Arc<Self> {
    let (stop_tx, _) = watch::channel(0u64);
    Arc::new(Self {
      stop_tx,
      generation: AtomicU64::new(0),
      status: StdMutex::new(SelfHostedSyncStatus::default()),
    })
  }

  pub fn status(&self) -> SelfHostedSyncStatus {
    self
      .status
      .lock()
      .map(|g| g.clone())
      .unwrap_or_default()
  }

  fn set_status(&self, next: SelfHostedSyncStatus) {
    if let Ok(mut g) = self.status.lock() {
      *g = next;
    }
  }

  fn update_status<F: FnOnce(&mut SelfHostedSyncStatus)>(&self, gen_id: u64, f: F) {
    if self.generation.load(Ordering::SeqCst) != gen_id {
      return;
    }
    if let Ok(mut g) = self.status.lock() {
      f(&mut g);
    }
  }

  pub fn stop(&self) {
    let next = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = self.stop_tx.send(next);
    self.set_status(SelfHostedSyncStatus::default());
  }

  pub fn advance_seq(&self, seq: u64) {
    if seq == 0 {
      return;
    }
    if let Ok(mut g) = self.status.lock() {
      if seq > g.latest_seq {
        g.latest_seq = seq;
      }
    }
  }

  pub fn sync_with_config(
    self: &Arc<Self>,
    mgr: Arc<SessionManager>,
    app: AppHandle,
    cfg: WebDavConfig,
  ) {
    let next_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = self.stop_tx.send(next_gen);

    let active = cfg.provider == CloudSyncProvider::SelfHosted
      && cfg.auto_sync_enabled
      && cfg.sync_realtime_enabled
      && !cfg.url.trim().is_empty()
      && !cfg.auth_token.trim().is_empty()
      && cfg.sync_passphrase.trim().chars().count() >= 4;

    if !active {
      self.set_status(SelfHostedSyncStatus::default());
      return;
    }

    let Ok(ws_url) = build_ws_url(&cfg.url) else {
      self.set_status(SelfHostedSyncStatus {
        connected: false,
        connecting: false,
        latest_seq: cfg.sync_events_cursor,
        last_error: Some("Invalid self-hosted sync address".to_string()),
      });
      return;
    };

    self.set_status(SelfHostedSyncStatus {
      connected: false,
      connecting: true,
      latest_seq: cfg.sync_events_cursor,
      last_error: None,
    });

    let rt = Arc::clone(self);
    let mut stop_rx = self.stop_tx.subscribe();
    let local_device_id = cfg.sync_device_id.clone();

    tauri::async_runtime::spawn(async move {
      let mut backoff_secs = 2u64;
      loop {
        if rt.generation.load(Ordering::SeqCst) != next_gen {
          break;
        }
        rt.update_status(next_gen, |st| {
          st.connecting = true;
          st.connected = false;
        });

        let _ = mgr.self_hosted_sync_pull_events_internal(&app).await;

        let mut req = match ws_url.as_str().into_client_request() {
          Ok(r) => r,
          Err(err) => {
            rt.update_status(next_gen, |st| {
              st.connecting = false;
              st.connected = false;
              st.last_error = Some(format!("Failed to build the WS request: {err}"));
            });
            mgr.emit_current_snapshot(&app).await;
            break;
          }
        };
        if let Ok(hv) = HeaderValue::from_str(&format!("Bearer {}", cfg.auth_token.trim())) {
          req.headers_mut().insert(header::AUTHORIZATION, hv);
        }

        let ws_connect = tokio::select! {
          _ = stop_rx.changed() => break,
          res = tokio_tungstenite::connect_async(req) => res,
        };

        let (ws_stream, _) = match ws_connect {
          Ok(pair) => pair,
          Err(err) => {
            let mut fatal_auth_or_policy = false;
            let err_text = match &err {
              tokio_tungstenite::tungstenite::Error::Http(resp)
                if resp.status() == StatusCode::UNAUTHORIZED =>
              {
                fatal_auth_or_policy = true;
                "Self-hosted sync login expired; please log in again".to_string()
              }
              tokio_tungstenite::tungstenite::Error::Http(resp)
                if resp.status() == StatusCode::FORBIDDEN =>
              {
                fatal_auth_or_policy = true;
                let body_str = resp
                  .body()
                  .as_deref()
                  .map(|b| String::from_utf8_lossy(b).into_owned())
                  .unwrap_or_default();
                parse_error_message(
                  &body_str,
                  "The current sync service has not authorized this account, or a Pro membership is required".to_string(),
                )
              }
              _ => format!("Failed to connect to the real-time sync channel: {err}"),
            };
            rt.update_status(next_gen, |st| {
              st.connecting = false;
              st.connected = false;
              st.last_error = Some(err_text);
            });
            mgr.emit_current_snapshot(&app).await;
            if fatal_auth_or_policy {
              break;
            }
            tokio::select! {
              _ = stop_rx.changed() => break,
              _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
            }
            backoff_secs = (backoff_secs * 2).min(30);
            continue;
          }
        };

        backoff_secs = 2;
        rt.update_status(next_gen, |st| {
          st.connecting = false;
          st.connected = true;
          st.last_error = None;
        });
        mgr.emit_current_snapshot(&app).await;
        {
          let mgr_hb = Arc::clone(&mgr);
          let app_hb = app.clone();
          tauri::async_runtime::spawn(async move {
            mgr_hb.push_local_host_presence(&app_hb).await;
          });
        }

        let (mut ws_tx, mut ws_rx) = ws_stream.split();
        let mut heartbeat = tokio::time::interval(Duration::from_secs(25));
        heartbeat.tick().await;
        let mut hb_ticks = 0u64;

        loop {
          if rt.generation.load(Ordering::SeqCst) != next_gen {
            let _ = ws_tx.close().await;
            return;
          }
          tokio::select! {
            _ = stop_rx.changed() => {
              let _ = ws_tx.close().await;
              return;
            }
            _ = heartbeat.tick() => {
              let ping_msg = json!({ "type": "ping" }).to_string();
              if ws_tx.send(Message::Text(ping_msg.into())).await.is_err() {
                break;
              }
              hb_ticks = hb_ticks.wrapping_add(1);
              if hb_ticks % 2 == 0 {
                let mgr_hb = Arc::clone(&mgr);
                let app_hb = app.clone();
                tauri::async_runtime::spawn(async move {
                  mgr_hb.push_local_host_presence(&app_hb).await;
                });
              }
            }
            msg_opt = ws_rx.next() => {
              let Some(msg_res) = msg_opt else {
                break;
              };
              let Ok(msg) = msg_res else {
                break;
              };
              match msg {
                Message::Text(txt) => {
                  if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                    let msg_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    match msg_type {
                      "welcome" => {
                        let srv_seq = val.get("latestSeq").and_then(|v| v.as_u64()).unwrap_or(0);
                        let snap_rev = val.get("snapshotRevision").and_then(|v| v.as_u64()).unwrap_or(0);
                        rt.update_status(next_gen, |st| {
                          st.latest_seq = st.latest_seq.max(srv_seq);
                        });
                        let cur_cursor = mgr.current_self_hosted_cursor().await;
                        if srv_seq > cur_cursor {
                          let _ = mgr.self_hosted_sync_pull_events_internal(&app).await;
                        }
                        if snap_rev > 0 {
                          let mgr_pull = Arc::clone(&mgr);
                          let app_pull = app.clone();
                          tauri::async_runtime::spawn(async move {
                            mgr_pull.run_cloud_auto_pull(&app_pull, false).await;
                          });
                        }
                      }
                      "events" => {
                        let source_dev = val.get("sourceDeviceId").and_then(|v| v.as_str()).unwrap_or("");
                        let srv_seq = val.get("latestSeq").and_then(|v| v.as_u64()).unwrap_or(0);
                        if srv_seq > 0 {
                          rt.update_status(next_gen, |st| {
                            st.latest_seq = st.latest_seq.max(srv_seq);
                          });
                        }
                        if source_dev != local_device_id {
                          if let Some(ev_val) = val.get("events") {
                            if let Ok(envelopes) = serde_json::from_value::<Vec<SelfHostedEventEnvelope>>(ev_val.clone()) {
                              if !envelopes.is_empty() {
                                let _ = mgr.apply_self_hosted_sync_events(&app, envelopes).await;
                              }
                            }
                          }
                        }
                      }
                      "snapshot_updated" => {
                        let source_dev = val.get("sourceDeviceId").and_then(|v| v.as_str()).unwrap_or("");
                        if source_dev != local_device_id {
                          let mgr_pull = Arc::clone(&mgr);
                          let app_pull = app.clone();
                          tauri::async_runtime::spawn(async move {
                            mgr_pull.run_cloud_auto_pull(&app_pull, false).await;
                          });
                        }
                      }
                      _ => {}
                    }
                  }
                }
                Message::Close(_) => break,
                _ => {}
              }
            }
          }
        }

        rt.update_status(next_gen, |st| {
          st.connected = false;
          st.connecting = true;
        });
        mgr.emit_current_snapshot(&app).await;
        tokio::select! {
          _ = stop_rx.changed() => break,
          _ = tokio::time::sleep(Duration::from_secs(backoff_secs)) => {}
        }
        backoff_secs = (backoff_secs * 2).min(30);
      }
    });
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::storage::NoteRecord;

  #[test]
  fn normalize_self_hosted_url_and_ws_conversion() {
    assert_eq!(
      normalize_self_hosted_url("https://sync.example.com/").unwrap(),
      "https://sync.example.com"
    );
    assert_eq!(
      normalize_self_hosted_url("http://192.168.1.20:8787/").unwrap(),
      "http://192.168.1.20:8787"
    );
    assert!(normalize_self_hosted_url("http://sync.example.com").is_err());
    assert_eq!(
      build_ws_url("https://sync.example.com/base/").unwrap(),
      "wss://sync.example.com/base/v1/ws"
    );
    assert_eq!(
      build_ws_url("http://127.0.0.1:8787").unwrap(),
      "ws://127.0.0.1:8787/v1/ws"
    );
  }

  #[test]
  fn sync_event_payload_encrypt_decrypt_roundtrip_and_wrong_passphrase() {
    let payload = SyncEventPayload::NoteUpsert {
      note: NoteRecord {
        id: "note-1".to_string(),
        title: "Test".to_string(),
        content: "Secret note body".to_string(),
        tags: vec!["tag1".to_string()],
        pinned: true,
        source_label: None,
        created_at_ms: 1000,
        updated_at_ms: 2000,
      },
    };
    let ct = crate::sync_bundle::encrypt_sync_event_json(&payload, "pass1234", EVENT_SCOPE_DEFAULT)
      .expect("encrypt event");
    let dec = decrypt_event_payload(&ct, "pass1234").expect("decrypt event");
    match dec {
      SyncEventPayload::NoteUpsert { note } => {
        assert_eq!(note.id, "note-1");
        assert_eq!(note.content, "Secret note body");
      }
      _ => panic!("unexpected payload variant"),
    }
    assert!(decrypt_event_payload(&ct, "wrong-pass").is_err());
  }

  #[test]
  fn sync_blob_envelope_deterministic_roundtrip_and_wrong_passphrase() {
    let raw = b"binary-media-payload-\x00\x01\xff-hello";
    let (h1, env1) =
      crate::sync_bundle::encrypt_sync_blob_envelope(raw, "pass1234", EVENT_SCOPE_DEFAULT)
        .expect("encrypt blob 1");
    let (h2, env2) =
      crate::sync_bundle::encrypt_sync_blob_envelope(raw, "pass1234", EVENT_SCOPE_DEFAULT)
        .expect("encrypt blob 2");
    assert_eq!(h1.len(), 64);
    assert_eq!(h1, h2);
    assert_eq!(env1, env2);
    let plain =
      crate::sync_bundle::decrypt_sync_blob_envelope(&env1, "pass1234", EVENT_SCOPE_DEFAULT)
        .expect("decrypt blob");
    assert_eq!(plain, raw);
    assert!(
      crate::sync_bundle::decrypt_sync_blob_envelope(&env1, "wrong-pass", EVENT_SCOPE_DEFAULT)
        .is_err()
    );
  }

  #[test]
  fn remote_control_sync_event_variants_roundtrip() {
    let variants = vec![
      SyncEventPayload::RemoteHostPresence {
        device_id: "dev-mac-1".to_string(),
        device_name: "Diehao macOS".to_string(),
        platform: "macos".to_string(),
        remote_control_enabled: true,
        hosted_agent_ids: vec!["agent-1".to_string()],
        updated_at_ms: 123456,
      },
      SyncEventPayload::RemoteTaskDispatch {
        target_device_id: "dev-mac-1".to_string(),
        source_device_id: "dev-phone-1".to_string(),
        provider_id: ProviderId::api(),
        account_uuid: "00000000-0000-4000-8000-000000000b01".to_string(),
        user_msg_id: "u-1".to_string(),
        assistant_msg_id: "a-1".to_string(),
        content: "打开Safari查天气".to_string(),
        attachments: vec![crate::protocol_client::DirectUploadAttachment {
          name: "a.png".to_string(),
          mime_type: "image/png".to_string(),
          data_base64: "AA==".to_string(),
          size: 1,
          local_path: None,
          extracted_text: None,
        }],
        created_at_ms: 234567,
      },
      SyncEventPayload::RemoteApprovalDecision {
        target_device_id: "dev-mac-1".to_string(),
        provider_id: ProviderId::api(),
        account_uuid: "00000000-0000-4000-8000-000000000b01".to_string(),
        msg_id: "a-1".to_string(),
        approval_id: "ap-1".to_string(),
        decision: "allow_once".to_string(),
      },
      SyncEventPayload::RemoteTaskCancel {
        target_device_id: "dev-mac-1".to_string(),
        provider_id: ProviderId::api(),
        account_uuid: "00000000-0000-4000-8000-000000000b01".to_string(),
        msg_id: "a-1".to_string(),
      },
      SyncEventPayload::RemoteToolCall {
        call_id: "call-1".to_string(),
        target_device_id: "dev-mac-1".to_string(),
        source_device_id: "dev-phone-1".to_string(),
        tool: "desktop_shell".to_string(),
        args: serde_json::json!({ "command": "uptime" }),
        caller_name: "Muse".to_string(),
        approved_by_user: true,
      },
      SyncEventPayload::RemoteToolResult {
        call_id: "call-1".to_string(),
        target_device_id: "dev-phone-1".to_string(),
        source_device_id: "dev-mac-1".to_string(),
        ok: true,
        text: "up 2 days".to_string(),
        screenshot_jpeg_b64: None,
        outbound_file_name: Some("report.txt".to_string()),
        outbound_file_blob_sha256: Some("abc123".to_string()),
        outbound_file_mime: Some("text/plain".to_string()),
        outbound_file_size_bytes: Some(128),
      },
    ];
    for p in variants {
      let ct = crate::sync_bundle::encrypt_sync_event_json(&p, "pass1234", EVENT_SCOPE_DEFAULT)
        .expect("encrypt remote event");
      let dec = decrypt_event_payload(&ct, "pass1234").expect("decrypt remote event");
      let raw1 = serde_json::to_value(&p).unwrap();
      let raw2 = serde_json::to_value(&dec).unwrap();
      assert_eq!(raw1, raw2);
    }
  }

  #[test]
  fn device_name_has_no_diehao_prefix_and_hw_id_is_stable() {
    let name = default_device_name();
    assert!(!name.trim().is_empty());
    assert!(!name.starts_with("Diehao "));
    if let Some(id1) = stable_hardware_device_id() {
      let id2 = stable_hardware_device_id().expect("second call returns id");
      assert_eq!(id1, id2);
      assert!((8..=64).contains(&id1.len()));
      assert!(id1.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
    }
    let f1 = format_stable_device_id("mac", "ABC-123");
    let f2 = format_stable_device_id("mac", "ABC-123");
    assert_eq!(f1, f2);
    assert_eq!(f1.len(), 32);
  }
}
