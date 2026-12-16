use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::AppHandle;
#[cfg(desktop)]
use tauri::Emitter;
use url::Url;

const LATEST_MANIFEST_URL: &str =
  "https://github.com/ldjx7/multi-agent-account-manager/releases/latest/download/latest.json";
const GITHUB_LATEST_API_URL: &str =
  "https://api.github.com/repos/ldjx7/multi-agent-account-manager/releases/latest";
const RELEASES_PAGE_URL: &str =
  "https://github.com/ldjx7/multi-agent-account-manager/releases";
const RAW_SERVER_URL: &str = match option_env!("DIEHAO_SERVER_URL") {
  Some(v) => v,
  None => "",
};

fn is_allowed_http_loopback(url: &Url) -> bool {
  url.scheme() == "http"
    && url
      .host_str()
      .is_some_and(|h| h.eq_ignore_ascii_case("127.0.0.1") || h.eq_ignore_ascii_case("localhost"))
}

fn server_releases_url() -> Option<String> {
  let clean = RAW_SERVER_URL.trim().trim_end_matches('/');
  let parsed = Url::parse(clean).ok()?;
  if parsed.scheme() == "https" || is_allowed_http_loopback(&parsed) {
    Some(format!("{clean}/v1/releases/latest"))
  } else {
    None
  }
}

fn is_allowed_server_host(host: &str) -> bool {
  let clean = RAW_SERVER_URL.trim();
  if clean.is_empty() {
    return false;
  }
  Url::parse(clean)
    .ok()
    .and_then(|u| u.host_str().map(|h| h.eq_ignore_ascii_case(host)))
    .unwrap_or(false)
}

static UPDATE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

struct UpdateLockGuard;

impl UpdateLockGuard {
  fn try_acquire() -> Result<Self, String> {
    if UPDATE_IN_FLIGHT
      .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
      .is_err()
    {
      return Err("An update task is already in progress".to_string());
    }
    Ok(Self)
  }
}

