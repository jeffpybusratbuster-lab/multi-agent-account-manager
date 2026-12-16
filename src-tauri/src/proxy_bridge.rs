use base64::Engine as _;
use std::borrow::Cow;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::RwLock;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HEADER_BYTES: usize = 32 * 1024;
const POOL_FAIL_THRESHOLD: u8 = 2;
const POOL_COOLDOWN: Duration = Duration::from_secs(60);

struct BridgeEntry {
  local_url: url::Url,
  shutdown: Option<tokio::sync::oneshot::Sender<()>>,
  last_used_ms: Arc<AtomicU64>,
  alive: Arc<AtomicBool>,
}

fn is_transient_accept_error(err: &std::io::Error) -> bool {
  matches!(
    err.kind(),
    std::io::ErrorKind::WouldBlock
      | std::io::ErrorKind::Interrupted
      | std::io::ErrorKind::ConnectionAborted
      | std::io::ErrorKind::ConnectionReset
      | std::io::ErrorKind::TimedOut
  ) || matches!(err.raw_os_error(), Some(24 | 23 | 55 | 105 | 12))
}

const MAX_WEBVIEW_BRIDGE_ENTRIES: usize = 48;
const MAX_MEDIA_BRIDGE_ENTRIES: usize = 32;

static BRIDGE_MAP: OnceLock<Mutex<HashMap<(String, bool), BridgeEntry>>> = OnceLock::new();

trait ProxyStream: AsyncRead + AsyncWrite + Unpin + Send {}

impl<Stream: AsyncRead + AsyncWrite + Unpin + Send> ProxyStream for Stream {}

pub fn hash_pool_node_index(account_uuid: &str, len: usize) -> usize {
  if len == 0 {
    return 0;
  }
  let mut hash: u64 = 14695981039346656037;
  for b in account_uuid.as_bytes() {
    hash ^= *b as u64;
    hash = hash.wrapping_mul(1099511628211);
  }
  (hash as usize) % len
}

#[derive(Debug, Clone)]
pub struct PoolRouteState {
  pub pool_id: String,
  pub proxies: Vec<url::Url>,
  pub pinned_index: usize,
  pub manual_pinned: bool,
  pub dynamic_rotating: bool,
  pub rr_cursor: usize,
  pub fail_counts: Vec<u8>,
  pub cooldown_until: Vec<Option<Instant>>,
}

impl PoolRouteState {
  fn new(
    account_uuid: &str,
    pool_id: &str,
    proxies: Vec<url::Url>,
    preferred_index: Option<usize>,
    dynamic_rotating: bool,
  ) -> Self {
    let manual_pinned = preferred_index.is_some_and(|i| i < proxies.len());
    let pinned_index = match preferred_index {
      Some(idx) if idx < proxies.len() => idx,
      _ => hash_pool_node_index(account_uuid, proxies.len()),
    };
    Self {
      pool_id: pool_id.to_string(),
      fail_counts: vec![0; proxies.len()],
      cooldown_until: vec![None; proxies.len()],
      proxies,
      pinned_index,
      manual_pinned,
      dynamic_rotating,
      rr_cursor: pinned_index,
    }
  }

  fn update_proxies(
    &mut self,
    account_uuid: Option<&str>,
    pool_id: &str,
    new_proxies: Vec<url::Url>,
    preferred_index: Option<Option<usize>>,
    dynamic_rotating: bool,
  ) {
    let pool_changed = self.pool_id != pool_id;
    self.pool_id = pool_id.to_string();
    self.dynamic_rotating = dynamic_rotating;
    let prev_pinned_url = self.proxies.get(self.pinned_index).map(|u| u.as_str().to_string());
    let (new_pinned, next_manual) = match preferred_index {
      Some(Some(idx)) if idx < new_proxies.len() => (idx, true),
      Some(Some(_)) => (hash_pool_node_index(account_uuid.unwrap_or_default(), new_proxies.len()), false),
      Some(None) => {
        if self.manual_pinned || pool_changed {
          (hash_pool_node_index(account_uuid.unwrap_or_default(), new_proxies.len()), false)
        } else {
          let kept = prev_pinned_url
            .and_then(|prev| new_proxies.iter().position(|u| u.as_str() == prev))
            .unwrap_or_else(|| {
              if new_proxies.is_empty() {
                0
              } else {
                self.pinned_index % new_proxies.len()
              }
            });
          (kept, false)
        }
      }
      None => {
        let kept = prev_pinned_url
          .and_then(|prev| new_proxies.iter().position(|u| u.as_str() == prev))
          .unwrap_or_else(|| {
            if new_proxies.is_empty() {
              0
            } else {
              self.pinned_index % new_proxies.len()
            }
          });
        (kept, self.manual_pinned)
      }
    };
    self.fail_counts = vec![0; new_proxies.len()];
    self.cooldown_until = vec![None; new_proxies.len()];
    self.proxies = new_proxies;
    self.pinned_index = new_pinned;
    self.manual_pinned = next_manual;
  }

  fn candidate_indices(&mut self) -> Vec<usize> {
    let now = Instant::now();
    for i in 0..self.proxies.len() {
      if let Some(until) = self.cooldown_until[i] {
        if now >= until {
          self.cooldown_until[i] = None;
          self.fail_counts[i] = 0;
        }
      }
    }
    let len = self.proxies.len();
    if len == 0 {
      return Vec::new();
    }
    if self.manual_pinned {
      let idx = self.pinned_index.min(len - 1);
      return vec![idx];
    }
    let start = if self.dynamic_rotating && len > 1 {
      let cur = self.rr_cursor % len;
      self.rr_cursor = self.rr_cursor.wrapping_add(1);
      cur
    } else {
      self.pinned_index.min(len - 1)
    };
    let mut out = Vec::with_capacity(len);
    for offset in 0..len {
      let idx = (start + offset) % len;
      if self.cooldown_until[idx].is_none() {
        out.push(idx);
      }
    }
    out
  }

  fn mark_success(&mut self, idx: usize) {
    if idx < self.proxies.len() {
      self.fail_counts[idx] = 0;
      self.cooldown_until[idx] = None;
      if !self.dynamic_rotating && !self.manual_pinned {
        self.pinned_index = idx;
      }
    }
  }

