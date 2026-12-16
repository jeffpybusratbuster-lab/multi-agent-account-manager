use crate::protocol_client::{
  build_fresh_protocol_http_client, build_protocol_http_client, classify_media_kind,
  evict_protocol_http_client, fetch_media_as_data_url, format_reqwest_error,
  DirectUploadAttachment, ProtocolOutcome, ProtocolReply, SubmissionCheckpoint,
};
use crate::storage::{
  DirectApprovalOption, DirectApprovalRequest, GroupMediaAttachment, QuotaDetail,
};
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use uuid::Uuid;

const MUSE_ORIGIN: &str = "https://muse.ai";
const DEFAULT_MUSE_NOISE_WS: &str = "wss://hatch.metaaivm.com/v1/noise";
const DEFAULT_MUSE_SUB_ACTION_ID: &str = "40e0249eeae158685b6a8d0c3b203f53dd4f2c7d63";
const NOISE_PATTERN: &str = "Noise_XX_25519_AESGCM_SHA256";
const MAX_NOISE_CHUNK: usize = 60_000;
const MUSE_FS_CHUNK_BYTES: usize = 262_144;
const MUSE_INLINE_SINGLE_IMAGE_MAX: usize = 2 * 1024 * 1024;
const MUSE_INLINE_TOTAL_IMAGE_MAX: usize = 3 * 1024 * 1024;
const MUSE_SINGLE_WRITE_FALLBACK_MAX: usize = 8 * 1024 * 1024;
#[cfg(desktop)]
const MUSE_MAX_LOCAL_STREAM_BYTES: u64 = 200 * 1024 * 1024;
const CREDS_CACHE_TTL: Duration = Duration::from_secs(240);
const SERVICE_DAEMON: u64 = 0;
const SERVICE_SENTINEL: u64 = 1;

static MUSE_CREDS_CACHE: OnceLock<Mutex<HashMap<String, (MuseGatewayCreds, Instant)>>> = OnceLock::new();
static MUSE_SUB_ACTION_ID: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static MUSE_SIDE_CHAT_CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

fn side_chat_cache() -> &'static Mutex<HashMap<String, String>> {
  MUSE_SIDE_CHAT_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn muse_history_path_with_limit(session_id: Option<&str>, limit: usize) -> String {
  let limit_str = limit.max(1).to_string();
  match session_id.map(str::trim).filter(|s| !s.is_empty()) {
    Some(sid) => {
      let encoded: String = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("limit", &limit_str)
        .append_pair("session_id", sid)
        .finish();
      format!("/chat/history?{encoded}")
    }
    None => format!("/chat/history?limit={limit_str}"),
  }
}

fn muse_history_path(session_id: Option<&str>) -> String {
  muse_history_path_with_limit(session_id, 15)
}

fn unwrap_muse_api_result(val: &Value) -> Result<&Value, String> {
  if val.get("ok").and_then(|v| v.as_bool()) == Some(false) {
    let err = format_muse_fs_error_detail(val);
    return Err(if err.is_empty() {
      "Muse API returned ok=false".to_string()
    } else {
      err
    });
  }
  Ok(val.get("result").unwrap_or(val))
}

fn extract_muse_session_id(val: &Value) -> Option<String> {
  let candidates = [
    Some(val),
    val.get("result"),
    val.get("data"),
    val.get("session"),
    val.get("result").and_then(|r| r.get("session")),
    val.get("result").and_then(|r| r.get("data")),
  ];
  for obj in candidates.into_iter().flatten() {
    if let Some(sid) = obj
      .get("session_id")
      .or_else(|| obj.get("id"))
      .and_then(|v| v.as_str())
      .map(str::trim)
      .filter(|s| !s.is_empty())
    {
      return Some(sid.to_string());
    }
  }
  None
}

async fn ensure_side_chat_session(
  conn: &mut MuseNoiseConn,
  account_uuid: &str,
  title: &str,
) -> Result<String, String> {
  let clean_uuid = account_uuid.trim().to_ascii_lowercase();
  let clean_title = title.trim();
  let cache_key = format!("{clean_uuid}::{clean_title}");
  if let Ok(map) = side_chat_cache().lock() {
    if let Some(sid) = map.get(&cache_key) {
      if !sid.is_empty() {
        return Ok(sid.clone());
      }
    }
  }

  if let Ok((st, list_val)) = conn
    .unary_json(SERVICE_DAEMON, "GET", "/api/session/list", &[], Duration::from_secs(12))
    .await
  {
    if (200..300).contains(&st) {
      if let Ok(root) = unwrap_muse_api_result(&list_val) {
        let rows = root
          .get("sessions")
          .or_else(|| root.get("data").and_then(|d| d.get("sessions")))
          .and_then(|v| v.as_array())
          .or_else(|| root.as_array());
        if let Some(items) = rows {
          if let Some(found) = items.iter().find(|row| {
            let is_archived = row.get("archived").and_then(|v| v.as_bool()) == Some(true);
            let is_deleted = row.get("deleted").and_then(|v| v.as_bool()) == Some(true);
            !is_archived
              && !is_deleted
              && row
                .get("title")
                .and_then(|v| v.as_str())
                .is_some_and(|t| t.trim() == clean_title)
          }) {
            if let Some(sid) = extract_muse_session_id(found) {
              if let Ok(mut map) = side_chat_cache().lock() {
                map.insert(cache_key, sid.clone());
              }
              return Ok(sid);
            }
          }
        }
      }
    }
  }

  let start_body = serde_json::json!({
    "method": "/api/session/start",
    "params": {
      "origin": "fresh",
      "lifecycle": "persistent"
    }
  })
  .to_string();
  let (st, start_val) = conn
    .unary_json(
      SERVICE_DAEMON,
      "POST",
      "/session/start",
      start_body.as_bytes(),
      Duration::from_secs(15),
    )
    .await?;
  if !(200..300).contains(&st) {
    let detail = format_muse_fs_error_detail(&start_val);
    return Err(if detail.is_empty() {
      format!("Failed to create the Muse side-chat session (HTTP {st})")
    } else {
      format!("Failed to create the Muse side-chat session (HTTP {st}): {detail}")
    });
  }
  let _ = unwrap_muse_api_result(&start_val)
    .map_err(|detail| format!("Failed to create the Muse side-chat session: {detail}"))?;
  let sid = extract_muse_session_id(&start_val).ok_or_else(|| {
    let snippet: String = start_val.to_string().chars().take(200).collect();
    format!("Muse /session/start did not return a session_id: {snippet}")
  })?;

  if !clean_title.is_empty() {
    let rename_body = serde_json::json!({
      "session_id": sid,
      "title": clean_title,
    })
    .to_string();
    let _ = conn
      .unary_json(
        SERVICE_DAEMON,
        "POST",
        "/session/rename",
        rename_body.as_bytes(),
        Duration::from_secs(8),
      )
      .await;
  }

  if let Ok(mut map) = side_chat_cache().lock() {
    map.insert(cache_key, sid.clone());
  }
  Ok(sid)
}

#[derive(Debug, Clone)]
pub struct MuseAccountStatus {
  pub quota_text: Option<String>,
  pub quota_percent: Option<u8>,
  pub quota_detail: Option<QuotaDetail>,
}

#[derive(Debug, Clone)]
pub struct MuseGatewayCreds {
  pub vm_id: String,
  pub gateway_url: String,
  pub auth_token: String,
  pub notary_token: Option<String>,
}

fn muse_creds_cache_key(cookie_header: &str, proxy_url: Option<&url::Url>) -> String {
  let mut hasher = Sha256::new();
  hasher.update(cookie_header.as_bytes());
  hasher.update(b"|");
  hasher.update(proxy_url.map(|u| u.as_str()).unwrap_or("").as_bytes());
  let digest = hasher.finalize();
  digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn resolve_noise_ws_url(gateway_url: &str) -> url::Url {
  let trimmed = gateway_url.trim();
  if !trimmed.is_empty() {
    let normalized = if trimmed.starts_with("wss://") || trimmed.starts_with("ws://") {
      trimmed.to_string()
    } else if let Some(rest) = trimmed.strip_prefix("https://") {
      format!("wss://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
      format!("ws://{rest}")
    } else if trimmed.contains('.') {
      format!("wss://{trimmed}")
    } else {
      String::new()
    };
    if let Ok(mut parsed) = url::Url::parse(&normalized) {
      if let Some(host) = parsed.host_str() {
        let low = host.to_ascii_lowercase();
        let is_public_gateway = low == "hatch.metaaivm.com"
          || low.ends_with(".metaaivm.com")
          || low.ends_with(".muse.ai")
          || low.ends_with(".meta.ai");
        if is_public_gateway {
          let cur_path = parsed.path().trim_end_matches('/');
          if cur_path.is_empty() || !cur_path.ends_with("/v1/noise") {
            parsed.set_path("/v1/noise");
          }
          parsed.set_query(None);
          return parsed;
        }
      }
    }
  }
  url::Url::parse(DEFAULT_MUSE_NOISE_WS).unwrap()
}

fn muse_headers(cookie_header: &str) -> reqwest::header::HeaderMap {
  let mut h = reqwest::header::HeaderMap::new();
  if let Ok(v) = reqwest::header::HeaderValue::from_str(cookie_header) {
    h.insert(reqwest::header::COOKIE, v);
  }
  h.insert(
    reqwest::header::ORIGIN,
    reqwest::header::HeaderValue::from_static(MUSE_ORIGIN),
  );
  h.insert(
    reqwest::header::REFERER,
    reqwest::header::HeaderValue::from_static("https://muse.ai/"),
  );
  h.insert(
    reqwest::header::ACCEPT,
    reqwest::header::HeaderValue::from_static("application/json"),
  );
  h.insert(
    reqwest::header::HeaderName::from_static("sec-ch-ua"),
    reqwest::header::HeaderValue::from_static("\"Chromium\";v=\"136\", \"Google Chrome\";v=\"136\", \"Not.A/Brand\";v=\"99\""),
  );
  h.insert(
    reqwest::header::HeaderName::from_static("sec-ch-ua-mobile"),
    reqwest::header::HeaderValue::from_static("?0"),
  );
  h.insert(
    reqwest::header::HeaderName::from_static("sec-ch-ua-platform"),
    reqwest::header::HeaderValue::from_static("\"macOS\""),
  );
  h.insert(
    reqwest::header::HeaderName::from_static("sec-fetch-site"),
    reqwest::header::HeaderValue::from_static("same-origin"),
  );
  h.insert(
    reqwest::header::HeaderName::from_static("sec-fetch-mode"),
    reqwest::header::HeaderValue::from_static("cors"),
  );
  h.insert(
    reqwest::header::HeaderName::from_static("sec-fetch-dest"),
    reqwest::header::HeaderValue::from_static("empty"),
  );
  h
}

pub async fn auth_check(
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
) -> ProtocolOutcome<bool> {
  if cookie_header.trim().is_empty() {
    return ProtocolOutcome::NeedsAuth("Missing Muse login cookie".to_string());
  }
  let Ok(client) = build_protocol_http_client(proxy_url, 15) else {
    return ProtocolOutcome::FallbackWebView("Failed to initialize Muse protocol client".to_string());
  };
  let resp = match client
    .post(format!("{MUSE_ORIGIN}/api/auth/check"))
    .headers(muse_headers(cookie_header))
    .json(&serde_json::json!({}))
    .send()
    .await
  {
    Ok(r) => r,
    Err(e) => return ProtocolOutcome::FallbackWebView(format!("Muse auth request failed: {e}")),
  };
  let status = resp.status().as_u16();
  let body_text = resp.text().await.unwrap_or_default();
  if status == 401 || status == 403 {
    return ProtocolOutcome::NeedsAuth("Muse login has expired".to_string());
  }
  if let Ok(v) = serde_json::from_str::<Value>(&body_text) {
    if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
      return ProtocolOutcome::Ok(true);
    }
    return ProtocolOutcome::NeedsAuth("Muse session is not logged in".to_string());
  }
  ProtocolOutcome::FallbackWebView("Failed to parse Muse auth response".to_string())
}

fn format_muse_reset_epoch(raw_ts: f64) -> Option<String> {
  if raw_ts <= 1_000_000_000.0 {
    return None;
  }
  let secs = if raw_ts > 100_000_000_000.0 {
    (raw_ts / 1000.0).round() as i64
  } else {
    raw_ts.round() as i64
  };
  let now_secs = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|d| d.as_secs() as i64)
    .unwrap_or(0);
  let diff = secs - now_secs;
  if diff <= 60 {
    return Some("即将重置".to_string());
  }
  let mins = (diff + 59) / 60;
  if mins < 60 {
    return Some(format!("约 {mins} 分钟后重置"));
  }
  let hours = mins / 60;
  if hours < 24 {
    return Some(format!("约 {hours} 小时后重置"));
  }
  let days = (hours + 11) / 24;
  Some(format!("约 {days} 天后重置"))
}

fn map_muse_subscription_value(node: &Value) -> Option<(Option<String>, Option<u8>, QuotaDetail)> {
  let s = if node.get("subscription").and_then(|sub| sub.get("usage")).is_some() {
    node.get("subscription")?
  } else {
    node
  };
  let u = s.get("usage")?.as_object()?;
  let has_usage_keys = ["state", "percentUsed", "percent_used", "quotaStatus", "quota_status"]
    .iter()
    .any(|k| u.contains_key(*k));
  if !has_usage_keys {
    return None;
  }
  let sub_type = s
    .get("subscriptionType")
    .or_else(|| s.get("subscription_type"))
    .and_then(|v| v.as_str())
    .unwrap_or("");
  let tier_name = s
    .get("tier")
    .and_then(|t| t.get("name"))
    .and_then(|v| v.as_str())
    .map(str::trim)
    .filter(|t| !t.is_empty());
  let plan_label = s
    .get("usageRowLabel")
    .or_else(|| s.get("usage_row_label"))
    .and_then(|v| v.as_str())
    .map(str::trim)
    .filter(|t| !t.is_empty())
    .or(tier_name)
    .unwrap_or(match sub_type {
      "PAID" => "订阅版",
      "COMPLIMENTARY" => "赠送版",
      "FREE" => "免费版",
      _ => "基础额度",
    })
    .to_string();

  let state_str = u.get("state").and_then(|v| v.as_str()).unwrap_or("");
  let q_status = u
    .get("quotaStatus")
    .or_else(|| u.get("quota_status"))
    .and_then(|v| v.as_str())
    .unwrap_or("");
  let raw_pct = u
    .get("percentUsed")
    .or_else(|| u.get("percent_used"))
    .and_then(|v| v.as_f64());
  let plan_used_percent = if state_str != "UNLIMITED" {
    if let Some(p) = raw_pct.filter(|p| p.is_finite()) {
      Some(p.round().clamp(0.0, 100.0) as u8)
    } else if q_status == "DEPLETED" {
      Some(100)
    } else {
      None
    }
  } else {
    None
  };

  let raw_val = s
    .get("usageRowValueLabel")
    .or_else(|| s.get("usage_row_value_label"))
    .and_then(|v| v.as_str())
    .map(str::trim)
    .filter(|t| !t.is_empty())
    .map(ToString::to_string);
  let plan_value = raw_val.unwrap_or_else(|| {
    if state_str == "UNLIMITED" {
      "无限额度".to_string()
    } else if let Some(up) = plan_used_percent {
      format!("已使用 {up}%")
    } else if q_status == "DEPLETED" {
      "已用尽".to_string()
    } else if q_status == "LOW" {
      "额度偏低".to_string()
    } else {
      "额度充足".to_string()
    }
  });

  let mut plan_subtext = s
    .get("statusSubtitle")
    .or_else(|| s.get("status_subtitle"))
    .or_else(|| s.get("usageRowFooter"))
    .or_else(|| s.get("usage_row_footer"))
    .and_then(|v| v.as_str())
    .map(str::trim)
    .filter(|t| !t.is_empty())
    .map(ToString::to_string);
  if plan_subtext.is_none() {
    if let Some(ts) = u
      .get("resetsAt")
      .or_else(|| u.get("resets_at"))
      .and_then(|v| v.as_f64())
    {
      plan_subtext = format_muse_reset_epoch(ts);
    }
  }

  let topup_val = s
    .get("topupRowValueLabel")
    .or_else(|| s.get("topup_row_value_label"))
    .and_then(|v| v.as_str())
    .map(str::trim)
    .filter(|t| !t.is_empty())
    .map(ToString::to_string);
  let topup_bal = s
    .get("topupBalance")
    .or_else(|| s.get("topup_balance"))
    .and_then(|v| v.as_f64());
  let topup_tot = s
    .get("topupTotal")
    .or_else(|| s.get("topup_total"))
    .and_then(|v| v.as_f64());

  let (extra_label, extra_value, extra_subtext, extra_used_percent) =
    if topup_val.is_some() || topup_tot.is_some_and(|t| t > 0.0) {
      let label = s
        .get("topupRowLabel")
        .or_else(|| s.get("topup_row_label"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .unwrap_or("额外的使用额度")
        .to_string();
      let used_pct = topup_tot
        .filter(|t| *t > 0.0)
        .zip(topup_bal)
        .map(|(t, b)| (((t - b) / t) * 100.0).round().clamp(0.0, 100.0) as u8);
      let val = topup_val.or_else(|| used_pct.map(|p| format!("已使用 {p}%")));
      (Some(label), val, Some("从不过期".to_string()), used_pct)
    } else {
      (None, None, None, None)
    };

  let rem_pct = plan_used_percent.map(|p| 100u8.saturating_sub(p));
  let detail = QuotaDetail {
    plan_label,
    plan_value: plan_value.clone(),
    plan_subtext,
    plan_used_percent,
    extra_label,
    extra_value,
    extra_subtext,
    extra_used_percent,
  };
  Some((Some(plan_value), rem_pct, detail))
}

fn find_muse_sub_in_value(val: &Value, depth: u8) -> Option<(Option<String>, Option<u8>, QuotaDetail)> {
  if depth > 4 {
    return None;
  }
  if let Some(found) = map_muse_subscription_value(val) {
    return Some(found);
  }
  match val {
    Value::Object(map) => {
      for child in map.values() {
        if let Some(found) = find_muse_sub_in_value(child, depth + 1) {
          return Some(found);
        }
      }
    }
    Value::Array(arr) => {
      for child in arr {
        if let Some(found) = find_muse_sub_in_value(child, depth + 1) {
          return Some(found);
        }
      }
    }
    _ => {}
  }
  None
}

fn parse_muse_subscription_response(body: &str) -> Option<(Option<String>, Option<u8>, QuotaDetail)> {
  for line in body.lines() {
    let trimmed = line.trim();
    let Some(start) = trimmed.find(['{', '[']) else {
      continue;
    };
    if let Ok(val) = serde_json::from_str::<Value>(&trimmed[start..]) {
      if let Some(found) = find_muse_sub_in_value(&val, 0) {
        return Some(found);
      }
    }
  }
  None
}

fn extract_muse_sub_action_id_from_script(js: &str) -> Option<String> {
  let needle = "fetchSubscriptionAction";
  let pos = js.find(needle)?;
  let window_start = pos.saturating_sub(220);
  let slice = &js[window_start..pos];
  let ref_idx = slice.rfind("createServerReference").unwrap_or(0);
  for part in slice[ref_idx..].split('"').rev() {
    if (32..=64).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_hexdigit()) {
      return Some(part.to_string());
    }
  }
  None
}

async fn discover_muse_sub_action_id(
  client: &reqwest::Client,
  cookie_header: &str,
) -> Option<String> {
  let html = client
    .get(format!("{MUSE_ORIGIN}/"))
    .headers(muse_headers(cookie_header))
    .send()
    .await
    .ok()?
    .text()
    .await
    .ok()?;
  let mut script_paths = Vec::new();
  let mut rest = html.as_str();
  while let Some(idx) = rest.find("/_next/static/") {
    let sub = &rest[idx..];
    if let Some(end) = sub.find(['"', '\'']) {
      let path = &sub[..end];
      if path.ends_with(".js") && !script_paths.contains(&path.to_string()) {
        script_paths.push(path.to_string());
        if script_paths.len() >= 12 {
          break;
        }
      }
      rest = &sub[end..];
    } else {
      break;
    }
  }
  for path in script_paths {
    if let Ok(resp) = client
      .get(format!("{MUSE_ORIGIN}{path}"))
      .headers(muse_headers(cookie_header))
      .send()
      .await
    {
      if let Ok(js) = resp.text().await {
        if let Some(id) = extract_muse_sub_action_id_from_script(&js) {
          return Some(id);
        }
      }
    }
  }
  None
}

async fn post_muse_sub_action(
  client: &reqwest::Client,
  cookie_header: &str,
  action_id: &str,
) -> Option<(Option<String>, Option<u8>, QuotaDetail)> {
  let mut h = muse_headers(cookie_header);
  h.insert(
    reqwest::header::ACCEPT,
    reqwest::header::HeaderValue::from_static("text/x-component"),
  );
  h.insert(
    reqwest::header::CONTENT_TYPE,
    reqwest::header::HeaderValue::from_static("text/plain;charset=UTF-8"),
  );
  if let Ok(v) = reqwest::header::HeaderValue::from_str(action_id) {
    h.insert(reqwest::header::HeaderName::from_static("next-action"), v);
  }
  let resp = client
    .post(format!("{MUSE_ORIGIN}/"))
    .headers(h)
    .body("[{\"includeAgreement\":true}]")
    .send()
    .await
    .ok()?;
  if !resp.status().is_success() {
    return None;
  }
  let body = resp.text().await.ok()?;
  parse_muse_subscription_response(&body)
}

pub async fn fetch_account_status(
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
) -> ProtocolOutcome<MuseAccountStatus> {
  match auth_check(proxy_url, cookie_header).await {
    ProtocolOutcome::NeedsAuth(msg) => return ProtocolOutcome::NeedsAuth(msg),
    ProtocolOutcome::FallbackWebView(msg) => return ProtocolOutcome::FallbackWebView(msg),
    ProtocolOutcome::Ok(_) | ProtocolOutcome::NeedsApproval { .. } => {}
  }
  let Ok(client) = build_protocol_http_client(proxy_url, 15) else {
    return ProtocolOutcome::Ok(MuseAccountStatus {
      quota_text: None,
      quota_percent: None,
      quota_detail: None,
    });
  };
  let action_id = MUSE_SUB_ACTION_ID
    .get_or_init(|| Mutex::new(None))
    .lock()
    .ok()
    .and_then(|g| g.clone())
    .unwrap_or_else(|| DEFAULT_MUSE_SUB_ACTION_ID.to_string());

  let mut parsed = post_muse_sub_action(&client, cookie_header, &action_id).await;
  if parsed.is_none() {
    if let Some(fresh_id) = discover_muse_sub_action_id(&client, cookie_header).await {
      if fresh_id != action_id {
        if let Ok(mut g) = MUSE_SUB_ACTION_ID.get_or_init(|| Mutex::new(None)).lock() {
          *g = Some(fresh_id.clone());
        }
        parsed = post_muse_sub_action(&client, cookie_header, &fresh_id).await;
      }
    }
  }

  let (quota_text, quota_percent, quota_detail) = match parsed {
    Some((qt, qp, qd)) => (qt, qp, Some(qd)),
    None => (None, None, None),
  };
  ProtocolOutcome::Ok(MuseAccountStatus {
    quota_text,
    quota_percent,
    quota_detail,
  })
}

async fn post_muse_json_with_retry(
  client: &reqwest::Client,
  proxy_url: Option<&url::Url>,
  url: &str,
  cookie_header: &str,
  body: &Value,
  timeout_secs: u64,
) -> Result<reqwest::Response, String> {
  match client
    .post(url)
    .headers(muse_headers(cookie_header))
    .timeout(Duration::from_secs(timeout_secs))
    .json(body)
    .send()
    .await
  {
    Ok(resp) => Ok(resp),
    Err(first_err) => {
      evict_protocol_http_client(proxy_url);
      tokio::time::sleep(Duration::from_millis(250)).await;
      let retry_client = match build_fresh_protocol_http_client(proxy_url, timeout_secs) {
        Ok(c) => c,
        Err(_) => return Err(format_reqwest_error(&first_err)),
      };
      retry_client
        .post(url)
        .headers(muse_headers(cookie_header))
        .timeout(Duration::from_secs(timeout_secs))
        .json(body)
        .send()
        .await
        .map_err(|retry_err| format_reqwest_error(&retry_err))
    }
  }
}

pub async fn fetch_gateway_creds(
  client: &reqwest::Client,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
) -> ProtocolOutcome<MuseGatewayCreds> {
  let mut leased: Option<(String, String, String)> = None;
  let mut fatal_status: Option<String> = None;
  let mut last_lease_err: Option<String> = None;
  let deadline = tokio::time::Instant::now() + Duration::from_secs(50);
  let mut consecutive_net_errs = 0usize;

  'wake_loop: for round in 0..14usize {
    let rem_secs = deadline
      .saturating_duration_since(tokio::time::Instant::now())
      .as_secs();
    if rem_secs < 2 {
      break 'wake_loop;
    }
    if round % 3 == 0 {
      let _ = client
        .post(format!("{MUSE_ORIGIN}/api/hatch/vm/wake"))
        .headers(muse_headers(cookie_header))
        .timeout(Duration::from_secs(rem_secs.min(4)))
        .json(&serde_json::json!({ "retry_count": round }))
        .send()
        .await;
    }

    for vm_type in ["standard", "hatch_vm"] {
      let step_rem_secs = deadline
        .saturating_duration_since(tokio::time::Instant::now())
        .as_secs();
      if step_rem_secs < 2 {
        break 'wake_loop;
      }
      let lease_url = format!("{MUSE_ORIGIN}/api/hatch/lease-vm");
      let lease_body = serde_json::json!({ "vmType": vm_type });
      let resp = match post_muse_json_with_retry(
        client,
        proxy_url,
        &lease_url,
        cookie_header,
        &lease_body,
        step_rem_secs.min(15),
      )
      .await
      {
        Ok(r) => {
          consecutive_net_errs = 0;
          r
        }
        Err(e) => {
          consecutive_net_errs += 1;
          last_lease_err = Some(e);
          if consecutive_net_errs >= 3 {
            break 'wake_loop;
          }
          continue;
        }
      };
      if resp.status().as_u16() == 401 || resp.status().as_u16() == 403 {
        return ProtocolOutcome::NeedsAuth("Muse login has expired".to_string());
      }
      if !resp.status().is_success() {
        continue;
      }
      if let Ok(v) = resp.json::<Value>().await {
        let status = v.get("status").and_then(|s| s.as_str()).unwrap_or("");
        let gw = v.get("gatewayUrl").and_then(|s| s.as_str()).unwrap_or("");
        let vm_name = v.get("vmName").and_then(|s| s.as_str()).unwrap_or("");
        let vm_id = v
          .get("vmId")
          .and_then(|s| s.as_str())
          .filter(|s| !s.is_empty())
          .unwrap_or(vm_name);
        if status == "assigned" && !gw.is_empty() && !vm_id.is_empty() {
          leased = Some((
            vm_id.to_string(),
            if vm_name.is_empty() { vm_id.to_string() } else { vm_name.to_string() },
            gw.to_string(),
          ));
          break 'wake_loop;
        }
        let status_l = status.trim().to_ascii_lowercase();
        if matches!(
          status_l.as_str(),
          "error" | "failed" | "disconnected" | "suspended" | "banned" | "denied" | "disabled"
        ) {
          fatal_status = Some(status.trim().to_string());
          break 'wake_loop;
        }
      }
    }

    if round < 13 {
      let rem = deadline.saturating_duration_since(tokio::time::Instant::now());
      if rem <= Duration::from_millis(200) {
        break 'wake_loop;
      }
      tokio::time::sleep(rem.min(Duration::from_millis(1800))).await;
    }
  }

  let Some((vm_id, vm_name, gateway_url)) = leased else {
    let msg = fatal_status
      .map(|s| format!("Muse VM is in an abnormal state ({s}), falling back to WebView"))
      .or_else(|| last_lease_err.map(|e| format!("Muse lease-vm failed: {e}")))
      .unwrap_or_else(|| "Muse VM not assigned yet, falling back to WebView".to_string());
    return ProtocolOutcome::FallbackWebView(msg);
  };

  let token_url = format!("{MUSE_ORIGIN}/api/hatch/token");
  let token_body = serde_json::json!({ "vmAddress": gateway_url, "vmName": vm_name });
  let tok_resp = match post_muse_json_with_retry(
    client,
    proxy_url,
    &token_url,
    cookie_header,
    &token_body,
    30,
  )
  .await
  {
    Ok(r) => r,
    Err(e) => return ProtocolOutcome::FallbackWebView(format!("Failed to get Muse token: {e}")),
  };
  let Ok(tok_json) = tok_resp.json::<Value>().await else {
    return ProtocolOutcome::FallbackWebView("Muse token JSON is invalid".to_string());
  };
  let Some(auth_token) = tok_json.get("token").and_then(|s| s.as_str()).filter(|s| !s.is_empty()) else {
    return ProtocolOutcome::FallbackWebView("Muse is missing gateway auth_token".to_string());
  };

  let mut notary_token = tok_json
    .get("notary_token")
    .and_then(|s| s.as_str())
    .map(ToString::to_string);
  if notary_token.is_none() {
    if let Ok(nr) = client
      .post(format!("{MUSE_ORIGIN}/api/hatch/noise-notary-token"))
      .headers(muse_headers(cookie_header))
      .json(&serde_json::json!({ "vmName": vm_name }))
      .send()
      .await
    {
      if let Ok(nv) = nr.json::<Value>().await {
        notary_token = nv
          .get("notaryToken")
          .or_else(|| nv.get("notary_token"))
          .and_then(|s| s.as_str())
          .map(ToString::to_string);
      }
    }
  }
  if notary_token
    .as_deref()
    .is_some_and(|t| t.starts_with("delegation."))
  {
    return ProtocolOutcome::FallbackWebView("Confidential VM (CVM) needs web attestation; automatically falling back to WebView".to_string());
  }

  ProtocolOutcome::Ok(MuseGatewayCreds {
    vm_id,
    gateway_url,
    auth_token: auth_token.to_string(),
    notary_token,
  })
}

