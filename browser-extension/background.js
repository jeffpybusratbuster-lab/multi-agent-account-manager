importScripts("cdp_engine.js");

const DEFAULT_CONFIG = {
  port: 17865,
  token: "",
};

const STORAGE_CONFIG_KEY = "diehao_bridge_config";
const AUTO_RELOAD_KEY = "diehao_ext_auto_reload";
const DISMISSED_UPDATE_KEY = "diehao_ext_dismissed_ver";
const PANEL_LANG_KEY = "diehao_panel_lang";
const KEEPALIVE_ALARM = "diehao-bridge-keepalive";
const DNR_RULE_IDS = [101, 102, 103];

let currentLang = (chrome.i18n?.getUILanguage?.() || navigator.language || "")
  .toLowerCase()
  .startsWith("zh")
  ? "zh"
  : "en";

function trBg(zh, en) {
  return currentLang === "en" ? en : zh;
}

void chrome.storage.local
  .get(PANEL_LANG_KEY)
  .then((res) => {
    const l = res?.[PANEL_LANG_KEY];
    if (l === "zh" || l === "en") {
      currentLang = l;
    }
  })
  .catch(() => {});

chrome.storage?.onChanged?.addListener((changes, areaName) => {
  if (areaName !== "local") return;
  const nextLang = changes?.[PANEL_LANG_KEY]?.newValue;
  if (nextLang === "zh" || nextLang === "en") {
    currentLang = nextLang;
  }
});

let ws = null;
let connectSeq = 0;
let reconnectTimer = null;
let reconnectAttempt = 0;
let connectionStatus = "disconnected"; // disconnected | connecting | authenticating | connected | auth_failed
let lastError = "";
let currentConfig = { ...DEFAULT_CONFIG };
let accounts = [];
let activeTask = null;
let activeEngine = "";
let extensionUpdate = null;
let pendingReloadTimer = null;
let updatedBannerTimer = null;
let activeAgentTabId = null;
let takeoverPaused = false;
let controlledTabIds = new Set();
let dnrSyncQueue = Promise.resolve();
const cancelledTaskIds = new Set();
const pendingNoteRpc = new Map();