impl Drop for UpdateLockGuard {
  fn drop(&mut self) {
    UPDATE_IN_FLIGHT.store(false, Ordering::SeqCst);
  }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
  pub current_version: String,
  pub latest_version: String,
  pub has_update: bool,
  pub release_notes: String,
  pub pub_date: Option<String>,
  pub download_url: Option<String>,
  pub sha256: Option<String>,
  pub filename: Option<String>,
  pub size: Option<u64>,
  pub release_page_url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallUpdateRequest {
  pub version: String,
  pub download_url: String,
  pub sha256: Option<String>,
  pub filename: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallUpdateOutcome {
  pub status: String,
  pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
  pub stage: String,
  pub downloaded: u64,
  pub total: Option<u64>,
  pub percent: Option<u8>,
  pub message: String,
}

#[derive(Debug, Deserialize)]
struct LatestManifest {
  version: String,
  #[serde(default)]
  notes: String,
  #[serde(default)]
  pub_date: Option<String>,
  #[serde(default)]
  release_page_url: Option<String>,
  #[serde(default)]
  platforms: HashMap<String, LatestPlatformAsset>,
}

#[derive(Debug, Deserialize)]
struct LatestPlatformAsset {
  url: String,
  #[serde(default)]
  sha256: Option<String>,
  #[serde(default)]
  filename: Option<String>,
  #[serde(default)]
  size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
  tag_name: String,
  #[serde(default)]
  body: Option<String>,
  #[serde(default)]
  published_at: Option<String>,
  #[serde(default)]
  html_url: Option<String>,
  #[serde(default)]
  assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
  name: String,
  browser_download_url: String,
  size: u64,
  #[serde(default)]
  digest: Option<String>,
}

fn clean_version(raw: &str) -> &str {
  raw.trim().trim_start_matches(['v', 'V'])
}

#[derive(Debug, Eq, PartialEq)]
struct ParsedVersion {
  nums: Vec<u64>,
  is_prerelease: bool,
}

fn parse_version(raw: &str) -> ParsedVersion {
  let no_prefix = clean_version(raw);
  let no_build = no_prefix.split('+').next().unwrap_or(no_prefix);
  let (core, is_prerelease) = match no_build.split_once('-') {
    Some((c, pre)) => (c, !pre.trim().is_empty()),
    None => (no_build, false),
  };
  let nums = core
    .split('.')
    .map(|seg| seg.trim().parse::<u64>().unwrap_or(0))
    .collect();
  ParsedVersion { nums, is_prerelease }
}

fn is_newer_version(current: &str, latest: &str) -> bool {
  let c = parse_version(current);
  let l = parse_version(latest);
  let max_len = c.nums.len().max(l.nums.len());
  for i in 0..max_len {
    let cv = *c.nums.get(i).unwrap_or(&0);
    let lv = *l.nums.get(i).unwrap_or(&0);
    if lv != cv {
      return lv > cv;
    }
  }
  c.is_prerelease && !l.is_prerelease
}

fn is_allowed_github_host(host: &str) -> bool {
  let lower = host.to_ascii_lowercase();
  lower == "github.com"
    || lower.ends_with(".github.com")
    || lower == "githubusercontent.com"
    || lower.ends_with(".githubusercontent.com")
}

fn validate_download_url(raw: &str) -> Result<Url, String> {
  let parsed = Url::parse(raw.trim()).map_err(|_| "Invalid update package download URL".to_string())?;
  if parsed.scheme() != "https" && !is_allowed_http_loopback(&parsed) {
    return Err("Update packages can only be downloaded over HTTPS".to_string());
  }
  let host = parsed.host_str().ok_or_else(|| "The update URL is missing a host name".to_string())?;
  if !is_allowed_github_host(host) && !is_allowed_server_host(host) {
    return Err(format!("Unsupported update source host: {host}"));
  }
  Ok(parsed)
}

fn sanitize_filename(raw: Option<&str>, fallback: &str) -> String {
  let base = raw
    .unwrap_or("")
    .rsplit(['/', '\\'])
    .next()
    .unwrap_or("")
    .trim();
  let cleaned: String = base
    .chars()
    .map(|c| {
      if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
        c
      } else {
        '_'
      }
    })
    .collect();
  let trimmed = cleaned.trim_start_matches('.').to_string();
  if trimmed.is_empty() || trimmed == ".." {
    fallback.to_string()
  } else {
    trimmed
  }
}

fn default_filename_for_platform(version: &str, url: &str) -> String {
  let from_url = Url::parse(url)
    .ok()
    .and_then(|u| u.path_segments().and_then(|mut s| s.next_back().map(str::to_string)));
  if let Some(name) = from_url {
    if !name.trim().is_empty() {
      return sanitize_filename(Some(&name), "update.bin");
    }
  }
  let ver = clean_version(version);
  match crate::platform::current_platform_name() {
    "macos" => format!("account-manager-{ver}-macos.app.tar.gz"),
    "windows" => format!("account-manager-{ver}-windows-setup.exe"),
    "android" => format!("account-manager-{ver}-android.apk"),
    "ios" => "account-manager-ios-unsigned.ipa".to_string(),
    _ => format!("account-manager-{ver}.bin"),
  }
}

fn select_github_asset<'a>(assets: &'a [GithubAsset], platform: &str) -> Option<&'a GithubAsset> {
  match platform {
    "macos" => assets
      .iter()
      .find(|a| a.name.to_ascii_lowercase().ends_with(".app.tar.gz"))
      .or_else(|| {
        assets
          .iter()
          .find(|a| a.name.to_ascii_lowercase().ends_with(".dmg"))
      }),
    "windows" => assets
      .iter()
      .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
      .or_else(|| {
        assets
          .iter()
          .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
      }),
    "android" => assets
      .iter()
      .find(|a| a.name.to_ascii_lowercase().ends_with("-release.apk"))
      .or_else(|| {
        assets
          .iter()
          .find(|a| a.name.to_ascii_lowercase().ends_with(".apk"))
      }),
    "ios" => assets
      .iter()
      .find(|a| a.name.to_ascii_lowercase().ends_with("-ios-unsigned.ipa"))
      .or_else(|| {
        assets
          .iter()
          .find(|a| a.name.to_ascii_lowercase().ends_with(".ipa"))
      }),
    _ => None,
  }
}

fn extract_sha256_digest(raw: Option<&str>) -> Option<String> {
  let clean = raw?.trim();
  if clean.is_empty() {
    return None;
  }
  let hex = clean
    .strip_prefix("sha256:")
    .or_else(|| clean.strip_prefix("SHA256:"))
    .unwrap_or(clean)
    .trim();
  if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
    Some(hex.to_ascii_lowercase())
  } else {
    None
  }
}

fn build_http_client(user_agent: &str, timeout_secs: u64) -> Result<reqwest::Client, String> {
  crate::platform::new_reqwest_client_builder()
    .user_agent(user_agent)
    .connect_timeout(std::time::Duration::from_secs(15))
    .timeout(std::time::Duration::from_secs(timeout_secs))
    .redirect(reqwest::redirect::Policy::limited(10))
    .build()
    .map_err(|e| format!("Failed to create the network client: {e}"))
}