pub struct PbWriter(Vec<u8>);

impl PbWriter {
  pub fn new() -> Self {
    Self(Vec::new())
  }
  fn varint(&mut self, mut v: u64) {
    while v > 0x7f {
      self.0.push(((v & 0x7f) as u8) | 0x80);
      v >>= 7;
    }
    self.0.push(v as u8);
  }
  fn tag(&mut self, field: u32, wire: u32) {
    self.varint(((field << 3) | wire) as u64);
  }
  pub fn uint(mut self, field: u32, v: u64) -> Self {
    self.tag(field, 0);
    self.varint(v);
    self
  }
  pub fn bool(self, field: u32, v: bool) -> Self {
    self.uint(field, if v { 1 } else { 0 })
  }
  pub fn bytes(mut self, field: u32, v: &[u8]) -> Self {
    self.tag(field, 2);
    self.varint(v.len() as u64);
    self.0.extend_from_slice(v);
    self
  }
  pub fn string(self, field: u32, v: &str) -> Self {
    self.bytes(field, v.as_bytes())
  }
  pub fn finish(self) -> Vec<u8> {
    self.0
  }
}

pub struct PbField<'a> {
  pub field: u32,
  pub int: Option<u64>,
  pub bytes: Option<&'a [u8]>,
}

pub fn pb_decode(buf: &[u8]) -> Result<Vec<PbField<'_>>, String> {
  let mut out = Vec::new();
  let mut pos = 0usize;
  let read_varint = |p: &mut usize| -> Result<u64, String> {
    let mut res = 0u64;
    let mut shift = 0u32;
    loop {
      if *p >= buf.len() {
        return Err("pb: truncated varint".to_string());
      }
      let b = buf[*p];
      *p += 1;
      res |= ((b & 0x7f) as u64) << shift;
      if (b & 0x80) == 0 {
        return Ok(res);
      }
      shift += 7;
      if shift > 63 {
        return Err("pb: varint overflow".to_string());
      }
    }
  };
  while pos < buf.len() {
    let key = read_varint(&mut pos)? as u32;
    let field = key >> 3;
    let wire = key & 7;
    if field == 0 {
      return Err("pb: field 0".to_string());
    }
    match wire {
      0 => {
        let v = read_varint(&mut pos)?;
        out.push(PbField { field, int: Some(v), bytes: None });
      }
      2 => {
        let len = read_varint(&mut pos)? as usize;
        if pos + len > buf.len() {
          return Err("pb: truncated bytes".to_string());
        }
        out.push(PbField {
          field,
          int: None,
          bytes: Some(&buf[pos..pos + len]),
        });
        pos += len;
      }
      1 => pos = (pos + 8).min(buf.len()),
      5 => pos = (pos + 4).min(buf.len()),
      _ => return Err(format!("pb: unsupported wire {wire}")),
    }
  }
  Ok(out)
}

fn pb_get<'a>(fields: &'a [PbField<'a>], n: u32) -> Option<&'a PbField<'a>> {
  fields.iter().find(|f| f.field == n)
}

fn encrypt_noise_request(
  transport: &mut snow::StatelessTransportState,
  send_nonce: &mut u64,
  stream_id: u64,
  service: u64,
  verb: &str,
  path: &str,
  body: &[u8],
) -> Result<Vec<Vec<u8>>, String> {
  let mut app = PbWriter::new()
    .string(1, verb)
    .string(2, path)
    .bytes(
      3,
      &PbWriter::new()
        .string(1, "Accept-Encoding")
        .string(2, "identity")
        .finish(),
    );
  if verb != "GET" || !body.is_empty() {
    app = app.bytes(
      3,
      &PbWriter::new()
        .string(1, "content-type")
        .string(2, "application/json")
        .finish(),
    );
  }
  if !body.is_empty() {
    app = app.bytes(4, body);
  }
  let app_bytes = app.bool(5, true).finish();
  let service_frame = PbWriter::new().uint(1, stream_id).bytes(2, &app_bytes).finish();
  let mut sr_writer = PbWriter::new();
  if service != 0 {
    sr_writer = sr_writer.uint(1, service);
  }
  let service_req = sr_writer.bytes(2, &service_frame).finish();

  let total = ((service_req.len() + MAX_NOISE_CHUNK - 1) / MAX_NOISE_CHUNK).max(1);
  let chunk_id: u64 = rand::random();
  let mut frames = Vec::with_capacity(total);
  for i in 0..total {
    let start = i * MAX_NOISE_CHUNK;
    let end = ((i + 1) * MAX_NOISE_CHUNK).min(service_req.len());
    let plain = PbWriter::new()
      .uint(1, chunk_id)
      .uint(2, i as u64)
      .uint(3, total as u64)
      .bytes(4, &service_req[start..end])
      .finish();
    let mut out = vec![0u8; plain.len() + 16];
    let n = transport
      .write_message(*send_nonce, &plain, &mut out)
      .map_err(|e| format!("Failed to encrypt Noise frame: {e}"))?;
    *send_nonce += 1;
    out.truncate(n);
    frames.push(out);
  }
  Ok(frames)
}

pub fn invalidate_account_caches(account_uuid: &str) {
  if let Some(cache) = MUSE_CREDS_CACHE.get() {
    if let Ok(mut guard) = cache.lock() {
      guard.clear();
    }
  }
  let clean_uuid = account_uuid.trim().to_ascii_lowercase();
  if !clean_uuid.is_empty() {
    let prefix = format!("{clean_uuid}::");
    if let Some(cache) = MUSE_SIDE_CHAT_CACHE.get() {
      if let Ok(mut guard) = cache.lock() {
        guard.retain(|k, _| !k.starts_with(&prefix));
      }
    }
  }
}

async fn get_cached_or_fetch_creds(
  client: &reqwest::Client,
  cookie_header: &str,
  proxy_url: Option<&url::Url>,
  force_refresh: bool,
) -> ProtocolOutcome<MuseGatewayCreds> {
  let key = muse_creds_cache_key(cookie_header, proxy_url);
  let cache = MUSE_CREDS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
  if force_refresh {
    if let Ok(mut guard) = cache.lock() {
      guard.remove(&key);
    }
  } else if let Ok(mut guard) = cache.lock() {
    if let Some((creds, exp)) = guard.get(&key) {
      if Instant::now() < *exp {
        return ProtocolOutcome::Ok(creds.clone());
      }
      guard.remove(&key);
    }
  }

  match fetch_gateway_creds(client, proxy_url, cookie_header).await {
    ProtocolOutcome::Ok(creds) => {
      if let Ok(mut guard) = cache.lock() {
        if guard.len() > 64 {
          guard.clear();
        }
        guard.insert(key, (creds.clone(), Instant::now() + CREDS_CACHE_TTL));
      }
      ProtocolOutcome::Ok(creds)
    }
    other => other,
  }
}

enum MuseReadErr {
  Timeout,
  Fatal(String),
}

enum MuseStreamEvent {
  Response {
    stream_id: u64,
    status: u64,
    body: Vec<u8>,
    end_body: bool,
  },
  BodyChunk {
    stream_id: u64,
    data: Vec<u8>,
    end_body: bool,
  },
  Reset {
    stream_id: u64,
    code: u64,
    reason: String,
  },
}

struct MuseNoiseConn {
  ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
  transport: snow::StatelessTransportState,
  send_nonce: u64,
  recv_nonce: u64,
  assemblies: HashMap<u64, HashMap<usize, Vec<u8>>>,
  next_stream_id: u64,
  sub_line_buf: String,
  queued_sub_lines: VecDeque<String>,
  ended_stream_ids: HashSet<u64>,
  stream_errors: HashMap<u64, String>,
}

impl MuseNoiseConn {
  fn alloc_stream_id(&mut self) -> u64 {
    let id = self.next_stream_id;
    self.next_stream_id = self.next_stream_id.saturating_add(1);
    id
  }

  async fn send_request_with_id(
    &mut self,
    stream_id: u64,
    service: u64,
    verb: &str,
    path: &str,
    body: &[u8],
  ) -> Result<(), String> {
    let frames = encrypt_noise_request(
      &mut self.transport,
      &mut self.send_nonce,
      stream_id,
      service,
      verb,
      path,
      body,
    )?;
    for f in frames {
      self
        .ws
        .send(Message::Binary(f.into()))
        .await
        .map_err(|e| format!("Failed to send Muse Noise frame: {e}"))?;
    }
    Ok(())
  }

  async fn read_next_event(&mut self, timeout: Duration) -> Result<MuseStreamEvent, MuseReadErr> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
      let now = tokio::time::Instant::now();
      if now >= deadline {
        return Err(MuseReadErr::Timeout);
      }
      let next_msg = tokio::time::timeout(deadline - now, self.ws.next()).await;
      let raw_ws = match next_msg {
        Ok(Some(Ok(Message::Binary(b)))) => b,
        Ok(Some(Ok(_))) => continue,
        Ok(_) => return Err(MuseReadErr::Fatal("Muse Noise connection is closed".to_string())),
        Err(_) => return Err(MuseReadErr::Timeout),
      };
      let mut plain = vec![0u8; raw_ws.len() + 32];
      let pn = self
        .transport
        .read_message(self.recv_nonce, &raw_ws, &mut plain)
        .map_err(|e| MuseReadErr::Fatal(format!("Failed to decrypt Muse Noise: {e}")))?;
      self.recv_nonce += 1;
      let Ok(nf) = pb_decode(&plain[..pn]) else {
        continue;
      };
      let chunk_id = pb_get(&nf, 1).and_then(|f| f.int).unwrap_or(0);
      let idx = pb_get(&nf, 2).and_then(|f| f.int).unwrap_or(0) as usize;
      let total = pb_get(&nf, 3).and_then(|f| f.int).unwrap_or(1) as usize;
      let part = pb_get(&nf, 4).and_then(|f| f.bytes).unwrap_or(&[]);

      let whole = if total <= 1 {
        part.to_vec()
      } else {
        let entry = self.assemblies.entry(chunk_id).or_default();
        entry.insert(idx, part.to_vec());
        if entry.len() < total {
          continue;
        }
        let mut joined = Vec::new();
        for i in 0..total {
          if let Some(p) = entry.get(&i) {
            joined.extend_from_slice(p);
          }
        }
        self.assemblies.remove(&chunk_id);
        joined
      };

      let Ok(sr) = pb_decode(&whole) else {
        continue;
      };
      let Some(sf_bytes) = pb_get(&sr, 1).and_then(|f| f.bytes) else {
        continue;
      };
      let Ok(sf) = pb_decode(sf_bytes) else {
        continue;
      };
      let stream_id = pb_get(&sf, 1).and_then(|f| f.int).unwrap_or(0);