  fn mark_failure(&mut self, idx: usize) {
    if idx < self.proxies.len() {
      self.fail_counts[idx] = self.fail_counts[idx].saturating_add(1);
      if self.fail_counts[idx] >= POOL_FAIL_THRESHOLD {
        self.cooldown_until[idx] = Some(Instant::now() + POOL_COOLDOWN);
      }
    }
  }
}

type PoolListenerEntry = (url::Url, Arc<RwLock<PoolRouteState>>, Arc<AtomicBool>, Arc<AtomicBool>);
static POOL_ACCOUNT_MAP: OnceLock<Mutex<HashMap<String, PoolListenerEntry>>> = OnceLock::new();

pub fn is_dynamic_rotating_proxy(proxy_url: &url::Url) -> bool {
  if crate::platform::proxy_url_has_rand_template(proxy_url.as_str()) {
    return true;
  }
  let Some(map) = POOL_ACCOUNT_MAP.get() else {
    return false;
  };
  let Ok(guard) = map.lock() else {
    return false;
  };
  guard.values().any(|(local_url, _, dyn_flag, alive)| {
    alive.load(Ordering::Acquire)
      && local_url.as_str() == proxy_url.as_str()
      && dyn_flag.load(Ordering::Relaxed)
  })
}

pub fn resolve_pool_http_proxy(
  account_uuid: &str,
  pool_id: &str,
  proxies: Vec<url::Url>,
  preferred_index: Option<usize>,
  dynamic_rotating: bool,
) -> Result<url::Url, String> {
  if proxies.is_empty() {
    return Err("No nodes available in the proxy pool; direct connection blocked".to_string());
  }
  let map = POOL_ACCOUNT_MAP.get_or_init(|| Mutex::new(HashMap::new()));
  let mut guard = map.lock().map_err(|_| "Proxy pool routing lock error".to_string())?;
  if let Some((local_url, state_arc, dyn_flag, alive)) = guard.get(account_uuid) {
    if alive.load(Ordering::Acquire) {
      dyn_flag.store(dynamic_rotating, Ordering::Relaxed);
      let url_clone = local_url.clone();
      let pid = pool_id.to_string();
      let uuid_owned = account_uuid.to_string();
      match state_arc.try_write() {
        Ok(mut w) => w.update_proxies(
          Some(&uuid_owned),
          &pid,
          proxies,
          Some(preferred_index),
          dynamic_rotating,
        ),
        Err(_) => {
          let state_clone = Arc::clone(state_arc);
          tauri::async_runtime::spawn(async move {
            let mut w = state_clone.write().await;
            w.update_proxies(
              Some(&uuid_owned),
              &pid,
              proxies,
              Some(preferred_index),
              dynamic_rotating,
            );
          });
        }
      }
      return Ok(url_clone);
    }
    guard.remove(account_uuid);
  }

  let std_listener = std::net::TcpListener::bind("127.0.0.1:0")
    .map_err(|e| format!("Failed to start the proxy pool local router: {e}"))?;
  std_listener
    .set_nonblocking(true)
    .map_err(|e| format!("Failed to configure the proxy pool listener: {e}"))?;
  let local_addr = std_listener
    .local_addr()
    .map_err(|e| format!("Failed to get the proxy pool port: {e}"))?;
  let local_url = url::Url::parse(&format!("http://127.0.0.1:{}", local_addr.port()))
    .map_err(|e| format!("Failed to generate the proxy pool address: {e}"))?;

  let dyn_flag = Arc::new(AtomicBool::new(dynamic_rotating));
  let alive = Arc::new(AtomicBool::new(true));
  let alive_for_task = Arc::clone(&alive);
  let state_arc = Arc::new(RwLock::new(PoolRouteState::new(
    account_uuid,
    pool_id,
    proxies,
    preferred_index,
    dynamic_rotating,
  )));
  let state_for_task = Arc::clone(&state_arc);
  tauri::async_runtime::spawn(async move {
    let Ok(listener) = TcpListener::from_std(std_listener) else {
      alive_for_task.store(false, Ordering::Release);
      return;
    };
    let mut consecutive_errs: u32 = 0;
    loop {
      match listener.accept().await {
        Ok((stream, _)) => {
          consecutive_errs = 0;
          let st = Arc::clone(&state_for_task);
          tauri::async_runtime::spawn(async move {
            let _ = handle_pool_client(stream, st).await;
          });
        }
        Err(err) if is_transient_accept_error(&err) && consecutive_errs < 32 => {
          consecutive_errs += 1;
          tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Err(_) => break,
      }
    }
    alive_for_task.store(false, Ordering::Release);
  });

  guard.insert(
    account_uuid.to_string(),
    (local_url.clone(), state_arc, dyn_flag, alive),
  );
  Ok(local_url)
}

pub fn update_account_pool_route_if_present(
  account_uuid: &str,
  pool_id: &str,
  proxies: Vec<url::Url>,
  preferred_index: Option<usize>,
  dynamic_rotating: bool,
) {
  let Some(map) = POOL_ACCOUNT_MAP.get() else {
    return;
  };
  let (state_arc, dyn_flag) = {
    let Ok(guard) = map.lock() else {
      return;
    };
    let Some((_, state_arc, dyn_flag, _)) = guard.get(account_uuid) else {
      return;
    };
    (Arc::clone(state_arc), Arc::clone(dyn_flag))
  };
  dyn_flag.store(dynamic_rotating, Ordering::Relaxed);
  let pid = pool_id.to_string();
  let uuid_owned = account_uuid.to_string();
  match state_arc.try_write() {
    Ok(mut w) => w.update_proxies(
      Some(&uuid_owned),
      &pid,
      proxies,
      Some(preferred_index),
      dynamic_rotating,
    ),
    Err(_) => {
      let state_clone = Arc::clone(&state_arc);
      tauri::async_runtime::spawn(async move {
        let mut w = state_clone.write().await;
        w.update_proxies(
          Some(&uuid_owned),
          &pid,
          proxies,
          Some(preferred_index),
          dynamic_rotating,
        );
      });
    }
  };
}

pub async fn connect_proxied_tcp(
  proxy_url: Option<&url::Url>,
  target_host: &str,
  target_port: u16,
) -> Result<TcpStream, String> {
  let clean_host = target_host.trim_matches(['[', ']']);
  let Some(upstream) = proxy_url else {
    let addr = format!("{clean_host}:{target_port}");
    let stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(&addr))
      .await
      .map_err(|_| "Direct connection to the target host timed out".to_string())?
      .map_err(|e| format!("Direct connection to the target host failed: {e}"))?;
    let _ = stream.set_nodelay(true);
    return Ok(stream);
  };

  let effective = resolve_local_http_proxy(upstream)?;
  let mut stream = connect_upstream_tcp(&effective).await?;
  let connect_req = format!(
    "CONNECT {clean_host}:{target_port} HTTP/1.1\r\nHost: {clean_host}:{target_port}\r\n\r\n"
  );
  stream
    .write_all(connect_req.as_bytes())
    .await
    .map_err(|e| format!("Failed to send proxy CONNECT: {e}"))?;
  let (resp_buf, resp_end) = read_http_head(&mut stream).await?;
  let status_line = std::str::from_utf8(&resp_buf[..resp_end])
    .unwrap_or_default()
    .lines()
    .next()
    .unwrap_or_default();
  let code = status_line
    .split_whitespace()
    .nth(1)
    .and_then(|s| s.parse::<u16>().ok())
    .unwrap_or(0);
  if !(200..300).contains(&code) {
    return Err(format!("Proxy rejected the WebSocket CONNECT: {status_line}"));
  }
  Ok(stream)
}

