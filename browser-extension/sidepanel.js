const I18N = {
  zh: {
    brand: "叠号伴侣",
    connected: "已连接",
    connecting: "连接中",
    authenticating: "鉴权中",
    disconnected: "未连接",
    auth_failed: "密钥错误",
    port: "本地端口",
    token: "配对密钥",
    tokenPlaceholder: "从叠号设置复制密钥",
    saveReconnect: "保存并重连",
    cfgHint: "在叠号桌面端「设置 → Chrome 浏览器伴侣」开启服务并复制配对密钥。",
    noAccounts: "暂无可用已登录账号，请在叠号登录或配置 API/CLI",
    connectFirst: "请先在右上角⚙配置并连接叠号桌面端...",
    modeChat: "页面问答",
    modeAgent: "自动操控",
    includePage: "带网页",
    includeShot: "带截图",
    emptyTitle: "使用叠号里的任意 AI 操控当前浏览器",
    emptyDesc: "支持 Muse、Hark、Cue、ChatGPT Dot、小豆及自定义 API/CLI，保留各账号独立登录态与代理。",
    inputPlaceholderChat: "针对当前网页提问（Enter 发送，Shift+Enter 换行）",
    inputPlaceholderAgent: "输入要自动完成的网页任务，例如：提取本页价格并填入表格（Enter 启动）",
    clear: "清空",
    stop: "停止",
    send: "发送",
    you: "我",
    externalTag: "API/CLI",
    visionTag: "支持截图",
    approvalTitle: "高危操作确认",
    approveBtn: "允许执行",
    rejectBtn: "拒绝并终止",
    userStepTitle: "需要人工操作",
    resumeBtn: "我已完成，继续执行",
    cancelled: "任务已取消",
    stepPrefix: "步骤",
    loadingReply: "正在思考或读取页面...",
    takeoverBtn: "人工接管",
    engineCdp: "CDP",
    engineDom: "DOM",
    clipBtn: "剪藏",
    clipSave: "保存到笔记本",
    clipClose: "收起",
    clipSaving: "保存中...",
    clipSaved: "已保存到「{0}」",
    saveReplyNote: "存笔记",
    savedReplyNote: "已存 ✓",
    noteConfirm: "确认执行",
    noteReject: "忽略",
    noteUndo: "撤销",
    noteStatusExecuted: "已执行",
    noteStatusPending: "待确认",
    noteStatusRejected: "已忽略",
    noteStatusUndone: "已撤销",
    noteStatusError: "失败",
    noteKindCreate: "新建",
    noteKindAppend: "追加",
    noteKindReplace: "改写",
    noteKindDelete: "删除",
    noteKindRead: "读取",
    refreshAccountsTitle: "刷新账号",
    settingsTitle: "连接设置",
    includeShotTitle: "仅支持图片输入的账号生效",
    clipNoteTitle: "把网页内容保存到笔记本",
    clipTitlePlaceholder: "笔记标题（留空用当前网页标题）",
    clipModeCreate: "新建笔记",
    clipModeAppend: "追加到已有笔记",
    clipScopeAuto: "智能（有选中取选中）",
    clipScopePage: "整页可见正文",
    updateReloading: "正在自动热更新至 v{0}…",
    updatePendingIdle: "发现新版 v{0}，任务完成后自动更新",
    updateUpdated: "✓ 已自动热更新至 v{0}",
    updateManualRequired: "桌面端已升级至 v{0}（当前 v{1}），若使用自选目录请重新加载",
    updateNowBtn: "立即更新",
    updateRetryBtn: "重试",
  },
  en: {
    brand: "Diehao Companion",
    connected: "Connected",
    connecting: "Connecting",
    authenticating: "Auth...",
    disconnected: "Offline",
    auth_failed: "Bad Token",
    port: "Local Port",
    token: "Pair Token",
    tokenPlaceholder: "Paste token from Diehao settings",
    saveReconnect: "Save & Reconnect",
    cfgHint: "Enable Chrome Companion in Diehao Desktop Settings and copy the pair token.",
    noAccounts: "No signed-in accounts available in Diehao",
    connectFirst: "Configure and connect to Diehao Desktop first...",
    modeChat: "Page Chat",
    modeAgent: "Auto Agent",
    includePage: "Page Text",
    includeShot: "Screenshot",
    emptyTitle: "Control Chrome with Any Account in Diehao",
    emptyDesc: "Supports Muse, Hark, Cue, ChatGPT Dot, Xiaodou and Custom API/CLI with isolated sessions and proxies.",
    inputPlaceholderChat: "Ask about this page (Enter to send, Shift+Enter for newline)",
    inputPlaceholderAgent: "Describe the browser task to automate (Enter to start)",
    clear: "Clear",
    stop: "Stop",
    send: "Send",
    you: "You",
    externalTag: "API/CLI",
    visionTag: "Vision",
    approvalTitle: "Sensitive Action Approval",
    approveBtn: "Allow",
    rejectBtn: "Reject",
    userStepTitle: "Manual Step Required",
    resumeBtn: "Done, Continue",
    cancelled: "Task cancelled",
    stepPrefix: "Step",
    loadingReply: "Thinking...",
    takeoverBtn: "Take Over",
    engineCdp: "CDP",
    engineDom: "DOM",
    clipBtn: "Clip",
    clipSave: "Save to Note",
    clipClose: "Close",
    clipSaving: "Saving...",
    clipSaved: "Saved to \"{0}\"",
    saveReplyNote: "Save Note",
    savedReplyNote: "Saved ✓",
    noteConfirm: "Confirm",
    noteReject: "Ignore",
    noteUndo: "Undo",
    noteStatusExecuted: "Applied",
    noteStatusPending: "Pending",
    noteStatusRejected: "Ignored",
    noteStatusUndone: "Undone",
    noteStatusError: "Failed",
    noteKindCreate: "New",
    noteKindAppend: "Append",
    noteKindReplace: "Rewrite",
    noteKindDelete: "Delete",
    noteKindRead: "Read",
    refreshAccountsTitle: "Refresh accounts",
    settingsTitle: "Connection settings",
    includeShotTitle: "Works only on accounts supporting image input",
    clipNoteTitle: "Save page content to Notebook",
    clipTitlePlaceholder: "Note title (blank = page title)",
    clipModeCreate: "New Note",
    clipModeAppend: "Append to Note",
    clipScopeAuto: "Smart (selection or page)",
    clipScopePage: "Full visible text",
    updateReloading: "Auto-updating extension to v{0}…",
    updatePendingIdle: "v{0} ready — will auto-update once task finishes",
    updateUpdated: "✓ Auto-updated to v{0}",
    updateManualRequired: "Desktop upgraded to v{0} (current v{1}). Reload unpacked folder if customized",
    updateNowBtn: "Update now",
    updateRetryBtn: "Retry",
  },
};