      if let Some(r_bytes) = pb_get(&sf, 3).and_then(|f| f.bytes) {
        if let Ok(rf) = pb_decode(r_bytes) {
          let status = pb_get(&rf, 1).and_then(|f| f.int).unwrap_or(200);
          let body = pb_get(&rf, 3)
            .and_then(|b| b.bytes)
            .map(|b| b.to_vec())
            .unwrap_or_default();
          let end_body = pb_get(&rf, 4).and_then(|b| b.int).unwrap_or(0) != 0;
          return Ok(MuseStreamEvent::Response {
            stream_id,
            status,
            body,
            end_body,
          });
        }
      } else if let Some(bc_bytes) = pb_get(&sf, 4).and_then(|f| f.bytes) {
        if let Ok(bf) = pb_decode(bc_bytes) {
          let data = pb_get(&bf, 1)
            .and_then(|b| b.bytes)
            .map(|b| b.to_vec())
            .unwrap_or_default();
          let end_body = pb_get(&bf, 2).and_then(|b| b.int).unwrap_or(0) != 0;
          return Ok(MuseStreamEvent::BodyChunk {
            stream_id,
            data,
            end_body,
          });
        }
      } else if let Some(rst_bytes) = pb_get(&sf, 5).and_then(|f| f.bytes) {
        if let Ok(rst) = pb_decode(rst_bytes) {
          let code = pb_get(&rst, 1).and_then(|f| f.int).unwrap_or(0);
          let reason = pb_get(&rst, 2)
            .and_then(|b| b.bytes)
            .map(|b| String::from_utf8_lossy(b).to_string())
            .unwrap_or_default();
          return Ok(MuseStreamEvent::Reset {
            stream_id,
            code,
            reason,
          });
        }
      }
    }
  }

  fn push_sub_bytes(&mut self, bytes: &[u8]) {
    if bytes.is_empty() {
      return;
    }
    self.sub_line_buf.push_str(&String::from_utf8_lossy(bytes));
    while let Some(pos) = self.sub_line_buf.find('\n') {
      let line: String = self.sub_line_buf.drain(..=pos).collect();
      let trimmed = line.trim();
      if !trimmed.is_empty() {
        self.queued_sub_lines.push_back(trimmed.to_string());
      }
    }
    let trimmed = self.sub_line_buf.trim();
    if !trimmed.is_empty() && trimmed.ends_with('}') && serde_json::from_str::<Value>(trimmed).is_ok() {
      let whole = std::mem::take(&mut self.sub_line_buf);
      self.queued_sub_lines.push_back(whole.trim().to_string());
    }
  }

  async fn await_subscribe_ack(&mut self, timeout: Duration) {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
      let now = tokio::time::Instant::now();
      if now >= deadline {
        break;
      }
      match self.read_next_event(deadline - now).await {
        Ok(MuseStreamEvent::Response { stream_id: 1, body, .. }) => {
          self.push_sub_bytes(&body);
          break;
        }
        Ok(MuseStreamEvent::Response {
          stream_id,
          status,
          body,
          end_body,
        }) => {
          if end_body {
            self.ended_stream_ids.insert(stream_id);
          }
          if !(200..300).contains(&status) {
            let detail = serde_json::from_slice::<Value>(&body)
              .ok()
              .map(|v| format_muse_fs_error_detail(&v))
              .unwrap_or_default();
            let err_msg = if detail.is_empty() {
              format!("HTTP {status}")
            } else {
              format!("HTTP {status}: {detail}")
            };
            self.stream_errors.insert(stream_id, err_msg);
          } else {
            self.push_sub_bytes(&body);
          }
        }
        Ok(MuseStreamEvent::BodyChunk {
          stream_id,
          data,
          end_body,
        }) => {
          if end_body {
            self.ended_stream_ids.insert(stream_id);
          }
          self.push_sub_bytes(&data);
        }
        Ok(MuseStreamEvent::Reset { stream_id: 1, .. }) | Err(_) => break,
        Ok(MuseStreamEvent::Reset {
          stream_id,
          code,
          reason,
        }) => {
          self.ended_stream_ids.insert(stream_id);
          self
            .stream_errors
            .insert(stream_id, format!("Reset ({code}): {reason}"));
        }
      }
    }
  }

  async fn unary_raw(
    &mut self,
    service: u64,
    verb: &str,
    path: &str,
    body: &[u8],
    timeout: Duration,
  ) -> Result<(u64, Vec<u8>), String> {
    let target_sid = self.alloc_stream_id();
    self
      .send_request_with_id(target_sid, service, verb, path, body)
      .await?;

    let mut resp_status = 200u64;
    let mut resp_bytes = Vec::new();
    let deadline = tokio::time::Instant::now() + timeout;

    loop {
      let now = tokio::time::Instant::now();
      if now >= deadline {
        return Err(format!("Muse Noise request {path} timed out"));
      }
      let ev = self.read_next_event(deadline - now).await.map_err(|e| match e {
        MuseReadErr::Timeout => format!("Muse Noise request {path} timed out"),
        MuseReadErr::Fatal(msg) => msg,
      })?;
      match ev {
        MuseStreamEvent::Response {
          stream_id,
          status,
          body,
          end_body,
        } => {
          if stream_id == target_sid {
            resp_status = status;
            resp_bytes.extend_from_slice(&body);
            if end_body {
              break;
            }
          } else {
            if end_body {
              self.ended_stream_ids.insert(stream_id);
            }
            if !(200..300).contains(&status) {
              let detail = serde_json::from_slice::<Value>(&body)
                .ok()
                .map(|v| format_muse_fs_error_detail(&v))
                .unwrap_or_default();
              let err_msg = if detail.is_empty() {
                format!("HTTP {status}")
              } else {
                format!("HTTP {status}: {detail}")
              };
              self.stream_errors.insert(stream_id, err_msg);
            } else {
              self.push_sub_bytes(&body);
            }
          }
        }
        MuseStreamEvent::BodyChunk {
          stream_id,
          data,
          end_body,
        } => {
          if stream_id == target_sid {
            resp_bytes.extend_from_slice(&data);
            if end_body {
              break;
            }
          } else {
            if end_body {
              self.ended_stream_ids.insert(stream_id);
            }
            self.push_sub_bytes(&data);
          }
        }
        MuseStreamEvent::Reset {
          stream_id,
          code,
          reason,
        } => {
          if stream_id == target_sid {
            return Err(format!("Muse Noise {path} reset ({code}): {reason}"));
          }
          self.ended_stream_ids.insert(stream_id);
          self
            .stream_errors
            .insert(stream_id, format!("Reset ({code}): {reason}"));
        }
      }
    }

    Ok((resp_status, resp_bytes))
  }

  async fn unary_json(
    &mut self,
    service: u64,
    verb: &str,
    path: &str,
    body: &[u8],
    timeout: Duration,
  ) -> Result<(u64, Value), String> {
    let (resp_status, resp_bytes) = self.unary_raw(service, verb, path, body, timeout).await?;
    let json_val = if resp_bytes.is_empty() {
      Value::Null
    } else {
      serde_json::from_slice::<Value>(&resp_bytes).unwrap_or_else(|_| {
        Value::String(String::from_utf8_lossy(&resp_bytes).to_string())
      })
    };
    Ok((resp_status, json_val))
  }

  async fn fetch_daemon_file_bytes(
    &mut self,
    raw_path: &str,
    max_bytes: usize,
    allow_thumbnail: bool,
  ) -> Option<(Vec<u8>, Option<String>)> {
    let Some(rel) = normalize_muse_daemon_rel_path(raw_path) else {
      return None;
    };
    let mut cand_paths = Vec::new();
    cand_paths.push(rel.clone());
    if !rel.starts_with("workspace/") {
      cand_paths.push(format!("workspace/{rel}"));
    } else if let Some(stripped) = rel.strip_prefix("workspace/") {
      if !stripped.is_empty() {
        cand_paths.push(stripped.to_string());
      }
    }
    let mut seen_cand_paths = HashSet::new();
    cand_paths.retain(|p| seen_cand_paths.insert(p.clone()));

    let extract_payload_bytes = |bytes: Vec<u8>| -> Option<(Vec<u8>, Option<String>)> {
      if bytes.is_empty() {
        return None;
      }
      if bytes.first().copied() == Some(b'{') {
        if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
          let mime_opt = val
            .get("mime_type")
            .or_else(|| val.get("content_type"))
            .and_then(|v| v.as_str())
            .map(ToString::to_string);
          if let Some(b64) = val
            .get("data_base64")
            .or_else(|| val.get("content_base64"))
            .or_else(|| val.get("content"))
            .or_else(|| val.get("data"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
          {
            let pure_b64 = b64
              .strip_prefix("data:")
              .and_then(|rest| rest.split_once(',').map(|(_, p)| p))
              .unwrap_or(b64);
            if let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(pure_b64) {
              if !decoded.is_empty() && decoded.len() <= max_bytes {
                let detected = detect_mime_from_magic(&decoded)
                  .map(ToString::to_string)
                  .or(mime_opt);
                return Some((decoded, detected));
              }
            }
          }
        }
      }
      if bytes.len() <= max_bytes {
        let detected = detect_mime_from_magic(&bytes).map(ToString::to_string);
        return Some((bytes, detected));
      }
      None
    };

    for cand_rel in &cand_paths {
      let encoded_rel = cand_rel
        .split('/')
        .filter(|seg| !seg.is_empty())
        .map(percent_encode_path_segment)
        .collect::<Vec<_>>()
        .join("/");
      if encoded_rel.is_empty() {
        continue;
      }
      let raw_endpoint = format!("/fs/raw/{encoded_rel}");
      let abs_fs_path = format!("/{cand_rel}");

      match self
        .unary_raw(SERVICE_DAEMON, "GET", &raw_endpoint, &[], Duration::from_secs(15))
        .await
      {
        Ok((st, bytes)) if (200..300).contains(&st) => {
          let len = bytes.len();
          if let Some(res) = extract_payload_bytes(bytes) {
            eprintln!("[muse-media] fetched GET {} ({} bytes)", raw_endpoint, res.0.len());
            return Some(res);
          }
          eprintln!("[muse-media] GET {} returned {} empty/oversize ({} bytes)", raw_endpoint, st, len);
        }
        Ok((st, _)) => eprintln!("[muse-media] GET {} HTTP {}", raw_endpoint, st),
        Err(err) => eprintln!("[muse-media] GET {} err: {}", raw_endpoint, err),
      }

      for candidate_path in [&abs_fs_path, cand_rel] {
        let read_body = serde_json::json!({ "path": candidate_path }).to_string();
        match self
          .unary_raw(
            SERVICE_DAEMON,
            "POST",
            "/fs/read",
            read_body.as_bytes(),
            Duration::from_secs(15),
          )
          .await
        {
          Ok((st, bytes)) if (200..300).contains(&st) => {
            if let Some(res) = extract_payload_bytes(bytes) {
              eprintln!("[muse-media] fetched POST /fs/read {} ({} bytes)", candidate_path, res.0.len());
              return Some(res);
            }
          }
          Ok((st, _)) => eprintln!("[muse-media] POST /fs/read {} HTTP {}", candidate_path, st),
          Err(err) => eprintln!("[muse-media] POST /fs/read {} err: {}", candidate_path, err),
        }
      }

      if allow_thumbnail {
        let thumb_endpoint = format!("/fs/thumbnail/{encoded_rel}");
        if let Ok((st, bytes)) = self
          .unary_raw(SERVICE_DAEMON, "GET", &thumb_endpoint, &[], Duration::from_secs(12))
          .await
        {
          if (200..300).contains(&st) {
            if let Some(res) = extract_payload_bytes(bytes) {
              eprintln!("[muse-media] fetched GET {} ({} bytes)", thumb_endpoint, res.0.len());
              return Some(res);
            }
          }
        }
      }
    }

    None
  }

  async fn fetch_all_pending_approvals(&mut self) -> Vec<DirectApprovalRequest> {
    let val = match self
      .unary_json(SERVICE_SENTINEL, "GET", "/approvals", &[], Duration::from_secs(8))
      .await
    {
      Ok((status, val)) if (200..300).contains(&status) => val,
      Ok((status, val)) => {
        eprintln!("[muse-approval] GET /approvals HTTP {}: {}", status, val);
        return Vec::new();
      }
      Err(err) => {
        eprintln!("[muse-approval] GET /approvals err: {}", err);
        return Vec::new();
      }
    };
    let Some(arr) = val
      .get("pending_approvals")
      .or_else(|| val.get("pending"))
      .or_else(|| val.get("approvals"))
      .or_else(|| val.get("items"))
      .or_else(|| {
        val.get("data").and_then(|d| {
          d.get("pending_approvals")
            .or_else(|| d.get("pending"))
            .or_else(|| d.get("approvals"))
        })
      })
      .and_then(|v| v.as_array())
      .or_else(|| val.as_array())
    else {
      return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
      let st = item
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("pending")
        .trim()
        .to_ascii_lowercase();
      if !matches!(
        st.as_str(),
        "" | "pending" | "waiting" | "awaiting_decision" | "open"
      ) {
        continue;
      }
      let aid = item
        .get("approval_id")
        .or_else(|| item.get("approvalId"))
        .or_else(|| item.get("id"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
      if aid.is_empty() {
        continue;
      }
      out.push(build_muse_approval_request(item, aid));
    }
    out
  }

  async fn fetch_pending_approval(
    &mut self,
    ignored_ids: &HashSet<String>,
  ) -> Option<DirectApprovalRequest> {
    self
      .fetch_all_pending_approvals()
      .await
      .into_iter()
      .find(|req| !ignored_ids.contains(&req.approval_id))
  }

  async fn fetch_pending_approval_with_retry(
    &mut self,
    ignored_ids: &HashSet<String>,
    retry_delay: Duration,
  ) -> Option<DirectApprovalRequest> {
    if let Some(ap) = self.fetch_pending_approval(ignored_ids).await {
      return Some(ap);
    }
    tokio::time::sleep(retry_delay).await;
    self.fetch_pending_approval(ignored_ids).await
  }

  async fn decide_approval(
    &mut self,
    approval_id: &str,
    raw_decision: &str,
    expected_message_revision: Option<i64>,
    allow_always_scope: Option<&str>,
    timeout: Duration,
  ) -> Result<(u64, Value), String> {
    let clean_aid = approval_id.trim();
    if clean_aid.is_empty()
      || clean_aid.contains('/')
      || clean_aid.contains('?')
      || clean_aid.contains('#')
      || clean_aid.contains('\\')
      || clean_aid.contains("..")
    {
      return Err("Invalid Muse approval ID format".to_string());
    }
    let clean_decision = match raw_decision.trim().to_ascii_lowercase().as_str() {
      "allow" | "approve" | "approve_once" | "allow_this_time" => "allow_once".to_string(),
      "allow_always_scoped" => "allow_always".to_string(),
      other => other.to_string(),
    };
    let mut decide_body = serde_json::json!({
      "approval_id": clean_aid,
      "decision": clean_decision,
      "notification_channel": "ui",
    });
    if clean_decision == "allow_always" || clean_decision == "deny_always" {
      let scope = allow_always_scope
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("destination_domain");
      decide_body["always_scope"] = Value::from(scope);
      if clean_decision == "allow_always" {
        decide_body["allow_always_scope"] = Value::from(scope);
      }
    }
    if let Some(rev) = expected_message_revision {
      decide_body["expected_message_revision"] = Value::from(rev);
    }
    let decide_path = format!("/approvals/{clean_aid}/decide");
    self
      .unary_json(
        SERVICE_SENTINEL,
        "POST",
        &decide_path,
        decide_body.to_string().as_bytes(),
        timeout,
      )
      .await
  }
}

fn map_muse_decision_option(raw: &str) -> DirectApprovalOption {
  let clean = raw.trim().to_ascii_lowercase();
  let (label, wire_decision, destructive) = match clean.as_str() {
    "allow" => ("Allow", "allow".to_string(), false),
    "allow_once" => ("Allow once", "allow_once".to_string(), false),
    "allow_session" => ("Allow for this task", "allow_session".to_string(), false),
    "allow_always" | "allow_always_scoped" => ("Always allow", "allow_always".to_string(), false),
    "deny" => ("Deny", "deny".to_string(), true),
    "deny_always" => ("Always deny", "deny_always".to_string(), true),
    _ => (raw.trim(), clean.clone(), clean.contains("deny")),
  };
  DirectApprovalOption {
    label: label.to_string(),
    decision: wire_decision,
    destructive,
  }
}

fn build_muse_approval_request(item: &Value, approval_id: String) -> DirectApprovalRequest {
  let display = item.get("display");
  let title = display
    .and_then(|d| d.get("title").or_else(|| d.get("heading")).or_else(|| d.get("label")))
    .or_else(|| item.get("title"))
    .and_then(|v| v.as_str())
    .map(str::trim)
    .filter(|s| !s.is_empty());
  let desc = display
    .and_then(|d| d.get("summary").or_else(|| d.get("description")).or_else(|| d.get("subtitle")))
    .or_else(|| item.get("summary"))
    .or_else(|| item.get("description"))
    .or_else(|| item.get("command"))
    .or_else(|| item.get("destination"))
    .or_else(|| item.get("connector_slug"))
    .and_then(|v| v.as_str())
    .map(str::trim)
    .filter(|s| !s.is_empty());

  let summary = match (title, desc) {
    (Some(t), Some(d)) if t != d => format!("{t}: {d}"),
    (Some(t), _) => t.to_string(),
    (_, Some(d)) => d.to_string(),
    _ => "Muse requests authorization confirmation".to_string(),
  };

  let mut options = Vec::new();
  let mut resolved_scope: Option<String> = None;
  let raw_opts = item
    .get("decision_options")
    .and_then(|v| v.as_array())
    .or_else(|| {
      item
        .get("server_presentation")
        .and_then(|sp| sp.get("decision_options"))
        .and_then(|v| v.as_array())
    });
  if let Some(arr) = raw_opts {
    for opt in arr {
      if let Some(kind) = opt
        .as_str()
        .or_else(|| {
          opt
            .get("kind")
            .or_else(|| opt.get("decision"))
            .or_else(|| opt.get("value"))
            .or_else(|| opt.get("id"))
            .and_then(|k| k.as_str())
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
      {
        let kind_low = kind.to_ascii_lowercase();
        let is_allow_always = kind_low.contains("allow") && kind_low.contains("always");
        if is_allow_always && resolved_scope.is_none() {
          resolved_scope = opt
            .get("label")
            .and_then(|l| l.get("scope"))
            .and_then(|s| s.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        }
        options.push(map_muse_decision_option(kind));
      }
    }
  }
  if options.is_empty() {
    options.push(map_muse_decision_option("allow_once"));
    options.push(map_muse_decision_option("deny"));
  }

  let allow_always_scope = resolved_scope
    .or_else(|| {
      item
        .get("always_scope")
        .or_else(|| item.get("allow_always_scope"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
    })
    .or_else(|| {
      let space_grant = item
        .get("space_reader_grant_eligible")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
      let has_connector = item
        .get("connector_slug")
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().is_empty());
      if space_grant || has_connector {
        Some("entity".to_string())
      } else {
        Some("destination_domain".to_string())
      }
    });

  let message_revision = item
    .get("message_revision")
    .or_else(|| item.get("expected_message_revision"))
    .and_then(|v| v.as_i64());

  let hint_parts: Vec<&str> = ["approval_type", "tool_name", "action_type"]
    .into_iter()
    .filter_map(|k| item.get(k).and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()))
    .collect();
  let display_hint = if hint_parts.is_empty() {
    None
  } else {
    Some(hint_parts.join(" | "))
  };

  let clean_session_id = item
    .get("session_id")
    .or_else(|| item.get("conversation_id"))
    .and_then(|v| v.as_str())
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .map(ToString::to_string);
  DirectApprovalRequest {
    provider: "muse".to_string(),
    approval_id,
    conversation_id: clean_session_id,
    dispatch_id: None,
    display_hint,
    message_revision,
    allow_always_scope,
    input_mode: None,
    input_placeholder: None,
    summary,
    options,
  }
}

fn build_muse_upload_rel_path(filename: &str, idx: usize) -> String {
  let clean = filename.trim();
  let (stem, ext) = match clean.rfind('.') {
    Some(pos) if pos > 0 => (&clean[..pos], &clean[pos..]),
    _ => (clean, ""),
  };
  let safe_stem: String = stem
    .chars()
    .map(|c| {
      if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
        c
      } else {
        '_'
      }
    })
    .take(48)
    .collect();
  let safe_stem = if safe_stem.is_empty() { "file" } else { &safe_stem };
  let safe_ext: String = ext
    .chars()
    .filter(|c| c.is_ascii_alphanumeric() || *c == '.')
    .take(16)
    .collect();
  let tag = &Uuid::new_v4().simple().to_string()[..6];
  format!("workspace/user/files/{safe_stem}_{idx}_{tag}{safe_ext}")
}

fn format_muse_fs_error_detail(resp: &Value) -> String {
  if resp.is_null() {
    return String::new();
  }
  let raw = resp
    .get("error")
    .or_else(|| resp.get("message"))
    .or_else(|| resp.get("detail"))
    .or_else(|| resp.get("msg"))
    .and_then(|v| v.as_str())
    .filter(|s| !s.trim().is_empty())
    .map(ToString::to_string)
    .or_else(|| resp.as_str().filter(|s| !s.trim().is_empty()).map(ToString::to_string))
    .unwrap_or_else(|| resp.to_string());
  raw
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
    .chars()
    .take(180)
    .collect()
}

async fn send_muse_fs_write(
  conn: &mut MuseNoiseConn,
  path: &str,
  data_b64: &str,
  overwrite: bool,
  append: bool,
  create_parent: bool,
  timeout: Duration,
) -> Result<(u64, Value), String> {
  let write_body = serde_json::json!({
    "path": path,
    "data_base64": data_b64,
    "overwrite": overwrite,
    "append": append,
    "create_parent": create_parent,
  })
  .to_string();
  conn
    .unary_json(
      SERVICE_DAEMON,
      "POST",
      "/fs/write",
      write_body.as_bytes(),
      timeout,
    )
    .await
}

async fn upload_muse_chunked_bytes(
  conn: &mut MuseNoiseConn,
  rel_path: &str,
  filename: &str,
  raw_bytes: &[u8],
) -> Result<(), String> {
  let mut write_path = format!("/{rel_path}");
  if raw_bytes.is_empty() {
    let (mut st, mut resp) = send_muse_fs_write(
      conn,
      &write_path,
      "",
      true,
      false,
      true,
      Duration::from_secs(20),
    )
    .await?;
    if st == 400 {
      let (retry_st, retry_resp) = send_muse_fs_write(
        conn,
        rel_path,
        "",
        true,
        false,
        true,
        Duration::from_secs(20),
      )
      .await?;
      st = retry_st;
      resp = retry_resp;
    }
    if !(200..300).contains(&st) {
      let detail = format_muse_fs_error_detail(&resp);
      return Err(if detail.is_empty() {
        format!("Muse writing empty file {filename} returned HTTP {st}")
      } else {
        format!("Muse writing empty file {filename} returned HTTP {st}: {detail}")
      });
    }
    return Ok(());
  }

  let mut need_single_write_fallback = false;
  let mut last_append_err: Option<(u64, Value)> = None;
  for (c_idx, chunk) in raw_bytes.chunks(MUSE_FS_CHUNK_BYTES).enumerate() {
    let chunk_b64 = base64::engine::general_purpose::STANDARD.encode(chunk);
    let (mut st, mut resp) = send_muse_fs_write(
      conn,
      &write_path,
      &chunk_b64,
      c_idx == 0,
      c_idx > 0,
      c_idx == 0,
      Duration::from_secs(30),
    )
    .await?;
    if st == 400 && c_idx == 0 && write_path != rel_path {
      let (retry_st, retry_resp) = send_muse_fs_write(
        conn,
        rel_path,
        &chunk_b64,
        true,
        false,
        true,
        Duration::from_secs(30),
      )
      .await?;
      if (200..300).contains(&retry_st) {
        write_path = rel_path.to_string();
      }
      st = retry_st;
      resp = retry_resp;
    }
    if st == 400 && c_idx > 0 {
      last_append_err = Some((st, resp));
      need_single_write_fallback = true;
      break;
    }
    if !(200..300).contains(&st) {
      let detail = format_muse_fs_error_detail(&resp);
      return Err(if detail.is_empty() {
        format!("Muse chunked upload of {filename} returned HTTP {st}")
      } else {
        format!("Muse chunked upload of {filename} returned HTTP {st}: {detail}")
      });
    }
  }
  if need_single_write_fallback {
    if raw_bytes.len() > MUSE_SINGLE_WRITE_FALLBACK_MAX {
      let (st, resp) = last_append_err.unwrap_or((400, Value::Null));
      let detail = format_muse_fs_error_detail(&resp);
      return Err(if detail.is_empty() {
        format!("Muse chunked append upload of {filename} returned HTTP {st}")
      } else {
        format!("Muse chunked append upload of {filename} returned HTTP {st}: {detail}")
      });
    }
    let full_b64 = base64::engine::general_purpose::STANDARD.encode(raw_bytes);
    let (mut st, mut resp) = send_muse_fs_write(
      conn,
      &write_path,
      &full_b64,
      true,
      false,
      true,
      Duration::from_secs(45),
    )
    .await?;
    if st == 400 && write_path != rel_path {
      let (retry_st, retry_resp) = send_muse_fs_write(
        conn,
        rel_path,
        &full_b64,
        true,
        false,
        true,
        Duration::from_secs(45),
      )
      .await?;
      st = retry_st;
      resp = retry_resp;
    }
    if !(200..300).contains(&st) {
      let detail = format_muse_fs_error_detail(&resp);
      return Err(if detail.is_empty() {
        format!("Muse upload of {filename} returned HTTP {st}")
      } else {
        format!("Muse upload of {filename} returned HTTP {st}: {detail}")
      });
    }
  }
  Ok(())
}

#[cfg(desktop)]
async fn upload_muse_local_file(
  conn: &mut MuseNoiseConn,
  rel_path: &str,
  filename: &str,
  local_path: &str,
) -> Result<(), String> {
  use std::io::Read as _;
  let meta = std::fs::metadata(local_path)
    .map_err(|e| format!("Could not read local attachment {filename}: {e}"))?;
  if !meta.is_file() {
    return Err(format!("Local attachment {filename} is not a regular file"));
  }
  if meta.len() > MUSE_MAX_LOCAL_STREAM_BYTES {
    return Err(format!("Local attachment {filename} exceeds the 200MB upload limit"));
  }
  if meta.len() == 0 {
    return upload_muse_chunked_bytes(conn, rel_path, filename, &[]).await;
  }
  let mut file = std::fs::File::open(local_path)
    .map_err(|e| format!("Failed to open local attachment {filename}: {e}"))?;
  let mut write_path = format!("/{rel_path}");
  let mut buf = vec![0u8; MUSE_FS_CHUNK_BYTES];
  let mut c_idx = 0usize;
  loop {
    let n = file
      .read(&mut buf)
      .map_err(|e| format!("Failed to read local attachment {filename}: {e}"))?;
    if n == 0 {
      break;
    }
    let chunk_b64 = base64::engine::general_purpose::STANDARD.encode(&buf[..n]);
    let (mut st, mut resp) = send_muse_fs_write(
      conn,
      &write_path,
      &chunk_b64,
      c_idx == 0,
      c_idx > 0,
      c_idx == 0,
      Duration::from_secs(30),
    )
    .await?;
    if st == 400 && c_idx == 0 && write_path != rel_path {
      let (retry_st, retry_resp) = send_muse_fs_write(
        conn,
        rel_path,
        &chunk_b64,
        true,
        false,
        true,
        Duration::from_secs(30),
      )
      .await?;
      if (200..300).contains(&retry_st) {
        write_path = rel_path.to_string();
      }
      st = retry_st;
      resp = retry_resp;
    }
    if !(200..300).contains(&st) {
      let detail = format_muse_fs_error_detail(&resp);
      return Err(if detail.is_empty() {
        format!("Muse chunked upload of local file “{filename}” returned HTTP {st}")
      } else {
        format!("Muse chunked upload of local file “{filename}” returned HTTP {st}: {detail}")
      });
    }
    c_idx += 1;
  }
  Ok(())
}

async fn upload_muse_attachments(
  conn: &mut MuseNoiseConn,
  attachments: &[DirectUploadAttachment],
) -> Result<Vec<Value>, String> {
  let mut items = Vec::with_capacity(attachments.len());
  let mut inline_image_bytes: usize = 0;
  for (idx, att) in attachments.iter().enumerate() {
    let mime = if att.mime_type.trim().is_empty() {
      "application/octet-stream"
    } else {
      att.mime_type.trim()
    };
    let rel_path = build_muse_upload_rel_path(&att.name, idx);

    if att.data_base64.trim().is_empty() {
      if let Some(local_p) = att.local_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        #[cfg(desktop)]
        {
          upload_muse_local_file(conn, &rel_path, &att.name, local_p).await?;
          items.push(serde_json::json!({
            "type": "file_ref",
            "mime_type": mime,
            "path": rel_path,
            "filename": att.name,
          }));
          continue;
        }
        #[cfg(not(desktop))]
        {
          let _ = local_p;
          return Err(format!("Mobile cannot read a local-path attachment directly: “{}”", att.name));
        }
      }
    }

    let raw_bytes = base64::engine::general_purpose::STANDARD
      .decode(att.data_base64.trim())
      .map_err(|e| format!("Failed to decode attachment “{}”: {e}", att.name))?;
    if mime.starts_with("image/")
      && !raw_bytes.is_empty()
      && raw_bytes.len() <= MUSE_INLINE_SINGLE_IMAGE_MAX
      && inline_image_bytes.saturating_add(raw_bytes.len()) <= MUSE_INLINE_TOTAL_IMAGE_MAX
    {
      inline_image_bytes = inline_image_bytes.saturating_add(raw_bytes.len());
      items.push(serde_json::json!({
        "type": "image",
        "mime_type": mime,
        "data_base64": att.data_base64.trim(),
        "filename": att.name,
      }));
      continue;
    }

    upload_muse_chunked_bytes(conn, &rel_path, &att.name, &raw_bytes).await?;

    items.push(serde_json::json!({
      "type": "file_ref",
      "mime_type": mime,
      "path": rel_path,
      "filename": att.name,
    }));
  }
  Ok(items)
}

async fn connect_muse_noise(
  client: &reqwest::Client,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
) -> ProtocolOutcome<MuseNoiseConn> {
  let mut connected_ws = None;
  let mut last_ws_err = None;
  for attempt in 0..3 {
    if attempt > 0 {
      tokio::time::sleep(Duration::from_millis(800)).await;
    }
    let creds = match get_cached_or_fetch_creds(client, cookie_header, proxy_url, attempt > 0).await {
      ProtocolOutcome::Ok(c) => c,
      ProtocolOutcome::NeedsAuth(m) => return ProtocolOutcome::NeedsAuth(m),
      ProtocolOutcome::FallbackWebView(m) => return ProtocolOutcome::FallbackWebView(m),
      ProtocolOutcome::NeedsApproval { .. } => unreachable!(),
    };

    let request_id = Uuid::new_v4().hyphenated().to_string();
    let mut ws_url = if attempt == 0 {
      resolve_noise_ws_url(&creds.gateway_url)
    } else {
      url::Url::parse(DEFAULT_MUSE_NOISE_WS).unwrap()
    };
    let Some(ws_host) = ws_url.host_str().map(ToString::to_string) else {
      last_ws_err = Some("Muse gateway address is missing a hostname".to_string());
      continue;
    };
    let ws_port = ws_url.port_or_known_default().unwrap_or(443);
    {
      let mut q = ws_url.query_pairs_mut();
      q.append_pair("vm_id", &creds.vm_id);
      q.append_pair("auth_token", &creds.auth_token);
      if let Some(ref nt) = creds.notary_token {
        q.append_pair("notary_token", nt);
      }
      q.append_pair("app_id", "hatch-web");
      q.append_pair("request_id", &request_id);
    }

    let tcp_stream = match crate::proxy_bridge::connect_proxied_tcp(proxy_url, &ws_host, ws_port).await {
      Ok(s) => s,
      Err(e) => {
        last_ws_err = Some(format!("Failed to establish Muse Noise proxy tunnel: {e}"));
        continue;
      }
    };

    match tokio::time::timeout(
      Duration::from_secs(12),
      tokio_tungstenite::client_async_tls(ws_url.as_str(), tcp_stream),
    )
    .await
    {
      Ok(Ok((ws, _))) => {
        connected_ws = Some(ws);
        break;
      }
      Ok(Err(e)) => {
        last_ws_err = Some(format!("Muse Noise WS connection failed: {e}"));
      }
      Err(_) => {
        last_ws_err = Some("Muse Noise WS connection timed out".to_string());
      }
    }
  }

  let Some(mut ws) = connected_ws else {
    return ProtocolOutcome::FallbackWebView(
      last_ws_err.unwrap_or_else(|| "Muse Noise WS connection failed".to_string()),
    );
  };

  let builder = snow::Builder::new(NOISE_PATTERN.parse().unwrap());
  let keypair = match builder.generate_keypair() {
    Ok(kp) => kp,
    Err(e) => return ProtocolOutcome::FallbackWebView(format!("Failed to generate Noise key: {e}")),
  };
  let mut hs = match builder.local_private_key(&keypair.private).build_initiator() {
    Ok(h) => h,
    Err(e) => return ProtocolOutcome::FallbackWebView(format!("Noise initialization failed: {e}")),
  };

  let mut buf = vec![0u8; 65535];
  let len1 = match hs.write_message(&[], &mut buf) {
    Ok(n) => n,
    Err(e) => return ProtocolOutcome::FallbackWebView(format!("Noise Msg1 failed: {e}")),
  };
  if ws.send(Message::Binary(buf[..len1].to_vec().into())).await.is_err() {
    return ProtocolOutcome::FallbackWebView("Failed to send Muse Noise Msg1".to_string());
  }

  let msg2 = match tokio::time::timeout(Duration::from_secs(15), ws.next()).await {
    Ok(Some(Ok(Message::Binary(b)))) => b,
    _ => return ProtocolOutcome::FallbackWebView("Failed to read Muse Noise Msg2".to_string()),
  };
  let len2 = match hs.read_message(&msg2, &mut buf) {
    Ok(n) => n,
    Err(e) => return ProtocolOutcome::FallbackWebView(format!("Failed to decrypt Noise Msg2: {e}")),
  };
  let payload2 = &buf[..len2];
  if payload2.windows(12).any(|w| w == b"confidential") {
    return ProtocolOutcome::FallbackWebView("Muse CVM confidential instance must go through the web version".to_string());
  }

  let len3 = match hs.write_message(&[], &mut buf) {
    Ok(n) => n,
    Err(e) => return ProtocolOutcome::FallbackWebView(format!("Noise Msg3 failed: {e}")),
  };
  if ws.send(Message::Binary(buf[..len3].to_vec().into())).await.is_err() {
    return ProtocolOutcome::FallbackWebView("Failed to send Muse Noise Msg3".to_string());
  }

  let transport = match hs.into_stateless_transport_mode() {
    Ok(t) => t,
    Err(e) => return ProtocolOutcome::FallbackWebView(format!("Failed to switch Noise transport state: {e}")),
  };

  ProtocolOutcome::Ok(MuseNoiseConn {
    ws,
    transport,
    send_nonce: 0,
    recv_nonce: 0,
    assemblies: HashMap::new(),
    next_stream_id: 2,
    sub_line_buf: String::new(),
    queued_sub_lines: VecDeque::new(),
    ended_stream_ids: HashSet::new(),
    stream_errors: HashMap::new(),
  })
}

fn is_muse_idle_activity(code: &str) -> bool {
  matches!(
    code,
    ""
      | "idle"
      | "ready"
      | "done"
      | "completed"
      | "finished"
      | "stopped"
      | "error"
      | "failed"
      | "available"
      | "standby"
      | "online"
      | "sleeping"
      | "waiting_for_user"
      | "waiting_input"
  )
}

fn is_muse_waiting_activity(code: &str) -> bool {
  matches!(
    code,
    "waiting_for_subagents"
      | "waiting_subagent"
      | "running_tool"
      | "executing"
      | "tool_use"
      | "tool_call"
      | "subagent_running"
  )
}

fn is_muse_active_activity(code: &str) -> bool {
  !code.is_empty() && !is_muse_idle_activity(code)
}

fn is_muse_terminal_tool_event(ev_low: &str) -> bool {
  ["result", "done", "complete", "finish", "end", "error", "fail", "cancel"]
    .iter()
    .any(|kw| ev_low.contains(kw))
}

fn is_muse_subagent_event(ev: &Value, payload: &Value) -> bool {
  for container in [ev, payload] {
    for key in ["stream_lane", "transcript_surface"] {
      if container
        .get(key)
        .and_then(|v| v.as_str())
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("subagent"))
      {
        return true;
      }
    }
  }
  false
}

fn is_muse_approval_activity(code: &str) -> bool {
  let low = code.to_ascii_lowercase();
  low.contains("approv")
    || low.contains("permission")
    || low.contains("consent")
    || low.contains("confirm")
}

fn normalize_muse_daemon_rel_path(raw: &str) -> Option<String> {
  let trimmed = raw.trim();
  if trimmed.is_empty() || trimmed.len() > 4096 || trimmed.contains('\\') || trimmed.contains('\0') {
    return None;
  }
  let mut path_str = if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
    url::Url::parse(trimmed)
      .ok()
      .map(|u| u.path().to_string())?
  } else if let Some(rest) = trimmed.strip_prefix("sandbox://") {
    rest.split(['?', '#']).next().unwrap_or(rest).to_string()
  } else {
    trimmed.split(['?', '#']).next().unwrap_or(trimmed).to_string()
  };
  for marker in ["/fs/raw/", "fs/raw/", "/media/raw/", "media/raw/"] {
    if let Some(pos) = path_str.find(marker) {
      path_str = path_str[pos + marker.len()..].to_string();
      break;
    }
  }
  if let Some(rest) = path_str.strip_prefix("/home/hatch/workspace/") {
    path_str = format!("workspace/{rest}");
  } else if let Some(rest) = path_str.strip_prefix("/home/hatch/") {
    path_str = format!("workspace/{}", rest.trim_start_matches('/'));
  }
  let rel = path_str.trim_start_matches('/').to_string();
  if rel.is_empty() || rel.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
    return None;
  }
  Some(rel)
}