pub fn sync_pool_routes(pool_id: &str, proxies: &[url::Url], dynamic_rotating: bool) {
  let Some(map) = POOL_ACCOUNT_MAP.get() else {
    return;
  };
  let Ok(guard) = map.lock() else {
    return;
  };
  for (_, (_, state_arc, dyn_flag, _)) in guard.iter() {
    let pid = pool_id.to_string();
    let list = proxies.to_vec();
    match state_arc.try_write() {
      Ok(mut w) => {
        if w.pool_id == pid {
          dyn_flag.store(dynamic_rotating, Ordering::Relaxed);
          w.update_proxies(None, &pid, list, None, dynamic_rotating);
        }
      }
      Err(_) => {
        let state_clone = Arc::clone(state_arc);
        let dyn_clone = Arc::clone(dyn_flag);
        tauri::async_runtime::spawn(async move {
          let mut w = state_clone.write().await;
          if w.pool_id == pid {
            dyn_clone.store(dynamic_rotating, Ordering::Relaxed);
            w.update_proxies(None, &pid, list, None, dynamic_rotating);
          }
        });
      }
    }
  }
}

fn needs_local_bridge(proxy: &url::Url) -> bool {
  match proxy.scheme() {
    "http" => !proxy.username().is_empty() || proxy.password().is_some(),
    "https" | "socks5" | "socks5h" => true,
    _ => false,
  }
}

pub fn resolve_local_http_proxy(upstream: &url::Url) -> Result<url::Url, String> {
  if !needs_local_bridge(upstream) {
    return Ok(upstream.clone());
  }
  resolve_http_proxy_bridge(upstream, false)
}

pub(crate) fn resolve_media_http_proxy(upstream: &url::Url) -> Result<url::Url, String> {
  if !matches!(upstream.scheme(), "http" | "https" | "socks5" | "socks5h") {
    return Err("Unsupported media download proxy protocol".to_string());
  }
  resolve_http_proxy_bridge(upstream, true)
}

fn resolve_http_proxy_bridge(upstream: &url::Url, public_only: bool) -> Result<url::Url, String> {
  let key = (upstream.as_str().to_string(), public_only);
  let now = crate::storage::now_ms();
  let map = BRIDGE_MAP.get_or_init(|| Mutex::new(HashMap::new()));
  let mut guard = map.lock().map_err(|_| "Proxy bridge cache lock error".to_string())?;
  if let Some(existing) = guard.get_mut(&key) {
    if existing.alive.load(Ordering::Acquire) {
      existing.last_used_ms.store(now, Ordering::Relaxed);
      return Ok(existing.local_url.clone());
    }
    guard.remove(&key);
  }

  let std_listener = std::net::TcpListener::bind("127.0.0.1:0")
    .map_err(|e| format!("Failed to start the local proxy forwarder: {e}"))?;
  std_listener
    .set_nonblocking(true)
    .map_err(|e| format!("Failed to configure the local proxy listener: {e}"))?;
  let local_addr = std_listener
    .local_addr()
    .map_err(|e| format!("Failed to get the local proxy port: {e}"))?;
  let local_url = url::Url::parse(&format!("http://127.0.0.1:{}", local_addr.port()))
    .map_err(|e| format!("Failed to generate the local proxy address: {e}"))?;

  let max_entries = if public_only {
    MAX_MEDIA_BRIDGE_ENTRIES
  } else {
    MAX_WEBVIEW_BRIDGE_ENTRIES
  };
  while guard.keys().filter(|(_, p)| *p == public_only).count() >= max_entries {
    let Some(oldest_key) = guard
      .iter()
      .filter(|((_, p), _)| *p == public_only)
      .min_by_key(|(_, entry)| entry.last_used_ms.load(Ordering::Relaxed))
      .map(|(k, _)| k.clone())
    else {
      break;
    };
    if let Some(mut evicted) = guard.remove(&oldest_key) {
      if let Some(tx) = evicted.shutdown.take() {
        let _ = tx.send(());
      }
    }
  }

  let (shutdown_tx, mut shutdown_rx) = tokio::sync::oneshot::channel::<()>();
  let upstream_owned = upstream.clone();
  let last_used_ms = Arc::new(AtomicU64::new(now));
  let last_used_for_task = Arc::clone(&last_used_ms);
  let alive = Arc::new(AtomicBool::new(true));
  let alive_for_task = Arc::clone(&alive);
  tauri::async_runtime::spawn(async move {
    let Ok(listener) = TcpListener::from_std(std_listener) else {
      alive_for_task.store(false, Ordering::Release);
      return;
    };
    let mut consecutive_errs: u32 = 0;
    loop {
      tokio::select! {
        _ = &mut shutdown_rx => break,
        res = listener.accept() => {
          match res {
            Ok((stream, _)) => {
              consecutive_errs = 0;
              last_used_for_task.store(crate::storage::now_ms(), Ordering::Relaxed);
              let upstream_clone = upstream_owned.clone();
              tauri::async_runtime::spawn(async move {
                let _ = handle_client(stream, upstream_clone, public_only).await;
              });
            }
            Err(err) if is_transient_accept_error(&err) && consecutive_errs < 32 => {
              consecutive_errs += 1;
              tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(_) => break,
          }
        }
      }
    }
    alive_for_task.store(false, Ordering::Release);
  });

  guard.insert(
    key,
    BridgeEntry {
      local_url: local_url.clone(),
      shutdown: Some(shutdown_tx),
      last_used_ms,
      alive,
    },
  );
  Ok(local_url)
}

fn decode_url_component(raw: &str) -> String {
  let bytes = raw.as_bytes();
  let mut out = Vec::with_capacity(bytes.len());
  let mut i = 0;
  while i < bytes.len() {
    if bytes[i] == b'%' && i + 2 < bytes.len() {
      if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
        if let Ok(val) = u8::from_str_radix(hex, 16) {
          out.push(val);
          i += 3;
          continue;
        }
      }
    }
    out.push(bytes[i]);
    i += 1;
  }
  String::from_utf8_lossy(&out).into_owned()
}