function callNoteRpc(payload, timeoutMs = 12000) {
  if (connectionStatus !== "connected") {
    return Promise.reject(
      new Error(trBg("尚未连接到本地叠号桌面端", "Not connected to Diehao Desktop"))
    );
  }
  const requestId = `note_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pendingNoteRpc.delete(requestId);
      reject(new Error(trBg("请求叠号笔记本超时", "Notebook request timed out")));
    }, timeoutMs);
    pendingNoteRpc.set(requestId, { resolve, reject, timer });
    if (!sendWs({ ...payload, requestId })) {
      clearTimeout(timer);
      pendingNoteRpc.delete(requestId);
      reject(new Error(trBg("WebSocket 未连接", "WebSocket not connected")));
    }
  });
}

function resolveNoteRpc(msg) {
  const rid = msg?.requestId;
  if (!rid || !pendingNoteRpc.has(rid)) return false;
  const entry = pendingNoteRpc.get(rid);
  pendingNoteRpc.delete(rid);
  clearTimeout(entry.timer);
  entry.resolve(msg);
  return true;
}

function markTaskCancelled(taskId) {
  if (!taskId) return;
  cancelledTaskIds.add(taskId);
  while (cancelledTaskIds.size > 20) {
    const oldest = cancelledTaskIds.values().next().value;
    cancelledTaskIds.delete(oldest);
  }
}

chrome.sidePanel?.setPanelBehavior?.({ openPanelOnActionClick: true }).catch(() => {});

function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function loadConfig() {
  try {
    const res = await chrome.storage.local.get(STORAGE_CONFIG_KEY);
    const saved = res?.[STORAGE_CONFIG_KEY];
    if (saved && typeof saved === "object") {
      currentConfig = {
        port: Number(saved.port) >= 1024 && Number(saved.port) <= 65535 ? Number(saved.port) : 17865,
        token: typeof saved.token === "string" ? saved.token.trim() : "",
      };
    }
  } catch {
    currentConfig = { ...DEFAULT_CONFIG };
  }
  return currentConfig;
}

async function saveConfig(next) {
  const port = Number(next?.port);
  currentConfig = {
    port: Number.isInteger(port) && port >= 1024 && port <= 65535 ? port : 17865,
    token: typeof next?.token === "string" ? next.token.trim() : "",
  };
  await chrome.storage.local.set({ [STORAGE_CONFIG_KEY]: currentConfig });
  return currentConfig;
}

function broadcastToUi(payload) {
  chrome.runtime.sendMessage(payload).catch(() => {});
}

function getCurrentExtensionVersion() {
  return String(chrome.runtime.getManifest?.()?.version || "0.2.0").trim();
}

function compareSemver(a, b) {
  const pa = String(a || "")
    .trim()
    .split(".")
    .map((x) => Number.parseInt(x, 10) || 0);
  const pb = String(b || "")
    .trim()
    .split(".")
    .map((x) => Number.parseInt(x, 10) || 0);
  const len = Math.max(pa.length, pb.length);
  for (let i = 0; i < len; i += 1) {
    const da = pa[i] || 0;
    const db = pb[i] || 0;
    if (da > db) return 1;
    if (da < db) return -1;
  }
  return 0;
}

function isTaskBusy() {
  return Boolean(
    activeTask &&
      (activeTask.status === "running" ||
        activeTask.status === "waiting_approval" ||
        activeTask.status === "waiting_user")
  );
}

async function performExtensionReload(targetVersion, currentVersion, manual = false) {
  if (pendingReloadTimer) {
    clearTimeout(pendingReloadTimer);
    pendingReloadTimer = null;
  }
  try {
    if (manual) {
      await chrome.storage.local.remove([AUTO_RELOAD_KEY, DISMISSED_UPDATE_KEY]);
    } else {
      await chrome.storage.local.remove(DISMISSED_UPDATE_KEY);
    }
    await chrome.storage.local.set({
      [AUTO_RELOAD_KEY]: {
        targetVersion,
        fromVersion: currentVersion,
        attemptedAt: Date.now(),
      },
    });
  } catch {}
  extensionUpdate = {
    status: "reloading",
    currentVersion,
    targetVersion,
  };
  broadcastState();
  if (reconnectTimer) {
    clearTimeout(reconnectTimer);
    reconnectTimer = null;
  }
  setTimeout(() => {
    try {
      if (ws) {
        const prev = ws;
        ws = null;
        prev.close();
      }
    } catch {}
    try {
      chrome.runtime.reload();
    } catch {}
  }, 380);
}

async function handleBundledExtensionVersion(bundledVersion) {
  const target = String(bundledVersion || "").trim();
  if (!target) return;
  const current = getCurrentExtensionVersion();
  let saved = {};
  try {
    saved = await chrome.storage.local.get([AUTO_RELOAD_KEY, DISMISSED_UPDATE_KEY]);
  } catch {}
  const autoReload = saved?.[AUTO_RELOAD_KEY];
  const dismissedVer = saved?.[DISMISSED_UPDATE_KEY];

  if (compareSemver(target, current) <= 0) {
    if (autoReload && autoReload.targetVersion === current) {
      try {
        await chrome.storage.local.remove([AUTO_RELOAD_KEY, DISMISSED_UPDATE_KEY]);
      } catch {}
      extensionUpdate = {
        status: "updated",
        currentVersion: current,
        targetVersion: current,
      };
      broadcastState();
      if (updatedBannerTimer) clearTimeout(updatedBannerTimer);
      updatedBannerTimer = setTimeout(() => {
        updatedBannerTimer = null;
        if (extensionUpdate?.status === "updated") {
          extensionUpdate = null;
          broadcastState();
        }
      }, 6000);
    } else if (extensionUpdate && extensionUpdate.status !== "updated") {
      extensionUpdate = null;
      broadcastState();
    }
    return;
  }

  if (autoReload && autoReload.targetVersion === target) {
    if (dismissedVer === target) {
      extensionUpdate = null;
    } else {
      extensionUpdate = {
        status: "manual_required",
        currentVersion: current,
        targetVersion: target,
      };
    }
    broadcastState();
    return;
  }

  if (!isTaskBusy()) {
    await performExtensionReload(target, current, false);
    return;
  }

  extensionUpdate = {
    status: "pending_idle",
    currentVersion: current,
    targetVersion: target,
  };
  broadcastState();
}

function maybeTriggerPendingReload() {
  if (extensionUpdate?.status !== "pending_idle" || isTaskBusy()) {
    return;
  }
  const target = extensionUpdate.targetVersion;
  const current = extensionUpdate.currentVersion || getCurrentExtensionVersion();
  if (pendingReloadTimer) clearTimeout(pendingReloadTimer);
  pendingReloadTimer = setTimeout(() => {
    pendingReloadTimer = null;
    if (extensionUpdate?.status === "pending_idle" && !isTaskBusy()) {
      void performExtensionReload(target, current, false);
    }
  }, 1500);
}

function broadcastState() {
  broadcastToUi({
    type: "bridge_state",
    connectionStatus,
    lastError,
    config: currentConfig,
    accounts,
    activeTask,
    activeEngine,
    extensionUpdate,
  });
}

function sendWs(msg) {
  if (!ws || ws.readyState !== WebSocket.OPEN) return false;
  try {
    ws.send(JSON.stringify(msg));
    return true;
  } catch {
    return false;
  }
}

function scheduleReconnect() {
  if (reconnectTimer) return;
  if (!currentConfig.token) {
    connectionStatus = "disconnected";
    broadcastState();
    return;
  }
  const waitMs = Math.min(30000, Math.round(3000 * Math.pow(1.6, Math.min(reconnectAttempt, 6))));
  reconnectAttempt += 1;
  reconnectTimer = setTimeout(() => {
    reconnectTimer = null;
    void connectWs();
  }, waitMs);
}

async function probeBridgeHealth(port) {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 1200);
  try {
    const res = await fetch(`http://127.0.0.1:${port}/health`, {
      method: "GET",
      cache: "no-store",
      signal: controller.signal,
    });
    return Boolean(res && res.ok);
  } catch {
    return false;
  } finally {
    clearTimeout(timer);
  }
}

async function connectWs(force = false) {
  if (!force && ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) {
    return;
  }
  const mySeq = ++connectSeq;
  await loadConfig();
  if (mySeq !== connectSeq) return;
  if (reconnectTimer) {
    clearTimeout(reconnectTimer);
    reconnectTimer = null;
  }
  if (!currentConfig.token) {
    if (ws) {
      try {
        ws.close();
      } catch {}
      ws = null;
    }
    connectionStatus = "disconnected";
    lastError = "";
    broadcastState();
    return;
  }
  if (!force && ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) {
    return;
  }
  if (ws) {
    try {
      ws.close();
    } catch {}
    ws = null;
  }

  const reachable = await probeBridgeHealth(currentConfig.port);
  if (mySeq !== connectSeq) return;
  if (!reachable) {
    connectionStatus = "disconnected";
    lastError = "";
    broadcastState();
    scheduleReconnect();
    return;
  }
  if (ws) {
    try {
      ws.close();
    } catch {}
    ws = null;
  }

  connectionStatus = "connecting";
  lastError = "";
  broadcastState();

  const url = `ws://127.0.0.1:${currentConfig.port}/ws`;
  let socket;
  try {
    socket = new WebSocket(url);
  } catch (err) {
    connectionStatus = "disconnected";
    lastError = String(err?.message || err);
    broadcastState();
    scheduleReconnect();
    return;
  }
  ws = socket;

  socket.addEventListener("open", () => {
    if (ws !== socket) return;
    connectionStatus = "authenticating";
    broadcastState();
    sendWs({
      type: "auth",
      token: currentConfig.token,
      extensionVersion: chrome.runtime.getManifest()?.version || "0.2.0",
    });
  });

  socket.addEventListener("message", (event) => {
    if (ws !== socket) return;
    let msg;
    try {
      msg = JSON.parse(String(event.data || ""));
    } catch {
      return;
    }
    void handleServerMessage(msg);
  });

  socket.addEventListener("close", (ev) => {
    if (ws !== socket) return;
    ws = null;
    if (connectionStatus !== "auth_failed") {
      connectionStatus = "disconnected";
    }
    for (const entry of pendingNoteRpc.values()) {
      clearTimeout(entry.timer);
      entry.reject(
        new Error(trBg("与叠号桌面端的连接已断开", "Disconnected from Diehao Desktop"))
      );
    }
    pendingNoteRpc.clear();
    if (
      activeTask &&
      (activeTask.status === "running" ||
        activeTask.status === "waiting_approval" ||
        activeTask.status === "waiting_user")
    ) {
      activeTask = {
        ...activeTask,
        status: "error",
        pendingApproval: null,
        pendingUserPrompt: null,
        error:
          ev?.reason ||
          trBg("与叠号桌面端的连接已断开", "Disconnected from Diehao Desktop"),
      };
    }
    void cleanupAutomationSession();
    broadcastState();
    if (connectionStatus !== "auth_failed") {
      scheduleReconnect();
    }
  });

  socket.addEventListener("error", () => {
    if (ws !== socket) return;
    if (connectionStatus === "connecting") {
      lastError = trBg("无法连接到本地叠号桌面端", "Unable to connect to Diehao Desktop");
    }
  });
}