async fn fetch_text_with_status(
  app: &AppHandle,
  url: &str,
  user_agent: &str,
  accept: Option<&str>,
) -> Result<(u16, String), String> {
  #[cfg(desktop)]
  {
    let _ = app;
    let client = build_http_client(user_agent, 25)?;
    let mut req = client.get(url);
    if let Some(acc) = accept {
      req = req.header("Accept", acc);
    }
    let resp = req
      .send()
      .await
      .map_err(|e| format!("Failed to check for updates (network request failed): {e}"))?;
    if resp.url().scheme() != "https" {
      return Err("The update response redirected to a non-HTTPS address".to_string());
    }
    let status = resp.status().as_u16();
    let body = resp
      .text()
      .await
      .map_err(|e| format!("Failed to read the update response: {e}"))?;
    Ok((status, body))
  }

  #[cfg(mobile)]
  {
    let res = crate::platform::mobile::fetch_text(app, url, user_agent, accept).await?;
    Ok((res.status, res.body))
  }
}

fn manifest_to_update_result(
  _app: &AppHandle,
  current_version: &str,
  platform_key: &str,
  manifest: LatestManifest,
) -> Option<UpdateCheckResult> {
  let latest_version = clean_version(&manifest.version).to_string();
  if latest_version.is_empty() {
    return None;
  }
  let asset = manifest.platforms.get(platform_key);
  let has_update = is_newer_version(current_version, &latest_version);
  Some(UpdateCheckResult {
    current_version: current_version.to_string(),
    latest_version,
    has_update,
    release_notes: manifest.notes,
    pub_date: manifest.pub_date,
    download_url: asset.map(|a| a.url.clone()),
    sha256: asset.and_then(|a| extract_sha256_digest(a.sha256.as_deref())),
    filename: asset.and_then(|a| a.filename.clone()),
    size: asset.and_then(|a| a.size),
    release_page_url: manifest
      .release_page_url
      .unwrap_or_else(|| RELEASES_PAGE_URL.to_string()),
  })
}

pub async fn check_for_updates(app: &AppHandle) -> Result<UpdateCheckResult, String> {
  let current_version = app.package_info().version.to_string();
  let platform_key = crate::platform::current_platform_name();
  let user_agent = format!("multi-agent-account-manager/{current_version}");

  if let Some(srv_url) = server_releases_url() {
    if let Ok((200..=299, body)) =
      fetch_text_with_status(app, &srv_url, &user_agent, Some("application/json")).await
    {
      if let Ok(val) = serde_json::from_str::<serde_json::Value>(&body) {
        let manifest_val = val.get("manifest").cloned().unwrap_or(val);
        if let Ok(manifest) = serde_json::from_value::<LatestManifest>(manifest_val) {
          if let Some(res) = manifest_to_update_result(app, &current_version, platform_key, manifest)
          {
            return Ok(res);
          }
        }
      }
    }
  }

  if let Ok((200..=299, body)) =
    fetch_text_with_status(app, LATEST_MANIFEST_URL, &user_agent, Some("application/json")).await
  {
    if let Ok(manifest) = serde_json::from_str::<LatestManifest>(&body) {
      if let Some(res) = manifest_to_update_result(app, &current_version, platform_key, manifest) {
        return Ok(res);
      }
    }
  }

  let (status, body) = fetch_text_with_status(
    app,
    GITHUB_LATEST_API_URL,
    &user_agent,
    Some("application/vnd.github+json"),
  )
  .await?;

  if status == 404 {
    return Ok(UpdateCheckResult {
      current_version: current_version.clone(),
      latest_version: current_version,
      has_update: false,
      release_notes: "No GitHub Release has been published for this repository yet.".to_string(),
      pub_date: None,
      download_url: None,
      sha256: None,
      filename: None,
      size: None,
      release_page_url: RELEASES_PAGE_URL.to_string(),
    });
  }

  if !(200..=299).contains(&status) {
    return Err(format!("Failed to check for updates (GitHub API HTTP {status})"));
  }

  let release: GithubRelease =
    serde_json::from_str(&body).map_err(|e| format!("Failed to parse the update info: {e}"))?;
  let latest_version = clean_version(&release.tag_name).to_string();
  let has_update = is_newer_version(&current_version, &latest_version);
  let asset = select_github_asset(&release.assets, platform_key);

  Ok(UpdateCheckResult {
    current_version: current_version.clone(),
    latest_version: if latest_version.is_empty() {
      current_version
    } else {
      latest_version
    },
    has_update,
    release_notes: release.body.unwrap_or_default(),
    pub_date: release.published_at,
    download_url: asset.map(|a| a.browser_download_url.clone()),
    sha256: asset.and_then(|a| extract_sha256_digest(a.digest.as_deref())),
    filename: asset.map(|a| a.name.clone()),
    size: asset.map(|a| a.size),
    release_page_url: release
      .html_url
      .unwrap_or_else(|| RELEASES_PAGE_URL.to_string()),
  })
}