const RELOAD_SNAPSHOT_KEY = "diehao_reload_snapshot";

let lang = (navigator.language || "").toLowerCase().startsWith("zh") ? "zh" : "en";
let mode = "chat";
let state = {
  connectionStatus: "disconnected",
  lastError: "",
  config: { port: 17865, token: "" },
  accounts: [],
  activeTask: null,
  activeEngine: "",
  extensionUpdate: null,
};
let selectedKey = "";
let messages = []; // { id, role: 'user'|'assistant'|'error', label, text, steps: [] }

const $ = (sel) => document.querySelector(sel);

function tr(key) {
  return I18N[lang][key] || I18N.zh[key] || key;
}

function applyLanguage() {
  document.documentElement.lang = lang === "zh" ? "zh-CN" : "en";
  document.title = tr("brand");
  const ver = chrome.runtime.getManifest?.()?.version || "";
  const verEl = $("#version-badge");
  if (verEl) verEl.textContent = ver ? `v${ver}` : "";
  $("#lang-btn").textContent = lang === "zh" ? "EN" : "中";
  $("#refresh-btn").title = tr("refreshAccountsTitle");
  $("#settings-toggle-btn").title = tr("settingsTitle");
  $("#wrap-include-shot").title = tr("includeShotTitle");
  $("#clip-note-btn").title = tr("clipNoteTitle");
  $("#clip-title-input").placeholder = tr("clipTitlePlaceholder");
  const modeCreateOpt = $("#clip-mode-select option[value='create']");
  const modeAppendOpt = $("#clip-mode-select option[value='append']");
  if (modeCreateOpt) modeCreateOpt.textContent = tr("clipModeCreate");
  if (modeAppendOpt) modeAppendOpt.textContent = tr("clipModeAppend");
  const scopeAutoOpt = $("#clip-scope-select option[value='auto']");
  const scopePageOpt = $("#clip-scope-select option[value='page']");
  if (scopeAutoOpt) scopeAutoOpt.textContent = tr("clipScopeAuto");
  if (scopePageOpt) scopePageOpt.textContent = tr("clipScopePage");
  $("#lbl-port").textContent = tr("port");
  $("#lbl-token").textContent = tr("token");
  $("#cfg-token").placeholder = tr("tokenPlaceholder");
  $("#cfg-save-btn").textContent = tr("saveReconnect");
  $("#cfg-hint").textContent = tr("cfgHint");
  $("#mode-chat-btn").textContent = tr("modeChat");
  $("#mode-agent-btn").textContent = tr("modeAgent");
  $("#lbl-include-page").textContent = tr("includePage");
  $("#lbl-include-shot").textContent = tr("includeShot");
  $("#empty-title").textContent = tr("emptyTitle");
  $("#empty-desc").textContent = tr("emptyDesc");
  $("#clear-btn").textContent = tr("clear");
  $("#takeover-btn").textContent = tr("takeoverBtn");
  $("#stop-btn").textContent = tr("stop");
  $("#send-btn").textContent = tr("send");
  $("#clip-note-btn").textContent = tr("clipBtn");
  $("#clip-save-btn").textContent = tr("clipSave");
  $("#clip-close-btn").textContent = tr("clipClose");
  $("#prompt-input").placeholder =
    mode === "agent" ? tr("inputPlaceholderAgent") : tr("inputPlaceholderChat");
  renderTopStatus();
  renderUpdateBanner();
  renderAccounts();
  renderBanner();
}