fn build_basic_auth_header(upstream: &url::Url) -> Option<String> {
  if upstream.username().is_empty() && upstream.password().is_none() {
    return None;
  }
  let user = decode_url_component(upstream.username());
  let pass = upstream.password().map(decode_url_component).unwrap_or_default();
  let token = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"));
  Some(format!("Basic {token}"))
}

async fn read_http_head<S: AsyncRead + Unpin>(stream: &mut S) -> Result<(Vec<u8>, usize), String> {
  let mut buf = Vec::with_capacity(2048);
  let mut chunk = [0u8; 2048];
  loop {
    let n = stream
      .read(&mut chunk)
      .await
      .map_err(|e| format!("Failed to read the proxy request: {e}"))?;
    if n == 0 {
      return Err("Client disconnected early".to_string());
    }
    buf.extend_from_slice(&chunk[..n]);
    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
      return Ok((buf, pos + 4));
    }
    if buf.len() > MAX_HEADER_BYTES {
      return Err("HTTP proxy request headers too large".to_string());
    }
  }
}

fn split_host_port(authority: &str, default_port: u16) -> Result<(String, u16), String> {
  let trimmed = authority.trim();
  if let Some(rest) = trimmed.strip_prefix('[') {
    let (host, after) = rest.split_once(']').ok_or_else(|| "Invalid IPv6 target format".to_string())?;
    let port = if let Some(p) = after.strip_prefix(':') {
      p.parse::<u16>().map_err(|_| "Invalid target port".to_string())?
    } else if after.is_empty() {
      default_port
    } else {
      return Err("Invalid IPv6 target format".to_string());
    };
    return Ok((host.to_string(), port));
  }
  if let Some((host, port_str)) = trimmed.rsplit_once(':') {
    let port = port_str.parse::<u16>().map_err(|_| "Invalid target port".to_string())?;
    return Ok((host.to_string(), port));
  }
  Ok((trimmed.to_string(), default_port))
}

async fn connect_upstream_tcp(upstream: &url::Url) -> Result<TcpStream, String> {
  let host = upstream.host_str().ok_or_else(|| "Proxy is missing a host".to_string())?;
  let port = upstream.port_or_known_default().ok_or_else(|| "Proxy is missing a port".to_string())?;
  let address = (host.trim_matches(['[', ']']), port);
  let stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(address))
    .await
    .map_err(|_| "Connection to the proxy server timed out".to_string())?
    .map_err(|e| format!("Failed to connect to the proxy server: {e}"))?;
  let _ = stream.set_nodelay(true);
  Ok(stream)
}

async fn connect_upstream(upstream: &url::Url) -> Result<Box<dyn ProxyStream>, String> {
  let stream = connect_upstream_tcp(upstream).await?;
  if upstream.scheme() != "https" {
    return Ok(Box::new(stream));
  }
  let host = upstream.host_str().ok_or_else(|| "Proxy is missing a host".to_string())?.trim_matches(['[', ']']);
  #[cfg(not(mobile))]
  let handshake = async {
    let tls = native_tls::TlsConnector::new().map_err(|err| err.to_string())?;
    tokio_native_tls::TlsConnector::from(tls).connect(host, stream).await.map_err(|err| err.to_string())
  };
  #[cfg(mobile)]
  let handshake = async {
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    let config = CONFIG.get_or_init(|| {
      let mut roots = rustls::RootCertStore::empty();
      roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
      Arc::new(rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
      ))
      .with_safe_default_protocol_versions()
      .expect("valid TLS versions")
      .with_root_certificates(roots)
      .with_no_client_auth())
    });
    let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
      .map_err(|err| err.to_string())?;
    tokio_rustls::TlsConnector::from(Arc::clone(config))
      .connect(server_name, stream).await.map_err(|err| err.to_string())
  };
  let stream = tokio::time::timeout(CONNECT_TIMEOUT, handshake)
    .await
    .map_err(|_| "HTTPS proxy handshake timed out".to_string())??;
  Ok(Box::new(stream))
}

