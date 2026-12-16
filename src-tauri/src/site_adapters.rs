use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use uuid::Uuid;

const RAW_SERVER_URL: &str = match option_env!("DIEHAO_SERVER_URL") {
  Some(v) => v,
  None => "",
};

const PRO_PUBLIC_KEY_B64: &str = match option_env!("DIEHAO_PRO_PUBLIC_KEY_B64") {
  Some(v) => v,
  None => "",
};

const ADAPTER_SIGN_PREFIX: &str = "DHADP1";

fn server_base_url() -> Option<String> {
  let clean = RAW_SERVER_URL.trim().trim_end_matches('/');
  if clean.starts_with("https://") || clean.starts_with("http://") {
    Some(clean.to_string())
  } else {
    None
  }
}

pub fn has_server_configured() -> bool {
  server_base_url().is_some()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteAdapterConfig {
  pub id: String,
  pub name: String,
  #[serde(default)]
  pub host_patterns: Vec<String>,
  #[serde(default)]
  pub composer_selectors: Vec<String>,
  #[serde(default)]
  pub send_button_selectors: Vec<String>,
  #[serde(default)]
  pub stop_button_selectors: Vec<String>,
  #[serde(default)]
  pub message_list_selectors: Vec<String>,
  #[serde(default)]
  pub assistant_message_selectors: Vec<String>,
  #[serde(default)]
  pub new_chat_selectors: Vec<String>,
  #[serde(default)]
  pub new_chat_url: Option<String>,
  #[serde(default)]
  pub thread_url_patterns: Vec<String>,
  #[serde(default)]
  pub transient_status_words: Vec<String>,
  #[serde(default)]
  pub chat_api_patterns: Vec<String>,
  #[serde(default)]
  pub prefer_enter_submit: bool,
  #[serde(default)]
  pub async_agent: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteAdaptersSnapshot {
  pub adapters: Vec<SiteAdapterConfig>,
  pub override_path: String,
  pub has_overrides: bool,
  pub override_json: String,
}

fn svec(items: &[&str]) -> Vec<String> {
  items.iter().map(|s| (*s).to_string()).collect()
}

pub fn builtin_site_adapters() -> Vec<SiteAdapterConfig> {
  vec![
    SiteAdapterConfig {
      id: "muse".to_string(),
      name: "Muse · Meta".to_string(),
      host_patterns: svec(&["muse.ai", "*.muse.ai"]),
      composer_selectors: svec(&[
        "textarea[placeholder*=\"消息\"]",
        "textarea[placeholder*=\"message\" i]",
        "textarea",
      ]),
      send_button_selectors: svec(&[
        "button[aria-label*=\"发送\"]",
        "button[title*=\"发送\"]",
        "button[aria-label*=\"Send\" i]",
        "button[title*=\"Send\" i]",
        "button[type=\"submit\"]",
      ]),
      stop_button_selectors: svec(&[
        "button[aria-label*=\"停止\"]",
        "button[data-testid*=\"stop\" i]",
      ]),
      message_list_selectors: svec(&["[data-testid=\"message-list\"]"]),
      assistant_message_selectors: svec(&[
        "[data-message-author-role=\"assistant\"]",
        "[data-testid*=\"assistant\" i]",
      ]),
      new_chat_selectors: Vec::new(),
      new_chat_url: None,
      thread_url_patterns: Vec::new(),
      transient_status_words: svec(&[
        "正在预热",
        "预热中",
        "空闲中",
        "已连接",
        "连接中",
        "正在连接",
        "仍在发送中",
        "发送中",
        "努力工作中",
        "工作中",
        "努力思考中",
        "检索中",
        "正在检索",
        "正在回复",
        "回复中",
        "正在分析",
        "分析中",
        "正在查询",
        "查询中",
        "正在处理",
        "处理中",
        "正在生成",
        "生成中",
        "正在准备",
        "准备中",
        "搜索中",
        "正在搜索",
        "正在搜索网页",
        "正在联网搜索",
        "Researching channels",
        "Researching",
        "Searching",
        "加载中",
        "待命中",
      ]),
      chat_api_patterns: svec(&["/api/", "/events", "/chat", "/view"]),
      prefer_enter_submit: false,
      async_agent: true,
    },
    SiteAdapterConfig {
      id: "hark".to_string(),
      name: "Hark".to_string(),
      host_patterns: svec(&["app.hark.com", "*.hark.com", "hark.com"]),
      composer_selectors: svec(&["textarea[placeholder*=\"消息\"]", "textarea"]),
      send_button_selectors: svec(&["button[type=\"submit\"]", "button[aria-label*=\"发送\"]"]),
      stop_button_selectors: svec(&[
        "button[aria-label*=\"停止\"]",
        "button[data-testid*=\"stop\" i]",
      ]),
      message_list_selectors: svec(&["[data-testid=\"message-list\"]"]),
      assistant_message_selectors: svec(&[
        "[data-message-author-role=\"assistant\"]",
        "[data-testid*=\"assistant\" i]",
      ]),
      new_chat_selectors: Vec::new(),
      new_chat_url: None,
      thread_url_patterns: Vec::new(),
      transient_status_words: svec(&[
        "已阅读",
        "给 Hark 发消息",
        "Hark",
        "正在搜索网页",
        "正在搜索",
        "搜索中",
        "正在思考",
        "思考中",
      ]),
      chat_api_patterns: svec(&["/api/messages/send", "/api/messages/", "/api/chat"]),
      prefer_enter_submit: false,
      async_agent: true,
    },
    SiteAdapterConfig {
      id: "cue".to_string(),
      name: "Cue".to_string(),
      host_patterns: svec(&["cue.im", "*.cue.im", "manus.im", "*.manus.im"]),
      composer_selectors: svec(&[
        "textarea",
        "[contenteditable=\"true\"]",
        "[role=\"textbox\"]",
      ]),
      send_button_selectors: svec(&[
        "button[data-testid*=\"send\" i]",
        "button[aria-label*=\"Send\" i]",
        "button[aria-label*=\"发送\"]",
        "button[type=\"submit\"]",
      ]),
      stop_button_selectors: svec(&[
        "button[aria-label*=\"Stop\" i]",
        "button[aria-label*=\"停止\"]",
        "button[data-testid*=\"stop\" i]",
      ]),
      message_list_selectors: svec(&["main", "[role=\"main\"]"]),
      assistant_message_selectors: svec(&[
        "[data-message-author-role=\"assistant\"]",
        "[data-testid*=\"assistant\" i]",
      ]),
      new_chat_selectors: Vec::new(),
      new_chat_url: None,
      thread_url_patterns: svec(&["/chat/"]),
      transient_status_words: svec(&[
        "Cue",
        "Manus",
        "Thinking",
        "Working",
        "正在思考",
        "思考中",
      ]),
      chat_api_patterns: svec(&["/agents.v1.AgentsService/", "/session.v1.SessionService/"]),
      prefer_enter_submit: true,
      async_agent: true,
    },
    SiteAdapterConfig {
      id: "dot".to_string(),
      name: "ChatGPT · Dot".to_string(),
      host_patterns: svec(&["chatgpt.com", "*.chatgpt.com"]),
      composer_selectors: svec(&[
        "#prompt-textarea",
        "textarea[data-id]",
        "div[contenteditable=\"true\"][id=\"prompt-textarea\"]",
        "textarea",
      ]),
      send_button_selectors: svec(&[
        "button[data-testid=\"send-button\"]",
        "button[aria-label*=\"Send\" i]",
        "button[type=\"submit\"]",
      ]),
      stop_button_selectors: svec(&[
        "button[data-testid=\"stop-button\"]",
        "button[aria-label*=\"Stop\" i]",
      ]),
      message_list_selectors: svec(&["main", "[role=\"main\"]"]),
      assistant_message_selectors: svec(&[
        "[data-message-author-role=\"assistant\"]",
        "[data-testid*=\"conversation-turn\" i]",
      ]),
      new_chat_selectors: svec(&["a[href=\"/dots\"]", "button[aria-label*=\"New\" i]"]),
      new_chat_url: Some("https://chatgpt.com/dots".to_string()),
      thread_url_patterns: svec(&["/dots/", "/c/"]),
      transient_status_words: svec(&["Thinking", "Working", "Searching", "正在思考"]),
      chat_api_patterns: svec(&["/grpc", "/backend-api/", "/api/auth/session"]),
      prefer_enter_submit: true,
      async_agent: true,
    },
    SiteAdapterConfig {
      id: "generic".to_string(),
      name: "Generic adapter fallback".to_string(),
      host_patterns: svec(&["*"]),
      composer_selectors: svec(&[
        "textarea",
        "[contenteditable=\"true\"]",
        "[role=\"textbox\"]",
      ]),
      send_button_selectors: svec(&[
        "button[data-testid*=\"send\" i]",
        "button[aria-label*=\"Send\" i]",
        "button[aria-label*=\"发送\"]",
        "button[type=\"submit\"]",
      ]),
      stop_button_selectors: svec(&[
        "button[aria-label*=\"Stop\" i]",
        "button[aria-label*=\"停止\"]",
        "button[data-testid*=\"stop\" i]",
        "[aria-busy=\"true\"]",
      ]),
      message_list_selectors: svec(&[
        "[data-testid=\"message-list\"]",
        "[data-testid*=\"chat-messages\" i]",
        "[data-testid*=\"message-feed\" i]",
      ]),
      assistant_message_selectors: svec(&[
        "[data-message-author-role=\"assistant\"]",
        "[data-role=\"assistant\"]",
        "[data-testid*=\"assistant\" i]",
      ]),
      new_chat_selectors: svec(&[
        "button[aria-label*=\"New chat\" i]",
        "button[aria-label*=\"新对话\"]",
        "button[aria-label*=\"新建\"]",
      ]),
      new_chat_url: None,
      thread_url_patterns: svec(&["/c/", "/chat/", "/app/", "/s/", "cid="]),
      transient_status_words: Vec::new(),
      chat_api_patterns: svec(&[
        "/api/",
        "/chat",
        "/conversation",
        "/completion",
        "/generate",
        "/stream",
      ]),
      prefer_enter_submit: false,
      async_agent: false,
    },
  ]
}

pub fn override_file_path(app_data_dir: &Path) -> PathBuf {
  app_data_dir.join("site_adapters.json")
}

pub fn remote_cache_file_path(app_data_dir: &Path) -> PathBuf {
  app_data_dir.join("site_adapters.remote.json")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteSiteAdaptersCache {
  version: i64,
  raw_payload: String,
  signature: String,
  #[serde(default)]
  updated_at_ms: i64,
}

fn decode_verifying_key(key_b64: &str) -> Result<VerifyingKey, String> {
  let clean = key_b64.trim();
  if clean.is_empty() {
    return Err("Signature verification public key is not configured".to_string());
  }
  let bytes = URL_SAFE_NO_PAD
    .decode(clean)
    .or_else(|_| STANDARD.decode(clean))
    .map_err(|_| "Invalid signature verification public key encoding".to_string())?;
  let arr: [u8; 32] = bytes
    .try_into()
    .map_err(|_| "Invalid signature verification public key length".to_string())?;
  VerifyingKey::from_bytes(&arr).map_err(|_| "Invalid signature verification public key format".to_string())
}

pub fn verify_signed_adapters_with_key(
  version: i64,
  raw_payload: &str,
  sig_b64: &str,
  key_b64: &str,
) -> Result<Vec<SiteAdapterConfig>, String> {
  if version <= 0 || raw_payload.trim().is_empty() || sig_b64.trim().is_empty() {
    return Err("Adapter version or signature is missing".to_string());
  }
  let vk = decode_verifying_key(key_b64)?;
  let sig_bytes = URL_SAFE_NO_PAD
    .decode(sig_b64.trim())
    .map_err(|_| "Invalid adapter signature encoding".to_string())?;
  let sig_arr: [u8; 64] = sig_bytes
    .try_into()
    .map_err(|_| "Invalid adapter signature length".to_string())?;
  let sig = Signature::from_bytes(&sig_arr);
  let msg = format!("{ADAPTER_SIGN_PREFIX}.{version}.{raw_payload}");
  vk.verify_strict(msg.as_bytes(), &sig)
    .map_err(|_| "Adapter signature verification failed".to_string())?;
  parse_overrides_str(raw_payload)
}

fn load_remote_cached_adapters_with_key(
  app_data_dir: &Path,
  key_b64: &str,
) -> Option<(i64, Vec<SiteAdapterConfig>)> {
  let raw = fs::read_to_string(remote_cache_file_path(app_data_dir)).ok()?;
  let cache: RemoteSiteAdaptersCache = serde_json::from_str(&raw).ok()?;
  let adapters = verify_signed_adapters_with_key(
    cache.version,
    &cache.raw_payload,
    &cache.signature,
    key_b64,
  )
  .ok()?;
  Some((cache.version, adapters))
}

fn save_remote_cache_atomic(
  app_data_dir: &Path,
  cache: &RemoteSiteAdaptersCache,
) -> Result<(), String> {
  fs::create_dir_all(app_data_dir).map_err(|e| format!("Failed to create the adapter cache directory: {e}"))?;
  let path = remote_cache_file_path(app_data_dir);
  let tmp = app_data_dir.join(format!("site_adapters.remote.{}.tmp", Uuid::new_v4().simple()));
  let payload =
    serde_json::to_string_pretty(cache).map_err(|e| format!("Failed to serialize the adapter cache: {e}"))?;
  {
    let mut f = File::create(&tmp).map_err(|e| format!("Failed to create the adapter temporary cache: {e}"))?;
    if let Err(e) = f.write_all(payload.as_bytes()) {
      drop(f);
      let _ = fs::remove_file(&tmp);
      return Err(format!("Failed to write the adapter temporary cache: {e}"));
    }
    let _ = f.sync_all();
  }
  #[cfg(windows)]
  if path.exists() {
    let _ = fs::remove_file(&path);
  }
  if let Err(e) = fs::rename(&tmp, &path) {
    let _ = fs::remove_file(&tmp);
    return Err(format!("Failed to replace the adapter cache: {e}"));
  }
  Ok(())
}

pub async fn sync_remote_adapters(app_data_dir: PathBuf) {
  let Some(base_url) = server_base_url() else {
    return;
  };
  let key_b64 = PRO_PUBLIC_KEY_B64.trim();
  if key_b64.is_empty() {
    return;
  }
  let Ok(client) = crate::platform::new_reqwest_client_builder()
    .timeout(Duration::from_secs(10))
    .build()
  else {
    return;
  };

  let cur_ver = load_remote_cached_adapters_with_key(&app_data_dir, key_b64)
    .map(|(v, _)| v)
    .unwrap_or(0);
  let mut req = client.get(format!("{base_url}/v1/adapters/latest"));
  if cur_ver > 0 {
    req = req.header(reqwest::header::IF_NONE_MATCH, format!("\"v{cur_ver}\""));
  }
  let Ok(resp) = req.send().await else {
    return;
  };
  if !resp.status().is_success() {
    return;
  }
  let Ok(body) = resp.text().await else {
    return;
  };
  let Ok(val) = serde_json::from_str::<Value>(&body) else {
    return;
  };
  let ver = val.get("version").and_then(|v| v.as_i64()).unwrap_or(0);
  let updated_at_ms = val.get("updatedAtMs").and_then(|v| v.as_i64()).unwrap_or(0);
  let raw_payload = val.get("rawPayload").and_then(|v| v.as_str()).unwrap_or("");
  let signature = val.get("signature").and_then(|v| v.as_str()).unwrap_or("");
  if ver <= 0 || ver <= cur_ver {
    return;
  }
  if verify_signed_adapters_with_key(ver, raw_payload, signature, key_b64).is_err() {
    return;
  }
  let cache = RemoteSiteAdaptersCache {
    version: ver,
    raw_payload: raw_payload.to_string(),
    signature: signature.to_string(),
    updated_at_ms,
  };
  let _ = save_remote_cache_atomic(&app_data_dir, &cache);
}

fn parse_overrides_str(raw: &str) -> Result<Vec<SiteAdapterConfig>, String> {
  let trimmed = raw.trim();
  if trimmed.is_empty() {
    return Ok(Vec::new());
  }
  let val: Value =
    serde_json::from_str(trimmed).map_err(|e| format!("Site adapter JSON syntax error: {e}"))?;
  let list_val = if val.is_array() {
    val
  } else if let Some(arr) = val.get("adapters").and_then(|v| v.as_array()) {
    Value::Array(arr.clone())
  } else {
    return Err("Site adapter JSON must be an array or an object containing an adapters array".to_string());
  };
  let mut parsed: Vec<SiteAdapterConfig> = serde_json::from_value(list_val)
    .map_err(|e| format!("Invalid site adapter field format: {e}"))?;
  for item in &mut parsed {
    item.id = item.id.trim().to_string();
    item.name = item.name.trim().to_string();
    if item.id.is_empty() || item.name.is_empty() {
      return Err("Every site adapter rule must include a non-empty id and name".to_string());
    }
    if item.host_patterns.is_empty() {
      return Err(format!("Site rule \"{}\" needs at least one hostPatterns entry", item.id));
    }
  }
  Ok(parsed)
}

fn merge_adapter_layers(
  mut result: Vec<SiteAdapterConfig>,
  overrides: Vec<SiteAdapterConfig>,
) -> Vec<SiteAdapterConfig> {
  for ov in overrides {
    if let Some(pos) = result.iter().position(|b| b.id == ov.id) {
      result[pos] = ov;
    } else if let Some(generic_pos) = result.iter().position(|b| b.id == "generic") {
      result.insert(generic_pos, ov);
    } else {
      result.push(ov);
    }
  }
  result
}

fn load_effective_adapters_with_key(app_data_dir: &Path, key_b64: &str) -> Vec<SiteAdapterConfig> {
  let mut result = builtin_site_adapters();
  if !key_b64.trim().is_empty() {
    if let Some((_, remote)) = load_remote_cached_adapters_with_key(app_data_dir, key_b64) {
      result = merge_adapter_layers(result, remote);
    }
  }
  let path = override_file_path(app_data_dir);
  if let Ok(raw) = fs::read_to_string(path) {
    if let Ok(local) = parse_overrides_str(&raw) {
      result = merge_adapter_layers(result, local);
    }
  }
  result
}

pub fn load_effective_adapters(app_data_dir: &Path) -> Vec<SiteAdapterConfig> {
  load_effective_adapters_with_key(app_data_dir, PRO_PUBLIC_KEY_B64)
}

fn host_matches_pattern(host: &str, pattern: &str) -> bool {
  let h = host.trim().to_ascii_lowercase();
  let p = pattern.trim().to_ascii_lowercase();
  if p.is_empty() {
    return false;
  }
  if p == "*" {
    return true;
  }
  if let Some(suffix) = p.strip_prefix("*.") {
    return h == suffix || h.ends_with(&format!(".{suffix}"));
  }
  h == p
}

pub fn resolve_adapter_for_host(app_data_dir: &Path, host: &str) -> SiteAdapterConfig {
  let adapters = load_effective_adapters(app_data_dir);
  for adapter in &adapters {
    if adapter.id == "generic" {
      continue;
    }
    if adapter
      .host_patterns
      .iter()
      .any(|pat| host_matches_pattern(host, pat))
    {
      return adapter.clone();
    }
  }
  adapters
    .into_iter()
    .find(|a| a.id == "generic")
    .unwrap_or_else(|| builtin_site_adapters().pop().expect("generic adapter"))
}

pub fn get_adapters_snapshot(app_data_dir: &Path) -> SiteAdaptersSnapshot {
  let path = override_file_path(app_data_dir);
  let override_raw = fs::read_to_string(&path).ok();
  let has_overrides = override_raw.as_ref().is_some_and(|s| !s.trim().is_empty());
  let override_json = override_raw.unwrap_or_default();
  SiteAdaptersSnapshot {
    adapters: load_effective_adapters(app_data_dir),
    override_path: path.to_string_lossy().to_string(),
    has_overrides,
    override_json,
  }
}

pub fn validate_and_save_overrides(
  app_data_dir: &Path,
  raw_json: &str,
) -> Result<SiteAdaptersSnapshot, String> {
  let trimmed = raw_json.trim();
  if trimmed.is_empty() {
    return reset_overrides(app_data_dir);
  }
  let parsed = parse_overrides_str(trimmed)?;
  let path = override_file_path(app_data_dir);
  if let Some(parent) = path.parent() {
    fs::create_dir_all(parent).map_err(|e| format!("Failed to create the config directory: {e}"))?;
  }
  let pretty =
    serde_json::to_vec_pretty(&parsed).map_err(|e| format!("Failed to serialize the site rules: {e}"))?;
  let tmp_path = path.with_file_name(format!(".site_adapters.tmp.{}", Uuid::new_v4().simple()));
  {
    let mut f = File::create(&tmp_path).map_err(|e| format!("Failed to create the temporary rules file: {e}"))?;
    f.write_all(&pretty)
      .map_err(|e| format!("Failed to write the rules file: {e}"))?;
    f.sync_all()
      .map_err(|e| format!("Failed to sync the rules file: {e}"))?;
  }
  fs::rename(&tmp_path, &path).map_err(|e| {
    let _ = fs::remove_file(&tmp_path);
    format!("Failed to replace site_adapters.json: {e}")
  })?;
  Ok(get_adapters_snapshot(app_data_dir))
}

pub fn reset_overrides(app_data_dir: &Path) -> Result<SiteAdaptersSnapshot, String> {
  let path = override_file_path(app_data_dir);
  if path.exists() {
    fs::remove_file(&path).map_err(|e| format!("Failed to delete the custom site rule: {e}"))?;
  }
  Ok(get_adapters_snapshot(app_data_dir))
}

#[cfg(desktop)]
pub const NET_HOOK_INIT_JS: &str = r#"(() => {
  try {
    if (window !== window.top) return;
    if (window.__maamNet && window.__maamNet.installed) return;
    const state = {
      installed: true,
      seq: 0,
      entries: [],
      wsLastAt: 0,
      wsText: '',
      wsEvents: [],
      esLastAt: 0,
      esText: ''
    };
    window.__maamNet = state;

    const TELEMETRY_RE = /google-analytics|googletagmanager|\/_mp\/|\/cdn-cgi\/rum|\/otlp\/|\/pixel\/|\/billing\/summary|\/unread-count|\/consent\/status|\/client-ip|\.(?:js|css|png|jpg|jpeg|svg|woff2?|ico)(?:\?|$)/i;
    const UPLOAD_URL_RE = /\/(?:fs\/|upload|files\/|attachments?\/|media\/|presign|blob)/i;
    const isBinaryBody = (body) => {
      if (!body) return false;
      try {
        if (typeof FormData !== 'undefined' && body instanceof FormData) return true;
        if (typeof Blob !== 'undefined' && body instanceof Blob) return true;
        if (body instanceof ArrayBuffer || ArrayBuffer.isView(body)) return true;
        if (typeof ReadableStream !== 'undefined' && body instanceof ReadableStream) return true;
      } catch (_) {}
      return false;
    };
    const isSameOrApiOrigin = (rawUrl) => {
      try {
        const u = new URL(rawUrl, location.origin);
        return u.origin === location.origin || u.hostname === 'api.manus.im';
      } catch (_) {
        return false;
      }
    };
    const pushEntry = (entry) => {
      state.entries.push(entry);
      if (state.entries.length > 40) {
        state.entries.splice(0, state.entries.length - 40);
      }
    };

    const pickTextFromJson = (obj) => {
      if (!obj || typeof obj !== 'object') return '';
      if (Array.isArray(obj.choices) && obj.choices[0]) {
        const c = obj.choices[0];
        if (c.delta && typeof c.delta.content === 'string') return c.delta.content;
        if (c.message && typeof c.message.content === 'string') return c.message.content;
        if (typeof c.text === 'string') return c.text;
      }
      if (obj.delta && typeof obj.delta.text === 'string') return obj.delta.text;
      if (obj.type === 'content_block_delta' && obj.delta && typeof obj.delta.text === 'string') return obj.delta.text;
      if (obj.o === 'append' && typeof obj.v === 'string') return obj.v;
      if (obj.message && obj.message.author && obj.message.author.role === 'assistant' && obj.message.content && Array.isArray(obj.message.content.parts)) {
        const joined = obj.message.content.parts.filter((p) => typeof p === 'string').join('');
        if (joined) return '\x00REPLACE:' + joined;
      }
      if (typeof obj.completion === 'string') return obj.completion;
      if (typeof obj.delta === 'string') return obj.delta;
      if (typeof obj.text === 'string' && !obj.role) return obj.text;
      if (typeof obj.answer === 'string') return obj.answer;
      if (typeof obj.reply === 'string') return obj.reply;
      return '';
    };

    const consumeStream = async (resp, entry) => {
      let reader = null;
      let hitLimit = false;
      try {
        reader = resp.body && resp.body.getReader ? resp.body.getReader() : null;
        if (!reader) {
          entry.done = true;
          return;
        }
        const decoder = new TextDecoder('utf-8', { fatal: false });
        let buf = '';
        let totalBytes = 0;
        let isSseMode = entry.contentType.includes('event-stream');
        while (true) {
          if (totalBytes >= 262144) {
            hitLimit = true;
            break;
          }
          const { done, value } = await reader.read();
          if (done) break;
          if (!value || !value.byteLength) continue;
          totalBytes += value.byteLength;
          entry.updatedAt = Date.now();
          const chunk = decoder.decode(value, { stream: true });
          buf += chunk;
          if (!isSseMode && chunk.includes('data:')) {
            isSseMode = true;
            entry.isStream = true;
          }
          if (isSseMode) {
            const lines = buf.split(/\r?\n/);
            buf = lines.pop() || '';
            for (const rawLine of lines) {
              const line = rawLine.trim();
              if (!line.startsWith('data:')) continue;
              const payload = line.slice(5).trim();
              if (!payload) continue;
              if (payload === '[DONE]') {
                entry.done = true;
                continue;
              }
              try {
                const parsed = JSON.parse(payload);
                const piece = pickTextFromJson(parsed);
                if (piece.startsWith('\x00REPLACE:')) {
                  entry.text = piece.slice(9);
                } else if (piece) {
                  entry.text += piece;
                }
              } catch (_) {}
            }
          }
        }
        if (!entry.text && buf.trim()) {
          try {
            const parsed = JSON.parse(buf.trim());
            const piece = pickTextFromJson(parsed);
            if (piece.startsWith('\x00REPLACE:')) {
              entry.text = piece.slice(9);
            } else if (piece) {
              entry.text = piece;
            }
          } catch (_) {}
        }
        entry.done = true;
        entry.updatedAt = Date.now();
      } catch (_) {
        entry.done = true;
        entry.updatedAt = Date.now();
      } finally {
        if (reader) {
          if (hitLimit) {
            try { await reader.cancel(); } catch (_) {}
          }
          try { reader.releaseLock(); } catch (_) {}
        }
      }
    };

    if (typeof window.fetch === 'function') {
      const origFetch = window.fetch.bind(window);
      window.fetch = function(input, init) {
        let url = '';
        let method = 'GET';
        let skipInspect = false;
        try {
          url = typeof input === 'string' ? input : (input && input.url ? String(input.url) : '');
          method = ((init && init.method) || (input && input.method) || 'GET').toUpperCase();
          skipInspect = !url || TELEMETRY_RE.test(url) || method === 'PUT' || isBinaryBody(init && init.body) || UPLOAD_URL_RE.test(url) || !isSameOrApiOrigin(url);
        } catch (_) {
          skipInspect = true;
        }
        const p = origFetch(input, init);
        try {
          if (skipInspect) return p;
          const startedAt = Date.now();
          const entry = {
            id: ++state.seq,
            url: url.slice(0, 220),
            method,
            startedAt,
            updatedAt: startedAt,
            elapsedMs: 0,
            status: 0,
            contentType: '',
            isStream: false,
            done: false,
            text: '',
            errorSnippet: ''
          };
          pushEntry(entry);
          p.then((resp) => {
            try {
              if (!resp || resp.bodyUsed) { entry.done = true; return; }
              const nowTs = Date.now();
              entry.status = resp.status || 0;
              entry.updatedAt = nowTs;
              entry.elapsedMs = nowTs - startedAt;
              const ct = (resp.headers && resp.headers.get ? (resp.headers.get('content-type') || '') : '').toLowerCase();
              entry.contentType = ct;
              if (entry.status >= 400 && resp.clone) {
                resp.clone().text().then((t) => {
                  entry.errorSnippet = (t || '').replace(/\s+/g, ' ').trim().slice(0, 240);
                  entry.done = true;
                  entry.updatedAt = Date.now();
                }).catch(() => { entry.done = true; });
                return;
              }
              const looksStream = !ct.includes('octet-stream') && (ct.includes('event-stream') || ct.includes('ndjson') || ct.includes('stream'));
              const looksChatPost = method === 'POST' && (ct.includes('json') || ct.includes('text') || looksStream);
              if (resp.ok && resp.clone && method === 'POST' && looksStream) {
                entry.isStream = true;
                void consumeStream(resp.clone(), entry);
                return;
              }
              if (resp.ok && resp.clone && method === 'POST' && looksChatPost) {
                const isApiJson = url.includes('/api/') && ct.includes('json');
                resp.clone().text().then((raw) => {
                  try {
                    const sliced = (raw || '').slice(0, 262144).trim();
                    if (sliced) {
                      const d = JSON.parse(sliced);
                      if (d && typeof d === 'object') {
                        const piece = pickTextFromJson(d);
                        if (piece.startsWith('\x00REPLACE:')) entry.text = piece.slice(9);
                        else if (piece) entry.text += piece;
                        if (isApiJson) {
                          const hasErr = Boolean(d.error || d.errors || d.code || d.ok === false || d.authenticated === false);
                          if (hasErr || url.includes('/api/session') || url.includes('/api/auth/')) {
                            entry.errorSnippet = JSON.stringify({
                              keys: Object.keys(d).slice(0, 12),
                              error: d.error,
                              errors: d.errors,
                              code: d.code,
                              message: d.message,
                              status: d.status,
                              vm_resolution_issue: d.vm_resolution_issue,
                              ok: d.ok,
                              authenticated: d.authenticated
                            }).slice(0, 240);
                          }
                        }
                      }
                    }
                  } catch (_) {}
                  entry.done = true;
                  entry.updatedAt = Date.now();
                }).catch(() => { entry.done = true; });
                return;
              }
              if (resp.clone && url.includes('/api/') && ct.includes('json')) {
                resp.clone().json().then((d) => {
                  if (d && typeof d === 'object') {
                    const hasErr = Boolean(d.error || d.errors || d.code || d.ok === false || d.authenticated === false);
                    if (hasErr || url.includes('/api/session') || url.includes('/api/auth/')) {
                      entry.errorSnippet = JSON.stringify({
                        keys: Object.keys(d).slice(0, 12),
                        error: d.error,
                        errors: d.errors,
                        code: d.code,
                        message: d.message,
                        status: d.status,
                        vm_resolution_issue: d.vm_resolution_issue,
                        ok: d.ok,
                        authenticated: d.authenticated
                      }).slice(0, 240);
                    }
                  }
                }).catch(() => {});
              }
              entry.done = true;
            } catch (_) {
              entry.done = true;
            }
          }).catch((err) => {
            const nowTs = Date.now();
            entry.done = true;
            entry.updatedAt = nowTs;
            entry.elapsedMs = nowTs - startedAt;
            entry.errorSnippet = String(err || '').slice(0, 200);
          });
        } catch (_) {}
        return p;
      };
    }

    if (typeof window.EventSource === 'function') {
      const OrigES = window.EventSource;
      window.EventSource = new Proxy(OrigES, {
        construct(target, args, newTarget) {
          const es = Reflect.construct(target, args, newTarget);
          try {
            const u = String(args && args[0] ? args[0] : '');
            if (!TELEMETRY_RE.test(u)) {
              es.addEventListener('message', (ev) => {
                state.esLastAt = Date.now();
                const raw = String(ev && ev.data ? ev.data : '').trim();
                if (!raw || raw === '[DONE]') return;
                try {
                  const parsed = JSON.parse(raw);
                  const piece = pickTextFromJson(parsed);
                  if (piece.startsWith('\x00REPLACE:')) state.esText = piece.slice(9);
                  else if (piece) state.esText += piece;
                } catch (_) {}
              });
            }
          } catch (_) {}
          return es;
        }
      });
    }

    const netHost = (location.hostname || '').toLowerCase();
    const skipWsHook = ['muse.ai', 'metaaivm.com', 'ecto1usercontent.com', 'metaaiusercontent.com', 'hatch.ai', 'meta.ai', 'meta.com'].some((d) => netHost === d || netHost.endsWith('.' + d));
    if (!skipWsHook && typeof window.WebSocket === 'function') {
      const OrigWS = window.WebSocket;
      window.WebSocket = new Proxy(OrigWS, {
        construct(target, args, newTarget) {
          const ws = Reflect.construct(target, args, newTarget);
          try {
            const u = String(args && args[0] ? args[0] : '');
            if (!TELEMETRY_RE.test(u)) {
              state.wsEvents.push({ t: 'open', u: u.slice(0, 120) });
              if (state.wsEvents.length > 10) state.wsEvents.shift();
              ws.addEventListener('error', () => {
                state.wsEvents.push({ t: 'err', u: u.slice(0, 120) });
                if (state.wsEvents.length > 10) state.wsEvents.shift();
              });
              ws.addEventListener('close', (ev) => {
                state.wsEvents.push({ t: 'close', code: ev && ev.code, reason: ev && ev.reason });
                if (state.wsEvents.length > 10) state.wsEvents.shift();
              });
              ws.addEventListener('message', (ev) => {
                state.wsLastAt = Date.now();
                if (typeof ev.data === 'string' && ev.data.startsWith('{')) {
                  try {
                    const parsed = JSON.parse(ev.data);
                    const piece = pickTextFromJson(parsed);
                    if (piece.startsWith('\x00REPLACE:')) state.wsText = piece.slice(9);
                    else if (piece && piece.length <= 32000) state.wsText += piece;
                  } catch (_) {}
                }
              });
            }
          } catch (_) {}
          return ws;
        }
      });
    }
  } catch (_) {}
})()"#;

#[cfg(test)]
mod tests {
  use super::{
    get_adapters_snapshot, reset_overrides, resolve_adapter_for_host, validate_and_save_overrides,
  };
  use std::fs;
  use uuid::Uuid;

  fn temp_dir(tag: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("maam-{tag}-{}", Uuid::new_v4().simple()));
    fs::create_dir_all(&p).expect("create temp dir");
    p
  }

  #[test]
  fn host_matching_resolves_builtin_and_generic_fallback() {
    let dir = temp_dir("adapters-builtin");
    assert_eq!(resolve_adapter_for_host(&dir, "muse.ai").id, "muse");
    assert_eq!(resolve_adapter_for_host(&dir, "sub.muse.ai").id, "muse");
    assert_eq!(resolve_adapter_for_host(&dir, "app.hark.com").id, "hark");
    assert_eq!(resolve_adapter_for_host(&dir, "unknown.example.org").id, "generic");
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn overrides_hot_reload_validate_and_reset() {
    let dir = temp_dir("adapters-override");
    let bad = validate_and_save_overrides(&dir, "{ invalid json");
    assert!(bad.is_err());

    let custom_json = r##"
      [
        {
          "id": "custom_web",
          "name": "Custom Web",
          "hostPatterns": ["example.com", "*.example.com"],
          "composerSelectors": ["[contenteditable=\"true\"]"],
          "preferEnterSubmit": true
        },
        {
          "id": "muse",
          "name": "Muse Custom",
          "hostPatterns": ["muse.ai"],
          "composerSelectors": ["#custom-muse-box"],
          "preferEnterSubmit": true
        }
      ]
    "##;

    let snap = validate_and_save_overrides(&dir, custom_json).expect("save valid overrides");
    assert!(snap.has_overrides);
    assert_eq!(resolve_adapter_for_host(&dir, "www.example.com").id, "custom_web");
    let muse = resolve_adapter_for_host(&dir, "muse.ai");
    assert_eq!(muse.name, "Muse Custom");
    assert_eq!(muse.composer_selectors, vec!["#custom-muse-box".to_string()]);
    assert!(muse.prefer_enter_submit);
    assert_eq!(resolve_adapter_for_host(&dir, "other.example.net").id, "generic");

    let reset_snap = reset_overrides(&dir).expect("reset overrides");
    assert!(!reset_snap.has_overrides);
    assert_eq!(resolve_adapter_for_host(&dir, "www.example.com").id, "generic");
    assert_eq!(resolve_adapter_for_host(&dir, "muse.ai").name, "Muse · Meta");
    assert!(!get_adapters_snapshot(&dir).has_overrides);
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn remote_signed_adapters_verify_and_three_layer_merge() {
    use super::{
      load_effective_adapters_with_key, save_remote_cache_atomic, verify_signed_adapters_with_key,
      RemoteSiteAdaptersCache, ADAPTER_SIGN_PREFIX,
    };
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;
    use ed25519_dalek::{Signer, SigningKey};

    let sk = SigningKey::from_bytes(&[11u8; 32]);
    let pk_b64 = URL_SAFE_NO_PAD.encode(sk.verifying_key().to_bytes());
    let dir = temp_dir("adapters-remote");

    let raw_payload = r##"[{"id":"muse","name":"Muse Remote","hostPatterns":["muse.ai"],"composerSelectors":["#remote"]},{"id":"remote_only","name":"Remote Only","hostPatterns":["remote.example"]}]"##;
    let sig = sk.sign(format!("{ADAPTER_SIGN_PREFIX}.2.{raw_payload}").as_bytes());
    let sig_b64 = URL_SAFE_NO_PAD.encode(sig.to_bytes());

    let parsed = verify_signed_adapters_with_key(2, raw_payload, &sig_b64, &pk_b64).unwrap();
    assert_eq!(parsed.len(), 2);
    assert!(verify_signed_adapters_with_key(1, raw_payload, &sig_b64, &pk_b64).is_err());

    save_remote_cache_atomic(
      &dir,
      &RemoteSiteAdaptersCache {
        version: 2,
        raw_payload: raw_payload.to_string(),
        signature: sig_b64,
        updated_at_ms: 100,
      },
    )
    .unwrap();

    // 仅远程生效：builtin < remote
    let after_remote = load_effective_adapters_with_key(&dir, &pk_b64);
    assert_eq!(
      after_remote.iter().find(|a| a.id == "muse").unwrap().name,
      "Muse Remote"
    );
    assert!(after_remote.iter().any(|a| a.id == "remote_only"));

    // 本地覆盖远程：builtin < remote < local
    let local_json = r##"[{"id":"muse","name":"Muse Local","hostPatterns":["muse.ai"]}]"##;
    validate_and_save_overrides(&dir, local_json).unwrap();
    let after_local = load_effective_adapters_with_key(&dir, &pk_b64);
    assert_eq!(
      after_local.iter().find(|a| a.id == "muse").unwrap().name,
      "Muse Local"
    );
    assert!(after_local.iter().any(|a| a.id == "remote_only"));
    let _ = fs::remove_dir_all(&dir);
  }
}