async function saveReloadSnapshot() {
  try {
    const draft = $("#prompt-input")?.value || "";
    await chrome.storage.local.set({
      [RELOAD_SNAPSHOT_KEY]: {
        messages: messages.slice(-40),
        draft,
        ts: Date.now(),
      },
    });
  } catch {}
}

function renderUpdateBanner() {
  const el = $("#update-banner");
  if (!el) return;
  const info = state.extensionUpdate;
  if (!info || !info.status) {
    el.className = "update-banner hidden";
    el.innerHTML = "";
    return;
  }

  const target = info.targetVersion || "";
  const cur = info.currentVersion || "";
  let cls = "is-info";
  let text = "";
  let showAction = false;
  let actionLabel = "";
  let showClose = false;

  if (info.status === "reloading") {
    void saveReloadSnapshot();
    text = tr("updateReloading").replace("{0}", target);
  } else if (info.status === "pending_idle") {
    text = tr("updatePendingIdle").replace("{0}", target);
    showAction = true;
    actionLabel = tr("updateNowBtn");
  } else if (info.status === "updated") {
    cls = "is-ok";
    text = tr("updateUpdated").replace("{0}", target || cur);
  } else if (info.status === "manual_required") {
    cls = "is-warn";
    text = tr("updateManualRequired").replace("{0}", target).replace("{1}", cur);
    showAction = true;
    actionLabel = tr("updateRetryBtn");
    showClose = true;
  } else {
    el.className = "update-banner hidden";
    el.innerHTML = "";
    return;
  }

  el.className = `update-banner ${cls}`;
  el.innerHTML = "";
  const span = document.createElement("span");
  span.className = "update-banner-text";
  span.textContent = text;
  el.appendChild(span);

  if (showAction || showClose) {
    const actions = document.createElement("span");
    actions.className = "update-banner-actions";
    if (showAction) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "update-banner-btn";
      btn.textContent = actionLabel;
      btn.onclick = async () => {
        btn.disabled = true;
        await saveReloadSnapshot();
        void chrome.runtime.sendMessage({ type: "trigger_extension_reload" });
      };
      actions.appendChild(btn);
    }
    if (showClose) {
      const closeBtn = document.createElement("button");
      closeBtn.type = "button";
      closeBtn.className = "update-banner-close";
      closeBtn.textContent = "×";
      closeBtn.onclick = () => {
        void chrome.runtime.sendMessage({ type: "dismiss_extension_update" });
      };
      actions.appendChild(closeBtn);
    }
    el.appendChild(actions);
  }
}