fn parse_muse_transcript(raw: Option<&Value>) -> Option<Value> {
  let val = raw?;
  if val.is_object() {
    Some(val.clone())
  } else if let Some(s) = val.as_str() {
    serde_json::from_str::<Value>(s).ok().filter(|v| v.is_object())
  } else {
    None
  }
}

fn muse_message_done_has_pending_work(payload: &Value) -> bool {
  let stop_reason = payload
    .get("stop_reason")
    .or_else(|| payload.get("finish_reason"))
    .and_then(|v| v.as_str())
    .map(|s| s.trim().to_ascii_lowercase())
    .unwrap_or_default();
  if matches!(
    stop_reason.as_str(),
    "tool_use" | "tool_calls" | "requires_action" | "approval"
  ) {
    return true;
  }
  let status = payload
    .get("status")
    .and_then(|v| v.as_str())
    .map(|s| s.trim().to_ascii_lowercase())
    .unwrap_or_default();
  if matches!(
    status.as_str(),
    "waiting_approval" | "pending_approval" | "in_progress" | "running"
  ) {
    return true;
  }
  if payload
    .get("actions")
    .and_then(|v| v.as_array())
    .is_some_and(|a| !a.is_empty())
  {
    return true;
  }
  if payload
    .get("background_job_id")
    .and_then(|v| v.as_str())
    .is_some_and(|s| !s.trim().is_empty())
    || payload
      .get("is_background")
      .and_then(|v| v.as_bool())
      .unwrap_or(false)
  {
    return true;
  }
  if payload
    .get("placeholders")
    .and_then(|v| v.as_array())
    .is_some_and(|arr| {
      arr.iter().any(|p| {
        let pstatus = p
          .get("status")
          .and_then(|v| v.as_str())
          .unwrap_or("")
          .trim()
          .to_ascii_lowercase();
        p.get("resolved").and_then(|v| v.as_bool()) == Some(false)
          || matches!(
            pstatus.as_str(),
            "pending" | "running" | "in_progress" | "generating" | "loading"
          )
      })
    })
  {
    return true;
  }
  if let Some(transcript) = parse_muse_transcript(payload.get("transcript")) {
    if let Some(msgs) = transcript.get("messages").and_then(|m| m.as_array()) {
      for m in msgs.iter().rev() {
        if m.get("role").and_then(|r| r.as_str()) == Some("assistant") {
          if let Some(parts) = m.get("content").and_then(|c| c.as_array()) {
            if parts.iter().any(|p| {
              let ptype = p
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
              let pstatus = p
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
              if matches!(
                ptype.as_str(),
                "approval" | "permission" | "egress_approval"
              ) {
                return true;
              }
              if matches!(ptype.as_str(), "tool_use" | "tool_call" | "sub_agent") {
                let has_result = p.get("result").is_some_and(|v| !v.is_null());
                let is_terminal_status = matches!(
                  pstatus.as_str(),
                  "completed" | "done" | "succeeded" | "success" | "failed" | "error" | "cancelled"
                );
                let explicit_pending =
                  matches!(pstatus.as_str(), "running" | "pending" | "in_progress");
                return explicit_pending || (!has_result && !is_terminal_status);
              }
              false
            }) {
              return true;
            }
          }
          break;
        }
      }
    }
  }
  false
}

fn percent_encode_path_segment(input: &str) -> String {
  let mut out = String::with_capacity(input.len());
  for b in input.as_bytes() {
    match b {
      b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
      _ => {
        out.push('%');
        out.push_str(&format!("{b:02X}"));
      }
    }
  }
  out
}

fn detect_mime_from_magic(bytes: &[u8]) -> Option<&'static str> {
  if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
    Some("image/png")
  } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
    Some("image/jpeg")
  } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
    Some("image/webp")
  } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
    Some("image/gif")
  } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
    Some("video/mp4")
  } else if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
    Some("video/webm")
  } else if bytes.starts_with(b"ID3") || (bytes.len() >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0) {
    Some("audio/mpeg")
  } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
    Some("audio/wav")
  } else if bytes.starts_with(b"OggS") {
    Some("audio/ogg")
  } else if bytes.starts_with(b"%PDF-") {
    Some("application/pdf")
  } else {
    None
  }
}

#[derive(Debug, Clone)]
enum MuseMediaSource {
  DataUrl(String),
  DaemonPath(String),
  HttpUrl(String),
}

#[derive(Debug, Clone)]
struct MuseMediaCandidate {
  dedup_key: String,
  kind: String,
  mime_type: Option<String>,
  name: Option<String>,
  source: MuseMediaSource,
  fallback_http_url: Option<String>,
}

fn non_empty_json_str(v: Option<&Value>) -> Option<String> {
  v.and_then(|val| val.as_str())
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .map(ToString::to_string)
}

fn infer_mime_from_ext(name_or_path: &str) -> Option<&'static str> {
  let clean = name_or_path.split(['?', '#']).next().unwrap_or(name_or_path);
  let ext = clean.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())?;
  match ext.as_str() {
    "png" => Some("image/png"),
    "jpg" | "jpeg" => Some("image/jpeg"),
    "webp" => Some("image/webp"),
    "gif" => Some("image/gif"),
    "svg" => Some("image/svg+xml"),
    "mp4" | "m4v" => Some("video/mp4"),
    "webm" => Some("video/webm"),
    "mov" => Some("video/quicktime"),
    "mp3" => Some("audio/mpeg"),
    "wav" => Some("audio/wav"),
    "ogg" => Some("audio/ogg"),
    "m4a" => Some("audio/mp4"),
    "pdf" => Some("application/pdf"),
    _ => None,
  }
}

fn is_muse_daemon_ref_str(raw: &str) -> bool {
  raw.starts_with("sandbox://")
    || raw.contains("/fs/raw/")
    || raw.contains("/media/raw/")
    || raw.starts_with("/home/hatch/")
    || raw.starts_with("workspace/")
    || (raw.starts_with('/') && !raw.starts_with("//"))
}

fn push_or_update_muse_candidate(
  out: &mut Vec<MuseMediaCandidate>,
  seen: &mut HashMap<String, usize>,
  cand: MuseMediaCandidate,
) {
  if let Some(&idx) = seen.get(&cand.dedup_key) {
    let existing = &mut out[idx];
    if existing.fallback_http_url.is_none() {
      existing.fallback_http_url = cand.fallback_http_url;
    }
    if existing.mime_type.is_none() {
      existing.mime_type = cand.mime_type;
    }
    if existing.name.is_none() {
      existing.name = cand.name;
    }
    if existing.kind == "file" && cand.kind != "file" {
      existing.kind = cand.kind;
    }
    return;
  }
  seen.insert(cand.dedup_key.clone(), out.len());
  out.push(cand);
}

fn push_daemon_candidate_from_path_with_fallback(
  out: &mut Vec<MuseMediaCandidate>,
  seen: &mut HashMap<String, usize>,
  raw_path: &str,
  hinted_type: Option<&str>,
  hinted_mime: Option<&str>,
  hinted_name: Option<&str>,
  fallback_http_url: Option<String>,
) {
  let Some(rel) = normalize_muse_daemon_rel_path(raw_path) else {
    return;
  };
  let mime = hinted_mime
    .map(ToString::to_string)
    .or_else(|| infer_mime_from_ext(&rel).map(ToString::to_string));
  let inferred = classify_media_kind(&rel, mime.as_deref(), hinted_name);
  let kind = if inferred == "file" {
    match hinted_type.map(|s| s.to_ascii_lowercase()).as_deref() {
      Some("image") | Some("media") => "image",
      Some("video") => "video",
      Some("audio") => "audio",
      _ => inferred,
    }
  } else {
    inferred
  }
  .to_string();
  let dedup_key = format!("daemon:{rel}");
  push_or_update_muse_candidate(
    out,
    seen,
    MuseMediaCandidate {
      dedup_key,
      kind,
      mime_type: mime,
      name: hinted_name
        .map(ToString::to_string)
        .or_else(|| rel.rsplit('/').next().filter(|s| !s.is_empty()).map(ToString::to_string)),
      source: MuseMediaSource::DaemonPath(rel),
      fallback_http_url,
    },
  );
}

fn push_daemon_candidate_from_path(
  out: &mut Vec<MuseMediaCandidate>,
  seen: &mut HashMap<String, usize>,
  raw_path: &str,
  hinted_type: Option<&str>,
  hinted_mime: Option<&str>,
  hinted_name: Option<&str>,
) {
  push_daemon_candidate_from_path_with_fallback(
    out,
    seen,
    raw_path,
    hinted_type,
    hinted_mime,
    hinted_name,
    None,
  );
}

fn parse_maybe_json_value(v: &Value) -> Option<Value> {
  match v {
    Value::Object(_) | Value::Array(_) => Some(v.clone()),
    Value::String(s) => {
      let t = s.trim();
      if t.starts_with('{') || t.starts_with('[') {
        serde_json::from_str::<Value>(t).ok()
      } else {
        None
      }
    }
    _ => None,
  }
}

fn extract_variants_from_media_obj(v: &Value) -> (Option<String>, Option<String>, Option<String>) {
  let Some(parsed) = parse_maybe_json_value(v) else {
    return (None, None, None);
  };
  let Some(obj) = parsed.as_object() else {
    return (None, None, None);
  };
  if let Some(inner_media) = obj.get("media") {
    let inner = extract_variants_from_media_obj(inner_media);
    if inner.0.is_some() {
      return inner;
    }
  }
  let mime = non_empty_json_str(
    obj
      .get("mime_type")
      .or_else(|| obj.get("media_type"))
      .or_else(|| obj.get("content_type"))
      .or_else(|| obj.get("mimeType")),
  );
  let path_hint = non_empty_json_str(obj.get("path"));
  let best_url = obj.get("variants").and_then(|var| {
    non_empty_json_str(var.get("original"))
      .or_else(|| non_empty_json_str(var.get("thumbnail")))
      .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
  });
  (best_url, mime, path_hint)
}

fn extract_variants_for_node(map: &serde_json::Map<String, Value>) -> (Option<String>, Option<String>, Option<String>) {
  if let Some(var) = map.get("variants") {
    if let Some(u) = non_empty_json_str(var.get("original"))
      .or_else(|| non_empty_json_str(var.get("thumbnail")))
      .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
    {
      return (Some(u), None, None);
    }
  }
  for k in ["media", "metadata"] {
    if let Some(child) = map.get(k) {
      let res = extract_variants_from_media_obj(child);
      if res.0.is_some() {
        return res;
      }
    }
  }
  (None, None, None)
}

fn extract_media_paths_from_metadata_output(
  val: &Value,
  out: &mut Vec<MuseMediaCandidate>,
  seen: &mut HashMap<String, usize>,
  depth: u8,
) {
  if depth > 3 {
    return;
  }
  let parsed_owned;
  let obj = if val.is_object() {
    val
  } else if let Some(s) = val.as_str() {
    let Ok(v) = serde_json::from_str::<Value>(s) else {
      return;
    };
    parsed_owned = v;
    if !parsed_owned.is_object() {
      return;
    }
    &parsed_owned
  } else {
    return;
  };

  let mtype = obj
    .get("media_type")
    .and_then(|v| v.as_str())
    .unwrap_or("image");
  if let Some(arr) = obj.get("media_paths").and_then(|v| v.as_array()) {
    for item in arr {
      if let Some(p) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        push_daemon_candidate_from_path(out, seen, p, Some(mtype), None, None);
      }
    }
  }
  for k in ["output", "stdout"] {
    if let Some(child) = obj.get(k) {
      extract_media_paths_from_metadata_output(child, out, seen, depth + 1);
    }
  }
}

fn is_hex16_image_filename(segment: &str) -> Option<(String, String)> {
  let clean = segment.trim();
  if clean.is_empty() || clean.contains(char::is_whitespace) || clean.contains(']') || clean.contains('[') {
    return None;
  }
  let base = clean.rsplit('/').next().unwrap_or(clean);
  let (stem, ext) = base.rsplit_once('.')?;
  let ext_low = ext.to_ascii_lowercase();
  if !matches!(
    ext_low.as_str(),
    "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "heif" | "avif" | "svg"
  ) {
    return None;
  }
  if stem.len() >= 16 && stem.bytes().all(|b| b.is_ascii_hexdigit()) {
    let short = format!("{}.{}", &stem[..8], ext_low);
    return Some((clean.to_string(), short));
  }
  None
}

fn parse_muse_bracket_tag(inner: &str) -> Option<MuseMediaCandidate> {
  let trimmed = inner.trim();
  if trimmed.len() < 4 {
    return None;
  }
  let low = trimmed.to_ascii_lowercase();
  if low.starts_with("image:") {
    let rest = trimmed[6..].trim();
    let mut parts = rest.split_whitespace();
    let mime = parts.next()?.trim();
    let path_str = parts.next()?.trim();
    if !mime.to_ascii_lowercase().starts_with("image/") || path_str.is_empty() {
      return None;
    }
    if path_str.starts_with("https://") || path_str.starts_with("http://") {
      return Some(MuseMediaCandidate {
        dedup_key: format!("url:{path_str}"),
        kind: "image".to_string(),
        mime_type: Some(mime.to_string()),
        name: path_str.rsplit('/').next().map(ToString::to_string),
        source: MuseMediaSource::HttpUrl(path_str.to_string()),
        fallback_http_url: None,
      });
    }
    let rel = normalize_muse_daemon_rel_path(path_str)?;
    let name = is_hex16_image_filename(&rel)
      .map(|(_, short)| short)
      .or_else(|| rel.rsplit('/').next().filter(|s| !s.is_empty()).map(ToString::to_string));
    return Some(MuseMediaCandidate {
      dedup_key: format!("daemon:{rel}"),
      kind: "image".to_string(),
      mime_type: Some(mime.to_string()),
      name,
      source: MuseMediaSource::DaemonPath(rel),
      fallback_http_url: None,
    });
  }
  if low.starts_with("file:") {
    let rest = trimmed[5..].trim();
    let mut parts = rest.split_whitespace();
    let mime = parts.next()?.trim();
    let path_str = parts.next()?.trim();
    if path_str.is_empty() {
      return None;
    }
    let kind = classify_media_kind(path_str, Some(mime), None).to_string();
    if path_str.starts_with("https://") || path_str.starts_with("http://") {
      return Some(MuseMediaCandidate {
        dedup_key: format!("url:{path_str}"),
        kind,
        mime_type: Some(mime.to_string()),
        name: path_str.rsplit('/').next().map(ToString::to_string),
        source: MuseMediaSource::HttpUrl(path_str.to_string()),
        fallback_http_url: None,
      });
    }
    let rel = normalize_muse_daemon_rel_path(path_str)?;
    return Some(MuseMediaCandidate {
      dedup_key: format!("daemon:{rel}"),
      kind,
      mime_type: Some(mime.to_string()),
      name: rel.rsplit('/').next().filter(|s| !s.is_empty()).map(ToString::to_string),
      source: MuseMediaSource::DaemonPath(rel),
      fallback_http_url: None,
    });
  }
  if let Some((path_str, short_name)) = is_hex16_image_filename(trimmed) {
    let rel = normalize_muse_daemon_rel_path(&path_str)?;
    let mime = infer_mime_from_ext(&rel).unwrap_or("image/png").to_string();
    return Some(MuseMediaCandidate {
      dedup_key: format!("daemon:{rel}"),
      kind: "image".to_string(),
      mime_type: Some(mime),
      name: Some(short_name),
      source: MuseMediaSource::DaemonPath(rel),
      fallback_http_url: None,
    });
  }
  None
}

fn collect_muse_bracket_media_tags(text: &str) -> Vec<MuseMediaCandidate> {
  let mut out = Vec::new();
  let mut seen: HashMap<String, usize> = HashMap::new();
  let bytes = text.as_bytes();
  let mut i = 0usize;
  while i < bytes.len() {
    if bytes[i] == b'[' && (i == 0 || bytes[i - 1] != b'!') {
      if let Some(rel_end) = text[i + 1..].find(']') {
        let end = i + 1 + rel_end;
        let inner = &text[i + 1..end];
        let followed_by_paren = bytes.get(end + 1).copied() == Some(b'(');
        if !followed_by_paren && !inner.contains('\n') && !inner.contains('[') {
          if let Some(cand) = parse_muse_bracket_tag(inner) {
            push_or_update_muse_candidate(&mut out, &mut seen, cand);
            i = end + 1;
            continue;
          }
        }
      }
    }
    if let Some(ch) = text[i..].chars().next() {
      i += ch.len_utf8();
    } else {
      break;
    }
  }
  out
}

fn collect_muse_media_recursive(
  node: &Value,
  depth: usize,
  out: &mut Vec<MuseMediaCandidate>,
  seen: &mut HashMap<String, usize>,
) {
  if depth > 16 || out.len() >= 32 {
    return;
  }
  match node {
    Value::Array(arr) => {
      for item in arr {
        collect_muse_media_recursive(item, depth + 1, out, seen);
      }
    }
    Value::Object(map) => {
      let ptype = non_empty_json_str(map.get("type"))
        .or_else(|| non_empty_json_str(map.get("kind")))
        .unwrap_or_default()
        .to_ascii_lowercase();
      let (variant_url, variant_mime, variant_path) = extract_variants_for_node(map);
      let mime = non_empty_json_str(
        map
          .get("mime_type")
          .or_else(|| map.get("media_type"))
          .or_else(|| map.get("content_type"))
          .or_else(|| map.get("mimeType")),
      )
      .or(variant_mime);
      let name = non_empty_json_str(
        map
          .get("filename")
          .or_else(|| map.get("file_name"))
          .or_else(|| map.get("name"))
          .or_else(|| map.get("title"))
          .or_else(|| map.get("alt"))
          .or_else(|| map.get("label")),
      );

      if ptype == "tool_call" {
        if let Some(res_val) = map.get("result") {
          if let Some(meta_raw) = res_val.get("metadata") {
            let meta_owned = parse_maybe_json_value(meta_raw);
            let meta_ref = meta_owned.as_ref().unwrap_or(meta_raw);
            let ftype = non_empty_json_str(meta_ref.get("file_type"));
            if let Some(paths) = meta_ref.get("file_paths").and_then(|v| v.as_array()) {
              for p_val in paths {
                if let Some(p) = p_val.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                  push_daemon_candidate_from_path(
                    out,
                    seen,
                    p,
                    ftype.as_deref(),
                    None,
                    None,
                  );
                }
              }
            }
            if let Some(output_val) = meta_ref.get("output") {
              extract_media_paths_from_metadata_output(output_val, out, seen, 0);
            }
          }
        }
      }
      if ptype == "text" {
        if let Some(txt) = map.get("text").and_then(|v| v.as_str()) {
          for cand in collect_markdown_relative_daemon_images(txt) {
            push_or_update_muse_candidate(out, seen, cand);
          }
          for cand in collect_muse_bracket_media_tags(txt) {
            push_or_update_muse_candidate(out, seen, cand);
          }
        }
      }

      let raw_b64 = non_empty_json_str(
        map
          .get("data_base64")
          .or_else(|| map.get("b64_json"))
          .or_else(|| map.get("base64")),
      )
      .or_else(|| {
        let is_b64_typed = matches!(ptype.as_str(), "image" | "base64" | "video" | "audio")
          || mime
            .as_deref()
            .is_some_and(|m| m.starts_with("image/") || m.starts_with("video/") || m.starts_with("audio/"));
        if is_b64_typed {
          non_empty_json_str(map.get("data"))
        } else {
          None
        }
      })
      .or_else(|| {
        let src = map.get("source")?;
        let src_type = non_empty_json_str(src.get("type")).unwrap_or_default();
        if src_type.eq_ignore_ascii_case("base64") {
          non_empty_json_str(src.get("data"))
        } else {
          None
        }
      });
      let source_mime = map
        .get("source")
        .and_then(|s| non_empty_json_str(s.get("media_type").or_else(|| s.get("mime_type"))));
      let effective_mime = mime.or(source_mime);

      let url_field = non_empty_json_str(map.get("url"))
        .or_else(|| {
          map.get("image_url").and_then(|iu| match iu {
            Value::String(_) => non_empty_json_str(Some(iu)),
            Value::Object(_) => non_empty_json_str(iu.get("url")),
            _ => None,
          })
        })
        .or_else(|| non_empty_json_str(map.get("data_url")))
        .or_else(|| non_empty_json_str(map.get("href")))
        .or_else(|| non_empty_json_str(map.get("src")))
        .or_else(|| non_empty_json_str(map.get("uri")))
        .or_else(|| non_empty_json_str(map.get("file_url")))
        .or_else(|| non_empty_json_str(map.get("download_url")))
        .or_else(|| non_empty_json_str(map.get("media_url")));

      let path_field = non_empty_json_str(
        map
          .get("path")
          .or_else(|| map.get("file_path"))
          .or_else(|| map.get("fs_path"))
          .or_else(|| map.get("local_path"))
          .or_else(|| map.get("relative_path"))
          .or_else(|| map.get("image_path"))
          .or_else(|| map.get("media_path"))
          .or_else(|| map.get("output_path")),
      )
      .or(variant_path);

      let mut handled_source = false;
      if let Some(b64) = raw_b64 {
        let data_url = if b64.starts_with("data:") {
          b64
        } else {
          let m = effective_mime
            .as_deref()
            .or_else(|| name.as_deref().and_then(infer_mime_from_ext))
            .unwrap_or("image/png");
          format!("data:{m};base64,{b64}")
        };
        let kind = classify_media_kind(&data_url, effective_mime.as_deref(), name.as_deref()).to_string();
        let dedup_key = format!("b64:{}:{}", data_url.len(), &data_url.chars().take(64).collect::<String>());
        push_or_update_muse_candidate(
          out,
          seen,
          MuseMediaCandidate {
            dedup_key,
            kind,
            mime_type: effective_mime.clone(),
            name: name.clone(),
            source: MuseMediaSource::DataUrl(data_url),
            fallback_http_url: variant_url.clone(),
          },
        );
        handled_source = true;
      }

      if !handled_source {
        if let Some(u) = url_field {
          if u.starts_with("data:") {
            let kind = classify_media_kind(&u, effective_mime.as_deref(), name.as_deref()).to_string();
            let dedup_key = format!("data:{}:{}", u.len(), &u.chars().take(64).collect::<String>());
            push_or_update_muse_candidate(
              out,
              seen,
              MuseMediaCandidate {
                dedup_key,
                kind,
                mime_type: effective_mime.clone(),
                name: name.clone(),
                source: MuseMediaSource::DataUrl(u),
                fallback_http_url: variant_url.clone(),
              },
            );
            handled_source = true;
          } else if is_muse_daemon_ref_str(&u) {
            push_daemon_candidate_from_path_with_fallback(
              out,
              seen,
              &u,
              Some(&ptype),
              effective_mime.as_deref(),
              name.as_deref(),
              variant_url.clone(),
            );
            handled_source = true;
          } else if u.starts_with("https://") || u.starts_with("http://") {
            let inferred = classify_media_kind(&u, effective_mime.as_deref(), name.as_deref());
            let has_media_type = matches!(
              ptype.as_str(),
              "image" | "image_url" | "video" | "audio" | "file" | "file_ref" | "attachment" | "artifact" | "media"
            ) || map.get("image_url").is_some();
            let looks_download = u.to_ascii_lowercase().contains("/download")
              || u.to_ascii_lowercase().contains("download=1")
              || u.contains("media_grant=");
            if has_media_type || inferred != "file" || looks_download {
              let kind = if inferred == "file" && (ptype.starts_with("image") || map.get("image_url").is_some()) {
                "image"
              } else if inferred == "file" && ptype == "video" {
                "video"
              } else if inferred == "file" && ptype == "audio" {
                "audio"
              } else {
                inferred
              }
              .to_string();
              let dedup_key = format!("url:{u}");
              push_or_update_muse_candidate(
                out,
                seen,
                MuseMediaCandidate {
                  dedup_key,
                  kind,
                  mime_type: effective_mime.clone(),
                  name: name.clone(),
                  source: MuseMediaSource::HttpUrl(u),
                  fallback_http_url: variant_url.clone(),
                },
              );
              handled_source = true;
            }
          }
        }
      }

      if !handled_source {
        if let Some(p) = path_field {
          let inferred = classify_media_kind(&p, effective_mime.as_deref(), name.as_deref());
          let is_media_ref = matches!(
            ptype.as_str(),
            "image" | "video" | "audio" | "file" | "file_ref" | "attachment" | "artifact" | "media"
          ) || inferred != "file"
            || map.get("image_path").is_some()
            || map.get("media_path").is_some()
            || variant_url.is_some();
          if is_media_ref {
            push_daemon_candidate_from_path_with_fallback(
              out,
              seen,
              &p,
              Some(&ptype),
              effective_mime.as_deref(),
              name.as_deref(),
              variant_url.clone(),
            );
            handled_source = true;
          }
        }
      }

      if !handled_source {
        if let Some(vurl) = variant_url {
          let inferred = classify_media_kind(&vurl, effective_mime.as_deref(), name.as_deref());
          let kind = if inferred == "file" {
            if ptype == "video" {
              "video"
            } else if ptype == "audio" {
              "audio"
            } else {
              "image"
            }
          } else {
            inferred
          }
          .to_string();
          push_or_update_muse_candidate(
            out,
            seen,
            MuseMediaCandidate {
              dedup_key: format!("url:{vurl}"),
              kind,
              mime_type: effective_mime.clone(),
              name: name.clone(),
              source: MuseMediaSource::HttpUrl(vurl),
              fallback_http_url: None,
            },
          );
        }
      }

      for key in [
        "payload",
        "content",
        "messages",
        "chat_events",
        "events",
        "resources",
        "attachments",
        "files",
        "media",
        "variants",
        "widgets",
        "placeholders",
        "transcript",
        "items",
        "images",
        "artifacts",
        "tool_result",
        "tool_call",
        "tool_calls",
        "result",
        "output",
        "part",
        "parts",
        "block",
        "blocks",
        "elements",
        "entries",
        "attachment",
        "file",
        "image",
        "data",
        "message",
        "delta",
        "metadata",
      ] {
        if let Some(child) = map.get(key) {
          if let Some(parsed_str) = child.as_str().and_then(|s| {
            let t = s.trim();
            if t.starts_with('{') || t.starts_with('[') {
              serde_json::from_str::<Value>(t).ok()
            } else {
              None
            }
          }) {
            collect_muse_media_recursive(&parsed_str, depth + 1, out, seen);
          } else {
            collect_muse_media_recursive(child, depth + 1, out, seen);
          }
        }
      }
    }
    _ => {}
  }
}

