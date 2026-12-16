import test from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import worker, { SyncHubDO } from "../src/index.js";

class MockWebSocket {
  constructor() {
    this.peer = null;
    this.attachment = null;
    this.inbox = [];
    this.closed = false;
    this.closeCode = null;
  }

  send(msg) {
    if (this.closed || !this.peer) return;
    this.peer.inbox.push(typeof msg === "string" ? msg : String(msg));
  }

  close(code = 1000) {
    this.closed = true;
    this.closeCode = code;
    if (this.peer && !this.peer.closed) {
      this.peer.closed = true;
      this.peer.closeCode = code;
    }
  }

  serializeAttachment(data) {
    this.attachment = data;
  }

  deserializeAttachment() {
    return this.attachment;
  }
}

function createMockHarness(envOverrides = {}) {
  const db = new DatabaseSync(":memory:");
  const socketMap = new Map();

  const ctx = {
    storage: {
      sql: {
        exec(query, ...params) {
          const trimmed = query.trim();
          const upper = trimmed.toUpperCase();
          if (
            upper.startsWith("CREATE ") ||
            upper.startsWith("INSERT ") ||
            upper.startsWith("UPDATE ") ||
            upper.startsWith("DELETE ")
          ) {
            if (trimmed.includes(";")) {
              db.exec(trimmed);
            } else {
              db.prepare(trimmed).run(...params);
            }
            return { toArray: () => [] };
          }
          const rows = db.prepare(trimmed).all(...params);
          return { toArray: () => rows };
        },
      },
      transactionSync(fn) {
        db.exec("BEGIN");
        try {
          const res = fn();
          db.exec("COMMIT");
          return res;
        } catch (err) {
          db.exec("ROLLBACK");
          throw err;
        }
      },
    },
    acceptWebSocket(ws, tags = []) {
      socketMap.set(ws, new Set(tags));
    },
    getWebSockets(tag) {
      const list = [];
      for (const [ws, tags] of socketMap.entries()) {
        if (!ws.closed && (!tag || tags.has(tag))) {
          list.push(ws);
        }
      }
      return list;
    },
  };

  let hub = null;
  const env = {
    ALLOW_REGISTER: "first_only",
    ...envOverrides,
    SYNC_HUB: {
      idFromName(name) {
        return name;
      },
      get() {
        if (!hub) {
          hub = new SyncHubDO(ctx, env);
        }
        return hub;
      },
    },
  };

  const NativeResponse = globalThis.Response;
  globalThis.Response = class extends NativeResponse {
    constructor(body, init) {
      if (init && init.status === 101 && init.webSocket) {
        return {
          status: 101,
          ok: false,
          webSocket: init.webSocket,
          headers: new Headers(),
        };
      }
      super(body, init);
    }
  };

  globalThis.WebSocketPair = class {
    constructor() {
      const client = new MockWebSocket();
      const server = new MockWebSocket();
      client.peer = server;
      server.peer = client;
      this[0] = client;
      this[1] = server;
    }
  };

  async function req(method, path, { token, json, body } = {}) {
    const headers = {};
    if (token) headers.Authorization = `Bearer ${token}`;
    let payload = body;
    if (json !== undefined) {
      headers["Content-Type"] = "application/json";
      payload = JSON.stringify(json);
    }
    const request = new Request(`https://sync.example.com${path}`, {
      method,
      headers,
      body: payload,
    });
    return worker.fetch(request, env);
  }

  async function openWs(token) {
    const request = new Request("https://sync.example.com/v1/ws", {
      method: "GET",
      headers: {
        Authorization: `Bearer ${token}`,
        Upgrade: "websocket",
      },
    });
    const res = await worker.fetch(request, env);
    assert.equal(res.status, 101);
    const client = res.webSocket;
    assert.ok(client);
    return {
      client,
      async sendJson(obj) {
        await hub.webSocketMessage(client.peer, JSON.stringify(obj));
      },
    };
  }

  return { req, openWs };
}