function renderTopStatus() {
  const pill = $("#status-pill");
  const st = state.connectionStatus || "disconnected";
  pill.className = `status-pill is-${st}`;
  pill.textContent = tr(st);
  pill.title = state.lastError || "";

  const badge = $("#engine-badge");
  const eng = state.activeEngine;
  if (eng) {
    badge.classList.remove("hidden");
    badge.classList.toggle("is-cdp", eng === "cdp");
    badge.textContent = eng === "cdp" ? tr("engineCdp") : tr("engineDom");
  } else {
    badge.classList.add("hidden");
  }
}

function renderAccounts() {
  const select = $("#account-select");
  const list = Array.isArray(state.accounts) ? state.accounts : [];
  select.innerHTML = "";
  if (state.connectionStatus !== "connected") {
    const opt = document.createElement("option");
    opt.value = "";
    opt.textContent = tr("connectFirst");
    select.appendChild(opt);
    return;
  }
  if (!list.length) {
    const opt = document.createElement("option");
    opt.value = "";
    opt.textContent = tr("noAccounts");
    select.appendChild(opt);
    return;
  }

  const byGroup = new Map();
  for (const acc of list) {
    const g = acc.providerName || acc.providerId;
    if (!byGroup.has(g)) byGroup.set(g, []);
    byGroup.get(g).push(acc);
  }

  for (const [groupName, items] of byGroup.entries()) {
    const og = document.createElement("optgroup");
    og.label = groupName;
    for (const acc of items) {
      const val = `${acc.providerId}::${acc.uuid}`;
      const opt = document.createElement("option");
      opt.value = val;
      const tags = [];
      if (acc.isExternal) tags.push(tr("externalTag"));
      if (acc.supportsVision) tags.push(tr("visionTag"));
      opt.textContent = tags.length ? `${acc.alias} (${tags.join(", ")})` : acc.alias;
      og.appendChild(opt);
    }
    select.appendChild(og);
  }

  if (selectedKey && list.some((a) => `${a.providerId}::${a.uuid}` === selectedKey)) {
    select.value = selectedKey;
  } else if (list[0]) {
    selectedKey = `${list[0].providerId}::${list[0].uuid}`;
    select.value = selectedKey;
    void chrome.storage.local.set({ diehao_selected_account: selectedKey });
  }
}

function stripNoteActionFence(text) {
  return String(text || "")
    .replace(/```\s*(?:note_action|note-action|noteaction)\b[^\n]*\r?\n[\s\S]*?```/gi, "")
    .trim();
}

function noteKindLabel(kind) {
  if (kind === "append") return tr("noteKindAppend");
  if (kind === "replace") return tr("noteKindReplace");
  if (kind === "delete") return tr("noteKindDelete");
  if (kind === "read") return tr("noteKindRead");
  return tr("noteKindCreate");
}

function noteStatusLabel(status) {
  if (status === "executed") return tr("noteStatusExecuted");
  if (status === "pending_approval") return tr("noteStatusPending");
  if (status === "rejected") return tr("noteStatusRejected");
  if (status === "undone") return tr("noteStatusUndone");
  return tr("noteStatusError");
}