async fn socks5_handshake_connect<S: AsyncRead + AsyncWrite + Unpin>(
  stream: &mut S,
  upstream: &url::Url,
  target_host: &str,
  target_port: u16,
) -> Result<(), String> {
  let has_auth = !upstream.username().is_empty() || upstream.password().is_some();
  if has_auth {
    stream
      .write_all(&[0x05, 0x02, 0x00, 0x02])
      .await
      .map_err(|e| format!("Failed to send the SOCKS5 handshake: {e}"))?;
  } else {
    stream
      .write_all(&[0x05, 0x01, 0x00])
      .await
      .map_err(|e| format!("Failed to send the SOCKS5 handshake: {e}"))?;
  }

  let mut method_resp = [0u8; 2];
  stream
    .read_exact(&mut method_resp)
    .await
    .map_err(|e| format!("Failed to read the SOCKS5 handshake response: {e}"))?;
  if method_resp[0] != 0x05 {
    return Err("SOCKS5 protocol version mismatch".to_string());
  }

  match method_resp[1] {
    0x00 => {}
    0x02 => {
      if !has_auth {
        return Err("The SOCKS5 proxy requires authentication. Provide a username and password.".to_string());
      }
      let user = decode_url_component(upstream.username());
      let pass = upstream.password().map(decode_url_component).unwrap_or_default();
      let ubytes = user.as_bytes();
      let pbytes = pass.as_bytes();
      if ubytes.len() > 255 || pbytes.len() > 255 {
        return Err("SOCKS5 username or password is too long".to_string());
      }
      let mut auth_req = Vec::with_capacity(3 + ubytes.len() + pbytes.len());
      auth_req.push(0x01);
      auth_req.push(ubytes.len() as u8);
      auth_req.extend_from_slice(ubytes);
      auth_req.push(pbytes.len() as u8);
      auth_req.extend_from_slice(pbytes);
      stream
        .write_all(&auth_req)
        .await
        .map_err(|e| format!("Failed to send SOCKS5 authentication: {e}"))?;
      let mut auth_resp = [0u8; 2];
      stream
        .read_exact(&mut auth_resp)
        .await
        .map_err(|e| format!("Failed to read the SOCKS5 authentication response: {e}"))?;
      if auth_resp[1] != 0x00 {
        return Err("Incorrect SOCKS5 username or password".to_string());
      }
    }
    0xFF => return Err("The SOCKS5 server rejected all authentication methods".to_string()),
    other => return Err(format!("Unsupported SOCKS5 authentication method: {other}")),
  }

  let mut req = Vec::with_capacity(32 + target_host.len());
  req.extend_from_slice(&[0x05, 0x01, 0x00]);
  let clean_host = target_host.trim_matches(['[', ']']);
  if let Ok(ip) = clean_host.parse::<IpAddr>() {
    match ip {
      IpAddr::V4(v4) => {
        req.push(0x01);
        req.extend_from_slice(&v4.octets());
      }
      IpAddr::V6(v6) => {
        req.push(0x04);
        req.extend_from_slice(&v6.octets());
      }
    }
  } else {
    let hbytes = clean_host.as_bytes();
    if hbytes.is_empty() || hbytes.len() > 255 {
      return Err("Invalid target domain length".to_string());
    }
    req.push(0x03);
    req.push(hbytes.len() as u8);
    req.extend_from_slice(hbytes);
  }
  req.extend_from_slice(&target_port.to_be_bytes());

  stream
    .write_all(&req)
    .await
    .map_err(|e| format!("Failed to send SOCKS5 CONNECT: {e}"))?;

  let mut reply_head = [0u8; 4];
  stream
    .read_exact(&mut reply_head)
    .await
    .map_err(|e| format!("Failed to read the SOCKS5 CONNECT response: {e}"))?;
  if reply_head[0] != 0x05 || reply_head[1] != 0x00 {
    return Err(format!("SOCKS5 CONNECT failed, status code: {}", reply_head[1]));
  }
  match reply_head[3] {
    0x01 => {
      let mut skip = [0u8; 6];
      stream.read_exact(&mut skip).await.map_err(|e| e.to_string())?;
    }
    0x03 => {
      let mut len_buf = [0u8; 1];
      stream.read_exact(&mut len_buf).await.map_err(|e| e.to_string())?;
      let mut skip = vec![0u8; len_buf[0] as usize + 2];
      stream.read_exact(&mut skip).await.map_err(|e| e.to_string())?;
    }
    0x04 => {
      let mut skip = [0u8; 18];
      stream.read_exact(&mut skip).await.map_err(|e| e.to_string())?;
    }
    _ => return Err("SOCKS5 returned an unknown address type".to_string()),
  }
  Ok(())
}

fn expand_per_connection_rand_placeholder(upstream: &url::Url) -> Cow<'_, url::Url> {
  if !crate::platform::proxy_url_has_rand_template(upstream.as_str()) {
    return Cow::Borrowed(upstream);
  }
  let rand_hex: String = uuid::Uuid::new_v4().simple().to_string().chars().take(8).collect();
  let expanded = upstream
    .as_str()
    .replace("%7B", "{")
    .replace("%7b", "{")
    .replace("%7D", "}")
    .replace("%7d", "}")
    .replace("{rand}", &rand_hex)
    .replace("{RAND}", &rand_hex);
  match url::Url::parse(&expanded) {
    Ok(parsed) => Cow::Owned(parsed),
    Err(_) => Cow::Borrowed(upstream),
  }
}