async function resolveTargetTab(preferredTabId) {
  if (typeof preferredTabId === "number") {
    try {
      const tab = await chrome.tabs.get(preferredTabId);
      if (tab && tab.id) return tab;
    } catch {}
  }
  if (typeof activeAgentTabId === "number") {
    try {
      const tab = await chrome.tabs.get(activeAgentTabId);
      if (tab && tab.id) return tab;
    } catch {}
  }
  const tabs = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
  if (tabs && tabs[0]) return tabs[0];
  const anyTabs = await chrome.tabs.query({ active: true });
  return anyTabs[0] || null;
}

function isScriptableUrl(url) {
  return typeof url === "string" && (url.startsWith("http://") || url.startsWith("https://"));
}

function syncManagedTabNetworkGuard() {
  if (!chrome.declarativeNetRequest?.updateSessionRules) return Promise.resolve();
  const tabIds = Array.from(controlledTabIds).filter((id) => Number.isInteger(id) && id > 0);
  dnrSyncQueue = dnrSyncQueue.then(async () => {
    const port = Number(currentConfig.port) || 17865;
    const addRules =
      tabIds.length === 0
        ? []
        : [
            {
              id: 101,
              priority: 1,
              action: { type: "block" },
              condition: {
                tabIds,
                regexFilter: "^https?://(localhost|127\\.0\\.0\\.1|0\\.0\\.0\\.0|\\[::1\\]):9222([/?#]|$)",
                resourceTypes: ["main_frame", "sub_frame"],
              },
            },
            {
              id: 102,
              priority: 1,
              action: { type: "block" },
              condition: {
                tabIds,
                regexFilter: `^https?://(localhost|127\\.0\\.0\\.1|0\\.0\\.0\\.0|\\[::1\\]):${port}([/?#]|$)`,
                resourceTypes: ["main_frame", "sub_frame"],
              },
            },
            {
              id: 103,
              priority: 1,
              action: { type: "block" },
              condition: {
                tabIds,
                regexFilter: "^https?://169\\.254\\.169\\.254([/?#]|$)",
                resourceTypes: ["main_frame", "sub_frame"],
              },
            },
          ];
    try {
      await chrome.declarativeNetRequest.updateSessionRules({
        removeRuleIds: DNR_RULE_IDS,
        addRules,
      });
    } catch {}
  });
  return dnrSyncQueue;
}

function trackControlledTab(tabId) {
  if (typeof tabId !== "number") return;
  controlledTabIds.add(tabId);
  void syncManagedTabNetworkGuard();
}

async function syncTabOverlay(tabId, stateOpts) {
  if (typeof tabId !== "number") return;
  try {
    const tab = await chrome.tabs.get(tabId);
    if (!tab || !isScriptableUrl(tab.url || "")) return;
    await chrome.scripting.executeScript({
      target: { tabId },
      files: ["takeover_overlay.js"],
    });
    await chrome.scripting.executeScript({
      target: { tabId },
      func: (opts) => window.__diehaoOverlay?.show(opts),
      args: [{ ...stateOpts, lang: stateOpts?.lang || currentLang }],
    });
  } catch {}
}

async function hideTabOverlay(tabId) {
  if (typeof tabId !== "number") return;
  try {
    await chrome.scripting.executeScript({
      target: { tabId },
      func: () => window.__diehaoOverlay?.hide(),
    });
  } catch {}
}

async function cleanupAutomationSession() {
  const ids = Array.from(controlledTabIds);
  controlledTabIds.clear();
  activeAgentTabId = null;
  takeoverPaused = false;
  activeEngine = "";
  await Promise.allSettled([
    self.DiehaoCdpEngine ? self.DiehaoCdpEngine.detachAll() : Promise.resolve(),
    syncManagedTabNetworkGuard(),
    ...ids.map((id) => hideTabOverlay(id)),
  ]);
}

function currentOverlayLabel(actionDetail) {
  const acc = (accounts || []).find(
    (a) => activeTask && a.providerId === activeTask.providerId && a.uuid === activeTask.accountUuid
  );
  const who = acc ? acc.alias : "AI";
  const engineTag = activeEngine === "cdp" ? "CDP" : "DOM";
  return actionDetail
    ? trBg(`叠号 (${engineTag}) · ${who}：${actionDetail}`, `Diehao (${engineTag}) · ${who}: ${actionDetail}`)
    : trBg(`叠号 (${engineTag}) · ${who} 正在操控页面…`, `Diehao (${engineTag}) · ${who} controlling page…`);
}