function renderFeed() {
  const feed = $("#feed");
  const empty = $("#empty-state");
  const prevDistFromBottom = feed.scrollHeight - feed.scrollTop - feed.clientHeight;
  const prevScrollTop = feed.scrollTop;
  const wasNearBottom = prevDistFromBottom <= 60;
  const prevCount = feed.querySelectorAll(".msg").length;
  Array.from(feed.querySelectorAll(".msg")).forEach((n) => n.remove());
  if (!messages.length) {
    empty.classList.remove("hidden");
    return;
  }
  empty.classList.add("hidden");

  for (const m of messages) {
    const el = document.createElement("div");
    el.className = `msg ${m.role}`;
    const head = document.createElement("div");
    head.className = "msg-head";
    const who = document.createElement("span");
    who.textContent = m.label || "";
    head.appendChild(who);

    const displayText = stripNoteActionFence(m.text);
    if (m.role === "assistant" && !m.pending && displayText) {
      const saveBtn = document.createElement("button");
      saveBtn.className = "msg-save-note-btn";
      saveBtn.type = "button";
      saveBtn.textContent = tr("saveReplyNote");
      saveBtn.onclick = async () => {
        saveBtn.disabled = true;
        try {
          const res = await chrome.runtime.sendMessage({
            type: "save_reply_to_note",
            text: displayText,
            label: m.label || "",
          });
          if (res?.ok) {
            saveBtn.textContent = tr("savedReplyNote");
            setTimeout(() => {
              saveBtn.textContent = tr("saveReplyNote");
              saveBtn.disabled = false;
            }, 1500);
          } else {
            saveBtn.disabled = false;
          }
        } catch {
          saveBtn.disabled = false;
        }
      };
      head.appendChild(saveBtn);
    }
    el.appendChild(head);

    const body = document.createElement("div");
    body.textContent = displayText || (m.pending ? tr("loadingReply") : "");
    el.appendChild(body);

    if (Array.isArray(m.steps) && m.steps.length) {
      const box = document.createElement("div");
      box.className = "steps-box";
      m.steps.forEach((st, i) => {
        const row = document.createElement("div");
        row.className = "step-item";
        const badge = document.createElement("span");
        badge.className = "step-badge";
        badge.textContent = `${tr("stepPrefix")} ${st.step || i + 1}`;
        const desc = document.createElement("span");
        desc.textContent = `${st.action || ""} ${st.detail || ""}`.trim();
        row.appendChild(badge);
        row.appendChild(desc);
        box.appendChild(row);
      });
      el.appendChild(box);
    }

    if (Array.isArray(m.noteActions) && m.noteActions.length) {
      const box = document.createElement("div");
      box.className = "note-actions-box";
      m.noteActions.forEach((act) => {
        const card = document.createElement("div");
        card.className = "note-action-card";
        const nHead = document.createElement("div");
        nHead.className = "note-action-head";
        const nTitle = document.createElement("span");
        nTitle.textContent = `${noteKindLabel(act.kind)} · ${act.title || ""}`;
        const nState = document.createElement("span");
        nState.textContent = noteStatusLabel(act.status);
        nHead.appendChild(nTitle);
        nHead.appendChild(nState);
        card.appendChild(nHead);

        const descTxt = act.error || act.summary || "";
        if (descTxt) {
          const nDesc = document.createElement("div");
          nDesc.textContent = descTxt;
          card.appendChild(nDesc);
        }

        if (
          act.status === "pending_approval" ||
          (act.status === "executed" && act.kind !== "read")
        ) {
          const btns = document.createElement("div");
          btns.className = "note-action-btns";
          const syncAct = (updated) => {
            if (!updated) return;
            m.noteActions = m.noteActions.map((x) => (x.id === updated.id ? updated : x));
            renderFeed();
          };
          const runNoteBtn = async (btn, payload) => {
            btn.disabled = true;
            try {
              const res = await chrome.runtime.sendMessage(payload);
              if (res?.ok) {
                syncAct(res.action);
              } else if (res?.error) {
                messages.push({ role: "error", label: tr("brand"), text: res.error });
                renderFeed();
              }
            } catch (err) {
              messages.push({ role: "error", label: tr("brand"), text: String(err?.message || err) });
              renderFeed();
            } finally {
              btn.disabled = false;
            }
          };
          if (act.status === "pending_approval") {
            const rej = document.createElement("button");
            rej.className = "btn ghost mini";
            rej.type = "button";
            rej.textContent = tr("noteReject");
            rej.onclick = () =>
              void runNoteBtn(rej, {
                type: "resolve_note_action",
                actionId: act.id,
                approve: false,
              });
            const okBtn = document.createElement("button");
            okBtn.className = "btn primary mini";
            okBtn.type = "button";
            okBtn.textContent = tr("noteConfirm");
            okBtn.onclick = () =>
              void runNoteBtn(okBtn, {
                type: "resolve_note_action",
                actionId: act.id,
                approve: true,
              });
            btns.appendChild(rej);
            btns.appendChild(okBtn);
          } else {
            const undoBtn = document.createElement("button");
            undoBtn.className = "btn mini";
            undoBtn.type = "button";
            undoBtn.textContent = tr("noteUndo");
            undoBtn.onclick = () =>
              void runNoteBtn(undoBtn, {
                type: "undo_note_action",
                actionId: act.id,
              });
            btns.appendChild(undoBtn);
          }
          card.appendChild(btns);
        }
        box.appendChild(card);
      });
      el.appendChild(box);
    }

    feed.appendChild(el);
  }
  const hasNewMessages = messages.length > prevCount;
  if (wasNearBottom || hasNewMessages) {
    feed.scrollTop = feed.scrollHeight;
  } else {
    feed.scrollTop = prevScrollTop;
  }
}

