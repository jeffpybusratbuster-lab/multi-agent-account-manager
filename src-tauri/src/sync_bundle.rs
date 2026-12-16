use crate::platform::ImportedCookieSpec;
use crate::storage::{
  now_ms, AccountRecord, CloudSyncProvider, CueDirectChatRecord, CustomProviderRecord,
  ExternalAgentRecord, GroupChatRecord, NoteRecord, PromptTemplate, ProxyPool, WebDavConfig,
};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD};
use base64::Engine;
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use qrcode::render::svg as qr_svg;
use qrcode::QrCode;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::{Mutex as StdMutex, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use url::Url;

pub const SYNC_BUNDLE_MAGIC: &str = "MAAM_SYNC";
pub const SYNC_BUNDLE_VERSION: u32 = 1;
pub const PBKDF2_ITERATIONS: u32 = 120_000;
pub const MAX_SYNC_BODY_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_RELAY_BODY_BYTES: usize = 2 * 1024 * 1024;
pub const OFFICIAL_RELAY_URL: &str = match option_env!("MAAM_RELAY_URL") {
  Some(v) => v,
  None => "",
};
type _HmacCheck = Hmac<Sha256>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncBundlePayload {
  pub schema_version: u32,
  pub exported_at_ms: u64,
  pub source_platform: String,
  pub accounts: Vec<AccountRecord>,
  #[serde(default)]
  pub account_cookies: BTreeMap<String, Vec<ImportedCookieSpec>>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  pub dot_oauth_credentials: BTreeMap<String, crate::protocol_dot::DotOAuthCredentials>,
  #[serde(default)]
  pub group_chats: Vec<GroupChatRecord>,
  #[serde(default)]
  pub external_agents: Vec<ExternalAgentRecord>,
  #[serde(default)]
  pub cue_direct_chats: Vec<CueDirectChatRecord>,
  #[serde(default)]
  pub custom_providers: Vec<CustomProviderRecord>,
  #[serde(default)]
  pub prompt_templates: Vec<PromptTemplate>,
  #[serde(default)]
  pub notes: Vec<NoteRecord>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub proxy_pools: Vec<ProxyPool>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub provider_order: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncryptedSyncEnvelope {
  pub magic: String,
  pub version: u32,
  pub kdf: String,
  pub iterations: u32,
  pub cipher: String,
  pub salt_b64: String,
  pub nonce_b64: String,
  pub ciphertext_b64: String,
  pub created_at_ms: u64,
  pub source_platform: String,
  pub account_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSyncBundleResponse {
  pub filename: String,
  pub saved_path: Option<String>,
  pub download_id: Option<u64>,
  pub bundle_json: String,
  pub account_count: usize,
  pub cookie_account_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncImportSummary {
  pub added_accounts: usize,
  pub updated_accounts: usize,
  pub imported_cookie_accounts: usize,
  pub skipped_cookie_accounts: usize,
  pub merged_groups: usize,
  pub merged_external_agents: usize,
  #[serde(default)]
  pub merged_proxy_pools: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanSyncShareInfo {
  pub mode: String,
  pub relay_url: Option<String>,
  pub address: String,
  pub passphrase: String,
  pub sync_uri: String,
  pub qr_svg: String,
  pub expires_at_ms: u64,
  pub max_downloads: usize,
  pub account_count: usize,
  pub cookie_account_count: usize,
}

#[derive(Debug, Clone)]
pub struct ActiveRelayDrop {
  pub relay_url: String,
  pub channel_id: String,
  pub delete_token: String,
}

pub struct PreparedRelayDrop {
  pub channel_id: String,
  pub delete_token: String,
  pub upload_json: String,
  pub sync_uri: String,
  pub qr_svg: String,
  pub expires_at_ms: u64,
  pub max_downloads: usize,
}

#[derive(Debug)]
pub struct ParsedRelayTarget {
  pub relay_base_url: String,
  pub channel_id: String,
  pub key: [u8; 32],
  pub claim_token: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RelayDropUploadBody {
  id: String,
  nonce: String,
  ciphertext: String,
  token_hash: String,
  delete_token_hash: String,
  ttl_secs: u64,
  max_downloads: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RelayDropDownloadBody {
  nonce: String,
  ciphertext: String,
}

pub struct LanServerStarted {
  pub address: String,
  pub sync_uri: String,
  pub qr_svg: String,
  pub expires_at_ms: u64,
  pub max_downloads: usize,
  pub cancel_tx: oneshot::Sender<()>,
}

pub fn validate_sync_passphrase(raw: &str) -> Result<String, String> {
  let trimmed = raw.trim();
  if trimmed.chars().count() < 4 {
    return Err("Sync passphrase must be at least 4 characters".to_string());
  }
  if trimmed.len() > 256 {
    return Err("Sync passphrase must not exceed 256 bytes".to_string());
  }
  Ok(trimmed.to_string())
}

pub fn encrypt_sync_bundle(payload: &SyncBundlePayload, passphrase: &str) -> Result<String, String> {
  let pass = validate_sync_passphrase(passphrase)?;
  let plaintext = serde_json::to_vec(payload).map_err(|e| format!("Failed to serialize sync data: {e}"))?;

  let mut salt = [0u8; 16];
  let mut nonce_bytes = [0u8; 12];
  OsRng.fill_bytes(&mut salt);
  OsRng.fill_bytes(&mut nonce_bytes);

  let mut key = [0u8; 32];
  pbkdf2_hmac::<Sha256>(pass.as_bytes(), &salt, PBKDF2_ITERATIONS, &mut key);

  let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| "Failed to initialize the encryptor".to_string())?;
  let nonce = Nonce::from_slice(&nonce_bytes);
  let ciphertext = cipher
    .encrypt(nonce, plaintext.as_ref())
    .map_err(|_| "Failed to encrypt sync data".to_string())?;

  let env = EncryptedSyncEnvelope {
    magic: SYNC_BUNDLE_MAGIC.to_string(),
    version: SYNC_BUNDLE_VERSION,
    kdf: "pbkdf2-sha256".to_string(),
    iterations: PBKDF2_ITERATIONS,
    cipher: "aes-256-gcm".to_string(),
    salt_b64: B64.encode(salt),
    nonce_b64: B64.encode(nonce_bytes),
    ciphertext_b64: B64.encode(ciphertext),
    created_at_ms: payload.exported_at_ms,
    source_platform: payload.source_platform.clone(),
    account_count: payload.accounts.len(),
  };

  serde_json::to_string(&env).map_err(|e| format!("Failed to create the encrypted package: {e}"))
}

pub fn decrypt_sync_bundle(bundle_json: &str, passphrase: &str) -> Result<SyncBundlePayload, String> {
  let pass = validate_sync_passphrase(passphrase)?;
  let trimmed = bundle_json.trim();
  if trimmed.is_empty() {
    return Err("Sync backup content must not be empty".to_string());
  }
  if trimmed.len() > MAX_SYNC_BODY_BYTES {
    return Err("Sync backup file is too large".to_string());
  }
  let env: EncryptedSyncEnvelope =
    serde_json::from_str(trimmed).map_err(|_| "Invalid sync backup format. Make sure you are using a .maam encrypted file.".to_string())?;
  if env.magic != SYNC_BUNDLE_MAGIC || env.version != SYNC_BUNDLE_VERSION {
    return Err("Unsupported sync backup version".to_string());
  }
  if env.cipher != "aes-256-gcm" || env.kdf != "pbkdf2-sha256" {
    return Err("Unsupported encryption algorithm".to_string());
  }
  if !(10_000..=1_000_000).contains(&env.iterations) {
    return Err("Invalid sync backup encryption parameters".to_string());
  }

  let salt = B64
    .decode(env.salt_b64.trim())
    .map_err(|_| "Sync backup data is corrupted (salt)".to_string())?;
  let nonce_bytes = B64
    .decode(env.nonce_b64.trim())
    .map_err(|_| "Sync backup data is corrupted (nonce)".to_string())?;
  let ciphertext = B64
    .decode(env.ciphertext_b64.trim())
    .map_err(|_| "Sync backup data is corrupted (ciphertext)".to_string())?;
  if nonce_bytes.len() != 12 {
    return Err("Invalid sync backup nonce length".to_string());
  }

  let mut key = [0u8; 32];
  pbkdf2_hmac::<Sha256>(pass.as_bytes(), &salt, env.iterations, &mut key);
  let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| "Failed to initialize the decryptor".to_string())?;
  let nonce = Nonce::from_slice(&nonce_bytes);
  let plaintext = cipher
    .decrypt(nonce, ciphertext.as_ref())
    .map_err(|_| "Sync passphrase is incorrect or the backup file is corrupted".to_string())?;

  serde_json::from_slice::<SyncBundlePayload>(&plaintext)
    .map_err(|_| "Failed to parse sync backup content".to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EncryptedEventEnvelope {
  v: u8,
  cipher: String,
  salt_b64: String,
  nonce_b64: String,
  ciphertext_b64: String,
}

fn cached_event_master_key(passphrase: &str, scope: &str) -> [u8; 32] {
  static CACHE: OnceLock<StdMutex<HashMap<(String, String), [u8; 32]>>> = OnceLock::new();
  let map = CACHE.get_or_init(|| StdMutex::new(HashMap::new()));
  let key_id = (passphrase.to_string(), scope.to_string());
  if let Ok(guard) = map.lock() {
    if let Some(hit) = guard.get(&key_id) {
      return *hit;
    }
  }
  let mut master = [0u8; 32];
  let salt_str = format!("maam-ev-master-v1:{scope}");
  pbkdf2_hmac::<Sha256>(
    passphrase.as_bytes(),
    salt_str.as_bytes(),
    PBKDF2_ITERATIONS,
    &mut master,
  );
  if let Ok(mut guard) = map.lock() {
    if guard.len() >= 16 {
      guard.clear();
    }
    guard.insert(key_id, master);
  }
  master
}

fn derive_event_subkey(master: &[u8; 32], salt: &[u8]) -> Result<[u8; 32], String> {
  let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(master)
    .map_err(|_| "Failed to initialize event key derivation".to_string())?;
  mac.update(salt);
  let bytes = mac.finalize().into_bytes();
  let mut out = [0u8; 32];
  out.copy_from_slice(&bytes[..32]);
  Ok(out)
}

pub fn encrypt_sync_event_json<T: Serialize>(
  value: &T,
  passphrase: &str,
  scope: &str,
) -> Result<String, String> {
  let pass = validate_sync_passphrase(passphrase)?;
  let plaintext =
    serde_json::to_vec(value).map_err(|e| format!("Failed to serialize the incremental event: {e}"))?;
  let master = cached_event_master_key(&pass, scope);
  let mut salt = [0u8; 16];
  OsRng.fill_bytes(&mut salt);
  let mut nonce_bytes = [0u8; 12];
  OsRng.fill_bytes(&mut nonce_bytes);
  let subkey = derive_event_subkey(&master, &salt)?;
  let cipher = Aes256Gcm::new_from_slice(&subkey)
    .map_err(|_| "Failed to initialize the event encryptor".to_string())?;
  let nonce = Nonce::from_slice(&nonce_bytes);
  let ciphertext = cipher
    .encrypt(nonce, plaintext.as_ref())
    .map_err(|_| "Failed to encrypt the incremental event".to_string())?;
  let env = EncryptedEventEnvelope {
    v: 1,
    cipher: "aes-256-gcm".to_string(),
    salt_b64: B64.encode(salt),
    nonce_b64: B64.encode(nonce_bytes),
    ciphertext_b64: B64.encode(ciphertext),
  };
  serde_json::to_string(&env).map_err(|e| format!("Failed to encode the incremental event: {e}"))
}

pub fn decrypt_sync_event_json<T: DeserializeOwned>(
  ciphertext_json: &str,
  passphrase: &str,
  scope: &str,
) -> Result<T, String> {
  let pass = validate_sync_passphrase(passphrase)?;
  let env: EncryptedEventEnvelope = serde_json::from_str(ciphertext_json.trim())
    .map_err(|_| "Invalid incremental event ciphertext format".to_string())?;
  if env.v != 1 || env.cipher != "aes-256-gcm" {
    return Err("Unsupported incremental event encryption version".to_string());
  }
  let salt = B64
    .decode(env.salt_b64.trim())
    .map_err(|_| "Incremental event salt is corrupted".to_string())?;
  let nonce_bytes = B64
    .decode(env.nonce_b64.trim())
    .map_err(|_| "Incremental event nonce is corrupted".to_string())?;
  let ciphertext = B64
    .decode(env.ciphertext_b64.trim())
    .map_err(|_| "Incremental event ciphertext is corrupted".to_string())?;
  if nonce_bytes.len() != 12 || salt.len() < 8 {
    return Err("Invalid incremental event encryption parameter length".to_string());
  }
  let master = cached_event_master_key(&pass, scope);
  let subkey = derive_event_subkey(&master, &salt)?;
  let cipher = Aes256Gcm::new_from_slice(&subkey)
    .map_err(|_| "Failed to initialize the event decryptor".to_string())?;
  let nonce = Nonce::from_slice(&nonce_bytes);
  let plaintext = cipher
    .decrypt(nonce, ciphertext.as_ref())
    .map_err(|_| "Sync passphrase mismatch or the incremental event is corrupted".to_string())?;
  serde_json::from_slice::<T>(&plaintext).map_err(|_| "Failed to parse the incremental event content".to_string())
}

pub const MAX_SYNC_BLOB_RAW_BYTES: usize = 14 * 1024 * 1024;

pub fn sha256_hex_bytes(bytes: &[u8]) -> String {
  let digest = Sha256::digest(bytes);
  digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn encrypt_sync_blob_envelope(
  plaintext: &[u8],
  passphrase: &str,
  scope: &str,
) -> Result<(String, String), String> {
  if plaintext.is_empty() {
    return Err("Attachment content is empty".to_string());
  }
  if plaintext.len() > MAX_SYNC_BLOB_RAW_BYTES {
    return Err("Attachment exceeds the 14MB sync limit".to_string());
  }
  let pass = validate_sync_passphrase(passphrase)?;
  let master = cached_event_master_key(&pass, scope);
  let plain_hash = Sha256::digest(plaintext);
  let salt_full = derive_event_subkey(&master, &[b"salt:", plain_hash.as_slice()].concat())?;
  let mut salt = [0u8; 16];
  salt.copy_from_slice(&salt_full[..16]);
  let subkey = derive_event_subkey(&master, &salt)?;
  let nonce_full = derive_event_subkey(&subkey, &[b"nonce:", plain_hash.as_slice()].concat())?;
  let mut nonce_bytes = [0u8; 12];
  nonce_bytes.copy_from_slice(&nonce_full[..12]);
  let cipher = Aes256Gcm::new_from_slice(&subkey)
    .map_err(|_| "Failed to initialize the attachment encryptor".to_string())?;
  let ciphertext = cipher
    .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
    .map_err(|_| "Failed to encrypt the attachment".to_string())?;
  let env = EncryptedEventEnvelope {
    v: 1,
    cipher: "aes-256-gcm".to_string(),
    salt_b64: B64.encode(salt),
    nonce_b64: B64.encode(nonce_bytes),
    ciphertext_b64: B64.encode(ciphertext),
  };
  let envelope_json =
    serde_json::to_string(&env).map_err(|e| format!("Failed to encode the encrypted attachment: {e}"))?;
  let blob_sha256 = sha256_hex_bytes(envelope_json.as_bytes());
  Ok((blob_sha256, envelope_json))
}

pub fn decrypt_sync_blob_envelope(
  envelope_json: &str,
  passphrase: &str,
  scope: &str,
) -> Result<Vec<u8>, String> {
  let pass = validate_sync_passphrase(passphrase)?;
  let env: EncryptedEventEnvelope = serde_json::from_str(envelope_json.trim())
    .map_err(|_| "Invalid sync attachment ciphertext format".to_string())?;
  if env.v != 1 || env.cipher != "aes-256-gcm" {
    return Err("Unsupported sync attachment encryption version".to_string());
  }
  let salt = B64
    .decode(env.salt_b64.trim())
    .map_err(|_| "Sync attachment salt is corrupted".to_string())?;
  let nonce_bytes = B64
    .decode(env.nonce_b64.trim())
    .map_err(|_| "Sync attachment nonce is corrupted".to_string())?;
  let ciphertext = B64
    .decode(env.ciphertext_b64.trim())
    .map_err(|_| "Sync attachment ciphertext is corrupted".to_string())?;
  if nonce_bytes.len() != 12 || salt.len() < 8 {
    return Err("Invalid sync attachment encryption parameter length".to_string());
  }
  let master = cached_event_master_key(&pass, scope);
  let subkey = derive_event_subkey(&master, &salt)?;
  let cipher = Aes256Gcm::new_from_slice(&subkey)
    .map_err(|_| "Failed to initialize the attachment decryptor".to_string())?;
  cipher
    .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
    .map_err(|_| "Sync passphrase mismatch or the attachment ciphertext is corrupted".to_string())
}

pub fn generate_lan_pin() -> String {
  let mut buf = [0u8; 4];
  OsRng.fill_bytes(&mut buf);
  let val = 100_000 + (u32::from_le_bytes(buf) % 900_000);
  format!("{val:06}")
}

pub fn derive_lan_token(port: u16, passphrase: &str) -> String {
  let mut hasher = Sha256::new();
  hasher.update(format!("maam-lan-v1:{port}:{}", passphrase.trim()).as_bytes());
  let digest = hasher.finalize();
  digest[..16]
    .iter()
    .map(|b| format!("{b:02x}"))
    .collect::<String>()
}

pub fn render_qr_svg(content: &str) -> Result<String, String> {
  let code =
    QrCode::new(content.as_bytes()).map_err(|e| format!("Failed to generate the QR code: {e}"))?;
  Ok(
    code
      .render::<qr_svg::Color>()
      .min_dimensions(200, 200)
      .quiet_zone(true)
      .dark_color(qr_svg::Color("#0f172a"))
      .light_color(qr_svg::Color("#ffffff"))
      .build(),
  )
}

fn is_usable_lan_ipv4(ip: Ipv4Addr) -> bool {
  ip.is_private()
    && !ip.is_loopback()
    && !ip.is_link_local()
    && !ip.is_unspecified()
    && !ip.is_broadcast()
    && !ip.is_multicast()
}

fn is_virtual_iface_name(name: &str) -> bool {
  let lower = name.trim().to_ascii_lowercase();
  if lower == "lo"
    || (lower.starts_with("lo")
      && lower
        .as_bytes()
        .get(2)
        .is_some_and(|b| b.is_ascii_digit()))
    || (lower.starts_with("ap")
      && lower
        .as_bytes()
        .get(2)
        .is_some_and(|b| b.is_ascii_digit()))
  {
    return true;
  }

  const VIRTUAL_PREFIXES: &[&str] = &[
    "utun", "tun", "tap", "wg", "zt", "br-", "veth", "bridge", "awdl", "llw", "anpi", "pdp_ip",
    "vmnet", "vbox", "ppp", "gif", "stf", "ipsec", "virbr", "feth", "rmnet", "ccmni",
  ];
  if VIRTUAL_PREFIXES.iter().any(|p| lower.starts_with(p)) {
    return true;
  }

  const VIRTUAL_SUBSTRINGS: &[&str] = &[
    "tailscale",
    "zerotier",
    "docker",
    "vethernet",
    "hyper-v",
    "vmware",
    "virtualbox",
    "wsl",
    "clash",
    "mihomo",
    "surge",
    "sing-box",
    "shadowrocket",
    "wintun",
    "wireguard",
    "openvpn",
    "vpn",
    "loopback",
    "pseudo",
    "teredo",
    "isatap",
    "bluetooth",
  ];
  VIRTUAL_SUBSTRINGS.iter().any(|s| lower.contains(s))
}

fn score_lan_candidate(iface_name: &str, ip: Ipv4Addr) -> i32 {
  let lower = iface_name.trim().to_ascii_lowercase();
  let mut score = if matches!(
    lower.as_str(),
    "en0" | "wlan0" | "wi-fi" | "wifi" | "wlan"
  ) {
    110
  } else if (lower.starts_with("en")
    && lower
      .as_bytes()
      .get(2)
      .is_some_and(|b| b.is_ascii_digit()))
    || lower.starts_with("wlan")
    || lower.starts_with("eth")
    || lower.contains("wi-fi")
    || lower.contains("wifi")
    || lower.contains("ethernet")
    || iface_name.contains("以太网")
    || iface_name.contains("本地连接")
  {
    100
  } else {
    20
  };

  let octets = ip.octets();
  score += if octets[0] == 192 && octets[1] == 168 {
    30
  } else if octets[0] == 10 {
    20
  } else if octets[0] == 172 && (16..=31).contains(&octets[1]) {
    10
  } else {
    0
  };
  score
}

fn select_best_lan_ipv4(candidates: &[(&str, Ipv4Addr)]) -> Option<Ipv4Addr> {
  candidates
    .iter()
    .copied()
    .filter(|(name, ip)| !is_virtual_iface_name(name) && is_usable_lan_ipv4(*ip))
    .max_by_key(|(name, ip)| score_lan_candidate(name, *ip))
    .map(|(_, ip)| ip)
}

pub fn detect_lan_ipv4() -> Option<Ipv4Addr> {
  if let Ok(ifaces) = if_addrs::get_if_addrs() {
    let candidates: Vec<(&str, Ipv4Addr)> = ifaces
      .iter()
      .filter(|iface| !iface.is_loopback())
      .filter_map(|iface| match iface.ip() {
        IpAddr::V4(ip) => Some((iface.name.as_str(), ip)),
        IpAddr::V6(_) => None,
      })
      .collect();
    if let Some(ip) = select_best_lan_ipv4(&candidates) {
      return Some(ip);
    }
  }

  for probe in [
    "192.168.1.1:80",
    "192.168.0.1:80",
    "10.0.0.1:80",
    "172.16.0.1:80",
  ] {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
      if sock.connect(probe).is_ok() {
        if let Ok(SocketAddr::V4(addr)) = sock.local_addr() {
          let ip = *addr.ip();
          if is_usable_lan_ipv4(ip) {
            return Some(ip);
          }
        }
      }
    }
  }
  None
}

fn percent_encode_component(raw: &str) -> String {
  let mut out = String::with_capacity(raw.len());
  for &b in raw.as_bytes() {
    if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
      out.push(b as char);
    } else {
      out.push_str(&format!("%{b:02X}"));
    }
  }
  out
}

fn percent_decode_component(raw: &str) -> String {
  let bytes = raw.as_bytes();
  let mut out = Vec::with_capacity(bytes.len());
  let mut i = 0usize;
  while i < bytes.len() {
    if bytes[i] == b'%' && i + 2 < bytes.len() {
      if let (Some(h), Some(l)) = (
        (bytes[i + 1] as char).to_digit(16),
        (bytes[i + 2] as char).to_digit(16),
      ) {
        out.push(((h << 4) | l) as u8);
        i += 3;
        continue;
      }
    }
    out.push(bytes[i]);
    i += 1;
  }
  String::from_utf8_lossy(&out).to_string()
}

pub fn parse_lan_target(
  raw_address: &str,
  raw_passphrase: &str,
) -> Result<(Ipv4Addr, u16, String), String> {
  let mut addr_str = raw_address.trim().to_string();
  let mut pass_str = raw_passphrase.trim().to_string();

  if let Some((before_hash, frag)) = addr_str.split_once('#') {
    if pass_str.is_empty() && !frag.trim().is_empty() {
      pass_str = percent_decode_component(frag.trim());
    }
    addr_str = before_hash.trim().to_string();
  }

  for prefix in ["maam-sync://", "http://", "https://"] {
    if let Some(rest) = addr_str.strip_prefix(prefix) {
      addr_str = rest.to_string();
      break;
    }
  }
  if let Some((host_port, _)) = addr_str.split_once('/') {
    addr_str = host_port.to_string();
  }
  let (host_str, port_str) = addr_str
    .trim()
    .rsplit_once(':')
    .ok_or_else(|| "Enter a valid LAN sync address (e.g. 192.168.1.10:52345)".to_string())?;

  let ip: Ipv4Addr = host_str
    .trim()
    .parse()
    .map_err(|_| "Only LAN IPv4 addresses are supported".to_string())?;
  if !(ip.is_private() || ip.is_loopback() || ip.is_link_local()) {
    return Err("For security, LAN sync only allows private-network or local IPv4 addresses".to_string());
  }
  let port: u16 = port_str
    .trim()
    .parse()
    .map_err(|_| "Invalid sync port number".to_string())?;
  if port == 0 {
    return Err("Invalid sync port number".to_string());
  }

  let pass = validate_sync_passphrase(&pass_str)?;
  Ok((ip, port, pass))
}

pub async fn spawn_lan_sync_server(
  encrypted_json: String,
  passphrase: String,
  max_downloads: usize,
  ttl_secs: u64,
) -> Result<LanServerStarted, String> {
  let listener = TcpListener::bind("0.0.0.0:0")
    .await
    .map_err(|e| format!("Failed to start the LAN sync service: {e}"))?;
  let port = listener
    .local_addr()
    .map_err(|e| format!("Failed to get the sync port: {e}"))?
    .port();
  let ip = detect_lan_ipv4()
    .ok_or_else(|| "No usable LAN IPv4 address detected. Make sure the device is connected to Wi-Fi or a LAN.".to_string())?;
  let address = format!("{ip}:{port}");
  let sync_uri = format!("maam-sync://{address}#{}", percent_encode_component(&passphrase));
  let qr_svg = render_qr_svg(&sync_uri)?;
  let expected_token = derive_lan_token(port, &passphrase);
  let expires_at_ms = now_ms() + ttl_secs.saturating_mul(1000);
  let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();

  let body_bytes = encrypted_json.into_bytes();
  tokio::spawn(async move {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(ttl_secs);
    let mut remaining = max_downloads.max(1);
    let mut bad_attempts = 0usize;

    loop {
      if remaining == 0 || bad_attempts >= 5 {
        break;
      }
      tokio::select! {
        _ = &mut cancel_rx => {
          break;
        }
        _ = tokio::time::sleep_until(deadline) => {
          break;
        }
        accepted = listener.accept() => {
          let Ok((mut stream, _)) = accepted else {
            break;
          };
          let mut buf = [0u8; 4096];
          let read_res = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf)).await;
          let Ok(Ok(n)) = read_res else {
            continue;
          };
          if n == 0 {
            continue;
          }
          let req_text = String::from_utf8_lossy(&buf[..n]);
          let mut lines = req_text.lines();
          let first_line = lines.next().unwrap_or("");
          let is_get_sync = first_line.starts_with("GET /sync ") || first_line.starts_with("GET /sync?");
          if !is_get_sync {
            let _ = stream
              .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
              .await;
            continue;
          }
          let mut got_token = String::new();
          for line in lines {
            if let Some((k, v)) = line.split_once(':') {
              if k.trim().eq_ignore_ascii_case("x-sync-token") {
                got_token = v.trim().to_string();
              }
            }
          }
          if got_token != expected_token {
            bad_attempts += 1;
            let _ = stream
              .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
              .await;
            continue;
          }

          let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            body_bytes.len()
          );
          if stream.write_all(header.as_bytes()).await.is_ok()
            && stream.write_all(&body_bytes).await.is_ok()
          {
            let _ = stream.flush().await;
            remaining = remaining.saturating_sub(1);
          }
        }
      }
    }
  });

  Ok(LanServerStarted {
    address,
    sync_uri,
    qr_svg,
    expires_at_ms,
    max_downloads: max_downloads.max(1),
    cancel_tx,
  })
}

pub async fn fetch_lan_sync_bundle(
  ip: Ipv4Addr,
  port: u16,
  passphrase: &str,
) -> Result<String, String> {
  let token = derive_lan_token(port, passphrase);
  let mut stream = tokio::time::timeout(
    Duration::from_secs(10),
    tokio::net::TcpStream::connect((ip, port)),
  )
  .await
  .map_err(|_| "Connection to the sender timed out. Make sure both devices are on the same LAN and the sharing popup was not closed.".to_string())?
  .map_err(|e| format!("Could not connect to {ip}:{port}: {e}"))?;

  let req = format!(
    "GET /sync HTTP/1.1\r\nHost: {ip}:{port}\r\nX-Sync-Token: {token}\r\nConnection: close\r\n\r\n"
  );
  stream
    .write_all(req.as_bytes())
    .await
    .map_err(|e| format!("Failed to send the sync request: {e}"))?;

  let mut raw = Vec::new();
  let mut chunk = [0u8; 8192];
  loop {
    let n = tokio::time::timeout(Duration::from_secs(20), stream.read(&mut chunk))
      .await
      .map_err(|_| "Timed out receiving sync data".to_string())?
      .map_err(|e| format!("Failed to read sync data: {e}"))?;
    if n == 0 {
      break;
    }
    if raw.len() + n > MAX_SYNC_BODY_BYTES + 16384 {
      return Err("Sync data exceeds the size limit".to_string());
    }
    raw.extend_from_slice(&chunk[..n]);
  }

  let sep = raw
    .windows(4)
    .position(|w| w == b"\r\n\r\n")
    .ok_or_else(|| "Received an invalid LAN sync response".to_string())?;
  let head = String::from_utf8_lossy(&raw[..sep]);
  let status_line = head.lines().next().unwrap_or("");
  if status_line.contains(" 403 ") {
    return Err("Sync passphrase is incorrect. Check it and retry.".to_string());
  }
  if !status_line.contains(" 200 ") {
    return Err(format!("Sender rejected the request or stopped sharing ({status_line})"));
  }
  let body = std::str::from_utf8(&raw[sep + 4..])
    .map_err(|_| "Invalid sync response encoding".to_string())?
    .trim()
    .to_string();
  if body.is_empty() {
    return Err("Sync response is empty".to_string());
  }
  Ok(body)
}

pub fn official_relay_url() -> Option<String> {
  let trimmed = OFFICIAL_RELAY_URL.trim();
  if trimmed.is_empty() {
    None
  } else {
    Some(trimmed.trim_end_matches('/').to_string())
  }
}

pub fn normalize_relay_base_url(raw: &str) -> Result<String, String> {
  let candidate = raw.trim();
  let effective = if candidate.is_empty() {
    OFFICIAL_RELAY_URL.trim()
  } else {
    candidate
  };
  if effective.is_empty() {
    return Err("Enter the Cloudflare Worker relay address first (https://...)".to_string());
  }
  let parsed = Url::parse(effective).map_err(|_| "Invalid relay service address format".to_string())?;
  if parsed.scheme() != "https" {
    return Err("For security, the encrypted relay channel only supports HTTPS addresses".to_string());
  }
  if !parsed.username().is_empty() || parsed.password().is_some() {
    return Err("Relay service address must not contain credentials".to_string());
  }
  if parsed.query().is_some() || parsed.fragment().is_some() {
    return Err("Relay service address must not contain query parameters or fragments".to_string());
  }
  let host = parsed
    .host_str()
    .map(str::trim)
    .filter(|h| !h.is_empty())
    .ok_or_else(|| "Relay service address is missing a domain".to_string())?;
  let lower_host = host.to_ascii_lowercase();
  if lower_host == "localhost" || lower_host.ends_with(".local") {
    return Err("Relay service address must be a public HTTPS domain".to_string());
  }
  if let Ok(ip) = host.parse::<IpAddr>() {
    match ip {
      IpAddr::V4(v4) => {
        if v4.is_loopback() || v4.is_private() || v4.is_link_local() || v4.is_unspecified() {
          return Err("Relay service address must be a public HTTPS domain".to_string());
        }
      }
      IpAddr::V6(v6) => {
        if v6.is_loopback() || v6.is_unspecified() {
          return Err("Relay service address must be a public HTTPS domain".to_string());
        }
      }
    }
  }
  Ok(parsed.as_str().trim_end_matches('/').to_string())
}

fn sha256_hex(input: &[u8]) -> String {
  let mut hasher = Sha256::new();
  hasher.update(input);
  let digest = hasher.finalize();
  digest.iter().map(|b| format!("{b:02x}")).collect::<String>()
}

fn random_hex(len_bytes: usize) -> String {
  let mut buf = vec![0u8; len_bytes];
  OsRng.fill_bytes(&mut buf);
  buf.iter().map(|b| format!("{b:02x}")).collect::<String>()
}

fn random_b64url(len_bytes: usize) -> String {
  let mut buf = vec![0u8; len_bytes];
  OsRng.fill_bytes(&mut buf);
  URL_SAFE_NO_PAD.encode(&buf)
}

pub fn prepare_relay_drop(
  payload: &SyncBundlePayload,
  relay_base_url: &str,
  max_downloads: usize,
  ttl_secs: u64,
) -> Result<PreparedRelayDrop, String> {
  let base_url = normalize_relay_base_url(relay_base_url)?;
  let plaintext = serde_json::to_vec(payload).map_err(|e| format!("Failed to serialize sync data: {e}"))?;

  let mut key = [0u8; 32];
  let mut nonce_bytes = [0u8; 12];
  OsRng.fill_bytes(&mut key);
  OsRng.fill_bytes(&mut nonce_bytes);

  let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| "Failed to initialize the encryptor".to_string())?;
  let nonce = Nonce::from_slice(&nonce_bytes);
  let ciphertext = cipher
    .encrypt(nonce, plaintext.as_ref())
    .map_err(|_| "Failed to end-to-end encrypt sync data".to_string())?;

  let channel_id = random_hex(16);
  let claim_token = random_b64url(16);
  let delete_token = random_b64url(16);
  let ttl = ttl_secs.clamp(30, 300);
  let max_dl = max_downloads.clamp(1, 3);

  let upload = RelayDropUploadBody {
    id: channel_id.clone(),
    nonce: URL_SAFE_NO_PAD.encode(nonce_bytes),
    ciphertext: B64.encode(ciphertext),
    token_hash: sha256_hex(claim_token.as_bytes()),
    delete_token_hash: sha256_hex(delete_token.as_bytes()),
    ttl_secs: ttl,
    max_downloads: max_dl,
  };
  let upload_json =
    serde_json::to_string(&upload).map_err(|e| format!("Failed to create the encrypted relay payload: {e}"))?;
  if upload_json.len() > MAX_RELAY_BODY_BYTES {
    return Err("Encrypted sync data exceeds the 2 MB relay limit. Export it using \"Encrypted backup\" instead.".to_string());
  }

  let key_b64 = URL_SAFE_NO_PAD.encode(key);
  let sync_uri = format!(
    "maam-sync://relay/{channel_id}?u={}#{key_b64}.{claim_token}",
    percent_encode_component(&base_url)
  );
  let qr_svg = render_qr_svg(&sync_uri)?;
  let expires_at_ms = now_ms() + ttl.saturating_mul(1000);

  Ok(PreparedRelayDrop {
    channel_id,
    delete_token,
    upload_json,
    sync_uri,
    qr_svg,
    expires_at_ms,
    max_downloads: max_dl,
  })
}

pub fn is_relay_sync_uri(raw: &str) -> bool {
  raw.trim().starts_with("maam-sync://relay/")
}

pub fn parse_relay_target(
  raw_address: &str,
  raw_fragment: &str,
) -> Result<ParsedRelayTarget, String> {
  let mut addr_str = raw_address.trim().to_string();
  let mut frag_str = raw_fragment.trim().to_string();

  if let Some((before_hash, hash_part)) = addr_str.split_once('#') {
    if frag_str.is_empty() && !hash_part.trim().is_empty() {
      frag_str = percent_decode_component(hash_part.trim());
    }
    addr_str = before_hash.trim().to_string();
  }

  let rest = addr_str
    .strip_prefix("maam-sync://relay/")
    .ok_or_else(|| "Invalid relay sync string format".to_string())?;
  let (id_part, query_part) = match rest.split_once('?') {
    Some((id, q)) => (id.trim(), Some(q.trim())),
    None => (rest.trim(), None),
  };

  if !(24..=64).contains(&id_part.len())
    || !id_part.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
  {
    return Err("Invalid relay channel ID".to_string());
  }

  let mut raw_u = String::new();
  if let Some(q) = query_part {
    for pair in q.split('&') {
      if let Some((k, v)) = pair.split_once('=') {
        if k.trim() == "u" {
          raw_u = percent_decode_component(v.trim());
          break;
        }
      }
    }
  }
  let relay_base_url = normalize_relay_base_url(&raw_u)?;

  let (key_b64, claim_token) = frag_str
    .trim()
    .split_once('.')
    .ok_or_else(|| "Relay key fragment is invalid or missing; end-to-end decryption is not possible".to_string())?;
  let key_vec = URL_SAFE_NO_PAD
    .decode(key_b64.trim())
    .map_err(|_| "End-to-end encryption key is corrupted".to_string())?;
  let key: [u8; 32] = key_vec
    .try_into()
    .map_err(|_| "Invalid end-to-end encryption key length".to_string())?;
  let token = claim_token.trim();
  if token.is_empty() || token.len() > 256 {
    return Err("Invalid relay pickup token".to_string());
  }

  Ok(ParsedRelayTarget {
    relay_base_url,
    channel_id: id_part.to_string(),
    key,
    claim_token: token.to_string(),
  })
}

pub fn decrypt_relay_drop(response_json: &str, key: &[u8; 32]) -> Result<SyncBundlePayload, String> {
  let drop: RelayDropDownloadBody =
    serde_json::from_str(response_json.trim()).map_err(|_| "Invalid relay response format".to_string())?;
  let nonce_vec = URL_SAFE_NO_PAD
    .decode(drop.nonce.trim())
    .map_err(|_| "Relay ciphertext nonce is corrupted".to_string())?;
  if nonce_vec.len() != 12 {
    return Err("Invalid relay ciphertext nonce length".to_string());
  }
  let ciphertext = B64
    .decode(drop.ciphertext.trim())
    .map_err(|_| "Relay ciphertext data is corrupted".to_string())?;

  let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| "Failed to initialize the decryptor".to_string())?;
  let nonce = Nonce::from_slice(&nonce_vec);
  let plaintext = cipher
    .decrypt(nonce, ciphertext.as_ref())
    .map_err(|_| "End-to-end decryption failed: key mismatch, or the ciphertext was tampered with".to_string())?;

  serde_json::from_slice::<SyncBundlePayload>(&plaintext)
    .map_err(|_| "Failed to parse sync data after decryption".to_string())
}

async fn relay_http_request(
  app: &tauri::AppHandle,
  method: &str,
  url: &str,
  headers: HashMap<String, String>,
  body: Option<String>,
) -> Result<(u16, String), String> {
  #[cfg(desktop)]
  {
    let _ = app;
    let client = crate::platform::new_reqwest_client_builder()
      .user_agent("MultiAgentAccountManager/0.2")
      .https_only(true)
      .redirect(reqwest::redirect::Policy::none())
      .connect_timeout(Duration::from_secs(15))
      .timeout(Duration::from_secs(25))
      .build()
      .map_err(|e| format!("Failed to initialize the relay request: {e}"))?;
    let mut req = match method {
      "POST" => client.post(url),
      "DELETE" => client.delete(url),
      _ => client.get(url),
    };
    for (k, v) in headers {
      req = req.header(&k, v);
    }
    if let Some(payload) = body {
      req = req.body(payload);
    }
    let resp = req
      .send()
      .await
      .map_err(|e| format!("Failed to connect to the encrypted relay channel: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp
      .text()
      .await
      .map_err(|e| format!("Failed to read the relay response: {e}"))?;
    Ok((status, text))
  }
  #[cfg(mobile)]
  {
    let resp = crate::platform::mobile::http_request(app, method, url, headers, body).await?;
    Ok((resp.status, resp.body))
  }
}

pub async fn upload_relay_drop(
  app: &tauri::AppHandle,
  relay_base_url: &str,
  upload_json: String,
) -> Result<(), String> {
  let url = format!("{relay_base_url}/v1/drop");
  let mut headers = HashMap::new();
  headers.insert("Content-Type".to_string(), "application/json".to_string());
  let (status, body) = relay_http_request(app, "POST", &url, headers, Some(upload_json)).await?;
  if !(200..300).contains(&status) {
    return Err(format!("Failed to upload to the encrypted relay channel (HTTP {status}): {body}"));
  }
  Ok(())
}

pub async fn fetch_relay_drop(
  app: &tauri::AppHandle,
  target: &ParsedRelayTarget,
) -> Result<String, String> {
  let url = format!("{}/v1/drop/{}", target.relay_base_url, target.channel_id);
  let mut headers = HashMap::new();
  headers.insert("X-Relay-Token".to_string(), target.claim_token.clone());
  let (status, body) = relay_http_request(app, "GET", &url, headers, None).await?;
  match status {
    200..=299 => Ok(body),
    404 => Err("This relay sync code has expired, was already pulled and destroyed, or does not exist".to_string()),
    403 => Err("Invalid relay pickup credential, or the attempt limit was exceeded".to_string()),
    _ => Err(format!("Relay service error (HTTP {status})")),
  }
}

pub async fn delete_relay_drop(
  app: &tauri::AppHandle,
  active: &ActiveRelayDrop,
) -> Result<(), String> {
  let url = format!("{}/v1/drop/{}", active.relay_url, active.channel_id);
  let mut headers = HashMap::new();
  headers.insert("X-Relay-Token".to_string(), active.delete_token.clone());
  let (status, _) = relay_http_request(app, "DELETE", &url, headers, None).await?;
  if status == 404 || (200..300).contains(&status) {
    Ok(())
  } else {
    Err(format!("Failed to destroy the relay temporary copy (HTTP {status})"))
  }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncRequestConfig {
  #[serde(default)]
  pub provider: CloudSyncProvider,
  #[serde(default)]
  pub url: String,
  #[serde(default)]
  pub username: String,
  #[serde(default)]
  pub password: String,
  #[serde(default)]
  pub filename: Option<String>,
  #[serde(default)]
  pub auth_header_name: String,
  #[serde(default)]
  pub auth_token: String,
  #[serde(default)]
  pub gist_id: String,
  #[serde(default)]
  pub slot_id: String,
  #[serde(default = "default_true_flag")]
  pub sync_realtime_enabled: bool,
}

impl CloudSyncRequestConfig {
  pub fn from_webdav_config(cfg: &WebDavConfig) -> Self {
    Self {
      provider: cfg.provider,
      url: cfg.url.clone(),
      username: cfg.username.clone(),
      password: cfg.password.clone(),
      filename: Some(cfg.filename.clone()),
      auth_header_name: cfg.auth_header_name.clone(),
      auth_token: cfg.auth_token.clone(),
      gist_id: cfg.gist_id.clone(),
      slot_id: cfg.slot_id.clone(),
      sync_realtime_enabled: cfg.sync_realtime_enabled,
    }
  }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncTestResult {
  pub ok: bool,
  pub remote_url: String,
  pub file_exists: bool,
  pub resolved_gist_id: Option<String>,
  pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncPushResult {
  pub remote_url: String,
  pub resolved_gist_id: Option<String>,
  pub account_count: usize,
  pub cookie_account_count: usize,
  pub size_bytes: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncConfigQrResult {
  pub config_uri: String,
  pub qr_svg: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncSharePayload {
  pub v: u8,
  pub provider: CloudSyncProvider,
  #[serde(default)]
  pub url: String,
  #[serde(default)]
  pub username: String,
  #[serde(default)]
  pub password: String,
  #[serde(default)]
  pub filename: String,
  #[serde(default)]
  pub auth_header_name: String,
  #[serde(default)]
  pub auth_token: String,
  #[serde(default)]
  pub gist_id: String,
  #[serde(default)]
  pub slot_id: String,
  pub sync_passphrase: String,
  #[serde(default = "default_true_flag")]
  pub auto_sync_enabled: bool,
  #[serde(default = "default_true_flag")]
  pub auto_pull_on_startup: bool,
  #[serde(default = "default_true_flag")]
  pub auto_push_on_auth: bool,
  #[serde(default = "default_true_flag")]
  pub auto_pull_on_resume: bool,
  #[serde(default = "default_interval_flag")]
  pub auto_push_interval_mins: u16,
  #[serde(default)]
  pub auto_include_proxy: bool,
  #[serde(default = "default_true_flag")]
  pub sync_realtime_enabled: bool,
}

fn default_true_flag() -> bool {
  true
}

fn default_interval_flag() -> u16 {
  10
}

pub const CLOUD_SYNC_CFG_PREFIX: &str = "maam-cloud-cfg://v1/";

#[allow(dead_code)]
pub fn is_cloud_sync_config_uri(raw: &str) -> bool {
  raw.trim().starts_with(CLOUD_SYNC_CFG_PREFIX)
}

pub fn normalize_cloud_filename(raw: Option<&str>) -> String {
  let clean = raw.unwrap_or("").trim().trim_matches('/');
  if clean.is_empty() {
    "maam-sync.maam".to_string()
  } else {
    clean.to_string()
  }
}

pub fn normalize_cloud_slot_id(raw: &str) -> Result<String, String> {
  let trimmed = raw.trim();
  let slot = if trimmed.is_empty() { "default" } else { trimmed };
  if slot.len() > 64
    || !slot
      .bytes()
      .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
  {
    return Err("Cloudflare slot name only supports 1-64 letters, digits, underscores, or hyphens".to_string());
  }
  Ok(slot.to_string())
}

pub fn normalize_http_sync_url(raw_url: &str, label: &str) -> Result<String, String> {
  let trimmed = raw_url.trim();
  if trimmed.is_empty() {
    return Err(format!("Please fill in the {label} address"));
  }
  let parsed = Url::parse(trimmed).map_err(|_| format!("Invalid {label} address format"))?;
  let scheme = parsed.scheme().to_ascii_lowercase();
  let host = parsed
    .host_str()
    .map(str::trim)
    .filter(|h| !h.is_empty())
    .ok_or_else(|| format!("{label} address is missing a domain or host"))?;
  let allow_http = scheme == "http" && is_local_or_private_host(host);
  if scheme != "https" && !allow_http {
    return Err(format!("Public {label} only allows HTTPS addresses"));
  }
  if !parsed.username().is_empty() || parsed.password().is_some() {
    return Err(format!("Please put the auth credentials in the token field below, not in the {label} URL"));
  }
  Ok(parsed.as_str().to_string())
}

fn normalize_auth_header_pair(
  raw_header_name: &str,
  raw_token: &str,
) -> Result<Option<(String, String)>, String> {
  let tok = raw_token.trim();
  if tok.is_empty() {
    return Ok(None);
  }
  if tok.contains('\r') || tok.contains('\n') {
    return Err("Auth token contains illegal line breaks".to_string());
  }
  let header_name = {
    let trimmed = raw_header_name.trim();
    if trimmed.is_empty() {
      "Authorization".to_string()
    } else {
      if trimmed
        .bytes()
        .any(|b| !(b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
      {
        return Err("Custom auth header name only supports letters, digits, -, and _".to_string());
      }
      trimmed.to_string()
    }
  };
  let value = if header_name.eq_ignore_ascii_case("Authorization") && !tok.contains(' ') {
    format!("Bearer {tok}")
  } else {
    tok.to_string()
  };
  Ok(Some((header_name, value)))
}

pub fn normalize_cloudflare_slot_target(
  raw_url: &str,
  raw_slot: &str,
  raw_token: &str,
) -> Result<(String, String, String), String> {
  let clean_url = normalize_http_sync_url(raw_url, "Cloudflare Worker")?;
  let mut parsed =
    Url::parse(&clean_url).map_err(|_| "Invalid Cloudflare Worker address format".to_string())?;
  parsed.set_query(None);
  parsed.set_fragment(None);
  let base = parsed.as_str().trim_end_matches('/').to_string();
  let slot = normalize_cloud_slot_id(raw_slot)?;
  let tok = raw_token.trim();
  if tok.chars().count() < 8 || tok.len() > 256 {
    return Err("Cloudflare sync slot access passphrase needs at least 8 characters".to_string());
  }
  if tok.contains('\r') || tok.contains('\n') {
    return Err("Cloudflare access passphrase contains illegal line breaks".to_string());
  }
  Ok((base.clone(), slot.clone(), format!("{base}/v1/cloud/{slot}")))
}

pub fn normalize_github_gist_filename(raw: Option<&str>) -> Result<String, String> {
  let name = normalize_cloud_filename(raw);
  if name.contains('/') || name.contains('\\') || name == "." || name == ".." {
    return Err("GitHub Gist file name must be a single-level file name (e.g. maam-sync.maam)".to_string());
  }
  Ok(name)
}

pub fn normalize_github_gist_id(raw: &str) -> Result<Option<String>, String> {
  let trimmed = raw.trim();
  if trimmed.is_empty() {
    return Ok(None);
  }
  let clean = if let Some(rest) = trimmed.strip_prefix("https://gist.github.com/") {
    rest
      .split('/')
      .filter(|s| !s.is_empty())
      .last()
      .unwrap_or("")
      .trim()
  } else {
    trimmed
  };
  if !(8..=64).contains(&clean.len()) || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
    return Err("Invalid GitHub Gist ID format (should be a hex ID; leave empty to auto-create on first upload)".to_string());
  }
  Ok(Some(clean.to_string()))
}

pub fn validate_cloud_sync_request_config(
  cfg: &CloudSyncRequestConfig,
  require_existing_gist_id: bool,
) -> Result<(), String> {
  match cfg.provider {
    CloudSyncProvider::Webdav => {
      let _ = normalize_webdav_target(&cfg.url, cfg.filename.as_deref())?;
      Ok(())
    }
    CloudSyncProvider::Http => {
      let _ = normalize_http_sync_url(&cfg.url, "HTTP sync endpoint")?;
      let _ = normalize_auth_header_pair(&cfg.auth_header_name, &cfg.auth_token)?;
      Ok(())
    }
    CloudSyncProvider::Cloudflare => {
      let _ = normalize_cloudflare_slot_target(&cfg.url, &cfg.slot_id, &cfg.auth_token)?;
      Ok(())
    }
    CloudSyncProvider::GithubGist => {
      let tok = cfg.auth_token.trim();
      if tok.is_empty() || tok.contains('\r') || tok.contains('\n') {
        return Err("Please fill in a valid GitHub Token (must include gist permission)".to_string());
      }
      let _ = normalize_github_gist_filename(cfg.filename.as_deref())?;
      let gist_id = normalize_github_gist_id(&cfg.gist_id)?;
      if require_existing_gist_id && gist_id.is_none() {
        return Err("No GitHub Gist ID bound yet; please upload from the source device first or fill in an existing Gist ID".to_string());
      }
      Ok(())
    }
    CloudSyncProvider::SelfHosted => {
      let _ = crate::self_hosted_sync::normalize_self_hosted_url(&cfg.url)?;
      if require_existing_gist_id && cfg.auth_token.trim().is_empty() {
        return Err("Please log in or register a self-hosted sync account first".to_string());
      }
      Ok(())
    }
  }
}

pub fn encode_cloud_sync_config_uri(
  payload: &CloudSyncSharePayload,
) -> Result<CloudSyncConfigQrResult, String> {
  let req_cfg = CloudSyncRequestConfig {
    provider: payload.provider,
    url: payload.url.clone(),
    username: payload.username.clone(),
    password: payload.password.clone(),
    filename: Some(payload.filename.clone()),
    auth_header_name: payload.auth_header_name.clone(),
    auth_token: payload.auth_token.clone(),
    gist_id: payload.gist_id.clone(),
    slot_id: payload.slot_id.clone(),
    sync_realtime_enabled: payload.sync_realtime_enabled,
  };
  validate_cloud_sync_request_config(&req_cfg, true)?;
  let _ = validate_sync_passphrase(&payload.sync_passphrase)?;
  let json = serde_json::to_vec(payload).map_err(|e| format!("Failed to serialize the cloud sync configuration: {e}"))?;
  let encoded = URL_SAFE_NO_PAD.encode(json);
  let config_uri = format!("{CLOUD_SYNC_CFG_PREFIX}{encoded}");
  let qr_svg = render_qr_svg(&config_uri)?;
  Ok(CloudSyncConfigQrResult { config_uri, qr_svg })
}

pub fn decode_cloud_sync_config_uri(raw: &str) -> Result<CloudSyncSharePayload, String> {
  let trimmed = raw.trim();
  let encoded = trimmed
    .strip_prefix(CLOUD_SYNC_CFG_PREFIX)
    .ok_or_else(|| "Invalid cloud sync configuration code format (should start with maam-cloud-cfg://v1/)".to_string())?;
  let bytes = URL_SAFE_NO_PAD
    .decode(encoded.trim())
    .map_err(|_| "Cloud sync configuration code encoding is corrupted".to_string())?;
  if bytes.len() > 64 * 1024 {
    return Err("Cloud sync configuration code is too long".to_string());
  }
  let mut payload: CloudSyncSharePayload =
    serde_json::from_slice(&bytes).map_err(|_| "Failed to parse the cloud sync configuration code".to_string())?;
  if payload.v != 1 {
    return Err("Unsupported cloud sync configuration code version".to_string());
  }
  payload.auto_push_interval_mins = payload.auto_push_interval_mins.clamp(1, 1440);
  if payload.filename.trim().is_empty() {
    payload.filename = "maam-sync.maam".to_string();
  }
  let req_cfg = CloudSyncRequestConfig {
    provider: payload.provider,
    url: payload.url.clone(),
    username: payload.username.clone(),
    password: payload.password.clone(),
    filename: Some(payload.filename.clone()),
    auth_header_name: payload.auth_header_name.clone(),
    auth_token: payload.auth_token.clone(),
    gist_id: payload.gist_id.clone(),
    slot_id: payload.slot_id.clone(),
    sync_realtime_enabled: payload.sync_realtime_enabled,
  };
  validate_cloud_sync_request_config(&req_cfg, true)?;
  let _ = validate_sync_passphrase(&payload.sync_passphrase)?;
  Ok(payload)
}

fn build_github_headers(token: &str) -> HashMap<String, String> {
  let mut headers = HashMap::new();
  headers.insert(
    "Authorization".to_string(),
    format!("Bearer {}", token.trim()),
  );
  headers.insert(
    "Accept".to_string(),
    "application/vnd.github+json".to_string(),
  );
  headers.insert(
    "X-GitHub-Api-Version".to_string(),
    "2022-11-28".to_string(),
  );
  headers.insert(
    "User-Agent".to_string(),
    "MultiAgentAccountManager/0.5".to_string(),
  );
  headers
}

#[derive(Debug, Deserialize)]
struct GithubGistFileEntry {
  #[serde(default)]
  content: Option<String>,
  #[serde(default)]
  truncated: bool,
  #[serde(default)]
  raw_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GithubGistApiResp {
  #[serde(default)]
  id: String,
  #[serde(default)]
  html_url: Option<String>,
  #[serde(default)]
  files: BTreeMap<String, Option<GithubGistFileEntry>>,
}

pub(crate) async fn cloud_http_request(
  app: &tauri::AppHandle,
  method: &str,
  url: &str,
  headers: HashMap<String, String>,
  body: Option<String>,
  allow_redirect: bool,
) -> Result<(u16, String), String> {
  #[cfg(desktop)]
  {
    let _ = app;
    let policy = if allow_redirect {
      reqwest::redirect::Policy::limited(3)
    } else {
      reqwest::redirect::Policy::none()
    };
    let client = crate::platform::new_reqwest_client_builder()
      .user_agent("MultiAgentAccountManager/0.5")
      .redirect(policy)
      .connect_timeout(Duration::from_secs(15))
      .timeout(Duration::from_secs(60))
      .build()
      .map_err(|e| format!("Failed to initialize the cloud sync request: {e}"))?;
    let http_method = reqwest::Method::from_bytes(method.as_bytes())
      .map_err(|_| "Unsupported HTTP method".to_string())?;
    let mut req = client.request(http_method, url);
    for (k, v) in headers {
      req = req.header(&k, v);
    }
    if let Some(payload) = body {
      req = req.body(payload);
    }
    let resp = req
      .send()
      .await
      .map_err(|e| format!("Failed to connect to the cloud sync service: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp
      .text()
      .await
      .map_err(|e| format!("Failed to read the cloud sync response: {e}"))?;
    Ok((status, text))
  }
  #[cfg(mobile)]
  {
    let _ = allow_redirect;
    let resp = crate::platform::mobile::http_request(app, method, url, headers, body).await?;
    Ok((resp.status, resp.body))
  }
}

pub async fn test_cloud_sync_connection(
  app: &tauri::AppHandle,
  cfg: &CloudSyncRequestConfig,
) -> Result<CloudSyncTestResult, String> {
  match cfg.provider {
    CloudSyncProvider::Webdav => {
      let res = test_webdav_connection(
        app,
        &cfg.url,
        &cfg.username,
        &cfg.password,
        cfg.filename.as_deref(),
      )
      .await?;
      Ok(CloudSyncTestResult {
        ok: res.ok,
        remote_url: res.remote_url,
        file_exists: res.file_exists,
        resolved_gist_id: None,
        message: res.message,
      })
    }
    CloudSyncProvider::Http => {
      let clean_url = normalize_http_sync_url(&cfg.url, "HTTP sync endpoint")?;
      let mut headers = HashMap::new();
      if let Some((k, v)) = normalize_auth_header_pair(&cfg.auth_header_name, &cfg.auth_token)? {
        headers.insert(k, v);
      }
      let (mut status, _) =
        cloud_http_request(app, "HEAD", &clean_url, headers.clone(), None, false).await?;
      if status == 405 || status == 501 {
        status = cloud_http_request(app, "GET", &clean_url, headers, None, false)
          .await?
          .0;
      }
      match status {
        200..=299 => Ok(CloudSyncTestResult {
          ok: true,
          remote_url: clean_url,
          file_exists: true,
          resolved_gist_id: None,
          message: "HTTP sync endpoint connected; remote encrypted backup detected".to_string(),
        }),
        404 => Ok(CloudSyncTestResult {
          ok: true,
          remote_url: clean_url,
          file_exists: false,
          resolved_gist_id: None,
          message: "HTTP sync endpoint reachable (no remote backup yet; click upload to create one)".to_string(),
        }),
        401 | 403 => Err("HTTP endpoint authentication failed (401/403); please check the auth header and token".to_string()),
        _ => Err(format!("HTTP endpoint test error (HTTP {status})")),
      }
    }
    CloudSyncProvider::Cloudflare => {
      let (_, slot, slot_url) =
        normalize_cloudflare_slot_target(&cfg.url, &cfg.slot_id, &cfg.auth_token)?;
      let mut headers = HashMap::new();
      headers.insert("X-Sync-Token".to_string(), cfg.auth_token.trim().to_string());
      let (status, _) = cloud_http_request(app, "HEAD", &slot_url, headers, None, false).await?;
      match status {
        200..=299 => Ok(CloudSyncTestResult {
          ok: true,
          remote_url: slot_url,
          file_exists: true,
          resolved_gist_id: None,
          message: format!("Cloudflare slot [{slot}] connected; cloud backup detected"),
        }),
        404 => Ok(CloudSyncTestResult {
          ok: true,
          remote_url: slot_url,
          file_exists: false,
          resolved_gist_id: None,
          message: format!("Cloudflare slot [{slot}] available (no data yet; this passphrase will be bound automatically after upload)"),
        }),
        401 | 403 => Err("Cloudflare slot access passphrase mismatch (401/403)".to_string()),
        _ => Err(format!(
          "Cloudflare Worker response error (HTTP {status}); please confirm the latest relay-worker is deployed"
        )),
      }
    }
    CloudSyncProvider::GithubGist => {
      let tok = cfg.auth_token.trim();
      if tok.is_empty() {
        return Err("Please fill in a GitHub Token (must have gist permission)".to_string());
      }
      let filename = normalize_github_gist_filename(cfg.filename.as_deref())?;
      let headers = build_github_headers(tok);
      if let Some(gid) = normalize_github_gist_id(&cfg.gist_id)? {
        let api_url = format!("https://api.github.com/gists/{gid}");
        let (status, body) = cloud_http_request(app, "GET", &api_url, headers, None, false).await?;
        match status {
          200..=299 => {
            let parsed: GithubGistApiResp =
              serde_json::from_str(&body).map_err(|_| "Failed to parse GitHub Gist information".to_string())?;
            let exists = parsed
              .files
              .get(&filename)
              .and_then(|v| v.as_ref())
              .is_some();
            Ok(CloudSyncTestResult {
              ok: true,
              remote_url: parsed.html_url.unwrap_or(api_url),
              file_exists: exists,
              resolved_gist_id: Some(parsed.id),
              message: if exists {
                format!("GitHub Gist connected; file {filename} detected")
              } else {
                format!("GitHub Gist connected (does not contain {filename} yet; it will be written on upload)")
              },
            })
          }
          401 | 403 => Err("GitHub Token is invalid or missing gist permission".to_string()),
          404 => Err("Specified Gist ID not found (404); leave it empty to auto-create a private Gist on upload".to_string()),
          _ => Err(format!("GitHub API response error (HTTP {status})")),
        }
      } else {
        let (status, body) = cloud_http_request(
          app,
          "GET",
          "https://api.github.com/user",
          headers,
          None,
          false,
        )
        .await?;
        match status {
          200..=299 => {
            let login = serde_json::from_str::<serde_json::Value>(&body)
              .ok()
              .and_then(|v| v.get("login").and_then(|l| l.as_str()).map(ToString::to_string))
              .unwrap_or_else(|| "GitHub".to_string());
            Ok(CloudSyncTestResult {
              ok: true,
              remote_url: "https://gist.github.com".to_string(),
              file_exists: false,
              resolved_gist_id: None,
              message: format!("GitHub Token verified ({login}); a private Gist will be auto-created on first upload"),
            })
          }
          401 | 403 => Err("GitHub Token is invalid or expired".to_string()),
          _ => Err(format!("Failed to verify the GitHub Token (HTTP {status})")),
        }
      }
    }
    CloudSyncProvider::SelfHosted => {
      crate::self_hosted_sync::test_connection(app, &cfg.url, &cfg.auth_token).await
    }
  }
}

pub async fn upload_cloud_sync_bundle(
  app: &tauri::AppHandle,
  cfg: &CloudSyncRequestConfig,
  encrypted_json: String,
) -> Result<(String, Option<String>), String> {
  match cfg.provider {
    CloudSyncProvider::Webdav => {
      let url = upload_webdav_bundle(
        app,
        &cfg.url,
        &cfg.username,
        &cfg.password,
        cfg.filename.as_deref(),
        encrypted_json,
      )
      .await?;
      Ok((url, None))
    }
    CloudSyncProvider::Http => {
      let clean_url = normalize_http_sync_url(&cfg.url, "HTTP sync endpoint")?;
      let mut headers = HashMap::new();
      headers.insert(
        "Content-Type".to_string(),
        "application/json; charset=utf-8".to_string(),
      );
      if let Some((k, v)) = normalize_auth_header_pair(&cfg.auth_header_name, &cfg.auth_token)? {
        headers.insert(k, v);
      }
      let (status, _) =
        cloud_http_request(app, "PUT", &clean_url, headers, Some(encrypted_json), false).await?;
      match status {
        200..=299 => Ok((clean_url, None)),
        401 | 403 => Err("HTTP endpoint authentication failed (401/403); please check the auth header and token".to_string()),
        _ => Err(format!("Failed to upload to the HTTP endpoint (HTTP {status})")),
      }
    }
    CloudSyncProvider::Cloudflare => {
      let (_, _, slot_url) =
        normalize_cloudflare_slot_target(&cfg.url, &cfg.slot_id, &cfg.auth_token)?;
      let mut headers = HashMap::new();
      headers.insert(
        "Content-Type".to_string(),
        "application/json; charset=utf-8".to_string(),
      );
      headers.insert("X-Sync-Token".to_string(), cfg.auth_token.trim().to_string());
      let (status, body) =
        cloud_http_request(app, "PUT", &slot_url, headers, Some(encrypted_json), false).await?;
      match status {
        200..=299 => Ok((slot_url, None)),
        401 | 403 => Err("Cloudflare slot access passphrase mismatch (401/403)".to_string()),
        413 => Err("Sync package exceeds the Cloudflare Worker size limit".to_string()),
        _ => Err(format!("Failed to upload to the Cloudflare slot (HTTP {status}): {body}")),
      }
    }
    CloudSyncProvider::GithubGist => {
      let tok = cfg.auth_token.trim();
      if tok.is_empty() {
        return Err("Please fill in a GitHub Token (must have gist permission)".to_string());
      }
      let filename = normalize_github_gist_filename(cfg.filename.as_deref())?;
      let mut headers = build_github_headers(tok);
      headers.insert(
        "Content-Type".to_string(),
        "application/json; charset=utf-8".to_string(),
      );
      let gist_id_opt = normalize_github_gist_id(&cfg.gist_id)?;
      let files_obj = serde_json::json!({
        filename: {
          "content": encrypted_json
        }
      });
      let (method, api_url, body_json) = if let Some(ref gid) = gist_id_opt {
        (
          "PATCH",
          format!("https://api.github.com/gists/{gid}"),
          serde_json::json!({ "files": files_obj }).to_string(),
        )
      } else {
        (
          "POST",
          "https://api.github.com/gists".to_string(),
          serde_json::json!({
            "description": "Diehao Encrypted Cloud Sync Vault (AES-256-GCM)",
            "public": false,
            "files": files_obj
          })
          .to_string(),
        )
      };
      let (status, resp_body) =
        cloud_http_request(app, method, &api_url, headers, Some(body_json), false).await?;
      match status {
        200..=299 => {
          let parsed: GithubGistApiResp = serde_json::from_str(&resp_body)
            .map_err(|_| "Failed to parse the GitHub Gist upload result".to_string())?;
          let remote = parsed
            .html_url
            .unwrap_or_else(|| format!("https://gist.github.com/{}", parsed.id));
          Ok((remote, Some(parsed.id)))
        }
        401 | 403 => Err("GitHub authentication failed or missing gist permission (401/403)".to_string()),
        404 => Err("Specified Gist ID not found (404); please clear the Gist ID to auto-create a private Gist again".to_string()),
        _ => Err(format!("Failed to upload to GitHub Gist (HTTP {status})")),
      }
    }
    CloudSyncProvider::SelfHosted => {
      let clean_base = crate::self_hosted_sync::push_snapshot(
        app,
        &cfg.url,
        &cfg.auth_token,
        &encrypted_json,
        None,
      )
      .await?;
      Ok((format!("{clean_base}/v1/snapshot"), None))
    }
  }
}

fn extract_github_gist_raw_or_content(
  body: &str,
  filename: &str,
) -> Result<(Option<String>, Option<String>), String> {
  let parsed: GithubGistApiResp =
    serde_json::from_str(body).map_err(|_| "Failed to parse the GitHub Gist response".to_string())?;
  let entry = parsed
    .files
    .get(filename)
    .and_then(|v| v.as_ref())
    .ok_or_else(|| format!("GitHub Gist has no backup file {filename} yet; please upload from the source device first"))?;
  if !entry.truncated {
    if let Some(ref content) = entry.content {
      let trimmed = content.trim();
      if !trimmed.is_empty() {
        return Ok((Some(trimmed.to_string()), None));
      }
    }
  }
  if let Some(ref raw_url) = entry.raw_url {
    return Ok((None, Some(raw_url.clone())));
  }
  Err("GitHub Gist sync file content is empty".to_string())
}

pub fn validate_github_gist_raw_url(raw_url: &str) -> Result<String, String> {
  let trimmed = raw_url.trim();
  let parsed = Url::parse(trimmed).map_err(|_| "Invalid GitHub Gist raw_url format".to_string())?;
  if !parsed.scheme().eq_ignore_ascii_case("https") {
    return Err("GitHub Gist raw_url only allows HTTPS".to_string());
  }
  let host = parsed
    .host_str()
    .map(str::trim)
    .unwrap_or("")
    .to_ascii_lowercase();
  if host != "gist.githubusercontent.com" && host != "raw.githubusercontent.com" {
    return Err("GitHub Gist raw_url domain is not on the allowlist".to_string());
  }
  Ok(parsed.as_str().to_string())
}

pub async fn download_cloud_sync_bundle(
  app: &tauri::AppHandle,
  cfg: &CloudSyncRequestConfig,
) -> Result<String, String> {
  match cfg.provider {
    CloudSyncProvider::Webdav => {
      download_webdav_bundle(
        app,
        &cfg.url,
        &cfg.username,
        &cfg.password,
        cfg.filename.as_deref(),
      )
      .await
    }
    CloudSyncProvider::Http => {
      let clean_url = normalize_http_sync_url(&cfg.url, "HTTP sync endpoint")?;
      let mut headers = HashMap::new();
      if let Some((k, v)) = normalize_auth_header_pair(&cfg.auth_header_name, &cfg.auth_token)? {
        headers.insert(k, v);
      }
      let (status, body) = cloud_http_request(app, "GET", &clean_url, headers, None, false).await?;
      match status {
        200..=299 => {
          let trimmed = body.trim().to_string();
          if trimmed.is_empty() {
            return Err("Remote HTTP backup content is empty".to_string());
          }
          if trimmed.len() > MAX_SYNC_BODY_BYTES {
            return Err("Remote HTTP backup exceeds the size limit".to_string());
          }
          Ok(trimmed)
        }
        401 | 403 => Err("HTTP endpoint authentication failed (401/403)".to_string()),
        404 => Err("Remote has no backup file yet (404)".to_string()),
        _ => Err(format!("Failed to pull from the HTTP endpoint (HTTP {status})")),
      }
    }
    CloudSyncProvider::Cloudflare => {
      let (_, _, slot_url) =
        normalize_cloudflare_slot_target(&cfg.url, &cfg.slot_id, &cfg.auth_token)?;
      let mut headers = HashMap::new();
      headers.insert("X-Sync-Token".to_string(), cfg.auth_token.trim().to_string());
      let (status, body) = cloud_http_request(app, "GET", &slot_url, headers, None, false).await?;
      match status {
        200..=299 => {
          let trimmed = body.trim().to_string();
          if trimmed.is_empty() {
            return Err("Cloudflare slot content is empty".to_string());
          }
          if trimmed.len() > MAX_SYNC_BODY_BYTES {
            return Err("Cloudflare slot exceeds the size limit".to_string());
          }
          Ok(trimmed)
        }
        401 | 403 => Err("Cloudflare slot access passphrase mismatch (401/403)".to_string()),
        404 => Err("Cloudflare slot has no backup file yet (404)".to_string()),
        _ => Err(format!("Failed to pull from the Cloudflare slot (HTTP {status})")),
      }
    }
    CloudSyncProvider::GithubGist => {
      let tok = cfg.auth_token.trim();
      if tok.is_empty() {
        return Err("Please fill in a GitHub Token".to_string());
      }
      let filename = normalize_github_gist_filename(cfg.filename.as_deref())?;
      let gid = normalize_github_gist_id(&cfg.gist_id)?
        .ok_or_else(|| "No GitHub Gist ID bound yet; please upload from the source device first or fill in a Gist ID".to_string())?;
      let api_url = format!("https://api.github.com/gists/{gid}");
      let headers = build_github_headers(tok);
      let (status, body) = cloud_http_request(app, "GET", &api_url, headers, None, false).await?;
      match status {
        200..=299 => {
          let (content_opt, raw_url_opt) = extract_github_gist_raw_or_content(&body, &filename)?;
          let text = if let Some(c) = content_opt {
            c
          } else if let Some(raw_url) = raw_url_opt {
            let safe_raw_url = validate_github_gist_raw_url(&raw_url)?;
            let mut raw_headers = HashMap::new();
            raw_headers.insert(
              "User-Agent".to_string(),
              "MultiAgentAccountManager/0.5".to_string(),
            );
            let (raw_st, raw_body) =
              cloud_http_request(app, "GET", &safe_raw_url, raw_headers, None, true).await?;
            if !(200..300).contains(&raw_st) {
              return Err(format!("Failed to read the GitHub Gist raw content (HTTP {raw_st})"));
            }
            raw_body.trim().to_string()
          } else {
            return Err("GitHub Gist file content is unavailable".to_string());
          };
          if text.is_empty() {
            return Err("GitHub Gist backup file is empty".to_string());
          }
          if text.len() > MAX_SYNC_BODY_BYTES {
            return Err("GitHub Gist backup exceeds the size limit".to_string());
          }
          Ok(text)
        }
        401 | 403 => Err("GitHub Token is invalid or has no permission to read this Gist (401/403)".to_string()),
        404 => Err("Specified GitHub Gist not found (404)".to_string()),
        _ => Err(format!("Failed to pull from GitHub Gist (HTTP {status})")),
      }
    }
    CloudSyncProvider::SelfHosted => {
      crate::self_hosted_sync::pull_snapshot(app, &cfg.url, &cfg.auth_token).await
    }
  }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebDavTestResult {
  pub ok: bool,
  pub remote_url: String,
  pub file_exists: bool,
  pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebDavPushResult {
  pub remote_url: String,
  pub account_count: usize,
  pub cookie_account_count: usize,
  pub size_bytes: usize,
}

fn is_local_or_private_host(host: &str) -> bool {
  let clean = host.trim().trim_start_matches('[').trim_end_matches(']');
  let lower = clean.to_ascii_lowercase();
  if lower == "localhost" || lower.ends_with(".local") {
    return true;
  }
  if let Ok(ip) = lower.parse::<IpAddr>() {
    return match ip {
      IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
      IpAddr::V6(v6) => v6.is_loopback(),
    };
  }
  false
}

pub fn normalize_webdav_target(
  raw_url: &str,
  raw_filename: Option<&str>,
) -> Result<(String, String, String), String> {
  let trimmed_url = raw_url.trim();
  if trimmed_url.is_empty() {
    return Err("Enter the WebDAV service address (e.g. https://dav.jianguoyun.com/dav/)".to_string());
  }
  let mut parsed = Url::parse(trimmed_url).map_err(|_| "Invalid WebDAV service address format".to_string())?;
  let scheme = parsed.scheme().to_ascii_lowercase();
  let host = parsed
    .host_str()
    .map(str::trim)
    .filter(|h| !h.is_empty())
    .ok_or_else(|| "WebDAV service address is missing a domain or host".to_string())?
    .to_string();
  let allow_http = scheme == "http" && is_local_or_private_host(&host);
  if scheme != "https" && !allow_http {
    return Err("Public WebDAV only allows HTTPS addresses".to_string());
  }
  if !parsed.username().is_empty() || parsed.password().is_some() {
    return Err("Enter your WebDAV username and password in the dedicated fields below, not in the URL".to_string());
  }
  if parsed.query().is_some() || parsed.fragment().is_some() {
    return Err("WebDAV address must not contain query parameters or fragments".to_string());
  }

  let raw_file = raw_filename.unwrap_or("").trim();
  let mut clean_filename = if raw_file.is_empty() {
    "maam-sync.maam".to_string()
  } else {
    raw_file.trim_matches('/').to_string()
  };
  let parts: Vec<&str> = clean_filename.split('/').collect();
  if parts.is_empty() || parts.iter().any(|p| p.is_empty() || *p == "." || *p == "..") {
    return Err("Invalid WebDAV sync filename format".to_string());
  }
  clean_filename = parts.join("/");

  let path_str = parsed.path().trim_end_matches('/').to_string();
  if path_str.to_ascii_lowercase().ends_with(".maam")
    && (raw_file.is_empty() || raw_file.eq_ignore_ascii_case("maam-sync.maam"))
  {
    if let Some((parent, leaf)) = path_str.rsplit_once('/') {
      parsed.set_path(&format!("{}/", parent));
      clean_filename = leaf.to_string();
    }
  } else {
    let dir_path = if path_str.is_empty() {
      "/".to_string()
    } else {
      format!("{path_str}/")
    };
    parsed.set_path(&dir_path);
  }

  let base_dir_url = parsed.as_str().to_string();
  let full_url = parsed
    .join(&clean_filename)
    .map_err(|_| "Failed to build the WebDAV file address".to_string())?
    .to_string();
  Ok((base_dir_url, clean_filename, full_url))
}

fn build_webdav_headers(
  username: &str,
  password: &str,
  content_type: Option<&str>,
) -> HashMap<String, String> {
  let mut headers = HashMap::new();
  if !username.trim().is_empty() || !password.is_empty() {
    let creds = format!("{}:{}", username.trim(), password);
    headers.insert("Authorization".to_string(), format!("Basic {}", B64.encode(creds)));
  }
  if let Some(ct) = content_type {
    headers.insert("Content-Type".to_string(), ct.to_string());
  }
  headers
}

async fn webdav_http_request(
  app: &tauri::AppHandle,
  method: &str,
  url: &str,
  headers: HashMap<String, String>,
  body: Option<String>,
) -> Result<(u16, String), String> {
  #[cfg(desktop)]
  {
    let _ = app;
    let client = crate::platform::new_reqwest_client_builder()
      .user_agent("MultiAgentAccountManager/0.2")
      .redirect(reqwest::redirect::Policy::none())
      .connect_timeout(Duration::from_secs(15))
      .timeout(Duration::from_secs(60))
      .build()
      .map_err(|e| format!("Failed to initialize the WebDAV request: {e}"))?;
    let http_method = reqwest::Method::from_bytes(method.as_bytes())
      .map_err(|_| "Unsupported HTTP method".to_string())?;
    let mut req = client.request(http_method, url);
    for (k, v) in headers {
      req = req.header(&k, v);
    }
    if let Some(payload) = body {
      req = req.body(payload);
    }
    let resp = req
      .send()
      .await
      .map_err(|e| format!("Failed to connect to the WebDAV service: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp
      .text()
      .await
      .map_err(|e| format!("Failed to read the WebDAV response: {e}"))?;
    Ok((status, text))
  }
  #[cfg(mobile)]
  {
    let resp = crate::platform::mobile::http_request(app, method, url, headers, body).await?;
    Ok((resp.status, resp.body))
  }
}

pub async fn test_webdav_connection(
  app: &tauri::AppHandle,
  raw_url: &str,
  username: &str,
  password: &str,
  raw_filename: Option<&str>,
) -> Result<WebDavTestResult, String> {
  let (base_dir_url, _, full_url) = normalize_webdav_target(raw_url, raw_filename)?;
  let headers = build_webdav_headers(username, password, None);
  #[cfg(not(target_os = "android"))]
  let status = {
    let mut propfind_headers = headers.clone();
    propfind_headers.insert("Depth".to_string(), "0".to_string());
    let (st, _) =
      webdav_http_request(app, "PROPFIND", &base_dir_url, propfind_headers, None).await?;
    if st == 405 || st == 501 {
      let (opt_st, _) =
        webdav_http_request(app, "OPTIONS", &base_dir_url, headers.clone(), None).await?;
      if opt_st == 405 {
        webdav_http_request(app, "HEAD", &base_dir_url, headers.clone(), None).await?.0
      } else {
        opt_st
      }
    } else {
      st
    }
  };
  #[cfg(target_os = "android")]
  let status = {
    let (opt_st, _) =
      webdav_http_request(app, "OPTIONS", &base_dir_url, headers.clone(), None).await?;
    if opt_st == 405 {
      webdav_http_request(app, "HEAD", &base_dir_url, headers.clone(), None).await?.0
    } else {
      opt_st
    }
  };
  if status == 401 || status == 403 {
    return Err("WebDAV authentication failed. Check your account or app password.".to_string());
  }
  if status == 404 {
    return Err("WebDAV directory does not exist (HTTP 404); please confirm the path was created in the drive".to_string());
  }
  if !(200..300).contains(&status) {
    return Err(format!("WebDAV service error (HTTP {status})"));
  }
  let (head_status, _) = webdav_http_request(app, "HEAD", &full_url, headers, None).await?;
  if head_status == 401 {
    return Err("WebDAV authentication failed. Check your account or app password.".to_string());
  }
  if head_status == 403 {
    return Err("No access to the WebDAV target directory (HTTP 403). If you use Nutstore, specify a subdirectory (e.g. /dav/diehao/).".to_string());
  }
  let file_exists = (200..300).contains(&head_status);
  let message = if file_exists {
    "WebDAV connection succeeded. A remote sync backup file was found.".to_string()
  } else {
    "WebDAV connection succeeded (no remote backup file yet; click upload to create one).".to_string()
  };
  Ok(WebDavTestResult {
    ok: true,
    remote_url: full_url,
    file_exists,
    message,
  })
}

pub async fn upload_webdav_bundle(
  app: &tauri::AppHandle,
  raw_url: &str,
  username: &str,
  password: &str,
  raw_filename: Option<&str>,
  encrypted_json: String,
) -> Result<String, String> {
  let (base_dir_url, clean_filename, full_url) = normalize_webdav_target(raw_url, raw_filename)?;
  let headers = build_webdav_headers(username, password, Some("application/json; charset=utf-8"));
  #[cfg_attr(target_os = "android", allow(unused_mut))]
  let (mut status, _) =
    webdav_http_request(app, "PUT", &full_url, headers.clone(), Some(encrypted_json.clone())).await?;
  #[cfg(not(target_os = "android"))]
  if status == 409 || status == 404 {
    let mkcol_headers = build_webdav_headers(username, password, None);
    let _ = webdav_http_request(app, "MKCOL", &base_dir_url, mkcol_headers.clone(), None).await;
    if let Some((sub_parent, _)) = clean_filename.rsplit_once('/') {
      if let Ok(base_parsed) = Url::parse(&base_dir_url) {
        if let Ok(sub_url) = base_parsed.join(&format!("{sub_parent}/")) {
          let _ = webdav_http_request(app, "MKCOL", sub_url.as_str(), mkcol_headers, None).await;
        }
      }
    }
    (status, _) = webdav_http_request(app, "PUT", &full_url, headers, Some(encrypted_json)).await?;
  }
  #[cfg(target_os = "android")]
  let _ = (base_dir_url, clean_filename);
  match status {
    200..=299 => Ok(full_url),
    401 | 403 => Err("WebDAV authentication failed. Check your account or app password.".to_string()),
    404 | 409 => Err(format!(
      "Remote directory does not exist (HTTP {status}); please create the corresponding directory in the WebDAV drive first"
    )),
    _ => Err(format!("Failed to upload to WebDAV (HTTP {status})")),
  }
}

pub async fn download_webdav_bundle(
  app: &tauri::AppHandle,
  raw_url: &str,
  username: &str,
  password: &str,
  raw_filename: Option<&str>,
) -> Result<String, String> {
  let (_, _, full_url) = normalize_webdav_target(raw_url, raw_filename)?;
  let headers = build_webdav_headers(username, password, None);
  let (status, body) = webdav_http_request(app, "GET", &full_url, headers, None).await?;
  match status {
    200..=299 => {
      let trimmed = body.trim().to_string();
      if trimmed.is_empty() {
        return Err("Remote WebDAV backup file is empty".to_string());
      }
      if trimmed.len() > MAX_SYNC_BODY_BYTES {
        return Err("Remote WebDAV backup file exceeds the size limit".to_string());
      }
      Ok(trimmed)
    }
    401 | 403 => Err("WebDAV authentication failed. Check your account or app password.".to_string()),
    404 => Err("No backup file on the remote yet. On the source device, click \"Encrypt and upload to WebDAV\" first.".to_string()),
    _ => Err(format!("Failed to pull from WebDAV (HTTP {status})")),
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::providers::ProviderId;
  use crate::storage::{AccountRecord, AuthState};

  #[test]
  fn encrypt_decrypt_roundtrip_and_wrong_passphrase() {
    let mut cookies = BTreeMap::new();
    cookies.insert(
      "muse:11111111-1111-4111-8111-111111111111".to_string(),
      vec![ImportedCookieSpec {
        name: "sid".to_string(),
        value: "secret-val".to_string(),
        domain: ".muse.ai".to_string(),
        path: "/".to_string(),
        secure: true,
        http_only: true,
        same_site: Some("lax".to_string()),
        max_age_secs: Some(3600),
      }],
    );
    let payload = SyncBundlePayload {
      schema_version: 1,
      exported_at_ms: 1700000000000,
      source_platform: "macos".to_string(),
      accounts: vec![AccountRecord {
        provider_id: ProviderId::muse(),
        uuid: "11111111-1111-4111-8111-111111111111".to_string(),
        alias: "work@example.com".to_string(),
        created_at_ms: 1700000000000,
        auto_alias: false,
        proxy_url: None,
        proxy_via_relay: false,
        proxy_pool_id: None,
        proxy_pool_node_id: None,
        proxy_session_nonce: None,
        timezone: Some("America/New_York".to_string()),
        avatar_url: None,
        quota_text: None,
        quota_percent: None,
        quota_detail: None,
        auth_state: AuthState::Authenticated,
        auth_updated_at_ms: 0,
        cookie_expires_at_ms: None,
        cookie_session_only: false,
        lightweight_chat: false,
        cue_agents: Vec::new(),
        active_cue_agent_uid: None,
      }],
      account_cookies: cookies,
      dot_oauth_credentials: BTreeMap::new(),
      group_chats: Vec::new(),
      external_agents: Vec::new(),
      cue_direct_chats: Vec::new(),
      custom_providers: Vec::new(),
      prompt_templates: Vec::new(),
      notes: Vec::new(),
      proxy_pools: vec![ProxyPool {
        id: "pool-socks5-test".to_string(),
        name: "Socks5 Pool".to_string(),
        proxies: vec!["socks5://127.0.0.1:1080".to_string()],
        timezone: Some("America/New_York".to_string()),
        subscription_url: None,
        node_filter: None,
        subscription_nodes: Vec::new(),
        subscription_updated_at_ms: None,
        bypass_tun: true,
        dynamic_rotating: false,
        updated_at_ms: 1700000000000,
      }],
      provider_order: Vec::new(),
    };

    let encrypted = encrypt_sync_bundle(&payload, "pass1234").expect("encrypt ok");
    let err = decrypt_sync_bundle(&encrypted, "wrong999").unwrap_err();
    assert!(err.contains("passphrase is incorrect"));
    let dec = decrypt_sync_bundle(&encrypted, "pass1234").expect("decrypt ok");
    assert_eq!(dec.accounts.len(), 1);
    assert_eq!(dec.accounts[0].alias, "work@example.com");
    assert_eq!(dec.proxy_pools.len(), 1);
    assert_eq!(dec.proxy_pools[0].proxies, vec!["socks5://127.0.0.1:1080".to_string()]);
    assert_eq!(dec.proxy_pools[0].updated_at_ms, 1700000000000);
    assert_eq!(
      dec.account_cookies["muse:11111111-1111-4111-8111-111111111111"][0].value,
      "secret-val"
    );
  }

  #[test]
  fn parse_lan_target_supports_sync_uri_and_rejects_public_ip() {
    let (ip, port, pass) =
      parse_lan_target("maam-sync://192.168.1.25:54321#123456", "").expect("parse uri");
    assert_eq!(ip, Ipv4Addr::new(192, 168, 1, 25));
    assert_eq!(port, 54321);
    assert_eq!(pass, "123456");

    let err = parse_lan_target("8.8.8.8:8080", "123456").unwrap_err();
    assert!(err.contains("private-network"));
  }

  #[test]
  fn normalize_http_and_cloudflare_and_gist_validation() {
    let s3_url = "https://bucket.example.com/sync/vault.maam?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Signature=abc";
    assert_eq!(
      normalize_http_sync_url(s3_url, "HTTP sync endpoint").unwrap(),
      s3_url
    );
    assert!(normalize_http_sync_url("http://8.8.8.8/vault.maam", "HTTP sync endpoint").is_err());
    assert!(normalize_http_sync_url("http://192.168.1.20:8080/vault.maam", "HTTP sync endpoint").is_ok());

    let (header_k, header_v) = normalize_auth_header_pair("", "my-secret-token").unwrap().unwrap();
    assert_eq!(header_k, "Authorization");
    assert_eq!(header_v, "Bearer my-secret-token");

    let (_, slot, cf_url) =
      normalize_cloudflare_slot_target("https://sync.example.workers.dev/", "work_mbp", "12345678")
        .unwrap();
    assert_eq!(slot, "work_mbp");
    assert_eq!(cf_url, "https://sync.example.workers.dev/v1/cloud/work_mbp");
    assert!(normalize_cloudflare_slot_target("https://sync.example.workers.dev", "bad/slot", "12345678").is_err());

    assert_eq!(
      normalize_github_gist_id("https://gist.github.com/ldjx7/0123456789abcdef0123456789abcdef")
        .unwrap()
        .as_deref(),
      Some("0123456789abcdef0123456789abcdef")
    );
  }

  #[test]
  fn extract_github_gist_handles_inline_and_truncated() {
    let inline_json = r#"{
      "id": "abc12345",
      "files": {
        "maam-sync.maam": {
          "content": "{\"magic\":\"MAAM_SYNC\"}",
          "truncated": false,
          "raw_url": "https://gist.githubusercontent.com/u/abc12345/raw/maam-sync.maam"
        }
      }
    }"#;
    let (c1, r1) = extract_github_gist_raw_or_content(inline_json, "maam-sync.maam").unwrap();
    assert!(c1.unwrap().contains("MAAM_SYNC"));
    assert!(r1.is_none());

    let trunc_json = r#"{
      "id": "abc12345",
      "files": {
        "maam-sync.maam": {
          "content": "partial",
          "truncated": true,
          "raw_url": "https://gist.githubusercontent.com/u/abc12345/raw/maam-sync.maam"
        }
      }
    }"#;
    let (c2, r2) = extract_github_gist_raw_or_content(trunc_json, "maam-sync.maam").unwrap();
    assert!(c2.is_none());
    assert_eq!(
      r2.as_deref(),
      Some("https://gist.githubusercontent.com/u/abc12345/raw/maam-sync.maam")
    );
  }

  #[test]
  fn cloud_sync_config_uri_roundtrip() {
    let payload = CloudSyncSharePayload {
      v: 1,
      provider: CloudSyncProvider::Cloudflare,
      url: "https://my-sync.example.workers.dev".to_string(),
      username: String::new(),
      password: String::new(),
      filename: "maam-sync.maam".to_string(),
      auth_header_name: String::new(),
      auth_token: "slot-token-9988".to_string(),
      gist_id: String::new(),
      slot_id: "mac-mini".to_string(),
      sync_passphrase: "my-e2ee-passphrase".to_string(),
      auto_sync_enabled: true,
      auto_pull_on_startup: true,
      auto_push_on_auth: true,
      auto_pull_on_resume: true,
      auto_push_interval_mins: 5,
      auto_include_proxy: false,
      sync_realtime_enabled: true,
    };
    let qr = encode_cloud_sync_config_uri(&payload).expect("encode cfg");
    assert!(is_cloud_sync_config_uri(&qr.config_uri));
    assert!(qr.qr_svg.contains("<svg"));
    let decoded = decode_cloud_sync_config_uri(&qr.config_uri).expect("decode cfg");
    assert_eq!(decoded.provider, CloudSyncProvider::Cloudflare);
    assert_eq!(decoded.slot_id, "mac-mini");
    assert_eq!(decoded.auth_token, "slot-token-9988");
    assert_eq!(decoded.sync_passphrase, "my-e2ee-passphrase");

    let mut gist_payload = payload.clone();
    gist_payload.provider = CloudSyncProvider::GithubGist;
    gist_payload.url = String::new();
    gist_payload.auth_token = "ghp_test_token_123456".to_string();
    gist_payload.gist_id = String::new();
    assert!(encode_cloud_sync_config_uri(&gist_payload).is_err());

    gist_payload.gist_id = "0123456789abcdef".to_string();
    let gist_qr = encode_cloud_sync_config_uri(&gist_payload).expect("encode gist cfg");
    let gist_decoded = decode_cloud_sync_config_uri(&gist_qr.config_uri).expect("decode gist cfg");
    assert_eq!(gist_decoded.provider, CloudSyncProvider::GithubGist);
    assert_eq!(gist_decoded.gist_id, "0123456789abcdef");
  }

  #[test]
  fn github_gist_raw_url_whitelist_rejects_untrusted_hosts() {
    assert!(validate_github_gist_raw_url(
      "https://gist.githubusercontent.com/u/id/raw/maam-sync.maam"
    )
    .is_ok());
    assert!(validate_github_gist_raw_url(
      "https://raw.githubusercontent.com/u/id/raw/maam-sync.maam"
    )
    .is_ok());
    assert!(validate_github_gist_raw_url("http://gist.githubusercontent.com/a").is_err());
    assert!(validate_github_gist_raw_url("https://evil.example.com/raw").is_err());
  }
}