fn collect_muse_media_candidates(root: &Value) -> Vec<MuseMediaCandidate> {
  let mut out = Vec::new();
  let mut seen = HashMap::new();
  collect_muse_media_recursive(root, 0, &mut out, &mut seen);
  out
}

fn collect_markdown_relative_daemon_images(text: &str) -> Vec<MuseMediaCandidate> {
  let mut out = Vec::new();
  let mut seen: HashMap<String, usize> = HashMap::new();
  let bytes = text.as_bytes();
  let mut i = 0usize;
  while i + 3 < bytes.len() {
    let is_image = bytes[i] == b'!' && bytes[i + 1] == b'[';
    let is_link = bytes[i] == b'[' && (i == 0 || bytes[i - 1] != b'!');
    if is_image || is_link {
      let label_start = if is_image { i + 2 } else { i + 1 };
      if let Some(close_bracket) = text[label_start..].find("](") {
        let label = text[label_start..label_start + close_bracket].trim();
        if !label.contains('\n') {
          let url_start = label_start + close_bracket + 2;
          if let Some(close_paren) = text[url_start..].find(')') {
            let target = text[url_start..url_start + close_paren]
              .trim()
              .split_whitespace()
              .next()
              .unwrap_or("")
              .trim_matches(['<', '>']);
            if is_muse_daemon_ref_str(target) {
              let inferred = classify_media_kind(target, None, if label.is_empty() { None } else { Some(label) });
              if is_image || target.contains("/fs/raw/") || target.contains("/media/raw/") || target.starts_with("sandbox://") || inferred != "file" {
                let hinted = if is_image && inferred == "file" { Some("image") } else { None };
                push_daemon_candidate_from_path(
                  &mut out,
                  &mut seen,
                  target,
                  hinted,
                  None,
                  if label.is_empty() { None } else { Some(label) },
                );
              }
            }
            i = url_start + close_paren + 1;
            continue;
          }
        }
      }
    }
    i += 1;
  }
  out
}

fn should_strip_bracket_media_tag(inner: &str) -> bool {
  if inner.contains('\n') || inner.contains('[') {
    return false;
  }
  let low = inner.trim().to_ascii_lowercase();
  if low.starts_with("image:") || low.starts_with("file:") {
    return true;
  }
  is_hex16_image_filename(inner).is_some()
}

fn strip_muse_sandbox_markdown_placeholders(text: &str) -> String {
  let mut out = String::with_capacity(text.len());
  let bytes = text.as_bytes();
  let mut i = 0usize;
  while i < bytes.len() {
    if i + 2 < bytes.len() && bytes[i] == b'!' && bytes[i + 1] == b'[' {
      if let Some(close_bracket) = text[i + 2..].find("](") {
        let label = &text[i + 2..i + 2 + close_bracket];
        if !label.contains('\n') {
          let url_start = i + 2 + close_bracket + 2;
          if let Some(close_paren) = text[url_start..].find(')') {
            let target = text[url_start..url_start + close_paren].trim();
            if target.starts_with("sandbox://")
              || target.starts_with("/fs/raw/")
              || target.starts_with("/media/raw/")
              || target.starts_with("workspace/")
            {
              i = url_start + close_paren + 1;
              continue;
            }
          }
        }
      }
    }
    if bytes[i] == b'[' && (i == 0 || bytes[i - 1] != b'!') {
      if let Some(rel_end) = text[i + 1..].find(']') {
        let end = i + 1 + rel_end;
        let inner = &text[i + 1..end];
        let followed_by_paren = bytes.get(end + 1).copied() == Some(b'(');
        if !followed_by_paren && should_strip_bracket_media_tag(inner) {
          i = end + 1;
          continue;
        }
      }
    }
    if let Some(ch) = text[i..].chars().next() {
      out.push(ch);
      i += ch.len_utf8();
    } else {
      break;
    }
  }
  let mut collapsed = out;
  while collapsed.contains("\n\n\n") {
    collapsed = collapsed.replace("\n\n\n", "\n\n");
  }
  collapsed.trim().to_string()
}

async fn fetch_muse_http_media_data_url(
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  url: &str,
  fallback_mime: &str,
) -> Option<String> {
  let provider_id = crate::providers::ProviderId::muse();
  if url.contains("media_grant=") {
    if let Some(data_url) =
      fetch_media_as_data_url(proxy_url, &provider_id, "", url, fallback_mime, 12 * 1024 * 1024).await
    {
      return Some(data_url);
    }
    if cookie_header.trim().is_empty()
      || !crate::protocol_client::is_provider_first_party_media_url(&provider_id, url)
    {
      return None;
    }
  }
  fetch_media_as_data_url(
    proxy_url, &provider_id, cookie_header, url, fallback_mime, 12 * 1024 * 1024,
  )
  .await
}

async fn resolve_muse_media_candidates(
  conn: &mut MuseNoiseConn,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  candidates: Vec<MuseMediaCandidate>,
  state: &mut MuseStreamState,
) {
  for cand in candidates {
    if state.media.len() >= 12 || !state.seen_media_keys.insert(cand.dedup_key.clone()) {
      continue;
    }
    match cand.source {
      MuseMediaSource::DataUrl(data_url) => {
        if !state.media.iter().any(|existing| existing.url == data_url) {
          state.media.push(GroupMediaAttachment {
            kind: cand.kind,
            url: data_url,
            mime_type: cand.mime_type,
            name: cand.name,
            local_path: None,
            text_preview: None,
            size_bytes: None,
            sync_blob_sha256: None,
          });
        }
      }
      MuseMediaSource::DaemonPath(path) => {
        let max_bytes = if cand.kind == "image" {
          12 * 1024 * 1024
        } else {
          25 * 1024 * 1024
        };
        if let Some((bytes, detected_mime)) = conn
          .fetch_daemon_file_bytes(&path, max_bytes, cand.kind == "image")
          .await
        {
          let mime = cand
            .mime_type
            .clone()
            .or(detected_mime)
            .or_else(|| infer_mime_from_ext(&path).map(ToString::to_string))
            .unwrap_or_else(|| "application/octet-stream".to_string());
          let refined_kind = classify_media_kind(&path, Some(&mime), cand.name.as_deref()).to_string();
          let final_kind = if cand.kind != "file" && refined_kind == "file" {
            cand.kind
          } else {
            refined_kind
          };
          let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
          let data_url = format!("data:{mime};base64,{b64}");
          if !state.media.iter().any(|existing| existing.url == data_url) {
            state.media.push(GroupMediaAttachment {
              kind: final_kind,
              url: data_url,
              mime_type: Some(mime),
              name: cand.name.or_else(|| {
                path
                  .split(['?', '#'])
                  .next()
                  .and_then(|s| s.rsplit('/').next())
                  .filter(|s| !s.is_empty())
                  .map(ToString::to_string)
              }),
              local_path: None,
              text_preview: None,
              size_bytes: Some(bytes.len() as u64),
              sync_blob_sha256: None,
            });
          }
        } else if let Some(ref fallback_url) = cand.fallback_http_url {
          let fallback_mime = cand
            .mime_type
            .as_deref()
            .or_else(|| infer_mime_from_ext(&path))
            .unwrap_or("image/png");
          let final_url = if cand.kind == "image" {
            fetch_muse_http_media_data_url(proxy_url, cookie_header, fallback_url, fallback_mime)
              .await
              .unwrap_or_else(|| fallback_url.clone())
          } else {
            fallback_url.clone()
          };
          eprintln!("[muse-media] daemon path {} fell back to HTTP url (data={})", path, final_url.starts_with("data:"));
          if !state.media.iter().any(|existing| existing.url == final_url) {
            state.media.push(GroupMediaAttachment {
              kind: cand.kind,
              url: final_url,
              mime_type: cand.mime_type,
              name: cand.name,
              local_path: None,
              text_preview: None,
              size_bytes: None,
              sync_blob_sha256: None,
            });
          }
        }
      }
      MuseMediaSource::HttpUrl(url) => {
        let final_url = if cand.kind == "image" {
          let fallback_mime = cand.mime_type.as_deref().unwrap_or("image/png");
          fetch_muse_http_media_data_url(proxy_url, cookie_header, &url, fallback_mime)
            .await
            .unwrap_or(url)
        } else {
          url
        };
        if !state.media.iter().any(|existing| existing.url == final_url) {
          state.media.push(GroupMediaAttachment {
            kind: cand.kind,
            url: final_url,
            mime_type: cand.mime_type,
            name: cand.name,
            local_path: None,
            text_preview: None,
            size_bytes: None,
            sync_blob_sha256: None,
          });
        }
      }
    }
  }
}

fn muse_field<'a>(entry: &'a Value, key: &str) -> Option<&'a str> {
  [entry, entry.get("payload").unwrap_or(&Value::Null)]
    .into_iter()
    .filter_map(|v| v.get(key)?.as_str().map(str::trim))
    .find(|s| !s.is_empty())
}

fn muse_event_name(entry: &Value) -> &str {
  muse_field(entry, "event").or_else(|| muse_field(entry, "event_name")).unwrap_or("")
}

fn history_entry_role(entry: &Value) -> String {
  let event = muse_event_name(entry);
  let role = muse_field(entry, "role")
    .or_else(|| (!event.is_empty()).then_some(event))
    .or_else(|| muse_field(entry, "type"))
    .unwrap_or("")
    .to_ascii_lowercase();
  if event.eq_ignore_ascii_case("message.user") || role.ends_with(".user") {
    "user".to_string()
  } else if role.ends_with(".assistant") {
    "assistant".to_string()
  } else {
    role
  }
}

fn muse_origin(entry: &Value) -> Option<&str> {
  let payload = entry.get("payload").unwrap_or(entry);
  payload.pointer("/chat_context/device_id")
    .or_else(|| payload.pointer("/metadata/client_device_id"))
    .and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn muse_execution_id(entry: &Value) -> Option<&str> {
  entry.get("payload").unwrap_or(entry).pointer("/metadata/root_message_execution_id")
    .and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

fn muse_user_matches(entry: &Value, node: &str) -> bool {
  !node.is_empty()
    && [
      muse_field(entry, "node_id"),
      muse_origin(entry),
      muse_field(entry, "message_id"),
      muse_field(entry, "id"),
    ]
    .into_iter()
    .any(|cand| cand == Some(node))
}

fn muse_history_turn<'a>(
  hist_val: &'a Value,
  sent_node_id: &str,
  seen_message_ids: Option<&HashSet<String>>,
) -> Vec<&'a Value> {
  let root = hist_val.get("data").unwrap_or(hist_val);
  let Some(entries) = root.get("chat_events").or_else(|| root.get("messages"))
    .or_else(|| root.get("items")).unwrap_or(root).as_array()
  else {
    return Vec::new();
  };
  let node = sent_node_id.trim();
  let mut matches = entries.iter().enumerate()
    .filter(|(_, entry)| history_entry_role(entry) == "user" && muse_user_matches(entry, node));
  let Some((idx, user)) = matches.next() else {
    let Some(ids) = seen_message_ids.filter(|ids| node.is_empty() && !ids.is_empty()) else {
      return Vec::new();
    };
    return entries.iter().filter(|e| {
      history_entry_role(e) == "assistant"
        && muse_field(e, "message_id").or_else(|| muse_field(e, "id")).is_some_and(|id| ids.contains(id))
    }).collect();
  };
  if matches.next().is_some() {
    return Vec::new();
  }
  let execution = muse_execution_id(user);
  entries[idx + 1..].iter()
    .take_while(|e| history_entry_role(e) != "user")
    .filter(|e| {
      if muse_origin(e).is_some_and(|origin| origin != node)
        || execution.zip(muse_execution_id(e)).is_some_and(|(a, b)| a != b)
      {
        return false;
      }
      muse_field(e, "reply_to_message_id").is_none_or(|parent| {
        parent == node || muse_field(user, "message_id") == Some(parent) || muse_field(user, "id") == Some(parent)
      })
    })
    .collect()
}

fn extract_current_turn_history_media_candidates(
  hist_val: &Value,
  sent_node_id: &str,
  seen_message_ids: &HashSet<String>,
) -> Vec<MuseMediaCandidate> {
  let mut out = Vec::new();
  let mut seen: HashMap<String, usize> = HashMap::new();
  for entry in muse_history_turn(hist_val, sent_node_id, Some(seen_message_ids)) {
    for cand in collect_muse_media_candidates(entry) {
      push_or_update_muse_candidate(&mut out, &mut seen, cand);
    }
    let payload = entry.get("payload").unwrap_or(entry);
    for container in [entry, payload] {
      for dt_key in ["display_text", "content"] {
        if let Some(dt) = container.get(dt_key).and_then(|v| v.as_str()) {
          for cand in collect_markdown_relative_daemon_images(dt) {
            push_or_update_muse_candidate(&mut out, &mut seen, cand);
          }
          for cand in collect_muse_bracket_media_tags(dt) {
            push_or_update_muse_candidate(&mut out, &mut seen, cand);
          }
        }
      }
    }
  }
  out
}

fn extract_muse_value_text(val: &Value) -> Option<String> {
  if let Some(s) = val.as_str() {
    let trimmed = s.trim();
    if !trimmed.is_empty() {
      return Some(trimmed.to_string());
    }
    return None;
  }
  if let Some(arr) = val.as_array() {
    let mut parts = Vec::new();
    for item in arr {
      if let Some(obj) = item.as_object() {
        let block_type = obj
          .get("type")
          .and_then(|v| v.as_str())
          .unwrap_or("")
          .trim()
          .to_ascii_lowercase();
        if matches!(block_type.as_str(), "thinking" | "reasoning" | "tool_call" | "tool_use") {
          continue;
        }
        if let Some(t) = obj.get("text").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
          parts.push(t.to_string());
        }
      } else if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(s.to_string());
      }
    }
    if !parts.is_empty() {
      return Some(parts.join("\n"));
    }
  }
  None
}

fn extract_current_turn_history_reply_text(hist_val: &Value, sent_node_id: &str) -> String {
  let mut chunks: Vec<String> = Vec::new();
  for entry in muse_history_turn(hist_val, sent_node_id, None) {
    let payload = entry.get("payload").unwrap_or(entry);
    if history_entry_role(entry) != "assistant" || is_muse_subagent_event(entry, payload) {
      continue;
    }
    let candidate = entry
      .get("display_text")
      .and_then(extract_muse_value_text)
      .or_else(|| payload.get("display_text").and_then(extract_muse_value_text))
      .or_else(|| entry.get("content").and_then(extract_muse_value_text))
      .or_else(|| payload.get("content").and_then(extract_muse_value_text))
      .or_else(|| entry.get("text").and_then(extract_muse_value_text))
      .or_else(|| payload.get("text").and_then(extract_muse_value_text));
    if let Some(txt) = candidate {
      if !chunks.iter().any(|existing| existing == &txt) {
        chunks.push(txt);
      }
    }
  }
  chunks.join("\n\n")
}

async fn try_recover_muse_reply_from_history(
  conn: &mut MuseNoiseConn,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  state: &mut MuseStreamState,
) {
  if state.sent_node_id.trim().is_empty() || !state.reply_text.trim().is_empty() {
    return;
  }
  let hist_path = muse_history_path(state.session_id.as_deref());
  let mut hist_res = conn
    .unary_json(SERVICE_DAEMON, "GET", &hist_path, &[], Duration::from_secs(8))
    .await;
  if hist_res.is_err() {
    if let Ok(client) = build_protocol_http_client(proxy_url, 20) {
      if let ProtocolOutcome::Ok(fresh_conn) =
        connect_muse_noise(&client, proxy_url, cookie_header).await
      {
        *conn = fresh_conn;
        hist_res = conn
          .unary_json(SERVICE_DAEMON, "GET", &hist_path, &[], Duration::from_secs(8))
          .await;
      }
    }
  }
  if let Ok((st, hist_val)) = hist_res {
    if (200..300).contains(&st) {
      let recovered = extract_current_turn_history_reply_text(&hist_val, &state.sent_node_id);
      if !recovered.trim().is_empty() {
        state.reply_text = recovered;
        eprintln!(
          "[muse-stream] recovered reply from /chat/history len={}",
          state.reply_text.len()
        );
      }
      if state.media.is_empty() {
        let hist_cands = extract_current_turn_history_media_candidates(
          &hist_val,
          &state.sent_node_id,
          &state.seen_message_ids,
        );
        if !hist_cands.is_empty() {
          resolve_muse_media_candidates(conn, proxy_url, cookie_header, hist_cands, state).await;
        }
      }
    }
  }
}

async fn finalize_muse_reply_media(
  conn: &mut MuseNoiseConn,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  state: &mut MuseStreamState,
) {
  let mut text_cands = collect_markdown_relative_daemon_images(&state.reply_text);
  text_cands.extend(collect_muse_bracket_media_tags(&state.reply_text));
  if !text_cands.is_empty() {
    resolve_muse_media_candidates(conn, proxy_url, cookie_header, text_cands, state).await;
  }
  for item in crate::protocol_client::extract_markdown_media(&state.reply_text) {
    if state.media.len() >= 12 {
      break;
    }
    if !state.media.iter().any(|m| m.url == item.url) {
      state.media.push(item);
    }
  }
  let hist_path = muse_history_path(state.session_id.as_deref());
  match conn
    .unary_json(SERVICE_DAEMON, "GET", &hist_path, &[], Duration::from_secs(8))
    .await
  {
    Ok((st, val)) if (200..300).contains(&st) => {
      let hist_cands = extract_current_turn_history_media_candidates(
        &val,
        &state.sent_node_id,
        &state.seen_message_ids,
      );
      let cand_count = hist_cands.len();
      if !hist_cands.is_empty() {
        resolve_muse_media_candidates(conn, proxy_url, cookie_header, hist_cands, state).await;
      }
      eprintln!(
        "[muse-media] /chat/history fallback candidates={} resolved_media={}",
        cand_count,
        state.media.len()
      );
    }
    Ok((st, _)) => {
      eprintln!("[muse-media] /chat/history fallback HTTP {}", st);
    }
    Err(err) => {
      eprintln!("[muse-media] /chat/history fallback err: {}", err);
    }
  }
  state.reply_text = strip_muse_sandbox_markdown_placeholders(&state.reply_text);
}

struct MuseStreamState {
  reply_text: String,
  media: Vec<GroupMediaAttachment>,
  seen_media_keys: HashSet<String>,
  sent_node_id: String,
  session_id: Option<String>,
  execution_id: Option<String>,
  seen_message_ids: HashSet<String>,
  root_agent_id: Option<String>,
  active_subagent_count: u64,
  appended_msg_ids: HashSet<String>,
  last_emit_at: Instant,
  last_emit_len: usize,
  last_text_at: Instant,
  cur_msg_has_text: bool,
  need_paragraph_sep: bool,
  saw_message_done: bool,
  last_activity_code: String,
  chat_stream_ended: bool,
  last_meaningful_event_at: Instant,
  settle_deadline: Option<tokio::time::Instant>,
  root_completed_bubbles: u32,
  last_status_sig: Option<(Option<String>, String, u64)>,
  had_progress_event: bool,
}

fn muse_event_message_id<'a>(ev: &'a Value, payload: &'a Value) -> Option<&'a str> {
  ev.get("message_id")
    .or_else(|| payload.get("message_id"))
    .and_then(|v| v.as_str())
    .map(str::trim)
    .filter(|s| !s.is_empty())
}

fn record_muse_event_message_id(ev: &Value, payload: &Value, seen_ids: &mut HashSet<String>) {
  if let Some(mid) = muse_event_message_id(ev, payload) {
    seen_ids.insert(mid.to_string());
  }
}

fn append_muse_bubble_text(
  state: &mut MuseStreamState,
  msg_id: Option<&str>,
  raw_text: &str,
  progress_tx: &Option<tokio::sync::mpsc::UnboundedSender<String>>,
) -> bool {
  let clean = raw_text.trim();
  if clean.is_empty() {
    return false;
  }
  if let Some(mid) = msg_id {
    if state.appended_msg_ids.contains(mid) {
      return false;
    }
  }
  if state.reply_text.trim() == clean || state.reply_text.contains(clean) {
    if let Some(mid) = msg_id {
      state.appended_msg_ids.insert(mid.to_string());
    }
    return false;
  }
  if !state.reply_text.trim().is_empty() {
    state.reply_text.push_str("\n\n");
  }
  state.reply_text.push_str(clean);
  if let Some(mid) = msg_id {
    state.appended_msg_ids.insert(mid.to_string());
  }
  state.last_text_at = Instant::now();
  if let Some(ref tx) = progress_tx {
    let _ = tx.send(state.reply_text.clone());
    state.last_emit_at = Instant::now();
    state.last_emit_len = state.reply_text.len();
  }
  true
}

fn apply_root_agent_status_update(state: &mut MuseStreamState, payload: &Value) -> String {
  state.active_subagent_count = payload
    .get("count")
    .or_else(|| payload.get("subagent_count"))
    .and_then(|v| v.as_u64())
    .unwrap_or(0);
  let code = payload
    .get("activity_code")
    .or_else(|| payload.get("status"))
    .or_else(|| payload.get("state"))
    .or_else(|| payload.get("phase"))
    .or_else(|| payload.get("activity"))
    .and_then(|v| v.as_str())
    .map(|s| s.trim().to_ascii_lowercase())
    .unwrap_or_default();
  state.last_activity_code = code.clone();
  code
}

fn muse_turn_still_working(payload: &Value, state: &MuseStreamState) -> bool {
  muse_message_done_has_pending_work(payload)
    || state.active_subagent_count > 0
    || is_muse_waiting_activity(&state.last_activity_code)
}

pub struct MuseInlineAutoApprove<'a> {
  pub enabled: &'a std::sync::atomic::AtomicBool,
  pub max_rounds: usize,
  pub pick_decision: &'a (dyn Fn(&DirectApprovalRequest) -> Option<String> + Send + Sync),
}

async fn try_handle_muse_approval(
  conn: &mut MuseNoiseConn,
  state: &mut MuseStreamState,
  ignored_approval_ids: &mut HashSet<String>,
  auto_approve: Option<&MuseInlineAutoApprove<'_>>,
  auto_rounds: &mut usize,
  idle_deadline: &mut tokio::time::Instant,
  hard_deadline: tokio::time::Instant,
  mut approval: DirectApprovalRequest,
) -> Option<ProtocolOutcome<ProtocolReply>> {
  if approval
    .conversation_id
    .as_deref()
    .is_none_or(|s| s.trim().is_empty())
  {
    if let Some(ref sid) = state.session_id {
      if !sid.trim().is_empty() {
        approval.conversation_id = Some(sid.clone());
      }
    }
  }
  if let Some(aa) = auto_approve {
    if aa.enabled.load(std::sync::atomic::Ordering::SeqCst) && *auto_rounds < aa.max_rounds {
      if let Some(decision) = (aa.pick_decision)(&approval) {
        let aid = approval.approval_id.trim().to_string();
        if !aid.is_empty() {
          match conn
            .decide_approval(
              &aid,
              &decision,
              approval.message_revision,
              approval.allow_always_scope.as_deref(),
              Duration::from_secs(12),
            )
            .await
          {
            Ok((status, resp_val)) => {
              if (200..300).contains(&status) || matches!(status, 404 | 409 | 410) {
                ignored_approval_ids.insert(aid.clone());
                *auto_rounds += 1;
                state.settle_deadline = None;
                state.last_meaningful_event_at = Instant::now();
                *idle_deadline =
                  (tokio::time::Instant::now() + Duration::from_secs(75)).min(hard_deadline);
                eprintln!(
                  "[muse-auto-approve] inline resolved round={} aid={} decision={} status={}",
                  *auto_rounds, aid, decision, status
                );
                return None;
              }
              if matches!(status, 400 | 422) && decision.to_ascii_lowercase().contains("always") {
                if let Some(fallback_opt) = approval.options.iter().find(|o| {
                  !o.destructive
                    && matches!(
                      o.decision.trim().to_ascii_lowercase().as_str(),
                      "allow_once" | "allow" | "approve"
                    )
                }) {
                  if let Ok((fb_status, _)) = conn
                    .decide_approval(
                      &aid,
                      &fallback_opt.decision,
                      approval.message_revision,
                      None,
                      Duration::from_secs(12),
                    )
                    .await
                  {
                    if (200..300).contains(&fb_status) || matches!(fb_status, 404 | 409 | 410) {
                      ignored_approval_ids.insert(aid.clone());
                      *auto_rounds += 1;
                      state.settle_deadline = None;
                      state.last_meaningful_event_at = Instant::now();
                      *idle_deadline =
                        (tokio::time::Instant::now() + Duration::from_secs(75)).min(hard_deadline);
                      eprintln!(
                        "[muse-auto-approve] inline fallback resolved round={} aid={} decision={} status={}",
                        *auto_rounds, aid, fallback_opt.decision, fb_status
                      );
                      return None;
                    }
                  }
                }
              }
              if status == 401 || status == 403 {
                return Some(ProtocolOutcome::NeedsAuth("Muse login has expired".to_string()));
              }
              eprintln!(
                "[muse-auto-approve] inline decide HTTP {} aid={}: {}",
                status, aid, resp_val
              );
            }
            Err(err) => {
              eprintln!("[muse-auto-approve] inline decide err aid={}: {}", aid, err);
            }
          }
        }
      }
    }
  }
  Some(ProtocolOutcome::NeedsApproval {
    partial_text: state.reply_text.clone(),
    thread_url: None,
    approval,
  })
}