test("first_only lock, login, devices, chunked snapshot, events, ws broadcast, and blobs", async () => {
  const { req, openWs } = createMockHarness({ ALLOW_REGISTER: "first_only" });

  // 1. Initial health
  const h1 = await req("GET", "/health");
  assert.equal(h1.status, 200);
  const h1Json = await h1.json();
  assert.equal(h1Json.registrationOpen, true);
  assert.equal(h1Json.hasUsers, false);

  // 2. Register user 1
  const r1 = await req("POST", "/v1/auth/register", {
    json: {
      username: "Alice",
      password: "secret-password-1",
      deviceName: "Mac Studio",
      platform: "macos",
    },
  });
  assert.equal(r1.status, 200);
  const u1 = await r1.json();
  assert.equal(u1.username, "alice");
  assert.ok(u1.accessToken);
  assert.ok(u1.deviceId);

  // 3. Health now locks public registration
  const h2 = await (await req("GET", "/health")).json();
  assert.equal(h2.registrationOpen, false);
  assert.equal(h2.hasUsers, true);

  const r2Blocked = await req("POST", "/v1/auth/register", {
    json: { username: "bob", password: "secret-password-2" },
  });
  assert.equal(r2Blocked.status, 403);
  assert.equal((await r2Blocked.json()).error, "register_locked");

  // 4. Login device 2
  const l2 = await req("POST", "/v1/auth/login", {
    json: {
      username: "alice",
      password: "secret-password-1",
      deviceName: "iPhone",
      platform: "ios",
    },
  });
  assert.equal(l2.status, 200);
  const d2 = await l2.json();
  assert.notEqual(d2.deviceId, u1.deviceId);

  // 5. Open WebSockets on device 1 and device 2
  const ws1 = await openWs(u1.accessToken);
  const ws2 = await openWs(d2.accessToken);
  assert.equal(JSON.parse(ws1.client.inbox.shift()).type, "welcome");
  assert.equal(JSON.parse(ws2.client.inbox.shift()).type, "welcome");

  await ws1.sendJson({ type: "ping" });
  assert.equal(JSON.parse(ws1.client.inbox.shift()).type, "pong");

  // 6. Multi-chunk snapshot (> 1.1 MB) PUT/GET + optimistic conflict + WS notify
  const bigSnapshot = "X".repeat(1_150_000);
  const p1 = await req("PUT", "/v1/snapshot", {
    token: u1.accessToken,
    json: { payload: bigSnapshot, expectedRevision: 0 },
  });
  assert.equal(p1.status, 200);
  const p1Json = await p1.json();
  assert.equal(p1Json.revision, 1);

  assert.equal(ws1.client.inbox.length, 0);
  assert.equal(ws2.client.inbox.length, 1);
  const snapNotice = JSON.parse(ws2.client.inbox.shift());
  assert.equal(snapNotice.type, "snapshot_updated");
  assert.equal(snapNotice.revision, 1);

  const conflict = await req("PUT", "/v1/snapshot", {
    token: d2.accessToken,
    json: { payload: "stale", expectedRevision: 0 },
  });
  assert.equal(conflict.status, 409);
  assert.equal((await conflict.json()).currentRevision, 1);

  const gotSnap = await (await req("GET", "/v1/snapshot", { token: d2.accessToken })).json();
  assert.equal(gotSnap.exists, true);
  assert.equal(gotSnap.revision, 1);
  assert.equal(gotSnap.payload, bigSnapshot);

  // 7. Events push, dedup, WS broadcast, cursor pull
  const evPush = await req("POST", "/v1/events", {
    token: u1.accessToken,
    json: {
      events: [
        { eventId: "ev-1", kind: "group_message_upsert", entityId: "g1:m1", ciphertext: "cipher-1" },
        { eventId: "ev-1", kind: "group_message_upsert", entityId: "g1:m1", ciphertext: "cipher-1" },
        { eventId: "ev-2", kind: "note_upsert", entityId: "n1", ciphertext: "cipher-2" },
      ],
    },
  });
  assert.equal(evPush.status, 200);
  const evPushJson = await evPush.json();
  assert.equal(evPushJson.accepted, 2);
  assert.equal(evPushJson.latestSeq, 2);

  assert.equal(ws1.client.inbox.length, 0);
  const wsEv = JSON.parse(ws2.client.inbox.shift());
  assert.equal(wsEv.type, "events");
  assert.equal(wsEv.events.length, 2);

  const page1 = await (await req("GET", "/v1/events?since=0&limit=1", { token: d2.accessToken })).json();
  assert.equal(page1.hasMore, true);
  assert.equal(page1.events.length, 1);
  assert.equal(page1.events[0].eventId, "ev-1");

  const page2 = await (await req("GET", "/v1/events?since=1&limit=10", { token: d2.accessToken })).json();
  assert.equal(page2.hasMore, false);
  assert.equal(page2.events.length, 1);
  assert.equal(page2.events[0].eventId, "ev-2");

  // 8. Multi-chunk encrypted blob (> 600 KB)
  const blobBytes = new Uint8Array(650_000);
  for (let i = 0; i < blobBytes.length; i += 1) blobBytes[i] = i % 251;
  const shaHex = Array.from(
    new Uint8Array(await crypto.subtle.digest("SHA-256", blobBytes)),
    (b) => b.toString(16).padStart(2, "0")
  ).join("");

  assert.equal((await req("HEAD", `/v1/blobs/${shaHex}`, { token: u1.accessToken })).status, 404);
  assert.equal(
    (await req("PUT", `/v1/blobs/${"0".repeat(64)}`, { token: u1.accessToken, body: blobBytes })).status,
    400
  );
  assert.equal(
    (await req("PUT", `/v1/blobs/${shaHex}`, { token: u1.accessToken, body: blobBytes })).status,
    200
  );
  assert.equal((await req("HEAD", `/v1/blobs/${shaHex}`, { token: d2.accessToken })).status, 200);
  const gotBlob = new Uint8Array(
    await (await req("GET", `/v1/blobs/${shaHex}`, { token: d2.accessToken })).arrayBuffer()
  );
  assert.deepEqual(gotBlob, blobBytes);

  // 9. Devices & revoke disconnects WS + invalidates token
  const devList = await (await req("GET", "/v1/auth/devices", { token: u1.accessToken })).json();
  assert.equal(devList.devices.length, 2);

  const rev = await req("DELETE", `/v1/auth/devices/${d2.deviceId}`, { token: u1.accessToken });
  assert.equal(rev.status, 200);
  assert.equal(ws2.client.closed, true);

  const staleAccess = await req("GET", "/v1/events", { token: d2.accessToken });
  assert.equal(staleAccess.status, 401);
});