function renderBanner() {
  const banner = $("#action-banner");
  const task = state.activeTask;
  const isRunning =
    task && (task.status === "running" || task.status === "waiting_approval" || task.status === "waiting_user");
  const canTakeOver =
    task && task.mode === "agent" && (task.status === "running" || task.status === "waiting_approval");

  $("#takeover-btn").classList.toggle("hidden", !canTakeOver);
  $("#stop-btn").classList.toggle("hidden", !isRunning);
  $("#send-btn").disabled = Boolean(isRunning);

  if (task && task.status === "waiting_approval" && task.pendingApproval) {
    const ap = task.pendingApproval;
    banner.classList.remove("hidden");
    banner.innerHTML = "";
    const title = document.createElement("div");
    title.className = "action-banner-title";
    title.textContent = tr("approvalTitle");
    const desc = document.createElement("div");
    desc.className = "action-banner-desc";
    desc.textContent = `${ap.actionLabel || ""} — ${ap.reason || ""}`;
    const btns = document.createElement("div");
    btns.className = "action-banner-btns";
    const rej = document.createElement("button");
    rej.className = "btn danger";
    rej.type = "button";
    rej.textContent = tr("rejectBtn");
    rej.onclick = () => {
      void chrome.runtime.sendMessage({
        type: "approval_decision",
        taskId: task.taskId,
        approvalId: ap.approvalId,
        approved: false,
      });
    };
    const ok = document.createElement("button");
    ok.className = "btn primary";
    ok.type = "button";
    ok.textContent = tr("approveBtn");
    ok.onclick = () => {
      void chrome.runtime.sendMessage({
        type: "approval_decision",
        taskId: task.taskId,
        approvalId: ap.approvalId,
        approved: true,
      });
    };
    btns.appendChild(rej);
    btns.appendChild(ok);
    banner.appendChild(title);
    banner.appendChild(desc);
    banner.appendChild(btns);
    return;
  }

  if (task && task.status === "waiting_user") {
    banner.classList.remove("hidden");
    banner.innerHTML = "";
    const title = document.createElement("div");
    title.className = "action-banner-title";
    title.textContent = tr("userStepTitle");
    const desc = document.createElement("div");
    desc.className = "action-banner-desc";
    desc.textContent = task.pendingUserPrompt || "";
    const btns = document.createElement("div");
    btns.className = "action-banner-btns";
    const resume = document.createElement("button");
    resume.className = "btn primary";
    resume.type = "button";
    resume.textContent = tr("resumeBtn");
    resume.onclick = () => {
      void chrome.runtime.sendMessage({
        type: "resume_user_step",
        taskId: task.taskId,
      });
    };
    btns.appendChild(resume);
    banner.appendChild(title);
    banner.appendChild(desc);
    banner.appendChild(btns);
    return;
  }

  banner.classList.add("hidden");
  banner.innerHTML = "";
}

function updateActiveAssistantMessage(task) {
  if (!task) return;
  const idx = messages.findIndex((m) => m.taskId === task.taskId && m.role === "assistant");
  if (idx < 0) return;
  const m = messages[idx];
  if (task.status === "error" || task.status === "cancelled") {
    m.role = task.status === "cancelled" ? "assistant" : "error";
    m.pending = false;
    m.text = task.status === "cancelled" ? tr("cancelled") : task.error || "Error";
  } else if (task.status === "done") {
    m.pending = false;
    m.text = task.finalText || task.streamText || m.text || "Done";
    if (Array.isArray(task.noteActions)) {
      m.noteActions = task.noteActions;
    }
  } else {
    if (task.streamText) m.text = task.streamText;
  }
  if (Array.isArray(task.steps)) {
    m.steps = task.steps;
  }
  renderFeed();
}

function setMode(nextMode) {
  mode = nextMode === "agent" ? "agent" : "chat";
  void chrome.storage.local.set({ diehao_panel_mode: mode });
  $("#mode-chat-btn").classList.toggle("active", mode === "chat");
  $("#mode-agent-btn").classList.toggle("active", mode === "agent");
  $("#wrap-include-page").classList.toggle("hidden", mode === "agent");
  $("#prompt-input").placeholder =
    mode === "agent" ? tr("inputPlaceholderAgent") : tr("inputPlaceholderChat");
}