#[cfg(desktop)]
fn emit_progress(
  app: &AppHandle,
  stage: &str,
  downloaded: u64,
  total: Option<u64>,
  percent: Option<u8>,
  message: &str,
) {
  let _ = app.emit(
    "update-progress",
    UpdateProgressEvent {
      stage: stage.to_string(),
      downloaded,
      total,
      percent,
      message: message.to_string(),
    },
  );
}

#[cfg(desktop)]
async fn download_to_updates_cache(
  app: &AppHandle,
  url: &str,
  expected_sha256: Option<&str>,
  filename: &str,
  user_agent: &str,
) -> Result<(std::path::PathBuf, u64), String> {
  use sha2::{Digest, Sha256};
  use std::io::Write;
  use tauri::Manager;

  let cache_root = app
    .path()
    .app_cache_dir()
    .map_err(|e| format!("Failed to get the cache directory: {e}"))?;
  let updates_dir = cache_root.join("updates");
  std::fs::create_dir_all(&updates_dir).map_err(|e| format!("Failed to create the update directory: {e}"))?;

  let dest_path = updates_dir.join(filename);
  let expected_hex = extract_sha256_digest(expected_sha256);

  if let Some(ref want) = expected_hex {
    if dest_path.is_file() {
      if let Ok(actual) = compute_file_sha256_hex(&dest_path) {
        if actual == *want {
          let len = std::fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
          return Ok((dest_path, len));
        }
      }
    }
  }

  let part_path = updates_dir.join(format!("{filename}.part"));
  let _ = std::fs::remove_file(&part_path);

  emit_progress(app, "downloading", 0, None, Some(0), "Connecting to the download server...");

  let client = build_http_client(user_agent, 600)?;
  let mut resp = client
    .get(url)
    .send()
    .await
    .map_err(|e| format!("Failed to download the update package: {e}"))?;

  if resp.url().scheme() != "https" {
    return Err("The download response redirected to a non-HTTPS address".to_string());
  }
  if !resp.status().is_success() {
    return Err(format!("Failed to download the update package (HTTP {})", resp.status().as_u16()));
  }

  let total = resp.content_length().filter(|&n| n > 0);
  let mut file =
    std::fs::File::create(&part_path).map_err(|e| format!("Failed to create the temporary update file: {e}"))?;
  let mut hasher = Sha256::new();
  let mut downloaded: u64 = 0;
  let mut last_emit = std::time::Instant::now();
  let mut last_percent: Option<u8> = None;

  while let Some(chunk) = resp
    .chunk()
    .await
    .map_err(|e| {
      let _ = std::fs::remove_file(&part_path);
      format!("Failed to read the downloaded data: {e}")
    })?
  {
    file.write_all(&chunk).map_err(|e| {
      let _ = std::fs::remove_file(&part_path);
      format!("Failed to write the temporary update file: {e}")
    })?;
    hasher.update(&chunk);
    downloaded = downloaded.saturating_add(chunk.len() as u64);

    let pct = total.map(|t| ((downloaded.saturating_mul(100)) / t).min(100) as u8);
    if last_emit.elapsed() >= std::time::Duration::from_millis(150) || (pct.is_some() && pct != last_percent) {
      last_emit = std::time::Instant::now();
      last_percent = pct;
      emit_progress(app, "downloading", downloaded, total, pct, "Downloading the update package...");
    }
  }

  file.flush().map_err(|e| format!("Failed to flush the cache: {e}"))?;
  drop(file);

  emit_progress(
    app,
    "verifying",
    downloaded,
    total.or(Some(downloaded)),
    Some(100),
    "Verifying the update package integrity...",
  );

  let actual_hex = format!("{:x}", hasher.finalize());
  if let Some(want) = expected_hex {
    if actual_hex != want {
      let _ = std::fs::remove_file(&part_path);
      return Err("Update package SHA-256 check failed; please try again".to_string());
    }
  }

  if dest_path.exists() {
    let _ = std::fs::remove_file(&dest_path);
  }
  std::fs::rename(&part_path, &dest_path).map_err(|e| {
    let _ = std::fs::remove_file(&part_path);
    format!("Failed to save the update package: {e}")
  })?;

  if let Ok(entries) = std::fs::read_dir(&updates_dir) {
    for entry in entries.flatten() {
      let p = entry.path();
      if p != dest_path {
        if p.is_dir() {
          let _ = std::fs::remove_dir_all(&p);
        } else {
          let _ = std::fs::remove_file(&p);
        }
      }
    }
  }

  Ok((dest_path, downloaded))
}