async fn process_muse_event_line(
  conn: &mut MuseNoiseConn,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  line: &str,
  state: &mut MuseStreamState,
  progress_tx: &Option<tokio::sync::mpsc::UnboundedSender<String>>,
  ignored_approval_ids: &mut HashSet<String>,
  auto_approve: Option<&MuseInlineAutoApprove<'_>>,
  auto_rounds: &mut usize,
  idle_deadline: &mut tokio::time::Instant,
  hard_deadline: tokio::time::Instant,
) -> Option<ProtocolOutcome<ProtocolReply>> {
  let Ok(ev) = serde_json::from_str::<Value>(line) else {
    return None;
  };
  let ev_name = muse_event_name(&ev);
  let ev_low = ev_name.to_ascii_lowercase();
  let payload = ev.get("payload").unwrap_or(&Value::Null);
  let is_subagent = is_muse_subagent_event(&ev, payload);
  if !state.sent_node_id.is_empty() {
    if muse_origin(&ev).is_some_and(|id| id != state.sent_node_id)
      || state.execution_id.as_deref().zip(muse_execution_id(&ev)).is_some_and(|(a, b)| a != b)
    {
      return None;
    }
    if !is_subagent && ev_name == "message.user" && muse_user_matches(&ev, &state.sent_node_id) {
      if let Some(id) = muse_execution_id(&ev) {
        state.execution_id = Some(id.to_owned());
      }
    }
  }
  let ev_agent_id_opt = payload
    .get("agent_id")
    .or_else(|| ev.get("agent_id"))
    .and_then(|v| v.as_str())
    .map(str::trim)
    .filter(|s| !s.is_empty());
  let mut status_sig_changed = false;
  if ev_low == "agent.status" {
    let status_code = payload
      .get("activity_code")
      .or_else(|| payload.get("status"))
      .or_else(|| payload.get("state"))
      .or_else(|| payload.get("phase"))
      .or_else(|| payload.get("activity"))
      .and_then(|v| v.as_str())
      .map(|s| s.trim().to_ascii_lowercase())
      .unwrap_or_default();
    let count = payload
      .get("count")
      .or_else(|| payload.get("subagent_count"))
      .and_then(|v| v.as_u64())
      .unwrap_or(0);
    let sig = (ev_agent_id_opt.map(ToString::to_string), status_code, count);
    if state.last_status_sig.as_ref() != Some(&sig) {
      state.last_status_sig = Some(sig);
      status_sig_changed = true;
    }
  }
  let is_progress_ev = ev_low.starts_with("delta.")
    || matches!(ev_low.as_str(), "message.assistant" | "message.tool" | "message.part")
    || ev_low.starts_with("subagent.")
    || (ev_low.starts_with("tool.") && !is_muse_terminal_tool_event(&ev_low))
    || status_sig_changed;
  if is_progress_ev {
    state.last_meaningful_event_at = Instant::now();
    state.had_progress_event = true;
  }
  if !is_subagent {
    record_muse_event_message_id(&ev, payload, &mut state.seen_message_ids);
    if state.root_agent_id.is_none()
      && matches!(
        ev_name,
        "delta.message_start" | "delta.message_done" | "agent.status" | "message.assistant"
      )
    {
      if let Some(aid) = ev_agent_id_opt {
        state.root_agent_id = Some(aid.to_string());
      }
    }
  }
  match ev_name {
    "delta.message_start" => {
      if !is_subagent {
        state.cur_msg_has_text = false;
        if state.saw_message_done {
          state.active_subagent_count = 0;
          if is_muse_waiting_activity(&state.last_activity_code) {
            state.last_activity_code = "responding".to_string();
          }
        }
      }
      state.settle_deadline = None;
      None
    }
    "delta.text_append" => {
      if is_subagent {
        state.settle_deadline = None;
        return None;
      }
      if let Some(t) = payload.get("text").and_then(|v| v.as_str()) {
        if !t.is_empty() && state.saw_message_done {
          state.active_subagent_count = 0;
          if is_muse_waiting_activity(&state.last_activity_code) {
            state.last_activity_code = "responding".to_string();
          }
        }
        if state.need_paragraph_sep && !state.reply_text.trim().is_empty() && !t.is_empty() {
          if !state.reply_text.ends_with('\n') && !t.starts_with('\n') {
            state.reply_text.push_str("\n\n");
          } else if !state.reply_text.ends_with("\n\n") && !t.starts_with('\n') {
            state.reply_text.push('\n');
          }
          state.need_paragraph_sep = false;
        }
        state.reply_text.push_str(t);
        if !t.is_empty() {
          state.cur_msg_has_text = true;
          if let Some(mid) = muse_event_message_id(&ev, payload) {
            state.appended_msg_ids.insert(mid.to_string());
          }
        }
        state.settle_deadline = None;
        state.last_text_at = Instant::now();
        if let Some(ref tx) = progress_tx {
          if !state.reply_text.trim().is_empty()
            && (state.reply_text.len().saturating_sub(state.last_emit_len) >= 8
              || state.last_emit_at.elapsed() >= Duration::from_millis(40))
          {
            let _ = tx.send(state.reply_text.clone());
            state.last_emit_at = Instant::now();
            state.last_emit_len = state.reply_text.len();
          }
        }
      }
      None
    }
    "agent.status" => {
      let ev_agent_id = payload
        .get("agent_id")
        .or_else(|| ev.get("agent_id"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
      if is_subagent
        || (state.root_agent_id.is_some()
          && ev_agent_id.is_some()
          && state.root_agent_id.as_deref() != ev_agent_id)
      {
        let sub_code = payload
          .get("activity_code")
          .or_else(|| payload.get("status"))
          .or_else(|| payload.get("state"))
          .or_else(|| payload.get("phase"))
          .or_else(|| payload.get("activity"))
          .and_then(|v| v.as_str())
          .map(|s| s.trim().to_ascii_lowercase())
          .unwrap_or_default();
        if is_muse_approval_activity(&sub_code) {
          state.settle_deadline = None;
          if let Some(approval) = conn
            .fetch_pending_approval_with_retry(ignored_approval_ids, Duration::from_millis(350))
            .await
          {
            if let Some(res) = try_handle_muse_approval(
              conn,
              state,
              ignored_approval_ids,
              auto_approve,
              auto_rounds,
              idle_deadline,
              hard_deadline,
              approval,
            )
            .await
            {
              return Some(res);
            }
          }
        } else if is_muse_active_activity(&sub_code) {
          state.settle_deadline = None;
        }
        return None;
      }
      let code = apply_root_agent_status_update(state, payload);
      if status_sig_changed {
        eprintln!(
          "[muse-stream] agent.status root act={} sub={} saw_done={}",
          code, state.active_subagent_count, state.saw_message_done
        );
      }
      if is_muse_approval_activity(&code) {
        if let Some(approval) = conn
          .fetch_pending_approval_with_retry(ignored_approval_ids, Duration::from_millis(350))
          .await
        {
          if let Some(res) = try_handle_muse_approval(
            conn,
            state,
            ignored_approval_ids,
            auto_approve,
            auto_rounds,
            idle_deadline,
            hard_deadline,
            approval,
          )
          .await
          {
            return Some(res);
          }
        }
      }
      if is_muse_active_activity(&code) || state.active_subagent_count > 0 {
        state.settle_deadline = None;
        return None;
      }
      if is_muse_idle_activity(&code)
        && state.active_subagent_count == 0
        && state.saw_message_done
        && (!state.reply_text.trim().is_empty() || !state.media.is_empty())
      {
        if let Some(approval) = conn.fetch_pending_approval(ignored_approval_ids).await {
          if let Some(res) = try_handle_muse_approval(
            conn,
            state,
            ignored_approval_ids,
            auto_approve,
            auto_rounds,
            idle_deadline,
            hard_deadline,
            approval,
          )
          .await
          {
            return Some(res);
          }
          return None;
        }
        state.settle_deadline = Some(tokio::time::Instant::now() + Duration::from_millis(2500));
      }
      None
    }
    "delta.message_done" => {
      let mut msg_text = String::new();
      let mut media_candidates: Vec<MuseMediaCandidate> = Vec::new();
      for key in ["resources", "images", "files", "attachments", "media", "widgets"] {
        if let Some(v) = ev.get(key) {
          media_candidates.extend(collect_muse_media_candidates(v));
        }
        if let Some(v) = payload.get(key) {
          media_candidates.extend(collect_muse_media_candidates(v));
        }
      }
      media_candidates.extend(collect_muse_media_candidates(payload));
      for dt_val in [ev.get("display_text"), payload.get("display_text")] {
        if let Some(dt) = dt_val.and_then(|v| v.as_str()) {
          media_candidates.extend(collect_markdown_relative_daemon_images(dt));
          media_candidates.extend(collect_muse_bracket_media_tags(dt));
        }
      }

      let transcript_opt = parse_muse_transcript(payload.get("transcript"));
      if let Some(ref transcript_val) = transcript_opt {
        if let Some(dt) = transcript_val.get("displayText").and_then(|v| v.as_str()) {
          media_candidates.extend(collect_markdown_relative_daemon_images(dt));
          media_candidates.extend(collect_muse_bracket_media_tags(dt));
        }
      }
      let msgs_slice_owned = transcript_opt
        .as_ref()
        .and_then(|t| t.get("messages"))
        .and_then(|m| m.as_array())
        .cloned();
      if let Some(ref msgs) = msgs_slice_owned {
        let start_idx = msgs
          .iter()
          .rposition(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
          .map(|idx| idx + 1)
          .unwrap_or(0);
        for m in &msgs[start_idx..] {
          if m.get("role").and_then(|r| r.as_str()) != Some("user") {
            media_candidates.extend(collect_muse_media_candidates(m));
          }
        }
        for m in msgs[start_idx..].iter().rev() {
          if m.get("role").and_then(|r| r.as_str()) == Some("assistant") {
            if let Some(parts) = m.get("content").and_then(|c| c.as_array()) {
              for p in parts {
                if !state.cur_msg_has_text {
                  if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                    msg_text.push_str(t);
                  }
                }
              }
            }
            break;
          }
        }
      }
      for key in ["message", "items"] {
        if let Some(v) = payload.get(key) {
          media_candidates.extend(collect_muse_media_candidates(v));
        }
      }
      if !media_candidates.is_empty() {
        eprintln!("[muse-media] delta.message_done candidates={}", media_candidates.len());
        resolve_muse_media_candidates(conn, proxy_url, cookie_header, media_candidates, state).await;
      }
      if is_subagent {
        state.settle_deadline = None;
        return None;
      }

      let mut extra_links: Vec<String> = Vec::new();
      if let Some(ref msgs) = msgs_slice_owned {
        for m in msgs.iter().rev() {
          if m.get("role").and_then(|r| r.as_str()) == Some("assistant") {
            if let Some(parts) = m.get("content").and_then(|c| c.as_array()) {
              for p in parts {
                if let Some(url) = p
                  .get("url")
                  .or_else(|| p.get("href"))
                  .and_then(|v| v.as_str())
                  .map(str::trim)
                  .filter(|s| !s.is_empty())
                {
                  let ptype = p
                    .get("type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                  let is_non_link_media = ptype == "image"
                    || ptype == "video"
                    || p.get("image_url").is_some()
                    || is_muse_daemon_ref_str(url);
                  if !is_non_link_media
                    && (url.starts_with("http://") || url.starts_with("https://"))
                    && !state.reply_text.contains(url)
                    && !msg_text.contains(url)
                  {
                    let label = p
                      .get("title")
                      .or_else(|| p.get("label"))
                      .or_else(|| p.get("name"))
                      .or_else(|| p.get("text"))
                      .and_then(|v| v.as_str())
                      .map(|s| s.replace(['[', ']'], "").trim().to_string())
                      .filter(|s| !s.is_empty() && s != url);
                    let md = match label {
                      Some(l) => format!("[{l}]({url})"),
                      None => url.to_string(),
                    };
                    if !extra_links.contains(&md) {
                      extra_links.push(md);
                    }
                  }
                }
              }
            }
            break;
          }
        }
      }
      let msg_id_owned = muse_event_message_id(&ev, payload).map(ToString::to_string);
      let mut appended = false;
      if !state.cur_msg_has_text && !msg_text.trim().is_empty() && msg_text.trim() != state.reply_text.trim() {
        if !state.reply_text.trim().is_empty() {
          state.reply_text.push_str("\n\n");
        }
        state.reply_text.push_str(&msg_text);
        if let Some(ref mid) = msg_id_owned {
          state.appended_msg_ids.insert(mid.clone());
        }
        appended = true;
      } else if state.cur_msg_has_text {
        if let Some(ref mid) = msg_id_owned {
          state.appended_msg_ids.insert(mid.clone());
        }
      }
      if !extra_links.is_empty() {
        if !state.reply_text.trim().is_empty() {
          state.reply_text.push_str("\n\n");
        }
        state.reply_text.push_str(&extra_links.join("\n"));
        appended = true;
      }
      if appended {
        state.last_text_at = Instant::now();
        if let Some(ref tx) = progress_tx {
          let _ = tx.send(state.reply_text.clone());
          state.last_emit_at = Instant::now();
          state.last_emit_len = state.reply_text.len();
        }
      }
      state.saw_message_done = true;
      state.root_completed_bubbles = state.root_completed_bubbles.saturating_add(1);
      state.cur_msg_has_text = false;
      state.need_paragraph_sep = !state.reply_text.trim().is_empty();

      if let Some(approval) = conn.fetch_pending_approval(ignored_approval_ids).await {
        if let Some(res) = try_handle_muse_approval(
          conn,
          state,
          ignored_approval_ids,
          auto_approve,
          auto_rounds,
          idle_deadline,
          hard_deadline,
          approval,
        )
        .await
        {
          return Some(res);
        }
      }

      if !state.reply_text.trim().is_empty() || !state.media.is_empty() {
        if muse_turn_still_working(payload, state) {
          state.settle_deadline = None;
        } else {
          let wait_ms = if is_muse_idle_activity(&state.last_activity_code) || state.chat_stream_ended {
            2500
          } else {
            4500
          };
          state.settle_deadline = Some(tokio::time::Instant::now() + Duration::from_millis(wait_ms));
        }
      }
      eprintln!(
        "[muse-stream] delta.message_done bubbles={} active_sub={} act={} chat_ended={} settle={}",
        state.root_completed_bubbles,
        state.active_subagent_count,
        state.last_activity_code,
        state.chat_stream_ended,
        state.settle_deadline.is_some()
      );
      None
    }
    "message.assistant" => {
      let mut media_cands = Vec::new();
      for key in ["resources", "images", "files", "attachments", "media"] {
        if let Some(v) = ev.get(key) {
          media_cands.extend(collect_muse_media_candidates(v));
        }
        if let Some(v) = payload.get(key) {
          media_cands.extend(collect_muse_media_candidates(v));
        }
      }
      media_cands.extend(collect_muse_media_candidates(payload));
      for dt_val in [ev.get("display_text"), payload.get("display_text"), payload.get("content")] {
        if let Some(dt) = dt_val.and_then(|v| v.as_str()) {
          media_cands.extend(collect_markdown_relative_daemon_images(dt));
          media_cands.extend(collect_muse_bracket_media_tags(dt));
        }
      }
      if !media_cands.is_empty() {
        eprintln!("[muse-media] message.assistant candidates={}", media_cands.len());
        resolve_muse_media_candidates(conn, proxy_url, cookie_header, media_cands, state).await;
      }
      if is_subagent {
        state.settle_deadline = None;
        return None;
      }
      let msg_id_owned = muse_event_message_id(&ev, payload).map(ToString::to_string);
      if let Some(txt) = ev
        .get("display_text")
        .or_else(|| payload.get("display_text"))
        .or_else(|| payload.get("content"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
      {
        append_muse_bubble_text(state, msg_id_owned.as_deref(), txt, progress_tx);
      }
      state.saw_message_done = true;
      state.root_completed_bubbles = state.root_completed_bubbles.saturating_add(1);
      state.need_paragraph_sep = !state.reply_text.trim().is_empty();
      if !state.reply_text.trim().is_empty() || !state.media.is_empty() {
        if muse_turn_still_working(payload, state) {
          state.settle_deadline = None;
        } else {
          let wait_ms = if is_muse_idle_activity(&state.last_activity_code) || state.chat_stream_ended {
            2500
          } else {
            4500
          };
          state.settle_deadline = Some(tokio::time::Instant::now() + Duration::from_millis(wait_ms));
        }
      }
      eprintln!(
        "[muse-stream] message.assistant bubbles={} active_sub={} act={} chat_ended={} settle={}",
        state.root_completed_bubbles,
        state.active_subagent_count,
        state.last_activity_code,
        state.chat_stream_ended,
        state.settle_deadline.is_some()
      );
      None
    }
    _ => {
      if (ev_low.starts_with("tool.")
        || ev_low.contains("tool_call")
        || ev_low.contains("tool_use"))
        && !is_muse_terminal_tool_event(&ev_low)
      {
        state.settle_deadline = None;
      }
      if ev_low.contains("image")
        || ev_low.contains("media")
        || ev_low.contains("file")
        || ev_low.contains("attach")
        || ev_low.contains("artifact")
        || ev_low.contains("content")
        || ev_low.contains("part")
        || ev_low.contains("item")
        || ev_low.contains("message")
        || ev_low.contains("tool")
        || ev_low.contains("presentation")
        || ev_low.contains("placeholder")
        || ev_low.contains("widget")
        || ev_low.contains("resource")
      {
        let mut extra_cands = collect_muse_media_candidates(&ev);
        for dt_val in [
          ev.get("display_text"),
          payload.get("display_text"),
          payload.get("content"),
        ] {
          if let Some(dt) = dt_val.and_then(|v| v.as_str()) {
            extra_cands.extend(collect_markdown_relative_daemon_images(dt));
            extra_cands.extend(collect_muse_bracket_media_tags(dt));
          }
        }
        if !extra_cands.is_empty() {
          eprintln!("[muse-media] event={} candidates={}", ev_name, extra_cands.len());
          resolve_muse_media_candidates(conn, proxy_url, cookie_header, extra_cands, state).await;
        }
      }
      let payload_hint = payload
        .get("approval_id")
        .or_else(|| payload.get("approvalId"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
      let is_terminal_approval_ev = [
        "resolved",
        "approved",
        "denied",
        "auto_allow",
        "dismissed",
        "expired",
        "cancelled",
        "completed",
      ]
      .iter()
      .any(|kw| ev_low.contains(kw));
      let payload_status = payload
        .get("status")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
      let payload_is_terminal = matches!(
        payload_status.as_str(),
        "approved"
          | "auto_allowed"
          | "auto_allow"
          | "denied"
          | "resolved"
          | "timed_out"
          | "cancelled"
          | "completed"
          | "expired"
      );
      if !is_terminal_approval_ev
        && !payload_is_terminal
        && (ev_low.contains("permission")
          || ev_low.contains("approval")
          || ev_low.contains("confirm")
          || ev_low.contains("consent")
          || ev_low.contains("authorize")
          || ev_low.contains("egress")
          || payload_hint.is_some())
      {
        if let Some(approval) = conn
          .fetch_pending_approval_with_retry(ignored_approval_ids, Duration::from_millis(350))
          .await
        {
          if let Some(res) = try_handle_muse_approval(
            conn,
            state,
            ignored_approval_ids,
            auto_approve,
            auto_rounds,
            idle_deadline,
            hard_deadline,
            approval,
          )
          .await
          {
            return Some(res);
          }
          return None;
        }
        if let Some(aid) = payload_hint {
          if !ignored_approval_ids.contains(aid)
            && (payload_status.is_empty() || payload_status == "pending")
          {
            let approval = build_muse_approval_request(payload, aid.to_string());
            if let Some(res) = try_handle_muse_approval(
              conn,
              state,
              ignored_approval_ids,
              auto_approve,
              auto_rounds,
              idle_deadline,
              hard_deadline,
              approval,
            )
            .await
            {
              return Some(res);
            }
            return None;
          }
        }
        eprintln!("[muse-event] ignored non-pending event: {}", ev_name);
      }
      None
    }
  }
}

async fn drain_muse_queued_sub_lines(
  conn: &mut MuseNoiseConn,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  state: &mut MuseStreamState,
  progress_tx: &Option<tokio::sync::mpsc::UnboundedSender<String>>,
  ignored_approval_ids: &mut HashSet<String>,
  auto_approve: Option<&MuseInlineAutoApprove<'_>>,
  auto_rounds: &mut usize,
  idle_deadline: &mut tokio::time::Instant,
  hard_deadline: tokio::time::Instant,
  chat_stream_id: Option<u64>,
) -> Option<ProtocolOutcome<ProtocolReply>> {
  while let Some(line) = conn.queued_sub_lines.pop_front() {
    if let Some(res) = process_muse_event_line(
      conn,
      proxy_url,
      cookie_header,
      &line,
      state,
      progress_tx,
      ignored_approval_ids,
      auto_approve,
      auto_rounds,
      idle_deadline,
      hard_deadline,
    )
    .await
    {
      return Some(res);
    }
  }
  if chat_stream_id.is_some_and(|sid| conn.ended_stream_ids.contains(&sid)) {
    state.chat_stream_ended = true;
    if state.saw_message_done
      && state.active_subagent_count == 0
      && !is_muse_waiting_activity(&state.last_activity_code)
      && state.settle_deadline.is_none()
      && (!state.reply_text.trim().is_empty() || !state.media.is_empty())
    {
      state.settle_deadline = Some(tokio::time::Instant::now() + Duration::from_millis(2500));
    }
  }
  None
}

#[allow(dead_code)]
async fn stream_muse_reply(
  conn: &mut MuseNoiseConn,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  sent_node_id: String,
  progress_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
  ignored_approval_ids: HashSet<String>,
  chat_stream_id: Option<u64>,
  auto_approve: Option<&MuseInlineAutoApprove<'_>>,
) -> ProtocolOutcome<ProtocolReply> {
  stream_muse_reply_with_session(
    conn,
    proxy_url,
    cookie_header,
    sent_node_id,
    None,
    progress_tx,
    ignored_approval_ids,
    chat_stream_id,
    auto_approve,
  )
  .await
}

async fn stream_muse_reply_with_session(
  conn: &mut MuseNoiseConn,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  sent_node_id: String,
  session_id: Option<String>,
  progress_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
  mut ignored_approval_ids: HashSet<String>,
  chat_stream_id: Option<u64>,
  auto_approve: Option<&MuseInlineAutoApprove<'_>>,
) -> ProtocolOutcome<ProtocolReply> {
  let started_at = tokio::time::Instant::now();
  let hard_deadline = started_at + Duration::from_secs(360);
  let mut idle_deadline = started_at + Duration::from_secs(90);
  let mut last_probe_at = Instant::now();
  let mut auto_rounds = 0usize;
  let mut state = MuseStreamState {
    reply_text: String::new(),
    media: Vec::new(),
    seen_media_keys: HashSet::new(),
    sent_node_id,
    session_id,
    execution_id: None,
    seen_message_ids: HashSet::new(),
    root_agent_id: None,
    active_subagent_count: 0,
    appended_msg_ids: HashSet::new(),
    last_emit_at: Instant::now(),
    last_emit_len: 0,
    last_text_at: Instant::now(),
    cur_msg_has_text: false,
    need_paragraph_sep: false,
    saw_message_done: false,
    last_activity_code: String::new(),
    chat_stream_ended: false,
    last_meaningful_event_at: Instant::now(),
    settle_deadline: None,
    root_completed_bubbles: 0,
    last_status_sig: None,
    had_progress_event: false,
  };
  let mut chat_stream_err_status: Option<u64> = None;
  let mut chat_stream_err_body: Vec<u8> = Vec::new();

  'stream_wait: loop {
    while tokio::time::Instant::now() < idle_deadline && tokio::time::Instant::now() < hard_deadline {
    if let Some(res) = drain_muse_queued_sub_lines(
      conn,
      proxy_url,
      cookie_header,
      &mut state,
      &progress_tx,
      &mut ignored_approval_ids,
      auto_approve,
      &mut auto_rounds,
      &mut idle_deadline,
      hard_deadline,
      chat_stream_id,
    )
    .await
    {
      return res;
    }
    if state.had_progress_event {
      idle_deadline = (tokio::time::Instant::now() + Duration::from_secs(75)).min(hard_deadline);
      state.had_progress_event = false;
    }

    let now = tokio::time::Instant::now();
    if let Some(sd) = state.settle_deadline {
      if now >= sd {
        if let Some(approval) = conn.fetch_pending_approval(&ignored_approval_ids).await {
          if let Some(res) = try_handle_muse_approval(
            conn,
            &mut state,
            &mut ignored_approval_ids,
            auto_approve,
            &mut auto_rounds,
            &mut idle_deadline,
            hard_deadline,
            approval,
          )
          .await
          {
            return res;
          }
          continue;
        }
        if let Some(res) = drain_muse_queued_sub_lines(
          conn,
          proxy_url,
          cookie_header,
          &mut state,
          &progress_tx,
          &mut ignored_approval_ids,
          auto_approve,
          &mut auto_rounds,
          &mut idle_deadline,
          hard_deadline,
          chat_stream_id,
        )
        .await
        {
          return res;
        }
        if !state.reply_text.trim().is_empty() || !state.media.is_empty() {
          finalize_muse_reply_media(conn, proxy_url, cookie_header, &mut state).await;
          eprintln!(
            "[muse-stream] exit reason=settle elapsed={}s text_len={} media={}",
            started_at.elapsed().as_secs(),
            state.reply_text.len(),
            state.media.len()
          );
          return ProtocolOutcome::Ok(ProtocolReply {
            text: state.reply_text,
            media: state.media,
            thread_url: None,
          });
        }
        state.settle_deadline = None;
      }
    }

    if state.last_text_at.elapsed() >= Duration::from_secs(1)
      && last_probe_at.elapsed() >= Duration::from_millis(2000)
    {
      last_probe_at = Instant::now();
      if let Some(approval) = conn.fetch_pending_approval(&ignored_approval_ids).await {
        if let Some(res) = try_handle_muse_approval(
          conn,
          &mut state,
          &mut ignored_approval_ids,
          auto_approve,
          &mut auto_rounds,
          &mut idle_deadline,
          hard_deadline,
          approval,
        )
        .await
        {
          return res;
        }
        continue;
      }
      if let Some(res) = drain_muse_queued_sub_lines(
        conn,
        proxy_url,
        cookie_header,
        &mut state,
        &progress_tx,
        &mut ignored_approval_ids,
        auto_approve,
        &mut auto_rounds,
        &mut idle_deadline,
        hard_deadline,
        chat_stream_id,
      )
      .await
      {
        return res;
      }
    }

    let read_timeout = match state.settle_deadline {
      Some(sd) => Duration::from_millis(2500)
        .min(sd.saturating_duration_since(tokio::time::Instant::now()))
        .max(Duration::from_millis(10)),
      None => Duration::from_millis(2500),
    };

    let ev = match conn.read_next_event(read_timeout).await {
      Ok(ev) => ev,
      Err(MuseReadErr::Timeout) => {
        if state.last_meaningful_event_at.elapsed() < Duration::from_secs(60)
          && (is_muse_waiting_activity(&state.last_activity_code) || state.active_subagent_count > 0)
        {
          idle_deadline = (tokio::time::Instant::now() + Duration::from_secs(75)).min(hard_deadline);
        }
        let quiet_ready = state.saw_message_done
          && (!state.reply_text.trim().is_empty() || !state.media.is_empty())
          && ((state.active_subagent_count == 0
            && !is_muse_waiting_activity(&state.last_activity_code)
            && state.last_meaningful_event_at.elapsed() >= Duration::from_secs(8))
            || (state.root_completed_bubbles >= 2
              && state.last_meaningful_event_at.elapsed() >= Duration::from_secs(12))
            || state.last_meaningful_event_at.elapsed() >= Duration::from_secs(60));
        if quiet_ready {
          if let Some(approval) = conn.fetch_pending_approval(&ignored_approval_ids).await {
            if let Some(res) = try_handle_muse_approval(
              conn,
              &mut state,
              &mut ignored_approval_ids,
              auto_approve,
              &mut auto_rounds,
              &mut idle_deadline,
              hard_deadline,
              approval,
            )
            .await
            {
              return res;
            }
            continue;
          }
          finalize_muse_reply_media(conn, proxy_url, cookie_header, &mut state).await;
          eprintln!(
            "[muse-stream] exit reason=quiet_timeout elapsed={}s bubbles={} text_len={} media={}",
            started_at.elapsed().as_secs(),
            state.root_completed_bubbles,
            state.reply_text.len(),
            state.media.len()
          );
          return ProtocolOutcome::Ok(ProtocolReply {
            text: state.reply_text,
            media: state.media,
            thread_url: None,
          });
        }
        if let Some(sd) = state.settle_deadline {
          if tokio::time::Instant::now() >= sd {
            if let Some(approval) = conn.fetch_pending_approval(&ignored_approval_ids).await {
              if let Some(res) = try_handle_muse_approval(
                conn,
                &mut state,
                &mut ignored_approval_ids,
                auto_approve,
                &mut auto_rounds,
                &mut idle_deadline,
                hard_deadline,
                approval,
              )
              .await
              {
                return res;
              }
              continue;
            }
            if !state.reply_text.trim().is_empty() || !state.media.is_empty() {
              finalize_muse_reply_media(conn, proxy_url, cookie_header, &mut state).await;
              eprintln!(
                "[muse-stream] exit reason=settle_after_timeout elapsed={}s text_len={} media={}",
                started_at.elapsed().as_secs(),
                state.reply_text.len(),
                state.media.len()
              );
              return ProtocolOutcome::Ok(ProtocolReply {
                text: state.reply_text,
                media: state.media,
                thread_url: None,
              });
            }
            state.settle_deadline = None;
          }
        }
        if state.last_text_at.elapsed() >= Duration::from_secs(1)
          && last_probe_at.elapsed() >= Duration::from_millis(2000)
        {
          last_probe_at = Instant::now();
          if let Some(approval) = conn.fetch_pending_approval(&ignored_approval_ids).await {
            if let Some(res) = try_handle_muse_approval(
              conn,
              &mut state,
              &mut ignored_approval_ids,
              auto_approve,
              &mut auto_rounds,
              &mut idle_deadline,
              hard_deadline,
              approval,
            )
            .await
            {
              return res;
            }
            continue;
          }
        }
        continue;
      }
      Err(MuseReadErr::Fatal(_)) => break,
    };

    match ev {
      MuseStreamEvent::Response {
        stream_id,
        status,
        body,
        end_body,
      } => {
        if chat_stream_id == Some(stream_id) && !(200..300).contains(&status) {
          chat_stream_err_status = Some(status);
          chat_stream_err_body.extend_from_slice(&body);
          if end_body {
            let detail = serde_json::from_slice::<Value>(&chat_stream_err_body)
              .map(|v| format_muse_fs_error_detail(&v))
              .unwrap_or_else(|_| {
                String::from_utf8_lossy(&chat_stream_err_body)
                  .split_whitespace()
                  .collect::<Vec<_>>()
                  .join(" ")
                  .chars()
                  .take(180)
                  .collect()
              });
            return ProtocolOutcome::FallbackWebView(if detail.is_empty() {
              format!("Muse chat.stream returned HTTP {status}")
            } else {
              format!("Muse chat.stream returned HTTP {status}: {detail}")
            });
          }
          continue;
        }
        if chat_stream_id == Some(stream_id) && end_body {
          state.chat_stream_ended = true;
          if state.saw_message_done
            && state.active_subagent_count == 0
            && !is_muse_waiting_activity(&state.last_activity_code)
            && state.settle_deadline.is_none()
            && (!state.reply_text.trim().is_empty() || !state.media.is_empty())
          {
            state.settle_deadline = Some(tokio::time::Instant::now() + Duration::from_millis(2500));
          }
        }
        conn.push_sub_bytes(&body);
      }
      MuseStreamEvent::BodyChunk {
        stream_id,
        data,
        end_body,
      } => {
        if chat_stream_id == Some(stream_id) {
          if let Some(status) = chat_stream_err_status {
            chat_stream_err_body.extend_from_slice(&data);
            if end_body {
              let detail = serde_json::from_slice::<Value>(&chat_stream_err_body)
                .map(|v| format_muse_fs_error_detail(&v))
                .unwrap_or_else(|_| {
                  String::from_utf8_lossy(&chat_stream_err_body)
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(180)
                    .collect()
                });
              return ProtocolOutcome::FallbackWebView(if detail.is_empty() {
                format!("Muse chat.stream returned HTTP {status}")
              } else {
                format!("Muse chat.stream returned HTTP {status}: {detail}")
              });
            }
            continue;
          }
        }
        if chat_stream_id == Some(stream_id) && end_body {
          state.chat_stream_ended = true;
          if state.saw_message_done
            && state.active_subagent_count == 0
            && !is_muse_waiting_activity(&state.last_activity_code)
            && state.settle_deadline.is_none()
            && (!state.reply_text.trim().is_empty() || !state.media.is_empty())
          {
            state.settle_deadline = Some(tokio::time::Instant::now() + Duration::from_millis(2500));
          }
        }
        conn.push_sub_bytes(&data);
      }
      MuseStreamEvent::Reset {
        stream_id,
        code,
        reason,
      } => {
        if chat_stream_id == Some(stream_id) {
          state.chat_stream_ended = true;
          if state.reply_text.trim().is_empty() && state.media.is_empty() && !state.saw_message_done {
            let trimmed_reason = reason.trim();
            return ProtocolOutcome::FallbackWebView(if trimmed_reason.is_empty() {
              format!("Muse chat.stream reset ({code})")
            } else {
              format!("Muse chat.stream reset ({code}): {trimmed_reason}")
            });
          }
          if state.saw_message_done
            && state.active_subagent_count == 0
            && !is_muse_waiting_activity(&state.last_activity_code)
            && state.settle_deadline.is_none()
            && (!state.reply_text.trim().is_empty() || !state.media.is_empty())
          {
            state.settle_deadline = Some(tokio::time::Instant::now() + Duration::from_millis(2500));
          }
        }
      }
    }

    if let Some(res) = drain_muse_queued_sub_lines(
      conn,
      proxy_url,
      cookie_header,
      &mut state,
      &progress_tx,
      &mut ignored_approval_ids,
      auto_approve,
      &mut auto_rounds,
      &mut idle_deadline,
      hard_deadline,
      chat_stream_id,
    )
    .await
    {
      return res;
    }
    if state.had_progress_event {
      idle_deadline = (tokio::time::Instant::now() + Duration::from_secs(75)).min(hard_deadline);
      state.had_progress_event = false;
    }
  }

  if tokio::time::Instant::now() < hard_deadline {
    if let Some(approval) = conn.fetch_pending_approval(&ignored_approval_ids).await {
      if let Some(res) = try_handle_muse_approval(
        conn,
        &mut state,
        &mut ignored_approval_ids,
        auto_approve,
        &mut auto_rounds,
        &mut idle_deadline,
        hard_deadline,
        approval,
      )
      .await
      {
        return res;
      }
      if tokio::time::Instant::now() < idle_deadline {
        continue 'stream_wait;
      }
    }
  }
  break 'stream_wait;
  }

  if state.reply_text.trim().is_empty()
    && state.media.is_empty()
    && !state.sent_node_id.trim().is_empty()
  {
    try_recover_muse_reply_from_history(conn, proxy_url, cookie_header, &mut state).await;
  }

  if !state.reply_text.trim().is_empty() || !state.media.is_empty() {
    finalize_muse_reply_media(conn, proxy_url, cookie_header, &mut state).await;
    eprintln!(
      "[muse-stream] exit reason=loop_end elapsed={}s bubbles={} text_len={} media={}",
      started_at.elapsed().as_secs(),
      state.root_completed_bubbles,
      state.reply_text.len(),
      state.media.len()
    );
    ProtocolOutcome::Ok(ProtocolReply {
      text: state.reply_text,
      media: state.media,
      thread_url: None,
    })
  } else {
    eprintln!(
      "[muse-stream] exit reason=fallback_empty elapsed={}s",
      started_at.elapsed().as_secs()
    );
    ProtocolOutcome::FallbackWebView(
      "The Muse native protocol has not received a complete reply yet (the server may have timed out or the connection dropped); tap Sync reply or try again later"
        .to_string(),
    )
  }
}

#[cfg_attr(not(desktop), allow(dead_code))]
pub async fn send_and_stream_reply(
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  prompt: &str,
  attachments: &[DirectUploadAttachment],
  progress_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
) -> ProtocolOutcome<ProtocolReply> {
  send_and_stream_reply_with_auto_approve(
    proxy_url,
    cookie_header,
    prompt,
    attachments,
    progress_tx,
    None,
    None,
  )
  .await
}

pub async fn send_and_stream_reply_with_auto_approve(
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  prompt: &str,
  attachments: &[DirectUploadAttachment],
  progress_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
  auto_approve: Option<&MuseInlineAutoApprove<'_>>,
  checkpoint: Option<SubmissionCheckpoint<'_, bool>>,
) -> ProtocolOutcome<ProtocolReply> {
  send_and_stream_reply_in_session(
    proxy_url,
    cookie_header,
    None,
    prompt,
    attachments,
    progress_tx,
    auto_approve,
    checkpoint,
  )
  .await
}

fn side_chat_account_lock(account_uuid: &str) -> Arc<tokio::sync::Mutex<()>> {
  static LOCKS: OnceLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = OnceLock::new();
  let key = account_uuid.trim().to_ascii_lowercase();
  let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
  let mut guard = map.lock().unwrap_or_else(|e| e.into_inner());
  Arc::clone(
    guard
      .entry(key)
      .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
  )
}

pub const BRAIN_SIDE_CHAT_TITLE: &str = "Wasis built-in brain side chat";

pub async fn send_side_chat_prompt(
  account_uuid: &str,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  prompt: &str,
) -> ProtocolOutcome<ProtocolReply> {
  send_side_chat_prompt_with_title(account_uuid, "Wasis translation side chat", proxy_url, cookie_header, prompt)
    .await
}

pub async fn send_side_chat_prompt_with_title(
  account_uuid: &str,
  title: &str,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  prompt: &str,
) -> ProtocolOutcome<ProtocolReply> {
  if cookie_header.trim().is_empty() {
    return ProtocolOutcome::NeedsAuth("Missing Muse login Cookie".to_string());
  }
  let _side_chat_guard = side_chat_account_lock(account_uuid).lock_owned().await;
  let client = match build_protocol_http_client(proxy_url, 30) {
    Ok(c) => c,
    Err(e) => return ProtocolOutcome::FallbackWebView(e),
  };
  let mut conn = match connect_muse_noise(&client, proxy_url, cookie_header).await {
    ProtocolOutcome::Ok(c) => c,
    ProtocolOutcome::NeedsAuth(m) => return ProtocolOutcome::NeedsAuth(m),
    ProtocolOutcome::FallbackWebView(m) => return ProtocolOutcome::FallbackWebView(m),
    ProtocolOutcome::NeedsApproval { .. } => unreachable!(),
  };

  let clean_title = title.trim();
  let cache_key = format!("{}::{}", account_uuid.trim().to_ascii_lowercase(), clean_title);

  for attempt in 0..2 {
    let sid = match ensure_side_chat_session(&mut conn, account_uuid, clean_title).await {
      Ok(s) => s,
      Err(err) => return ProtocolOutcome::FallbackWebView(err),
    };

    let base_path = muse_history_path_with_limit(Some(&sid), 1);
    let (base_st, base_val) = match conn
      .unary_json(SERVICE_DAEMON, "GET", &base_path, &[], Duration::from_secs(10))
      .await
    {
      Ok(v) => v,
      Err(err) => return ProtocolOutcome::FallbackWebView(format!("Failed to read the side-chat baseline: {err}")),
    };
    if matches!(base_st, 404 | 410) {
      if attempt == 0 {
        if let Ok(mut map) = side_chat_cache().lock() {
          map.remove(&cache_key);
        }
        continue;
      }
      return ProtocolOutcome::FallbackWebView(format!("Muse side-chat session unavailable (HTTP {base_st})"));
    }
    if !(200..300).contains(&base_st) {
      let detail = format_muse_fs_error_detail(&base_val);
      return ProtocolOutcome::FallbackWebView(if detail.is_empty() {
        format!("Failed to read the side-chat baseline (HTTP {base_st})")
      } else {
        format!("Failed to read the side-chat baseline (HTTP {base_st}): {detail}")
      });
    }
    let base_root = match unwrap_muse_api_result(&base_val) {
      Ok(r) => r,
      Err(detail) => {
        if attempt == 0
          && (detail.contains("404") || detail.to_ascii_lowercase().contains("not found"))
        {
          if let Ok(mut map) = side_chat_cache().lock() {
            map.remove(&cache_key);
          }
          continue;
        }
        return ProtocolOutcome::FallbackWebView(format!("Failed to read the side-chat baseline: {detail}"));
      }
    };
    let baseline: i64 = base_root
      .get("chat_events")
      .or_else(|| base_root.get("data").and_then(|d| d.get("chat_events")))
      .and_then(|v| v.as_array())
      .map(|evs| {
        evs
          .iter()
          .filter_map(|e| e.get("seq").and_then(|s| s.as_i64()))
          .max()
          .unwrap_or(0)
      })
      .unwrap_or(0);

    let node_id = Uuid::new_v4().hyphenated().to_string();
    let chat_body = serde_json::json!({
      "items": [{ "type": "text", "text": prompt }],
      "node_id": node_id,
      "capabilities": {},
      "session_id": sid,
    })
    .to_string();
    let stream_sid = conn.alloc_stream_id();
    if let Err(e) = conn
      .send_request_with_id(stream_sid, SERVICE_DAEMON, "POST", "/chat/stream", chat_body.as_bytes())
      .await
    {
      return ProtocolOutcome::FallbackWebView(format!("Muse side-chat send failed: {e}"));
    }

    let poll_path = muse_history_path_with_limit(Some(&sid), 10);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(45);
    while tokio::time::Instant::now() < deadline {
      if let Some(stream_err) = conn.stream_errors.remove(&stream_sid) {
        return ProtocolOutcome::FallbackWebView(format!("Muse side-chat request failed: {stream_err}"));
      }
      tokio::time::sleep(Duration::from_millis(700)).await;
      let Ok((st, hist_val)) = conn
        .unary_json(SERVICE_DAEMON, "GET", &poll_path, &[], Duration::from_secs(10))
        .await
      else {
        continue;
      };
      if let Some(stream_err) = conn.stream_errors.remove(&stream_sid) {
        return ProtocolOutcome::FallbackWebView(format!("Muse side-chat request failed: {stream_err}"));
      }
      if !(200..300).contains(&st) {
        continue;
      }
      let Ok(root) = unwrap_muse_api_result(&hist_val) else {
        continue;
      };
      let Some(events) = root
        .get("chat_events")
        .or_else(|| root.get("data").and_then(|d| d.get("chat_events")))
        .and_then(|v| v.as_array())
      else {
        continue;
      };
      let mut sorted: Vec<&Value> = events.iter().collect();
      sorted.sort_by_key(|ev| ev.get("seq").and_then(|s| s.as_i64()).unwrap_or(0));

      let mut matched_user_seq = baseline;
      let mut matched_user_msg_id: Option<String> = None;
      for ev in &sorted {
        let seq = ev.get("seq").and_then(|s| s.as_i64()).unwrap_or(0);
        if seq <= baseline {
          continue;
        }
        if history_entry_role(ev) == "user" && muse_user_matches(ev, &node_id) {
          matched_user_seq = seq;
          matched_user_msg_id = muse_field(ev, "message_id")
            .or_else(|| muse_field(ev, "id"))
            .map(ToString::to_string);
        }
      }
      if baseline == 0 && matched_user_msg_id.is_none() {
        continue;
      }

      for ev in sorted {
        let ev_name = ev
          .get("event_name")
          .or_else(|| ev.get("event"))
          .and_then(|v| v.as_str());
        if ev_name != Some("message.assistant") {
          continue;
        }
        let seq = ev.get("seq").and_then(|s| s.as_i64()).unwrap_or(0);
        if seq <= matched_user_seq {
          continue;
        }
        let payload = ev.get("payload").unwrap_or(ev);
        let reply_to = ev
          .get("reply_to_message_id")
          .or_else(|| payload.get("reply_to_message_id"))
          .and_then(|v| v.as_str())
          .map(str::trim)
          .filter(|s| !s.is_empty());
        if let (Some(expected_uid), Some(target)) = (matched_user_msg_id.as_deref(), reply_to) {
          if target != expected_uid {
            continue;
          }
        }
        let msg_id = payload
          .get("message_id")
          .or_else(|| ev.get("message_id"))
          .and_then(|v| v.as_str())
          .map(str::trim)
          .filter(|s| !s.is_empty());
        if let (Some(target), Some(mid)) = (reply_to, msg_id) {
          if target == mid {
            continue;
          }
        }
        let status_low = payload
          .get("status")
          .and_then(|v| v.as_str())
          .map(|s| s.trim().to_ascii_lowercase())
          .unwrap_or_default();
        if status_low.is_empty()
          || matches!(
            status_low.as_str(),
            "streaming" | "pending" | "in_progress" | "running" | "generating"
          )
        {
          continue;
        }
        let reply_text = payload
          .get("display_text")
          .or_else(|| payload.get("content"))
          .and_then(|v| v.as_str())
          .map(str::trim)
          .filter(|s| !s.is_empty())
          .map(ToString::to_string);
        if let Some(text) = reply_text {
          return ProtocolOutcome::Ok(ProtocolReply {
            text,
            media: Vec::new(),
            thread_url: None,
          });
        }
      }
    }

    return ProtocolOutcome::FallbackWebView("Timed out waiting for the Muse side-chat translation reply; please retry later".to_string());
  }
  ProtocolOutcome::FallbackWebView("Muse side-chat session rebuild failed".to_string())
}

#[allow(clippy::too_many_arguments)]
pub async fn send_side_chat_stream_reply(
  account_uuid: &str,
  title: &str,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  prompt: &str,
  attachments: &[DirectUploadAttachment],
  progress_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
  auto_approve: Option<&MuseInlineAutoApprove<'_>>,
  checkpoint: Option<SubmissionCheckpoint<'_, bool>>,
) -> ProtocolOutcome<ProtocolReply> {
  if cookie_header.trim().is_empty() {
    return ProtocolOutcome::NeedsAuth("Missing Muse login Cookie".to_string());
  }
  let _side_chat_guard = side_chat_account_lock(account_uuid).lock_owned().await;
  let client = match build_protocol_http_client(proxy_url, 30) {
    Ok(c) => c,
    Err(e) => return ProtocolOutcome::FallbackWebView(e),
  };
  let mut conn = match connect_muse_noise(&client, proxy_url, cookie_header).await {
    ProtocolOutcome::Ok(c) => c,
    ProtocolOutcome::NeedsAuth(m) => return ProtocolOutcome::NeedsAuth(m),
    ProtocolOutcome::FallbackWebView(m) => return ProtocolOutcome::FallbackWebView(m),
    ProtocolOutcome::NeedsApproval { .. } => unreachable!(),
  };

  let clean_title = title.trim();
  let cache_key = format!("{}::{}", account_uuid.trim().to_ascii_lowercase(), clean_title);

  for attempt in 0..2 {
    let sid = match ensure_side_chat_session(&mut conn, account_uuid, clean_title).await {
      Ok(s) => s,
      Err(err) => return ProtocolOutcome::FallbackWebView(err),
    };
    let res = send_on_connected_muse(
      &mut conn,
      proxy_url,
      cookie_header,
      Some(&sid),
      prompt,
      attachments,
      progress_tx.clone(),
      auto_approve,
      checkpoint,
    )
    .await;
    match res {
      ProtocolOutcome::FallbackWebView(ref msg)
        if attempt == 0 && (msg.contains("404") || msg.to_ascii_lowercase().contains("not found")) =>
      {
        if let Ok(mut map) = side_chat_cache().lock() {
          map.remove(&cache_key);
        }
        continue;
      }
      other => return other,
    }
  }
  ProtocolOutcome::FallbackWebView("Muse side-chat session rebuild failed".to_string())
}

async fn send_and_stream_reply_in_session(
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  session_id: Option<&str>,
  prompt: &str,
  attachments: &[DirectUploadAttachment],
  progress_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
  auto_approve: Option<&MuseInlineAutoApprove<'_>>,
  checkpoint: Option<SubmissionCheckpoint<'_, bool>>,
) -> ProtocolOutcome<ProtocolReply> {
  if cookie_header.trim().is_empty() {
    return ProtocolOutcome::NeedsAuth("Missing Muse login cookie".to_string());
  }
  let client = match build_protocol_http_client(proxy_url, 30) {
    Ok(c) => c,
    Err(e) => return ProtocolOutcome::FallbackWebView(e),
  };

  let mut conn = match connect_muse_noise(&client, proxy_url, cookie_header).await {
    ProtocolOutcome::Ok(c) => c,
    ProtocolOutcome::NeedsAuth(m) => return ProtocolOutcome::NeedsAuth(m),
    ProtocolOutcome::FallbackWebView(m) => return ProtocolOutcome::FallbackWebView(m),
    ProtocolOutcome::NeedsApproval { .. } => unreachable!(),
  };

  send_on_connected_muse(
    &mut conn,
    proxy_url,
    cookie_header,
    session_id,
    prompt,
    attachments,
    progress_tx,
    auto_approve,
    checkpoint,
  )
  .await
}

#[allow(clippy::too_many_arguments)]
async fn send_on_connected_muse(
  conn: &mut MuseNoiseConn,
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  session_id: Option<&str>,
  prompt: &str,
  attachments: &[DirectUploadAttachment],
  progress_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
  auto_approve: Option<&MuseInlineAutoApprove<'_>>,
  checkpoint: Option<SubmissionCheckpoint<'_, bool>>,
) -> ProtocolOutcome<ProtocolReply> {
  let clean_sid = session_id.map(str::trim).filter(|s| !s.is_empty());
  let sub_body = if let Some(sid) = clean_sid {
    serde_json::json!({ "delta_stream": true, "session_id": sid }).to_string()
  } else {
    serde_json::json!({ "delta_stream": true }).to_string()
  };
  if let Err(e) = conn
    .send_request_with_id(1, SERVICE_DAEMON, "POST", "/chat/subscribe", sub_body.as_bytes())
    .await
  {
    return ProtocolOutcome::FallbackWebView(format!("Failed to send Muse chat.subscribe: {e}"));
  }

  let mut items = if attachments.is_empty() {
    Vec::new()
  } else {
    match upload_muse_attachments(conn, attachments).await {
      Ok(v) => v,
      Err(e) => return ProtocolOutcome::FallbackWebView(e),
    }
  };
  let effective_prompt = if prompt.trim().is_empty() && !items.is_empty() {
    "Please review and process the attachment I uploaded."
  } else {
    prompt
  };
  if !effective_prompt.trim().is_empty() || items.is_empty() {
    items.push(serde_json::json!({ "type": "text", "text": effective_prompt }));
  }

  let node_id = Uuid::new_v4().hyphenated().to_string();
  let mut chat_json = serde_json::json!({
    "items": items,
    "node_id": node_id,
    "capabilities": ["delta_stream"]
  });
  if let Some(sid) = clean_sid {
    chat_json["session_id"] = serde_json::Value::String(sid.to_string());
  }
  let chat_body = chat_json.to_string();
  let stream_sid = conn.alloc_stream_id();
  if let Some(checkpoint) = checkpoint {
    if let Err(error) = checkpoint(true).await {
      return ProtocolOutcome::FallbackWebView(error);
    }
  }
  if let Err(e) = conn
    .send_request_with_id(stream_sid, SERVICE_DAEMON, "POST", "/chat/stream", chat_body.as_bytes())
    .await
  {
    return ProtocolOutcome::FallbackWebView(format!("Failed to send Muse chat.stream: {e}"));
  }

  stream_muse_reply_with_session(
    conn,
    proxy_url,
    cookie_header,
    node_id,
    clean_sid.map(ToString::to_string),
    progress_tx,
    HashSet::new(),
    Some(stream_sid),
    auto_approve,
  )
  .await
}

pub async fn resolve_approval_and_resume_in_session(
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  session_id: Option<&str>,
  approval_id: &str,
  decision: &str,
  expected_message_revision: Option<i64>,
  allow_always_scope: Option<&str>,
  extra_ignored_ids: Option<&HashSet<String>>,
  progress_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
) -> ProtocolOutcome<ProtocolReply> {
  if cookie_header.trim().is_empty() {
    return ProtocolOutcome::NeedsAuth("Missing Muse login cookie".to_string());
  }
  let clean_aid = approval_id.trim();
  if clean_aid.is_empty() {
    return ProtocolOutcome::FallbackWebView("Muse approval is missing approval_id".to_string());
  }
  if clean_aid.contains('/')
    || clean_aid.contains('?')
    || clean_aid.contains('#')
    || clean_aid.contains('\\')
    || clean_aid.contains("..")
  {
    return ProtocolOutcome::FallbackWebView("Muse approval ID format is invalid".to_string());
  }
  let client = match build_protocol_http_client(proxy_url, 25) {
    Ok(c) => c,
    Err(e) => return ProtocolOutcome::FallbackWebView(e),
  };

  let mut conn = match connect_muse_noise(&client, proxy_url, cookie_header).await {
    ProtocolOutcome::Ok(c) => c,
    ProtocolOutcome::NeedsAuth(m) => return ProtocolOutcome::NeedsAuth(m),
    ProtocolOutcome::FallbackWebView(m) => return ProtocolOutcome::FallbackWebView(m),
    ProtocolOutcome::NeedsApproval { .. } => unreachable!(),
  };

  let clean_sid = session_id.map(str::trim).filter(|s| !s.is_empty());
  let sub_body = if let Some(sid) = clean_sid {
    serde_json::json!({ "delta_stream": true, "session_id": sid }).to_string()
  } else {
    serde_json::json!({ "delta_stream": true }).to_string()
  };
  if let Err(e) = conn
    .send_request_with_id(1, SERVICE_DAEMON, "POST", "/chat/subscribe", sub_body.as_bytes())
    .await
  {
    return ProtocolOutcome::FallbackWebView(format!("Failed to send Muse chat.subscribe: {e}"));
  }
  conn.await_subscribe_ack(Duration::from_secs(2)).await;

  let mut used_decision = decision.to_string();
  let mut res = conn
    .decide_approval(
      clean_aid,
      &used_decision,
      expected_message_revision,
      allow_always_scope,
      Duration::from_secs(15),
    )
    .await;
  if let Ok((st, _)) = &res {
    if matches!(*st, 400 | 422) && used_decision.to_ascii_lowercase().contains("always") {
      used_decision = "allow_once".to_string();
      res = conn
        .decide_approval(
          clean_aid,
          &used_decision,
          expected_message_revision,
          None,
          Duration::from_secs(15),
        )
        .await;
    }
  }
  let (status, resp_val) = match res {
    Ok(r) => r,
    Err(e) => return ProtocolOutcome::FallbackWebView(format!("Failed to submit Muse approval: {e}")),
  };
  if status == 401 || status == 403 {
    return ProtocolOutcome::NeedsAuth("Muse login has expired".to_string());
  }
  if !(200..300).contains(&status) && !matches!(status, 404 | 409 | 410) {
    return ProtocolOutcome::FallbackWebView(format!("Muse approval submission returned HTTP {status}: {resp_val}"));
  }

  let mut ignored_ids = extra_ignored_ids.cloned().unwrap_or_default();
  ignored_ids.insert(clean_aid.to_string());
  stream_muse_reply_with_session(
    &mut conn,
    proxy_url,
    cookie_header,
    String::new(),
    clean_sid.map(ToString::to_string),
    progress_tx,
    ignored_ids,
    None,
    None,
  )
  .await
}

#[allow(dead_code)]
pub async fn resolve_approval_and_resume(
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  approval_id: &str,
  decision: &str,
  expected_message_revision: Option<i64>,
  allow_always_scope: Option<&str>,
  progress_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
) -> ProtocolOutcome<ProtocolReply> {
  resolve_approval_and_resume_in_session(
    proxy_url,
    cookie_header,
    None,
    approval_id,
    decision,
    expected_message_revision,
    allow_always_scope,
    None,
    progress_tx,
  )
  .await
}

pub async fn poll_and_decide_pending_approvals<F>(
  proxy_url: Option<&url::Url>,
  cookie_header: &str,
  pick_decision: F,
) -> Result<usize, String>
where
  F: Fn(&DirectApprovalRequest) -> Option<String>,
{
  if cookie_header.trim().is_empty() {
    return Ok(0);
  }
  let client = build_protocol_http_client(proxy_url, 15)?;
  let mut conn = match connect_muse_noise(&client, proxy_url, cookie_header).await {
    ProtocolOutcome::Ok(c) => c,
    ProtocolOutcome::NeedsAuth(m) | ProtocolOutcome::FallbackWebView(m) => return Err(m),
    ProtocolOutcome::NeedsApproval { .. } => return Ok(0),
  };
  let pending = conn.fetch_all_pending_approvals().await;
  if pending.is_empty() {
    return Ok(0);
  }
  let mut resolved_count = 0usize;
  for req in pending {
    let Some(raw_decision) = pick_decision(&req) else {
      continue;
    };
    if let Ok((status, _)) = conn
      .decide_approval(
        &req.approval_id,
        &raw_decision,
        req.message_revision,
        req.allow_always_scope.as_deref(),
        Duration::from_secs(10),
      )
      .await
    {
      if (200..300).contains(&status) {
        resolved_count += 1;
      }
    }
  }
  Ok(resolved_count)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn pb_codec_roundtrip_and_noise_pattern_valid() {
    let encoded = PbWriter::new()
      .uint(1, 42)
      .string(2, "/chat/stream")
      .bool(5, true)
      .finish();
    let decoded = pb_decode(&encoded).unwrap();
    assert_eq!(pb_get(&decoded, 1).unwrap().int, Some(42));
    assert_eq!(pb_get(&decoded, 2).unwrap().bytes, Some(b"/chat/stream".as_slice()));
    assert_eq!(pb_get(&decoded, 5).unwrap().int, Some(1));
    assert!(snow::Builder::new(NOISE_PATTERN.parse().unwrap()).generate_keypair().is_ok());

    assert_eq!(
      resolve_noise_ws_url("https://us-east.metaaivm.com").as_str(),
      "wss://us-east.metaaivm.com/v1/noise"
    );
    assert_eq!(
      resolve_noise_ws_url("gw2.metaaivm.com:8443").as_str(),
      "wss://gw2.metaaivm.com:8443/v1/noise"
    );
    assert_eq!(resolve_noise_ws_url("vm-123.internal").as_str(), DEFAULT_MUSE_NOISE_WS);
    assert_eq!(resolve_noise_ws_url("10.0.0.5:8080").as_str(), DEFAULT_MUSE_NOISE_WS);
    assert_eq!(resolve_noise_ws_url("").as_str(), DEFAULT_MUSE_NOISE_WS);
  }

  #[test]
  fn parse_muse_subscription_rsc_extracts_usage_and_topup() {
    let rsc = "0:[\"$\",\"$L1\",null,{}]\n1:{\"subscription\":{\"subscriptionType\":\"PAID\",\"tier\":{\"name\":\"Plus\"},\"usage\":{\"state\":\"ACTIVE\",\"percentUsed\":42.4,\"quotaStatus\":\"NORMAL\"},\"topupBalance\":30,\"topupTotal\":100}}\n";
    let (qt, rem, detail) = parse_muse_subscription_response(rsc).expect("should parse rsc");
    assert_eq!(qt.as_deref(), Some("已使用 42%"));
    assert_eq!(rem, Some(58));
    assert_eq!(detail.plan_label, "Plus");
    assert_eq!(detail.plan_used_percent, Some(42));
    assert_eq!(detail.extra_label.as_deref(), Some("额外的使用额度"));
    assert_eq!(detail.extra_value.as_deref(), Some("已使用 70%"));
    assert_eq!(detail.extra_used_percent, Some(70));
    assert_eq!(
      extract_muse_sub_action_id_from_script("createServerReference)(\"40e0249eeae158685b6a8d0c3b203f53dd4f2c7d63\",\"x\",\"fetchSubscriptionAction\")").as_deref(),
      Some("40e0249eeae158685b6a8d0c3b203f53dd4f2c7d63")
    );
  }

  #[test]
  fn detect_mime_and_collect_multi_bubble_transcript_media() {
    assert_eq!(
      detect_mime_from_magic(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
      Some("image/png")
    );
    assert_eq!(detect_mime_from_magic(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
    assert_eq!(detect_mime_from_magic(b"%PDF-1.7"), Some("application/pdf"));

    let transcript = serde_json::json!({
      "messages": [
        { "role": "user", "content": [{ "type": "text", "text": "画一张南极图" }] },
        { "role": "assistant", "content": [{ "type": "text", "text": "生成好了，南极的冰原风光。" }] },
        {
          "role": "assistant",
          "content": [
            { "type": "image", "data_base64": "aGVsbG8=", "mime_type": "image/png", "filename": "antarctica.png" }
          ]
        },
        {
          "role": "tool",
          "content": [
            { "type": "image_url", "image_url": { "url": "/fs/raw/workspace/out.jpg" } }
          ]
        },
        { "role": "assistant", "content": [{ "type": "text", "text": "想要换个风格的话跟我说一声。" }] }
      ]
    });
    let msgs = transcript.get("messages").and_then(|v| v.as_array()).unwrap();
    let start_idx = msgs
      .iter()
      .rposition(|m| m.get("role").and_then(|r| r.as_str()) == Some("user"))
      .map(|idx| idx + 1)
      .unwrap_or(0);
    let mut cands = Vec::new();
    for m in &msgs[start_idx..] {
      cands.extend(collect_muse_media_candidates(m));
    }
    assert_eq!(cands.len(), 2);
    assert_eq!(cands[0].kind, "image");
    assert!(matches!(cands[0].source, MuseMediaSource::DataUrl(ref u) if u == "data:image/png;base64,aGVsbG8="));
    assert_eq!(cands[1].kind, "image");
    assert!(matches!(cands[1].source, MuseMediaSource::DaemonPath(ref p) if p == "workspace/out.jpg"));
  }

  #[test]
  fn normalize_daemon_path_and_extract_resources_and_tool_call_metadata() {
    assert_eq!(
      normalize_muse_daemon_rel_path("sandbox://workspace/antarctica.png?v=1").as_deref(),
      Some("workspace/antarctica.png")
    );
    assert_eq!(
      normalize_muse_daemon_rel_path("https://vm.metaaivm.com/media/raw/workspace/a/b.jpg?w=800").as_deref(),
      Some("workspace/a/b.jpg")
    );
    assert_eq!(
      normalize_muse_daemon_rel_path("/home/hatch/workspace/img.webp").as_deref(),
      Some("workspace/img.webp")
    );
    assert_eq!(
      normalize_muse_daemon_rel_path("/fs/raw/workspace/pic.png").as_deref(),
      Some("workspace/pic.png")
    );

    let top_ev = serde_json::json!({
      "event": "delta.message_done",
      "resources": [
        { "kind": "image", "uri": "sandbox://workspace/top_res.png", "mime_type": "image/png" }
      ],
      "display_text": "完成：![南极](sandbox://workspace/display_img.png)"
    });
    let mut top_cands = collect_muse_media_candidates(top_ev.get("resources").unwrap());
    top_cands.extend(collect_markdown_relative_daemon_images(
      top_ev.get("display_text").unwrap().as_str().unwrap(),
    ));
    assert_eq!(top_cands.len(), 2);
    assert!(matches!(top_cands[0].source, MuseMediaSource::DaemonPath(ref p) if p == "workspace/top_res.png"));
    assert!(matches!(top_cands[1].source, MuseMediaSource::DaemonPath(ref p) if p == "workspace/display_img.png"));

    let transcript_str = serde_json::json!({
      "messages": [
        {
          "role": "assistant",
          "content": [
            {
              "type": "tool_call",
              "result": {
                "metadata": {
                  "file_type": "image",
                  "file_paths": ["/home/hatch/workspace/file_path_img.png"],
                  "output": "{\"media_paths\":[\"workspace/out_media.jpg\"],\"media_type\":\"image\"}"
                }
              },
              "resources": [
                { "kind": "image", "uri": "sandbox://workspace/tool_res.png", "mime_type": "image/png" }
              ]
            },
            {
              "type": "text",
              "text": "图片如下：![preview](sandbox://workspace/md_sandbox.png)"
            }
          ]
        }
      ]
    })
    .to_string();
    let parsed_t = parse_muse_transcript(Some(&Value::String(transcript_str))).unwrap();
    let t_cands = collect_muse_media_candidates(&parsed_t);
    let paths: Vec<&str> = t_cands
      .iter()
      .filter_map(|c| match &c.source {
        MuseMediaSource::DaemonPath(p) => Some(p.as_str()),
        _ => None,
      })
      .collect();
    assert!(paths.contains(&"workspace/file_path_img.png"));
    assert!(paths.contains(&"workspace/out_media.jpg"));
    assert!(paths.contains(&"workspace/tool_res.png"));
    assert!(paths.contains(&"workspace/md_sandbox.png"));
    assert_eq!(
      strip_muse_sandbox_markdown_placeholders("生成好了\n\n![img](sandbox://workspace/a.png)\n\n\n想要换个风格吗"),
      "生成好了\n\n想要换个风格吗"
    );
  }

  #[test]
  fn extract_variants_bracket_tags_subagent_and_history_turn_scoping() {
    let media_grant_url = "https://vm.metaaivm.com/media/raw/workspace/rain.png?media_grant=abc.def";
    let res_obj = serde_json::json!({
      "event": "delta.presentation",
      "payload": {
        "data": {
          "resources": [{
            "kind": "image",
            "uri": "sandbox://workspace/rain.png",
            "mime_type": "image/png",
            "metadata": serde_json::json!({
              "media": {
                "resource_id": "res_1",
                "version": "1",
                "path": "workspace/rain.png",
                "kind": "image",
                "mime_type": "image/png",
                "variants": {
                  "original": media_grant_url
                }
              }
            }).to_string()
          }]
        }
      }
    });
    let cands = collect_muse_media_candidates(&res_obj);
    assert_eq!(cands.len(), 1);
    assert!(matches!(cands[0].source, MuseMediaSource::DaemonPath(ref p) if p == "workspace/rain.png"));
    assert_eq!(cands[0].fallback_http_url.as_deref(), Some(media_grant_url));

    let variants_only = serde_json::json!({
      "media": {
        "variants": { "thumbnail": "https://cdn.example.com/thumb.webp?media_grant=xyz" }
      }
    });
    let vc = collect_muse_media_candidates(&variants_only);
    assert_eq!(vc.len(), 1);
    assert!(matches!(vc[0].source, MuseMediaSource::HttpUrl(ref u) if u == "https://cdn.example.com/thumb.webp?media_grant=xyz"));

    let tagged = "生成好了 [image:image/png workspace/gen/a.png] [0123456789abcdef01.jpg] [file:application/pdf workspace/doc.pdf] [普通括号]";
    let bc = collect_muse_bracket_media_tags(tagged);
    assert_eq!(bc.len(), 3);
    assert!(matches!(bc[0].source, MuseMediaSource::DaemonPath(ref p) if p == "workspace/gen/a.png"));
    assert!(matches!(bc[1].source, MuseMediaSource::DaemonPath(ref p) if p == "0123456789abcdef01.jpg"));
    assert_eq!(bc[2].kind, "document");
    assert_eq!(strip_muse_sandbox_markdown_placeholders(tagged), "生成好了    [普通括号]".trim());

    let nested_sub = serde_json::json!({
      "event": "delta.message_done",
      "payload": {
        "transcript": {
          "messages": [{
            "role": "assistant",
            "content": [{
              "type": "sub_agent",
              "content": [{
                "type": "tool_call",
                "result": {
                  "metadata": {
                    "output": serde_json::json!({
                      "stdout": serde_json::json!({
                        "media_paths": ["workspace/sub/final.png"]
                      }).to_string()
                    }).to_string()
                  }
                }
              }]
            }]
          }]
        }
      }
    });
    let sc = collect_muse_media_candidates(&nested_sub);
    assert_eq!(sc.len(), 1);
    assert!(matches!(sc[0].source, MuseMediaSource::DaemonPath(ref p) if p == "workspace/sub/final.png"));

    let hist = serde_json::json!({
      "chat_events": [
        { "event": "message.user", "payload": { "node_id": "old-node", "content": "旧图" } },
        { "event": "message.assistant", "payload": { "resources": [{ "kind": "image", "uri": "sandbox://workspace/old_turn.png" }] } },
        { "event": "message.user", "payload": { "node_id": "cur-node", "content": "热带雨林" } },
        { "event": "message.assistant", "payload": { "message_id": "m-cur", "resources": [{ "kind": "image", "uri": "sandbox://workspace/cur_turn.png" }] } }
      ]
    });
    let mut seen_ids = HashSet::new();
    seen_ids.insert("m-cur".to_string());
    let hc = extract_current_turn_history_media_candidates(&hist, "cur-node", &seen_ids);
    assert_eq!(hc.len(), 1);
    assert!(matches!(hc[0].source, MuseMediaSource::DaemonPath(ref p) if p == "workspace/cur_turn.png"));
  }

  #[test]
  fn waiting_for_subagents_and_multi_bubble_accumulation() {
    assert!(is_muse_active_activity("waiting_for_subagents"));
    assert!(is_muse_active_activity("working"));
    assert!(!is_muse_active_activity("idle"));
    assert!(!is_muse_active_activity("completed"));

    assert!(muse_message_done_has_pending_work(&serde_json::json!({
      "background_job_id": "job-123"
    })));
    assert!(muse_message_done_has_pending_work(&serde_json::json!({
      "is_background": true
    })));
    assert!(muse_message_done_has_pending_work(&serde_json::json!({
      "placeholders": [{ "placeholder_id": "ph-1", "resolved": false }]
    })));
    assert!(!muse_message_done_has_pending_work(&serde_json::json!({
      "placeholders": [{ "placeholder_id": "ph-1", "resolved": true }]
    })));

    let sub_ev = serde_json::json!({ "event": "delta.text_append", "stream_lane": "subagent" });
    let sub_payload = serde_json::json!({ "text": "internal thought" });
    assert!(is_muse_subagent_event(&sub_ev, &sub_payload));

    let mut state = MuseStreamState {
      reply_text: String::new(),
      media: Vec::new(),
      seen_media_keys: HashSet::new(),
      sent_node_id: "n1".to_string(),
      session_id: None,
      execution_id: None,
      seen_message_ids: HashSet::new(),
      root_agent_id: Some("root-agent".to_string()),
      active_subagent_count: 1,
      appended_msg_ids: HashSet::new(),
      last_emit_at: Instant::now(),
      last_emit_len: 0,
      last_text_at: Instant::now(),
      cur_msg_has_text: false,
      need_paragraph_sep: false,
      saw_message_done: true,
      last_activity_code: "waiting_for_subagents".to_string(),
      chat_stream_ended: false,
      last_meaningful_event_at: Instant::now(),
      settle_deadline: None,
      root_completed_bubbles: 0,
      last_status_sig: None,
      had_progress_event: false,
    };

    assert!(append_muse_bubble_text(&mut state, Some("m1"), "做好了发给你。", &None));
    assert!(muse_turn_still_working(&serde_json::json!({}), &state));
    // Re-sending same bubble id must not duplicate
    assert!(!append_muse_bubble_text(&mut state, Some("m1"), "做好了发给你。", &None));

    // Root agent idle status omitting count resets active_subagent_count back to 0
    assert!(muse_turn_still_working(&serde_json::json!({}), &state));
    let next_code = apply_root_agent_status_update(
      &mut state,
      &serde_json::json!({ "activity_code": "idle" }),
    );
    assert_eq!(next_code, "idle");
    assert_eq!(state.active_subagent_count, 0);
    assert!(append_muse_bubble_text(&mut state, Some("m2"), "做好了，简单单页 PDF。", &None));
    assert!(!muse_turn_still_working(&serde_json::json!({}), &state));
    assert_eq!(state.reply_text, "做好了发给你。\n\n做好了，简单单页 PDF。");

    // Non-waiting activity_code (e.g. "responding") with active_subagent_count == 0 must not hang turn
    state.last_activity_code = "responding".to_string();
    assert!(!muse_turn_still_working(&serde_json::json!({}), &state));

    // Placeholders without explicit resolved:false / active status must not block settle
    assert!(!muse_message_done_has_pending_work(&serde_json::json!({
      "placeholders": [{ "placeholder_id": "ph-pdf", "kind": "file" }]
    })));
    assert!(muse_message_done_has_pending_work(&serde_json::json!({
      "placeholders": [{ "placeholder_id": "ph-pdf", "status": "generating" }]
    })));

    // Completed tool_call in transcript must NOT block completion
    let finished_tool = serde_json::json!({
      "transcript": {
        "messages": [{
          "role": "assistant",
          "content": [{
            "type": "tool_call",
            "status": "completed",
            "result": { "ok": true }
          }]
        }]
      }
    });
    assert!(!muse_message_done_has_pending_work(&finished_tool));

    // Pending/running tool_call without result MUST keep waiting
    let running_tool = serde_json::json!({
      "transcript": {
        "messages": [{
          "role": "assistant",
          "content": [{
            "type": "tool_call",
            "status": "running"
          }]
        }]
      }
    });
    assert!(muse_message_done_has_pending_work(&running_tool));
  }

  #[test]
  fn stale_subagent_state_resets_on_new_root_bubble_and_terminal_tool_keeps_settle() {
    let mut state = MuseStreamState {
      reply_text: "正在做，好了发给你。".to_string(),
      media: Vec::new(),
      seen_media_keys: HashSet::new(),
      sent_node_id: "n2".to_string(),
      session_id: None,
      execution_id: None,
      seen_message_ids: HashSet::new(),
      root_agent_id: Some("root".to_string()),
      active_subagent_count: 1,
      appended_msg_ids: HashSet::new(),
      last_emit_at: Instant::now(),
      last_emit_len: 0,
      last_text_at: Instant::now(),
      cur_msg_has_text: false,
      need_paragraph_sep: true,
      saw_message_done: true,
      last_activity_code: "waiting_for_subagents".to_string(),
      chat_stream_ended: false,
      last_meaningful_event_at: Instant::now(),
      settle_deadline: None,
      root_completed_bubbles: 1,
      last_status_sig: Some((Some("root".to_string()), "waiting_for_subagents".to_string(), 1)),
      had_progress_event: false,
    };

    // Simulate new root bubble start clearing stale subagent wait state
    if state.saw_message_done {
      state.active_subagent_count = 0;
      if is_muse_waiting_activity(&state.last_activity_code) {
        state.last_activity_code = "responding".to_string();
      }
    }
    assert_eq!(state.active_subagent_count, 0);
    assert_eq!(state.last_activity_code, "responding");
    assert!(!muse_turn_still_working(&serde_json::json!({}), &state));

    // Terminal vs non-terminal tool event classification
    assert!(is_muse_terminal_tool_event("tool.completed"));
    assert!(is_muse_terminal_tool_event("tool.result"));
    assert!(!is_muse_terminal_tool_event("tool.start"));
    assert!(!is_muse_terminal_tool_event("tool.call"));

    // Duplicate identical agent.status must NOT trigger status_sig_changed
    let same_sig = (Some("root".to_string()), "waiting_for_subagents".to_string(), 1);
    assert_eq!(state.last_status_sig.as_ref(), Some(&same_sig));
  }

  #[test]
  fn extract_current_turn_history_reply_text_matches_sent_node_only() {
    let hist = serde_json::json!({
      "data": {
        "chat_events": [
          { "role": "user", "node_id": "node-old", "display_text": "上一轮问题" },
          { "role": "assistant", "message_id": "msg-old", "display_text": "上一轮旧回复" },
          { "role": "user", "node_id": "node-cur", "display_text": "这一轮问题" },
          { "role": "assistant", "message_id": "msg-cur-1", "payload": { "display_text": "第一段回复" } },
          {
            "role": "assistant",
            "message_id": "msg-cur-2",
            "content": [
              { "type": "thinking", "text": "内部思考忽略" },
              { "type": "text", "text": "第二段结论" }
            ]
          }
        ]
      }
    });

    assert_eq!(
      extract_current_turn_history_reply_text(&hist, "node-cur"),
      "第一段回复\n\n第二段结论"
    );
    assert_eq!(extract_current_turn_history_reply_text(&hist, "node-missing"), "");
    assert_eq!(extract_current_turn_history_reply_text(&hist, ""), "");
  }

  #[test]
  fn muse_user_matches_checks_all_identifier_fields() {
    let entry_msg_id = serde_json::json!({
      "node_id": "other-node",
      "message_id": "target-123"
    });
    assert!(muse_user_matches(&entry_msg_id, "target-123"));
    assert!(!muse_user_matches(&entry_msg_id, "missing"));

    let entry_id = serde_json::json!({
      "origin_id": "x",
      "payload": { "id": "id-456" }
    });
    assert!(muse_user_matches(&entry_id, "id-456"));
  }

  #[test]
  fn build_muse_approval_request_ignores_deny_always_scope() {
    let item = serde_json::json!({
      "approval_id": "ap-scope-1",
      "session_id": "side-sess-99",
      "decision_options": [
        { "kind": "deny_always", "label": { "scope": "wrong_deny_scope" } },
        { "kind": "allow_always", "label": { "scope": "entity" } }
      ]
    });
    let req = build_muse_approval_request(&item, "ap-scope-1".to_string());
    assert_eq!(req.allow_always_scope.as_deref(), Some("entity"));
    assert_eq!(req.conversation_id.as_deref(), Some("side-sess-99"));
  }
}