chrome.webNavigation?.onCommitted?.addListener((details) => {
  if (details.frameId !== 0) return;
  if (!activeTask || activeTask.mode !== "agent") return;
  const st = activeTask.status;
  if (st !== "running" && st !== "waiting_user" && st !== "waiting_approval") return;
  if (!controlledTabIds.has(details.tabId) || !isScriptableUrl(details.url || "")) return;
  void syncTabOverlay(details.tabId, {
    mode: takeoverPaused || st === "waiting_user" ? "takeover" : "running",
    label:
      takeoverPaused || st === "waiting_user"
        ? trBg("已暂停 AI · 人工接管中，操作完成后点恢复", "AI Paused · Manual takeover active")
        : currentOverlayLabel(trBg("页面导航加载中…", "Navigating…")),
  });
});

chrome.tabs?.onRemoved?.addListener((tabId) => {
  if (controlledTabIds.delete(tabId)) {
    void syncManagedTabNetworkGuard();
  }
  if (activeAgentTabId === tabId) {
    activeAgentTabId = null;
  }
});

async function collectDomSnapshot(tab, opts = {}) {
  await chrome.scripting.executeScript({
    target: { tabId: tab.id },
    files: ["content_bridge.js"],
  });

  const execRes = await chrome.scripting.executeScript({
    target: { tabId: tab.id },
    func: (options) => window.__diehaoBridge?.collectSnapshot(options),
    args: [{ maxTextChars: opts.maxTextChars || 6000, maxElements: opts.maxElements || 80 }],
  });

  const snapshot = execRes?.[0]?.result;
  if (!snapshot) {
    throw new Error(trBg("未能提取当前页面内容", "Failed to extract page content"));
  }

  let screenshotBase64 = null;
  let screenshotMime = null;
  if (opts.includeScreenshot) {
    try {
      await chrome.scripting.executeScript({
        target: { tabId: tab.id },
        func: () => window.__diehaoBridge?.setRedaction?.(true),
      });
      await delay(40);
      const dataUrl = await chrome.tabs.captureVisibleTab(tab.windowId, {
        format: "jpeg",
        quality: 68,
      });
      if (typeof dataUrl === "string" && dataUrl.startsWith("data:")) {
        const comma = dataUrl.indexOf(",");
        if (comma > 0) {
          screenshotMime = "image/jpeg";
          screenshotBase64 = dataUrl.slice(comma + 1);
        }
      }
    } catch {
      // Ignore screenshot failure on restricted/occluded windows
    } finally {
      await chrome.scripting
        .executeScript({
          target: { tabId: tab.id },
          func: () => window.__diehaoBridge?.setRedaction?.(false),
        })
        .catch(() => {});
    }
  }

  return {
    engine: "dom",
    ...snapshot,
    screenshotBase64,
    screenshotMime,
  };
}

async function collectTabSnapshot(tabId, opts = {}) {
  const tab = await resolveTargetTab(tabId);
  if (!tab || !tab.id) {
    throw new Error(trBg("未找到可读取的浏览器标签页", "No readable browser tab found"));
  }
  if (!isScriptableUrl(tab.url || "")) {
    throw new Error(
      trBg(
        `当前页面不支持读取或操作 (${tab.url || "restricted"})`,
        `This page does not allow reading or automation (${tab.url || "restricted"})`
      )
    );
  }

  const preferCdp = Boolean(opts.preferCdp) && !takeoverPaused;
  let snapshot = null;
  if (preferCdp && self.DiehaoCdpEngine) {
    try {
      snapshot = await self.DiehaoCdpEngine.collectSnapshotCdp(tab.id, opts);
    } catch {
      snapshot = null;
    }
  }
  if (!snapshot) {
    snapshot = await collectDomSnapshot(tab, opts);
  }

  if (opts.updateGlobalEngine !== false) {
    activeEngine = snapshot.engine || "dom";
  }
  if (preferCdp) {
    activeAgentTabId = tab.id;
    trackControlledTab(tab.id);
    void syncTabOverlay(tab.id, {
      mode: "running",
      label: currentOverlayLabel(),
    });
  }

  const allTabs = await chrome.tabs.query({ windowId: tab.windowId });
  const tabsSummary = allTabs.slice(0, 12).map((t) => ({
    id: t.id,
    title: t.title || "",
    url: t.url || "",
    active: Boolean(t.active),
  }));

  broadcastState();

  return {
    tabId: tab.id,
    ...snapshot,
    tabs: tabsSummary,
  };
}

async function waitForTabLoad(tabId, timeoutMs = 8000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const t = await chrome.tabs.get(tabId);
      if (t.status === "complete") return;
    } catch {
      return;
    }
    await delay(250);
  }
}

