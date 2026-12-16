use diehao_sync_server::{build_router, AppState, RegisterMode, ServerConfig};
use futures_util::StreamExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use uuid::Uuid;

fn temp_data_dir(tag: &str) -> PathBuf {
  std::env::temp_dir().join(format!("diehao-sync-test-{tag}-{}", Uuid::new_v4().simple()))
}

async fn spawn_test_server(mode: RegisterMode, invite: Option<&str>) -> (String, PathBuf) {
  let dir = temp_data_dir("srv");
  let cfg = ServerConfig {
    data_dir: dir.clone(),
    allow_register: mode,
    invite_code: invite.map(ToString::to_string),
    max_snapshot_bytes: 2 * 1024 * 1024,
    max_blob_bytes: 2 * 1024 * 1024,
  };
  let state = AppState::new(cfg).expect("init state");
  let app = build_router(state);
  let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
  let addr = listener.local_addr().expect("addr");
  tokio::spawn(async move {
    let _ = axum::serve(listener, app).await;
  });
  (format!("http://{addr}"), dir)
}

#[tokio::test]
async fn first_only_lock_login_devices_snapshot_events_ws_and_blobs() {
  let (base, dir) = spawn_test_server(RegisterMode::FirstOnly, None).await;
  let http = reqwest::Client::new();

  let h1: Value = http
    .get(format!("{base}/health"))
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
  assert_eq!(h1["ok"], json!(true));
  assert_eq!(h1["hasUsers"], json!(false));
  assert_eq!(h1["registrationOpen"], json!(true));

  let r1 = http
    .post(format!("{base}/v1/auth/register"))
    .json(&json!({
      "username": "Alice",
      "password": "secret123",
      "deviceName": "MacBook",
      "platform": "macos"
    }))
    .send()
    .await
    .unwrap();
  assert_eq!(r1.status().as_u16(), 200);
  let r1_json: Value = r1.json().await.unwrap();
  let tok1 = r1_json["accessToken"].as_str().unwrap().to_string();
  let dev1 = r1_json["deviceId"].as_str().unwrap().to_string();

  let r2 = http
    .post(format!("{base}/v1/auth/register"))
    .json(&json!({
      "username": "bob",
      "password": "secret123"
    }))
    .send()
    .await
    .unwrap();
  assert_eq!(r2.status().as_u16(), 403);

  let l2 = http
    .post(format!("{base}/v1/auth/login"))
    .json(&json!({
      "username": "alice",
      "password": "secret123",
      "deviceName": "iPhone",
      "platform": "ios"
    }))
    .send()
    .await
    .unwrap();
  assert_eq!(l2.status().as_u16(), 200);
  let l2_json: Value = l2.json().await.unwrap();
  let tok2 = l2_json["accessToken"].as_str().unwrap().to_string();
  let dev2 = l2_json["deviceId"].as_str().unwrap().to_string();
  assert_ne!(dev1, dev2);

  let devs: Value = http
    .get(format!("{base}/v1/auth/devices"))
    .bearer_auth(&tok1)
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
  assert_eq!(devs["devices"].as_array().unwrap().len(), 2);

  let snap1 = http
    .put(format!("{base}/v1/snapshot"))
    .bearer_auth(&tok1)
    .json(&json!({ "payload": "enc-snap-1", "expectedRevision": 0 }))
    .send()
    .await
    .unwrap();
  assert_eq!(snap1.status().as_u16(), 200);
  let snap1_json: Value = snap1.json().await.unwrap();
  assert_eq!(snap1_json["revision"], json!(1));

  let snap_conflict = http
    .put(format!("{base}/v1/snapshot"))
    .bearer_auth(&tok2)
    .json(&json!({ "payload": "enc-snap-stale", "expectedRevision": 0 }))
    .send()
    .await
    .unwrap();
  assert_eq!(snap_conflict.status().as_u16(), 409);

  let snap_get: Value = http
    .get(format!("{base}/v1/snapshot"))
    .bearer_auth(&tok2)
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
  assert_eq!(snap_get["payload"], json!("enc-snap-1"));

  let ws_url = format!("{}/v1/ws", base.replacen("http://", "ws://", 1));
  let mut req = ws_url.into_client_request().unwrap();
  req.headers_mut().insert(
    "Authorization",
    HeaderValue::from_str(&format!("Bearer {tok2}")).unwrap(),
  );
  let (mut ws2, _) = tokio_tungstenite::connect_async(req).await.unwrap();
  let welcome_raw = ws2.next().await.unwrap().unwrap().into_text().unwrap();
  let welcome: Value = serde_json::from_str(&welcome_raw).unwrap();
  assert_eq!(welcome["type"], json!("welcome"));
  assert_eq!(welcome["snapshotRevision"], json!(1));

  let post_ev = http
    .post(format!("{base}/v1/events"))
    .bearer_auth(&tok1)
    .json(&json!({
      "events": [
        { "eventId": "ev-1", "kind": "group_message_upsert", "entityId": "grp-1", "ciphertext": "ct-1" },
        { "eventId": "ev-1", "kind": "group_message_upsert", "entityId": "grp-1", "ciphertext": "ct-1" }
      ]
    }))
    .send()
    .await
    .unwrap();
  assert_eq!(post_ev.status().as_u16(), 200);
  let post_ev_json: Value = post_ev.json().await.unwrap();
  assert_eq!(post_ev_json["accepted"], json!(1));
  assert_eq!(post_ev_json["latestSeq"], json!(1));

  let ev_ws_raw = ws2.next().await.unwrap().unwrap().into_text().unwrap();
  let ev_ws: Value = serde_json::from_str(&ev_ws_raw).unwrap();
  assert_eq!(ev_ws["type"], json!("events"));
  assert_eq!(ev_ws["events"][0]["eventId"], json!("ev-1"));

  let pull_ev: Value = http
    .get(format!("{base}/v1/events?since=0&limit=50"))
    .bearer_auth(&tok2)
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
  assert_eq!(pull_ev["events"].as_array().unwrap().len(), 1);

  let blob_data = b"encrypted-image-bytes-demo".to_vec();
  let blob_hash = format!("{:x}", Sha256::digest(&blob_data));
  let put_blob = http
    .put(format!("{base}/v1/blobs/{blob_hash}"))
    .bearer_auth(&tok1)
    .body(blob_data.clone())
    .send()
    .await
    .unwrap();
  assert_eq!(put_blob.status().as_u16(), 200);
  let got_blob = http
    .get(format!("{base}/v1/blobs/{blob_hash}"))
    .bearer_auth(&tok2)
    .send()
    .await
    .unwrap()
    .bytes()
    .await
    .unwrap();
  assert_eq!(got_blob.as_ref(), blob_data.as_slice());

  let revoke = http
    .delete(format!("{base}/v1/auth/devices/{dev2}"))
    .bearer_auth(&tok1)
    .send()
    .await
    .unwrap();
  assert_eq!(revoke.status().as_u16(), 200);
  let devs_after = http
    .get(format!("{base}/v1/auth/devices"))
    .bearer_auth(&tok2)
    .send()
    .await
    .unwrap();
  assert_eq!(devs_after.status().as_u16(), 401);

  let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn login_dedups_same_device_id_and_stale_offline_same_platform() {
  let (base, dir) = spawn_test_server(RegisterMode::FirstOnly, None).await;
  let http = reqwest::Client::new();

  let reg: Value = http
    .post(format!("{base}/v1/auth/register"))
    .json(&json!({
      "username": "alice",
      "password": "secret123",
      "deviceId": "dev-mac-fixed-1",
      "deviceName": "Diehao macOS",
      "platform": "macos"
    }))
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
  assert_eq!(reg["deviceId"], json!("dev-mac-fixed-1"));
  let mac_tok = reg["accessToken"].as_str().unwrap().to_string();

  let l_same: Value = http
    .post(format!("{base}/v1/auth/login"))
    .json(&json!({
      "username": "alice",
      "password": "secret123",
      "deviceId": "dev-mac-fixed-1",
      "deviceName": "Diehao macOS",
      "platform": "macos"
    }))
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
  assert_eq!(l_same["deviceId"], json!("dev-mac-fixed-1"));
  let mac_tok_2 = l_same["accessToken"].as_str().unwrap().to_string();
  assert_ne!(mac_tok, mac_tok_2);

  let a1: Value = http
    .post(format!("{base}/v1/auth/login"))
    .json(&json!({
      "username": "alice",
      "password": "secret123",
      "deviceName": "Diehao Android",
      "platform": "android"
    }))
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
  let a2: Value = http
    .post(format!("{base}/v1/auth/login"))
    .json(&json!({
      "username": "alice",
      "password": "secret123",
      "deviceName": "Diehao Android",
      "platform": "android"
    }))
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
  assert_ne!(a1["deviceId"], a2["deviceId"]);

  let devs: Value = http
    .get(format!("{base}/v1/auth/devices"))
    .bearer_auth(&mac_tok_2)
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
  assert_eq!(devs["devices"].as_array().unwrap().len(), 3);

  let blocked_remote_resp = http
    .post(format!("{base}/v1/events"))
    .bearer_auth(&mac_tok_2)
    .json(&json!({
      "events": [{
        "eventId": "ev_remote_block_1",
        "kind": "remote_tool_call",
        "entityId": "c1",
        "ciphertext": "cipher"
      }]
    }))
    .send()
    .await
    .unwrap();
  assert_eq!(blocked_remote_resp.status(), reqwest::StatusCode::FORBIDDEN);
  let blocked_body: Value = blocked_remote_resp.json().await.unwrap();
  assert_eq!(blocked_body["error"], json!("remote_control_unsupported"));

  let _ = std::fs::remove_dir_all(&dir);
}