async fn connect_upstream_for_request(
  upstream: &url::Url,
  head_str: &str,
  method: &str,
  target: &str,
  version: &str,
) -> Result<(Box<dyn ProxyStream>, bool, Vec<u8>), String> {
  let effective_upstream = expand_per_connection_rand_placeholder(upstream);
  let upstream = effective_upstream.as_ref();
  if method.eq_ignore_ascii_case("CONNECT") {
    let (target_host, target_port) = split_host_port(target, 443)?;
    let mut remote = connect_upstream(upstream).await?;
    if matches!(upstream.scheme(), "http" | "https") {
      let authority = match target_host.parse::<std::net::Ipv6Addr>() {
        Ok(ip) => format!("[{ip}]:{target_port}"),
        Err(_) => format!("{target_host}:{target_port}"),
      };
      let mut req = format!("CONNECT {authority} HTTP/1.1\r\nHost: {authority}\r\n");
      if let Some(auth) = build_basic_auth_header(upstream) {
        req.push_str(&format!("Proxy-Authorization: {auth}\r\n"));
      }
      req.push_str("\r\n");
      remote
        .write_all(req.as_bytes())
        .await
        .map_err(|e| format!("Failed to send the upstream CONNECT: {e}"))?;
      let (resp_buf, resp_end) = read_http_head(&mut remote).await?;
      let status_line = std::str::from_utf8(&resp_buf[..resp_end])
        .unwrap_or_default()
        .lines()
        .next()
        .unwrap_or_default();
      let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
      if !(200..300).contains(&code) {
        return Err(format!("Upstream HTTP proxy rejected CONNECT: {status_line}"));
      }
      return Ok((remote, true, resp_buf[resp_end..].to_vec()));
    } else {
      socks5_handshake_connect(&mut remote, upstream, &target_host, target_port).await?;
      return Ok((remote, true, Vec::new()));
    }
  }

  let parsed_target = url::Url::parse(target).map_err(|_| "Unsupported plaintext proxy request target".to_string())?;
  let target_host = parsed_target
    .host_str()
    .ok_or_else(|| "Plaintext request is missing a target host".to_string())?
    .to_string();
  let target_port = parsed_target.port_or_known_default().unwrap_or(80);
  let mut remote = connect_upstream(upstream).await?;
  let mut lines = head_str.split("\r\n");
  let _ = lines.next();

  if matches!(upstream.scheme(), "http" | "https") {
    let mut rebuilt = format!("{method} {target} {version}\r\n");
    for line in lines {
      if line.is_empty() {
        break;
      }
      if line.to_ascii_lowercase().starts_with("proxy-authorization:") {
        continue;
      }
      rebuilt.push_str(line);
      rebuilt.push_str("\r\n");
    }
    if let Some(auth) = build_basic_auth_header(upstream) {
      rebuilt.push_str(&format!("Proxy-Authorization: {auth}\r\n"));
    }
    rebuilt.push_str("\r\n");
    remote.write_all(rebuilt.as_bytes()).await.map_err(|e| e.to_string())?;
  } else {
    socks5_handshake_connect(&mut remote, upstream, &target_host, target_port).await?;
    let path_and_query = match parsed_target.query() {
      Some(q) => format!("{}?{q}", parsed_target.path()),
      None => parsed_target.path().to_string(),
    };
    let mut rebuilt = format!("{method} {path_and_query} {version}\r\n");
    for line in lines {
      if line.is_empty() {
        break;
      }
      if line.to_ascii_lowercase().starts_with("proxy-connection:") {
        continue;
      }
      rebuilt.push_str(line);
      rebuilt.push_str("\r\n");
    }
    rebuilt.push_str("\r\n");
    remote.write_all(rebuilt.as_bytes()).await.map_err(|e| e.to_string())?;
  }

  Ok((remote, false, Vec::new()))
}

async fn finish_tunnel(
  mut client: TcpStream,
  mut remote: Box<dyn ProxyStream>,
  send_200: bool,
  extra_downstream: Vec<u8>,
  extra_upstream: &[u8],
) -> Result<(), String> {
  if send_200 {
    client
      .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
      .await
      .map_err(|e| format!("Failed to respond to the local CONNECT: {e}"))?;
  }
  if !extra_upstream.is_empty() {
    remote.write_all(extra_upstream).await.map_err(|e| e.to_string())?;
  }
  if !extra_downstream.is_empty() {
    client.write_all(&extra_downstream).await.map_err(|e| e.to_string())?;
  }
  let _ = tokio::io::copy_bidirectional(&mut client, &mut remote).await;
  Ok(())
}

async fn handle_client(mut client: TcpStream, upstream: url::Url, public_only: bool) -> Result<(), String> {
  let _ = client.set_nodelay(true);
  let (buf, head_end) = tokio::time::timeout(CONNECT_TIMEOUT, read_http_head(&mut client))
    .await
    .map_err(|_| "Timed out reading the proxy request".to_string())??;
  let head_str = std::str::from_utf8(&buf[..head_end]).map_err(|_| "HTTP request headers are not UTF-8".to_string())?;
  let request_line = head_str.split("\r\n").next().ok_or_else(|| "Missing HTTP request line".to_string())?;
  let mut parts = request_line.split_whitespace();
  let method = parts.next().ok_or_else(|| "Missing HTTP method".to_string())?;
  let target = parts.next().ok_or_else(|| "Missing request target".to_string())?;
  let version = parts.next().unwrap_or("HTTP/1.1");
  let extra_bytes = &buf[head_end..];

  if public_only {
    return handle_public_media_request(client, &upstream, head_str, method, target, extra_bytes).await;
  }

  match connect_upstream_for_request(&upstream, head_str, method, target, version).await {
    Ok((remote, send_200, extra_downstream)) => {
      finish_tunnel(client, remote, send_200, extra_downstream, extra_bytes).await
    }
    Err(err) => {
      if method.eq_ignore_ascii_case("CONNECT") {
        let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n").await;
      }
      Err(err)
    }
  }
}