async function executeBrowserAction(tabId, action, opts = {}) {
  const kind = String(action?.type || "");
  const includeScreenshot = Boolean(opts.includeScreenshot);
  const preferCdp = opts.preferCdp !== false && !takeoverPaused;

  if (kind === "observe") {
    const snap = await collectTabSnapshot(tabId, { includeScreenshot, preferCdp });
    return { ok: true, detail: "observed", snapshot: snap };
  }

  if (kind === "wait") {
    const ms = Math.max(200, Math.min(8000, Number(action?.ms || 1500)));
    await delay(ms);
    const snap = await collectTabSnapshot(tabId, { includeScreenshot, preferCdp });
    return { ok: true, detail: `waited ${ms}ms`, snapshot: snap };
  }

  if (kind === "open_tab") {
    const targetUrl = String(action?.url || "").trim();
    if (!isScriptableUrl(targetUrl)) {
      return { ok: false, error: trBg("仅允许打开 http/https 链接", "Only http/https URLs are allowed") };
    }
    const cur = await resolveTargetTab(tabId);
    const created = await chrome.tabs.create({
      url: targetUrl,
      active: true,
      windowId: cur?.windowId,
    });
    if (created?.id) {
      activeAgentTabId = created.id;
      trackControlledTab(created.id);
      await waitForTabLoad(created.id, 9000);
      await delay(300);
      const snap = await collectTabSnapshot(created.id, { includeScreenshot, preferCdp });
      return { ok: true, detail: `opened tab ${created.id}`, snapshot: snap };
    }
    return { ok: false, error: trBg("打开新标签页失败", "Failed to open new tab") };
  }

  if (kind === "switch_tab") {
    const targetId = Number(action?.tabId ?? action?.tab_id);
    if (!Number.isInteger(targetId)) {
      return { ok: false, error: trBg("无效的标签页 ID", "Invalid tab ID") };
    }
    const cur = await resolveTargetTab(tabId);
    const targetTab = await chrome.tabs.get(targetId).catch(() => null);
    if (!targetTab) {
      return { ok: false, error: trBg("目标标签页不存在或已关闭", "Target tab does not exist or was closed") };
    }
    if (
      cur &&
      targetTab.windowId !== cur.windowId &&
      !controlledTabIds.has(targetId)
    ) {
      return { ok: false, error: trBg("不允许切换到未授权窗口的标签页", "Cannot switch to a tab in an unauthorized window") };
    }
    await chrome.tabs.update(targetId, { active: true });
    activeAgentTabId = targetId;
    await delay(250);
    const snap = await collectTabSnapshot(targetId, { includeScreenshot, preferCdp });
    return { ok: true, detail: `switched to tab ${targetId}`, snapshot: snap };
  }

  const tab = await resolveTargetTab(tabId);
  if (!tab || !tab.id) {
    return { ok: false, error: trBg("未找到当前活动标签页", "No active browser tab found") };
  }

  if (kind === "navigate") {
    const targetUrl = String(action?.url || "").trim();
    if (!isScriptableUrl(targetUrl)) {
      return { ok: false, error: trBg("仅允许导航到 http/https 网页", "Only http/https URLs are allowed") };
    }
    trackControlledTab(tab.id);
    await chrome.tabs.update(tab.id, { url: targetUrl });
    await waitForTabLoad(tab.id, 9000);
    await delay(350);
    const snap = await collectTabSnapshot(tab.id, { includeScreenshot, preferCdp });
    return { ok: true, detail: `navigated to ${targetUrl}`, snapshot: snap };
  }

  if (kind === "go_back") {
    await chrome.tabs.goBack(tab.id).catch(() => {});
    await delay(600);
    const snap = await collectTabSnapshot(tab.id, { includeScreenshot, preferCdp });
    return { ok: true, detail: "went back", snapshot: snap };
  }

  if (!isScriptableUrl(tab.url || "")) {
    return { ok: false, error: trBg("当前页面不支持执行页面操作", "Actions are not supported on this page") };
  }

  void syncTabOverlay(tab.id, {
    mode: "running",
    label: currentOverlayLabel(`${kind} ${action?.elementId || action?.key || ""}`.trim()),
  });

  let actRes = null;
  const usesElementId = Boolean(action?.elementId || action?.element_id);
  const cdpActive =
    preferCdp &&
    self.DiehaoCdpEngine &&
    (activeEngine === "cdp" || self.DiehaoCdpEngine.isAttached(tab.id));
  if (cdpActive) {
    try {
      actRes = await self.DiehaoCdpEngine.performActionCdp(tab.id, action);
    } catch (err) {
      actRes = usesElementId ? { ok: false, error: String(err?.message || err) } : null;
    }
  }

  if (!actRes && !(cdpActive && usesElementId)) {
    await chrome.scripting.executeScript({
      target: { tabId: tab.id },
      files: ["content_bridge.js"],
    });
    const resList = await chrome.scripting.executeScript({
      target: { tabId: tab.id },
      func: (act) => window.__diehaoBridge?.performAction(act),
      args: [action],
    });
    actRes = resList?.[0]?.result || { ok: false, error: trBg("页面脚本未返回结果", "Page script returned no result") };
  }
  if (!actRes) {
    actRes = { ok: false, error: trBg("CDP 元素操作未能完成，请重试或重新读取页面", "CDP action did not complete; retry or refresh snapshot") };
  }

  await delay(kind === "click" || action?.pressEnter ? 650 : 250);

  let snap = null;
  try {
    snap = await collectTabSnapshot(tab.id, { includeScreenshot, preferCdp });
  } catch {
    await delay(800);
    try {
      snap = await collectTabSnapshot(tab.id, { includeScreenshot, preferCdp });
    } catch {}
  }

  return {
    ok: Boolean(actRes.ok),
    detail: actRes.detail || "",
    error: actRes.error || null,
    snapshot: snap,
  };
}

async function triggerUserTakeover() {
  if (!activeTask || activeTask.mode !== "agent") return;
  if (activeTask.status !== "running" && activeTask.status !== "waiting_approval") return;

  takeoverPaused = true;
  if (typeof activeAgentTabId === "number" && self.DiehaoCdpEngine) {
    await self.DiehaoCdpEngine.detach(activeAgentTabId);
  }
  activeTask = {
    ...activeTask,
    status: "waiting_user",
    pendingApproval: null,
    pendingUserPrompt: trBg(
      "已切换为人工接管。请直接在网页完成登录/验证或操作，完成后点击「继续执行」。",
      "Switched to manual takeover. Complete sign-in, CAPTCHA, or steps in the page, then click Continue."
    ),
  };
  broadcastState();
  if (typeof activeAgentTabId === "number") {
    void syncTabOverlay(activeAgentTabId, {
      mode: "takeover",
      label: trBg(
        "已暂停 AI · 人工接管中，操作完成后点「交还 AI 继续」",
        "AI Paused · Manual takeover active — click Hand Back when done"
      ),
    });
  }
  sendWs({
    type: "user_takeover",
    taskId: activeTask.taskId,
  });
}

async function resumeFromUserStep(note = "") {
  if (!activeTask) return;
  takeoverPaused = false;
  activeTask = {
    ...activeTask,
    status: "running",
    pendingUserPrompt: null,
  };
  broadcastState();
  if (typeof activeAgentTabId === "number") {
    void syncTabOverlay(activeAgentTabId, {
      mode: "running",
      label: currentOverlayLabel(trBg("恢复执行中…", "Resuming…")),
    });
  }
  sendWs({
    type: "resume_user_step",
    taskId: activeTask.taskId,
    note: note || "",
  });
}