#[cfg(desktop)]
fn compute_file_sha256_hex(path: &std::path::Path) -> Result<String, std::io::Error> {
  use sha2::{Digest, Sha256};
  use std::io::Read;

  let mut file = std::fs::File::open(path)?;
  let mut hasher = Sha256::new();
  let mut buf = [0u8; 16 * 1024];
  loop {
    let n = file.read(&mut buf)?;
    if n == 0 {
      break;
    }
    hasher.update(&buf[..n]);
  }
  Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(target_os = "macos")]
fn find_current_app_bundle() -> Option<std::path::PathBuf> {
  let exe = std::env::current_exe().ok()?;
  let mut cur = exe.as_path();
  while let Some(parent) = cur.parent() {
    if parent
      .extension()
      .and_then(|s| s.to_str())
      .map(|ext| ext.eq_ignore_ascii_case("app"))
      .unwrap_or(false)
    {
      return Some(parent.to_path_buf());
    }
    cur = parent;
  }
  None
}

#[cfg(target_os = "macos")]
fn has_write_permission(dir: &std::path::Path) -> bool {
  let probe = dir.join(format!(".maam-write-probe-{}", std::process::id()));
  match std::fs::OpenOptions::new()
    .write(true)
    .create_new(true)
    .open(&probe)
  {
    Ok(_) => {
      let _ = std::fs::remove_file(&probe);
      true
    }
    Err(_) => false,
  }
}

#[cfg(target_os = "macos")]
async fn install_macos_update(
  app: &AppHandle,
  dest_path: &std::path::Path,
  downloaded: u64,
) -> Result<InstallUpdateOutcome, String> {
  let lower_name = dest_path
    .file_name()
    .and_then(|n| n.to_str())
    .unwrap_or("")
    .to_ascii_lowercase();

  if lower_name.ends_with(".dmg") {
    open::that_detached(dest_path).map_err(|e| format!("Failed to open the DMG installer: {e}"))?;
    let msg = "Opened the DMG image; drag the app into Applications to complete the overwrite install";
    emit_progress(app, "ready", downloaded, Some(downloaded), Some(100), msg);
    return Ok(InstallUpdateOutcome {
      status: "installer_launched".to_string(),
      message: msg.to_string(),
    });
  }

  emit_progress(
    app,
    "installing",
    downloaded,
    Some(downloaded),
    Some(100),
    "Extracting the new version...",
  );

  let parent_dir = dest_path
    .parent()
    .ok_or_else(|| "Invalid update package path".to_string())?
    .to_path_buf();
  let extract_dir = parent_dir.join(format!(
    "extract-{}",
    std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .map(|d| d.as_secs())
      .unwrap_or(0)
  ));
  let archive_path = dest_path.to_path_buf();
  let extract_dir_for_task = extract_dir.clone();

  let extracted_app = tokio::task::spawn_blocking(move || -> Result<std::path::PathBuf, String> {
    if extract_dir_for_task.exists() {
      let _ = std::fs::remove_dir_all(&extract_dir_for_task);
    }
    std::fs::create_dir_all(&extract_dir_for_task)
      .map_err(|e| format!("Failed to create the extraction directory: {e}"))?;

    let status = std::process::Command::new("/usr/bin/tar")
      .arg("-xzf")
      .arg(&archive_path)
      .arg("-C")
      .arg(&extract_dir_for_task)
      .status()
      .map_err(|e| format!("Failed to extract with tar: {e}"))?;

    if !status.success() {
      return Err("Failed to extract the update archive".to_string());
    }

    let mut found_app = None;
    for entry in std::fs::read_dir(&extract_dir_for_task)
      .map_err(|e| format!("Failed to scan the extracted directory: {e}"))?
      .flatten()
    {
      let p = entry.path();
      if p.is_dir()
        && p
          .extension()
          .and_then(|s| s.to_str())
          .map(|ext| ext.eq_ignore_ascii_case("app"))
          .unwrap_or(false)
      {
        found_app = Some(p);
        break;
      }
    }

    let app_bundle = found_app.ok_or_else(|| "No .app directory found in the update package".to_string())?;
    let _ = std::process::Command::new("/usr/bin/xattr")
      .args(["-dr", "com.apple.quarantine"])
      .arg(&app_bundle)
      .status();
    Ok(app_bundle)
  })
  .await
  .map_err(|e| format!("Extraction task interrupted: {e}"))??;

  let Some(current_app) = find_current_app_bundle() else {
    open::that_detached(&extract_dir).map_err(|e| format!("Failed to open the new version directory: {e}"))?;
    let msg = "Running in dev mode; the new version was extracted to a directory — please replace it manually";
    emit_progress(app, "ready", downloaded, Some(downloaded), Some(100), msg);
    return Ok(InstallUpdateOutcome {
      status: "installer_launched".to_string(),
      message: msg.to_string(),
    });
  };

  let app_parent = current_app
    .parent()
    .ok_or_else(|| "Cannot locate the current app directory".to_string())?;
  if !has_write_permission(app_parent) {
    open::that_detached(&extract_dir).map_err(|e| format!("Failed to open the new version directory: {e}"))?;
    let msg = "The current app directory is not writable; opened the new version directory — please drag it in to replace";
    emit_progress(app, "ready", downloaded, Some(downloaded), Some(100), msg);
    return Ok(InstallUpdateOutcome {
      status: "installer_launched".to_string(),
      message: msg.to_string(),
    });
  }

  let swap_script = r#"pid="$1"
src_app="$2"
dst_app="$3"
extract_dir="$4"
i=0
while kill -0 "$pid" 2>/dev/null && [ "$i" -lt 100 ]; do
  sleep 0.1
  i=$((i + 1))
done
backup="${dst_app}.maam-backup.$$"
rm -rf "$backup" 2>/dev/null || true
if [ -e "$dst_app" ]; then
  mv "$dst_app" "$backup" || exit 1
fi
if mv "$src_app" "$dst_app"; then
  rm -rf "$backup" "$extract_dir" 2>/dev/null || true
  /usr/bin/xattr -dr com.apple.quarantine "$dst_app" 2>/dev/null || true
  /usr/bin/open -n "$dst_app"
else
  if [ -e "$backup" ] && [ ! -e "$dst_app" ]; then
    mv "$backup" "$dst_app" 2>/dev/null || true
  fi
  exit 1
fi"#;

  std::process::Command::new("/bin/sh")
    .arg("-c")
    .arg(swap_script)
    .arg("_")
    .arg(std::process::id().to_string())
    .arg(&extracted_app)
    .arg(&current_app)
    .arg(&extract_dir)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .spawn()
    .map_err(|e| format!("Failed to start the overwrite update process: {e}"))?;

  let msg = "Update ready; restarting the app...";
  emit_progress(app, "ready", downloaded, Some(downloaded), Some(100), msg);

  let app_clone = app.clone();
  tauri::async_runtime::spawn(async move {
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    app_clone.exit(0);
  });

  Ok(InstallUpdateOutcome {
    status: "restarting".to_string(),
    message: msg.to_string(),
  })
}