async fn handle_public_media_request(
  mut client: TcpStream,
  upstream: &url::Url,
  head: &str,
  method: &str,
  target: &str,
  buffered: &[u8],
) -> Result<(), String> {
  let plain_url = match method {
    "CONNECT" => None,
    "GET" if buffered.is_empty() => Some(
      url::Url::parse(target)
        .ok()
        .filter(|url| url.scheme() == "http" && url.username().is_empty() && url.password().is_none())
        .ok_or_else(|| "Invalid media proxy request".to_string())?,
    ),
    _ => return Err("Unsupported media proxy request".to_string()),
  };
  let (host, port) = if let Some(url) = &plain_url {
    let host = url.host_str().ok_or_else(|| "Media URL is missing a host".to_string())?;
    (host.trim_matches(['[', ']']).to_string(), url.port().unwrap_or(80))
  } else {
    split_host_port(target, 443)?
  };
  let addresses_res = tokio::time::timeout(
    CONNECT_TIMEOUT,
    crate::protocol_client::resolve_public_media_addrs(&host, port, Some(upstream)),
  )
  .await;
  let Ok(Ok(addresses)) = addresses_res else {
    let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n").await;
    return Err("Media proxy could not resolve the public address".to_string());
  };

  let mut tunnel_conn: Option<(Box<dyn ProxyStream>, Vec<u8>)> = None;
  let mut target_ip_authority: Option<String> = None;
  let mut direct_http_auth_header: Option<String> = None;
  if let Ok(Some(found)) = tokio::time::timeout(CONNECT_TIMEOUT, async {
    for address in &addresses {
      if let Ok((remote, _, pending)) =
        connect_upstream_for_request(upstream, "", "CONNECT", &address.to_string(), "HTTP/1.1").await
      {
        return Some((remote, pending, address.to_string()));
      }
    }
    None
  })
  .await
  {
    tunnel_conn = Some((found.0, found.1));
    target_ip_authority = Some(found.2);
  } else if plain_url.is_some() && matches!(upstream.scheme(), "http" | "https") {
    if let Some(first_addr) = addresses.first() {
      let effective_upstream = expand_per_connection_rand_placeholder(upstream);
      if let Ok(Ok(remote)) = tokio::time::timeout(
        CONNECT_TIMEOUT,
        connect_upstream(effective_upstream.as_ref()),
      )
      .await
      {
        tunnel_conn = Some((remote, Vec::new()));
        target_ip_authority = Some(first_addr.to_string());
        direct_http_auth_header = Some(
          build_basic_auth_header(effective_upstream.as_ref()).unwrap_or_default(),
        );
      }
    }
  }

  let Some((mut remote, pending)) = tunnel_conn else {
    let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n").await;
    return Err("Media proxy could not connect to the public address".to_string());
  };
  if let Some(url) = plain_url {
    let via_http_proxy = direct_http_auth_header.is_some() && target_ip_authority.is_some();
    let mut path_and_query = url.path().to_string();
    if let Some(query) = url.query() {
      path_and_query.push('?');
      path_and_query.push_str(query);
    }
    let req_target = if via_http_proxy {
      format!("http://{}{}", target_ip_authority.as_deref().unwrap_or_default(), path_and_query)
    } else {
      path_and_query
    };
    let mut request = format!("GET {req_target} HTTP/1.1\r\n");
    if let Some(ref auth) = direct_http_auth_header {
      if !auth.is_empty() {
        request.push_str(&format!("Proxy-Authorization: {auth}\r\n"));
      }
    }
    let mut has_host_header = false;
    for line in head.split("\r\n").skip(1).take_while(|line| !line.is_empty()) {
      let Some((name, _)) = line.split_once(':') else { continue };
      let lower = name.to_ascii_lowercase();
      if matches!(
        lower.as_str(),
        "connection" | "proxy-connection" | "proxy-authorization" | "cookie"
          | "content-length" | "transfer-encoding" | "upgrade"
      ) {
        continue;
      }
      if lower == "host" {
        has_host_header = true;
      }
      request.push_str(line);
      request.push_str("\r\n");
    }
    if !has_host_header {
      let host_hdr = match host.parse::<std::net::Ipv6Addr>() {
        Ok(v6) if port == 80 => format!("[{v6}]"),
        Ok(v6) => format!("[{v6}]:{port}"),
        Err(_) if port == 80 => host.clone(),
        Err(_) => format!("{host}:{port}"),
      };
      request.push_str(&format!("Host: {host_hdr}\r\n"));
    }
    request.push_str("Connection: close\r\n\r\n");
    remote.write_all(request.as_bytes()).await.map_err(|err| err.to_string())?;
    client.write_all(&pending).await.map_err(|err| err.to_string())?;
    tokio::time::timeout(Duration::from_secs(30), tokio::io::copy(&mut remote, &mut client))
      .await
      .map_err(|_| "Timed out reading the media response".to_string())?
      .map_err(|err| err.to_string())?;
    Ok(())
  } else {
    finish_tunnel(client, remote, true, pending, buffered).await
  }
}