let sendingPrompt = false;

async function sendPrompt() {
  if (sendingPrompt) return;
  const input = $("#prompt-input");
  const text = input.value.trim();
  if (!text) return;
  if (!selectedKey || !selectedKey.includes("::")) return;

  const [providerId, accountUuid] = selectedKey.split("::");
  const acc = state.accounts.find((a) => a.providerId === providerId && a.uuid === accountUuid);
  const label = acc ? `${acc.providerName} · ${acc.alias}` : providerId;

  const history = messages
    .filter((m) => (m.role === "user" || m.role === "assistant") && !m.pending && m.text)
    .slice(-8)
    .map((m) => ({ role: m.role, content: m.text }));

  sendingPrompt = true;
  const sendBtn = $("#send-btn");
  if (sendBtn) sendBtn.disabled = true;
  let res;
  try {
    res = await chrome.runtime.sendMessage({
      type: "start_task",
      mode,
      providerId,
      accountUuid,
      prompt: text,
      history,
      includePageContext: $("#opt-include-page").checked,
      includeScreenshot: $("#opt-include-shot").checked,
    });
  } finally {
    sendingPrompt = false;
    renderBanner();
  }

  if (!res?.ok) {
    messages.push({ role: "error", label: tr("brand"), text: res?.error || "Failed" });
    renderFeed();
    return;
  }

  input.value = "";
  messages.push({ role: "user", label: tr("you"), text });
  messages.push({
    taskId: res.taskId,
    role: "assistant",
    label,
    text: "",
    steps: [],
    pending: true,
  });
  renderFeed();
  renderBanner();
}

chrome.runtime.onMessage.addListener((msg) => {
  if (msg?.type === "bridge_state") {
    state = {
      connectionStatus: msg.connectionStatus,
      lastError: msg.lastError || "",
      config: msg.config || state.config,
      accounts: msg.accounts || [],
      activeTask: msg.activeTask || null,
      activeEngine: msg.activeEngine || "",
      extensionUpdate: msg.extensionUpdate || null,
    };
    renderTopStatus();
    renderUpdateBanner();
    renderAccounts();
    renderBanner();
    updateActiveAssistantMessage(state.activeTask);
    if (!state.config?.token && state.connectionStatus !== "connected") {
      $("#settings-drawer").classList.remove("hidden");
    }
  } else if (msg?.type === "task_event") {
    state.activeTask = msg.activeTask || state.activeTask;
    if (typeof msg.activeEngine === "string") {
      state.activeEngine = msg.activeEngine;
    }
    renderTopStatus();
    updateActiveAssistantMessage(state.activeTask);
    renderBanner();
  }
});

$("#settings-toggle-btn").addEventListener("click", () => {
  $("#settings-drawer").classList.toggle("hidden");
});

$("#lang-btn").addEventListener("click", () => {
  lang = lang === "zh" ? "en" : "zh";
  void chrome.storage.local.set({ diehao_panel_lang: lang });
  applyLanguage();
});

$("#refresh-btn").addEventListener("click", () => {
  void chrome.runtime.sendMessage({ type: "refresh_accounts" });
});

$("#cfg-save-btn").addEventListener("click", async () => {
  const port = Number($("#cfg-port").value || 17865);
  const token = $("#cfg-token").value.trim();
  await chrome.runtime.sendMessage({
    type: "save_config",
    config: { port, token },
  });
  $("#settings-drawer").classList.add("hidden");
});

$("#account-select").addEventListener("change", (ev) => {
  selectedKey = ev.target.value || "";
  void chrome.storage.local.set({ diehao_selected_account: selectedKey });
});

$("#mode-chat-btn").addEventListener("click", () => setMode("chat"));
$("#mode-agent-btn").addEventListener("click", () => setMode("agent"));

$("#clear-btn").addEventListener("click", () => {
  messages = [];
  renderFeed();
});