test("ALLOW_REGISTER=true enforces INVITE_CODE", async () => {
  const { req } = createMockHarness({
    ALLOW_REGISTER: "true",
    INVITE_CODE: "secret-invite",
  });

  const bad = await req("POST", "/v1/auth/register", {
    json: { username: "user1", password: "password123", inviteCode: "wrong" },
  });
  assert.equal(bad.status, 403);

  const good = await req("POST", "/v1/auth/register", {
    json: { username: "user1", password: "password123", inviteCode: "secret-invite" },
  });
  assert.equal(good.status, 200);
});

test("login reuses requested deviceId and cleans offline duplicate same-platform sessions", async () => {
  const { req, openWs } = createMockHarness({ ALLOW_REGISTER: "first_only" });

  const reg = await (
    await req("POST", "/v1/auth/register", {
      json: {
        username: "alice",
        password: "secret-password-1",
        deviceId: "mac-fixed-device-1",
        deviceName: "Diehao macOS",
        platform: "macos",
      },
    })
  ).json();
  assert.equal(reg.deviceId, "mac-fixed-device-1");

  const relogin = await (
    await req("POST", "/v1/auth/login", {
      json: {
        username: "alice",
        password: "secret-password-1",
        deviceId: "mac-fixed-device-1",
        deviceName: "Diehao macOS",
        platform: "macos",
      },
    })
  ).json();
  assert.equal(relogin.deviceId, "mac-fixed-device-1");

  // First Android login (stays offline)
  const and1 = await (
    await req("POST", "/v1/auth/login", {
      json: {
        username: "alice",
        password: "secret-password-1",
        deviceName: "Diehao Android",
        platform: "android",
      },
    })
  ).json();

  // Second recent Android login without deviceId keeps both recent Android devices (only >7d offline cleaned)
  const and2 = await (
    await req("POST", "/v1/auth/login", {
      json: {
        username: "alice",
        password: "secret-password-1",
        deviceName: "Diehao Android",
        platform: "android",
      },
    })
  ).json();
  assert.notEqual(and1.deviceId, and2.deviceId);

  // If Android 2 has an active WS connection, another Android with same name is NOT deleted
  await openWs(and2.accessToken);
  const and3 = await (
    await req("POST", "/v1/auth/login", {
      json: {
        username: "alice",
        password: "secret-password-1",
        deviceId: "android-second-phone",
        deviceName: "Diehao Android",
        platform: "android",
      },
    })
  ).json();
  assert.equal(and3.deviceId, "android-second-phone");

  const devs = await (await req("GET", "/v1/auth/devices", { token: relogin.accessToken })).json();
  assert.equal(devs.devices.length, 4);
});