#[cfg(windows)]
async fn install_windows_update(
  app: &AppHandle,
  dest_path: &std::path::Path,
  downloaded: u64,
) -> Result<InstallUpdateOutcome, String> {
  let lower_name = dest_path
    .file_name()
    .and_then(|n| n.to_str())
    .unwrap_or("")
    .to_ascii_lowercase();
  if !lower_name.ends_with(".exe") {
    return Err("Unsupported Windows installer format".to_string());
  }

  emit_progress(
    app,
    "installing",
    downloaded,
    Some(downloaded),
    Some(100),
    "Starting the installer...",
  );

  std::process::Command::new(dest_path)
    .args(["/P", "/UPDATE", "/R"])
    .spawn()
    .map_err(|e| format!("Failed to start the installer: {e}"))?;

  let msg = "Installer started; exiting to complete the replacement...";
  emit_progress(app, "ready", downloaded, Some(downloaded), Some(100), msg);

  let app_clone = app.clone();
  tauri::async_runtime::spawn(async move {
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    app_clone.exit(0);
  });

  Ok(InstallUpdateOutcome {
    status: "restarting".to_string(),
    message: msg.to_string(),
  })
}

pub async fn download_and_install_update(
  app: &AppHandle,
  req: InstallUpdateRequest,
) -> Result<InstallUpdateOutcome, String> {
  let validated_url = validate_download_url(&req.download_url)?;
  let _guard = UpdateLockGuard::try_acquire()?;
  let current_version = app.package_info().version.to_string();
  let user_agent = format!("multi-agent-account-manager/{current_version}");
  let fallback_name = default_filename_for_platform(&req.version, validated_url.as_str());
  let filename = sanitize_filename(req.filename.as_deref(), &fallback_name);

  #[cfg(target_os = "android")]
  {
    let sha = extract_sha256_digest(req.sha256.as_deref());
    let res = crate::platform::mobile::download_and_install_apk(
      app,
      validated_url.as_str(),
      sha.as_deref(),
      &filename,
      &user_agent,
    )
    .await?;
    Ok(InstallUpdateOutcome {
      status: res.status,
      message: res.message,
    })
  }

  #[cfg(target_os = "ios")]
  {
    let _ = (filename, user_agent);
    crate::platform::mobile::open_external_url(app, validated_url.as_str()).await?;
    Ok(InstallUpdateOutcome {
      status: "installer_launched".to_string(),
      message: "Opened the new IPA download link in Safari; after downloading, install it over the old one with a signing tool".to_string(),
    })
  }

  #[cfg(desktop)]
  {
    let (dest_path, downloaded) = match download_to_updates_cache(
      app,
      validated_url.as_str(),
      req.sha256.as_deref(),
      &filename,
      &user_agent,
    )
    .await
    {
      Ok(pair) => pair,
      Err(err) => {
        emit_progress(app, "error", 0, None, None, &err);
        return Err(err);
      }
    };

    #[cfg(target_os = "macos")]
    {
      match install_macos_update(app, &dest_path, downloaded).await {
        Ok(outcome) => Ok(outcome),
        Err(err) => {
          emit_progress(app, "error", downloaded, Some(downloaded), None, &err);
          Err(err)
        }
      }
    }

    #[cfg(windows)]
    {
      match install_windows_update(app, &dest_path, downloaded).await {
        Ok(outcome) => Ok(outcome),
        Err(err) => {
          emit_progress(app, "error", downloaded, Some(downloaded), None, &err);
          Err(err)
        }
      }
    }

    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
      open::that_detached(&dest_path).map_err(|e| format!("Failed to open the update file: {e}"))?;
      let msg = "Downloaded the update package and opened the file";
      emit_progress(app, "ready", downloaded, Some(downloaded), Some(100), msg);
      Ok(InstallUpdateOutcome {
        status: "installer_launched".to_string(),
        message: msg.to_string(),
      })
    }
  }
}