$("#clip-note-btn").addEventListener("click", async () => {
  const drawer = $("#clip-drawer");
  const opening = drawer.classList.contains("hidden");
  drawer.classList.toggle("hidden", !opening);
  if (!opening) return;
  const stEl = $("#clip-status");
  stEl.className = "clip-status";
  stEl.textContent = "";
  try {
    const res = await chrome.runtime.sendMessage({ type: "list_notes" });
    if (res?.ok) {
      if (!$("#clip-title-input").value.trim() && res.currentTabTitle) {
        $("#clip-title-input").value = res.currentTabTitle;
      }
      const sel = $("#clip-target-note-select");
      sel.innerHTML = "";
      (res.notes || []).forEach((n) => {
        const opt = document.createElement("option");
        opt.value = n.id;
        opt.textContent = n.title;
        sel.appendChild(opt);
      });
    } else if (res?.error) {
      stEl.className = "clip-status is-err";
      stEl.textContent = res.error;
    }
  } catch {}
});

$("#clip-close-btn").addEventListener("click", () => {
  $("#clip-drawer").classList.add("hidden");
});

$("#clip-mode-select").addEventListener("change", (ev) => {
  const isAppend = ev.target.value === "append";
  $("#clip-target-note-select").classList.toggle("hidden", !isAppend);
  $("#clip-title-input").classList.toggle("hidden", isAppend);
});

$("#clip-save-btn").addEventListener("click", async () => {
  const btn = $("#clip-save-btn");
  const stEl = $("#clip-status");
  btn.disabled = true;
  stEl.className = "clip-status";
  stEl.textContent = tr("clipSaving");
  try {
    const clipMode = $("#clip-mode-select").value;
    const res = await chrome.runtime.sendMessage({
      type: "clip_page_to_note",
      mode: clipMode,
      noteId: clipMode === "append" ? $("#clip-target-note-select").value : null,
      title: $("#clip-title-input").value,
      scope: $("#clip-scope-select").value,
    });
    if (res?.ok) {
      stEl.className = "clip-status is-ok";
      stEl.textContent = tr("clipSaved").replace("{0}", res.title || "");
      $("#clip-title-input").value = "";
    } else {
      stEl.className = "clip-status is-err";
      stEl.textContent = res?.error || "Failed";
    }
  } catch (err) {
    stEl.className = "clip-status is-err";
    stEl.textContent = String(err?.message || err);
  } finally {
    btn.disabled = false;
  }
});

$("#takeover-btn").addEventListener("click", () => {
  void chrome.runtime.sendMessage({ type: "user_takeover" });
});

$("#stop-btn").addEventListener("click", () => {
  void chrome.runtime.sendMessage({ type: "cancel_task" });
});

$("#send-btn").addEventListener("click", () => void sendPrompt());

$("#prompt-input").addEventListener("keydown", (ev) => {
  if (ev.key === "Enter" && !ev.shiftKey && !ev.isComposing) {
    ev.preventDefault();
    void sendPrompt();
  }
});

async function bootstrap() {
  const saved = await chrome.storage.local.get([
    "diehao_panel_lang",
    "diehao_selected_account",
    "diehao_panel_mode",
    RELOAD_SNAPSHOT_KEY,
  ]);
  if (saved?.diehao_panel_lang === "zh" || saved?.diehao_panel_lang === "en") {
    lang = saved.diehao_panel_lang;
  }
  if (typeof saved?.diehao_selected_account === "string") {
    selectedKey = saved.diehao_selected_account;
  }
  if (saved?.diehao_panel_mode === "agent" || saved?.diehao_panel_mode === "chat") {
    setMode(saved.diehao_panel_mode);
  }
  const snap = saved?.[RELOAD_SNAPSHOT_KEY];
  if (snap && typeof snap === "object" && Date.now() - Number(snap.ts || 0) <= 5 * 60 * 1000) {
    if (Array.isArray(snap.messages) && snap.messages.length > 0) {
      messages = snap.messages;
    }
    if (typeof snap.draft === "string" && snap.draft && $("#prompt-input")) {
      $("#prompt-input").value = snap.draft;
    }
    void chrome.storage.local.remove(RELOAD_SNAPSHOT_KEY);
  } else if (snap) {
    void chrome.storage.local.remove(RELOAD_SNAPSHOT_KEY);
  }
  const initial = await chrome.runtime.sendMessage({ type: "get_state" });
  if (initial) {
    state = initial;
    $("#cfg-port").value = String(state.config?.port || 17865);
    $("#cfg-token").value = state.config?.token || "";
    if (!state.config?.token) {
      $("#settings-drawer").classList.remove("hidden");
    }
  }
  applyLanguage();
  renderFeed();
}

void bootstrap();