async function cancelCurrentTask() {
  if (activeTask && activeTask.taskId) {
    const tid = activeTask.taskId;
    markTaskCancelled(tid);
    activeTask = {
      ...activeTask,
      status: "cancelled",
      pendingApproval: null,
      pendingUserPrompt: null,
    };
    sendWs({ type: "cancel_task", taskId: tid });
    broadcastState();
  }
  await cleanupAutomationSession();
  maybeTriggerPendingReload();
}

async function handleServerMessage(msg) {
  const type = msg?.type;
  if (type === "auth_ok") {
    reconnectAttempt = 0;
    connectionStatus = "connected";
    lastError = "";
    accounts = Array.isArray(msg.accounts) ? msg.accounts : [];
    broadcastState();
    if (msg.bundledExtensionVersion) {
      void handleBundledExtensionVersion(msg.bundledExtensionVersion);
    }
    return;
  }
  if (type === "auth_error") {
    connectionStatus = "auth_failed";
    lastError = msg.error || trBg("密钥校验失败", "Invalid pair token");
    broadcastState();
    return;
  }
  if (type === "accounts_list") {
    accounts = Array.isArray(msg.accounts) ? msg.accounts : [];
    broadcastState();
    return;
  }
  if (type === "pong") {
    return;
  }
  if (type === "note_saved" || type === "notes_list" || type === "note_action_updated") {
    resolveNoteRpc(msg);
    return;
  }

  if (type === "request_snapshot") {
    const requestId = msg.requestId;
    const reqTaskId = msg.taskId;
    if (
      (reqTaskId && cancelledTaskIds.has(reqTaskId)) ||
      (reqTaskId && (!activeTask || activeTask.taskId !== reqTaskId || activeTask.status === "cancelled"))
    ) {
      sendWs({
        type: "snapshot_result",
        requestId,
        ok: false,
        error: trBg("任务已取消", "Task cancelled"),
      });
      return;
    }
    try {
      const preferCdp = Boolean(activeTask && activeTask.mode === "agent");
      const snap = await collectTabSnapshot(msg.tabId, {
        includeScreenshot: Boolean(msg.includeScreenshot),
        preferCdp,
      });
      if (reqTaskId && cancelledTaskIds.has(reqTaskId)) {
        await cleanupAutomationSession();
        sendWs({ type: "snapshot_result", requestId, ok: false, error: trBg("任务已取消", "Task cancelled") });
        return;
      }
      sendWs({ type: "snapshot_result", requestId, ok: true, snapshot: snap });
    } catch (err) {
      sendWs({
        type: "snapshot_result",
        requestId,
        ok: false,
        error: String(err?.message || err),
      });
    }
    return;
  }

  if (type === "execute_action") {
    const requestId = msg.requestId;
    const reqTaskId = msg.taskId;
    if (
      (reqTaskId && cancelledTaskIds.has(reqTaskId)) ||
      !activeTask ||
      activeTask.mode !== "agent" ||
      activeTask.status === "cancelled" ||
      (reqTaskId && activeTask.taskId !== reqTaskId)
    ) {
      sendWs({
        type: "action_result",
        requestId,
        ok: false,
        error: trBg("任务已取消", "Task cancelled"),
      });
      return;
    }
    try {
      const result = await executeBrowserAction(msg.tabId, msg.action, {
        includeScreenshot: Boolean(msg.includeScreenshot),
        preferCdp: true,
      });
      if (reqTaskId && cancelledTaskIds.has(reqTaskId)) {
        await cleanupAutomationSession();
        sendWs({ type: "action_result", requestId, ok: false, error: trBg("任务已取消", "Task cancelled") });
        return;
      }
      sendWs({ type: "action_result", requestId, ...result });
    } catch (err) {
      sendWs({
        type: "action_result",
        requestId,
        ok: false,
        error: String(err?.message || err),
      });
    }
    return;
  }

  if (msg.taskId && cancelledTaskIds.has(msg.taskId)) {
    return;
  }

  if (type === "task_stream") {
    if (activeTask && activeTask.taskId === msg.taskId) {
      activeTask = { ...activeTask, streamText: msg.text || "" };
      broadcastToUi({ type: "task_event", event: msg, activeTask, activeEngine });
    }
    return;
  }

  if (type === "task_step") {
    if (activeTask && activeTask.taskId === msg.taskId) {
      const steps = Array.isArray(activeTask.steps) ? [...activeTask.steps] : [];
      steps.push(msg.step);
      activeTask = {
        ...activeTask,
        steps,
        pendingApproval: null,
        pendingUserPrompt: null,
      };
      broadcastToUi({ type: "task_event", event: msg, activeTask, activeEngine });
    }
    return;
  }

  if (type === "approval_request") {
    if (activeTask && activeTask.taskId === msg.taskId) {
      activeTask = {
        ...activeTask,
        status: "waiting_approval",
        pendingApproval: msg.approval,
      };
      if (typeof activeAgentTabId === "number") {
        void syncTabOverlay(activeAgentTabId, {
          mode: "takeover",
          label: trBg(
            `高危操作待确认：${msg.approval?.actionLabel || ""}`,
            `Approval needed: ${msg.approval?.actionLabel || ""}`
          ),
        });
      }
      broadcastToUi({ type: "task_event", event: msg, activeTask, activeEngine });
    }
    return;
  }

  if (type === "user_intervention_required") {
    if (activeTask && activeTask.taskId === msg.taskId) {
      takeoverPaused = true;
      if (typeof activeAgentTabId === "number" && self.DiehaoCdpEngine) {
        await self.DiehaoCdpEngine.detach(activeAgentTabId);
      }
      activeTask = {
        ...activeTask,
        status: "waiting_user",
        pendingUserPrompt:
          msg.message ||
          trBg(
            "请在浏览器完成当前操作后点击继续。",
            "Complete the step in the browser and click Continue."
          ),
      };
      if (typeof activeAgentTabId === "number") {
        void syncTabOverlay(activeAgentTabId, {
          mode: "takeover",
          label: trBg(
            "已暂停 AI · 人工接管中，操作完成后点「交还 AI 继续」",
            "AI Paused · Manual takeover active — click Hand Back when done"
          ),
        });
      }
      broadcastToUi({ type: "task_event", event: msg, activeTask, activeEngine });
    }
    return;
  }

  if (type === "task_done") {
    if (activeTask && activeTask.taskId === msg.taskId) {
      activeTask = {
        ...activeTask,
        status: "done",
        finalText: msg.text || activeTask.streamText || "",
        noteActions: Array.isArray(msg.noteActions) ? msg.noteActions : [],
        pendingApproval: null,
        pendingUserPrompt: null,
      };
      await cleanupAutomationSession();
      broadcastToUi({ type: "task_event", event: msg, activeTask, activeEngine });
      maybeTriggerPendingReload();
    }
    return;
  }

  if (type === "task_error") {
    if (activeTask && activeTask.taskId === msg.taskId) {
      activeTask = {
        ...activeTask,
        status: msg.cancelled ? "cancelled" : "error",
        error: msg.error || trBg("执行失败", "Execution failed"),
        pendingApproval: null,
        pendingUserPrompt: null,
      };
      await cleanupAutomationSession();
      broadcastToUi({ type: "task_event", event: msg, activeTask, activeEngine });
      maybeTriggerPendingReload();
    }
  }
}