pub async fn open_external_url(app: &AppHandle, raw_url: &str) -> Result<(), String> {
  let parsed = Url::parse(raw_url.trim()).map_err(|_| "Invalid link address".to_string())?;
  if parsed.scheme() != "https" {
    return Err("Only HTTPS links can be opened".to_string());
  }

  #[cfg(desktop)]
  {
    let _ = app;
    crate::platform::open_external_browser(parsed.as_str())
  }

  #[cfg(mobile)]
  {
    crate::platform::mobile::open_external_url(app, parsed.as_str()).await
  }
}

const COMMUNITY_QR_JSON_URL: &str =
  "https://raw.githubusercontent.com/ldjx7/multi-agent-account-manager/main/community.json";
const COMMUNITY_DISCUSSIONS_URL: &str =
  "https://github.com/ldjx7/multi-agent-account-manager/discussions";
const COMMUNITY_TELEGRAM_URL: &str = "https://t.me/+MvesIGdQFGxiODk9";
const MAX_QR_IMAGE_BYTES: usize = 2 * 1024 * 1024;
static COMMUNITY_QR_CACHE: tokio::sync::OnceCell<
  tokio::sync::Mutex<Option<(std::time::Instant, CommunityQrInfo)>>,
> = tokio::sync::OnceCell::const_new();

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityQrInfo {
  pub title: String,
  pub subtitle: String,
  pub qr_data_url: Option<String>,
  pub wechat_qr_data_url: Option<String>,
  pub wechat_id: String,
  pub telegram_url: String,
  pub group_tip: String,
  pub github_url: String,
  pub updated_at: Option<String>,
  pub source: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteCommunityConfig {
  title: Option<String>,
  subtitle: Option<String>,
  qr_url: Option<String>,
  wechat_qr_url: Option<String>,
  wechat_id: Option<String>,
  telegram_url: Option<String>,
  group_tip: Option<String>,
  github_url: Option<String>,
  updated_at: Option<String>,
}

fn fallback_community_qr() -> CommunityQrInfo {
  CommunityQrInfo {
    title: "Join the Wasis AI community".to_string(),
    subtitle: "Feedback · Request new AI platform support · Multi-account tips".to_string(),
    qr_data_url: None,
    wechat_qr_data_url: None,
    wechat_id: "1134249277".to_string(),
    telegram_url: COMMUNITY_TELEGRAM_URL.to_string(),
    group_tip: "Scan to join the QQ group (1134249277) or WeChat group, or join the Telegram group directly.".to_string(),
    github_url: COMMUNITY_DISCUSSIONS_URL.to_string(),
    updated_at: None,
    source: "fallback".to_string(),
  }
}

fn detect_qr_mime(content_type: Option<&str>, bytes: &[u8]) -> Option<&'static str> {
  if let Some(ct) = content_type {
    let lower = ct.to_ascii_lowercase();
    if lower.contains("image/png") {
      return Some("image/png");
    }
    if lower.contains("image/jpeg") || lower.contains("image/jpg") {
      return Some("image/jpeg");
    }
    if lower.contains("image/webp") {
      return Some("image/webp");
    }
    if lower.contains("image/svg+xml") {
      return Some("image/svg+xml");
    }
  }
  if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
    return Some("image/png");
  }
  if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
    return Some("image/jpeg");
  }
  if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
    return Some("image/webp");
  }
  None
}