async fn handle_pool_client(mut client: TcpStream, state: Arc<RwLock<PoolRouteState>>) -> Result<(), String> {
  let _ = client.set_nodelay(true);
  let (buf, head_end) = tokio::time::timeout(CONNECT_TIMEOUT, read_http_head(&mut client))
    .await
    .map_err(|_| "Timed out reading the proxy request headers".to_string())??;
  let head_str = std::str::from_utf8(&buf[..head_end]).map_err(|_| "HTTP request headers are not UTF-8".to_string())?;
  let request_line = head_str.split("\r\n").next().ok_or_else(|| "Missing HTTP request line".to_string())?;
  let mut parts = request_line.split_whitespace();
  let method = parts.next().ok_or_else(|| "Missing HTTP method".to_string())?;
  let target = parts.next().ok_or_else(|| "Missing request target".to_string())?;
  let version = parts.next().unwrap_or("HTTP/1.1");
  let extra_bytes = &buf[head_end..];

  let (candidates, proxies_snapshot) = {
    let mut guard = state.write().await;
    (guard.candidate_indices(), guard.proxies.clone())
  };

  if candidates.is_empty() {
    let _ = client
      .write_all(b"HTTP/1.1 502 Bad Gateway\r\nX-Proxy-Pool-Error: all-upstreams-unavailable\r\n\r\n")
      .await;
    return Err("All nodes in the proxy pool are unavailable; direct connection blocked".to_string());
  }

  for idx in candidates {
    let Some(upstream) = proxies_snapshot.get(idx) else {
      continue;
    };
    match connect_upstream_for_request(upstream, head_str, method, target, version).await {
      Ok((remote, send_200, extra_downstream)) => {
        {
          let mut guard = state.write().await;
          guard.mark_success(idx);
        }
        return finish_tunnel(client, remote, send_200, extra_downstream, extra_bytes).await;
      }
      Err(_) => {
        let mut guard = state.write().await;
        guard.mark_failure(idx);
      }
    }
  }

  let _ = client
    .write_all(b"HTTP/1.1 502 Bad Gateway\r\nX-Proxy-Pool-Error: failover-exhausted\r\n\r\n")
    .await;
  Err("All proxy pool node connections failed; direct connection blocked".to_string())
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::net::SocketAddr;

  async fn spawn_mock_socks5(require_auth: Option<(&'static str, &'static str)>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
      let (mut sock, _) = listener.accept().await.unwrap();
      let mut head = [0u8; 2];
      sock.read_exact(&mut head).await.unwrap();
      let mut methods = vec![0u8; head[1] as usize];
      sock.read_exact(&mut methods).await.unwrap();
      if let Some((expected_user, expected_pass)) = require_auth {
        assert!(methods.contains(&0x02));
        sock.write_all(&[0x05, 0x02]).await.unwrap();
        let mut ver_ulen = [0u8; 2];
        sock.read_exact(&mut ver_ulen).await.unwrap();
        let mut u = vec![0u8; ver_ulen[1] as usize];
        sock.read_exact(&mut u).await.unwrap();
        let mut plen = [0u8; 1];
        sock.read_exact(&mut plen).await.unwrap();
        let mut p = vec![0u8; plen[0] as usize];
        sock.read_exact(&mut p).await.unwrap();
        let ok = u == expected_user.as_bytes() && p == expected_pass.as_bytes();
        sock.write_all(&[0x01, if ok { 0x00 } else { 0x01 }]).await.unwrap();
        if !ok {
          return;
        }
      } else {
        sock.write_all(&[0x05, 0x00]).await.unwrap();
      }
      let mut req_head = [0u8; 4];
      sock.read_exact(&mut req_head).await.unwrap();
      match req_head[3] {
        0x01 => {
          let mut skip = [0u8; 6];
          sock.read_exact(&mut skip).await.unwrap();
        }
        0x03 => {
          let mut len = [0u8; 1];
          sock.read_exact(&mut len).await.unwrap();
          let mut skip = vec![0u8; len[0] as usize + 2];
          sock.read_exact(&mut skip).await.unwrap();
        }
        _ => panic!("unexpected atyp"),
      }
      sock.write_all(&[0x05, 0x00, 0x00, 0x01, 127, 0, 0, 1, 0, 0]).await.unwrap();
      let mut payload = [0u8; 4];
      sock.read_exact(&mut payload).await.unwrap();
      assert_eq!(&payload, b"PING");
      sock.write_all(b"PONG").await.unwrap();
    });
    addr
  }

  #[tokio::test]
  async fn socks5_bridge_supports_no_auth_and_user_pass_auth() {
    for (auth, url_prefix) in [
      (None, "socks5://".to_string()),
      (Some(("alice", "s3cr@t")), "socks5://alice:s3cr%40t@".to_string()),
    ] {
      let mock_addr = spawn_mock_socks5(auth).await;
      let upstream = url::Url::parse(&format!("{url_prefix}{mock_addr}")).unwrap();
      let local_proxy = resolve_local_http_proxy(&upstream).unwrap();
      assert_eq!(local_proxy.scheme(), "http");

      let mut stream = TcpStream::connect(format!(
        "127.0.0.1:{}",
        local_proxy.port().unwrap()
      ))
      .await
      .unwrap();
      stream
        .write_all(b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n")
        .await
        .unwrap();
      let (resp, end) = read_http_head(&mut stream).await.unwrap();
      assert!(std::str::from_utf8(&resp[..end]).unwrap().contains("200"));

      stream.write_all(b"PING").await.unwrap();
      let mut pong = [0u8; 4];
      stream.read_exact(&mut pong).await.unwrap();
      assert_eq!(&pong, b"PONG");
    }
  }

  #[tokio::test]
  async fn pool_router_fails_over_and_blocks_direct_when_all_dead() {
    let dead_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_addr = dead_listener.local_addr().unwrap();
    drop(dead_listener);

    let live_addr = spawn_mock_socks5(None).await;
    let dead_url = url::Url::parse(&format!("socks5://{dead_addr}")).unwrap();
    let live_url = url::Url::parse(&format!("socks5://{live_addr}")).unwrap();

    let local_pool = resolve_pool_http_proxy(
      "acc-pool-test",
      "pool-1",
      vec![dead_url.clone(), live_url],
      None,
      false,
    )
    .unwrap();

    let mut stream = TcpStream::connect(format!("127.0.0.1:{}", local_pool.port().unwrap()))
      .await
      .unwrap();
    stream
      .write_all(b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n")
      .await
      .unwrap();
    let (resp, end) = read_http_head(&mut stream).await.unwrap();
    assert!(std::str::from_utf8(&resp[..end]).unwrap().contains("200"));
    stream.write_all(b"PING").await.unwrap();
    let mut pong = [0u8; 4];
    stream.read_exact(&mut pong).await.unwrap();
    assert_eq!(&pong, b"PONG");

    sync_pool_routes("pool-1", &[dead_url], false);
    let mut blocked_stream = TcpStream::connect(format!("127.0.0.1:{}", local_pool.port().unwrap()))
      .await
      .unwrap();
    blocked_stream
      .write_all(b"CONNECT example.com:443 HTTP/1.1\r\nHost: example.com:443\r\n\r\n")
      .await
      .unwrap();
    let (fail_resp, fail_end) = read_http_head(&mut blocked_stream).await.unwrap();
    assert!(std::str::from_utf8(&fail_resp[..fail_end]).unwrap().contains("502"));
  }

  #[tokio::test]
  async fn pool_router_respects_preferred_index_pinning_and_dynamic_rotation() {
    let url_a = url::Url::parse("socks5://127.0.0.1:19001").unwrap();
    let url_b = url::Url::parse("socks5://127.0.0.1:19002").unwrap();
    let mut st = PoolRouteState::new("acc-pin", "pool-pin", vec![url_a.clone(), url_b.clone()], Some(1), false);
    assert_eq!(st.pinned_index, 1);
    assert!(st.manual_pinned);
    assert_eq!(st.candidate_indices().first().copied(), Some(1));

    st.update_proxies(Some("acc-pin"), "pool-pin", vec![url_a.clone(), url_b.clone()], Some(Some(0)), false);
    assert_eq!(st.pinned_index, 0);
    assert!(st.manual_pinned);

    let mut dyn_st = PoolRouteState::new("acc-dyn", "pool-dyn", vec![url_a, url_b], None, true);
    let first = dyn_st.candidate_indices().first().copied().unwrap();
    let second = dyn_st.candidate_indices().first().copied().unwrap();
    assert_ne!(first, second);

    let tpl_url = url::Url::parse("socks5://user-session-%7Brand%7D:pass@us.novproxy.io:1000").unwrap();
    let e1 = expand_per_connection_rand_placeholder(&tpl_url).into_owned();
    let e2 = expand_per_connection_rand_placeholder(&tpl_url).into_owned();
    assert!(!e1.as_str().contains("7B") && !e1.as_str().contains("{rand}"));
    assert_ne!(e1.username(), e2.username());
  }
}