chrome.runtime.onMessage.addListener((message, sender, sendResponse) => {
  if (sender?.id && sender.id !== chrome.runtime.id) {
    return false;
  }
  const kind = message?.type;
  const isOverlayAction =
    kind === "overlay_takeover" || kind === "overlay_resume" || kind === "overlay_stop";
  if (isOverlayAction) {
    const tabId = sender?.tab?.id;
    if (typeof tabId !== "number" || !controlledTabIds.has(tabId)) {
      sendResponse({ ok: false, error: "Forbidden" });
      return false;
    }
  } else if (sender?.tab) {
    sendResponse({ ok: false, error: "Forbidden" });
    return false;
  }
  if (kind === "get_state") {
    void loadConfig().then((cfg) => {
      sendResponse({
        connectionStatus,
        lastError,
        config: cfg,
        accounts,
        activeTask,
        activeEngine,
        extensionUpdate,
      });
    });
    return true;
  }

  if (kind === "trigger_extension_reload") {
    const target = extensionUpdate?.targetVersion || getCurrentExtensionVersion();
    const current = getCurrentExtensionVersion();
    void performExtensionReload(target, current, true);
    sendResponse({ ok: true });
    return false;
  }

  if (kind === "dismiss_extension_update") {
    const target = extensionUpdate?.targetVersion;
    extensionUpdate = null;
    if (target) {
      void chrome.storage.local.set({ [DISMISSED_UPDATE_KEY]: target }).catch(() => {});
    }
    broadcastState();
    sendResponse({ ok: true });
    return false;
  }

  if (kind === "save_config") {
    void saveConfig(message.config).then(async (cfg) => {
      reconnectAttempt = 0;
      connectionStatus = "disconnected";
      await connectWs(true);
      sendResponse({ ok: true, config: cfg, connectionStatus });
    });
    return true;
  }

  if (kind === "refresh_accounts") {
    if (connectionStatus === "connected") {
      sendWs({ type: "list_accounts" });
    } else {
      void connectWs(true);
    }
    sendResponse({ ok: true });
    return false;
  }

  if (kind === "start_task") {
    if (connectionStatus !== "connected") {
      sendResponse({
        ok: false,
        error: trBg("尚未连接到本地叠号桌面端", "Not connected to Diehao Desktop"),
      });
      return false;
    }
    if (
      activeTask &&
      (activeTask.status === "running" ||
        activeTask.status === "waiting_approval" ||
        activeTask.status === "waiting_user")
    ) {
      sendResponse({
        ok: false,
        error: trBg("当前已有执行中的任务，请等待完成或先停止", "Another task is running; wait or stop it first"),
      });
      return false;
    }
    const taskId = `task_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
    void (async () => {
      await cleanupAutomationSession();
      const tab = await resolveTargetTab();
      let initialSnapshot = null;
      if (message.mode === "chat" && message.includePageContext) {
        try {
          initialSnapshot = await collectTabSnapshot(tab?.id, {
            includeScreenshot: Boolean(message.includeScreenshot),
            preferCdp: false,
          });
        } catch (err) {
          sendResponse({ ok: false, error: String(err?.message || err) });
          return;
        }
      }
      activeTask = {
        taskId,
        mode: message.mode,
        providerId: message.providerId,
        accountUuid: message.accountUuid,
        prompt: message.prompt,
        status: "running",
        streamText: "",
        finalText: "",
        steps: [],
        error: null,
        pendingApproval: null,
        pendingUserPrompt: null,
      };
      if (message.mode === "agent" && tab?.id) {
        activeAgentTabId = tab.id;
      }
      broadcastState();

      if (message.mode === "chat") {
        sendWs({
          type: "start_chat",
          taskId,
          providerId: message.providerId,
          accountUuid: message.accountUuid,
          prompt: message.prompt,
          history: Array.isArray(message.history) ? message.history : [],
          pageSnapshot: initialSnapshot,
        });
      } else {
        sendWs({
          type: "start_agent_task",
          taskId,
          providerId: message.providerId,
          accountUuid: message.accountUuid,
          goal: message.prompt,
          tabId: tab?.id || null,
          includeScreenshot: Boolean(message.includeScreenshot),
        });
      }
      sendResponse({ ok: true, taskId });
    })();
    return true;
  }

  if (kind === "cancel_task" || kind === "overlay_stop") {
    void cancelCurrentTask();
    sendResponse({ ok: true });
    return false;
  }

  if (kind === "user_takeover" || kind === "overlay_takeover") {
    void triggerUserTakeover();
    sendResponse({ ok: true });
    return false;
  }

  if (kind === "overlay_resume") {
    void resumeFromUserStep("");
    sendResponse({ ok: true });
    return false;
  }

  if (kind === "approval_decision") {
    if (activeTask && activeTask.taskId === message.taskId) {
      activeTask = {
        ...activeTask,
        status: message.approved ? "running" : activeTask.status,
        pendingApproval: null,
      };
      if (message.approved && typeof activeAgentTabId === "number") {
        void syncTabOverlay(activeAgentTabId, {
          mode: "running",
          label: currentOverlayLabel(trBg("已允许，继续执行…", "Approved, continuing…")),
        });
      }
      broadcastState();
      sendWs({
        type: "approval_decision",
        taskId: message.taskId,
        approvalId: message.approvalId,
        approved: Boolean(message.approved),
      });
    }
    sendResponse({ ok: true });
    return false;
  }

  if (kind === "resume_user_step") {
    if (activeTask && activeTask.taskId === message.taskId) {
      void resumeFromUserStep(message.note || "");
    }
    sendResponse({ ok: true });
    return false;
  }

  if (kind === "list_notes") {
    void (async () => {
      try {
        const res = await callNoteRpc({ type: "list_notes" });
        const tabs = await chrome.tabs.query({ active: true, currentWindow: true });
        const tab = tabs[0] || (await resolveTargetTab());
        sendResponse({
          ok: true,
          notes: Array.isArray(res.notes) ? res.notes : [],
          currentTabTitle: tab?.title || "",
          currentTabUrl: tab?.url || "",
        });
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  if (kind === "clip_page_to_note") {
    void (async () => {
      try {
        const tabs = await chrome.tabs.query({ active: true, currentWindow: true });
        const tab = tabs[0] || (await resolveTargetTab());
        const snap = await collectTabSnapshot(tab?.id, {
          maxTextChars: 12000,
          maxElements: 10,
          preferCdp: false,
          updateGlobalEngine: false,
        });
        const sel = String(snap.selection || "").trim();
        const scope = String(message.scope || "auto");
        const bodyText =
          scope === "selection"
            ? sel || String(snap.text || "").trim()
            : scope === "page"
            ? String(snap.text || "").trim()
            : sel || String(snap.text || "").trim();
        if (!bodyText) {
          sendResponse({
            ok: false,
            error: trBg("当前网页未能提取到有效正文", "Could not extract readable text from this page"),
          });
          return;
        }
        const customTitle = String(message.title || "").trim();
        const noteTitle = customTitle || snap.title || snap.url || trBg("网页剪藏", "Web Clip");
        const contentMd = `${bodyText}\n\n---\n${trBg("来源", "Source")}: [${snap.title || snap.url}](${snap.url})`;
        const isAppend = message.mode === "append" && Boolean(message.noteId);
        const res = await callNoteRpc({
          type: "save_note",
          noteId: isAppend ? message.noteId : null,
          title: noteTitle,
          content: contentMd,
          tags: [trBg("网页剪藏", "Web Clip")],
          append: isAppend,
          sourceLabel: trBg(
            `浏览器 · ${String(snap.title || "").slice(0, 28) || "剪藏"}`,
            `Browser · ${String(snap.title || "").slice(0, 28) || "Clip"}`
          ),
        });
        sendResponse(res);
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  if (kind === "save_reply_to_note") {
    void (async () => {
      try {
        const tab = await resolveTargetTab();
        const text = String(message.text || "").trim();
        if (!text) {
          sendResponse({ ok: false, error: trBg("回复内容为空", "Reply is empty") });
          return;
        }
        const pageTitle = String(tab?.title || "").trim();
        const pageUrl = String(tab?.url || "").trim();
        const firstLine =
          text.split("\n").map((l) => l.trim()).find(Boolean) ||
          pageTitle ||
          trBg("网页问答摘录", "Page Q&A Note");
        const title =
          firstLine.replace(/^[#*\-\s]+/, "").slice(0, 40) ||
          trBg("网页问答摘录", "Page Q&A Note");
        const content = isScriptableUrl(pageUrl)
          ? `${text}\n\n---\n${trBg("来源", "Source")}: [${pageTitle || pageUrl}](${pageUrl})`
          : text;
        const res = await callNoteRpc({
          type: "save_note",
          noteId: null,
          title,
          content,
          tags: [trBg("网页问答", "Web Q&A")],
          append: false,
          sourceLabel: message.label || trBg("浏览器伴侣", "Browser Companion"),
        });
        sendResponse(res);
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  if (kind === "resolve_note_action" || kind === "undo_note_action") {
    void (async () => {
      try {
        const res = await callNoteRpc({
          type: kind,
          actionId: message.actionId,
          approve: Boolean(message.approve),
        });
        if (res?.ok && res?.action && activeTask && Array.isArray(activeTask.noteActions)) {
          activeTask = {
            ...activeTask,
            noteActions: activeTask.noteActions.map((a) =>
              a.id === res.action.id ? res.action : a
            ),
          };
        }
        sendResponse(res);
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  return false;
});

async function ensureKeepaliveAlarm() {
  try {
    const existing = await chrome.alarms.get(KEEPALIVE_ALARM);
    if (!existing) {
      chrome.alarms.create(KEEPALIVE_ALARM, { periodInMinutes: 0.5 });
    }
  } catch {
    chrome.alarms.create(KEEPALIVE_ALARM, { periodInMinutes: 0.5 });
  }
}

chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm?.name !== KEEPALIVE_ALARM) return;
  if (connectionStatus === "auth_failed") return;
  if (connectionStatus === "connected") {
    sendWs({ type: "ping" });
  } else {
    void connectWs();
  }
});

chrome.runtime.onInstalled.addListener(() => {
  void ensureKeepaliveAlarm();
  void connectWs();
});

chrome.runtime.onStartup.addListener(() => {
  void ensureKeepaliveAlarm();
  void connectWs();
});

void ensureKeepaliveAlarm();
void connectWs();