async fn fetch_qr_image_data_url(
  client: &reqwest::Client,
  raw_url: Option<String>,
) -> Option<String> {
  let qr_url_raw = raw_url.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())?;
  let qr_url = Url::parse(&qr_url_raw).ok()?;
  if qr_url.scheme() != "https" {
    return None;
  }
  let img_resp = client.get(qr_url).send().await.ok()?;
  if !img_resp.status().is_success() {
    return None;
  }
  let ct = img_resp
    .headers()
    .get(reqwest::header::CONTENT_TYPE)
    .and_then(|v| v.to_str().ok())
    .map(|s| s.to_string());
  let bytes = img_resp.bytes().await.ok()?;
  if bytes.is_empty() || bytes.len() > MAX_QR_IMAGE_BYTES {
    return None;
  }
  let mime = detect_qr_mime(ct.as_deref(), &bytes)?;
  use base64::Engine as _;
  let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
  Some(format!("data:{mime};base64,{encoded}"))
}

async fn load_remote_community_qr() -> Result<CommunityQrInfo, String> {
  let config_url = std::env::var("MAAM_COMMUNITY_QR_URL")
    .ok()
    .map(|v| v.trim().to_string())
    .filter(|v| !v.is_empty())
    .unwrap_or_else(|| COMMUNITY_QR_JSON_URL.to_string());
  let parsed = Url::parse(&config_url).map_err(|_| "Invalid community config address".to_string())?;
  if parsed.scheme() != "https" {
    return Err("Remote config only supports HTTPS".to_string());
  }

  let client = build_http_client(&format!("multi-agent-account-manager/{}", env!("CARGO_PKG_VERSION")), 5)?;
  let resp = client
    .get(parsed)
    .send()
    .await
    .map_err(|e| format!("Failed to fetch the community config: {e}"))?;
  if !resp.status().is_success() {
    return Err(format!("Fetching the community config returned {}", resp.status()));
  }
  let cfg = resp
    .json::<RemoteCommunityConfig>()
    .await
    .map_err(|e| format!("Failed to parse the community config: {e}"))?;

  let mut info = fallback_community_qr();
  if let Some(v) = cfg.title.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
    info.title = v;
  }
  if let Some(v) = cfg.subtitle.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
    info.subtitle = v;
  }
  if let Some(v) = cfg.wechat_id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
    info.wechat_id = v;
  }
  if let Some(v) = cfg
    .telegram_url
    .map(|s| s.trim().to_string())
    .filter(|s| Url::parse(s).is_ok_and(|u| u.scheme() == "https"))
  {
    info.telegram_url = v;
  }
  if let Some(v) = cfg.group_tip.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
    info.group_tip = v;
  }
  if let Some(v) = cfg
    .github_url
    .map(|s| s.trim().to_string())
    .filter(|s| Url::parse(s).is_ok_and(|u| u.scheme() == "https"))
  {
    info.github_url = v;
  }
  info.updated_at = cfg.updated_at.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());

  info.qr_data_url = fetch_qr_image_data_url(&client, cfg.qr_url).await;
  info.wechat_qr_data_url = fetch_qr_image_data_url(&client, cfg.wechat_qr_url).await;
  info.source = "remote".to_string();
  Ok(info)
}

pub async fn fetch_community_qr(force: bool) -> Result<CommunityQrInfo, String> {
  let cache_lock = COMMUNITY_QR_CACHE
    .get_or_init(|| async { tokio::sync::Mutex::new(None) })
    .await;
  if !force {
    let guard = cache_lock.lock().await;
    if let Some((fetched_at, ref cached)) = *guard {
      if fetched_at.elapsed() < std::time::Duration::from_secs(600) {
        return Ok(cached.clone());
      }
    }
  }

  let info = match load_remote_community_qr().await {
    Ok(remote) => remote,
    Err(_) => fallback_community_qr(),
  };
  let mut guard = cache_lock.lock().await;
  *guard = Some((std::time::Instant::now(), info.clone()));
  Ok(info)
}
