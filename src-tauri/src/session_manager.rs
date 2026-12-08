use crate::group_transport;
use crate::group_transport::ResolvedMemberTransport;
use crate::platform::{self, current_platform_name, ProxyTestResult};
use crate::providers::{
  all_provider_infos, classify_top_level_url, resolve_provider, NavigationDecision, ProviderId,
  ProviderInfo, ProviderSpec,
};
#[cfg(desktop)]
use crate::providers::is_verified_callback_origin;
#[cfg(desktop)]
use crate::site_adapters::SiteAdapterConfig;
use crate::site_adapters::{self, SiteAdaptersSnapshot};
use crate::storage::GroupChatMessage;
use crate::storage::GroupThreadBinding;
use crate::storage::{
  detect_conflicts, load_or_migrate_store, normalize_reply_sound_preset, normalize_ui_zoom_percent,
  normalize_uuid, now_ms, save_store_atomic, AccountKey,
  AccountRecord, AccountsStoreFile, AppSettings, AuthState, ConflictItem, CueDirectChatRecord,
  CustomProviderRecord, DirectApprovalRequest, DirectChatTopic, ExternalAgentKind,
  ExternalAgentRecord, GroupChatRecord, GroupMediaAttachment, GroupMemberRole, GroupReplyStatus,
  GroupSharedSkill, GroupWorkflowMode, ProxyPool, QuotaDetail, SubscriptionNode,
};
use serde::Serialize;
#[cfg(desktop)]
use std::collections::VecDeque;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::Arc;
#[cfg(desktop)]
use tauri::Manager;
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;
use url::Url;
use uuid::Uuid;

pub const APP_TITLE: &str = "Wasis";
const MAX_GROUP_MEMBERS: usize = 30;
const REVIEW_INLINE_CHAR_LIMIT: usize = 1200;
const REVIEW_FALLBACK_CHAR_LIMIT: usize = 4500;
#[cfg_attr(not(desktop), allow(dead_code))]
const AUTO_ROUTE_STICKY_MAX_USED_PCT: u8 = 85;
#[cfg_attr(not(desktop), allow(dead_code))]
const AUTO_ROUTE_COOLDOWN_MS: u64 = 120_000;
const LEFT_PANE_WIDTH: f64 = 340.0;
#[cfg_attr(not(desktop), allow(dead_code))]
const DESKTOP_WEBVIEW_TOP_OFFSET: f64 = 52.0;
#[cfg(desktop)]
const DESKTOP_RIGHT_DRAWER_WIDTH: f64 = 258.0;
#[cfg(desktop)]
const MAX_WARM_DESKTOP_VIEWS: usize = 10;
#[cfg(desktop)]
const GROUP_MAX_CONCURRENT_WORKERS: usize = 6;
#[cfg(desktop)]
const GROUP_IDLE_RECLAIM_MS: u64 = 10 * 60 * 1000;
#[cfg(desktop)]
const MAX_CONCURRENT_PREWARMS: usize = 2;

#[cfg(desktop)]
const PROTOCOL_CAPTURE_INIT_JS: &str = r#"(() => {
  try {
    if (window.__maamProtoCaptureInstalled) return;
    window.__maamProtoCaptureInstalled = true;
    window.__maamProtoCaptureLogs = window.__maamProtoCaptureLogs || [];
    window.__maamProtoScriptHints = window.__maamProtoScriptHints || [];
    const SENSITIVE_KEY_RE = /(cookie|authorization|x-csrf-token|csrf|password|passwd|apikey|api_key|secret|\btoken\b|session_token|refresh_token|access_token|jwt|bearer)/i;
    const SENSITIVE_URL_RE = /\/secrets(?:\/|\?|$)/i;
    const IGNORE_URL_RE = /google-analytics|googletagmanager|\/_mp\/|\/cdn-cgi\/rum|\/otlp\/|\/pixel\/|\/_next\/static\/|\/assets\/|\.(?:js|css|png|jpg|jpeg|svg|gif|webp|woff2?|ico|map)(?:\?|$)/i;
    const redactVal = (val, depth = 0) => {
      if (depth > 4 || val == null) return val;
      if (Array.isArray(val)) return val.slice(0, 20).map((x) => redactVal(x, depth + 1));
      if (typeof val === 'object') {
        const out = {};
        for (const [k, v] of Object.entries(val)) {
          out[k] = SENSITIVE_KEY_RE.test(k) ? '***REDACTED***' : redactVal(v, depth + 1);
        }
        return out;
      }
      return typeof val === 'string' && val.length > 800 ? val.slice(0, 800) + '…' : val;
    };
    const summarizeBody = (body) => {
      if (body == null) return null;
      try {
        if (typeof body === 'string') {
          const trimmed = body.trim();
          if (trimmed.startsWith('{') || trimmed.startsWith('[')) {
            return redactVal(JSON.parse(trimmed));
          }
          return trimmed.slice(0, 2500);
        }
        if (typeof FormData !== 'undefined' && body instanceof FormData) {
          const fields = [];
          for (const [k, v] of body.entries()) {
            if (typeof File !== 'undefined' && v instanceof File) {
              fields.push({ key: k, kind: 'file', fileName: v.name, mime: v.type, size: v.size });
            } else {
              fields.push({ key: k, kind: 'text', value: String(v).slice(0, 400) });
            }
          }
          return { formData: fields };
        }
        if (typeof URLSearchParams !== 'undefined' && body instanceof URLSearchParams) {
          return { searchParams: body.toString().slice(0, 2000) };
        }
        if (body instanceof ArrayBuffer || ArrayBuffer.isView(body)) {
          return { binaryBytes: body.byteLength };
        }
        if (typeof Blob !== 'undefined' && body instanceof Blob) {
          return { blobBytes: body.size, mime: body.type || '' };
        }
      } catch (_) {}
      return String(body).slice(0, 600);
    };
    const pushLog = (entry) => {
      if (window.__maamProtoCapture !== true) return;
      try {
        const arr = window.__maamProtoCaptureLogs || (window.__maamProtoCaptureLogs = []);
        arr.push(Object.assign({ ts: Date.now(), page: location.href.slice(0, 180) }, entry));
        if (arr.length > 150) arr.shift();
      } catch (_) {}
    };
    window.__maamProtoCaptureReset = () => {
      window.__maamProtoCaptureLogs = [];
      window.__maamProtoScriptHints = [];
    };

    if (typeof window.fetch === 'function') {
      const prevFetch = window.fetch.bind(window);
      window.fetch = function(input, init) {
        const p = prevFetch(input, init);
        try {
          if (window.__maamProtoCapture === true) {
            const url = typeof input === 'string' ? input : (input && input.url ? String(input.url) : '');
            if (url && !IGNORE_URL_RE.test(url)) {
              const method = ((init && init.method) || (input && input.method) || 'GET').toUpperCase();
              const isSensitiveUrl = SENSITIVE_URL_RE.test(url);
              const reqBody = isSensitiveUrl ? '***REDACTED***' : summarizeBody(init && init.body);
              p.then((resp) => {
                try {
                  if (!resp) return;
                  const ct = (resp.headers && resp.headers.get && (resp.headers.get('content-type') || '')) || '';
                  if (isSensitiveUrl) {
                    pushLog({ kind: 'fetch', method, url: url.slice(0, 320), reqBody, status: resp.status, ct, resBody: '***REDACTED***' });
                  } else if (resp.clone && (ct.includes('json') || ct.includes('text') || !ct)) {
                    resp.clone().text().then((txt) => {
                      let resPreview = txt.slice(0, 2500);
                      if (ct.includes('json')) {
                        try { resPreview = redactVal(JSON.parse(txt)); } catch (_) {}
                      }
                      pushLog({ kind: 'fetch', method, url: url.slice(0, 320), reqBody, status: resp.status, ct, resBody: resPreview });
                    }).catch(() => {
                      pushLog({ kind: 'fetch', method, url: url.slice(0, 320), reqBody, status: resp.status, ct });
                    });
                  } else {
                    pushLog({ kind: 'fetch', method, url: url.slice(0, 320), reqBody, status: resp.status, ct });
                  }
                } catch (_) {}
              }).catch((err) => {
                pushLog({ kind: 'fetch_err', method, url: url.slice(0, 320), reqBody, error: String(err).slice(0, 240) });
              });
            }
          }
        } catch (_) {}
        return p;
      };
    }

    if (typeof XMLHttpRequest !== 'undefined' && XMLHttpRequest.prototype) {
      const origOpen = XMLHttpRequest.prototype.open;
      const origSend = XMLHttpRequest.prototype.send;
      XMLHttpRequest.prototype.open = function(method, url) {
        try {
          this.__maamCap = { method: String(method || 'GET').toUpperCase(), url: String(url || '') };
        } catch (_) {}
        return origOpen.apply(this, arguments);
      };
      XMLHttpRequest.prototype.send = function(body) {
        try {
          if (window.__maamProtoCapture === true && this.__maamCap && !IGNORE_URL_RE.test(this.__maamCap.url)) {
            const isSensitiveUrl = SENSITIVE_URL_RE.test(this.__maamCap.url);
            const meta = { kind: 'xhr', method: this.__maamCap.method, url: this.__maamCap.url.slice(0, 320), reqBody: isSensitiveUrl ? '***REDACTED***' : summarizeBody(body) };
            this.addEventListener('loadend', () => {
              try {
                let resPreview = '';
                if (isSensitiveUrl) {
                  resPreview = '***REDACTED***';
                } else if (typeof this.responseText === 'string') {
                  resPreview = this.responseText.slice(0, 2500);
                }
                pushLog(Object.assign({}, meta, { status: this.status, resBody: resPreview }));
              } catch (_) {}
            }, { once: true });
          }
        } catch (_) {}
        return origSend.apply(this, arguments);
      };
    }

    if (typeof window.WebSocket === 'function') {
      const PrevWS = window.WebSocket;
      const origWsSend = PrevWS.prototype.send;
      PrevWS.prototype.send = function(data) {
        try {
          if (window.__maamProtoCapture === true) {
            const url = String(this.url || '').slice(0, 200);
            if (!IGNORE_URL_RE.test(url)) {
              if (typeof data === 'string') {
                pushLog({ kind: 'ws_send', url, text: data.slice(0, 2500) });
              } else if (data && (data instanceof ArrayBuffer || ArrayBuffer.isView(data))) {
                const bytes = data instanceof ArrayBuffer ? new Uint8Array(data) : new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
                let bin = '';
                const take = Math.min(bytes.length, 96);
                for (let i = 0; i < take; i++) bin += String.fromCharCode(bytes[i]);
                pushLog({ kind: 'ws_send', url, bytes: bytes.length, b64Head: btoa(bin) });
              }
            }
          }
        } catch (_) {}
        return origWsSend.apply(this, arguments);
      };
      window.WebSocket = new Proxy(PrevWS, {
        construct(target, args, newTarget) {
          const ws = Reflect.construct(target, args, newTarget);
          try {
            const url = String((args && args[0]) || '').slice(0, 200);
            if (!IGNORE_URL_RE.test(url)) {
              ws.addEventListener('message', (ev) => {
                if (window.__maamProtoCapture !== true) return;
                if (typeof ev.data === 'string') {
                  pushLog({ kind: 'ws_recv', url, text: ev.data.slice(0, 2500) });
                } else if (ev.data instanceof ArrayBuffer) {
                  pushLog({ kind: 'ws_recv', url, bytes: ev.data.byteLength });
                }
              });
            }
          } catch (_) {}
          return ws;
        }
      });
    }

    document.addEventListener('click', (e) => {
      if (window.__maamProtoCapture !== true) return;
      try {
        const el = e.target && e.target.closest ? e.target.closest('button, [role="button"], [role="dialog"] *') : null;
        if (!el) return;
        const txt = ((el.innerText || el.textContent || el.getAttribute && el.getAttribute('aria-label')) || '').replace(/\s+/g, ' ').trim().slice(0, 120);
        if (/允许|拒绝|批准|授权|上传|图片|文件|allow|approve|deny|reject|upload|attach|file|image/i.test(txt)) {
          pushLog({ kind: 'ui_click', text: txt, tag: el.tagName });
        }
      } catch (_) {}
    }, true);

    window.__maamScanCaptureScripts = async () => {
      window.__maamProtoScanDone = false;
      const out = [];
      try {
        const KW = /(?:egress\.approval|\/egress\/|approval\.decide|allow_once|allow_always|\/chat\/stream|\/chat\/subscribe|fs\.raw|\/fs\/|\/files\/upload|\/messages\/tool-response|fileUpload|uploadUrl|upload_url|attachments?\/upload|presign|createUpload|uploadAttachment|uploadImage)/gi;
        const urlSet = new Set();
        const addUrl = (u) => {
          if (!u || typeof u !== 'string') return;
          if (u.startsWith(location.origin) || u.includes('/_next/static/') || u.includes('/assets/') || u.includes('assets.hark.com')) {
            urlSet.add(u);
          }
        };
        document.querySelectorAll('script[src]').forEach((s) => addUrl(s.src));
        try {
          performance.getEntriesByType('resource').forEach((r) => {
            if (r && /\.js(\?|$)/i.test(r.name || '')) addUrl(r.name);
          });
        } catch (_) {}
        const scripts = Array.from(urlSet).slice(0, 200);
        window.__maamProtoScripts = scripts.map((s) => s.replace(location.origin, ''));
        for (let i = 0; i < scripts.length && out.length < 160; i += 10) {
          const batch = scripts.slice(i, i + 10);
          await Promise.all(batch.map(async (src) => {
            if (out.length >= 160) return;
            try {
              const txt = await fetch(src, { cache: 'force-cache' }).then((r) => r.text());
              KW.lastIndex = 0;
              let m;
              let perScript = 0;
              while ((m = KW.exec(txt)) !== null && perScript < 6 && out.length < 160) {
                const start = Math.max(0, m.index - 260);
                const end = Math.min(txt.length, m.index + 520);
                out.push({ script: src.replace(location.origin, ''), match: m[0], snippet: txt.slice(start, end) });
                perScript++;
                KW.lastIndex = Math.max(KW.lastIndex, m.index + 240);
              }
            } catch (_) {}
          }));
        }
      } catch (_) {}
      finally {
        window.__maamProtoScriptHints = out;
        window.__maamProtoScanDone = true;
      }
    };
  } catch (_) {}
})();"#;

#[cfg(desktop)]
const BACKGROUND_RAF_INIT_JS: &str = r#"(() => {
  try {
    if (window.__maamRafInstalled) return;
    window.__maamRafInstalled = true;
    const origRaf = window.requestAnimationFrame ? window.requestAnimationFrame.bind(window) : null;
    const origCancel = window.cancelAnimationFrame ? window.cancelAnimationFrame.bind(window) : null;
    if (!origRaf) return;
    let nextId = 1;
    const timers = new Map();
    const natives = new Map();
    window.requestAnimationFrame = (cb) => {
      if (typeof cb !== 'function') return 0;
      const id = nextId++;
      if (document.visibilityState !== 'hidden') {
        const nid = origRaf((ts) => {
          natives.delete(id);
          cb(ts);
        });
        natives.set(id, nid);
        return id;
      }
      const tid = setTimeout(() => {
        timers.delete(id);
        cb(performance.now());
      }, 32);
      timers.set(id, tid);
      return id;
    };
    window.cancelAnimationFrame = (id) => {
      if (timers.has(id)) {
        clearTimeout(timers.get(id));
        timers.delete(id);
      } else if (natives.has(id)) {
        const nid = natives.get(id);
        natives.delete(id);
        if (origCancel) origCancel(nid);
      } else if (origCancel) {
        origCancel(id);
      }
    };
  } catch (_) {}
})()"#;

#[cfg(desktop)]
const LOGIN_CAPTURE_INIT_JS: &str = r#"(() => {
  try {
    if (location.protocol !== 'https:') return;
    if (window !== window.top) return;
    const initHost = (location.hostname || '').toLowerCase();
    const isPrimaryHost = initHost === 'muse.ai' || initHost.endsWith('.muse.ai') || initHost === 'app.hark.com' || initHost.endsWith('.hark.com') || initHost === 'cue.im' || initHost.endsWith('.cue.im') || initHost === 'manus.im' || initHost.endsWith('.manus.im') || initHost === 'doubao.com' || initHost.endsWith('.doubao.com');
    const origFetch = window.fetch;
    const authCheck = window.__maamAuthCheck || {
      status: 'unknown',
      reason: '',
      checkedAt: 0,
      inflight: false
    };
    window.__maamAuthCheck = authCheck;
    const pageErrors = window.__maamPageErrors || [];
    window.__maamPageErrors = pageErrors;
    const pushPageErr = (kind, raw) => {
      try {
        const s = String(raw || '').replace(/\s+/g, ' ').trim().slice(0, 320);
        if (!s) return;
        pageErrors.push({ t: Date.now(), k: kind, m: s });
        if (pageErrors.length > 12) pageErrors.splice(0, pageErrors.length - 12);
      } catch (_) {}
    };
    try {
      window.addEventListener('error', (ev) => {
        pushPageErr('error', (ev && ev.message) || (ev && ev.error && ev.error.stack) || 'script error');
      }, true);
      window.addEventListener('unhandledrejection', (ev) => {
        const r = ev ? ev.reason : '';
        pushPageErr('rej', (r && (r.stack || r.message)) || r);
      });
      if (console && typeof console.error === 'function' && !console.__maamErrHooked) {
        const origConsoleErr = console.error.bind(console);
        console.__maamErrHooked = true;
        console.error = function(...args) {
          try {
            const msg = args.map((a) => {
              if (typeof a === 'string') return a;
              if (a && typeof a === 'object') return a.message || a.stack || JSON.stringify(a);
              return String(a);
            }).join(' ');
            pushPageErr('console', msg);
          } catch (_) {}
          return origConsoleErr(...args);
        };
      }
    } catch (_) {}
    const markAuthInvalid = (reason) => {
      authCheck.status = 'invalid';
      authCheck.reason = String(reason || 'unauthorized');
      authCheck.checkedAt = Date.now();
      window.__maamQuota = null;
      window.__maamQuotaDetail = null;
      try {
        localStorage.removeItem('__maam_cached_quota__');
        localStorage.removeItem('__maam_cached_quota_detail_v2__');
      } catch (_) {}
    };
    const markAuthOk = () => {
      authCheck.status = 'ok';
      authCheck.reason = '';
      authCheck.checkedAt = Date.now();
    };
    const BAD_EMAIL_RE = /^(?:support|privacy|help|legal|press|noreply|no-reply|info|security|contact|abuse|feedback|sales|terms|hello|team|admin|postmaster|notifications)@/i;
    const EMAIL_STRICT_RE = /^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$/;
    const PROVIDER_EMAIL_RE = /@(?:[a-z0-9-]+\.)?(?:muse\.ai|hark\.com|meta\.com|facebook\.com)$/i;
    const BAD_NAME_RE = /^(?:Meta|Muse|Hark|Button|Settings|Profile|Account|User|Avatar|Loading|Unknown|Hatch|Home|Chat|New Chat|Log in|Sign up|待登录账号|已登录账号|通用|设置)$/i;
    const isGoodEmail = (s) => {
      if (typeof s !== 'string') return false;
      const clean = s.trim().toLowerCase();
      return EMAIL_STRICT_RE.test(clean) && !BAD_EMAIL_RE.test(clean) && !clean.endsWith('@example.com') && !clean.endsWith('@sentry.io') && !clean.endsWith('@wixpress.com');
    };
    const recordApiEmail = (raw) => {
      if (!isGoodEmail(raw)) return;
      const clean = raw.trim().toLowerCase();
      if (!window.__maamApiEmail || (PROVIDER_EMAIL_RE.test(window.__maamApiEmail) && !PROVIDER_EMAIL_RE.test(clean))) {
        window.__maamApiEmail = clean;
      }
    };
    const recordApiName = (raw) => {
      if (typeof raw !== 'string') return;
      const clean = raw.replace(/\s+/g, ' ').trim();
      if (clean.length < 2 || clean.length > 60) return;
      if (/^https?:\/\//i.test(clean) || /^\d+$/.test(clean) || BAD_NAME_RE.test(clean)) return;
      if (!window.__maamApiName) {
        window.__maamApiName = clean;
      }
    };
    window.__maamRecordApiEmail = recordApiEmail;
    window.__maamRecordApiName = recordApiName;
    if (initHost === 'app.hark.com' || initHost.endsWith('.hark.com')) {
      try {
        if (document.documentElement && !document.documentElement.style.backgroundColor) {
          document.documentElement.style.backgroundColor = '#171d2f';
        }
      } catch (_) {}
    }
    const setQuota = (text, pct) => {
      if (!text) return;
      const cleanPct = typeof pct === 'number' && Number.isFinite(pct)
        ? Math.max(0, Math.min(100, Math.round(pct)))
        : null;
      const obj = { text: String(text).slice(0, 48), pct: cleanPct };
      window.__maamQuota = obj;
      try { localStorage.setItem('__maam_cached_quota__', JSON.stringify(obj)); } catch (_) {}
    };
    const saveDetail = (detail) => {
      if (!detail || !detail.planLabel) return;
      window.__maamQuotaDetail = detail;
      try { localStorage.setItem('__maam_cached_quota_detail_v2__', JSON.stringify(detail)); } catch (_) {}
      const rem = typeof detail.planUsedPercent === 'number'
        ? Math.max(0, Math.min(100, 100 - detail.planUsedPercent))
        : null;
      setQuota(detail.planValue || detail.planLabel, rem);
    };
    const formatHarkReset = (iso) => {
      if (!iso || typeof iso !== 'string') return null;
      const d = new Date(iso);
      if (Number.isNaN(d.getTime())) return null;
      const pad = (n) => String(n).padStart(2, '0');
      const hhmm = pad(d.getHours()) + ':' + pad(d.getMinutes());
      const now = new Date();
      const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
      const targetStart = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
      const diffDays = Math.round((targetStart - todayStart) / 86400000);
      if (diffDays === 0) return '今天 ' + hhmm + ' 重置';
      if (diffDays === 1) return '明天 ' + hhmm + ' 重置';
      if (d.getFullYear() === now.getFullYear()) {
        return (d.getMonth() + 1) + '月' + d.getDate() + '日 ' + hhmm + ' 重置';
      }
      return d.getFullYear() + '年' + (d.getMonth() + 1) + '月' + d.getDate() + '日 ' + hhmm + ' 重置';
    };
    const mapHarkSub = (node) => {
      if (!(location.hostname || '').toLowerCase().endsWith('hark.com')) return null;
      if (!node || typeof node !== 'object') return null;
      const meters = (node.meters && typeof node.meters === 'object' ? (node.meters.harkTokens || node.meters) : null)
        || (node.harkTokens && typeof node.harkTokens === 'object' ? node.harkTokens : null)
        || (('dailyLimit' in node || 'poolLimit' in node) ? node : null);
      if (meters && typeof meters === 'object' && (typeof meters.dailyLimit === 'number' || typeof meters.poolLimit === 'number')) {
        const rawPlan = (node.plan && typeof node.plan === 'object' && typeof node.plan.name === 'string' && node.plan.name.trim())
          || (typeof node.planName === 'string' && node.planName.trim())
          || (typeof node.plan === 'string' && node.plan.trim())
          || '';
        const shortPlan = rawPlan.replace(/^hark\s+/i, '').trim();
        const hasDaily = typeof meters.dailyLimit === 'number' && meters.dailyLimit > 0 && typeof meters.dailyUsed === 'number';
        const hasMonthly = typeof meters.poolLimit === 'number' && meters.poolLimit > 0 && typeof meters.poolUsed === 'number';
        if (hasDaily || hasMonthly) {
          const dailyPct = hasDaily ? Math.max(0, Math.min(100, Math.round((meters.dailyUsed / meters.dailyLimit) * 100))) : null;
          const monthlyPct = hasMonthly ? Math.max(0, Math.min(100, Math.round((meters.poolUsed / meters.poolLimit) * 100))) : null;
          if (hasDaily) {
            return {
              planLabel: shortPlan ? (shortPlan + ' · 每日') : '每日上限',
              planValue: '已使用 ' + dailyPct + '%',
              planSubtext: formatHarkReset(meters.dailyResetsAt),
              planUsedPercent: dailyPct,
              extraLabel: hasMonthly ? '每月上限' : null,
              extraValue: hasMonthly ? ('已使用 ' + monthlyPct + '%') : null,
              extraSubtext: hasMonthly ? formatHarkReset(meters.poolResetsAt) : null,
              extraUsedPercent: monthlyPct
            };
          }
          return {
            planLabel: shortPlan ? (shortPlan + ' · 每月') : '每月上限',
            planValue: '已使用 ' + monthlyPct + '%',
            planSubtext: formatHarkReset(meters.poolResetsAt),
            planUsedPercent: monthlyPct,
            extraLabel: null,
            extraValue: null,
            extraSubtext: null,
            extraUsedPercent: null
          };
        }
      }
      const u = node.usage || node.billing || node.credits || node.subscription || node;
      if (!u || typeof u !== 'object' || 'page' in u || 'items' in u || 'messages' in u) return null;
      const rem = u.remaining ?? u.remaining_credits ?? u.remainingCredits ?? u.credits_remaining ?? u.creditsRemaining ?? u.balance ?? u.creditBalance ?? u.left;
      const tot = u.total ?? u.limit ?? u.total_credits ?? u.totalCredits ?? u.max ?? u.allowance;
      const used = u.used ?? u.used_credits ?? u.usedCredits ?? u.consumed;
      const planName = u.plan_name || u.planName || u.plan || node.plan_name || node.planName || node.plan || (typeof node.tier === 'string' ? node.tier : null) || (typeof u.name === 'string' ? u.name : null) || 'Hark 额度';
      if (typeof rem === 'number' || typeof used === 'number') {
        let usedPct = null;
        let planVal = '';
        if (typeof tot === 'number' && tot > 0) {
          const actualUsed = typeof used === 'number' ? used : (tot - (typeof rem === 'number' ? rem : 0));
          usedPct = Math.max(0, Math.min(100, Math.round((actualUsed / tot) * 100)));
          planVal = '已使用 ' + usedPct + '%';
        } else if (typeof rem === 'number') {
          planVal = '剩余 ' + rem;
        }
        const resetsAt = u.resets_at ?? u.resetsAt;
        return {
          planLabel: String(planName),
          planValue: planVal,
          planSubtext: resetsAt ? ('将在 ' + new Date(resetsAt).toLocaleDateString() + ' 重置') : (u.period ? ('周期: ' + u.period) : null),
          planUsedPercent: usedPct,
          extraLabel: null,
          extraValue: null,
          extraSubtext: null,
          extraUsedPercent: null
        };
      }
      return null;
    };
    const mapSub = (node) => {
      if (!node || typeof node !== 'object') return null;
      const harkRes = mapHarkSub(node);
      if (harkRes) return harkRes;
      const s = (node.subscription && typeof node.subscription === 'object' && node.subscription.usage)
        ? node.subscription
        : node;
      const u = s.usage;
      if (!u || typeof u !== 'object') return null;
      if (!('state' in u) && !('percentUsed' in u) && !('percent_used' in u) && !('quotaStatus' in u) && !('quota_status' in u)) {
        return null;
      }
      const subType = s.subscriptionType || s.subscription_type || '';
      const tierName = (s.tier && typeof s.tier.name === 'string' && s.tier.name.trim()) || '';
      const planLabel = (typeof s.usageRowLabel === 'string' && s.usageRowLabel.trim())
        || (typeof s.usage_row_label === 'string' && s.usage_row_label.trim())
        || tierName
        || (subType === 'PAID' ? '订阅版' : subType === 'COMPLIMENTARY' ? '赠送版' : subType === 'FREE' ? '免费版' : '基础额度');
      const rawPct = typeof u.percentUsed === 'number' ? u.percentUsed : u.percent_used;
      const qStatus = u.quotaStatus || u.quota_status || '';
      let planUsedPercent = null;
      if (u.state !== 'UNLIMITED' && typeof rawPct === 'number' && Number.isFinite(rawPct)) {
        planUsedPercent = Math.max(0, Math.min(100, Math.round(rawPct)));
      } else if (qStatus === 'DEPLETED') {
        planUsedPercent = 100;
      }
      const rawVal = (typeof s.usageRowValueLabel === 'string' && s.usageRowValueLabel.trim())
        || (typeof s.usage_row_value_label === 'string' && s.usage_row_value_label.trim())
        || '';
      const planValue = rawVal
        || (u.state === 'UNLIMITED' ? '无限额度'
          : planUsedPercent !== null ? ('已使用 ' + planUsedPercent + '%')
          : qStatus === 'DEPLETED' ? '已用尽'
          : qStatus === 'LOW' ? '额度偏低'
          : '额度充足');
      let planSubtext = (typeof s.statusSubtitle === 'string' && s.statusSubtitle.trim())
        || (typeof s.status_subtitle === 'string' && s.status_subtitle.trim())
        || (typeof s.usageRowFooter === 'string' && s.usageRowFooter.trim())
        || (typeof s.usage_row_footer === 'string' && s.usage_row_footer.trim())
        || null;
      if (!planSubtext) {
        const rawReset = u.resetsAt ?? u.resets_at;
        if (typeof rawReset === 'number' && rawReset > 1000000000) {
          const ms = rawReset > 100000000000 ? rawReset : rawReset * 1000;
          const d = new Date(ms);
          if (!Number.isNaN(d.getTime())) {
            planSubtext = '将在 ' + (d.getMonth() + 1) + '月' + d.getDate() + '日重置';
          }
        }
      }
      const topupVal = (typeof s.topupRowValueLabel === 'string' && s.topupRowValueLabel.trim())
        || (typeof s.topup_row_value_label === 'string' && s.topup_row_value_label.trim())
        || '';
      const topupBal = typeof s.topupBalance === 'number' ? s.topupBalance : s.topup_balance;
      const topupTot = typeof s.topupTotal === 'number' ? s.topupTotal : s.topup_total;
      let extraLabel = null;
      let extraValue = null;
      let extraSubtext = null;
      let extraUsedPercent = null;
      if (topupVal || (typeof topupTot === 'number' && topupTot > 0)) {
        extraLabel = (typeof s.topupRowLabel === 'string' && s.topupRowLabel.trim())
          || (typeof s.topup_row_label === 'string' && s.topup_row_label.trim())
          || '额外的使用额度';
        if (typeof topupTot === 'number' && topupTot > 0 && typeof topupBal === 'number') {
          extraUsedPercent = Math.max(0, Math.min(100, Math.round(((topupTot - topupBal) / topupTot) * 100)));
        }
        extraValue = topupVal || (extraUsedPercent !== null ? ('已使用 ' + extraUsedPercent + '%') : null);
        extraSubtext = '从不过期';
      }
      return {
        planLabel,
        planValue,
        planSubtext,
        planUsedPercent,
        extraLabel,
        extraValue,
        extraSubtext,
        extraUsedPercent
      };
    };
    window.__maamMapSub = mapSub;
    window.__maamSaveDetail = saveDetail;

    const scanTpChunk = (chunk) => {
      if (!Array.isArray(chunk)) return;
      for (let i = 0; i < chunk.length; i++) {
        const item = chunk[i];
        if (Array.isArray(item)) {
          scanTpChunk(item);
          continue;
        }
        if (typeof item === 'function') {
          let src = '';
          try { src = Function.prototype.toString.call(item); } catch (_) { continue; }
          if (src.includes('fetchSubscriptionAction')) {
            const mAct = src.match(/createServerReference\)\("([0-9a-f]{32,64})"[^)]*"fetchSubscriptionAction"\)/);
            if (mAct) window.__maamSubActionId = mAct[1];
            if (i > 0 && typeof chunk[i - 1] === 'number') {
              window.__maamSubModId = chunk[i - 1];
            }
          }
          if (src.includes('preloadHatchSettingsData')) {
            const mPre = src.match(/\.A\((\d+)\)\.then\(\(\{preloadHatchSettingsData\b/);
            if (mPre) window.__maamPreloadModId = parseInt(mPre[1], 10);
          }
          if (src.includes('createServerReference')) {
            const reProf = /createServerReference\)\("([0-9a-f]{32,64})"[^)]*"((?:fetch|get)(?:User|Account|Profile|Viewer|Settings|Email|Identity|Me|CurrentUser|HatchUser|HatchProfile|HatchSettings|HatchEmail)[A-Za-z0-9_]*Action)"\)/g;
            let mp;
            while ((mp = reProf.exec(src)) !== null) {
              if (!Array.isArray(window.__maamProfileActions)) window.__maamProfileActions = [];
              if (!window.__maamProfileActions.includes(mp[1]) && window.__maamProfileActions.length < 5) {
                window.__maamProfileActions.push(mp[1]);
              }
            }
          }
        }
      }
    };

    if ((location.hostname || '').endsWith('muse.ai')) {
      try {
        const tpArr = Array.isArray(globalThis.TURBOPACK) ? globalThis.TURBOPACK : [];
        tpArr.forEach(scanTpChunk);
        const origArrPush = Array.prototype.push;
        tpArr.push = function(...items) {
          items.forEach(scanTpChunk);
          return origArrPush.apply(this, items);
        };
        let tpRuntime = (!Array.isArray(globalThis.TURBOPACK) && globalThis.TURBOPACK) ? globalThis.TURBOPACK : null;
        if (tpRuntime && typeof tpRuntime.push === 'function') {
          const origObjPush = tpRuntime.push.bind(tpRuntime);
          tpRuntime.push = function(...items) {
            items.forEach(scanTpChunk);
            return origObjPush(...items);
          };
        } else {
          Object.defineProperty(globalThis, 'TURBOPACK', {
            configurable: true,
            enumerable: true,
            get() {
              return tpRuntime || tpArr;
            },
            set(val) {
              if (val && typeof val === 'object' && !Array.isArray(val) && typeof val.push === 'function') {
                const origPush = val.push.bind(val);
                val.push = function(...items) {
                  items.forEach(scanTpChunk);
                  return origPush(...items);
                };
                tpRuntime = val;
              } else {
                tpRuntime = val;
              }
            }
          });
        }
      } catch (_) {}
    }

    window.__maamVerifySession = async (force) => {
      if (authCheck.inflight) return;
      const now = Date.now();
      if (!force && authCheck.checkedAt && now - authCheck.checkedAt < 12000) return;
      const curHost = (location.hostname || '').toLowerCase();
      const fetchFn = typeof origFetch === 'function' ? origFetch : window.fetch;
      if (typeof fetchFn !== 'function') return;
      authCheck.inflight = true;
      try {
        if (curHost === 'muse.ai' || curHost.endsWith('.muse.ai')) {
          const r1 = await fetchFn.call(window, '/api/client-version', {
            credentials: 'same-origin',
            cache: 'no-store',
            headers: { Accept: 'application/json' }
          });
          if (r1 && r1.status === 401) {
            markAuthInvalid('client_version_401');
            return;
          }
          if (r1 && r1.ok) {
            try { r1.clone().text().then(inspectText).catch(() => {}); } catch (_) {}
            const r2 = await fetchFn.call(window, '/api/auth/check', {
              method: 'POST',
              credentials: 'include',
              cache: 'no-store',
              headers: { Accept: 'application/json' }
            });
            if (r2 && (r2.status === 401 || r2.status === 403)) {
              markAuthInvalid('auth_check_' + r2.status);
              return;
            }
            if (r2 && r2.ok) {
              try { r2.clone().text().then(inspectText).catch(() => {}); } catch (_) {}
              markAuthOk();
              return;
            }
          }
          authCheck.checkedAt = Date.now();
          return;
        }
        if (curHost === 'app.hark.com' || curHost.endsWith('.hark.com')) {
          const r = await fetchFn.call(window, '/api/profile', {
            credentials: 'include',
            cache: 'no-store',
            headers: { Accept: 'application/json' }
          });
          if (r && r.status === 401) {
            markAuthInvalid('hark_profile_401');
            return;
          }
          if (r && r.ok) {
            try { r.clone().text().then(inspectText).catch(() => {}); } catch (_) {}
            markAuthOk();
            return;
          }
          authCheck.checkedAt = Date.now();
          return;
        }
        if (curHost === 'cue.im' || curHost.endsWith('.cue.im') || curHost === 'manus.im' || curHost.endsWith('.manus.im')) {
          const mTok = (document.cookie || '').match(/(?:^|;\s*)(?:cue_session_id|session_id)=([^;]+)/);
          const tok = mTok ? decodeURIComponent(mTok[1]).trim() : '';
          if (!tok) {
            markAuthInvalid('cue_no_token');
            return;
          }
          const r = await fetchFn.call(window, 'https://api.manus.im/user.v1.UserService/UserInfo', {
            method: 'POST',
            credentials: 'include',
            cache: 'no-store',
            headers: {
              'Content-Type': 'application/json',
              'Connect-Protocol-Version': '1',
              'x-product-name': 'manus-agents',
              'x-client-type': 'web',
              authorization: 'Bearer ' + tok
            },
            body: '{}'
          });
          if (r && (r.status === 401 || r.status === 403)) {
            markAuthInvalid('cue_userinfo_' + r.status);
            return;
          }
          if (r && r.ok) {
            const j = await r.json().catch(() => null);
            if (j && j.userId) {
              if (typeof j.email === 'string' && j.email.includes('@')) {
                window.__maamApiEmail = j.email.trim().toLowerCase();
              }
              const nm = (j.displayname || j.nickname || j.firstname || '').trim();
              if (nm) window.__maamApiName = nm;
              if (typeof j.avatar === 'string' && j.avatar.trim()) {
                window.__maamApiAvatar = j.avatar.trim();
              }
              markAuthOk();
              return;
            }
            markAuthInvalid('cue_no_userid');
            return;
          }
          authCheck.checkedAt = Date.now();
        } else if (curHost === 'doubao.com' || curHost.endsWith('.doubao.com')) {
          const r = await fetchFn.call(window, 'https://www.doubao.com/passport/account/info/v2/?aid=1068172', {
            credentials: 'include',
            cache: 'no-store',
            headers: { Accept: 'application/json' }
          });
          if (r && (r.status === 401 || r.status === 403)) {
            markAuthInvalid('doubao_' + r.status);
            return;
          }
          if (r && r.ok) {
            const j = await r.json().catch(() => null);
            const uid = j && j.data && j.data.user_id_str ? String(j.data.user_id_str).trim() : '';
            if (j && j.message === 'success' && uid) {
              const nm = String(j.data.screen_name || j.data.name || j.data.mobile || '').trim();
              if (nm) window.__maamApiName = nm;
              const av = String(j.data.avatar_url || '').trim();
              if (av) window.__maamApiAvatar = av;
              markAuthOk();
              return;
            }
            markAuthInvalid('doubao_unauth');
            return;
          }
          authCheck.checkedAt = Date.now();
        } else if (curHost === 'chatgpt.com' || curHost.endsWith('.chatgpt.com')) {
          const r = await fetchFn.call(window, 'https://chatgpt.com/api/auth/session', {
            credentials: 'include',
            cache: 'no-store',
            headers: { Accept: 'application/json' }
          });
          if (r && (r.status === 401 || r.status === 403)) {
            markAuthInvalid('dot_' + r.status);
            return;
          }
          if (r && r.ok) {
            const j = await r.json().catch(() => null);
            const tok = j && typeof j.accessToken === 'string' ? j.accessToken.trim() : '';
            if (tok) {
              const u = j.user || {};
              if (typeof u.email === 'string' && u.email.includes('@')) {
                window.__maamApiEmail = u.email.trim().toLowerCase();
              }
              const nm = String(u.name || '').trim();
              if (nm) window.__maamApiName = nm;
              const av = String(u.image || u.picture || '').trim();
              if (av) window.__maamApiAvatar = av;
              markAuthOk();
              return;
            }
            markAuthInvalid('dot_unauth');
            return;
          }
          authCheck.checkedAt = Date.now();
        }
      } catch (_) {
        authCheck.checkedAt = Date.now();
      } finally {
        authCheck.inflight = false;
      }
    };

    window.__maamRefreshBackendQuota = async (force) => {
      if (window.__maamQuotaInflight) return;
      const now = Date.now();
      if (!force && window.__maamQuotaFetchedAt && now - window.__maamQuotaFetchedAt < 90000) return;
      const curHost = (location.hostname || '').toLowerCase();
      if (curHost === 'app.hark.com' || curHost.endsWith('.hark.com')) {
        window.__maamQuotaInflight = true;
        try {
          const fetchFn = typeof origFetch === 'function' ? origFetch : window.fetch;
          const res = await fetchFn.call(window, '/api/billing/summary', {
            credentials: 'include',
            headers: { Accept: 'application/json' }
          });
          if (res && res.status === 401) {
            markAuthInvalid('hark_401');
          } else if (res && res.ok) {
            markAuthOk();
            const data = await res.json();
            const mapped = mapHarkSub(data);
            if (mapped) {
              window.__maamQuotaFetchedAt = Date.now();
              saveDetail(mapped);
            }
          }
          if (!window.__maamApiEmail && authCheck.status !== 'invalid') {
            try {
              const profRes = await fetchFn.call(window, '/api/profile', {
                credentials: 'include',
                headers: { Accept: 'application/json' }
              });
              if (profRes && profRes.status === 401) {
                markAuthInvalid('hark_401');
              } else if (profRes && profRes.ok) {
                markAuthOk();
                const prof = await profRes.json();
                if (prof && typeof prof.email === 'string' && prof.email.includes('@')) {
                  window.__maamApiEmail = prof.email.trim().toLowerCase();
                }
              }
            } catch (_) {}
          }
        } catch (_) {
        } finally {
          window.__maamQuotaInflight = false;
        }
        return;
      }
      const tpGlobal = globalThis.TURBOPACK;
      if (!tpGlobal || Array.isArray(tpGlobal) || typeof tpGlobal.push !== 'function') return;
      window.__maamQuotaInflight = true;
      try {
        if (!window.__maamTp) {
          tpGlobal.push(['__maam_init__', 999999991, (ctx) => { window.__maamTp = ctx; }]);
          tpGlobal.push(['__maam_run__', { otherChunks: [], runtimeModuleIds: [999999991] }]);
        }
        const tp = window.__maamTp;
        if (!tp) return;
        if (!window.__maamSubModId && !window.__maamPreloadModId && !window.__maamScriptsScanned) {
          window.__maamScriptsScanned = true;
          const scripts = Array.from(document.querySelectorAll('script[src*="/_next/static/"]'));
          for (const sc of scripts) {
            if (!sc.src) continue;
            try {
              const txt = await origFetch.call(window, sc.src, { cache: 'force-cache' }).then((r) => r.text());
              const mPre = txt.match(/\.A\((\d+)\)\.then\(\(\{preloadHatchSettingsData\b/);
              if (mPre) window.__maamPreloadModId = parseInt(mPre[1], 10);
              const mAct = txt.match(/createServerReference\)\("([0-9a-f]{32,64})"[^)]*"fetchSubscriptionAction"\)/);
              if (mAct) window.__maamSubActionId = mAct[1];
              if (window.__maamPreloadModId && window.__maamSubActionId) break;
            } catch (_) {}
          }
        }
        if (!window.__maamSubModId && window.__maamPreloadModId && typeof tp.A === 'function') {
          await tp.A(window.__maamPreloadModId).catch(() => {});
        }
        if (window.__maamSubModId && typeof tp.i === 'function') {
          const mod = tp.i(window.__maamSubModId);
          const fn = mod && (mod.f || mod.default || Object.values(mod).find((x) => typeof x === 'function'));
          if (typeof fn === 'function') {
            const res = await fn({ includeAgreement: true });
            inspectNode(res, 0, true);
            const mapped = mapSub(res);
            if (mapped) {
              markAuthOk();
              window.__maamQuotaFetchedAt = Date.now();
              saveDetail(mapped);
              return;
            }
          }
        }
        let callServerFn = null;
        if (tp.c && typeof tp.c.values === 'function') {
          for (const m of tp.c.values()) {
            if (m && m.exports && typeof m.exports.callServer === 'function') {
              callServerFn = m.exports.callServer;
              break;
            }
          }
        }
        const aid = window.__maamSubActionId || '40e0249eeae158685b6a8d0c3b203f53dd4f2c7d63';
        if (callServerFn && aid) {
          const res = await callServerFn(aid, [{ includeAgreement: true }]);
          inspectNode(res, 0, true);
          const mapped = mapSub(res);
          if (mapped) {
            markAuthOk();
            window.__maamQuotaFetchedAt = Date.now();
            saveDetail(mapped);
          }
        }
      } catch (err) {
        const msg = String(err && (err.message || err));
        if (/401|403|unauthenticated|unauthorized|authentication required|checkpoint/i.test(msg)) {
          markAuthInvalid('muse_sub_auth');
        }
      } finally {
        window.__maamQuotaInflight = false;
      }
    };

    window.__maamRefreshIdentity = async () => {
      if (!isPrimaryHost || window.__maamApiEmail || window.__maamIdFetchDone || window.__maamIdFetchInflight) return;
      window.__maamIdFetchInflight = true;
      try {
        const fetchFn = typeof origFetch === 'function' ? origFetch : window.fetch;
        const curHost = (location.hostname || '').toLowerCase();
        if (curHost === 'app.hark.com' || curHost.endsWith('.hark.com')) {
          if (typeof fetchFn === 'function') {
            try {
              const res = await fetchFn.call(window, '/api/profile', {
                credentials: 'include',
                cache: 'no-store',
                headers: { Accept: 'application/json' }
              });
              if (res && res.ok) {
                const txt = await res.text();
                inspectText(txt);
              }
            } catch (_) {}
          }
          return;
        }
        if (curHost === 'muse.ai' || curHost.endsWith('.muse.ai')) {
          if (typeof fetchFn === 'function') {
            try {
              const chk = await fetchFn.call(window, '/api/auth/check', {
                method: 'POST',
                credentials: 'include',
                cache: 'no-store',
                headers: { Accept: 'application/json' }
              });
              if (chk && chk.ok) {
                const txt = await chk.text();
                inspectText(txt);
              }
            } catch (_) {}
          }
          if (!window.__maamApiEmail) {
            const tpGlobal = globalThis.TURBOPACK;
            if (tpGlobal && !Array.isArray(tpGlobal) && typeof tpGlobal.push === 'function') {
              if (!window.__maamTp) {
                tpGlobal.push(['__maam_init__', 999999991, (ctx) => { window.__maamTp = ctx; }]);
                tpGlobal.push(['__maam_run__', { otherChunks: [], runtimeModuleIds: [999999991] }]);
              }
              const tp = window.__maamTp;
              if (tp && window.__maamPreloadModId && typeof tp.A === 'function') {
                try {
                  const preMod = await tp.A(window.__maamPreloadModId).catch(() => null);
                  if (preMod && typeof preMod.preloadHatchSettingsData === 'function') {
                    const preRes = await Promise.resolve(preMod.preloadHatchSettingsData()).catch(() => null);
                    if (preRes) inspectNode(preRes, 0, true);
                  }
                } catch (_) {}
              }
              if (!window.__maamApiEmail && tp && tp.c && typeof tp.c.values === 'function' && Array.isArray(window.__maamProfileActions)) {
                let callServerFn = null;
                for (const m of tp.c.values()) {
                  if (m && m.exports && typeof m.exports.callServer === 'function') {
                    callServerFn = m.exports.callServer;
                    break;
                  }
                }
                if (callServerFn) {
                  for (const aid of window.__maamProfileActions) {
                    try {
                      const actRes = await callServerFn(aid, []);
                      inspectNode(actRes, 0, true);
                      if (window.__maamApiEmail) break;
                    } catch (_) {}
                  }
                }
              }
            }
          }
        } else if (curHost === 'cue.im' || curHost.endsWith('.cue.im') || curHost === 'manus.im' || curHost.endsWith('.manus.im')) {
          if (typeof fetchFn === 'function') {
            try {
              const mTok = (document.cookie || '').match(/(?:^|;\s*)(?:cue_session_id|session_id)=([^;]+)/);
              const tok = mTok ? decodeURIComponent(mTok[1]).trim() : '';
              if (tok) {
                const res = await fetchFn.call(window, 'https://api.manus.im/user.v1.UserService/UserInfo', {
                  method: 'POST',
                  credentials: 'include',
                  cache: 'no-store',
                  headers: {
                    'Content-Type': 'application/json',
                    'Connect-Protocol-Version': '1',
                    'x-product-name': 'manus-agents',
                    'x-client-type': 'web',
                    authorization: 'Bearer ' + tok
                  },
                  body: '{}'
                });
                if (res && res.ok) {
                  const j = await res.json().catch(() => null);
                  if (j && j.userId) {
                    if (typeof j.email === 'string' && j.email.includes('@')) {
                      window.__maamApiEmail = j.email.trim().toLowerCase();
                    }
                    const nm = (j.displayname || j.nickname || j.firstname || '').trim();
                    if (nm) window.__maamApiName = nm;
                    if (typeof j.avatar === 'string' && j.avatar.trim()) {
                      window.__maamApiAvatar = j.avatar.trim();
                    }
                    markAuthOk();
                  }
                }
              }
            } catch (_) {}
          }
        }
      } catch (_) {
      } finally {
        window.__maamIdFetchInflight = false;
        window.__maamIdFetchDone = true;
      }
    };

    const inspectNode = (node, depth, skipSub) => {
      if (!node || typeof node !== 'object' || depth > 10) return;
      if (Array.isArray(node)) {
        for (let i = 0; i < node.length && i < 30; i++) inspectNode(node[i], depth + 1, skipSub);
        return;
      }
      const EMAIL_KEYS = [
        'email', 'user_email', 'userEmail', 'contact_email', 'contactEmail',
        'primary_email', 'primaryEmail', 'email_address', 'emailAddress',
        'billing_email', 'billingEmail', 'customer_email', 'customerEmail',
        'login_email', 'loginEmail', 'account_email', 'accountEmail',
        'verified_email', 'verifiedEmail', 'display_label', 'displayLabel',
        'contact_point', 'contactPoint'
      ];
      for (const ek of EMAIL_KEYS) {
        if (typeof node[ek] === 'string' && node[ek].includes('@')) {
          recordApiEmail(node[ek]);
        }
      }
      const hasUserHint =
        'user_id' in node || 'userId' in node || 'viewer_id' in node || 'viewerId' in node ||
        'profile_pic_url' in node || 'profilePictureUrl' in node || 'avatar_url' in node || 'avatarUrl' in node ||
        'linked_accounts' in node || 'linkedAccounts' in node || 'account_type' in node || 'accountType' in node ||
        'subscriptionType' in node || 'subscription_type' in node || 'is_verified' in node ||
        'username' in node || 'user_name' in node || 'email' in node;
      if (hasUserHint) {
        const NAME_KEYS = ['display_name', 'displayName', 'full_name', 'fullName', 'username', 'user_name', 'userName', 'preferred_username', 'name'];
        for (const nk of NAME_KEYS) {
          if (typeof node[nk] === 'string') {
            recordApiName(node[nk]);
          }
        }
      }
      if (typeof node.avatar_url === 'string' && node.avatar_url.startsWith('http')) {
        window.__maamApiAvatar = node.avatar_url;
      }
      if (typeof node.picture === 'string' && node.picture.startsWith('http')) {
        window.__maamApiAvatar = node.picture;
      }
      let nextSkipSub = Boolean(skipSub);
      if (!nextSkipSub) {
        const mapped = mapSub(node);
        if (mapped) {
          saveDetail(mapped);
          nextSkipSub = true;
        }
      }
      const remCredits = node.remaining_credits ?? node.credits_remaining ?? node.credit_balance ?? node.quota_remaining;
      if (typeof remCredits === 'number' && Number.isFinite(remCredits)) {
        const total = node.total_credits ?? node.monthly_limit ?? node.quota_limit;
        if (typeof total === 'number' && total > 0) {
          const pct = Math.max(0, Math.min(100, Math.round((remCredits / total) * 100)));
          setQuota('剩余 ' + remCredits + '/' + total, pct);
        } else {
          setQuota('剩余额度 ' + remCredits, null);
        }
      }
      if (node.code === 'out_of_credits' || node.error === 'rate_limit_exceeded') {
        setQuota('额度已用尽', 0);
      }
      const keys = Object.keys(node);
      for (let i = 0; i < keys.length && i < 40; i++) {
        const v = node[keys[i]];
        if (v && typeof v === 'object') inspectNode(v, depth + 1, nextSkipSub);
      }
    };
    const inspectText = (txt) => {
      if (typeof txt !== 'string' || txt.length < 2 || txt.length > 600000) return;
      if (txt.includes('@')) {
        const keyedEmailRe = /\\?"(?:email|user_email|userEmail|contact_email|contactEmail|primary_email|primaryEmail|email_address|emailAddress|billing_email|billingEmail|customer_email|customerEmail|login_email|loginEmail|account_email|accountEmail|verified_email|verifiedEmail|display_label|displayLabel|contact_point|contactPoint)\\?"\s*:\s*\\?"([a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,})\\?"/g;
        let km;
        while ((km = keyedEmailRe.exec(txt)) !== null) {
          recordApiEmail(km[1]);
        }
      }
      if (/email|user_id|userId|viewer|profile|account/i.test(txt)) {
        const keyedNameRe = /\\?"(?:display_name|displayName|full_name|fullName|preferred_username)\\?"\s*:\s*\\?"([^"\\]{2,60})\\?"/g;
        let nm;
        while ((nm = keyedNameRe.exec(txt)) !== null) {
          recordApiName(nm[1]);
        }
      }
      if (!/percent_used|percentUsed|quota_status|quotaStatus|usage_row_value_label|usageRowValueLabel|topup_balance|topupBalance|remaining_credits|credit_balance|out_of_credits|UNLIMITED|email|credits|allowance|balance|usage|tokens|billing|subscription|harkTokens|dailyLimit|dailyUsed|poolLimit|poolUsed|dailyResetsAt|poolResetsAt|meters|displayName|display_name/i.test(txt)) return;
      try {
        inspectNode(JSON.parse(txt), 0, false);
        return;
      } catch (_) {}
      const lines = txt.split('\n');
      for (let i = 0; i < lines.length && i < 400; i++) {
        const idx = lines[i].indexOf(':');
        if (idx > 0 && idx < 16) {
          const rest = lines[i].slice(idx + 1).trim();
          if (rest.startsWith('{') || rest.startsWith('[')) {
            try { inspectNode(JSON.parse(rest), 0, false); } catch (_) {}
          }
        }
      }
    };
    if (isPrimaryHost) {
      if (typeof origFetch === 'function') {
        window.fetch = function(...args) {
          const reqUrl = typeof args[0] === 'string' ? args[0] : (args[0] && args[0].url) || '';
          const p = origFetch.apply(this, args);
          p.then((res) => {
            try {
              let reqPath = null;
              try {
                const parsedUrl = new URL(reqUrl || '', location.origin);
                if (
                  (parsedUrl.origin === location.origin && parsedUrl.pathname.startsWith('/api/')) ||
                  (parsedUrl.hostname === 'api.manus.im' && parsedUrl.pathname.startsWith('/'))
                ) {
                  reqPath = parsedUrl.pathname;
                }
              } catch (_) {}
              const ct = (res.headers && res.headers.get('content-type')) || '';
              if (
                reqPath &&
                reqPath !== '/api/logout' &&
                reqPath !== '/api/auth/checkpoint/terminate' &&
                !reqPath.startsWith('/api/falco') &&
                reqPath !== '/api/metaconfig/exposure_sessionless' &&
                !reqPath.startsWith('/api/marketing/')
              ) {
                if (res.status === 401) {
                  if (initHost.endsWith('muse.ai') && reqPath !== '/api/auth/check' && reqPath !== '/api/client-version') {
                    if (typeof window.__maamVerifySession === 'function') {
                      window.__maamVerifySession(true);
                    }
                  } else {
                    markAuthInvalid('http_401');
                  }
                } else if (res.status === 403 && initHost.endsWith('muse.ai')) {
                  if (reqPath === '/api/auth/check') {
                    markAuthInvalid('auth_check_403');
                  } else if (ct.includes('json')) {
                    res.clone().text().then((body) => {
                      if (/"type"\s*:\s*"checkpointRequired"|"error"\s*:\s*"Authentication required"|"invalidation"/i.test(body)) {
                        markAuthInvalid('auth_403');
                      }
                    }).catch(() => {});
                  }
                } else if (
                  res.ok &&
                  (reqPath === '/api/client-version' ||
                    reqPath === '/api/auth/check' ||
                    reqPath === '/api/profile' ||
                    reqPath === '/api/billing/summary' ||
                    reqPath === '/user.v1.UserService/UserInfo' ||
                    reqPath.startsWith('/agents.v1.AgentsService/') ||
                    reqPath.startsWith('/api/messages') ||
                    reqPath.startsWith('/api/chat'))
                ) {
                  markAuthOk();
                }
              }
              if (!ct.includes('event-stream') && !ct.includes('ndjson') && (ct.includes('json') || ct.includes('text'))) {
                res.clone().text().then(inspectText).catch(() => {});
              }
              if (reqUrl.includes('/api/chat') || reqUrl.includes('/api/messages')) {
                clearTimeout(window.__maamPostChatTimer);
                window.__maamPostChatTimer = setTimeout(() => {
                  if (typeof window.__maamRefreshBackendQuota === 'function') {
                    window.__maamRefreshBackendQuota(true);
                  }
                }, 8000);
              }
            } catch (_) {}
          }).catch(() => {});
          return p;
        };
      }
      const OrigWS = window.WebSocket;
      const skipWsHook = initHost === 'muse.ai' || initHost.endsWith('.muse.ai');
      if (!skipWsHook && typeof OrigWS === 'function') {
        window.WebSocket = new Proxy(OrigWS, {
          construct(target, args, newTarget) {
            const ws = Reflect.construct(target, args, newTarget);
            ws.addEventListener('message', (ev) => {
              if (typeof ev.data === 'string') inspectText(ev.data);
            });
            return ws;
          }
        });
      }

      if (!window.__maamAutoApproveWatcher) {
        window.__maamAutoApproveWatcher = true;
        const DANGER_RE = /删除|移除|注销|清空|退出登录|退出账户|确认退出|支付|付款|购买|订阅|充值|转账|密码|更改邮箱|停用|封禁|delete|remove|logout|log out|sign out|payment|purchase|billing|checkout|subscribe|charge|transfer|password|deactivate|reset account/i;
        const PROMPT_RE = /授权|审批|权限|批准|请求允许|请求执行|需要你的允许|需要您的允许|需要确认|是否(?:允许|批准|授权|同意)|要允许|你的助手想要|助手想要|想(?:要|使用|访问|运行|执行|打开|上传|下载|读取|写入|查看|获取|调用|连接|发送)|允许.{0,24}(?:此操作|此次|使用|运行|执行|访问|操作|工具|命令|浏览|上传|下载|读取|写入|修改|打开|连接|发送|调用|查看|获取)|approve|approval|authorize|permission|wants to|would like to|asks? to|needs approval|allow\s+.{0,32}\bto\b|allow\s+.{0,24}(?:this|use|run|execute|access|tool|command|browser|upload|download|read|write|open|connect|send)/i;
        const SINGLE_APPROVE_BTN_RE = /^(?:允许(?!.*(?:始终|总是))[^，。！？]{0,10}|本次允许|仅允许一次|批准(?!.*(?:始终|总是))[^，。！？]{0,10}|同意(?:并继续)?|确认授权|确认允许|继续执行|allow(?!\s+always)(?:\s+(?:once|this\s+time|this\s+\w+|access|upload|download|run|execute|use))?|approve(?:\s+(?:once|this\s+\w+))?|authorize|grant)$/i;
        const APPROVE_BTN_RE = /^(?:(?:允许|本次允许|仅允许一次|始终允许|总是允许|批准|始终批准)[^，。！？]{0,18}|同意(?:并继续)?|确认授权|确认允许|继续执行|(?:allow|always\s+allow|approve|always\s+approve|authorize|grant)(?:\s+[\w\s'-]{1,28})?)$/i;
        const REJECT_BTN_RE = /^(?:(?:拒绝|不允许|不批准)[^，。！？]{0,12}|取消|暂不|以后再说|(?:deny|decline|reject|don't allow|do not allow)(?:\s+[\w\s'-]{1,20})?|cancel|block|never|not now)$/i;
        const MODAL_BOX_SEL = '[role="dialog"], [role="alertdialog"], [aria-modal="true"], dialog, [class*="permission" i], [class*="approval" i], [class*="approve" i], [class*="authorize" i], [class*="consent" i], [data-testid*="approv" i], [data-testid*="permiss" i]';
        const clickedAt = new WeakMap();
        const getBtnLabel = (b) => ((b.innerText || b.textContent || b.getAttribute('aria-label') || '') + '').replace(/\s+/g, ' ').trim();
        const isElVisible = (el) => {
          if (!el || !el.isConnected) return false;
          const r = el.getBoundingClientRect();
          if (r.width < 16 || r.height < 14) return false;
          let cur = el;
          for (let d = 0; cur && cur.nodeType === 1 && d < 8; d++) {
            try {
              const st = getComputedStyle(cur);
              if (st.display === 'none' || st.visibility === 'hidden') return false;
              const op = parseFloat(st.opacity);
              if (!Number.isNaN(op) && op < 0.05) return false;
            } catch (_) {}
            cur = cur.parentElement;
          }
          return true;
        };
        const isActionableBtn = (b) => {
          if (!isElVisible(b) || b.disabled || b.getAttribute('aria-disabled') === 'true') return false;
          if (b.closest && b.closest('nav, aside')) return false;
          return true;
        };
        const findApprovalTarget = () => {
          try {
            const allBtns = document.querySelectorAll('button, [role="button"]');
            for (const b of allBtns) {
              if (!isActionableBtn(b)) continue;
              const lbl = getBtnLabel(b);
              if (!APPROVE_BTN_RE.test(lbl) || REJECT_BTN_RE.test(lbl) || DANGER_RE.test(lbl)) continue;
              let cur = b.parentElement;
              for (let step = 0; step < 7 && cur && cur !== document.body && cur !== document.documentElement; step++) {
                if (cur.tagName === 'NAV' || cur.tagName === 'ASIDE') break;
                let isModal = false;
                try { isModal = typeof cur.matches === 'function' && cur.matches(MODAL_BOX_SEL); } catch (_) {}
                if (!isModal && cur.querySelector && cur.querySelector('textarea, [contenteditable="true"]')) break;
                const txt = (cur.innerText || cur.textContent || '').trim();
                if (txt.length > 2200) break;
                if (txt.length >= 6) {
                  if (DANGER_RE.test(txt)) break;
                  if (PROMPT_RE.test(txt)) {
                    const boxBtns = Array.from(cur.querySelectorAll('button, [role="button"]')).filter(isActionableBtn);
                    const hasReject = boxBtns.some((x) => REJECT_BTN_RE.test(getBtnLabel(x)));
                    if (hasReject || isModal) {
                      const approveBtns = boxBtns.filter((x) => {
                        const xLbl = getBtnLabel(x);
                        return APPROVE_BTN_RE.test(xLbl) && !REJECT_BTN_RE.test(xLbl) && !DANGER_RE.test(xLbl);
                      });
                      if (approveBtns.length > 0) {
                        const picked = approveBtns.find((x) => SINGLE_APPROVE_BTN_RE.test(getBtnLabel(x))) || approveBtns[0];
                        return { box: cur, button: picked, text: txt };
                      }
                    }
                  }
                }
                cur = cur.parentElement;
              }
            }
          } catch (_) {}
          return null;
        };
        window.__maamFindAuthPrompt = () => {
          const target = findApprovalTarget();
          return target ? target.text.slice(0, 140) : '';
        };
        window.__maamScanAutoApprove = () => {
          if (window.__maamAutoApprove !== true) return false;
          const target = findApprovalTarget();
          if (!target) return false;
          const now = Date.now();
          const last = clickedAt.get(target.button) || 0;
          if (now - last < 4000) return false;
          clickedAt.set(target.button, now);
          target.button.click();
          return true;
        };
        let approveTimer = null;
        const scheduleAutoApproveScan = () => {
          if (window.__maamAutoApprove !== true || approveTimer) return;
          approveTimer = setTimeout(() => {
            approveTimer = null;
            window.__maamScanAutoApprove();
          }, 250);
        };
        const startObserver = () => {
          try {
            if (!document.documentElement) return;
            const obs = new MutationObserver(() => scheduleAutoApproveScan());
            obs.observe(document.documentElement, { childList: true, subtree: true });
          } catch (_) {}
        };
        if (document.documentElement) {
          startObserver();
        } else {
          document.addEventListener('DOMContentLoaded', startObserver, { once: true });
        }
        setInterval(() => {
          if (window.__maamAutoApprove === true) {
            window.__maamScanAutoApprove();
          }
        }, 1200);
      }
    }
    const capture = (el) => {
      if (!el || typeof el.value !== 'string') return;
      const v = el.value.trim();
      if (/^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$/.test(v)) {
        window.__maamTypedIdentity = v.toLowerCase();
        try { sessionStorage.setItem('__maam_typed_identity__', window.__maamTypedIdentity); } catch (_) {}
      } else if (/^\+?\d[\d\s-]{6,16}$/.test(v) && (el.type === 'tel' || /手机|phone|tel/i.test(el.placeholder || el.name || ''))) {
        window.__maamTypedPhone = v.replace(/\s+/g, '');
        try { sessionStorage.setItem('__maam_typed_phone__', window.__maamTypedPhone); } catch (_) {}
      }
    };
    document.addEventListener('input', (e) => capture(e.target), true);
    document.addEventListener('change', (e) => capture(e.target), true);
    document.addEventListener('blur', (e) => capture(e.target), true);
    document.addEventListener('submit', () => {
      document.querySelectorAll('input').forEach(capture);
    }, true);
    window.addEventListener('keydown', (e) => {
      if ((e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey) {
        const m = e.key && e.key.match(/^[1-9]$/);
        if (m) {
          window.__maamPendingHotkey = parseInt(m[0], 10);
        }
      }
    }, true);
  } catch (_) {}
})();"#;

#[cfg(desktop)]
const DOM_PAINT_READY_JS: &str = r#"(() => {
  try {
    if (location.href === 'about:blank') return false;
    if (document.readyState !== 'complete') return false;
    const body = document.body;
    if (!body) return false;
    const sheets = document.querySelectorAll('link[rel~="stylesheet"]');
    for (const l of sheets) {
      if (l.disabled) continue;
      if ((l.media || '').toLowerCase() === 'print') continue;
      if (l.sheet === null) return false;
    }
    const host = (location.hostname || '').toLowerCase();
    const isHark = host === 'app.hark.com' || host.endsWith('.hark.com');
    const isMuse =
      host === 'muse.ai' ||
      host.endsWith('.muse.ai') ||
      host === 'meta.com' ||
      host.endsWith('.meta.com');
    const vw = window.innerWidth || document.documentElement.clientWidth || 0;
    const vh = window.innerHeight || document.documentElement.clientHeight || 0;
    const isTrulyVisible = (el) => {
      if (!el) return false;
      const r = el.getBoundingClientRect();
      if (r.width < 16 || r.height < 16) return false;
      if (vw > 0 && vh > 0 && (r.bottom <= 0 || r.right <= 0 || r.top >= vh || r.left >= vw)) {
        return false;
      }
      let cur = el;
      for (let d = 0; cur && cur.nodeType === 1 && d < 8; d++) {
        try {
          const st = getComputedStyle(cur);
          if (st.display === 'none' || st.visibility === 'hidden') return false;
          const op = parseFloat(st.opacity);
          if (!Number.isNaN(op) && op < 0.05) return false;
        } catch (_) {}
        cur = cur.parentElement;
      }
      return true;
    };
    const isLoadingPlaceholderEl = (el) => {
      if (!el) return false;
      const role = (el.getAttribute && el.getAttribute('role')) || '';
      const busy = (el.getAttribute && el.getAttribute('aria-busy')) || '';
      const aria = (el.getAttribute && el.getAttribute('aria-label')) || '';
      const cls =
        typeof el.className === 'string'
          ? el.className
          : (el.getAttribute && el.getAttribute('class')) || '';
      if (role === 'progressbar' || busy === 'true') return true;
      return /spinner|skeleton|shimmer|loader|loading/i.test(`${cls} ${aria}`);
    };
    const isLoadingOnlyText = (t) => {
      const s = (t || '').trim();
      if (!s) return true;
      return /^(loading|加载中|正在加载|请稍候|please wait|\.{1,3}|meta|muse|hark)$/i.test(s);
    };

    let domReady = false;
    if (isHark) {
      const root = document.getElementById('root');
      const rootText = root ? (root.innerText || '').trim() : '';
      if (!(rootText.length < 4 && (body.innerText || '').trim() === 'Unauthorized')) {
        let ready = true;
        if (root) {
          let rootReady = rootText.length >= 2;
          if (!rootReady) {
            const uiEls = root.querySelectorAll('input, button, textarea, [contenteditable="true"], svg, img');
            for (let i = 0; i < uiEls.length && i < 30; i++) {
              if (isTrulyVisible(uiEls[i])) {
                rootReady = true;
                break;
              }
            }
          }
          if (!rootReady) ready = false;
        }
        if (ready && window.__harkSky && !window.__harkSky.painted) {
          const gl = document.getElementById('gl');
          if (gl) {
            try {
              if (getComputedStyle(gl).visibility === 'hidden') ready = false;
            } catch (_) {}
          }
        }
        domReady = ready;
      }
    } else {
      const bodyText = (body.innerText || '').trim();
      const interactiveSel = 'input:not([type="hidden"]), textarea, [contenteditable="true"], button, [role="button"], a[href]';
      const hasVisibleInteractive = (sel) => {
        const els = body.querySelectorAll(sel);
        for (let i = 0; i < els.length && i < 60; i++) {
          const el = els[i];
          if (isLoadingPlaceholderEl(el)) continue;
          if (el.tagName === 'IFRAME') {
            const r = el.getBoundingClientRect();
            if (r.width < 100 || r.height < 100) continue;
          }
          if (isTrulyVisible(el)) return true;
        }
        return false;
      };
      if (isMuse) {
        const hasControl = hasVisibleInteractive(interactiveSel);
        const hasInput = hasVisibleInteractive('input:not([type="hidden"]), textarea, [contenteditable="true"]');
        const hasText = bodyText.length >= 12 && !isLoadingOnlyText(bodyText);
        domReady = hasControl && (hasText || hasInput);
      } else {
        const hasContentText = bodyText.length >= 20 && !isLoadingOnlyText(bodyText);
        const hasLayoutOrContent = hasVisibleInteractive('main, article, section, form, nav, header, input:not([type="hidden"]), textarea, [contenteditable="true"], button, [role="button"], a[href], img, canvas, video, iframe');
        const hasDirectControl = hasVisibleInteractive('input:not([type="hidden"]), textarea, [contenteditable="true"], button, [role="button"], iframe');
        domReady = (hasContentText && hasLayoutOrContent) || hasDirectControl;
      }
    }

    if (!domReady) {
      window.__maamReadySince = 0;
      window.__maamReadyFrames = 0;
      return false;
    }

    if (!window.__maamReadySince) {
      window.__maamReadySince = Date.now();
      window.__maamReadyFrames = 0;
      if (typeof requestAnimationFrame === 'function') {
        const step = () => {
          window.__maamReadyFrames = (window.__maamReadyFrames || 0) + 1;
          if ((window.__maamReadyFrames || 0) < 3) {
            requestAnimationFrame(step);
          }
        };
        requestAnimationFrame(step);
      }
      return false;
    }

    if (document.visibilityState === 'hidden') {
      return (Date.now() - window.__maamReadySince) >= 350;
    }
    return (window.__maamReadyFrames || 0) >= 2 || (Date.now() - window.__maamReadySince) >= 600;
  } catch (_) {
    return false;
  }
})()"#;

#[cfg(desktop)]
const IDENTITY_PROBE_JS: &str = r#"(() => {
  try {
    const pendingHotkey = window.__maamPendingHotkey || null;
    window.__maamPendingHotkey = null;
    document.querySelectorAll('input').forEach((el) => {
      const v = (el.value || '').trim();
      if (/^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$/.test(v)) {
        window.__maamTypedIdentity = v.toLowerCase();
        try { sessionStorage.setItem('__maam_typed_identity__', window.__maamTypedIdentity); } catch (_) {}
      }
    });
    let typed = window.__maamTypedIdentity || '';
    let phone = window.__maamTypedPhone || '';
    try {
      typed = typed || sessionStorage.getItem('__maam_typed_identity__') || '';
      phone = phone || sessionStorage.getItem('__maam_typed_phone__') || '';
    } catch (_) {}
    const host = (location.hostname || '').toLowerCase();
    const path = (location.pathname || '').toLowerCase();
    const isPrimary =
      host === 'muse.ai' || host.endsWith('.muse.ai') ||
      host === 'app.hark.com' || host.endsWith('.hark.com') ||
      host === 'cue.im' || host.endsWith('.cue.im') ||
      host === 'manus.im' || host.endsWith('.manus.im') ||
      host === 'doubao.com' || host.endsWith('.doubao.com');
    const isMetaAccountCenter = host === 'accountscenter.meta.com';
    const isExternalLoginHost =
      host === 'meta.com' || host.endsWith('.meta.com') ||
      host === 'facebook.com' || host.endsWith('.facebook.com') ||
      host === 'appleid.apple.com';
    const makeLoggedOut = (staleSession = false) => {
      window.__maamQuota = null;
      window.__maamQuotaDetail = null;
      try {
        localStorage.removeItem('__maam_cached_quota__');
        localStorage.removeItem('__maam_cached_quota_detail_v2__');
      } catch (_) {}
      return JSON.stringify({ auth: false, loggedOut: true, staleSession: Boolean(staleSession), pageError: '', typed: typed || phone, email: '', displayName: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null, pendingHotkey });
    };
    const makeLoading = () => JSON.stringify({ auth: false, loggedOut: false, staleSession: false, pageError: '', pageDiag: '', typed: typed || phone, email: '', displayName: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null, pendingHotkey });
    const makePageError = (msg) => {
      let pageDiag = '';
      try {
        const net = (window.__maamNet && Array.isArray(window.__maamNet.entries))
          ? window.__maamNet.entries.slice(-18).map((e) => ({
              m: e.method,
              u: e.url,
              s: e.status,
              ct: e.contentType,
              err: e.errorSnippet
            }))
          : [];
        const perfFailed = (performance && typeof performance.getEntriesByType === 'function')
          ? performance.getEntriesByType('resource')
              .filter((r) => typeof r.responseStatus === 'number' && r.responseStatus >= 400)
              .slice(-10)
              .map((r) => ({ u: String(r.name || '').slice(0, 140), s: r.responseStatus }))
          : [];
        const digests = [];
        document.querySelectorAll('script').forEach((sc) => {
          const t = sc.textContent || '';
          if (t.includes('digest') || t.includes('NEXT_HTTP_ERROR_FALLBACK') || t.includes('Error')) {
            const idx = t.indexOf('digest');
            if (idx >= 0) digests.push(t.slice(Math.max(0, idx - 40), idx + 140));
          }
        });
        pageDiag = JSON.stringify({
          url: location.href,
          auth: window.__maamAuthCheck || null,
          errors: (window.__maamPageErrors || []).slice(-10),
          ws: (window.__maamNet && window.__maamNet.wsEvents) ? window.__maamNet.wsEvents.slice(-8) : [],
          perfFailed,
          digests: digests.slice(0, 5),
          net,
          body: ((document.body && document.body.innerText) || '').slice(0, 300),
          html: ((document.querySelector('main') || document.body) ? ((document.querySelector('main') || document.body).innerHTML || '').slice(0, 500) : '')
        });
      } catch (_) {}
      return JSON.stringify({ auth: false, loggedOut: false, staleSession: false, pageError: String(msg || ''), pageDiag, typed: typed || phone, email: '', displayName: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null, pendingHotkey });
    };
    if (document.readyState === 'loading') {
      return makeLoading();
    }
    const loginInputs = document.querySelectorAll('input[type="email"], input[type="password"], input[type="tel"], input[autocomplete="one-time-code"], input[autocomplete*="email" i], input[inputmode="email"], input[inputmode="numeric"], input[name*="email" i], input[name*="phone" i], input[name*="code" i], input[name*="otp" i], input[id*="email" i], input[id*="code" i], input[id*="otp" i], input[maxlength="1"], input[maxlength="6"], input[placeholder*="邮箱"], input[placeholder*="手机"], input[placeholder*="验证码"], input[placeholder*="email" i], input[placeholder*="phone" i], input[placeholder*="code" i], input[aria-label*="邮箱"], input[aria-label*="验证码"], input[aria-label*="email" i], input[aria-label*="code" i]');
    const hasVisibleLoginInput = () => {
      for (const inp of loginInputs) {
        if (inp.disabled || inp.readOnly) continue;
        const r = inp.getBoundingClientRect();
        if (r.width > 20 && r.height > 15) return true;
      }
      return false;
    };
    const activeEl = document.activeElement;
    const hasFocusedInput = Boolean(activeEl && activeEl.tagName === 'INPUT' && !activeEl.disabled && !activeEl.readOnly);
    const hasChatComposer = Array.from(document.querySelectorAll('textarea, [contenteditable="true"]')).some((el) => {
      if (el.disabled || el.readOnly) return false;
      const r = el.getBoundingClientRect();
      return r.width > 120 && r.height > 20;
    });
    if (isExternalLoginHost) {
      if (/^\/(login|signin|signup|auth)\b/.test(path) || hasVisibleLoginInput()) {
        return makeLoggedOut(false);
      }
      if (isMetaAccountCenter && document.readyState !== 'loading') {
        const metaBodyText = (document.body && document.body.innerText) || '';
        const badMeta = /^(support|privacy|help|legal|press|noreply|no-reply|info|security|contact|abuse|feedback|sales|terms|hello|team|admin|postmaster|notifications)@/i;
        const providerMeta = /@(?:[a-z0-9-]+\.)?(?:muse\.ai|hark\.com|meta\.com|facebook\.com)$/i;
        const metaEmailRe = /[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}/g;
        const metaCands = [];
        const pushMetaRaw = (raw) => {
          if (typeof raw !== 'string' || !raw.includes('@')) return;
          const m = raw.match(metaEmailRe);
          if (m) metaCands.push(...m);
        };
        document.querySelectorAll('[data-email],[aria-label*="@"],[title*="@"],a[href^="mailto:"]').forEach((el) => {
          const raw = (el.getAttribute('data-email') || el.getAttribute('aria-label') || el.getAttribute('title') || el.getAttribute('href') || '').replace(/^mailto:/i, '');
          pushMetaRaw(raw);
        });
        pushMetaRaw(metaBodyText);
        if (metaCands.length === 0) {
          document.querySelectorAll('script[type="application/json"]').forEach((sc) => {
            const txt = sc.textContent || '';
            if (txt && txt.includes('@') && txt.length < 200000) pushMetaRaw(txt);
          });
        }
        const validMeta = [];
        for (const c of metaCands) {
          const clean = String(c || '').toLowerCase();
          if (clean && !badMeta.test(clean) && !clean.endsWith('@example.com') && !clean.endsWith('@sentry.io') && !clean.endsWith('@wixpress.com')) {
            if (!validMeta.includes(clean)) validMeta.push(clean);
          }
        }
        const metaEmail = validMeta.find((e) => !providerMeta.test(e)) || validMeta[0] || '';
        if (!metaEmail && /Log in to Meta|登录\s*Meta|Create a Meta account|创建\s*Meta\s*账户|Sign up for Meta/i.test(metaBodyText)) {
          return makeLoggedOut(false);
        }
        return JSON.stringify({ auth: false, loggedOut: false, staleSession: false, pageError: '', typed: typed || phone, email: metaEmail, displayName: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null, pendingHotkey });
      }
      return makeLoading();
    }
    if (!isPrimary) {
      return makeLoading();
    }
    if (host === 'doubao.com' || host.endsWith('.doubao.com')) {
      if (document.readyState !== 'complete') {
        return makeLoading();
      }
      if (typeof window.__maamVerifySession === 'function') {
        window.__maamVerifySession(false);
      }
      const ac = window.__maamAuthCheck;
      if (!ac || ac.status === 'unknown') {
        return makeLoading();
      }
      if (ac.status === 'invalid') {
        return makeLoggedOut(false);
      }
    }
    if (host === 'cue.im' || host.endsWith('.cue.im')) {
      const hasCueTok = /(?:^|;\s*)(?:cue_session_id|session_id)=[^;]+/.test(document.cookie || '');
      if (path === '/' || path === '') {
        if (!hasCueTok) {
          location.replace('/login?from=desktop&type=signIn&desktopAgents=1&redirectUrl=' + encodeURIComponent('https://cue.im/login-success?desktopAgents=1&agentsScheme=cue'));
          return makeLoggedOut(false);
        }
        location.replace('/login-success?desktopAgents=1&agentsScheme=cue');
        return makeLoading();
      }
      if (!hasCueTok && !/^\/(?:login|signin|signup|auth|sso|verify-phone)(?:\/|$)/.test(path)) {
        return makeLoggedOut(false);
      }
    }
    if (/^\/(login|signin|signup|auth|sso|verify-phone)(?:\/|$)/.test(path)) {
      return makeLoggedOut(false);
    }
    const bodyText = (document.body && document.body.innerText) || '';
    const isDomLoginSuspected =
      (!hasChatComposer && !/^\/(settings|profile|account)\b/.test(path) && (hasVisibleLoginInput() || hasFocusedInput)) ||
      (!hasChatComposer && /登录或创建账户|登录\s*Muse|Log in to Muse|使用其他账户|Use another account|Log in or sign up|Sign in to|登录以继续|通过 Google 继续|Continue with Google|通过 Apple 继续|Continue with Apple|Continue with email|使用邮箱继续|输入验证码|验证码|verification code|enter the code|enter code|check your email|检查你的邮箱|手机号或邮箱/i.test(bodyText));
    if (isDomLoginSuspected) {
      if (host.endsWith('muse.ai')) {
        const acMuse = window.__maamAuthCheck;
        if (acMuse && acMuse.status === 'ok') {
        } else if (acMuse && acMuse.status === 'invalid') {
          return makeLoggedOut(false);
        } else {
          if (typeof window.__maamVerifySession === 'function') {
            window.__maamVerifySession(true);
          }
          return makeLoading();
        }
      } else if (!(window.__maamAuthCheck && window.__maamAuthCheck.status === 'ok' && hasFocusedInput && !hasVisibleLoginInput())) {
        return makeLoggedOut(false);
      }
    }
    if (host.endsWith('hark.com') && bodyText.trim() === 'Unauthorized') {
      return makeLoggedOut(true);
    }
    if (document.readyState !== 'complete') {
      return makeLoading();
    }
    if (host.endsWith('muse.ai') && /^\/blocked\b/.test(path)) {
      return makePageError('This account needs security verification or is restricted; handle it on the right');
    }
    if (hasChatComposer && window.__maamAuthCheck && window.__maamAuthCheck.status === 'invalid') {
      if (Date.now() - (window.__maamAuthCheck.checkedAt || 0) > 5000) {
        window.__maamAuthCheck.status = 'ok';
        window.__maamAuthCheck.reason = '';
        window.__maamAuthCheck.checkedAt = Date.now();
      }
    }
    if (!hasChatComposer) {
      const ac = window.__maamAuthCheck;
      if (ac && ac.status === 'invalid') {
        return makeLoggedOut(!(hasVisibleLoginInput() || hasFocusedInput || Boolean(typed || phone)));
      }
      const hasErrorActionBtn = Array.from(document.querySelectorAll('button, a, [role="button"]')).some((el) => {
        if (!el || !el.isConnected) return false;
        const r = el.getBoundingClientRect();
        if (r.width < 16 || r.height < 12) return false;
        try {
          const st = getComputedStyle(el);
          if (st.display === 'none' || st.visibility === 'hidden') return false;
        } catch (_) {}
        const label = ((el.innerText || el.getAttribute('aria-label') || '') + '').trim();
        return /^(?:重试|Try again|退出|Log out)$/i.test(label);
      });
      const isErrorScreen =
        /(?:^|\n)\s*(?:出错了|Something went wrong|Application Error|应用出错)\s*(?:\n|$)/.test(bodyText) &&
        hasErrorActionBtn;
      const isDegradedMuseSettings =
        host.endsWith('muse.ai') &&
        /(?:Meta\s*账户|Meta\s*Account)/i.test(bodyText) &&
        /(?:帮助与支持|Help\s*&\s*support)/i.test(bodyText) &&
        /(?:^|\n)\s*(?:退出|Log out)\s*(?:\n|$)/i.test(bodyText) &&
        !/订阅|使用量|用量|Subscription|Usage|Billing/i.test(bodyText);
      if (typeof window.__maamVerifySession === 'function') {
        window.__maamVerifySession(false);
      }
      if (isErrorScreen || isDegradedMuseSettings) {
        if (!ac || ac.inflight || !ac.checkedAt) {
          return makeLoading();
        }
        if (ac.status === 'invalid') {
          return makeLoggedOut(true);
        }
        return makePageError(isDegradedMuseSettings ? 'Login state error; please log out or clear and log in again' : 'Page error; please check the proxy or clear and log in again');
      }
      if (!/^\/(settings|profile|account)\b/.test(path) && (!ac || ac.status !== 'ok')) {
        return makeLoading();
      }
    }

    const extractAvatar = () => {
      const selectors = [
        '[data-hatch-media-owner="avatar-layer"]',
        '[data-hatch-avatar-host]:not([data-hatch-avatar-host-hidden="true"]) img',
        '[data-hatch-avatar-host]:not([data-hatch-avatar-host-hidden="true"]) video',
        '[data-hatch-avatar-host] img',
        '[data-hatch-avatar-host] video',
        '[data-hatch-avatar-media-static] img',
        '[data-hatch-avatar-media-static] video',
        '[class*="hatch-avatar"] img',
        '[class*="hatch-avatar"] video',
        '[data-avatar-parity-side] img',
        '[data-testid*="avatar" i] img',
        '[data-testid*="user" i] img',
        'header [class*="avatar" i] img',
        'nav [class*="avatar" i] img',
        'button[aria-label*="Profile" i] img',
        'button[aria-label*="Account" i] img',
        'button[aria-label*="User" i] img',
        'button[aria-label*="Settings" i] img',
        'img[src^="blob:"]',
        '[class*="avatar" i] img',
        'img[alt*="avatar" i]',
        'img[src*="avatar" i]'
      ];
      let target = null;
      for (const sel of selectors) {
        const isHatchAvatar = sel.includes('hatch');
        const list = document.querySelectorAll(sel);
        for (const el of list) {
          if (el.closest && el.closest('.landing-rebus-avatar-slot')) continue;
          const r = el.getBoundingClientRect();
          if (!isHatchAvatar && (r.width < 16 || r.height < 16 || r.width > 520 || Math.abs(r.width - r.height) > 64)) continue;
          if (isHatchAvatar && r.width > 520) continue;
          if (el.tagName === 'IMG' && el.complete && el.naturalWidth > 0) {
            target = el;
            break;
          }
          if (el.tagName === 'VIDEO' && el.readyState >= 2 && el.videoWidth > 0) {
            target = el;
            break;
          }
        }
        if (target) break;
      }
      if (!target) return window.__maamApiAvatar || window.__maamAvatarData || '';
      const srcKey = target.currentSrc || target.src || target.poster || '';
      if (srcKey && window.__maamAvatarKey === srcKey && window.__maamAvatarData) {
        return window.__maamAvatarData;
      }
      try {
        const sw = target.tagName === 'VIDEO' ? target.videoWidth : target.naturalWidth;
        const sh = target.tagName === 'VIDEO' ? target.videoHeight : target.naturalHeight;
        if (!sw || !sh) return window.__maamApiAvatar || window.__maamAvatarData || '';
        const size = 72;
        const canvas = document.createElement('canvas');
        canvas.width = size;
        canvas.height = size;
        const ctx = canvas.getContext('2d');
        if (!ctx) return '';
        const side = Math.min(sw, sh);
        const sx = (sw - side) / 2;
        const sy = (sh - side) / 2;
        ctx.drawImage(target, sx, sy, side, side, 0, 0, size, size);
        const px = ctx.getImageData(0, 0, size, size).data;
        let visible = 0;
        for (let i = 3; i < px.length; i += 64) {
          if (px[i] > 12) { visible++; if (visible >= 4) break; }
        }
        if (visible < 4) return window.__maamApiAvatar || window.__maamAvatarData || '';
        let dataUrl = canvas.toDataURL('image/webp', 0.86);
        if (!dataUrl || dataUrl.length < 32) {
          dataUrl = canvas.toDataURL('image/png');
        }
        if (dataUrl && dataUrl.startsWith('data:image/') && dataUrl.length < 60000) {
          window.__maamAvatarKey = srcKey;
          window.__maamAvatarData = dataUrl;
          return dataUrl;
        }
      } catch (_) {}
      return window.__maamApiAvatar || window.__maamAvatarData || '';
    };

    const extractQuota = () => {
      if (isPrimary) {
        if (typeof window.__maamRefreshBackendQuota === 'function') {
          window.__maamRefreshBackendQuota(false);
        }
      }

      if (window.__maamQuotaDetail && window.__maamQuotaDetail.planLabel) {
        const d = window.__maamQuotaDetail;
        const rem = typeof d.planUsedPercent === 'number' ? Math.max(0, 100 - d.planUsedPercent) : null;
        return { text: d.planValue || d.planLabel, pct: rem, detail: d };
      }

      try {
        const cachedV2 = localStorage.getItem('__maam_cached_quota_detail_v2__');
        if (cachedV2) {
          const d = JSON.parse(cachedV2);
          if (d && d.planLabel) {
            window.__maamQuotaDetail = d;
            const rem = typeof d.planUsedPercent === 'number' ? Math.max(0, 100 - d.planUsedPercent) : null;
            return { text: d.planValue || d.planLabel, pct: rem, detail: d };
          }
        }
      } catch (_) {}

      if (host.endsWith('hark.com')) {
        const mDaily = bodyText.match(/(?:已使用每日上限的\s*(\d+(?:\.\d+)?)\s*%|(\d+(?:\.\d+)?)\s*%\s*of\s*daily\s*limit\s*used)/i);
        const mMonthly = bodyText.match(/(?:已使用每月上限的\s*(\d+(?:\.\d+)?)\s*%|(\d+(?:\.\d+)?)\s*%\s*of\s*monthly\s*limit\s*used)/i);
        if (mDaily || mMonthly) {
          const dPct = mDaily ? Math.max(0, Math.min(100, Math.round(parseFloat(mDaily[1] || mDaily[2])))) : null;
          const mPct = mMonthly ? Math.max(0, Math.min(100, Math.round(parseFloat(mMonthly[1] || mMonthly[2])))) : null;
          const mDailyReset = bodyText.match(/(?:每日重置|Daily reset)[\s:：·]*([^\n\r]{2,28})/i);
          const mMonthlyReset = bodyText.match(/(?:每月重置|Monthly reset)[\s:：·]*([^\n\r]{2,28})/i);
          const fmtDomReset = (m) => {
            if (!m || !m[1]) return null;
            const s = m[1].trim();
            return s ? (s.endsWith('重置') ? s : (s + ' 重置')) : null;
          };
          const d = dPct !== null
            ? {
                planLabel: '每日上限',
                planValue: '已使用 ' + dPct + '%',
                planSubtext: fmtDomReset(mDailyReset),
                planUsedPercent: dPct,
                extraLabel: mPct !== null ? '每月上限' : null,
                extraValue: mPct !== null ? ('已使用 ' + mPct + '%') : null,
                extraSubtext: mPct !== null ? fmtDomReset(mMonthlyReset) : null,
                extraUsedPercent: mPct
              }
            : {
                planLabel: '每月上限',
                planValue: '已使用 ' + mPct + '%',
                planSubtext: fmtDomReset(mMonthlyReset),
                planUsedPercent: mPct,
                extraLabel: null,
                extraValue: null,
                extraSubtext: null,
                extraUsedPercent: null
              };
          if (typeof window.__maamSaveDetail === 'function') window.__maamSaveDetail(d);
          return { text: d.planValue, pct: 100 - d.planUsedPercent, detail: d };
        }
        const creditEls = document.querySelectorAll('[class*="credit" i], [class*="usage" i], [data-testid*="credit"], [data-testid*="usage"]');
        for (const el of creditEls) {
          const txt = (el.innerText || '').trim();
          const m = txt.match(/(\d+(?:\.\d+)?)\s*\/\s*(\d+(?:\.\d+)?)/);
          if (m) {
            const cur = parseFloat(m[1]);
            const max = parseFloat(m[2]);
            if (max > 0) {
              const pct = Math.max(0, Math.min(100, Math.round((cur / max) * 100)));
              const d = {
                planLabel: 'Hark 用量',
                planValue: '已使用 ' + pct + '%',
                planSubtext: '当前 ' + cur + ' / ' + max,
                planUsedPercent: pct,
                extraLabel: null,
                extraValue: null,
                extraSubtext: null,
                extraUsedPercent: null
              };
              if (typeof window.__maamSaveDetail === 'function') window.__maamSaveDetail(d);
              return { text: d.planValue, pct: 100 - pct, detail: d };
            }
          }
        }
      }

      if (window.__maamQuota && window.__maamQuota.text && window.__maamQuota.text !== '剩余额度 100%') {
        return { text: window.__maamQuota.text, pct: window.__maamQuota.pct, detail: null };
      }
      return { text: '正在同步额度…', pct: null, detail: null };
    };

    const avatar = extractAvatar();
    const quota = extractQuota();
    if (isPrimary) {
      if (!window.__maamApiEmail && typeof window.__maamRefreshIdentity === 'function') {
        window.__maamRefreshIdentity();
      }
      if (window.__maamAutoApprove === true && typeof window.__maamScanAutoApprove === 'function') {
        window.__maamScanAutoApprove();
      }
    }

    const bad = /^(support|privacy|help|legal|press|noreply|no-reply|info|security|contact|abuse|feedback|sales|terms|hello|team|admin|postmaster|notifications)@/i;
    const providerMail = /@(?:[a-z0-9-]+\.)?(?:muse\.ai|hark\.com|cue\.im|manus\.im|meta\.com|facebook\.com)$/i;
    const re = /[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}/g;
    const candidates = [];
    const pushRawEmails = (raw) => {
      if (typeof raw !== 'string' || !raw.includes('@')) return;
      const m = raw.match(re);
      if (m) candidates.push(...m);
    };
    if (window.__maamApiEmail) candidates.push(window.__maamApiEmail);

    try {
      if (Array.isArray(self.__next_f)) {
        const nfLen = self.__next_f.length;
        if (window.__maamNextFLen !== nfLen) {
          window.__maamNextFLen = nfLen;
          const nfEmails = [];
          let nfName = window.__maamNextFName || '';
          const badNameRe = /^(?:Meta|Muse|Hark|Button|Settings|Profile|Account|User|Avatar|Loading|Unknown|Hatch|Home|Chat|New Chat|Log in|Sign up|待登录账号|已登录账号|通用|设置)$/i;
          const keyedEmailRe = /\\?"(?:email|user_email|userEmail|contact_email|contactEmail|primary_email|primaryEmail|email_address|emailAddress|billing_email|billingEmail|customer_email|customerEmail|login_email|loginEmail|account_email|accountEmail|verified_email|verifiedEmail|display_label|displayLabel|contact_point|contactPoint)\\?"\s*:\s*\\?"([a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,})\\?"/g;
          const keyedNameRe = /\\?"(?:display_name|displayName|full_name|fullName|preferred_username)\\?"\s*:\s*\\?"([^"\\]{2,60})\\?"/g;
          for (let i = 0; i < nfLen; i++) {
            const entry = self.__next_f[i];
            const chunkStr = Array.isArray(entry) && typeof entry[1] === 'string'
              ? entry[1]
              : (typeof entry === 'string' ? entry : '');
            if (!chunkStr) continue;
            if (chunkStr.includes('@') && chunkStr.length < 180000) {
              let km;
              while ((km = keyedEmailRe.exec(chunkStr)) !== null) nfEmails.push(km[1]);
              if (nfEmails.length === 0) {
                const gm = chunkStr.match(re);
                if (gm) nfEmails.push(...gm);
              }
            }
            if (!nfName && chunkStr.length < 180000 && /user_id|userId|viewer|profile|account|email/i.test(chunkStr)) {
              const nm = keyedNameRe.exec(chunkStr);
              keyedNameRe.lastIndex = 0;
              if (nm && nm[1]) {
                const cn = nm[1].replace(/\s+/g, ' ').trim();
                if (cn.length >= 2 && cn.length <= 60 && !/^https?:\/\//i.test(cn) && !/^\d+$/.test(cn) && !badNameRe.test(cn)) {
                  nfName = cn;
                }
              }
            }
          }
          window.__maamNextFEmails = nfEmails;
          if (nfName) window.__maamNextFName = nfName;
        }
        if (Array.isArray(window.__maamNextFEmails)) {
          candidates.push(...window.__maamNextFEmails);
        }
      }
    } catch (_) {}

    try {
      if (window.__NEXT_DATA__ && typeof window.__NEXT_DATA__ === 'object') {
        const nd = JSON.stringify(window.__NEXT_DATA__);
        if (nd && nd.includes('@') && nd.length < 120000) pushRawEmails(nd);
      }
    } catch (_) {}

    document.querySelectorAll('[data-email],[aria-label*="@"],[title*="@"],a[href^="mailto:"]').forEach((el) => {
      const raw = (el.getAttribute('data-email') || el.getAttribute('aria-label') || el.getAttribute('title') || el.getAttribute('href') || '').replace(/^mailto:/i, '');
      pushRawEmails(raw);
    });
    const scanStorage = (store) => {
      try {
        for (let i = 0; i < store.length; i++) {
          const k = store.key(i);
          const val = k ? store.getItem(k) : '';
          if (!val || val.length >= 12000) continue;
          pushRawEmails(val);
          if (val.includes('%40')) {
            try { pushRawEmails(decodeURIComponent(val)); } catch (_) {}
          }
        }
      } catch (_) {}
    };
    scanStorage(localStorage);
    scanStorage(sessionStorage);
    try {
      const rawCookie = document.cookie || '';
      if (rawCookie.includes('@') || rawCookie.includes('%40')) {
        pushRawEmails(rawCookie);
        try { pushRawEmails(decodeURIComponent(rawCookie)); } catch (_) {}
      }
    } catch (_) {}
    pushRawEmails(bodyText);

    const validEmails = [];
    for (const c of candidates) {
      const clean = String(c || '').toLowerCase();
      if (clean && !bad.test(clean) && !clean.endsWith('@example.com') && !clean.endsWith('@sentry.io') && !clean.endsWith('@wixpress.com')) {
        if (!validEmails.includes(clean)) validEmails.push(clean);
      }
    }
    const foundEmail = validEmails.find((e) => !providerMail.test(e)) || validEmails[0] || '';
    const displayName = (window.__maamApiName || window.__maamNextFName || '').trim();
    return JSON.stringify({
      auth: true,
      loggedOut: false,
      staleSession: false,
      pageError: '',
      typed: typed || phone,
      email: foundEmail,
      displayName,
      avatar,
      quotaText: quota.text || '',
      quotaPct: quota.pct,
      quotaDetail: quota.detail || null,
      pendingHotkey
    });
  } catch (_) {
    return JSON.stringify({ auth: false, loggedOut: false, staleSession: false, pageError: '', typed: '', email: '', displayName: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null, pendingHotkey: null });
  }
})()"#;

#[cfg(desktop)]
fn build_new_chat_click_js(adapter: &SiteAdapterConfig) -> String {
  let adapter_json = serde_json::to_string(adapter).unwrap_or_else(|_| "{}".to_string());
  r#"(() => {
  try {
    const adapter = __ADAPTER__;
    const sels = Array.isArray(adapter.newChatSelectors) ? adapter.newChatSelectors : [];
    for (const sel of sels) {
      if (!sel) continue;
      let nodes = [];
      try { nodes = Array.from(document.querySelectorAll(sel)); } catch (_) { continue; }
      for (const el of nodes) {
        if (!el || !el.isConnected || el.disabled || el.getAttribute('aria-disabled') === 'true') continue;
        const r = el.getBoundingClientRect();
        if (r.width < 8 || r.height < 8) continue;
        el.click();
        return JSON.stringify({ clicked: true, selector: sel });
      }
    }
    return JSON.stringify({ clicked: false });
  } catch (err) {
    return JSON.stringify({ clicked: false, error: String(err) });
  }
})()"#
    .replace("__ADAPTER__", &adapter_json)
}

#[derive(Debug, Clone)]
#[cfg_attr(not(desktop), allow(dead_code))]
struct GroupAttachment {
  filename: String,
  mime_type: String,
  content: String,
}

#[cfg(desktop)]
fn build_group_attach_file_js(adapter: &SiteAdapterConfig, attachment: &GroupAttachment) -> String {
  let adapter_json = serde_json::to_string(adapter).unwrap_or_else(|_| "{}".to_string());
  let name_json = serde_json::to_string(&attachment.filename).unwrap_or_else(|_| "\"draft.md\"".to_string());
  let mime_json = serde_json::to_string(&attachment.mime_type).unwrap_or_else(|_| "\"text/markdown\"".to_string());
  let content_json = serde_json::to_string(&attachment.content).unwrap_or_else(|_| "\"\"".to_string());
  r#"(() => {
  try {
    const adapter = __ADAPTER__;
    const fileName = __FILENAME__;
    const mimeType = __MIME__;
    const content = __CONTENT__;

    const isVisibleEl = (el, minW = 16, minH = 12) => {
      if (!el || !el.isConnected) return false;
      const r = el.getBoundingClientRect();
      if (r.width < minW || r.height < minH) return false;
      let cur = el;
      for (let d = 0; cur && cur.nodeType === 1 && d < 8; d++) {
        try {
          const st = getComputedStyle(cur);
          if (st.display === 'none' || st.visibility === 'hidden') return false;
        } catch (_) {}
        cur = cur.parentElement;
      }
      return true;
    };

    let composer = null;
    const compSels = Array.isArray(adapter.composerSelectors) ? adapter.composerSelectors : [];
    for (const sel of compSels) {
      if (!sel) continue;
      try {
        const list = Array.from(document.querySelectorAll(sel)).filter((el) => isVisibleEl(el, 80, 16));
        if (list.length > 0) {
          list.sort((a, b) => b.getBoundingClientRect().bottom - a.getBoundingClientRect().bottom);
          composer = list[0];
          break;
        }
      } catch (_) {}
    }
    if (!composer) {
      const fb = Array.from(document.querySelectorAll('textarea, [contenteditable="true"], [role="textbox"]'))
        .filter((el) => isVisibleEl(el, 100, 16));
      fb.sort((a, b) => b.getBoundingClientRect().bottom - a.getBoundingClientRect().bottom);
      composer = fb[0] || null;
    }

    const file = new File([content], fileName, { type: mimeType });
    const dt = new DataTransfer();
    dt.items.add(file);

    const fileInputs = Array.from(document.querySelectorAll('input[type="file"]')).filter((inp) => {
      if (inp.disabled) return false;
      const acc = (inp.getAttribute('accept') || '').toLowerCase();
      if (acc && /(?:image|audio|video)\//.test(acc) && !/(?:\.md|\.txt|text\/|application\/|\*)/.test(acc)) {
        return false;
      }
      return true;
    });

    if (fileInputs.length > 0) {
      let picked = fileInputs[fileInputs.length - 1];
      if (composer) {
        const bar = composer.closest('form') || composer.parentElement?.parentElement || composer.parentElement;
        if (bar) {
          const inBar = fileInputs.find((inp) => bar.contains(inp));
          if (inBar) picked = inBar;
        }
      }
      try {
        const desc = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'files');
        if (desc && typeof desc.set === 'function') {
          desc.set.call(picked, dt.files);
        } else {
          picked.files = dt.files;
        }
      } catch (_) {
        picked.files = dt.files;
      }
      picked.dispatchEvent(new Event('input', { bubbles: true }));
      picked.dispatchEvent(new Event('change', { bubbles: true }));
      return JSON.stringify({ dispatched: true, via: 'file_input' });
    }

    const dropTarget = composer || document.body;
    if (!dropTarget) return JSON.stringify({ dispatched: false });
    let pasted = false;
    try {
      dropTarget.focus();
      const pasteEvt = new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: dt });
      dropTarget.dispatchEvent(pasteEvt);
      pasted = true;
    } catch (_) {}
    try {
      const dragOpts = { bubbles: true, cancelable: true, dataTransfer: dt };
      dropTarget.dispatchEvent(new DragEvent('dragenter', dragOpts));
      dropTarget.dispatchEvent(new DragEvent('dragover', dragOpts));
      dropTarget.dispatchEvent(new DragEvent('drop', dragOpts));
      return JSON.stringify({ dispatched: true, via: pasted ? 'paste_drop' : 'drop' });
    } catch (_) {
      return JSON.stringify({ dispatched: pasted, via: pasted ? 'paste' : 'none' });
    }
  } catch (err) {
    return JSON.stringify({ dispatched: false, error: String(err) });
  }
})()"#
    .replace("__ADAPTER__", &adapter_json)
    .replace("__FILENAME__", &name_json)
    .replace("__MIME__", &mime_json)
    .replace("__CONTENT__", &content_json)
}

#[cfg(desktop)]
fn build_group_check_attached_js(adapter: &SiteAdapterConfig, filename: &str) -> String {
  let adapter_json = serde_json::to_string(adapter).unwrap_or_else(|_| "{}".to_string());
  let name_json = serde_json::to_string(filename).unwrap_or_else(|_| "\"\"".to_string());
  r#"(() => {
  try {
    const adapter = __ADAPTER__;
    const fileName = __FILENAME__;
    const isVisibleEl = (el) => {
      if (!el || !el.isConnected) return false;
      const r = el.getBoundingClientRect();
      return r.width > 12 && r.height > 12;
    };
    let composer = null;
    const compSels = Array.isArray(adapter.composerSelectors) ? adapter.composerSelectors : [];
    for (const sel of compSels) {
      if (!sel) continue;
      try {
        const list = Array.from(document.querySelectorAll(sel)).filter(isVisibleEl);
        if (list.length > 0) {
          list.sort((a, b) => b.getBoundingClientRect().bottom - a.getBoundingClientRect().bottom);
          composer = list[0];
          break;
        }
      } catch (_) {}
    }
    if (!composer) {
      const fb = Array.from(document.querySelectorAll('textarea, [contenteditable="true"], [role="textbox"]')).filter(isVisibleEl);
      fb.sort((a, b) => b.getBoundingClientRect().bottom - a.getBoundingClientRect().bottom);
      composer = fb[0] || null;
    }
    const bar = composer ? (composer.closest('form') || composer.parentElement?.parentElement?.parentElement || composer.parentElement) : document.body;
    const barText = (bar && bar.innerText ? bar.innerText : '').toLowerCase();
    const stem = fileName.toLowerCase();
    const hasName = Boolean(stem && (barText.includes(stem) || (document.body?.innerText || '').toLowerCase().includes(stem)));
    const uploading = /上传中|uploading|parsing|解析中/i.test(barText);
    return JSON.stringify({ ready: hasName && !uploading, uploading, hasName });
  } catch (err) {
    return JSON.stringify({ ready: false, error: String(err) });
  }
})()"#
    .replace("__ADAPTER__", &adapter_json)
    .replace("__FILENAME__", &name_json)
}

#[cfg(desktop)]
fn build_hark_click_preview_card_js(preview_text: &str) -> String {
  let prev_json = serde_json::to_string(preview_text).unwrap_or_else(|_| "\"\"".to_string());
  r#"(() => {
  try {
    const previewText = (__PREVIEW__ || '').trim();
    if (!previewText) return JSON.stringify({ clicked: false });
    const winH = window.innerHeight || document.documentElement.clientHeight || 800;
    const isVisibleEl = (el, minW = 140, minH = 56) => {
      if (!el || !el.isConnected) return false;
      const r = el.getBoundingClientRect();
      if (r.width < minW || r.height < minH || r.height > winH * 0.72) return false;
      let cur = el;
      for (let d = 0; cur && cur.nodeType === 1 && d < 8; d++) {
        try {
          const st = getComputedStyle(cur);
          if (st.display === 'none' || st.visibility === 'hidden') return false;
          if (parseFloat(st.opacity) < 0.05) return false;
        } catch (_) {}
        cur = cur.parentElement;
      }
      return true;
    };

    const composer = Array.from(document.querySelectorAll('textarea, [contenteditable="true"]'))
      .find((el) => isVisibleEl(el, 80, 16));
    let col = document.querySelector('main, [role="main"]') || document.body;
    if (composer) {
      let cur = composer.parentElement;
      while (cur && cur !== document.body && cur !== document.documentElement) {
        const r = cur.getBoundingClientRect();
        if (r.height >= winH * 0.5 && r.width >= 260) { col = cur; break; }
        cur = cur.parentElement;
      }
    }
    const bar = composer ? (composer.closest('form') || composer.parentElement?.parentElement) : null;
    const previewLines = previewText.split(/\r?\n/).map((l) => l.trim()).filter((l) => l.length >= 2);
    const tailLine = previewLines.length ? previewLines[previewLines.length - 1] : '';
    const midLine = previewLines.length >= 2 ? previewLines[Math.floor(previewLines.length / 2)] : '';

    const nodes = Array.from(col.querySelectorAll('div, section, article, button, [role="button"]'));
    let bestCard = null;
    for (let i = nodes.length - 1; i >= 0; i--) {
      const el = nodes[i];
      if (!isVisibleEl(el, 180, 64)) continue;
      if ((bar && bar.contains(el)) || el.closest('nav, aside, header, footer, form')) continue;
      if (el.querySelector('textarea, input')) continue;
      const txt = (el.innerText || '').trim();
      if (!txt || txt.length < 24 || txt.length > 2600) continue;
      const hitsTail = tailLine && txt.includes(tailLine);
      const hitsMid = midLine && txt.includes(midLine);
      if (!hitsTail && !hitsMid) continue;
      if (!previewText.includes(txt.slice(0, Math.min(24, txt.length))) && txt.length > previewText.length + 120) continue;

      let looksLikeCard = el.tagName === 'BUTTON' || el.getAttribute('role') === 'button';
      try {
        const st = getComputedStyle(el);
        if (st.cursor === 'pointer' || st.overflowY === 'hidden' || st.overflow === 'hidden') looksLikeCard = true;
        if ((st.maskImage && st.maskImage !== 'none') || (st.webkitMaskImage && st.webkitMaskImage !== 'none')) looksLikeCard = true;
      } catch (_) {}
      if (el.scrollHeight > el.clientHeight + 8) looksLikeCard = true;
      if (!looksLikeCard) {
        const kids = el.querySelectorAll('[style*="gradient" i], [style*="mask" i], button, [role="button"]');
        if (kids.length > 0) looksLikeCard = true;
      }
      if (!looksLikeCard) continue;

      if (!bestCard || el.getBoundingClientRect().top > bestCard.getBoundingClientRect().top) {
        bestCard = el;
      } else if (bestCard && bestCard.contains(el)) {
        bestCard = el;
      }
    }

    if (!bestCard) return JSON.stringify({ clicked: false });
    const cardPreview = (bestCard.innerText || '').trim();
    const firstLine = cardPreview.split(/\r?\n/).map((l) => l.trim()).find(Boolean) || '';
    let introPrefix = '';
    if (firstLine) {
      const idx = previewText.indexOf(firstLine);
      if (idx > 0) introPrefix = previewText.slice(0, idx).trim();
    }
    bestCard.click();
    return JSON.stringify({ clicked: true, introPrefix, cardPreview });
  } catch (err) {
    return JSON.stringify({ clicked: false, error: String(err) });
  }
})()"#
    .replace("__PREVIEW__", &prev_json)
}

#[cfg(desktop)]
fn build_hark_read_expanded_js(card_preview: &str) -> String {
  let card_json = serde_json::to_string(card_preview).unwrap_or_else(|_| "\"\"".to_string());
  r#"(() => {
  try {
    const cardPreview = (__CARD_PREVIEW__ || '').trim();
    const anchor = cardPreview.split(/\r?\n/).map((l) => l.trim()).find((l) => l.length >= 2) || '';
    const winW = window.innerWidth || document.documentElement.clientWidth || 1000;
    const winH = window.innerHeight || document.documentElement.clientHeight || 800;

    const isVisibleEl = (el) => {
      if (!el || !el.isConnected) return false;
      const r = el.getBoundingClientRect();
      if (r.width < winW * 0.3 || r.height < winH * 0.35) return false;
      let cur = el;
      for (let d = 0; cur && cur.nodeType === 1 && d < 8; d++) {
        try {
          const st = getComputedStyle(cur);
          if (st.display === 'none' || st.visibility === 'hidden' || parseFloat(st.opacity) < 0.05) return false;
        } catch (_) {}
        cur = cur.parentElement;
      }
      return true;
    };

    const extractStructuredText = (rootNode) => {
      if (!rootNode) return '';
      const skipSel = 'nav, aside, header, footer, button, script, style, svg, noscript, [hidden], [aria-hidden="true"]';
      const blockSel = 'p, div, li, tr, h1, h2, h3, h4, h5, h6, pre, blockquote, article, section';
      const parts = [];
      let lastBlk = null;
      let lastRow = null;
      let lastCell = null;
      const walker = document.createTreeWalker(rootNode, 4);
      let n;
      while ((n = walker.nextNode())) {
        const v = n.nodeValue;
        if (!v || !v.trim()) continue;
        const p = n.parentElement;
        if (!p || (p.closest && p.closest(skipSel))) continue;
        const row = p.closest ? p.closest('tr') : null;
        const cell = p.closest ? p.closest('td, th') : null;
        const blk = (p.closest && p.closest(blockSel)) || p;
        if (parts.length > 0) {
          if (row && row === lastRow && cell && cell !== lastCell) parts.push(' | ');
          else if (blk !== lastBlk) parts.push('\n');
        }
        parts.push(v.trim());
        lastBlk = blk;
        lastRow = row;
        lastCell = cell;
      }
      return parts.join('').replace(/\n{3,}/g, '\n\n').trim();
    };

    const candidates = Array.from(document.querySelectorAll('[role="dialog"], [aria-modal="true"], dialog, article, main, section, div'))
      .filter((el) => {
        if (!isVisibleEl(el) || el === document.body) return false;
        if (el.closest('nav, aside')) return false;
        if (el.querySelector('textarea')) return false;
        const txt = (el.innerText || '').trim();
        if (!txt || txt.length <= cardPreview.length + 20) return false;
        if (anchor && !txt.includes(anchor)) return false;
        return true;
      });

    if (candidates.length === 0) return JSON.stringify({ text: '' });
    candidates.sort((a, b) => {
      const aModal = a.matches('[role="dialog"], [aria-modal="true"], dialog') ? 1 : 0;
      const bModal = b.matches('[role="dialog"], [aria-modal="true"], dialog') ? 1 : 0;
      if (aModal !== bModal) return bModal - aModal;
      const ra = a.getBoundingClientRect();
      const rb = b.getBoundingClientRect();
      return (ra.width * ra.height) - (rb.width * rb.height);
    });

    let extracted = extractStructuredText(candidates[0]);
    extracted = extracted
      .replace(/^(?:摘要|Summary|Brief)\s*\r?\n+/i, '')
      .replace(/(?:\r?\n+\s*(?:摘要|Summary|Brief)\s*)+$/i, '')
      .trim();
    return JSON.stringify({ text: extracted });
  } catch (err) {
    return JSON.stringify({ text: '', error: String(err) });
  }
})()"#
    .replace("__CARD_PREVIEW__", &card_json)
}

#[cfg(desktop)]
fn build_hark_close_expanded_js() -> String {
  r#"(() => {
  try {
    const btns = Array.from(document.querySelectorAll('button, [role="button"]')).filter((b) => {
      if (!b || !b.isConnected || b.disabled) return false;
      if (b.closest('nav, aside')) return false;
      const r = b.getBoundingClientRect();
      return r.width >= 20 && r.height >= 20 && r.top >= 0 && r.top <= 110 && r.left >= 0 && r.left <= 140;
    });
    const labeled = btns.find((b) => /close|collapse|back|收起|关闭|返回/i.test((b.getAttribute('aria-label') || '') + ' ' + (b.getAttribute('title') || '')));
    const target = labeled || btns.find((b) => Boolean(b.querySelector('svg')));
    if (target) {
      target.click();
      return JSON.stringify({ closed: true, via: 'button' });
    }
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', keyCode: 27, bubbles: true }));
    return JSON.stringify({ closed: true, via: 'escape' });
  } catch (err) {
    return JSON.stringify({ closed: false, error: String(err) });
  }
})()"#
    .to_string()
}

#[cfg(desktop)]
fn build_group_send_js(adapter: &SiteAdapterConfig, job_id: &str, prompt_text: &str) -> String {
  let adapter_json = serde_json::to_string(adapter).unwrap_or_else(|_| "{}".to_string());
  let job_json = serde_json::to_string(job_id).unwrap_or_else(|_| "\"\"".to_string());
  let prompt_json = serde_json::to_string(prompt_text).unwrap_or_else(|_| "\"\"".to_string());
  r#"(() => {
  try {
    const adapter = __ADAPTER__;
    const jobId = __JOB_ID__;
    const promptText = __PROMPT__;
    const host = (location.hostname || '').toLowerCase();
    const path = (location.pathname || '').toLowerCase();
    const isVisibleEl = (el, minW = 16, minH = 12) => {
      if (!el || !el.isConnected) return false;
      const r = el.getBoundingClientRect();
      if (r.width < minW || r.height < minH) return false;
      let cur = el;
      for (let d = 0; cur && cur.nodeType === 1 && d < 8; d++) {
        try {
          const st = getComputedStyle(cur);
          if (st.display === 'none' || st.visibility === 'hidden') return false;
          const op = parseFloat(st.opacity);
          if (!Number.isNaN(op) && op < 0.05) return false;
        } catch (_) {}
        cur = cur.parentElement;
      }
      return true;
    };

    const findAuthPrompt = () => {
      if (typeof window.__maamFindAuthPrompt === 'function') {
        const hit = window.__maamFindAuthPrompt();
        if (hit) return hit;
      }
      const containers = document.querySelectorAll('[role="dialog"], [role="alertdialog"], [aria-modal="true"], dialog, [class*="permission" i], [class*="approval" i], [class*="authorize" i], [class*="consent" i]');
      for (const box of containers) {
        if (!isVisibleEl(box, 120, 60)) continue;
        const txt = (box.innerText || '').trim();
        if (!/授权|允许|始终允许|批准|请求访问|权限|approve|authorize|permission/i.test(txt)) continue;
        const btns = box.querySelectorAll('button, [role="button"]');
        for (const b of btns) {
          if (!isVisibleEl(b, 20, 16) || b.disabled) continue;
          const label = ((b.innerText || b.getAttribute('aria-label') || '') + '').trim();
          if (/^(允许|始终允许|本次允许|批准|确认授权|同意|allow|allow once|always allow|approve|authorize)$/i.test(label)) {
            return txt.slice(0, 140);
          }
        }
      }
      return '';
    };

    if (window.__maamAutoApprove === true && typeof window.__maamScanAutoApprove === 'function') {
      if (window.__maamScanAutoApprove()) {
        return JSON.stringify({ ok: false, status: 'no_composer', error: '' });
      }
    }

    const authReason = findAuthPrompt();
    if (authReason) {
      return JSON.stringify({ ok: false, status: 'needs_auth', error: 'Detected a page authorization confirmation; please go to that account page and click Allow' });
    }

    const loginInputs = document.querySelectorAll('input[type="password"], input[type="email"]');
    let hasLoginForm = false;
    for (const inp of loginInputs) {
      if (isVisibleEl(inp, 40, 18)) { hasLoginForm = true; break; }
    }

    const isUsableComposer = (el) => {
      if (!el || el.disabled || el.readOnly) return false;
      if (el.getAttribute('aria-disabled') === 'true') return false;
      if (el.getAttribute('contenteditable') === 'false') return false;
      const type = (el.getAttribute('type') || '').toLowerCase();
      if (type === 'hidden' || type === 'password' || type === 'email' || type === 'search') return false;
      const ph = ((el.getAttribute('placeholder') || el.getAttribute('aria-label') || '') + '').toLowerCase();
      if (/\b(search|filter)\b|搜索|筛选/.test(ph)) return false;
      return isVisibleEl(el, 80, 16);
    };

    let composer = null;
    const adapterComposers = Array.isArray(adapter.composerSelectors) ? adapter.composerSelectors : [];
    for (const sel of adapterComposers) {
      if (!sel) continue;
      let list = [];
      try { list = Array.from(document.querySelectorAll(sel)); } catch (_) { continue; }
      const matched = list.filter(isUsableComposer);
      if (matched.length > 0) {
        matched.sort((a, b) => b.getBoundingClientRect().bottom - a.getBoundingClientRect().bottom);
        composer = matched[0];
        break;
      }
    }

    if (!composer) {
      const rawComposers = Array.from(document.querySelectorAll('textarea, [contenteditable="true"], [role="textbox"]'));
      const candidates = rawComposers.filter((el) => isUsableComposer(el) && isVisibleEl(el, 100, 16));
      candidates.sort((a, b) => {
        const score = (el) => {
          const r = el.getBoundingClientRect();
          let s = r.bottom;
          if (el.closest('form')) s += 400;
          if (el.tagName === 'TEXTAREA' || el.id === 'prompt-textarea') s += 120;
          return s;
        };
        return score(b) - score(a);
      });
      composer = candidates[0] || null;
    }

    if (!composer) {
      if ((window.__maamAuthCheck && window.__maamAuthCheck.status === 'invalid') || hasLoginForm || /^\/(login|signin|signup|auth)\b/.test(path)) {
        return JSON.stringify({ ok: false, status: 'logged_out', error: 'This account login session has expired; please log in again' });
      }
      const bodyTxt = (document.body && document.body.innerText) || '';
      const hasRetryBtn = Array.from(document.querySelectorAll('button, a, [role="button"]')).some((el) => {
        if (!isVisibleEl(el, 16, 12)) return false;
        const label = ((el.innerText || el.getAttribute('aria-label') || '') + '').trim();
        return /^(?:重试|Try again|退出|Log out)$/i.test(label);
      });
      if (/^\/blocked\b/.test(path) || (/(?:^|\n)\s*(?:出错了|Something went wrong|Application Error|应用出错)\s*(?:\n|$)/.test(bodyTxt) && hasRetryBtn)) {
        return JSON.stringify({ ok: false, status: 'page_error', error: 'This account page has an error; please check the proxy or clear and log in again' });
      }
      if (host.includes('hark.com')) {
        const tabs = Array.from(document.querySelectorAll('button, a, [role="tab"]'));
        for (const tb of tabs) {
          if (!isVisibleEl(tb, 20, 14)) continue;
          const label = (tb.innerText || tb.getAttribute('aria-label') || '').trim();
          if (/^(聊天|Chat)$/i.test(label)) {
            try { tb.click(); } catch (_) {}
            break;
          }
        }
      }
      return JSON.stringify({ ok: false, status: 'no_composer', error: 'No chat input box found on this page; please switch to that account session page and check' });
    }

    const resolveChatColumn = (comp) => {
      const winH = window.innerHeight || document.documentElement.clientHeight || 800;
      if (comp && comp.isConnected) {
        let cur = comp.parentElement;
        while (cur && cur !== document.body && cur !== document.documentElement) {
          const r = cur.getBoundingClientRect();
          if (r.height >= winH * 0.5 && r.width >= 220) {
            return cur;
          }
          cur = cur.parentElement;
        }
      }
      return document.querySelector('main, [role="main"]') || document.body;
    };
    const resolveComposerBar = (comp, col) => {
      const winH = window.innerHeight || document.documentElement.clientHeight || 800;
      if (!comp || !comp.isConnected) return null;
      let bar = comp;
      let cur = comp.parentElement;
      while (cur && cur !== col && cur !== document.body) {
        const r = cur.getBoundingClientRect();
        if (r.height >= winH * 0.36) break;
        bar = cur;
        cur = cur.parentElement;
      }
      return bar;
    };

    const chatCol = resolveChatColumn(composer);
    const composerBar = resolveComposerBar(composer, chatCol);
    const colRect = chatCol.getBoundingClientRect();

    const adapterAsst = Array.isArray(adapter.assistantMessageSelectors) ? adapter.assistantMessageSelectors.filter(Boolean) : [];
    const baseMsgSelector = '[data-message-author-role], [data-role], [data-testid="message-bubble"], [data-testid="message-text"], [data-testid*="assistant" i], [data-testid*="response" i], [data-testid*="turn" i], article, [class*="markdown" i], [class*="prose" i]';
    const msgSelector = adapterAsst.length ? adapterAsst.join(', ') + ', ' + baseMsgSelector : baseMsgSelector;
    const isExcludedContainer = (el) => Boolean((composerBar && composerBar.contains(el)) || (el.closest && el.closest('nav, aside, header, footer, form')));
    const isMessageWrapper = (el) => {
      const tid = (el.getAttribute('data-testid') || '').toLowerCase();
      if (/list|container|scroll|wrapper|feed|history|timestamp|time|date|header|footer|avatar/.test(tid)) return true;
      const nested = el.querySelectorAll('[data-message-author-role], [data-role], [data-testid="message-bubble"], [data-testid="message-text"], article').length;
      return nested > 1;
    };
    const extractCleanText = (rootNode, skipChrome) => {
      if (!rootNode) return '';
      const skipSel = skipChrome
        ? 'nav, aside, header, footer, form, button, script, style, time, svg, noscript, template, [hidden], [aria-hidden="true"]'
        : 'script, style, time, svg, noscript, template, [hidden], [aria-hidden="true"]';
      const blockSel = 'p, div, li, tr, h1, h2, h3, h4, h5, h6, pre, blockquote, article, section';
      const parts = [];
      const seenAnchors = new WeakSet();
      let lastBlk = null;
      try {
        const walker = document.createTreeWalker(rootNode, 4);
        let n;
        while ((n = walker.nextNode())) {
          const v = n.nodeValue;
          if (!v || !v.trim()) continue;
          const p = n.parentElement;
          if (!p || (skipChrome && composerBar && composerBar.contains(p)) || (p.closest && p.closest(skipSel))) continue;
          const anchor = p.closest ? p.closest('a[href]') : null;
          if (anchor && rootNode.contains(anchor)) {
            const href = (anchor.href || anchor.getAttribute('href') || '').trim();
            if (/^https?:\/\//i.test(href)) {
              if (seenAnchors.has(anchor)) continue;
              seenAnchors.add(anchor);
              const rawLabel = (anchor.innerText || anchor.textContent || '').trim();
              const uniqLines = [];
              for (const ln of rawLabel.split(/\r?\n/)) {
                const s = ln.replace(/\s+/g, ' ').trim();
                if (s && !uniqLines.includes(s)) uniqLines.push(s);
              }
              const label = uniqLines.join(' · ').replace(/[\[\]]/g, '').trim();
              const outToken = (!label || label === href) ? href : ('[' + label + '](' + href + ')');
              const blk = (p.closest && p.closest(blockSel)) || anchor;
              if (parts.length > 0 && blk !== lastBlk) parts.push('\n');
              parts.push(outToken);
              lastBlk = blk;
              continue;
            }
          }
          const blk = (p.closest && p.closest(blockSel)) || p;
          if (parts.length > 0 && blk !== lastBlk) parts.push('\n');
          parts.push(v.trim());
          lastBlk = blk;
        }
      } catch (_) {}
      return parts.join('').replace(/\n{3,}/g, '\n\n').trim();
    };
    const getNodeText = (el) => {
      if (!el) return '';
      if (el.querySelector && el.querySelector('table, tr, a[href^="http://"], a[href^="https://"]')) {
        return extractCleanText(el, false);
      }
      const t = (el.innerText || '').trim();
      if (t) return t;
      return extractCleanText(el, false);
    };
    const getSearchRoot = () => {
      const listSels = Array.isArray(adapter.messageListSelectors) ? adapter.messageListSelectors : [];
      for (const sel of listSels) {
        if (!sel || sel === 'main') continue;
        try {
          const el = chatCol.querySelector(sel);
          if (el && el.getBoundingClientRect().height > 10) return el;
        } catch (_) {}
      }
      return chatCol.querySelector('[data-testid="message-list"], [data-testid*="chat-messages" i], [data-testid*="message-feed" i]') || chatCol;
    };
    const collectBaseline = () => {
      const sRoot = getSearchRoot();
      const texts = [];
      const els = [];
      let list = [];
      try { list = sRoot.querySelectorAll(msgSelector); } catch (_) { list = sRoot.querySelectorAll(baseMsgSelector); }
      for (const el of list) {
        if (isExcludedContainer(el) || isMessageWrapper(el)) continue;
        if (!isVisibleEl(el, 20, 12)) continue;
        els.push(el);
        const txt = getNodeText(el);
        if (txt) texts.push(txt);
      }
      return { texts, els };
    };

    const getCleanMainText = () => extractCleanText(getSearchRoot(), true);

    const baselineInfo = collectBaseline();
    const baselineBlocks = baselineInfo.texts;
    const baselineMainText = getCleanMainText();
    const normWs = (s) => (s || '').replace(/\s+/g, ' ').trim();
    const stripBaselineTail = (raw) => {
      let s = (raw || '').trim();
      for (let k = 0; k < 6; k++) {
        const next = s.replace(/(?:\r?\n|\s|^)(?:\d{1,2}:\d{2}|Muse|Hark|已阅读|已发送|已连接|空闲中|复制|Copy)$/i, '').trim();
        if (next === s) break;
        s = next;
      }
      return s;
    };
    const baselineCleanSet = new Set();
    for (const bt of baselineBlocks) {
      const c = stripBaselineTail(bt);
      if (c) baselineCleanSet.add(c);
    }
    for (const ln of baselineMainText.split(/\r?\n/)) {
      const c = stripBaselineTail(ln);
      if (c) baselineCleanSet.add(c);
    }
    const sRoot = getSearchRoot();
    const baselineDomEls = new WeakSet();
    try {
      for (const el of sRoot.querySelectorAll('*')) {
        baselineDomEls.add(el);
      }
    } catch (_) {}
    let lastBaselineEl = baselineInfo.els.length > 0 ? baselineInfo.els[baselineInfo.els.length - 1] : null;
    if (!lastBaselineEl && sRoot) {
      try {
        const allRootEls = Array.from(sRoot.querySelectorAll('*'));
        for (let i = allRootEls.length - 1; i >= 0; i--) {
          const el = allRootEls[i];
          if (!el || isExcludedContainer(el) || el.children.length > 0) continue;
          if (!isVisibleEl(el, 8, 8)) continue;
          if ((el.textContent || '').trim()) {
            lastBaselineEl = el;
            break;
          }
        }
      } catch (_) {}
    }
    const baselineMainNorm = normWs(baselineMainText);
    const baselineBlockNorms = baselineBlocks
      .map((bt) => normWs(stripBaselineTail(bt)))
      .filter((s) => s.length >= 8);
    const lines = promptText.split('\n').map((l) => l.trim()).filter(Boolean);
    const isFooterLine = (l) => l.includes('不要复述上方方括号标题') || l.includes('不要重复上方协议标签') || l.includes('不要重复以上协议标签') || l.includes('do not repeat the bracketed titles above');
    const promptNeedle = (lines.length >= 2 && isFooterLine(lines[lines.length - 1]))
      ? lines[lines.length - 2]
      : (lines.length > 0 ? lines[lines.length - 1] : promptText.trim());
    const headCandidates = lines.filter((l) => !/^\[[^\]]{1,24}\]$/.test(l) && !isFooterLine(l));
    const headPick = headCandidates.find((l) => {
      const n40 = normWs(l).slice(0, 40);
      return n40 && (!baselineMainNorm || !baselineMainNorm.includes(n40));
    }) || headCandidates[0] || '';
    const promptHead = headPick.slice(0, 48);
    const endMarker = '（请直接回答「当前问题」，不要复述上方方括号标题）';
    const endMarkerEn = '(Please answer the [Current Question] directly; do not repeat the bracketed titles above)';
    const countEndMarkers = (t) => t ? ((t.split(endMarker).length - 1) + (t.split(endMarkerEn).length - 1)) : 0;
    const baselineMarkerCount = countEndMarkers(baselineMainText);
    const baselineNeedleCount = (baselineMainText && promptNeedle) ? (baselineMainText.split(promptNeedle).length - 1) : 0;
    const baselineHeadCount = (baselineMainText && promptHead) ? (baselineMainText.split(promptHead).length - 1) : 0;
    const busyRe = /Researching\s+\w+|Searching\s+for\b|正在搜索|正在联网搜索|正在检索|正在读取|正在解析|正在加载|正在生成|正在处理|努力思考中|努力工作中/gi;
    const baselineBodyBusyCount = ((document.body && document.body.innerText) ? (document.body.innerText.match(busyRe) || []).length : 0);

    if (window.__maamNet) {
      window.__maamNet.esText = '';
      window.__maamNet.wsText = '';
    }

    window.__maamGroupJobs = window.__maamGroupJobs || {};
    if (window.__maamGroupJobs[jobId] && window.__maamGroupJobs[jobId].observer) {
      try { window.__maamGroupJobs[jobId].observer.disconnect(); } catch (_) {}
    }
    const jobRec = {
      jobId,
      host,
      composerEl: composer,
      chatColRect: { left: colRect.left, right: colRect.right, width: colRect.width },
      promptText,
      promptNeedle,
      promptHead,
      baselineCount: baselineBlocks.length,
      baselineSet: new Set(baselineBlocks.map((t) => t.slice(0, 220))),
      baselineExact: new Set(baselineBlocks),
      baselineCleanSet,
      baselineEls: new Set(baselineInfo.els),
      baselineDomEls,
      lastBaselineEl,
      baselineMainText,
      baselineMainNorm,
      baselineBlockNorms,
      baselineLines: new Set(baselineMainText.split(/\r?\n/).map((l) => l.trim()).filter(Boolean)),
      baselineMarkerCount,
      baselineNeedleCount,
      baselineHeadCount,
      baselineBodyBusyCount,
      netStartSeq: (window.__maamNet && window.__maamNet.seq) || 0,
      netStartAt: Date.now(),
      startedAt: Date.now(),
      lastDomMutAt: Date.now(),
      observer: null,
      lastText: '',
      lastChangedAt: Date.now(),
    };
    try {
      if (typeof MutationObserver === 'function') {
        const obs = new MutationObserver(() => {
          jobRec.lastDomMutAt = Date.now();
        });
        obs.observe(getSearchRoot(), { childList: true, subtree: true, characterData: true });
        jobRec.observer = obs;
      }
    } catch (_) {}
    window.__maamGroupJobs[jobId] = jobRec;

    composer.focus();
    if (composer.tagName === 'TEXTAREA' || composer.tagName === 'INPUT') {
      const tracker = composer._valueTracker;
      if (tracker && typeof tracker.setValue === 'function') {
        try { tracker.setValue(''); } catch (_) {}
      }
      const proto = composer.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      const desc = Object.getOwnPropertyDescriptor(proto, 'value');
      if (desc && typeof desc.set === 'function') {
        desc.set.call(composer, promptText);
      } else {
        composer.value = promptText;
      }
      try {
        composer.dispatchEvent(new InputEvent('input', { bubbles: true, cancelable: true, inputType: 'insertText', data: promptText }));
      } catch (_) {}
      composer.dispatchEvent(new Event('input', { bubbles: true }));
      composer.dispatchEvent(new Event('change', { bubbles: true }));
    } else {
      try {
        const sel = window.getSelection();
        if (sel) {
          sel.removeAllRanges();
          const range = document.createRange();
          range.selectNodeContents(composer);
          sel.addRange(range);
        }
        document.execCommand('insertText', false, promptText);
      } catch (_) {}
      if ((composer.innerText || '').trim() !== promptText.trim()) {
        composer.textContent = promptText;
        try {
          composer.dispatchEvent(new InputEvent('beforeinput', { bubbles: true, cancelable: true, inputType: 'insertText', data: promptText }));
        } catch (_) {}
        try {
          composer.dispatchEvent(new InputEvent('input', { bubbles: true, cancelable: true, inputType: 'insertText', data: promptText }));
        } catch (_) {
          composer.dispatchEvent(new Event('input', { bubbles: true }));
        }
      }
    }

    const isUsableSendBtn = (b) => {
      if (!b || b.disabled || b.getAttribute('aria-disabled') === 'true') return false;
      if (!isVisibleEl(b, 16, 16)) return false;
      const label = ((b.getAttribute('aria-label') || '') + ' ' + (b.getAttribute('title') || '') + ' ' + (b.getAttribute('data-testid') || '') + ' ' + (b.innerText || '')).trim().toLowerCase();
      if (/stop|停止|attach|upload|voice|mic|record|menu|上传|附件|附加|语音|录音|听写|dictat|模型/.test(label)) return false;
      return true;
    };

    const findSendBtn = (allowSvgFallback) => {
      const scopes = [];
      const form = composer.closest('form');
      if (form) scopes.push(form);
      let cur = composer.parentElement;
      for (let d = 0; cur && d < 6; d++) {
        if (!scopes.includes(cur)) scopes.push(cur);
        cur = cur.parentElement;
      }
      const adapterSendSels = Array.isArray(adapter.sendButtonSelectors) ? adapter.sendButtonSelectors : [];
      for (const sel of adapterSendSels) {
        if (!sel) continue;
        for (const scope of scopes) {
          try {
            const btns = Array.from(scope.querySelectorAll(sel));
            for (const b of btns) {
              if (isUsableSendBtn(b)) return b;
            }
          } catch (_) {}
        }
        try {
          const globalBtns = Array.from(document.querySelectorAll(sel));
          for (const b of globalBtns) {
            if (isUsableSendBtn(b)) return b;
          }
        } catch (_) {}
      }
      for (const scope of scopes) {
        const btns = Array.from(scope.querySelectorAll('button, [role="button"]'));
        for (const b of btns) {
          if (!isUsableSendBtn(b)) continue;
          const label = ((b.getAttribute('aria-label') || '') + ' ' + (b.getAttribute('title') || '') + ' ' + (b.getAttribute('data-testid') || '') + ' ' + (b.innerText || '')).trim().toLowerCase();
          if (b.getAttribute('type') === 'submit' || /send|submit|发送|提交|提问/.test(label)) {
            return b;
          }
        }
      }
      if (allowSvgFallback) {
        const near = composer.closest('form') || composer.parentElement?.parentElement || composer.parentElement;
        if (near) {
          const btns = Array.from(near.querySelectorAll('button, [role="button"]')).filter((b) => {
            if (!isUsableSendBtn(b)) return false;
            const label = ((b.getAttribute('aria-label') || '') + ' ' + (b.getAttribute('title') || '') + ' ' + (b.getAttribute('data-testid') || '') + ' ' + (b.innerText || '')).trim().toLowerCase();
            if (/plus|add|新建|历史/.test(label)) return false;
            return Boolean(b.querySelector('svg'));
          });
          if (btns.length > 0) return btns[btns.length - 1];
        }
      }
      return null;
    };

    const dispatchEnter = () => {
      try {
        composer.focus();
        ['keydown', 'keypress', 'keyup'].forEach((evType) => {
          composer.dispatchEvent(new KeyboardEvent(evType, {
            key: 'Enter',
            code: 'Enter',
            keyCode: 13,
            which: 13,
            bubbles: true,
            cancelable: true,
          }));
        });
      } catch (_) {}
    };

    let submitClicked = false;
    const trySubmit = (attempt) => {
      try {
        if (submitClicked) return;
        if (adapter.preferEnterSubmit && attempt === 0) {
          submitClicked = true;
          dispatchEnter();
          setTimeout(() => {
            try {
              const curBlocks = collectBaseline().texts;
              const rem = (composer.value || composer.innerText || '').trim();
              if (curBlocks.length <= baselineBlocks.length && rem.length >= Math.min(20, promptText.trim().length)) {
                const sb = findSendBtn(true);
                if (sb) sb.click();
              }
            } catch (_) {}
          }, 450);
          return;
        }
        const sendBtn = findSendBtn(attempt >= 4);
        if (sendBtn && !sendBtn.disabled && sendBtn.getAttribute('aria-disabled') !== 'true') {
          submitClicked = true;
          composer.focus();
          sendBtn.click();
          setTimeout(() => {
            try {
              const curBlocks = collectBaseline().texts;
              const rem = (composer.value || composer.innerText || '').trim();
              if (curBlocks.length <= baselineBlocks.length && rem.length >= Math.min(20, promptText.trim().length)) {
                dispatchEnter();
              }
            } catch (_) {}
          }, 450);
          return;
        }
        if (attempt < 20) {
          setTimeout(() => trySubmit(attempt + 1), 80);
          return;
        }
        submitClicked = true;
        dispatchEnter();
      } catch (_) {}
    };

    Promise.resolve().then(() => {
      setTimeout(() => trySubmit(0), 60);
    });

    return JSON.stringify({ ok: true });
  } catch (err) {
    return JSON.stringify({ ok: false, status: 'error', error: String(err) });
  }
})()"#
    .replace("__ADAPTER__", &adapter_json)
    .replace("__JOB_ID__", &job_json)
    .replace("__PROMPT__", &prompt_json)
}

#[cfg(desktop)]
fn build_group_poll_js(adapter: &SiteAdapterConfig, job_id: &str) -> String {
  let adapter_json = serde_json::to_string(adapter).unwrap_or_else(|_| "{}".to_string());
  let job_json = serde_json::to_string(job_id).unwrap_or_else(|_| "\"\"".to_string());
  r#"(() => {
  try {
    const adapter = __ADAPTER__;
    const jobId = __JOB_ID__;
    const job = window.__maamGroupJobs && window.__maamGroupJobs[jobId];
    if (!job) {
      return JSON.stringify({ state: 'error', text: '', error: 'The page was refreshed or the task context was lost' });
    }

    const isVisibleEl = (el, minW = 16, minH = 12) => {
      if (!el || !el.isConnected) return false;
      const r = el.getBoundingClientRect();
      if (r.width < minW || r.height < minH) return false;
      let cur = el;
      for (let d = 0; cur && cur.nodeType === 1 && d < 8; d++) {
        try {
          const st = getComputedStyle(cur);
          if (st.display === 'none' || st.visibility === 'hidden') return false;
          const op = parseFloat(st.opacity);
          if (!Number.isNaN(op) && op < 0.05) return false;
        } catch (_) {}
        cur = cur.parentElement;
      }
      return true;
    };

    const findAuthPrompt = () => {
      if (typeof window.__maamFindAuthPrompt === 'function') {
        const hit = window.__maamFindAuthPrompt();
        if (hit) return hit;
      }
      const containers = document.querySelectorAll('[role="dialog"], [role="alertdialog"], [aria-modal="true"], dialog, [class*="permission" i], [class*="approval" i], [class*="authorize" i], [class*="consent" i]');
      for (const box of containers) {
        if (box.closest && box.closest('nav, aside')) continue;
        if (!isVisibleEl(box, 120, 60)) continue;
        const txt = (box.innerText || '').trim();
        if (!/授权|允许|始终允许|批准|请求访问|权限|approve|authorize|permission/i.test(txt)) continue;
        const btns = box.querySelectorAll('button, [role="button"]');
        for (const b of btns) {
          if (!isVisibleEl(b, 20, 16) || b.disabled) continue;
          const label = ((b.innerText || b.getAttribute('aria-label') || '') + '').trim();
          if (/^(允许|始终允许|本次允许|批准|确认授权|同意|allow|allow once|always allow|approve|authorize)$/i.test(label)) {
            return txt.slice(0, 140);
          }
        }
      }
      return '';
    };

    if (window.__maamAutoApprove === true && typeof window.__maamScanAutoApprove === 'function') {
      if (window.__maamScanAutoApprove()) {
        return JSON.stringify({ state: 'streaming', text: job.lastText || '' });
      }
    }

    const authReason = findAuthPrompt();
    if (authReason) {
      return JSON.stringify({ state: 'needs_auth', text: job.lastText || '', error: 'This account triggered an authorization confirmation; please go to the native page, click Allow, then retry' });
    }

    const isInteractiveBtn = (b) => {
      if (!isVisibleEl(b, 12, 12) || b.disabled || b.getAttribute('aria-disabled') === 'true' || b.getAttribute('aria-hidden') === 'true') return false;
      try {
        if (getComputedStyle(b).pointerEvents === 'none') return false;
      } catch (_) {}
      return true;
    };
    const sendBtns = Array.from(document.querySelectorAll('button, [role="button"]')).filter((b) => {
      if (!isInteractiveBtn(b)) return false;
      const t = (b.innerText || b.getAttribute('aria-label') || b.getAttribute('title') || b.getAttribute('data-testid') || '').trim();
      return /^(发送|发送消息|Send|Send message)$/i.test(t);
    });
    const overlapsSendBtn = (el) => {
      if (!el || !sendBtns.length) return false;
      const r1 = el.getBoundingClientRect();
      return sendBtns.some((sb) => {
        if (sb === el) return false;
        const r2 = sb.getBoundingClientRect();
        return Math.abs(r1.top - r2.top) < 12 && Math.abs(r1.left - r2.left) < 12;
      });
    };

    const adapterStops = Array.isArray(adapter.stopButtonSelectors) ? adapter.stopButtonSelectors.filter(Boolean) : [];
    const baseStopSelector = 'button[aria-label*="Stop" i], button[aria-label*="停止"], button[data-testid*="stop" i]';
    const stopSelector = adapterStops.length ? adapterStops.join(', ') + ', ' + baseStopSelector : baseStopSelector;
    let domGenerating = false;
    let stopEls = [];
    try { stopEls = document.querySelectorAll(stopSelector); } catch (_) { stopEls = document.querySelectorAll(baseStopSelector); }
    for (const sEl of stopEls) {
      if (sEl.closest && sEl.closest('nav, aside, header')) continue;
      if (!isInteractiveBtn(sEl) || overlapsSendBtn(sEl)) continue;
      domGenerating = true;
      break;
    }
    if (!domGenerating) {
      const allBtns = document.querySelectorAll('button, [role="button"]');
      for (const b of allBtns) {
        if (!isInteractiveBtn(b) || overlapsSendBtn(b)) continue;
        const txt = (b.innerText || b.getAttribute('aria-label') || b.getAttribute('title') || '').trim();
        if (/^(停止|停止生成|Stop|Stop generating)$/i.test(txt)) {
          domGenerating = true;
          break;
        }
      }
    }

    const resolveActiveComposer = () => {
      if (job.composerEl && job.composerEl.isConnected) return job.composerEl;
      const compSels = Array.isArray(adapter.composerSelectors) ? adapter.composerSelectors : [];
      for (const sel of compSels) {
        if (!sel) continue;
        try {
          const list = Array.from(document.querySelectorAll(sel)).filter((el) => isVisibleEl(el, 80, 16));
          if (list.length > 0) {
            list.sort((a, b) => b.getBoundingClientRect().bottom - a.getBoundingClientRect().bottom);
            return list[0];
          }
        } catch (_) {}
      }
      const fallback = Array.from(document.querySelectorAll('textarea, [contenteditable="true"], [role="textbox"]'))
        .filter((el) => isVisibleEl(el, 100, 16));
      fallback.sort((a, b) => b.getBoundingClientRect().bottom - a.getBoundingClientRect().bottom);
      return fallback[0] || null;
    };
    const resolveChatColumn = (comp) => {
      const winH = window.innerHeight || document.documentElement.clientHeight || 800;
      if (comp && comp.isConnected) {
        let cur = comp.parentElement;
        while (cur && cur !== document.body && cur !== document.documentElement) {
          const r = cur.getBoundingClientRect();
          if (r.height >= winH * 0.5 && r.width >= 220) {
            return cur;
          }
          cur = cur.parentElement;
        }
      }
      return document.querySelector('main, [role="main"]') || document.body;
    };
    const resolveComposerBar = (comp, col) => {
      const winH = window.innerHeight || document.documentElement.clientHeight || 800;
      if (!comp || !comp.isConnected) return null;
      let bar = comp;
      let cur = comp.parentElement;
      while (cur && cur !== col && cur !== document.body) {
        const r = cur.getBoundingClientRect();
        if (r.height >= winH * 0.36) break;
        bar = cur;
        cur = cur.parentElement;
      }
      return bar;
    };

    const activeComposer = resolveActiveComposer();
    if (activeComposer) job.composerEl = activeComposer;
    const composerVal = activeComposer
      ? (activeComposer.value || activeComposer.innerText || '').trim()
      : '';
    const chatCol = resolveChatColumn(activeComposer);
    const composerBar = resolveComposerBar(activeComposer, chatCol);
    const colRect = (chatCol && chatCol !== document.body)
      ? chatCol.getBoundingClientRect()
      : (job.chatColRect || null);

    if (!domGenerating && composerBar && composerVal === '') {
      const barBtns = composerBar.querySelectorAll('button, [role="button"]');
      for (const b of barBtns) {
        if (!isInteractiveBtn(b) || overlapsSendBtn(b)) continue;
        const rectSvg = b.querySelector('svg rect');
        if (rectSvg && !b.querySelector('svg path, svg circle, svg line, svg polyline, svg polygon')) {
          const rRect = rectSvg.getBoundingClientRect();
          const rw = parseFloat(rectSvg.getAttribute('width') || '0') || rRect.width;
          const rh = parseFloat(rectSvg.getAttribute('height') || '0') || rRect.height;
          if (rw >= 6 && rw <= 20 && rh >= 6 && Math.abs(rw - rh) <= 2) {
            domGenerating = true;
            break;
          }
        }
      }
    }

    const busyRe = /Researching\s+\w+|Searching\s+for\b|正在搜索|正在联网搜索|正在检索|正在读取|正在解析|正在加载|正在生成|正在处理|努力思考中|努力工作中/gi;
    const curBodyBusyCount = ((document.body && document.body.innerText) ? (document.body.innerText.match(busyRe) || []).length : 0);
    if (curBodyBusyCount > (job.baselineBodyBusyCount || 0)) {
      domGenerating = true;
    }

    const extraWords = Array.isArray(adapter.transientStatusWords)
      ? adapter.transientStatusWords.map((w) => String(w || '').trim()).filter(Boolean)
      : [];
    const extraIdleRe = /^(?:空闲中|已连接|已阅读|消息|Idle|Connected|Hark|Muse)$/i;
    let statusBusy = false;
    let progressText = '';
    const isIdleOnlyStatus = (s) => /^(?:(?:Muse|Hark|空闲中|已连接|已阅读|消息|Idle|Connected)[….\s]*)+$/i.test((s || '').trim());
    const isTransientStatusText = (s) => {
      const t = (s || '').trim();
      if (!t) return false;
      if (extraWords.some((w) => t === w || t === ('Muse\n' + w) || t === ('Hark\n' + w))) {
        return true;
      }
      return /^(?:(?:Muse|Hark)[ \t\r\n]+(?:正在[\u4e00-\u9fa5]{1,10}|[\u4e00-\u9fa5]{1,8}中|已连接|已阅读|消息|Thinking|Warming\s*up|Sending|Working|Searching|Researching|Replying|Retrieving|Loading|Idle|Connected)[….\s]*|(?:Muse|Hark)[ \t\r\n]*|(?:正在预热|预热中|空闲中|已连接|连接中|正在连接|仍在发送中|发送中|努力工作中|工作中|努力思考中|正在思考|思考中|正在搜索|正在搜索网页|正在联网搜索|搜索中|正在检索|检索中|正在回复|回复中|正在分析|分析中|正在查询|查询中|正在处理|处理中|正在生成|生成中|正在准备|准备中|加载中|待命中|已阅读|消息|Thinking|Warming\s*up|Sending|Working|Searching|Researching|Replying|Retrieving|Loading|Idle|Connected)[….\s]*)+$/i.test(t);
    };
    const isTransientProgressOnly = (txt) => {
      const s = (txt || '').trim();
      if (!s) return false;
      if (isTransientStatusText(s)) return !isIdleOnlyStatus(s);
      const lines = s.split(/\r?\n/).map((l) => l.trim().replace(/[。….\s]+$/g, '')).filter(Boolean);
      if (lines.length === 0 || lines.length > 3 || s.length > 100) return false;
      return lines.every((l) =>
        /^(?:Muse|Hark|ChatGPT|Claude|Gemini|DeepSeek)$/i.test(l)
        || /^(?:正在|努力|准备|开始)[^\n。！？!?]{1,32}$/.test(l)
        || /^[\u4e00-\u9fa5A-Za-z0-9 _\-]{1,18}中$/.test(l)
        || /^(?:正在|努力|开始)?(?:搜索|联网搜索|检索|查询|思考|深度思考|分析|阅读|读取|读入|解析|打开|下载|提取|整合|合并|修订|完善|优化|确认|等待|接收|获取|拉取|同步|写入|保存|浏览|整理|生成|处理|准备|加载|连接|预热|调用|执行|工作|研究|检查|审阅|评审|核对|评估|起草|撰写|编写|规划|制定|综合|汇总|梳理|对比|查看|构思|草拟|校验|复核|总结)[^\n。！？!?]{0,30}$/.test(l)
        || /^(?:已(?:搜索|阅读|读取|检索|解析|接收|获取|加载|打开|提取|合并|整合|浏览|思考|检查|审阅|核对)[^\n。！？!?]{0,24})$/.test(l)
        || /^(?:Searching|Researching|Thinking|Analyzing|Reading|Browsing|Generating|Loading|Fetching|Parsing|Opening|Merging|Synthesizing|Processing|Preparing|Running|Calling|Executing|Working|Warming\s*up|Sending|Retrieving|Checking|Reviewing|Drafting|Writing|Planning|Summarizing|Verifying|Evaluating)\b[^\n.!?]{0,70}$/i.test(l)
      );
    };
    const escRe = (v) => v.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const cleanChrome = (txt) => {
      let s = (txt || '')
        .replace(/(\r?\n\s*(复制|Copy|Copy code|Regenerate|重新生成|重试|Retry|Share|分享|Edit|编辑|Like|Dislike)\s*)+$/gi, '')
        .trim();
      if (isTransientProgressOnly(s)) {
        statusBusy = true;
        if (!progressText) progressText = s;
        return '';
      }
      if (isTransientStatusText(s)) {
        if (!isIdleOnlyStatus(s) && !extraIdleRe.test(s)) statusBusy = true;
        return '';
      }
      const leadStatusRe = /^(?:(?:Muse|Hark)\s*\r?\n+|(?:正在预热|预热中|空闲中|仍在发送中|发送中|正在搜索网页|正在联网搜索|正在搜索|搜索中|正在思考|思考中|读取中|解析中|处理中|生成中|正在[^\r\n。！？!?]{1,28}[。….]?|已(?:搜索|阅读|读取|检索|解析)[^\r\n]{0,20}[。….]?|Thinking[.\s]*|Searching[.\s]*|Reading[.\s]*|Thought for \d+s?)\s*\r?\n+)+/i;
      s = s.replace(leadStatusRe, '').trim();
      const leadSpeakerRe = /^(?:(?:Gemini|ChatGPT|Claude|DeepSeek|Grok|Kimi)\s*(?:说|said|says)\s*[:：]?\s*\r?\n+|(?:Gemini|ChatGPT|Claude|DeepSeek|Grok|Kimi)\s*(?:说|said|says)\s*[:：]\s*)+/i;
      s = s.replace(leadSpeakerRe, '').trim();
      if (/^(?:Gemini|ChatGPT|Claude|DeepSeek|Grok|Kimi)\s*(?:说|said|says)\s*[:：]?$/i.test(s)) {
        return '';
      }
      const tailRe = /(?:(?:Muse|Hark)[ \t\r\n]+(?:正在[\u4e00-\u9fa5]{1,10}|[\u4e00-\u9fa5]{1,8}中|已连接|已阅读|消息|Thinking|Warming\s*up|Sending|Working|Searching|Researching|Replying|Retrieving|Loading|Idle|Connected)(?:[ \t\r\n]+消息)?)+$|(?:\r?\n|\s|^)(?:Muse|Hark|已连接|连接中|正在连接|正在预热|预热中|空闲中|仍在发送中|发送中|努力工作中|工作中|努力思考中|正在思考|思考中|正在搜索|正在搜索网页|搜索中|正在检索|检索中|正在回复|回复中|正在分析|分析中|正在查询|查询中|正在处理|处理中|正在生成|生成中|正在准备|准备中|加载中|待命中|消息|停止|发送|Sending|已阅读|给\s*Hark\s*发消息|附加文件|开始听写|添加附件|发送消息|留下心情|共享页面|更多选项|Go to Ideas|Customize your Feed|\d{1,2}:\d{2})$/i;
      for (let k = 0; k < 10; k++) {
        let next = s.replace(tailRe, '').trim();
        for (const ew of extraWords) {
          const ewRe = new RegExp('(?:\\r?\\n|\\s|^)(?:(?:Muse|Hark)\\s+)?' + escRe(ew) + '$', 'i');
          next = next.replace(ewRe, '').trim();
        }
        if (next === s) break;
        s = next;
      }
      if (isTransientProgressOnly(s)) {
        statusBusy = true;
        if (!progressText) progressText = s;
        return '';
      }
      if (isTransientStatusText(s)) {
        if (!isIdleOnlyStatus(s) && !extraIdleRe.test(s)) statusBusy = true;
        return '';
      }
      return s;
    };

    const normWs = (s) => (s || '').replace(/\s+/g, ' ').trim();
    const promptNorm = (job.promptText || '').trim();
    const promptNormWs = normWs(promptNorm);
    const isSameAsPrompt = (t) => {
      const s = (t || '').trim();
      if (!s) return true;
      if (s === promptNorm) return true;
      const nt = normWs(s);
      if (nt.length >= 12 && promptNormWs.includes(nt)) return true;
      if (job.promptHead && s.includes(job.promptHead) && s.length <= promptNorm.length + 120) return true;
      if (promptNorm.startsWith('[阶段要求]') && s.startsWith('[阶段要求]') && s.length <= promptNorm.length + 120) return true;
      if ((promptNorm.startsWith('[Stage Requirements]')) && s.startsWith('[Stage Requirements]') && s.length <= promptNorm.length + 120) return true;
      if (job.promptNeedle && s === job.promptNeedle && s.length <= promptNorm.length + 12) return true;
      if ((s.includes('不要复述上方方括号标题') || s.includes('不要重复上方协议标签') || s.includes('不要重复以上协议标签') || s.includes('do not repeat the bracketed titles above')) && (s.includes('[当前问题]') || s.includes('[Current Question]') || s.includes('[用户问题]') || s.includes('[当前群聊发言]'))) return true;
      return false;
    };

    let scopedList = null;
    const adapterListSels = Array.isArray(adapter.messageListSelectors) ? adapter.messageListSelectors : [];
    for (const sel of adapterListSels) {
      if (!sel || sel === 'main') continue;
      try {
        const el = chatCol.querySelector(sel);
        if (el && el.getBoundingClientRect().height > 10) { scopedList = el; break; }
      } catch (_) {}
    }
    if (!scopedList) {
      scopedList = chatCol.querySelector('[data-testid="message-list"], [data-testid*="chat-messages" i], [data-testid*="message-feed" i]');
    }
    const searchRoot = scopedList || chatCol;
    const isOutOfColBounds = (el) => {
      if (!colRect || colRect.width < 120 || !el || !el.getBoundingClientRect) return false;
      const r = el.getBoundingClientRect();
      if (r.width === 0 && r.height === 0) return false;
      return r.right < colRect.left - 16 || r.left > colRect.right + 16;
    };
    const isExcluded = (el) => Boolean(
      (composerBar && composerBar.contains(el))
      || (el.closest && el.closest('nav, aside, header, footer, form'))
      || isOutOfColBounds(el)
    );
    const isMessageWrapper = (el) => {
      const tid = (el.getAttribute('data-testid') || '').toLowerCase();
      if (/list|container|scroll|wrapper|feed|history|timestamp|time|date|header|footer|avatar/.test(tid)) return true;
      const nested = el.querySelectorAll('[data-message-author-role], [data-role], [data-testid="message-bubble"], [data-testid="message-text"], article').length;
      return nested > 1;
    };
    const extractCleanText = (rootNode, skipChrome) => {
      if (!rootNode) return '';
      const skipSel = skipChrome
        ? 'nav, aside, header, footer, form, button, script, style, time, svg, noscript, template, [hidden], [aria-hidden="true"]'
        : 'script, style, time, svg, noscript, template, [hidden], [aria-hidden="true"]';
      const blockSel = 'p, div, li, tr, h1, h2, h3, h4, h5, h6, pre, blockquote, article, section';
      const parts = [];
      const seenAnchors = new WeakSet();
      let lastBlk = null;
      let lastRow = null;
      let lastCell = null;
      try {
        const walker = document.createTreeWalker(rootNode, 4);
        let n;
        while ((n = walker.nextNode())) {
          const v = n.nodeValue;
          if (!v || !v.trim()) continue;
          const p = n.parentElement;
          if (!p || (skipChrome && composerBar && composerBar.contains(p)) || (p.closest && p.closest(skipSel))) continue;
          if (skipChrome && isOutOfColBounds(p)) continue;
          const anchor = p.closest ? p.closest('a[href]') : null;
          if (anchor && rootNode.contains(anchor)) {
            const href = (anchor.href || anchor.getAttribute('href') || '').trim();
            if (/^https?:\/\//i.test(href)) {
              if (seenAnchors.has(anchor)) continue;
              seenAnchors.add(anchor);
              const rawLabel = (anchor.innerText || anchor.textContent || '').trim();
              const uniqLines = [];
              for (const ln of rawLabel.split(/\r?\n/)) {
                const s = ln.replace(/\s+/g, ' ').trim();
                if (s && !uniqLines.includes(s)) uniqLines.push(s);
              }
              const label = uniqLines.join(' · ').replace(/[\[\]]/g, '').trim();
              const outToken = (!label || label === href) ? href : ('[' + label + '](' + href + ')');
              const row = p.closest ? p.closest('tr') : null;
              const cell = p.closest ? p.closest('td, th') : null;
              const blk = (p.closest && p.closest(blockSel)) || anchor;
              if (parts.length > 0) {
                if (row && row === lastRow && cell && cell !== lastCell) parts.push(' | ');
                else if (blk !== lastBlk) parts.push('\n');
              }
              parts.push(outToken);
              lastBlk = blk;
              lastRow = row;
              lastCell = cell;
              continue;
            }
          }
          const row = p.closest ? p.closest('tr') : null;
          const cell = p.closest ? p.closest('td, th') : null;
          const blk = (p.closest && p.closest(blockSel)) || p;
          if (parts.length > 0) {
            if (row && row === lastRow && cell && cell !== lastCell) parts.push(' | ');
            else if (blk !== lastBlk) parts.push('\n');
          }
          parts.push(v.trim());
          lastBlk = blk;
          lastRow = row;
          lastCell = cell;
        }
      } catch (_) {}
      return parts.join('').replace(/\n{3,}/g, '\n\n').trim();
    };
    const getNodeText = (el) => {
      if (!el) return '';
      if (el.querySelector && el.querySelector('table, tr, a[href^="http://"], a[href^="https://"]')) {
        return extractCleanText(el, false);
      }
      const t = (el.innerText || '').trim();
      if (t) return t;
      return extractCleanText(el, false);
    };
    const stripTailLite = (raw) => {
      let s = (raw || '').trim();
      for (let k = 0; k < 6; k++) {
        const next = s.replace(/(?:\r?\n|\s|^)(?:\d{1,2}:\d{2}|Muse|Hark|已阅读|已发送|已连接|空闲中|复制|Copy)$/i, '').trim();
        if (next === s) break;
        s = next;
      }
      return s;
    };
    const isOldBaselineText = (t) => {
      const raw = (t || '').trim();
      if (!raw) return true;
      const stripped = stripTailLite(raw);
      const nt = normWs(stripped);
      if (!nt) return true;
      if (job.baselineExact && (job.baselineExact.has(raw) || job.baselineExact.has(stripped))) return true;
      if (job.baselineCleanSet && (job.baselineCleanSet.has(raw) || job.baselineCleanSet.has(stripped))) return true;
      if (job.baselineLines && (job.baselineLines.has(raw) || job.baselineLines.has(stripped))) return true;
      if (nt.length >= 4 && job.baselineMainNorm && job.baselineMainNorm.includes(nt)) return true;
      if (nt.length >= 60 && job.baselineMainNorm) {
        const head48 = nt.slice(0, 48);
        const tail48 = nt.slice(-48);
        if (job.baselineMainNorm.includes(head48) && job.baselineMainNorm.includes(tail48)) return true;
        const tLines = stripped.split(/\r?\n/).map((l) => normWs(l)).filter((l) => l.length >= 12);
        if (tLines.length >= 3) {
          let hits = 0;
          for (const ln of tLines) {
            if (job.baselineMainNorm.includes(ln)) hits++;
          }
          if (hits / tLines.length >= 0.7) return true;
        }
      }
      if (nt.length >= 24 && Array.isArray(job.baselineBlockNorms)) {
        for (const b of job.baselineBlockNorms) {
          if (b.includes(nt) || (nt.includes(b) && b.length >= nt.length * 0.75)) return true;
        }
      }
      return false;
    };
    const isBaselineNode = (el) => Boolean(el && job.baselineDomEls && job.baselineDomEls.has(el));
    const isAfterLastBaseline = (el) => Boolean(
      el
      && job.lastBaselineEl
      && job.lastBaselineEl.isConnected
      && el !== job.lastBaselineEl
      && !el.contains(job.lastBaselineEl)
      && !job.lastBaselineEl.contains(el)
      && (job.lastBaselineEl.compareDocumentPosition(el) & 4)
    );

    const adapterAsst = Array.isArray(adapter.assistantMessageSelectors) ? adapter.assistantMessageSelectors.filter(Boolean) : [];
    const baseMsgSelector = '[data-message-author-role], [data-role], [data-testid="message-bubble"], [data-testid="message-text"], [data-testid*="assistant" i], [data-testid*="response" i], [data-testid*="turn" i], article, [class*="markdown" i], [class*="prose" i]';
    const allNodesSelector = adapterAsst.length ? adapterAsst.join(', ') + ', ' + baseMsgSelector : baseMsgSelector;
    let rawNodeList = [];
    try { rawNodeList = Array.from(searchRoot.querySelectorAll(allNodesSelector)); } catch (_) { rawNodeList = Array.from(searchRoot.querySelectorAll(baseMsgSelector)); }
    const allNodes = rawNodeList.filter((el) => !isExcluded(el) && !isMessageWrapper(el) && isVisibleEl(el, 20, 12));

    const fullMain = extractCleanText(searchRoot, true);
    const endMarker = '（请直接回答「当前问题」，不要复述上方方括号标题）';
    const endMarkerEn = '(Please answer the [Current Question] directly; do not repeat the bracketed titles above)';
    const hasEndMarker = (t) => (t || '').includes(endMarker) || (t || '').includes(endMarkerEn);
    const countEndMarkers = (t) => t ? ((t.split(endMarker).length - 1) + (t.split(endMarkerEn).length - 1)) : 0;
    const markerIdxZh = fullMain.lastIndexOf(endMarker);
    const markerIdxEn = fullMain.lastIndexOf(endMarkerEn);
    const markerIdx = Math.max(markerIdxZh, markerIdxEn);
    const markerLen = markerIdxEn > markerIdxZh ? endMarkerEn.length : endMarker.length;
    const needleIdx = job.promptNeedle ? fullMain.lastIndexOf(job.promptNeedle) : -1;
    const curMarkerCount = countEndMarkers(fullMain);
    const curNeedleCount = (fullMain && job.promptNeedle) ? (fullMain.split(job.promptNeedle).length - 1) : 0;
    const curHeadCount = (fullMain && job.promptHead) ? (fullMain.split(job.promptHead).length - 1) : 0;
    const hasNewMarker = curMarkerCount > (job.baselineMarkerCount || 0);
    const hasNewNeedle = curNeedleCount > (job.baselineNeedleCount || 0);
    const hasNewHead = curHeadCount > (job.baselineHeadCount || 0);
    const hasNewUserTurn = hasNewMarker || hasNewNeedle || hasNewHead;

    let userIdx = -1;
    const needleFull = job.promptNeedle || '';
    const needlePrefix = needleFull.length > 24 ? needleFull.slice(0, 24) : needleFull;
    const headFull = job.promptHead || '';
    const headPrefix = headFull.length > 24 ? headFull.slice(0, 24) : headFull;
    const matchesPromptSig = (txt) => Boolean(
      txt && (
        (needleFull && txt.includes(needleFull))
        || (needlePrefix.length >= 6 && txt.includes(needlePrefix))
        || (headFull && txt.includes(headFull))
        || (headPrefix.length >= 8 && txt.includes(headPrefix))
      )
    );
    if (needlePrefix || headPrefix || hasNewMarker) {
      for (let i = allNodes.length - 1; i >= 0; i--) {
        const el = allNodes[i];
        const rawT = getNodeText(el);
        if (!rawT) continue;
        if (isBaselineNode(el) && (!hasNewUserTurn || isOldBaselineText(rawT))) continue;
        if (matchesPromptSig(rawT) || (hasNewMarker && !isBaselineNode(el) && hasEndMarker(rawT))) {
          userIdx = i;
          break;
        }
      }
    }
    let userAnchorEl = userIdx >= 0 ? allNodes[userIdx] : null;
    if (!userAnchorEl && (needlePrefix || headPrefix || hasNewMarker)) {
      try {
        const walker = document.createTreeWalker(searchRoot, 4);
        let tNode;
        while ((tNode = walker.nextNode())) {
          const p = tNode.parentElement;
          if (!p || isExcluded(p)) continue;
          const v = (tNode.nodeValue || '').trim();
          if (!v) continue;
          if (isBaselineNode(p) && (!hasNewUserTurn || isOldBaselineText(v))) continue;
          if (matchesPromptSig(v) || (hasNewMarker && !isBaselineNode(p) && hasEndMarker(v))) {
            userAnchorEl = p;
          }
        }
      } catch (_) {}
    }

    let userTurnBox = userAnchorEl;
    if (userTurnBox) {
      const trivialSiblingRe = /^(?:\d{1,2}:\d{2}|👍|❤️|😂|🎉|复制|编辑|重试|Copy|Edit|Retry|已发送|已读)$/i;
      let cur = userTurnBox.parentElement;
      while (cur && cur !== searchRoot && cur !== chatCol && cur !== document.body) {
        if (composerBar && cur.contains(composerBar)) break;
        if (job.lastBaselineEl && job.lastBaselineEl.isConnected && cur.contains(job.lastBaselineEl)) break;
        const ct = (cur.innerText || '').trim();
        if (ct.length > promptNorm.length + 120) break;
        let hasAssistantSibling = false;
        let seenBranch = false;
        for (const ch of cur.children) {
          if (ch === userTurnBox || ch.contains(userTurnBox)) {
            seenBranch = true;
            continue;
          }
          if (seenBranch) {
            const st = (ch.innerText || '').trim();
            if (st && !trivialSiblingRe.test(st)) {
              hasAssistantSibling = true;
              break;
            }
          }
        }
        if (hasAssistantSibling) break;
        userTurnBox = cur;
        cur = cur.parentElement;
      }
    }

    const extractAfterUserTurn = (rootNode, turnBox) => {
      if (!rootNode || !turnBox) return { text: '', hasFreshDom: false };
      const skipSel = 'nav, aside, header, footer, form, button, script, style, time, svg, noscript, template, [hidden], [aria-hidden="true"]';
      const blockSel = 'p, div, li, tr, h1, h2, h3, h4, h5, h6, pre, blockquote, article, section';
      const parts = [];
      let hasFreshDom = false;
      let lastBlk = null;
      let lastRow = null;
      let lastCell = null;
      try {
        const walker = document.createTreeWalker(rootNode, 4);
        let n;
        while ((n = walker.nextNode())) {
          const v = n.nodeValue;
          if (!v || !v.trim()) continue;
          const p = n.parentElement;
          if (!p || (composerBar && composerBar.contains(p)) || (p.closest && p.closest(skipSel))) continue;
          if (turnBox === p || turnBox.contains(p) || (turnBox.compareDocumentPosition(p) & 4) === 0) continue;
          if (isBaselineNode(p) && job.lastBaselineEl && job.lastBaselineEl.isConnected && (job.lastBaselineEl.compareDocumentPosition(p) & 4) === 0) continue;
          if (isOutOfColBounds(p) || !isVisibleEl(p, 1, 1)) continue;
          if (!isBaselineNode(p)) hasFreshDom = true;
          const row = p.closest ? p.closest('tr') : null;
          const cell = p.closest ? p.closest('td, th') : null;
          const blk = (p.closest && p.closest(blockSel)) || p;
          if (parts.length > 0) {
            if (row && row === lastRow && cell && cell !== lastCell) parts.push(' | ');
            else if (blk !== lastBlk) parts.push('\n');
          }
          parts.push(v.trim());
          lastBlk = blk;
          lastRow = row;
          lastCell = cell;
        }
      } catch (_) {}
      return { text: parts.join('').replace(/\n{3,}/g, '\n\n').trim(), hasFreshDom };
    };

    const isBeforeUserAnchor = (el) => {
      const ref = userTurnBox || userAnchorEl;
      if (!ref || !el) return false;
      if (el === ref || el.contains(ref) || ref.contains(el)) return true;
      return (ref.compareDocumentPosition(el) & 4) === 0;
    };

    const sentIntoDom = Boolean(userTurnBox) || userIdx >= 0 || hasNewUserTurn || allNodes.length > (job.baselineCount || 0);
    const stillUnsent = !sentIntoDom && composerVal.length >= Math.min(20, promptNorm.length) && composerVal === promptNorm;

    const now = Date.now();
    const isAsyncAgent = Boolean(adapter.asyncAgent);
    const netState = window.__maamNet;
    const apiPats = Array.isArray(adapter.chatApiPatterns)
      ? adapter.chatApiPatterns.map((p) => String(p || '').toLowerCase()).filter(Boolean)
      : [];
    const netEntries = (netState && Array.isArray(netState.entries))
      ? netState.entries.filter((e) => e && e.id > (job.netStartSeq || 0))
      : [];
    const relevantNet = netEntries.filter((e) => {
      const u = (e.url || '').toLowerCase();
      const patMatch = apiPats.length ? apiPats.some((p) => u.includes(p)) : false;
      return e.method === 'POST' || e.isStream || patMatch;
    });
    const poolNet = relevantNet.filter((e) => e.method === 'POST' || e.isStream);
    const activePostStream = poolNet.some((e) => (e.method === 'POST' || (e.isStream && !isAsyncAgent)) && !e.done && (now - (e.updatedAt || e.startedAt || 0)) < 12000);
    const activePushStream = !isAsyncAgent && Boolean(netState && ((netState.wsLastAt > (job.netStartAt || 0) && now - netState.wsLastAt < 4000) || (netState.esLastAt > (job.netStartAt || 0) && now - netState.esLastAt < 4000)));
    const netGenerating = activePostStream || activePushStream;

    let candidateText = '';
    if (!stillUnsent) {
      const confirmedNewTurn = Boolean(userTurnBox) && (!isBaselineNode(userTurnBox) || hasNewUserTurn);
      if (confirmedNewTurn) {
        const afterRes = extractAfterUserTurn(searchRoot, userTurnBox);
        const afterDom = cleanChrome(afterRes.text);
        if (afterDom && !isSameAsPrompt(afterDom)) {
          if (!isOldBaselineText(afterDom) || (afterRes.hasFreshDom && afterDom.length <= 80)) {
            candidateText = afterDom;
          }
        }
      }

      if (!candidateText && (confirmedNewTurn || hasNewUserTurn || allNodes.length > (job.baselineCount || 0))) {
        const baseAsstSelector = '[data-message-author-role="assistant"], [data-role="assistant"], [data-testid*="assistant" i]';
        const assistantSelector = adapterAsst.length ? adapterAsst.join(', ') + ', ' + baseAsstSelector : baseAsstSelector;
        let rawAsstNodes = [];
        try { rawAsstNodes = Array.from(searchRoot.querySelectorAll(assistantSelector)); } catch (_) { rawAsstNodes = Array.from(searchRoot.querySelectorAll(baseAsstSelector)); }
        const assistantNodes = rawAsstNodes.filter((el) => !isExcluded(el) && !isMessageWrapper(el) && isVisibleEl(el, 20, 12));
        const collectedAsst = [];
        for (let i = 0; i < assistantNodes.length; i++) {
          const node = assistantNodes[i];
          if (isBeforeUserAnchor(node)) continue;
          if (job.baselineEls && job.baselineEls.has(node)) continue;
          if (isBaselineNode(node) && isOldBaselineText(cleanChrome(getNodeText(node)))) continue;
          if (!userTurnBox && job.lastBaselineEl && job.lastBaselineEl.isConnected && !isAfterLastBaseline(node)) continue;
          if (assistantNodes.some((other) => other !== node && other.contains(node))) continue;
          const t = cleanChrome(getNodeText(node));
          if (!t || isSameAsPrompt(t)) continue;
          const allowShortRepeat = confirmedNewTurn && !isBaselineNode(node) && t.length <= 80;
          if (!allowShortRepeat && isOldBaselineText(t)) continue;
          collectedAsst.push(t);
        }
        if (collectedAsst.length > 0) {
          candidateText = userTurnBox ? collectedAsst.join('\n\n') : collectedAsst[collectedAsst.length - 1];
        }
      }

      if (!candidateText && !userTurnBox && (hasNewUserTurn || allNodes.length > (job.baselineCount || 0))) {
        for (let i = allNodes.length - 1; i >= 0; i--) {
          if (i < (job.baselineCount || 0)) continue;
          const el = allNodes[i];
          if (job.baselineEls && job.baselineEls.has(el)) continue;
          if (isBaselineNode(el)) continue;
          if (job.lastBaselineEl && job.lastBaselineEl.isConnected && !isAfterLastBaseline(el)) continue;
          if (el.getAttribute('data-message-author-role') === 'user' || el.getAttribute('data-role') === 'user') continue;
          const rawElText = getNodeText(el);
          if (!rawElText || matchesPromptSig(rawElText)) continue;
          if (job.baselineSet && job.baselineSet.has(rawElText.slice(0, 220))) continue;
          let t = rawElText;
          if (t.startsWith(promptNorm)) t = t.slice(promptNorm.length).trim();
          t = cleanChrome(t);
          if (!t || isSameAsPrompt(t) || isOldBaselineText(t)) continue;
          candidateText = t;
          break;
        }
      }

      if (!candidateText) {
        let sliceStart = -1;
        if (hasNewMarker && markerIdx >= 0) {
          sliceStart = markerIdx + markerLen;
        } else if (hasNewNeedle && needleIdx >= 0) {
          sliceStart = needleIdx + job.promptNeedle.length;
        }
        if (sliceStart >= 0) {
          const after = cleanChrome(fullMain.slice(sliceStart));
          if (after && !isSameAsPrompt(after) && !isOldBaselineText(after)) candidateText = after;
        }
      }

      if (!candidateText) {
        for (let i = poolNet.length - 1; i >= 0; i--) {
          const nt = cleanChrome((poolNet[i].text || '').trim());
          if (nt && !isSameAsPrompt(nt) && !isOldBaselineText(nt)) {
            candidateText = nt;
            break;
          }
        }
        if (!candidateText && netState && netState.esLastAt > (job.netStartAt || 0) && netState.esText) {
          const est = cleanChrome(netState.esText);
          if (est && !isSameAsPrompt(est) && !isOldBaselineText(est)) candidateText = est;
        }
      }
    }

    const cleanupJob = () => {
      if (job && job.observer) {
        try { job.observer.disconnect(); } catch (_) {}
      }
      delete window.__maamGroupJobs[jobId];
    };

    if (statusBusy) {
      domGenerating = true;
    }
    const isGenerating = domGenerating || netGenerating;

    if (candidateText && candidateText !== job.lastText) {
      job.lastText = candidateText;
      job.lastChangedAt = now;
    }

    const stableMs = now - (job.lastChangedAt || job.startedAt);
    const elapsedMs = now - job.startedAt;
    const recentDomMut = Boolean(job.lastDomMutAt && (now - job.lastDomMutAt) < (isAsyncAgent ? 2500 : 1200));
    const effectiveGenerating = isGenerating || recentDomMut;

    if (job.lastText) {
      const trimmedLines = job.lastText.trim().split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
      const lastLine = trimmedLines.length ? trimmedLines[trimmedLines.length - 1] : '';
      const looksIncomplete =
        (job.lastText.length < 24 && !/[。！？.!?]$/.test(job.lastText))
        || /(?:[:：\-—*•]|^(?:#{1,6}\s+|\d+[.、]\s*)[^\n。！？.!?]{1,28})$/.test(lastLine);
      const neededStableMs = isAsyncAgent
        ? (looksIncomplete ? 9000 : (job.lastText.length < 40 ? 6000 : 4500))
        : (looksIncomplete ? 3600 : (job.lastText.length < 24 ? 1800 : 1400));
      const quietFallbackMs = Math.max(neededStableMs + 1500, isAsyncAgent ? 7500 : 4200);
      const noDomFallbackMs = Math.max(neededStableMs + 2000, isAsyncAgent ? 9000 : 4800);
      const hardStableCapMs = isAsyncAgent ? 30000 : 22000;
      if (
        (!effectiveGenerating && stableMs >= neededStableMs)
        || (!isGenerating && stableMs >= quietFallbackMs)
        || (!domGenerating && !recentDomMut && stableMs >= noDomFallbackMs)
        || stableMs >= hardStableCapMs
      ) {
        cleanupJob();
        return JSON.stringify({ state: 'done', text: job.lastText });
      }
      return JSON.stringify({ state: 'streaming', text: job.lastText, transient: false });
    }

    const okPost = [...relevantNet].reverse().find((e) => e.method === 'POST' && e.status >= 200 && e.status < 300);
    const fatalChatNet = [...relevantNet].reverse().find((e) => e.status === 401 || e.status === 403 || e.status === 429 || (e.method === 'POST' && e.status >= 400));
    if (!isGenerating && fatalChatNet && (now - (fatalChatNet.updatedAt || fatalChatNet.startedAt)) >= 2500) {
      cleanupJob();
      const msg = (fatalChatNet.status === 401 || fatalChatNet.status === 403)
        ? ('目标站点鉴权失效（HTTP ' + fatalChatNet.status + '），请前往该账号页面重新登录')
        : fatalChatNet.status === 429
          ? '触发目标站点限流（HTTP 429），请稍后点击重试'
          : ('目标接口报错（HTTP ' + fatalChatNet.status + (fatalChatNet.errorSnippet ? '：' + fatalChatNet.errorSnippet : '') + '）');
      return JSON.stringify({ state: 'error', text: '', error: msg });
    }

    const stuckStillSending = Boolean(progressText && progressText.includes('仍在发送中') && elapsedMs >= 15000);
    if (stuckStillSending) {
      cleanupJob();
      return JSON.stringify({ state: 'stalled_retry', text: '' });
    }

    if (isAsyncAgent && !job.lastText && !progressText && sentIntoDom && elapsedMs >= 7000) {
      progressText = okPost
        ? ('服务端已接收（HTTP ' + okPost.status + '），等待异步回复…')
        : '消息已发出，等待服务端响应…';
    }

    const timedOut = stillUnsent
      ? (elapsedMs >= 20000)
      : isAsyncAgent
        ? (elapsedMs >= 95000)
        : (!isGenerating && elapsedMs >= 65000);
    if (timedOut) {
      cleanupJob();
      const waitedSec = Math.round(elapsedMs / 1000);
      const msg = stillUnsent
        ? '消息已填入但未能自动触发发送，请前往该账号页面检查输入框'
        : okPost
          ? ('服务端已接收消息（HTTP ' + okPost.status + '，已等待 ' + waitedSec + ' 秒），但未返回回复（可能服务端静默跳过或长连接中断），可前往查看或手动重试')
          : (!sentIntoDom && !relevantNet.some((e) => e.method === 'POST'))
            ? '未检测到发送请求发出，请检查该账号登录或网络状态后重试'
            : ('发送后未检测到新回复（已等待 ' + waitedSec + ' 秒），可前往查看或手动重试');
      return JSON.stringify({ state: 'error', text: '', error: msg });
    }

    return JSON.stringify({ state: 'streaming', text: progressText, transient: Boolean(progressText) });
  } catch (err) {
    return JSON.stringify({ state: 'error', text: '', error: String(err) });
  }
})()"#
    .replace("__ADAPTER__", &adapter_json)
    .replace("__JOB_ID__", &job_json)
}

#[cfg(desktop)]
fn build_group_sync_latest_js(adapter: &SiteAdapterConfig, raw_user_content: &str) -> String {
  let adapter_json = serde_json::to_string(adapter).unwrap_or_else(|_| "{}".to_string());
  let query_json = serde_json::to_string(raw_user_content).unwrap_or_else(|_| "\"\"".to_string());
  r#"(() => {
  try {
    const adapter = __ADAPTER__;
    const rawUserContent = __QUERY__;
    const endMarker = '（请直接回答「当前问题」，不要复述上方方括号标题）';
    const endMarkerEn = '(Please answer the [Current Question] directly; do not repeat the bracketed titles above)';
    const hasEndMarker = (t) => (t || '').includes(endMarker) || (t || '').includes(endMarkerEn);

    const isVisibleEl = (el, minW = 16, minH = 12) => {
      if (!el || !el.isConnected) return false;
      const r = el.getBoundingClientRect();
      if (r.width < minW || r.height < minH) return false;
      let cur = el;
      for (let d = 0; cur && cur.nodeType === 1 && d < 8; d++) {
        try {
          const st = getComputedStyle(cur);
          if (st.display === 'none' || st.visibility === 'hidden') return false;
          const op = parseFloat(st.opacity);
          if (!Number.isNaN(op) && op < 0.05) return false;
        } catch (_) {}
        cur = cur.parentElement;
      }
      return true;
    };

    const resolveActiveComposer = () => {
      const compSels = Array.isArray(adapter.composerSelectors) ? adapter.composerSelectors : [];
      for (const sel of compSels) {
        if (!sel) continue;
        try {
          const list = Array.from(document.querySelectorAll(sel)).filter((el) => isVisibleEl(el, 80, 16));
          if (list.length > 0) {
            list.sort((a, b) => b.getBoundingClientRect().bottom - a.getBoundingClientRect().bottom);
            return list[0];
          }
        } catch (_) {}
      }
      const fallback = Array.from(document.querySelectorAll('textarea, [contenteditable="true"], [role="textbox"]'))
        .filter((el) => isVisibleEl(el, 100, 16));
      fallback.sort((a, b) => b.getBoundingClientRect().bottom - a.getBoundingClientRect().bottom);
      return fallback[0] || null;
    };
    const resolveChatColumn = (comp) => {
      const winH = window.innerHeight || document.documentElement.clientHeight || 800;
      if (comp && comp.isConnected) {
        let cur = comp.parentElement;
        while (cur && cur !== document.body && cur !== document.documentElement) {
          const r = cur.getBoundingClientRect();
          if (r.height >= winH * 0.5 && r.width >= 220) {
            return cur;
          }
          cur = cur.parentElement;
        }
      }
      return document.querySelector('main, [role="main"]') || document.body;
    };
    const resolveComposerBar = (comp, col) => {
      const winH = window.innerHeight || document.documentElement.clientHeight || 800;
      if (!comp || !comp.isConnected) return null;
      let bar = comp;
      let cur = comp.parentElement;
      while (cur && cur !== col && cur !== document.body) {
        const r = cur.getBoundingClientRect();
        if (r.height >= winH * 0.36) break;
        bar = cur;
        cur = cur.parentElement;
      }
      return bar;
    };

    const activeComposer = resolveActiveComposer();
    const chatCol = resolveChatColumn(activeComposer);
    const composerBar = resolveComposerBar(activeComposer, chatCol);
    const colRect = (chatCol && chatCol !== document.body) ? chatCol.getBoundingClientRect() : null;

    let scopedList = null;
    const adapterListSels = Array.isArray(adapter.messageListSelectors) ? adapter.messageListSelectors : [];
    for (const sel of adapterListSels) {
      if (!sel || sel === 'main') continue;
      try {
        const el = chatCol.querySelector(sel);
        if (el && el.getBoundingClientRect().height > 10) { scopedList = el; break; }
      } catch (_) {}
    }
    if (!scopedList) {
      scopedList = chatCol.querySelector('[data-testid="message-list"], [data-testid*="chat-messages" i], [data-testid*="message-feed" i]');
    }
    const searchRoot = scopedList || chatCol;
    const isOutOfColBounds = (el) => {
      if (!colRect || colRect.width < 120 || !el || !el.getBoundingClientRect) return false;
      const r = el.getBoundingClientRect();
      if (r.width === 0 && r.height === 0) return false;
      return r.right < colRect.left - 16 || r.left > colRect.right + 16;
    };
    const isExcluded = (el) => Boolean(
      (composerBar && composerBar.contains(el))
      || (el.closest && el.closest('nav, aside, header, footer, form'))
      || isOutOfColBounds(el)
    );
    const isMessageWrapper = (el) => {
      const tid = (el.getAttribute('data-testid') || '').toLowerCase();
      if (/list|container|scroll|wrapper|feed|history|timestamp|time|date|header|footer|avatar/.test(tid)) return true;
      const nested = el.querySelectorAll('[data-message-author-role], [data-role], [data-testid="message-bubble"], [data-testid="message-text"], article').length;
      return nested > 1;
    };
    const extractCleanText = (rootNode, skipChrome) => {
      if (!rootNode) return '';
      const skipSel = skipChrome
        ? 'nav, aside, header, footer, form, button, script, style, time, svg, noscript, template, [hidden], [aria-hidden="true"]'
        : 'script, style, time, svg, noscript, template, [hidden], [aria-hidden="true"]';
      const blockSel = 'p, div, li, tr, h1, h2, h3, h4, h5, h6, pre, blockquote, article, section';
      const parts = [];
      const seenAnchors = new WeakSet();
      let lastBlk = null;
      let lastRow = null;
      let lastCell = null;
      try {
        const walker = document.createTreeWalker(rootNode, 4);
        let n;
        while ((n = walker.nextNode())) {
          const v = n.nodeValue;
          if (!v || !v.trim()) continue;
          const p = n.parentElement;
          if (!p || (skipChrome && composerBar && composerBar.contains(p)) || (p.closest && p.closest(skipSel))) continue;
          if (skipChrome && isOutOfColBounds(p)) continue;
          const anchor = p.closest ? p.closest('a[href]') : null;
          if (anchor && rootNode.contains(anchor)) {
            const href = (anchor.href || anchor.getAttribute('href') || '').trim();
            if (/^https?:\/\//i.test(href)) {
              if (seenAnchors.has(anchor)) continue;
              seenAnchors.add(anchor);
              const rawLabel = (anchor.innerText || anchor.textContent || '').trim();
              const uniqLines = [];
              for (const ln of rawLabel.split(/\r?\n/)) {
                const s = ln.replace(/\s+/g, ' ').trim();
                if (s && !uniqLines.includes(s)) uniqLines.push(s);
              }
              const label = uniqLines.join(' · ').replace(/[\[\]]/g, '').trim();
              const outToken = (!label || label === href) ? href : ('[' + label + '](' + href + ')');
              const row = p.closest ? p.closest('tr') : null;
              const cell = p.closest ? p.closest('td, th') : null;
              const blk = (p.closest && p.closest(blockSel)) || anchor;
              if (parts.length > 0) {
                if (row && row === lastRow && cell && cell !== lastCell) parts.push(' | ');
                else if (blk !== lastBlk) parts.push('\n');
              }
              parts.push(outToken);
              lastBlk = blk;
              lastRow = row;
              lastCell = cell;
              continue;
            }
          }
          const row = p.closest ? p.closest('tr') : null;
          const cell = p.closest ? p.closest('td, th') : null;
          const blk = (p.closest && p.closest(blockSel)) || p;
          if (parts.length > 0) {
            if (row && row === lastRow && cell && cell !== lastCell) parts.push(' | ');
            else if (blk !== lastBlk) parts.push('\n');
          }
          parts.push(v.trim());
          lastBlk = blk;
          lastRow = row;
          lastCell = cell;
        }
      } catch (_) {}
      return parts.join('').replace(/\n{3,}/g, '\n\n').trim();
    };
    const getNodeText = (el) => {
      if (!el) return '';
      if (el.querySelector && el.querySelector('table, tr, a[href^="http://"], a[href^="https://"]')) {
        return extractCleanText(el, false);
      }
      const t = (el.innerText || '').trim();
      if (t) return t;
      return extractCleanText(el, false);
    };

    const extraWords = Array.isArray(adapter.transientStatusWords)
      ? adapter.transientStatusWords.map((w) => String(w || '').trim()).filter(Boolean)
      : [];
    const isIdleOnlyStatus = (s) => /^(?:(?:Muse|Hark|空闲中|已连接|已阅读|消息|Idle|Connected)[….\s]*)+$/i.test((s || '').trim());
    const isTransientStatusText = (s) => {
      const t = (s || '').trim();
      if (!t) return false;
      if (extraWords.some((w) => t === w || t === ('Muse\n' + w) || t === ('Hark\n' + w))) {
        return true;
      }
      return /^(?:(?:Muse|Hark)[ \t\r\n]+(?:正在[\u4e00-\u9fa5]{1,10}|[\u4e00-\u9fa5]{1,8}中|已连接|已阅读|消息|Thinking|Warming\s*up|Sending|Working|Searching|Researching|Replying|Retrieving|Loading|Idle|Connected)[….\s]*|(?:Muse|Hark)[ \t\r\n]*|(?:正在预热|预热中|空闲中|已连接|连接中|正在连接|仍在发送中|发送中|努力工作中|工作中|努力思考中|正在思考|思考中|正在搜索|正在搜索网页|正在联网搜索|搜索中|正在检索|检索中|正在回复|回复中|正在分析|分析中|正在查询|查询中|正在处理|处理中|正在生成|生成中|正在准备|准备中|加载中|待命中|已阅读|消息|Thinking|Warming\s*up|Sending|Working|Searching|Researching|Replying|Retrieving|Loading|Idle|Connected)[….\s]*)+$/i.test(t);
    };
    const isTransientProgressOnly = (txt) => {
      const s = (txt || '').trim();
      if (!s) return false;
      if (isTransientStatusText(s)) return !isIdleOnlyStatus(s);
      const lines = s.split(/\r?\n/).map((l) => l.trim().replace(/[。….\s]+$/g, '')).filter(Boolean);
      if (lines.length === 0 || lines.length > 3 || s.length > 100) return false;
      return lines.every((l) =>
        /^(?:Muse|Hark|ChatGPT|Claude|Gemini|DeepSeek)$/i.test(l)
        || /^(?:正在|努力|准备|开始)[^\n。！？!?]{1,32}$/.test(l)
        || /^[\u4e00-\u9fa5A-Za-z0-9 _\-]{1,18}中$/.test(l)
        || /^(?:正在|努力|开始)?(?:搜索|联网搜索|检索|查询|思考|深度思考|分析|阅读|读取|读入|解析|打开|下载|提取|整合|合并|修订|完善|优化|确认|等待|接收|获取|拉取|同步|写入|保存|浏览|整理|生成|处理|准备|加载|连接|预热|调用|执行|工作|研究|检查|审阅|评审|核对|评估|起草|撰写|编写|规划|制定|综合|汇总|梳理|对比|查看|构思|草拟|校验|复核|总结)[^\n。！？!?]{0,30}$/.test(l)
        || /^(?:已(?:搜索|阅读|读取|检索|解析|接收|获取|加载|打开|提取|合并|整合|浏览|思考|检查|审阅|核对)[^\n。！？!?]{0,24})$/.test(l)
        || /^(?:Searching|Researching|Thinking|Analyzing|Reading|Browsing|Generating|Loading|Fetching|Parsing|Opening|Merging|Synthesizing|Processing|Preparing|Running|Calling|Executing|Working|Warming\s*up|Sending|Retrieving|Checking|Reviewing|Drafting|Writing|Planning|Summarizing|Verifying|Evaluating)\b[^\n.!?]{0,70}$/i.test(l)
      );
    };
    const escRe = (v) => v.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const cleanChrome = (txt) => {
      let s = (txt || '')
        .replace(/(\r?\n\s*(复制|Copy|Copy code|Regenerate|重新生成|重试|Retry|Share|分享|Edit|编辑|Like|Dislike)\s*)+$/gi, '')
        .trim();
      if (isTransientProgressOnly(s) || isTransientStatusText(s)) return '';
      const leadStatusRe = /^(?:(?:Muse|Hark)\s*\r?\n+|(?:正在预热|预热中|空闲中|仍在发送中|发送中|正在搜索网页|正在联网搜索|正在搜索|搜索中|正在思考|思考中|读取中|解析中|处理中|生成中|正在[^\r\n。！？!?]{1,28}[。….]?|已(?:搜索|阅读|读取|检索|解析)[^\r\n]{0,20}[。….]?|Thinking[.\s]*|Searching[.\s]*|Reading[.\s]*|Thought for \d+s?)\s*\r?\n+)+/i;
      s = s.replace(leadStatusRe, '').trim();
      const leadSpeakerRe = /^(?:(?:Gemini|ChatGPT|Claude|DeepSeek|Grok|Kimi)\s*(?:说|said|says)\s*[:：]?\s*\r?\n+|(?:Gemini|ChatGPT|Claude|DeepSeek|Grok|Kimi)\s*(?:说|said|says)\s*[:：]\s*)+/i;
      s = s.replace(leadSpeakerRe, '').trim();
      if (/^(?:Gemini|ChatGPT|Claude|DeepSeek|Grok|Kimi)\s*(?:说|said|says)\s*[:：]?$/i.test(s)) return '';
      const tailRe = /(?:(?:Muse|Hark)[ \t\r\n]+(?:正在[\u4e00-\u9fa5]{1,10}|[\u4e00-\u9fa5]{1,8}中|已连接|已阅读|消息|Thinking|Warming\s*up|Sending|Working|Searching|Researching|Replying|Retrieving|Loading|Idle|Connected)(?:[ \t\r\n]+消息)?)+$|(?:\r?\n|\s|^)(?:Muse|Hark|已连接|连接中|正在连接|正在预热|预热中|空闲中|仍在发送中|发送中|努力工作中|工作中|努力思考中|正在思考|思考中|正在搜索|正在搜索网页|搜索中|正在检索|检索中|正在回复|回复中|正在分析|分析中|正在查询|查询中|正在处理|处理中|正在生成|生成中|正在准备|准备中|加载中|待命中|消息|停止|发送|Sending|已阅读|给\s*Hark\s*发消息|附加文件|开始听写|添加附件|发送消息|留下心情|共享页面|更多选项|Go to Ideas|Customize your Feed|\d{1,2}:\d{2})$/i;
      for (let k = 0; k < 10; k++) {
        let next = s.replace(tailRe, '').trim();
        for (const ew of extraWords) {
          const ewRe = new RegExp('(?:\\r?\\n|\\s|^)(?:(?:Muse|Hark)\\s+)?' + escRe(ew) + '$', 'i');
          next = next.replace(ewRe, '').trim();
        }
        if (next === s) break;
        s = next;
      }
      if (isTransientProgressOnly(s) || isTransientStatusText(s)) return '';
      return s;
    };

    const normWs = (s) => (s || '').replace(/\s+/g, ' ').trim();
    const rawQ = (rawUserContent || '').trim();
    const qLines = rawQ.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
    qLines.sort((a, b) => b.length - a.length);
    const qLongest = qLines[0] || rawQ;
    const qNeedle = qLongest.slice(0, 48);
    const qPrefix = qNeedle.length > 24 ? qNeedle.slice(0, 24) : qNeedle;
    const rawQNorm = normWs(rawQ);
    const isPromptOverlap = (t) => {
      const s = (t || '').trim();
      if (!s) return true;
      if (rawQ && s === rawQ) return true;
      const ns = normWs(s);
      if (rawQNorm && ns.length >= 12 && rawQNorm.includes(ns)) return true;
      if ((s.includes('不要复述上方方括号标题') || s.includes('不要重复上方协议标签') || s.includes('不要重复以上协议标签') || s.includes('do not repeat the bracketed titles above')) && (s.includes('[当前问题]') || s.includes('[Current Question]') || s.includes('[用户问题]') || s.includes('[当前群聊发言]'))) return true;
      if ((s.startsWith('[阶段要求]') || s.startsWith('[Stage Requirements]')) && hasEndMarker(s)) return true;
      return false;
    };

    const adapterAsst = Array.isArray(adapter.assistantMessageSelectors) ? adapter.assistantMessageSelectors.filter(Boolean) : [];
    const baseMsgSelector = '[data-message-author-role], [data-role], [data-testid="message-bubble"], [data-testid="message-text"], [data-testid*="assistant" i], [data-testid*="response" i], [data-testid*="turn" i], article, [class*="markdown" i], [class*="prose" i]';
    const allNodesSelector = adapterAsst.length ? adapterAsst.join(', ') + ', ' + baseMsgSelector : baseMsgSelector;
    let rawNodeList = [];
    try { rawNodeList = Array.from(searchRoot.querySelectorAll(allNodesSelector)); } catch (_) { rawNodeList = Array.from(searchRoot.querySelectorAll(baseMsgSelector)); }
    const allNodes = rawNodeList.filter((el) => !isExcluded(el) && !isMessageWrapper(el) && isVisibleEl(el, 20, 12));

    let userAnchorEl = null;
    if (qPrefix.length >= 4) {
      for (let i = allNodes.length - 1; i >= 0; i--) {
        const rawT = getNodeText(allNodes[i]);
        if (rawT && ((qNeedle && rawT.includes(qNeedle)) || (qPrefix.length >= 6 && rawT.includes(qPrefix)))) {
          userAnchorEl = allNodes[i];
          break;
        }
      }
      if (!userAnchorEl) {
        try {
          const walker = document.createTreeWalker(searchRoot, 4);
          let tNode;
          while ((tNode = walker.nextNode())) {
            const p = tNode.parentElement;
            if (!p || isExcluded(p)) continue;
            const v = (tNode.nodeValue || '').trim();
            if (v && ((qNeedle && v.includes(qNeedle)) || (qPrefix.length >= 6 && v.includes(qPrefix)))) {
              userAnchorEl = p;
            }
          }
        } catch (_) {}
      }
    }
    if (!userAnchorEl) {
      for (let i = allNodes.length - 1; i >= 0; i--) {
        const rawT = getNodeText(allNodes[i]);
        if (rawT && (hasEndMarker(rawT) || rawT.includes('[当前问题]') || rawT.includes('[Current Question]') || rawT.includes('[阶段要求]') || rawT.includes('[Stage Requirements]'))) {
          userAnchorEl = allNodes[i];
          break;
        }
      }
      if (!userAnchorEl) {
        try {
          const walker = document.createTreeWalker(searchRoot, 4);
          let tNode;
          while ((tNode = walker.nextNode())) {
            const p = tNode.parentElement;
            if (!p || isExcluded(p)) continue;
            const v = (tNode.nodeValue || '').trim();
            if (v && (hasEndMarker(v) || v.includes('[当前问题]') || v.includes('[Current Question]') || v.includes('[阶段要求]') || v.includes('[Stage Requirements]'))) {
              userAnchorEl = p;
            }
          }
        } catch (_) {}
      }
    }

    let userTurnBox = userAnchorEl;
    if (userTurnBox) {
      const trivialSiblingRe = /^(?:\d{1,2}:\d{2}|👍|❤️|😂|🎉|复制|编辑|重试|Copy|Edit|Retry|已发送|已读)$/i;
      let cur = userTurnBox.parentElement;
      while (cur && cur !== searchRoot && cur !== chatCol && cur !== document.body) {
        if (composerBar && cur.contains(composerBar)) break;
        let hasAssistantSibling = false;
        let seenBranch = false;
        for (const ch of cur.children) {
          if (ch === userTurnBox || ch.contains(userTurnBox)) {
            seenBranch = true;
            continue;
          }
          if (seenBranch) {
            const st = (ch.innerText || '').trim();
            if (st && !trivialSiblingRe.test(st)) {
              hasAssistantSibling = true;
              break;
            }
          }
        }
        if (hasAssistantSibling) break;
        userTurnBox = cur;
        cur = cur.parentElement;
      }
    }

    const extractAfterUserTurn = (rootNode, turnBox) => {
      if (!rootNode || !turnBox) return '';
      const skipSel = 'nav, aside, header, footer, form, button, script, style, time, svg, noscript, template, [hidden], [aria-hidden="true"]';
      const blockSel = 'p, div, li, tr, h1, h2, h3, h4, h5, h6, pre, blockquote, article, section';
      const parts = [];
      let lastBlk = null;
      let lastRow = null;
      let lastCell = null;
      try {
        const walker = document.createTreeWalker(rootNode, 4);
        let n;
        while ((n = walker.nextNode())) {
          const v = n.nodeValue;
          if (!v || !v.trim()) continue;
          const p = n.parentElement;
          if (!p || (composerBar && composerBar.contains(p)) || (p.closest && p.closest(skipSel))) continue;
          if (turnBox === p || turnBox.contains(p) || (turnBox.compareDocumentPosition(p) & 4) === 0) continue;
          if (isOutOfColBounds(p) || !isVisibleEl(p, 1, 1)) continue;
          const row = p.closest ? p.closest('tr') : null;
          const cell = p.closest ? p.closest('td, th') : null;
          const blk = (p.closest && p.closest(blockSel)) || p;
          if (parts.length > 0) {
            if (row && row === lastRow && cell && cell !== lastCell) parts.push(' | ');
            else if (blk !== lastBlk) parts.push('\n');
          }
          parts.push(v.trim());
          lastBlk = blk;
          lastRow = row;
          lastCell = cell;
        }
      } catch (_) {}
      return parts.join('').replace(/\n{3,}/g, '\n\n').trim();
    };

    const isBeforeUserAnchor = (el) => {
      const ref = userTurnBox || userAnchorEl;
      if (!ref || !el) return false;
      if (el === ref || el.contains(ref) || ref.contains(el)) return true;
      return (ref.compareDocumentPosition(el) & 4) === 0;
    };

    let text = '';
    if (userTurnBox) {
      const afterDom = cleanChrome(extractAfterUserTurn(searchRoot, userTurnBox));
      if (afterDom && !isPromptOverlap(afterDom)) {
        text = afterDom;
      }
    }

    if (!text) {
      const baseAsstSelector = '[data-message-author-role="assistant"], [data-role="assistant"], [data-testid*="assistant" i]';
      const assistantSelector = adapterAsst.length ? adapterAsst.join(', ') + ', ' + baseAsstSelector : baseAsstSelector;
      let rawAsstNodes = [];
      try { rawAsstNodes = Array.from(searchRoot.querySelectorAll(assistantSelector)); } catch (_) { rawAsstNodes = Array.from(searchRoot.querySelectorAll(baseAsstSelector)); }
      const assistantNodes = rawAsstNodes.filter((el) => !isExcluded(el) && !isMessageWrapper(el) && isVisibleEl(el, 20, 12));
      const collected = [];
      for (let i = 0; i < assistantNodes.length; i++) {
        const node = assistantNodes[i];
        if (userTurnBox && isBeforeUserAnchor(node)) continue;
        if (assistantNodes.some((other) => other !== node && other.contains(node))) continue;
        const t = cleanChrome(getNodeText(node));
        if (!t || isPromptOverlap(t)) continue;
        collected.push(t);
      }
      if (collected.length > 0) {
        text = userTurnBox ? collected.join('\n\n') : collected[collected.length - 1];
      }
    }

    if (!text) {
      for (let i = allNodes.length - 1; i >= 0; i--) {
        const el = allNodes[i];
        if (userTurnBox && isBeforeUserAnchor(el)) continue;
        if (el.getAttribute('data-message-author-role') === 'user' || el.getAttribute('data-role') === 'user') continue;
        const rawT = getNodeText(el);
        if (!rawT || rawT.includes('[阶段要求]') || rawT.includes('[Stage Requirements]') || hasEndMarker(rawT) || (qNeedle && rawT.includes(qNeedle))) continue;
        const t = cleanChrome(rawT);
        if (!t || isPromptOverlap(t)) continue;
        text = t;
        break;
      }
    }

    return JSON.stringify({
      ok: Boolean(text),
      text: text || '',
      error: text ? '' : '未在当前页面检测到可同步的助手回复',
    });
  } catch (err) {
    return JSON.stringify({ ok: false, text: '', error: String(err) });
  }
})()"#
    .replace("__ADAPTER__", &adapter_json)
    .replace("__QUERY__", &query_json)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountPageError {
  pub provider_id: ProviderId,
  pub uuid: String,
  pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagerSnapshot {
  pub platform: &'static str,
  pub providers: Vec<ProviderInfo>,
  pub accounts: Vec<AccountRecord>,
  pub selected_provider_id: ProviderId,
  pub active_account: Option<AccountKey>,
  pub switching_account: Option<AccountKey>,
  pub warm_accounts: Vec<AccountKey>,
  pub last_committed: Option<AccountKey>,
  pub pending_cleanup: Vec<AccountKey>,
  pub conflicts: Vec<ConflictItem>,
  pub notice: Option<String>,
  pub modal_active: bool,
  pub settings: AppSettings,
  pub global_shortcut_active: bool,
  pub global_shortcut_error: Option<String>,
  pub group_chats: Vec<GroupChatRecord>,
  pub active_group_id: Option<String>,
  pub external_agents: Vec<ExternalAgentRecord>,
  pub cue_direct_chats: Vec<CueDirectChatRecord>,
  pub proxy_pools: Vec<ProxyPool>,
  pub account_errors: Vec<AccountPageError>,
  pub cue_browser_waiting_uuid: Option<String>,
  pub hark_browser_waiting_uuid: Option<String>,
  #[serde(default)]
  pub dot_browser_waiting_uuid: Option<String>,
  #[serde(default)]
  pub dot_oauth_authorize_url: Option<String>,
  pub official_relay_url: Option<String>,
  #[serde(default)]
  pub protocol_capture_enabled: bool,
  #[serde(default)]
  pub custom_providers: Vec<CustomProviderRecord>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyPoolNodeTestResult {
  #[serde(skip_serializing_if = "Option::is_none")]
  pub node_id: Option<String>,
  pub proxy: String,
  pub ok: bool,
  pub latency_ms: u64,
  pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProxyHealthResult {
  pub provider_id: ProviderId,
  pub uuid: String,
  pub configured: bool,
  pub ok: bool,
  pub latency_ms: Option<u64>,
  pub message: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub route_label: Option<String>,
}

#[cfg(desktop)]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadNoticeEvent {
  pub id: u64,
  pub filename: String,
  pub status: &'static str,
  pub error: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
struct PendingExternalAuth {
  account_key: AccountKey,
  switch_seq: u64,
  nonce: String,
}

#[cfg(desktop)]
struct WarmDesktopEntry {
  account_key: AccountKey,
  view_instance_id: u64,
  webview_label: String,
  popup_label: Option<String>,
  paint_ready: bool,
  staged_painted: bool,
  navigation_reached: bool,
  load_gen: Arc<AtomicU64>,
  last_url: Option<Url>,
  captured_identity_hint: Option<String>,
  watcher_running: bool,
  probe_notify: Arc<tokio::sync::Notify>,
  last_used_ms: u64,
  alive_flag: Arc<AtomicBool>,
}

struct ActiveSessionSlot {
  account_key: AccountKey,
  view_instance_id: u64,
  #[cfg_attr(desktop, allow(dead_code))]
  switch_seq: u64,
  committed: bool,
}

#[cfg_attr(not(desktop), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AccountQuotaEval {
  depleted: bool,
  sticky_ok: bool,
  tier: u8,
  effective_used_pct: u8,
}

#[cfg_attr(not(desktop), allow(dead_code))]
fn is_quota_value_depleted(val: &str) -> bool {
  val.contains("用尽")
    || val.contains("耗尽")
    || val.contains("DEPLETED")
    || val.contains("剩余 0")
    || val.contains("剩余0")
}

#[cfg_attr(not(desktop), allow(dead_code))]
fn is_quota_value_low(val: &str) -> bool {
  val.contains("偏低") || val.contains("LOW")
}

#[cfg_attr(not(desktop), allow(dead_code))]
fn evaluate_account_quota(acc: &AccountRecord) -> AccountQuotaEval {
  if let Some(d) = &acc.quota_detail {
    let plan_used = d.plan_used_percent.map(|p| p.min(100));
    let plan_val = d.plan_value.as_str();
    let plan_depleted = plan_used.is_some_and(|p| p >= 100) || is_quota_value_depleted(plan_val);
    let plan_low = !plan_depleted
      && (plan_used.is_some_and(|p| p >= AUTO_ROUTE_STICKY_MAX_USED_PCT)
        || is_quota_value_low(plan_val));

    let has_extra = d.extra_label.is_some()
      || d.extra_value.is_some()
      || d.extra_used_percent.is_some();
    let extra_used = d.extra_used_percent.map(|p| p.min(100));
    let extra_val = d.extra_value.as_deref().unwrap_or("");
    let extra_depleted = has_extra
      && (extra_used.is_some_and(|p| p >= 100) || is_quota_value_depleted(extra_val));
    let extra_low = has_extra
      && !extra_depleted
      && (extra_used.is_some_and(|p| p >= AUTO_ROUTE_STICKY_MAX_USED_PCT)
        || is_quota_value_low(extra_val));
    let extra_is_cap = d.extra_label.as_deref().is_some_and(|lbl| {
      let lower = lbl.to_ascii_lowercase();
      lbl.contains('月')
        || lbl.contains('周')
        || lower.contains("monthly")
        || lower.contains("weekly")
    });

    if extra_is_cap {
      if plan_depleted || extra_depleted {
        return AccountQuotaEval {
          depleted: true,
          sticky_ok: false,
          tier: 4,
          effective_used_pct: 100,
        };
      }
      let effective_used_pct = plan_used.unwrap_or(0).max(extra_used.unwrap_or(0));
      let low = plan_low || extra_low;
      return AccountQuotaEval {
        depleted: false,
        sticky_ok: !low,
        tier: if low { 1 } else { 0 },
        effective_used_pct,
      };
    }

    if plan_depleted {
      if !has_extra || extra_depleted {
        return AccountQuotaEval {
          depleted: true,
          sticky_ok: false,
          tier: 4,
          effective_used_pct: 100,
        };
      }
      return AccountQuotaEval {
        depleted: false,
        sticky_ok: !extra_low,
        tier: if extra_low { 2 } else { 1 },
        effective_used_pct: extra_used.unwrap_or(if extra_low { 90 } else { 50 }),
      };
    }

    let sticky_ok = !plan_low;
    let effective_used_pct = plan_used.unwrap_or(if plan_low { 90 } else { 50 });
    return AccountQuotaEval {
      depleted: false,
      sticky_ok,
      tier: if plan_low { 1 } else { 0 },
      effective_used_pct,
    };
  }

  if let Some(rem) = acc.quota_percent {
    let used = 100u8.saturating_sub(rem.min(100));
    if used >= 100 || acc.quota_text.as_deref().is_some_and(is_quota_value_depleted) {
      return AccountQuotaEval {
        depleted: true,
        sticky_ok: false,
        tier: 4,
        effective_used_pct: 100,
      };
    }
    let low = used >= AUTO_ROUTE_STICKY_MAX_USED_PCT
      || acc.quota_text.as_deref().is_some_and(is_quota_value_low);
    return AccountQuotaEval {
      depleted: false,
      sticky_ok: !low,
      tier: if low { 1 } else { 0 },
      effective_used_pct: used,
    };
  }

  if let Some(txt) = acc.quota_text.as_deref() {
    if is_quota_value_depleted(txt) {
      return AccountQuotaEval {
        depleted: true,
        sticky_ok: false,
        tier: 4,
        effective_used_pct: 100,
      };
    }
    if is_quota_value_low(txt) {
      return AccountQuotaEval {
        depleted: false,
        sticky_ok: false,
        tier: 1,
        effective_used_pct: 90,
      };
    }
  }

  AccountQuotaEval {
    depleted: false,
    sticky_ok: true,
    tier: 3,
    effective_used_pct: 50,
  }
}

struct InnerState {
  store_path: PathBuf,
  app_data_dir: PathBuf,
  store: AccountsStoreFile,
  conflicts: Vec<ConflictItem>,
  selected_provider_id: ProviderId,
  active_slot: Option<ActiveSessionSlot>,
  last_active_per_provider: HashMap<ProviderId, AccountKey>,
  #[cfg(desktop)]
  warm_pool: HashMap<AccountKey, WarmDesktopEntry>,
  #[cfg(desktop)]
  prewarm_failed: HashSet<AccountKey>,
  #[cfg(desktop)]
  cookie_checked_at: HashMap<AccountKey, u64>,
  #[cfg(desktop)]
  in_flight_group_members: HashMap<AccountKey, usize>,
  group_context_synced: HashMap<(String, AccountKey), (u64, u64)>,
  #[cfg(desktop)]
  group_member_locks: HashMap<AccountKey, Arc<tokio::sync::Mutex<()>>>,
  #[cfg_attr(not(desktop), allow(dead_code))]
  group_channel_last_account: HashMap<(String, ProviderId), AccountKey>,
  #[cfg_attr(not(desktop), allow(dead_code))]
  stopped_group_chains: HashSet<String>,
  /// Relay chains currently running, keyed by (group_id, user_msg_id, hop).
  /// Stops the same hop being dispatched twice at once (duplicate prompts).
  #[cfg_attr(not(desktop), allow(dead_code))]
  in_flight_a2a_chains: HashSet<(String, String, u8)>,
  #[cfg_attr(not(desktop), allow(dead_code))]
  account_last_assigned_ms: HashMap<AccountKey, u64>,
  #[cfg_attr(not(desktop), allow(dead_code))]
  account_cooldown_until_ms: HashMap<AccountKey, u64>,
  account_page_errors: HashMap<AccountKey, String>,
  cookie_identity_hints: HashMap<AccountKey, String>,
  pending_external_auth: Option<PendingExternalAuth>,
  cue_browser_waiting_uuid: Option<String>,
  hark_browser_waiting_uuid: Option<String>,
  dot_browser_waiting_uuid: Option<String>,
  dot_oauth_authorize_url: Option<String>,
  xiaodou_pending_clear: HashSet<AccountKey>,
  xiaodou_sms_pre_cookies: HashMap<String, Vec<platform::ImportedCookieSpec>>,
  notice: Option<String>,
  modal_active: bool,
  #[cfg_attr(not(desktop), allow(dead_code))]
  desktop_drawer_open: bool,
  #[cfg_attr(not(desktop), allow(dead_code))]
  desktop_left_pane_width: f64,
  #[cfg_attr(not(desktop), allow(dead_code))]
  desktop_top_offset: f64,
  #[cfg_attr(not(desktop), allow(dead_code))]
  desktop_css_zoom_x: f64,
  #[cfg_attr(not(desktop), allow(dead_code))]
  desktop_css_zoom_y: f64,
  #[cfg_attr(not(desktop), allow(dead_code))]
  desktop_effective_dark: bool,
  global_shortcut_active: bool,
  global_shortcut_error: Option<String>,
  active_group_id: Option<String>,
  lan_sync_cancel: Option<tokio::sync::oneshot::Sender<()>>,
  active_relay_drop: Option<crate::sync_bundle::ActiveRelayDrop>,
  pending_open_urls: HashMap<AccountKey, String>,
  protocol_capture_enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportProtocolCaptureResponse {
  pub filename: String,
  pub saved_path: Option<String>,
  pub app_data_path: String,
  pub download_id: Option<u64>,
  pub entry_count: usize,
  pub script_hint_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSyncBundleResponse {
  pub snapshot: ManagerSnapshot,
  pub summary: crate::sync_bundle::SyncImportSummary,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportChatMarkdownResponse {
  pub filename: String,
  pub saved_path: Option<String>,
  pub download_id: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanQrResult {
  pub content: String,
  pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct XiaodouQrStartResult {
  pub token: String,
  pub qr_data_url: String,
  pub expire_time: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct XiaodouQrPollResult {
  pub status: String,
  pub message: Option<String>,
  pub snapshot: Option<ManagerSnapshot>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct XiaodouSmsSendResponse {
  pub retry_after_secs: u64,
  pub message: String,
}

#[cfg(any(desktop, target_os = "android"))]
#[derive(Default)]
struct PendingCueLoginState {
  nonces: HashMap<
    String,
    (
      String,
      Option<tokio::sync::oneshot::Sender<Result<ManagerSnapshot, String>>>,
    ),
  >,
  latest_uuid: Option<String>,
  #[cfg(desktop)]
  last_browser_open: Option<(String, u64)>,
  #[cfg(desktop)]
  last_oauth_urls: HashMap<String, String>,
}

#[derive(Default)]
struct PendingHarkLoginState {
  nonces: HashMap<String, (String, String, Option<String>)>,
  latest_nonce: Option<String>,
  #[cfg(mobile)]
  last_browser_open: Option<(String, u64)>,
  #[allow(dead_code)]
  last_oauth_urls: HashMap<String, String>,
}

struct DotOAuthPending {
  uuid: String,
  state: String,
  code_verifier: String,
  redirect_uri: String,
  #[allow(dead_code)]
  auth_url: String,
  cancel_tx: Option<tokio::sync::oneshot::Sender<()>>,
}

const MAX_PROTOCOL_AUTO_APPROVALS: usize = 6;

// Wasis v2.10: text-stability turn completion for A2A relay turns.
// The protocol stream only returns on its own done signal, an idle
// timeout, or the hard deadline (see protocol_muse.rs), so a reply whose
// text is already fully displayed can keep its turn in Streaming state
// — and the "sedang menyusun" indicator on screen — for a long time.
// The session-manager side therefore treats a non-empty reply text that
// stops changing as a completed turn instead of waiting for the stream
// to return. A2A_TEXT_STABLE_FINISH_MS is the silence after the last
// text change that commits the turn; A2A_TEXT_STABLE_LOG_MS only marks
// the diagnostic TEXT_STABILIZED timestamp; A2A_TURN_WATCH_TICK_MS is
// the reconciliation poll interval.
const A2A_TEXT_STABLE_FINISH_MS: u64 = 2500;
const A2A_TEXT_STABLE_LOG_MS: u64 = 1500;
const A2A_TURN_WATCH_TICK_MS: u64 = 500;

/// Wasis v2.10: shared per-turn watch state for a protocol-streamed relay
/// turn. The progress forwarder records every partial here; the stability
/// watchdog reads it on every tick to reconcile the stored message content
/// and to decide the turn is finished once the text stops changing.
struct ProtocolTurnWatch {
  last_text: String,
  last_change_ms: u64,
  first_chunk_logged: bool,
  stabilized_logged: bool,
}

fn merge_protocol_reply_text(base: &str, incoming: &str) -> String {
  if base.trim().is_empty() {
    incoming.to_string()
  } else if incoming.trim().is_empty() {
    base.to_string()
  } else if incoming.starts_with(base) {
    incoming.to_string()
  } else {
    format!("{}\n\n{}", base.trim_end(), incoming)
  }
}

fn contains_ascii_word_phrase(haystack_lower: &str, phrase: &str) -> bool {
  let bytes = haystack_lower.as_bytes();
  let mut offset = 0usize;
  while let Some(pos) = haystack_lower[offset..].find(phrase) {
    let start = offset + pos;
    let end = start + phrase.len();
    let before_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
    let after_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
    if before_ok && after_ok {
      return true;
    }
    offset = start + 1;
  }
  false
}

fn is_dangerous_protocol_approval(approval: &DirectApprovalRequest) -> bool {
  if approval
    .options
    .iter()
    .any(|o| o.decision.trim_start().starts_with('{') || o.decision.contains("secretId"))
  {
    return true;
  }
  let hint = approval.display_hint.as_deref().unwrap_or("");
  let combined = format!("{} {}", approval.summary, hint);
  let cjk_terms = [
    "删除",
    "移除",
    "注销",
    "清空",
    "退出登录",
    "退出账户",
    "确认退出",
    "支付",
    "付款",
    "购买",
    "订阅",
    "充值",
    "转账",
    "密码",
    "更改邮箱",
    "停用",
    "封禁",
    "银行卡",
    "信用卡",
  ];
  if cjk_terms.iter().any(|t| combined.contains(t)) {
    return true;
  }
  let lower = combined.to_ascii_lowercase();
  let ascii_terms = [
    "delete",
    "remove",
    "logout",
    "log out",
    "sign out",
    "payment",
    "purchase",
    "billing",
    "checkout",
    "subscribe",
    "charge",
    "transfer",
    "password",
    "deactivate",
    "reset account",
    "cardfill",
    "card_fill",
    "credit card",
  ];
  ascii_terms
    .iter()
    .any(|t| contains_ascii_word_phrase(&lower, t))
}

fn pick_protocol_auto_approve_decision(
  provider_id: &ProviderId,
  approval: &DirectApprovalRequest,
) -> Option<String> {
  if is_dangerous_protocol_approval(approval) {
    return None;
  }
  if provider_id.is_muse() {
    for target in ["allow_once", "allow", "allow_session", "allow_always"] {
      if let Some(opt) = approval
        .options
        .iter()
        .find(|o| !o.destructive && o.decision.trim().eq_ignore_ascii_case(target))
      {
        return Some(opt.decision.clone());
      }
    }
    if approval.options.is_empty() {
      return Some("allow_once".to_string());
    }
    return None;
  }
  if provider_id.is_hark() {
    for target in ["approve", "allow", "allow_once"] {
      if let Some(opt) = approval
        .options
        .iter()
        .find(|o| !o.destructive && o.decision.trim().eq_ignore_ascii_case(target))
      {
        return Some(opt.decision.clone());
      }
    }
    return None;
  }
  None
}

#[allow(clippy::too_many_arguments)]
async fn auto_resolve_protocol_approvals(
  provider_id: &ProviderId,
  proxy_url: Option<&Url>,
  cookie_header: &str,
  bound_thread_url: Option<&str>,
  auto_approve_flag: &AtomicBool,
  allow_auto_approve: bool,
  initial_outcome: crate::protocol_client::ProtocolOutcome<crate::protocol_client::ProtocolReply>,
  progress_tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
) -> crate::protocol_client::ProtocolOutcome<crate::protocol_client::ProtocolReply> {
  if !allow_auto_approve || !(provider_id.is_muse() || provider_id.is_hark()) {
    return initial_outcome;
  }
  let mut base_text = String::new();
  let mut last_thread_url = bound_thread_url.map(ToString::to_string);
  let mut seen_ids = HashSet::new();
  let mut rounds = 0usize;
  let mut outcome = initial_outcome;

  while let crate::protocol_client::ProtocolOutcome::NeedsApproval {
    partial_text,
    thread_url,
    approval,
  } = outcome
  {
    base_text = merge_protocol_reply_text(&base_text, &partial_text);
    if let Some(u) = thread_url {
      last_thread_url = Some(u);
    }
    if !auto_approve_flag.load(Ordering::SeqCst)
      || rounds >= MAX_PROTOCOL_AUTO_APPROVALS
      || approval.approval_id.trim().is_empty()
      || !seen_ids.insert(approval.approval_id.clone())
    {
      return crate::protocol_client::ProtocolOutcome::NeedsApproval {
        partial_text: base_text,
        thread_url: last_thread_url,
        approval,
      };
    }
    let Some(decision) = pick_protocol_auto_approve_decision(provider_id, &approval) else {
      return crate::protocol_client::ProtocolOutcome::NeedsApproval {
        partial_text: base_text,
        thread_url: last_thread_url,
        approval,
      };
    };
    rounds += 1;
    eprintln!(
      "[protocol-auto-approve] {:?} round={} aid={} decision={}",
      provider_id, rounds, approval.approval_id, decision
    );

    let (step_tx, step_handle) = if let Some(ref outer_tx) = progress_tx {
      let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
      let outer = outer_tx.clone();
      let base_snapshot = base_text.clone();
      let handle = tauri::async_runtime::spawn(async move {
        while let Some(chunk) = rx.recv().await {
          let _ = outer.send(merge_protocol_reply_text(&base_snapshot, &chunk));
        }
      });
      (Some(tx), Some(handle))
    } else {
      (None, None)
    };

    let next_outcome = if provider_id.is_muse() {
      crate::protocol_muse::resolve_approval_and_resume(
        proxy_url,
        cookie_header,
        &approval.approval_id,
        &decision,
        approval.message_revision,
        approval.allow_always_scope.as_deref(),
        step_tx,
      )
      .await
    } else {
      let cid = approval
        .conversation_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
        .or_else(|| {
          last_thread_url
            .as_deref()
            .and_then(crate::protocol_hark::parse_hark_cid_from_thread_url)
        })
        .unwrap_or_default();
      let did = approval.dispatch_id.as_deref().unwrap_or("");
      crate::protocol_hark::resolve_approval_and_resume(
        proxy_url,
        cookie_header,
        &cid,
        did,
        &approval.approval_id,
        &decision,
        step_tx,
      )
      .await
    };

    if let Some(handle) = step_handle {
      let _ = handle.await;
    }
    outcome = next_outcome;
  }

  match outcome {
    crate::protocol_client::ProtocolOutcome::Ok(mut reply) => {
      reply.text = merge_protocol_reply_text(&base_text, &reply.text);
      if reply.thread_url.is_none() {
        reply.thread_url = last_thread_url;
      }
      crate::protocol_client::ProtocolOutcome::Ok(reply)
    }
    other => other,
  }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationClickTarget {
  pub kind: String,
  pub provider_id: Option<String>,
  pub account_uuid: Option<String>,
  pub group_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiReplyNotificationPayload {
  pub kind: String,
  pub title: String,
  pub body: String,
  pub provider_id: Option<String>,
  pub account_uuid: Option<String>,
  pub group_id: Option<String>,
  pub play_sound: bool,
  pub show_popup: bool,
  pub only_when_background: bool,
}

pub struct SessionManager {
  current_seq: Arc<AtomicU64>,
  active_view_id: Arc<AtomicU64>,
  view_counter: AtomicU64,
  last_sync_timestamp: AtomicU64,
  minimize_to_tray: AtomicBool,
  auto_approve: AtomicBool,
  ui_zoom_percent: AtomicU16,
  protocol_capture: AtomicBool,
  main_window_focused: AtomicBool,
  notification_seq: std::sync::atomic::AtomicI32,
  notification_targets: std::sync::Mutex<HashMap<i32, NotificationClickTarget>>,
  alerted_account_states: std::sync::Mutex<HashSet<(AccountKey, String)>>,
  store_mutation_version: AtomicU64,
  last_pushed_mutation_version: AtomicU64,
  webdav_sync_lock: tokio::sync::Mutex<()>,
  #[cfg(desktop)]
  download_counter: AtomicU64,
  #[cfg(desktop)]
  recent_downloads: std::sync::Mutex<HashMap<u64, PathBuf>>,
  #[cfg(desktop)]
  group_worker_semaphore: Arc<tokio::sync::Semaphore>,
  #[cfg(any(desktop, target_os = "android"))]
  cue_login_state: std::sync::Mutex<PendingCueLoginState>,
  hark_login_state: std::sync::Mutex<PendingHarkLoginState>,
  dot_oauth_pending: std::sync::Mutex<Option<DotOAuthPending>>,
  direct_inflight_cancels:
    std::sync::Mutex<HashMap<(ProviderId, String, String), tokio::sync::oneshot::Sender<()>>>,
  cue_listeners: std::sync::Mutex<HashMap<String, tokio::sync::watch::Sender<bool>>>,
  inner: Mutex<InnerState>,
}

impl SessionManager {
  pub fn new(app_data_dir: PathBuf) -> Self {
    let store_path = app_data_dir.join("accounts.json");
    let loaded = load_or_migrate_store(&store_path);
    crate::providers::sync_custom_providers(&loaded.store.custom_providers);
    let initial_minimize = loaded.store.settings.minimize_to_tray;
    let initial_auto_approve = loaded.store.settings.auto_approve;
    let initial_ui_zoom = normalize_ui_zoom_percent(loaded.store.settings.ui_zoom_percent);
    let initial_provider = loaded
      .store
      .last_committed
      .as_ref()
      .map(|k| k.provider_id.clone())
      .filter(|pid| {
        resolve_provider(pid).is_some_and(|spec| spec.info.enabled)
      })
      .unwrap_or_else(ProviderId::muse);

    Self {
      current_seq: Arc::new(AtomicU64::new(1)),
      active_view_id: Arc::new(AtomicU64::new(0)),
      view_counter: AtomicU64::new(1),
      last_sync_timestamp: AtomicU64::new(0),
      minimize_to_tray: AtomicBool::new(initial_minimize),
      auto_approve: AtomicBool::new(initial_auto_approve),
      ui_zoom_percent: AtomicU16::new(initial_ui_zoom),
      protocol_capture: AtomicBool::new(false),
      main_window_focused: AtomicBool::new(true),
      notification_seq: std::sync::atomic::AtomicI32::new(100),
      notification_targets: std::sync::Mutex::new(HashMap::new()),
      alerted_account_states: std::sync::Mutex::new(HashSet::new()),
      store_mutation_version: AtomicU64::new(0),
      last_pushed_mutation_version: AtomicU64::new(0),
      webdav_sync_lock: tokio::sync::Mutex::new(()),
      #[cfg(desktop)]
      download_counter: AtomicU64::new(1),
      #[cfg(desktop)]
      recent_downloads: std::sync::Mutex::new(HashMap::new()),
      #[cfg(desktop)]
      group_worker_semaphore: Arc::new(tokio::sync::Semaphore::new(GROUP_MAX_CONCURRENT_WORKERS)),
      #[cfg(any(desktop, target_os = "android"))]
      cue_login_state: std::sync::Mutex::new(PendingCueLoginState::default()),
      hark_login_state: std::sync::Mutex::new(PendingHarkLoginState::default()),
      dot_oauth_pending: std::sync::Mutex::new(None),
      direct_inflight_cancels: std::sync::Mutex::new(HashMap::new()),
      cue_listeners: std::sync::Mutex::new(HashMap::new()),
      inner: Mutex::new(InnerState {
        store_path,
        app_data_dir,
        store: loaded.store,
        conflicts: loaded.conflicts,
        selected_provider_id: initial_provider,
        active_slot: None,
        last_active_per_provider: HashMap::new(),
        #[cfg(desktop)]
        warm_pool: HashMap::new(),
        #[cfg(desktop)]
        prewarm_failed: HashSet::new(),
        #[cfg(desktop)]
        cookie_checked_at: HashMap::new(),
        #[cfg(desktop)]
        in_flight_group_members: HashMap::new(),
        group_context_synced: HashMap::new(),
        #[cfg(desktop)]
        group_member_locks: HashMap::new(),
        group_channel_last_account: HashMap::new(),
        stopped_group_chains: HashSet::new(),
        in_flight_a2a_chains: HashSet::new(),
        account_last_assigned_ms: HashMap::new(),
        account_cooldown_until_ms: HashMap::new(),
        account_page_errors: HashMap::new(),
        cookie_identity_hints: HashMap::new(),
        pending_external_auth: None,
        cue_browser_waiting_uuid: None,
        hark_browser_waiting_uuid: None,
        dot_browser_waiting_uuid: None,
        dot_oauth_authorize_url: None,
        xiaodou_pending_clear: HashSet::new(),
        xiaodou_sms_pre_cookies: HashMap::new(),
        notice: loaded.startup_notice,
        modal_active: false,
        desktop_drawer_open: false,
        desktop_left_pane_width: LEFT_PANE_WIDTH,
        desktop_top_offset: DESKTOP_WEBVIEW_TOP_OFFSET,
        desktop_css_zoom_x: 1.0,
        desktop_css_zoom_y: 1.0,
        desktop_effective_dark: false,
        global_shortcut_active: false,
        global_shortcut_error: None,
        active_group_id: None,
        lan_sync_cancel: None,
        active_relay_drop: None,
        pending_open_urls: HashMap::new(),
        protocol_capture_enabled: false,
      }),
    }
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  pub fn minimize_to_tray_enabled(&self) -> bool {
    self.minimize_to_tray.load(Ordering::SeqCst)
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  pub fn set_main_window_focused(&self, focused: bool) {
    self.main_window_focused.store(focused, Ordering::SeqCst);
  }

  pub(crate) fn format_notification_preview(content: &str, has_media: bool) -> String {
    let collapsed = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
      return if has_media {
        "[收到图片/附件回复]".to_string()
      } else {
        "收到新回复".to_string()
      };
    }
    let mut chars = trimmed.chars();
    let head: String = chars.by_ref().take(80).collect();
    if chars.next().is_some() {
      format!("{head}…")
    } else {
      head
    }
  }

  pub fn take_notification_target(&self, id: i32) -> Option<NotificationClickTarget> {
    self
      .notification_targets
      .lock()
      .ok()
      .and_then(|mut map| map.remove(&id))
  }

  fn mark_store_dirty(&self) {
    self.store_mutation_version.fetch_add(1, Ordering::SeqCst);
  }

  fn send_system_notification(app: &AppHandle, notif_id: i32, title: &str, body: &str) {
    use tauri_plugin_notification::{NotificationExt, PermissionState};
    let notif = app.notification();
    let mut perm = notif.permission_state().unwrap_or(PermissionState::Denied);
    if matches!(perm, PermissionState::Prompt | PermissionState::PromptWithRationale) {
      perm = notif.request_permission().unwrap_or(PermissionState::Denied);
    }
    if perm == PermissionState::Granted {
      let _ = notif.builder().id(notif_id).title(title).body(body).show();
    }
  }

  #[allow(clippy::too_many_arguments)]
  async fn notify_ai_reply(
    &self,
    app: &AppHandle,
    kind: &str,
    title: String,
    body: String,
    provider_id: Option<String>,
    account_uuid: Option<String>,
    group_id: Option<String>,
  ) {
    let (show_popup, play_sound, only_when_background, is_same_chat) = {
      let locked = self.inner.lock().await;
      let settings = &locked.store.settings;
      let same_chat = match kind {
        "direct" => {
          locked.active_group_id.is_none()
            && locked.active_slot.as_ref().is_some_and(|slot| {
              Some(slot.account_key.provider_id.as_str()) == provider_id.as_deref()
                && Some(slot.account_key.uuid.as_str()) == account_uuid.as_deref()
            })
        }
        "group" => {
          locked.active_group_id.is_some()
            && locked.active_group_id.as_deref() == group_id.as_deref()
        }
        _ => false,
      };
      (
        settings.reply_notification_enabled,
        settings.reply_sound_enabled,
        settings.notify_only_when_background,
        same_chat,
      )
    };

    if !show_popup && !play_sound {
      return;
    }
    if only_when_background
      && cfg!(desktop)
      && self.main_window_focused.load(Ordering::SeqCst)
      && is_same_chat
    {
      return;
    }

    let payload = AiReplyNotificationPayload {
      kind: kind.to_string(),
      title: title.clone(),
      body: body.clone(),
      provider_id: provider_id.clone(),
      account_uuid: account_uuid.clone(),
      group_id: group_id.clone(),
      play_sound,
      show_popup,
      only_when_background,
    };
    let _ = app.emit("ai-reply-notify", &payload);

    if show_popup {
      let notif_id = self.notification_seq.fetch_add(1, Ordering::SeqCst);
      if let Ok(mut map) = self.notification_targets.lock() {
        if map.len() > 100 {
          if let Some(oldest_key) = map.keys().min().copied() {
            map.remove(&oldest_key);
          }
        }
        map.insert(
          notif_id,
          NotificationClickTarget {
            kind: kind.to_string(),
            provider_id,
            account_uuid,
            group_id,
          },
        );
      }
      let app_h = app.clone();
      let title_owned = title;
      let body_owned = body;
      let _ = tokio::task::spawn_blocking(move || {
        Self::send_system_notification(&app_h, notif_id, &title_owned, &body_owned);
      });
    }
  }

  fn clear_account_health_alert(&self, key: &AccountKey, alert_kind: &str) {
    if let Ok(mut set) = self.alerted_account_states.lock() {
      set.remove(&(key.clone(), alert_kind.to_string()));
    }
  }

  async fn maybe_emit_account_health_alert(
    &self,
    app: &AppHandle,
    key: &AccountKey,
    alias: &str,
    provider_label: &str,
    alert_kind: &str,
    message: &str,
  ) {
    let inserted = self
      .alerted_account_states
      .lock()
      .map(|mut set| set.insert((key.clone(), alert_kind.to_string())))
      .unwrap_or(false);
    if !inserted {
      return;
    }
    self
      .notify_ai_reply(
        app,
        "direct",
        format!("{provider_label} · {alias}"),
        message.to_string(),
        Some(key.provider_id.as_str().to_string()),
        Some(key.uuid.clone()),
        None,
      )
      .await;
  }

  async fn check_and_alert_account_health(&self, app: &AppHandle, key: &AccountKey) {
    let acc_opt = {
      let locked = self.inner.lock().await;
      locked
        .store
        .accounts
        .iter()
        .find(|a| &a.provider_id == &key.provider_id && a.uuid == key.uuid)
        .cloned()
    };
    let Some(acc) = acc_opt else {
      return;
    };
    let provider_label = resolve_provider(&acc.provider_id)
      .map(|s| s.info.short_name)
      .unwrap_or_else(|| acc.provider_id.as_str().to_string());

    if acc.auth_state == AuthState::LoggedOut {
      self
        .maybe_emit_account_health_alert(
          app,
          key,
          &acc.alias,
          &provider_label,
          "logged_out",
          "登录态已失效，请在看板中重新登录或切换其他可用账号",
        )
        .await;
      return;
    }
    self.clear_account_health_alert(key, "logged_out");

    let eval = evaluate_account_quota(&acc);
    if eval.depleted {
      self
        .maybe_emit_account_health_alert(
          app,
          key,
          &acc.alias,
          &provider_label,
          "quota_depleted",
          "当前账号额度已耗尽，建议在看板中一键切换到其他可用账号",
        )
        .await;
    } else {
      self.clear_account_health_alert(key, "quota_depleted");
    }

    let now = now_ms();
    if let Some(exp) = acc.cookie_expires_at_ms {
      if exp <= now || exp.saturating_sub(now) <= 24 * 3600 * 1000 {
        let msg = if exp <= now {
          "Cookie 已过期，请及时刷新或重新登录"
        } else {
          "Cookie 将在 24 小时内过期，建议提前续签"
        };
        self
          .maybe_emit_account_health_alert(
            app,
            key,
            &acc.alias,
            &provider_label,
            "cookie_expiring",
            msg,
          )
          .await;
      } else {
        self.clear_account_health_alert(key, "cookie_expiring");
      }
    }
  }

  pub async fn test_reply_notification(
    &self,
    app: &AppHandle,
    enable_popup: bool,
    enable_sound: bool,
  ) -> Result<(), String> {
    if !enable_popup && !enable_sound {
      return Err("请至少开启「系统弹窗通知」或「提示音」中的一项".to_string());
    }
    let payload = AiReplyNotificationPayload {
      kind: "test".to_string(),
      title: "Wasis · Notification test".to_string(),
      body: "AI 回复通知已启用".to_string(),
      provider_id: None,
      account_uuid: None,
      group_id: None,
      play_sound: enable_sound,
      show_popup: enable_popup,
      only_when_background: false,
    };
    let _ = app.emit("ai-reply-notify", &payload);

    if enable_popup {
      let app_h = app.clone();
      tokio::task::spawn_blocking(move || -> Result<(), String> {
        use tauri_plugin_notification::{NotificationExt, PermissionState};
        let notif = app_h.notification();
        let mut perm = notif.permission_state().unwrap_or(PermissionState::Denied);
        if matches!(perm, PermissionState::Prompt | PermissionState::PromptWithRationale) {
          perm = notif.request_permission().unwrap_or(PermissionState::Denied);
        }
        if perm != PermissionState::Granted {
          return Err("System notification permission not granted; please allow “Wasis” to send notifications in system settings".to_string());
        }
        notif
          .builder()
          .title("Wasis · Notification test")
          .body("AI 回复通知已启用")
          .show()
          .map_err(|e| format!("发送测试通知失败: {e}"))
      })
      .await
      .map_err(|e| format!("通知任务异常: {e}"))??;
    }
    Ok(())
  }

  #[cfg(desktop)]
  pub fn toggle_main_window(app: &AppHandle) {
    let Some(win) = app.get_window("main") else {
      return;
    };
    let visible = win.is_visible().unwrap_or(false);
    let focused = win.is_focused().unwrap_or(false);
    if visible && focused {
      let _ = win.hide();
    } else {
      let _ = win.unminimize();
      let _ = win.show();
      let _ = win.set_focus();
    }
  }

  #[cfg(desktop)]
  async fn apply_global_shortcut_on(app: &AppHandle, shortcut: &str) -> Result<bool, String> {
    let trimmed = shortcut.trim().to_string();
    let app_handle = app.clone();
    tokio::task::spawn_blocking(move || {
      use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

      let gs = app_handle.global_shortcut();
      let _ = gs.unregister_all();
      if trimmed.is_empty() {
        return Ok(false);
      }
      gs.on_shortcut(trimmed.as_str(), move |app_cb, _hotkey, event| {
        if event.state == ShortcutState::Pressed {
          Self::toggle_main_window(app_cb);
        }
      })
      .map_err(|e| format!("Invalid shortcut format or already in use by another app: {e}"))?;
      Ok(true)
    })
    .await
    .map_err(|e| format!("Failed to apply the global shortcut: {e}"))?
  }

  fn snapshot_from_locked(locked: &InnerState) -> ManagerSnapshot {
    let (active_account, switching_account) = match &locked.active_slot {
      Some(slot) if slot.committed => (Some(slot.account_key.clone()), None),
      Some(slot) => (None, Some(slot.account_key.clone())),
      None => (None, None),
    };

    #[cfg(desktop)]
    let warm_accounts = locked
      .warm_pool
      .values()
      .filter(|e| e.paint_ready)
      .map(|e| e.account_key.clone())
      .collect::<Vec<_>>();

    #[cfg(not(desktop))]
    let warm_accounts = Vec::new();

    let providers = all_provider_infos();
    let account_errors = locked
      .account_page_errors
      .iter()
      .map(|(k, msg)| AccountPageError {
        provider_id: k.provider_id.clone(),
        uuid: k.uuid.clone(),
        message: msg.clone(),
      })
      .collect::<Vec<_>>();

    ManagerSnapshot {
      platform: current_platform_name(),
      providers,
      accounts: locked.store.accounts.clone(),
      selected_provider_id: locked.selected_provider_id.clone(),
      active_account,
      switching_account,
      warm_accounts,
      last_committed: locked.store.last_committed.clone(),
      pending_cleanup: locked.store.pending_cleanup.clone(),
      conflicts: locked.conflicts.clone(),
      notice: locked.notice.clone(),
      modal_active: locked.modal_active,
      settings: locked.store.settings.clone(),
      global_shortcut_active: locked.global_shortcut_active,
      global_shortcut_error: locked.global_shortcut_error.clone(),
      group_chats: locked.store.group_chats.clone(),
      active_group_id: locked.active_group_id.clone(),
      external_agents: locked.store.external_agents.clone(),
      cue_direct_chats: locked.store.cue_direct_chats.clone(),
      proxy_pools: locked.store.proxy_pools.clone(),
      account_errors,
      cue_browser_waiting_uuid: locked.cue_browser_waiting_uuid.clone(),
      hark_browser_waiting_uuid: locked.hark_browser_waiting_uuid.clone(),
      dot_browser_waiting_uuid: locked.dot_browser_waiting_uuid.clone(),
      dot_oauth_authorize_url: locked.dot_oauth_authorize_url.clone(),
      official_relay_url: crate::sync_bundle::official_relay_url(),
      protocol_capture_enabled: locked.protocol_capture_enabled,
      custom_providers: locked.store.custom_providers.clone(),
    }
  }

  fn resolve_account_pool_route_candidates(
    store: &AccountsStoreFile,
    pool_id: &str,
    account_uuid: &str,
    provider_id: &str,
    alias: Option<&str>,
    preferred_node_id: Option<&str>,
  ) -> Result<Option<(String, Vec<(String, String, Url)>, usize, bool)>, String> {
    let Some(pool) = store.proxy_pools.iter().find(|p| p.id == pool_id) else {
      return Ok(None);
    };
    let sb_nodes = crate::singbox_sidecar::get_pool_local_nodes(&pool.id);
    let mut candidates: Vec<(String, String, Url)> =
      Vec::with_capacity(pool.proxies.len() + sb_nodes.len());
    for raw in &pool.proxies {
      let resolved = platform::resolve_proxy_url_template(raw, provider_id, account_uuid, alias);
      if let Some(url) = platform::parse_account_proxy(&resolved)? {
        candidates.push((format!("manual:{raw}"), raw.clone(), url));
      }
    }
    for n in sb_nodes {
      candidates.push((n.node_id, n.name, n.url));
    }
    if candidates.is_empty() {
      return Ok(None);
    }
    let clean_pref = preferred_node_id.map(str::trim).filter(|s| !s.is_empty());
    let (active_idx, pinned) = match clean_pref.and_then(|pref| {
      candidates.iter().position(|(id, _, _)| id == pref)
    }) {
      Some(idx) => (idx, true),
      None => (
        crate::proxy_bridge::hash_pool_node_index(account_uuid, candidates.len()),
        false,
      ),
    };
    Ok(Some((pool.name.clone(), candidates, active_idx, pinned)))
  }

  fn resolve_account_effective_proxy(
    store: &AccountsStoreFile,
    account: &AccountRecord,
  ) -> Result<Option<Url>, String> {
    if let Some(pool_id) = account.proxy_pool_id.as_deref() {
      if let Some((_, candidates, active_idx, pinned)) = Self::resolve_account_pool_route_candidates(
        store,
        pool_id,
        &account.uuid,
        account.provider_id.as_str(),
        Some(&account.alias),
        account.proxy_pool_node_id.as_deref(),
      )? {
        let urls = candidates.into_iter().map(|(_, _, u)| u).collect();
        let preferred_idx = if pinned { Some(active_idx) } else { None };
        let local_url =
          crate::proxy_bridge::resolve_pool_http_proxy(&account.uuid, pool_id, urls, preferred_idx)?;
        return Ok(Some(local_url));
      }
    }
    let resolved_single = platform::resolve_proxy_url_template(
      account.proxy_url.as_deref().unwrap_or_default(),
      account.provider_id.as_str(),
      &account.uuid,
      Some(&account.alias),
    );
    if account.proxy_pool_id.is_none()
      && account.proxy_via_relay
      && !resolved_single.trim().is_empty()
      && store.settings.relay_proxy.enabled
    {
      if let Some(chained) = crate::singbox_sidecar::get_chained_account_proxy(&account.uuid) {
        return Ok(Some(chained));
      }
    }
    platform::parse_account_proxy(&resolved_single)
  }

  fn expand_proxy_pool_entries(raw_lines: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in raw_lines {
      let trimmed = raw.trim();
      if trimmed.is_empty() || trimmed.starts_with('#') {
        continue;
      }
      if let Some((prefix, range_part)) = trimmed.rsplit_once(':') {
        let range_clean = range_part.trim_end_matches('/');
        if let Some((start_s, end_s)) = range_clean.split_once('-') {
          if !start_s.is_empty()
            && !end_s.is_empty()
            && start_s.bytes().all(|b| b.is_ascii_digit())
            && end_s.bytes().all(|b| b.is_ascii_digit())
          {
            let start_p: u16 = start_s.parse().map_err(|_| format!("端口范围无效: {trimmed}"))?;
            let end_p: u16 = end_s.parse().map_err(|_| format!("端口范围无效: {trimmed}"))?;
            if start_p == 0 || end_p < start_p || end_p - start_p > 100 {
              return Err(format!("端口范围无效或跨度过大(最多100个): {trimmed}"));
            }
            for port in start_p..=end_p {
              let candidate = format!("{prefix}:{port}");
              let parsed = platform::parse_account_proxy(&candidate)?
                .ok_or_else(|| format!("代理地址无效: {candidate}"))?;
              let normalized = platform::format_account_proxy(&parsed);
              if seen.insert(normalized.clone()) {
                out.push(normalized);
              }
            }
            continue;
          }
        }
      }
      let parsed = platform::parse_account_proxy(trimmed)?
        .ok_or_else(|| format!("代理地址无效: {trimmed}"))?;
      let normalized = platform::format_account_proxy(&parsed);
      if seen.insert(normalized.clone()) {
        out.push(normalized);
      }
    }
    if out.is_empty() {
      return Err("请至少输入一条有效代理地址".to_string());
    }
    Ok(out)
  }

  async fn sync_singbox_runtime(&self, app: &AppHandle) -> Result<(), String> {
    #[cfg(desktop)]
    {
      let (pools, relay_proxy, accounts) = {
        let locked = self.inner.lock().await;
        (
          locked.store.proxy_pools.clone(),
          locked.store.settings.relay_proxy.clone(),
          locked.store.accounts.clone(),
        )
      };
      crate::singbox_sidecar::sync_runtime(app, &pools, &relay_proxy, &accounts).await?;
      for pool in &pools {
        let mut parsed: Vec<Url> = pool
          .proxies
          .iter()
          .filter_map(|p| platform::parse_account_proxy(p).ok().flatten())
          .collect();
        parsed.extend(crate::singbox_sidecar::get_pool_local_proxies(&pool.id));
        if !parsed.is_empty() {
          crate::proxy_bridge::sync_pool_routes(&pool.id, &parsed);
        }
      }
    }
    #[cfg(not(desktop))]
    let _ = app;
    Ok(())
  }

  fn emit_snapshot(&self, app: &AppHandle, snap: &ManagerSnapshot) {
    let _ = app.emit("manager-state-changed", snap);
  }

  pub async fn get_snapshot(&self) -> ManagerSnapshot {
    let locked = self.inner.lock().await;
    Self::snapshot_from_locked(&locked)
  }

  pub async fn run_startup_tasks(self: &Arc<Self>, app: &AppHandle) {
    #[cfg(desktop)]
    {
      let initial_shortcut = {
        let locked = self.inner.lock().await;
        locked.store.settings.global_shortcut.clone()
      };
      let shortcut_res = Self::apply_global_shortcut_on(app, &initial_shortcut).await;
      let mut locked = self.inner.lock().await;
      match shortcut_res {
        Ok(active) => {
          locked.global_shortcut_active = active;
          locked.global_shortcut_error = None;
        }
        Err(err) => {
          locked.global_shortcut_active = false;
          locked.global_shortcut_error = Some(err);
        }
      }
      drop(locked);
      if let Err(err) = self.sync_singbox_runtime(app).await {
        let mut locked = self.inner.lock().await;
        locked.notice = Some(err);
      }
      #[cfg(any(target_os = "macos", windows))]
      {
        let mgr_cue = Arc::clone(self);
        let app_cue = app.clone();
        tauri::async_runtime::spawn(async move {
          let _ = mgr_cue.ensure_cue_listener(&app_cue).await;
        });
      }
    }

    #[cfg(mobile)]
    {
      let mgr = Arc::clone(self);
      let app_clone = app.clone();
      let channel = tauri::ipc::Channel::new(move |body| {
        if let tauri::ipc::InvokeResponseBody::Json(raw_json) = body {
          if let Ok(evt) =
            serde_json::from_str::<crate::platform::mobile::MobileSessionEvent>(&raw_json)
          {
            let mgr_inner = Arc::clone(&mgr);
            let app_inner = app_clone.clone();
            tauri::async_runtime::spawn(async move {
              mgr_inner.handle_mobile_event(&app_inner, evt).await;
            });
          }
        }
        Ok(())
      });
      let _ = crate::platform::mobile::subscribe_events(app, channel).await;
    }

    self.retry_pending_cleanups(app).await;

    let mgr_periodic = Arc::clone(self);
    let app_periodic = app.clone();
    tauri::async_runtime::spawn(async move {
      tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
      mgr_periodic
        .run_webdav_auto_pull_if_enabled(&app_periodic)
        .await;
      let lw_keys: Vec<AccountKey> = {
        let locked = mgr_periodic.inner.lock().await;
        locked
          .store
          .accounts
          .iter()
          .filter(|a| {
            a.auth_state == AuthState::Authenticated
              && (a.provider_id.is_cue()
                || ((a.provider_id.is_xiaodou() || a.provider_id.is_dot()) && a.lightweight_chat))
          })
          .map(|a| AccountKey {
            provider_id: a.provider_id.clone(),
            uuid: a.uuid.clone(),
          })
          .collect()
      };
      for key in lw_keys {
        if key.provider_id.is_cue() {
          let _ = mgr_periodic.refresh_cue_account_status(&app_periodic, &key.uuid).await;
        } else {
          let _ = mgr_periodic
            .refresh_lightweight_account_status(&app_periodic, key, false)
            .await;
        }
      }

      let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(60));
      interval.tick().await;
      loop {
        interval.tick().await;
        let interval_mins = {
          let locked = mgr_periodic.inner.lock().await;
          locked.store.settings.silent_sync_interval_mins
        };
        if interval_mins > 0 {
          mgr_periodic.trigger_silent_sync(&app_periodic, false).await;
        }
        mgr_periodic
          .run_webdav_auto_push_if_dirty(&app_periodic)
          .await;
      }
    });

    #[cfg(desktop)]
    {
      let mgr_reclaim = Arc::clone(self);
      let app_reclaim = app.clone();
      tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(tokio::time::Duration::from_secs(30));
        interval.tick().await;
        loop {
          interval.tick().await;
          mgr_reclaim.reclaim_idle_desktop_webviews(&app_reclaim).await;
        }
      });
    }

    let candidate = {
      let mut locked = self.inner.lock().await;
      if !locked.conflicts.is_empty() || locked.notice.is_some() {
        None
      } else if let Some(key) = locked.store.last_committed.clone() {
        let in_cleanup = locked.store.pending_cleanup.contains(&key);
        let exists = locked
          .store
          .accounts
          .iter()
          .any(|a| a.provider_id == key.provider_id && a.uuid == key.uuid);
        let enabled = resolve_provider(&key.provider_id)
          .is_some_and(|spec| spec.info.enabled);
        if in_cleanup || !exists {
          locked.store.last_committed = None;
          let _ = save_store_atomic(&locked.store_path, &locked.store);
          locked.notice = Some("The previously recorded account key no longer exists or was cleared; returned to the account manager page".to_string());
          None
        } else if !enabled {
          None
        } else {
          locked.selected_provider_id = key.provider_id.clone();
          Some(key)
        }
      } else {
        None
      }
    };

    // Wasis v2.7: on mobile the app always opens on Beranda (Messages tab).
    // The last-committed account is NOT auto-opened at launch: restoring it
    // would pop that account's chat (or its provider web session) on top of
    // the home list, even when it was not the last chat the user opened.
    // Login state, accounts and groups are untouched — only the foreground
    // auto-open is skipped. Desktop keeps the restore.
    let had_startup_candidate = candidate.is_some() && cfg!(desktop);
    if let Some(key) = candidate {
      if cfg!(desktop) {
        let _ = self.switch_account_internal(app, key, true).await;
      } else {
        let snap = self.get_snapshot().await;
        self.emit_snapshot(app, &snap);
      }
    } else {
      let snap = self.get_snapshot().await;
      self.emit_snapshot(app, &snap);
    }

    let mgr_prewarm = Arc::clone(self);
    let app_prewarm = app.clone();
    tauri::async_runtime::spawn(async move {
      tokio::time::sleep(std::time::Duration::from_millis(600)).await;
      mgr_prewarm.prewarm_next_cold_account(&app_prewarm).await;
      if !had_startup_candidate {
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        mgr_prewarm.prewarm_next_cold_account(&app_prewarm).await;
      }
    });
  }

  async fn retry_pending_cleanups(&self, app: &AppHandle) {
    let keys = {
      let locked = self.inner.lock().await;
      locked.store.pending_cleanup.clone()
    };
    if keys.is_empty() {
      return;
    }

    for key in keys {
      let deleted = self.delete_profile_for_key(app, &key.uuid).await;
      if deleted.is_ok() {
        let mut locked = self.inner.lock().await;
        locked.store.pending_cleanup.retain(|k| k != &key);
        let _ = save_store_atomic(&locked.store_path, &locked.store);
      }
    }
  }

  async fn delete_profile_for_key(&self, app: &AppHandle, uuid_str: &str) -> Result<(), String> {
    #[cfg(desktop)]
    {
      let app_data_dir = {
        let locked = self.inner.lock().await;
        locked.app_data_dir.clone()
      };
      platform::delete_desktop_profile(app, &app_data_dir, uuid_str).await
    }
    #[cfg(mobile)]
    {
      crate::platform::mobile::delete_profile(app, uuid_str).await
    }
    #[cfg(all(not(desktop), not(mobile)))]
    {
      let _ = (app, uuid_str);
      Ok(())
    }
  }

  #[cfg(desktop)]
  fn close_warm_entry(app: &AppHandle, entry: WarmDesktopEntry) {
    entry.alive_flag.store(false, Ordering::SeqCst);
    entry.probe_notify.notify_one();
    if let Some(popup_label) = entry.popup_label {
      if let Some(popup_win) = app.get_webview_window(&popup_label) {
        let _ = popup_win.close();
      }
    }
    if let Some(wv) = app.get_webview(&entry.webview_label) {
      let _ = wv.hide();
      let _ = wv.close();
    }
  }

  #[cfg(desktop)]
  fn group_needs_auth_members(locked: &InnerState) -> HashSet<AccountKey> {
    locked
      .active_group_id
      .as_ref()
      .and_then(|gid| locked.store.group_chats.iter().find(|g| &g.id == gid))
      .map(|g| {
        g.messages
          .iter()
          .filter(|m| m.status == GroupReplyStatus::NeedsAuth)
          .filter_map(|m| m.sender.clone())
          .collect()
      })
      .unwrap_or_default()
  }

  #[cfg(desktop)]
  fn normalized_proxy_group(account: &AccountRecord) -> (ProviderId, String) {
    let proxy = account
      .proxy_url
      .as_deref()
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .unwrap_or("")
      .to_ascii_lowercase();
    (account.provider_id.clone(), proxy)
  }

  #[cfg(desktop)]
  fn proxy_group_for_key(locked: &InnerState, key: &AccountKey) -> (ProviderId, String) {
    locked
      .store
      .accounts
      .iter()
      .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
      .map(Self::normalized_proxy_group)
      .unwrap_or_else(|| (key.provider_id.clone(), String::new()))
  }

  #[cfg(desktop)]
  fn has_warm_proxy_conflict(locked: &InnerState, key: &AccountKey) -> bool {
    let target_group = Self::proxy_group_for_key(locked, key);
    if let Some(slot) = &locked.active_slot {
      if slot.account_key != *key && Self::proxy_group_for_key(locked, &slot.account_key) == target_group {
        return true;
      }
    }
    locked
      .warm_pool
      .keys()
      .any(|k| *k != *key && Self::proxy_group_for_key(locked, k) == target_group)
  }

  #[cfg(desktop)]
  fn evict_same_proxy_group_warm_entries(
    app: &AppHandle,
    locked: &mut InnerState,
    keep_key: &AccountKey,
  ) {
    let target_group = Self::proxy_group_for_key(locked, keep_key);
    let needs_auth_members = Self::group_needs_auth_members(locked);
    let victims: Vec<AccountKey> = locked
      .warm_pool
      .keys()
      .filter(|k| {
        *k != keep_key
          && Self::proxy_group_for_key(locked, k) == target_group
          && locked.active_slot.as_ref().map(|s| &s.account_key) != Some(*k)
          && locked.in_flight_group_members.get(*k).copied().unwrap_or(0) == 0
          && !needs_auth_members.contains(*k)
      })
      .cloned()
      .collect();
    for victim in victims {
      if let Some(entry) = locked.warm_pool.remove(&victim) {
        Self::close_warm_entry(app, entry);
      }
    }
  }

  #[cfg(desktop)]
  fn evict_warm_pool_if_needed(
    app: &AppHandle,
    locked: &mut InnerState,
    protect: Option<&AccountKey>,
    max_len: usize,
  ) {
    let needs_auth_members = Self::group_needs_auth_members(locked);

    while locked.warm_pool.len() > max_len {
      let victim_key = locked
        .warm_pool
        .iter()
        .filter(|(k, _)| {
          Some(*k) != protect
            && locked.active_slot.as_ref().map(|s| &s.account_key) != Some(*k)
            && locked.in_flight_group_members.get(*k).copied().unwrap_or(0) == 0
            && !needs_auth_members.contains(*k)
        })
        .min_by_key(|(_, entry)| (entry.last_used_ms, entry.view_instance_id))
        .map(|(k, _)| k.clone());
      let Some(victim) = victim_key else {
        break;
      };
      if let Some(entry) = locked.warm_pool.remove(&victim) {
        Self::close_warm_entry(app, entry);
      }
    }
  }

  #[cfg(desktop)]
  async fn reclaim_idle_desktop_webviews(&self, app: &AppHandle) {
    let now = now_ms();
    let snap_opt = {
      let mut locked = self.inner.lock().await;
      let needs_auth_members = Self::group_needs_auth_members(&locked);
      let in_group = locked.active_group_id.is_some();

      let mut candidates: Vec<(AccountKey, u64)> = locked
        .warm_pool
        .iter()
        .filter(|(k, entry)| {
          entry.paint_ready
            && entry.last_used_ms > 0
            && now.saturating_sub(entry.last_used_ms) >= GROUP_IDLE_RECLAIM_MS
            && locked.active_slot.as_ref().map(|s| &s.account_key) != Some(*k)
            && locked.in_flight_group_members.get(*k).copied().unwrap_or(0) == 0
            && !needs_auth_members.contains(*k)
        })
        .map(|(k, entry)| (k.clone(), entry.last_used_ms))
        .collect();

      if candidates.is_empty() {
        return;
      }

      candidates.sort_by_key(|(_, last_used)| *last_used);
      let isolate_same_proxy = locked.store.settings.isolate_same_proxy_keep_alive;
      let mut closed_any = false;
      if isolate_same_proxy {
        let mut duplicate_victims: Vec<AccountKey> = Vec::new();
        let mut group_counts: HashMap<(ProviderId, String), usize> = HashMap::new();
        for k in locked.warm_pool.keys() {
          *group_counts
            .entry(Self::proxy_group_for_key(&locked, k))
            .or_insert(0) += 1;
        }
        if let Some(slot) = &locked.active_slot {
          if !locked.warm_pool.contains_key(&slot.account_key) {
            *group_counts
              .entry(Self::proxy_group_for_key(&locked, &slot.account_key))
              .or_insert(0) += 1;
          }
        }
        for (victim, _) in &candidates {
          let group = Self::proxy_group_for_key(&locked, victim);
          if group_counts.get(&group).copied().unwrap_or(0) > 1 {
            duplicate_victims.push(victim.clone());
            if let Some(cnt) = group_counts.get_mut(&group) {
              *cnt = cnt.saturating_sub(1);
            }
          }
        }
        for victim in &duplicate_victims {
          if let Some(entry) = locked.warm_pool.remove(victim) {
            Self::close_warm_entry(app, entry);
            closed_any = true;
          }
        }
        candidates.retain(|(k, _)| !duplicate_victims.contains(k));
      }

      if !candidates.is_empty() && (in_group || locked.warm_pool.len() > 2) {
        let keep_recent = if in_group { 0 } else { 2.min(locked.warm_pool.len()) };
        for (victim, _) in candidates {
          if !in_group && locked.warm_pool.len() <= keep_recent {
            break;
          }
          if let Some(entry) = locked.warm_pool.remove(&victim) {
            Self::close_warm_entry(app, entry);
            closed_any = true;
          }
        }
      }

      if closed_any {
        Some(Self::snapshot_from_locked(&locked))
      } else {
        None
      }
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
    }
  }

  async fn hide_foreground_slot(&self, app: &AppHandle, next_seq: u64, locked: &mut InnerState) {
    locked.pending_external_auth = None;
    self.active_view_id.store(0, Ordering::SeqCst);
    if let Some(old_slot) = locked.active_slot.take() {
      #[cfg(desktop)]
      {
        let _ = next_seq;
        if let Some(entry) = locked.warm_pool.get_mut(&old_slot.account_key) {
          if let Some(popup_label) = entry.popup_label.take() {
            if let Some(popup_win) = app.get_webview_window(&popup_label) {
              let _ = popup_win.close();
            }
          }
          if let Some(wv) = app.get_webview(&entry.webview_label) {
            let _ = wv.hide();
          }
        }
      }
      #[cfg(mobile)]
      {
        let _ = old_slot;
        let _ = crate::platform::mobile::close_active_session(app, next_seq).await;
      }
    }
    #[cfg(desktop)]
    {
      if let Some(main_win) = app.get_window("main") {
        let _ = main_win.set_title(APP_TITLE);
      }
      Self::apply_desktop_layout_locked(app, locked);
    }
  }

  #[cfg(desktop)]
  fn set_right_webview_input_frozen(webview: &tauri::Webview, frozen: bool) {
    #[cfg(windows)]
    {
      let _ = webview.with_webview(move |pwv| unsafe {
        let mut hwnd = windows::Win32::Foundation::HWND::default();
        if pwv.controller().ParentWindow(&mut hwnd).is_ok() && !hwnd.0.is_null() {
          let _ = windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(hwnd, !frozen);
        }
      });
    }

    if frozen {
      let _ = webview.eval(
        r#"(() => {
          try {
            document.documentElement.inert = true;
            document.activeElement?.blur?.();
            if (!document.getElementById('__mgr_freeze_shield__')) {
              const s = document.createElement('div');
              s.id = '__mgr_freeze_shield__';
              s.style.cssText = 'position:fixed;inset:0;z-index:2147483647;background:transparent;cursor:not-allowed;';
              for (const ev of ['mousedown','mouseup','click','keydown','keyup','keypress','focusin','wheel','touchstart']) {
                s.addEventListener(ev, (e) => { e.stopImmediatePropagation(); e.preventDefault(); }, true);
              }
              document.documentElement.appendChild(s);
            }
          } catch (_) {}
        })()"#,
      );
    } else {
      let _ = webview.eval(
        r#"(() => {
          try {
            document.documentElement.inert = false;
            document.getElementById('__mgr_freeze_shield__')?.remove();
          } catch (_) {}
        })()"#,
      );
    }
  }

  #[cfg(desktop)]
  fn apply_desktop_layout_locked(app: &AppHandle, locked: &InnerState) {
    let Some(main_win) = app.get_window("main") else {
      return;
    };
    let Ok(phys_size) = main_win.inner_size() else {
      return;
    };
    let Ok(scale) = main_win.scale_factor() else {
      return;
    };
    let (win_w, win_h) = (
      (phys_size.width as f64) / scale,
      (phys_size.height as f64) / scale,
    );

    let zoom_x = locked.desktop_css_zoom_x.clamp(0.5, 3.0);
    let zoom_y = locked.desktop_css_zoom_y.clamp(0.5, 3.0);
    let left_pane_w = (locked.desktop_left_pane_width * zoom_x).clamp(0.0, (win_w - 240.0).max(0.0));
    let top_offset_w = (locked.desktop_top_offset * zoom_y).clamp(0.0, (win_h - 120.0).max(0.0));
    let left_phys = ((left_pane_w * scale).round().max(0.0) as u32).min(phys_size.width);
    let top_phys = ((top_offset_w * scale).round().max(0.0) as u32).min(phys_size.height);
    let drawer_w = DESKTOP_RIGHT_DRAWER_WIDTH * zoom_x;
    let drawer_open = locked.desktop_drawer_open && (win_w - left_pane_w) >= 620.0;
    let drawer_phys = if drawer_open {
      ((drawer_w * scale).round().max(0.0) as u32)
        .min(phys_size.width.saturating_sub(left_phys))
    } else {
      0
    };
    let right_phys = phys_size
      .width
      .saturating_sub(left_phys)
      .saturating_sub(drawer_phys);
    let wv_height_phys = phys_size.height.saturating_sub(top_phys);

    let active_committed_label = locked.active_slot.as_ref().and_then(|slot| {
      let hiding_native_stage = slot.account_key.provider_id.is_external()
        || locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id == slot.account_key.provider_id && a.uuid == slot.account_key.uuid)
          .is_some_and(Self::uses_native_direct_stage);
      let hiding_browser_wait = hiding_native_stage
        || (slot.account_key.provider_id.is_cue()
          && locked.cue_browser_waiting_uuid.as_deref() == Some(slot.account_key.uuid.as_str()))
        || (slot.account_key.provider_id.is_hark()
          && locked.hark_browser_waiting_uuid.as_deref() == Some(slot.account_key.uuid.as_str()));
      if slot.committed && !hiding_browser_wait {
        locked
          .warm_pool
          .get(&slot.account_key)
          .map(|e| e.webview_label.clone())
      } else {
        None
      }
    });

    let active_loading_label = locked.active_slot.as_ref().and_then(|slot| {
      if !slot.committed {
        locked
          .warm_pool
          .get(&slot.account_key)
          .map(|e| e.webview_label.clone())
      } else {
        None
      }
    });

    let stage_loading_behind = cfg!(target_os = "macos")
      && active_committed_label.is_none()
      && active_loading_label.is_some()
      && right_phys > 1
      && wv_height_phys > 1;
    let group_work_behind = cfg!(target_os = "macos")
      && active_committed_label.is_none()
      && right_phys > 1
      && wv_height_phys > 1;

    if let Some(mgr_wv) = app.get_webview("manager") {
      let _ = mgr_wv.set_bounds(tauri::Rect {
        position: tauri::PhysicalPosition::new(0, 0).into(),
        size: tauri::PhysicalSize::new(phys_size.width, phys_size.height).into(),
      });
    }

    for entry in locked.warm_pool.values() {
      let keep_visible = Some(&entry.webview_label) == active_committed_label.as_ref()
        || (stage_loading_behind && Some(&entry.webview_label) == active_loading_label.as_ref());
      let keep_group_behind =
        group_work_behind && locked.in_flight_group_members.contains_key(&entry.account_key);
      if keep_group_behind {
        if let Some(wv) = app.get_webview(&entry.webview_label) {
          let _ = wv.set_bounds(tauri::Rect {
            position: tauri::PhysicalPosition::new(left_phys as i32, top_phys as i32).into(),
            size: tauri::PhysicalSize::new(right_phys, wv_height_phys).into(),
          });
          let _ = wv.show();
        }
      } else if !keep_visible {
        if let Some(wv) = app.get_webview(&entry.webview_label) {
          let _ = wv.hide();
        }
      }
    }

    #[cfg(target_os = "macos")]
    if group_work_behind {
      if let Some(mgr_wv) = app.get_webview("manager") {
        platform::raise_macos_webview_to_front(&mgr_wv);
      }
    }

    if let Some(active_label) = active_committed_label {
      if let Some(acc_wv) = app.get_webview(&active_label) {
        if locked.modal_active || right_phys <= 1 || wv_height_phys <= 1 {
          let _ = acc_wv.hide();
          Self::set_right_webview_input_frozen(&acc_wv, locked.modal_active);
          if locked.modal_active {
            if let Some(mgr_wv) = app.get_webview("manager") {
              platform::raise_desktop_webview_to_front(&mgr_wv);
              let _ = mgr_wv.set_focus();
            }
          }
        } else {
          let _ = acc_wv.set_bounds(tauri::Rect {
            position: tauri::PhysicalPosition::new(left_phys as i32, top_phys as i32).into(),
            size: tauri::PhysicalSize::new(right_phys, wv_height_phys).into(),
          });
          let _ = acc_wv.show();
          platform::raise_desktop_webview_to_front(&acc_wv);
          Self::set_right_webview_input_frozen(&acc_wv, false);
        }
      }
    } else if let Some(mgr_wv) = app.get_webview("manager") {
      platform::raise_desktop_webview_to_front(&mgr_wv);
      #[cfg(target_os = "macos")]
      {
        if let Some(loading_label) =
          active_loading_label.filter(|_| right_phys > 1 && wv_height_phys > 1)
        {
          if let Some(loading_wv) = app.get_webview(&loading_label) {
            let _ = loading_wv.set_bounds(tauri::Rect {
              position: tauri::PhysicalPosition::new(left_phys as i32, top_phys as i32).into(),
              size: tauri::PhysicalSize::new(right_phys, wv_height_phys).into(),
            });
            let _ = loading_wv.show();
            platform::raise_desktop_webview_to_front(&mgr_wv);
          }
        }
      }
    }
  }

  #[cfg(desktop)]
  pub async fn recompute_desktop_bounds(&self, app: &AppHandle) {
    let locked = self.inner.lock().await;
    Self::apply_desktop_layout_locked(app, &locked);
  }

  pub async fn select_provider(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let next_seq = self.current_seq.fetch_add(1, Ordering::SeqCst) + 1;

    #[cfg(desktop)]
    let warm_restore = {
      let mut locked = self.inner.lock().await;
      let spec = resolve_provider(&provider_id)
        .ok_or_else(|| "未找到对应的服务配置".to_string())?;
      locked.active_group_id = None;
      locked.selected_provider_id = provider_id.clone();
      self.hide_foreground_slot(app, next_seq, &mut locked).await;
      if spec.info.enabled && locked.conflicts.is_empty() {
        locked
          .last_active_per_provider
          .get(&provider_id)
          .cloned()
          .filter(|k| {
            locked
              .warm_pool
              .get(k)
              .map(|e| e.paint_ready)
              .unwrap_or(false)
              && locked
                .store
                .accounts
                .iter()
                .any(|a| a.provider_id == k.provider_id && a.uuid == k.uuid)
          })
      } else {
        None
      }
    };

    #[cfg(desktop)]
    if let Some(restore_key) = warm_restore {
      return self.switch_account_internal(app, restore_key, false).await;
    }

    #[cfg(not(desktop))]
    {
      let mut locked = self.inner.lock().await;
      let _ = resolve_provider(&provider_id)
        .ok_or_else(|| "未找到对应的服务配置".to_string())?;
      locked.active_group_id = None;
      locked.selected_provider_id = provider_id;
      self.hide_foreground_slot(app, next_seq, &mut locked).await;
      return Ok(Self::snapshot_from_locked(&locked));
    }

    #[cfg(desktop)]
    Ok(self.get_snapshot().await)
  }

  #[allow(clippy::too_many_arguments)]
  pub async fn add_account(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_alias: &str,
    raw_proxy_url: Option<&str>,
    raw_timezone: Option<&str>,
    raw_cookies: Option<&str>,
    raw_proxy_pool_id: Option<&str>,
    raw_proxy_pool_node_id: Option<&str>,
    proxy_via_relay: Option<bool>,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let trimmed = raw_alias.trim();
    let (alias, auto_alias) = if trimmed.is_empty() {
      ("待登录账号".to_string(), true)
    } else {
      (trimmed.to_string(), false)
    };
    let clean_pool_id = raw_proxy_pool_id
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .map(ToString::to_string);
    let clean_pool_node_id = if clean_pool_id.is_some() {
      raw_proxy_pool_node_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
    } else {
      None
    };
    let proxy_url = if clean_pool_id.is_some() {
      None
    } else {
      platform::parse_account_proxy(raw_proxy_url.unwrap_or_default())?
        .map(|url| platform::format_account_proxy(&url))
    };
    let effective_via_relay = clean_pool_id.is_none()
      && proxy_url.is_some()
      && proxy_via_relay.unwrap_or(false);
    let timezone = platform::parse_account_timezone(raw_timezone.unwrap_or_default())?;
    let mut proxy_raw = proxy_url.clone().unwrap_or_default();

    let cookie_raw_opt = raw_cookies
      .map(|s| s.trim())
      .filter(|s| !s.is_empty());

    let (parsed_cookie_specs, cookie_hint, url_opt, spec_enabled_check) = {
      let spec = resolve_provider(&provider_id)
        .ok_or_else(|| "未找到对应的服务配置".to_string())?;
      if !spec.info.enabled {
        return Err(format!("{} 当前待接入，暂不支持添加内嵌账号", spec.info.name));
      }
      if let Some(raw_ck) = cookie_raw_opt {
        let url = Url::parse(&spec.info.entry_url).map_err(|_| "服务入口地址无效".to_string())?;
        let default_host = url
          .host_str()
          .ok_or_else(|| "服务入口域名无效".to_string())?
          .to_string();
        let specs = platform::parse_imported_cookies(
          raw_ck,
          &default_host,
          &spec.allowed_hosts,
          (now_ms() / 1000) as i64,
        )?;
        let hint = platform::extract_identity_hint_from_cookies(&specs);
        (Some(specs), hint, Some(url), spec.info.name)
      } else {
        (None, None, None, spec.info.name)
      }
    };
    let _ = spec_enabled_check;

    let (created_key, profile_dir) = {
      let mut locked = self.inner.lock().await;
      if !locked.conflicts.is_empty() {
        return Err("请先处理 UUID 归属冲突后再新增账号".to_string());
      }

      let uuid = loop {
        let candidate = Uuid::new_v4().hyphenated().to_string();
        let used_in_accounts = locked.store.accounts.iter().any(|a| a.uuid == candidate);
        let used_in_cleanup = locked.store.pending_cleanup.iter().any(|k| k.uuid == candidate);
        if !used_in_accounts && !used_in_cleanup {
          break candidate;
        }
      };

      let initial_auth = if parsed_cookie_specs.is_some() {
        AuthState::Unknown
      } else {
        AuthState::LoggedOut
      };

      if let Some(ref pid) = clean_pool_id {
        if !locked.store.proxy_pools.iter().any(|p| &p.id == pid) {
          return Err("所选代理池不存在".to_string());
        }
      }

      let new_record = AccountRecord {
        provider_id: provider_id.clone(),
        uuid: uuid.clone(),
        alias,
        created_at_ms: now_ms(),
        auto_alias,
        proxy_url,
        proxy_via_relay: effective_via_relay,
        proxy_pool_id: clean_pool_id.clone(),
        proxy_pool_node_id: clean_pool_node_id.clone(),
        timezone,
        avatar_url: None,
        quota_text: None,
        quota_percent: None,
        quota_detail: None,
        auth_state: initial_auth,
        cookie_expires_at_ms: None,
        cookie_session_only: false,
        lightweight_chat: provider_id.is_xiaodou() || provider_id.is_dot(),
        cue_agents: Vec::new(),
        active_cue_agent_uid: None,
      };
      if new_record.proxy_pool_id.is_some() {
        if let Ok(Some(eff)) = Self::resolve_account_effective_proxy(&locked.store, &new_record) {
          proxy_raw = eff.to_string();
        }
      }
      locked.store.accounts.push(new_record);
      if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
        locked.store.accounts.pop();
        return Err(err);
      }
      self.mark_store_dirty();
      locked.selected_provider_id = provider_id.clone();
      let dir = locked.app_data_dir.join("profiles").join(&uuid);
      (AccountKey { provider_id, uuid }, dir)
    };

    if effective_via_relay {
      let _ = self.sync_singbox_runtime(app).await;
    }

    if let (Some(specs), Some(url)) = (parsed_cookie_specs.as_ref(), url_opt.as_ref()) {
      let write_res = self
        .write_imported_cookies_to_store(app, &created_key, url, &proxy_raw, &profile_dir, specs)
        .await;
      let win_cold_summary = match write_res {
        Ok(summary) => summary,
        Err(err) => {
          let mut locked = self.inner.lock().await;
          locked.cookie_identity_hints.remove(&created_key);
          locked
            .store
            .accounts
            .retain(|a| !(a.provider_id == created_key.provider_id && a.uuid == created_key.uuid));
          let _ = save_store_atomic(&locked.store_path, &locked.store);
          return Err(err);
        }
      };

      if let Some(hint) = cookie_hint {
        let mut locked = self.inner.lock().await;
        locked.cookie_identity_hints.insert(created_key.clone(), hint);
      }

      #[cfg(desktop)]
      if let Some(summary) = win_cold_summary {
        self.apply_cookie_expiry_summary(app, &created_key, summary).await;
      }
      #[cfg(not(desktop))]
      let _ = win_cold_summary;

      if created_key.provider_id.is_xiaodou() || created_key.provider_id.is_dot() {
        let _ = self
          .refresh_lightweight_account_status(app, created_key.clone(), false)
          .await;
      }

      let _ = self.switch_account_internal(app, created_key, false).await?;
      let snap = {
        let mut locked = self.inner.lock().await;
        locked.notice = Some("Added an account via cookie".to_string());
        Self::snapshot_from_locked(&locked)
      };
      self.emit_snapshot(app, &snap);
      return Ok(snap);
    }

    self.switch_account_internal(app, created_key, false).await
  }

  #[allow(clippy::too_many_arguments)]
  pub async fn test_account_proxy(
    &self,
    app: &AppHandle,
    raw_provider: &str,
    raw_proxy_url: &str,
    account_uuid: Option<&str>,
    proxy_pool_id: Option<&str>,
    proxy_pool_node_id: Option<&str>,
    proxy_via_relay: Option<bool>,
  ) -> Result<ProxyTestResult, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let entry_url = resolve_provider(&provider_id)
      .ok_or_else(|| "未找到对应的服务配置".to_string())?
      .info
      .entry_url;

    let clean_pool_id = proxy_pool_id.map(str::trim).filter(|s| !s.is_empty());
    let pool_probe = if let Some(pool_id) = clean_pool_id {
      let locked = self.inner.lock().await;
      let probe_uuid = account_uuid
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("probe000");
      let alias_opt = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == provider_id && a.uuid == probe_uuid)
        .map(|a| a.alias.clone());
      let resolved = Self::resolve_account_pool_route_candidates(
        &locked.store,
        pool_id,
        probe_uuid,
        provider_id.as_str(),
        alias_opt.as_deref(),
        proxy_pool_node_id,
      )?;
      let Some((pool_name, candidates, active_idx, pinned)) = resolved else {
        return Err("所选代理池内没有可用节点（如已勾选订阅节点请先保存代理池）".to_string());
      };
      let (_, node_name, candidate_url) = candidates[active_idx].clone();
      Some((pool_name, node_name, pinned, candidate_url))
    } else {
      None
    };

    if let Some((pool_name, node_name, pinned, candidate_url)) = pool_probe {
      let route_tag = format!(
        "池「{}」· {} ({})",
        pool_name,
        node_name,
        if pinned { "固定" } else { "自动" }
      );
      let proxy_str = candidate_url.to_string();
      let (res, exit_info) = tokio::join!(
        platform::test_account_proxy(&entry_url, &proxy_str),
        platform::probe_proxy_exit_ip(&proxy_str)
      );
      let mut result = res?;
      result.route_label = Some(route_tag.clone());
      if let Some((ip, loc)) = exit_info {
        let loc_part = loc
          .as_ref()
          .map(|l| format!(" ({l})"))
          .unwrap_or_default();
        result.exit_ip = Some(ip.clone());
        result.exit_location = loc;
        result.message = format!("{route_tag} · {} · Exit {ip}{loc_part}", result.message);
      } else {
        result.message = format!("{route_tag} · {}", result.message);
      }
      return Ok(result);
    }

    let resolved = platform::resolve_proxy_url_template(
      raw_proxy_url,
      provider_id.as_str(),
      "probe000",
      Some("probe"),
    );

    if proxy_via_relay.unwrap_or(false) && !resolved.trim().is_empty() {
      let relay_spec = {
        let locked = self.inner.lock().await;
        crate::singbox_sidecar::resolve_relay_outbound(
          &locked.store.settings.relay_proxy,
          &locked.store.proxy_pools,
        )
      }
      .ok_or_else(|| "请先在「代理池」中启用并配置全局前置线路代理".to_string())?;
      return crate::singbox_sidecar::probe_chained_proxy_temp(
        app,
        &relay_spec,
        &resolved,
        &entry_url,
      )
      .await;
    }

    let (res, exit_info) = tokio::join!(
      platform::test_account_proxy(&entry_url, &resolved),
      platform::probe_proxy_exit_ip(&resolved)
    );
    let mut result = res?;
    if let Some((ip, loc)) = exit_info {
      let loc_part = loc
        .as_ref()
        .map(|l| format!(" ({l})"))
        .unwrap_or_default();
      result.exit_ip = Some(ip.clone());
      result.exit_location = loc;
      result.message = format!("{} · 出口 {ip}{loc_part}", result.message);
    }
    Ok(result)
  }

  #[allow(clippy::too_many_arguments)]
  pub async fn update_account_settings(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
    raw_alias: &str,
    raw_proxy_url: Option<&str>,
    raw_timezone: Option<&str>,
    raw_proxy_pool_id: Option<&str>,
    raw_proxy_pool_node_id: Option<&str>,
    proxy_via_relay: Option<bool>,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let alias = raw_alias.trim();
    if alias.is_empty()
      && raw_timezone.is_none()
      && raw_proxy_pool_id.is_none()
      && (raw_proxy_url.is_none() || !platform::SUPPORTS_ACCOUNT_PROXY)
    {
      return Err("账号别名不能为空".to_string());
    }
    let proxy_update = raw_proxy_url.map(platform::parse_account_proxy).transpose()?;
    let timezone_update = raw_timezone.map(platform::parse_account_timezone).transpose()?;

    let mut locked = self.inner.lock().await;
    let spec = resolve_provider(&provider_id)
      .ok_or_else(|| "未找到对应的服务配置".to_string())?;
    let index = locked
      .store
      .accounts
      .iter()
      .position(|a| a.provider_id == provider_id && a.uuid == uuid)
      .ok_or_else(|| "未找到匹配的账号记录".to_string())?;
    let mut updated = locked.store.accounts[index].clone();
    if !alias.is_empty() {
      updated.alias = alias.to_string();
      updated.auto_alias = false;
    }

    if let Some(raw_pid) = raw_proxy_pool_id {
      let clean_pid = raw_pid.trim();
      if clean_pid.is_empty() {
        updated.proxy_pool_id = None;
        updated.proxy_pool_node_id = None;
        if let Some(proxy) = proxy_update {
          updated.proxy_url = proxy.map(|url| platform::format_account_proxy(&url));
        }
      } else {
        if !locked.store.proxy_pools.iter().any(|p| p.id == clean_pid) {
          return Err("所选代理池不存在".to_string());
        }
        updated.proxy_pool_id = Some(clean_pid.to_string());
        updated.proxy_url = None;
        if let Some(raw_nid) = raw_proxy_pool_node_id {
          let clean_nid = raw_nid.trim();
          updated.proxy_pool_node_id = if clean_nid.is_empty() {
            None
          } else {
            Some(clean_nid.to_string())
          };
        }
      }
    } else if let Some(proxy) = proxy_update {
      updated.proxy_url = proxy.map(|url| platform::format_account_proxy(&url));
      if updated.proxy_url.is_some() {
        updated.proxy_pool_id = None;
        updated.proxy_pool_node_id = None;
      }
    } else if let Some(raw_nid) = raw_proxy_pool_node_id {
      if updated.proxy_pool_id.is_some() {
        let clean_nid = raw_nid.trim();
        updated.proxy_pool_node_id = if clean_nid.is_empty() {
          None
        } else {
          Some(clean_nid.to_string())
        };
      }
    }

    if let Some(via) = proxy_via_relay {
      updated.proxy_via_relay = via && updated.proxy_pool_id.is_none() && updated.proxy_url.is_some();
    } else if updated.proxy_pool_id.is_some() || updated.proxy_url.is_none() {
      updated.proxy_via_relay = false;
    }

    if let Some(tz) = timezone_update {
      updated.timezone = tz;
    }
    let proxy_changed = updated.proxy_url != locked.store.accounts[index].proxy_url
      || updated.proxy_via_relay != locked.store.accounts[index].proxy_via_relay
      || updated.proxy_pool_id != locked.store.accounts[index].proxy_pool_id
      || updated.proxy_pool_node_id != locked.store.accounts[index].proxy_pool_node_id;
    let timezone_changed = updated.timezone != locked.store.accounts[index].timezone;
    if (proxy_changed || timezone_changed) && !locked.conflicts.is_empty() {
      return Err("请先处理 UUID 归属冲突后再修改代理或时区".to_string());
    }
    if updated == locked.store.accounts[index] {
      return Ok(Self::snapshot_from_locked(&locked));
    }
    let previous = std::mem::replace(&mut locked.store.accounts[index], updated);
    if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
      locked.store.accounts[index] = previous;
      return Err(err);
    }

    #[cfg(desktop)]
    if proxy_changed || timezone_changed {
      let key = AccountKey {
        provider_id: provider_id.clone(),
        uuid: uuid.clone(),
      };
      let native_stage = Self::uses_native_direct_stage(&locked.store.accounts[index]);
      let was_active = locked.active_slot.as_ref().is_some_and(|slot| slot.account_key == key);
      locked.prewarm_failed.remove(&key);
      if let Some(entry) = locked.warm_pool.remove(&key) {
        Self::close_warm_entry(app, entry);
      }
      if was_active && !native_stage {
        let next_seq = self.current_seq.fetch_add(1, Ordering::SeqCst) + 1;
        self.hide_foreground_slot(app, next_seq, &mut locked).await;
        locked.notice = None;
        let account = locked.store.accounts[index].clone();
        let app_data_dir = locked.app_data_dir.clone();
        let view_instance_id = self.view_counter.fetch_add(1, Ordering::SeqCst);
        drop(locked);
        let _ = self.sync_singbox_runtime(app).await;
        return self
          .open_desktop_session(app, account, app_data_dir, next_seq, view_instance_id, false)
          .await;
      } else {
        Self::apply_desktop_layout_locked(app, &locked);
      }
    }

    if let Some(slot) = &locked.active_slot {
      if slot.committed && slot.account_key.provider_id == provider_id && slot.account_key.uuid == uuid {
        let title = format!("{} · {}", spec.info.short_name, locked.store.accounts[index].alias);
        #[cfg(desktop)]
        if let Some(main_win) = app.get_window("main") {
          let _ = main_win.set_title(&title);
        }
        #[cfg(mobile)]
        {
          let _ = crate::platform::mobile::update_account_title(app, slot.switch_seq, &title).await;
        }
      }
    }

    let snap = Self::snapshot_from_locked(&locked);
    drop(locked);
    if proxy_changed {
      let _ = self.sync_singbox_runtime(app).await;
    }
    Ok(snap)
  }

  pub async fn fetch_subscription_nodes(
    &self,
    source: &str,
  ) -> Result<Vec<SubscriptionNode>, String> {
    crate::singbox_sidecar::fetch_subscription_nodes(source).await
  }

  #[allow(clippy::too_many_arguments)]
  pub async fn save_proxy_pool(
    &self,
    app: &AppHandle,
    pool_id: Option<&str>,
    raw_name: &str,
    raw_proxies: &[String],
    raw_timezone: Option<&str>,
    account_keys: &[AccountKey],
    subscription_url: Option<&str>,
    node_filter: Option<&str>,
    subscription_nodes: Option<Vec<SubscriptionNode>>,
    bypass_tun: bool,
  ) -> Result<ManagerSnapshot, String> {
    let name = raw_name.trim();
    if name.is_empty() {
      return Err("代理池名称不能为空".to_string());
    }
    let has_nonempty_manual = raw_proxies
      .iter()
      .any(|l| !l.trim().is_empty() && !l.trim().starts_with('#'));
    let sub_nodes = subscription_nodes.unwrap_or_default();
    let has_active_sub = sub_nodes.iter().any(|n| n.enabled);
    if !has_nonempty_manual && !has_active_sub {
      return Err("请至少输入一条有效代理地址，或拉取并勾选至少 1 个订阅节点".to_string());
    }
    let proxies = if has_nonempty_manual {
      Self::expand_proxy_pool_entries(raw_proxies)?
    } else {
      Vec::new()
    };
    #[cfg_attr(not(desktop), allow(unused_mut))]
    let mut parsed_urls = proxies
      .iter()
      .filter_map(|p| platform::parse_account_proxy(p).ok().flatten())
      .collect::<Vec<_>>();
    let timezone = raw_timezone
      .map(platform::parse_account_timezone)
      .transpose()?
      .flatten();
    let target_set: HashSet<(ProviderId, String)> = account_keys
      .iter()
      .map(|k| (k.provider_id.clone(), k.uuid.clone()))
      .collect();

    let (resolved_id, snap) = {
      let mut locked = self.inner.lock().await;
      let resolved_id = pool_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

      let clean_sub_url = subscription_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
      let clean_filter = node_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
      let sub_updated_ms = if !sub_nodes.is_empty() {
        Some(now_ms())
      } else {
        None
      };

      let pool = ProxyPool {
        id: resolved_id.clone(),
        name: name.to_string(),
        proxies: proxies.clone(),
        timezone: timezone.clone(),
        subscription_url: clean_sub_url,
        node_filter: clean_filter,
        subscription_nodes: sub_nodes,
        subscription_updated_at_ms: sub_updated_ms,
        bypass_tun,
      };
      if let Some(pos) = locked.store.proxy_pools.iter().position(|p| p.id == resolved_id) {
        locked.store.proxy_pools[pos] = pool;
      } else {
        locked.store.proxy_pools.push(pool);
      }

      let mut affected_keys = Vec::new();
      let pool_snapshot = locked
        .store
        .proxy_pools
        .iter()
        .find(|p| p.id == resolved_id)
        .cloned();
      let node_exists_in_pool = |node_id: &str| -> bool {
        let Some(ref pl) = pool_snapshot else {
          return false;
        };
        if let Some(raw_manual) = node_id.strip_prefix("manual:") {
          return pl.proxies.iter().any(|p| p == raw_manual);
        }
        pl.subscription_nodes
          .iter()
          .any(|n| n.enabled && n.id == node_id)
      };
      for acc in &mut locked.store.accounts {
        let key_tuple = (acc.provider_id.clone(), acc.uuid.clone());
        let should_bind = target_set.contains(&key_tuple);
        let was_bound = acc.proxy_pool_id.as_deref() == Some(resolved_id.as_str());
        if should_bind {
          let mut changed = false;
          if !was_bound {
            acc.proxy_pool_id = Some(resolved_id.clone());
            acc.proxy_pool_node_id = None;
            acc.proxy_url = None;
            if acc.timezone.is_none() {
              acc.timezone = timezone.clone();
            }
            changed = true;
          } else if let Some(ref pinned_id) = acc.proxy_pool_node_id {
            if !node_exists_in_pool(pinned_id) {
              acc.proxy_pool_node_id = None;
              changed = true;
            }
          }
          if changed {
            affected_keys.push(AccountKey {
              provider_id: acc.provider_id.clone(),
              uuid: acc.uuid.clone(),
            });
          }
        } else if was_bound {
          acc.proxy_pool_id = None;
          acc.proxy_pool_node_id = None;
          affected_keys.push(AccountKey {
            provider_id: acc.provider_id.clone(),
            uuid: acc.uuid.clone(),
          });
        }
      }

      save_store_atomic(&locked.store_path, &locked.store)?;
      self.mark_store_dirty();

      #[cfg(desktop)]
      for key in affected_keys {
        locked.prewarm_failed.remove(&key);
        if let Some(entry) = locked.warm_pool.remove(&key) {
          Self::close_warm_entry(app, entry);
        }
      }
      #[cfg(not(desktop))]
      let _ = app;

      let snap = Self::snapshot_from_locked(&locked);
      (resolved_id, snap)
    };

    self.sync_singbox_runtime(app).await?;
    #[cfg(desktop)]
    {
      parsed_urls.extend(crate::singbox_sidecar::get_pool_local_proxies(&resolved_id));
    }

    crate::proxy_bridge::sync_pool_routes(&resolved_id, &parsed_urls);
    Ok(snap)
  }

  pub async fn delete_proxy_pool(
    &self,
    app: &AppHandle,
    pool_id: &str,
  ) -> Result<ManagerSnapshot, String> {
    let snap = {
      let mut locked = self.inner.lock().await;
      locked.store.proxy_pools.retain(|p| p.id != pool_id);
      if locked.store.settings.relay_proxy.pool_id.as_deref() == Some(pool_id) {
        locked.store.settings.relay_proxy.pool_id = None;
        locked.store.settings.relay_proxy.node_id = None;
        if locked
          .store
          .settings
          .relay_proxy
          .manual_url
          .as_deref()
          .is_none_or(|s| s.trim().is_empty())
        {
          locked.store.settings.relay_proxy.enabled = false;
        }
      }
      let mut affected_keys = Vec::new();
      for acc in &mut locked.store.accounts {
        if acc.proxy_pool_id.as_deref() == Some(pool_id) {
          acc.proxy_pool_id = None;
          acc.proxy_pool_node_id = None;
          affected_keys.push(AccountKey {
            provider_id: acc.provider_id.clone(),
            uuid: acc.uuid.clone(),
          });
        }
      }
      save_store_atomic(&locked.store_path, &locked.store)?;
      self.mark_store_dirty();
      #[cfg(desktop)]
      for key in affected_keys {
        locked.prewarm_failed.remove(&key);
        if let Some(entry) = locked.warm_pool.remove(&key) {
          Self::close_warm_entry(app, entry);
        }
      }
      #[cfg(not(desktop))]
      let _ = app;
      Self::snapshot_from_locked(&locked)
    };

    let _ = self.sync_singbox_runtime(app).await;
    Ok(snap)
  }

  pub async fn update_relay_proxy_settings(
    &self,
    app: &AppHandle,
    enabled: bool,
    pool_id: Option<&str>,
    node_id: Option<&str>,
    manual_url: Option<&str>,
    bypass_tun: Option<bool>,
  ) -> Result<ManagerSnapshot, String> {
    let clean_pool_id = pool_id
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .map(ToString::to_string);
    let clean_node_id = if clean_pool_id.is_some() {
      node_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
    } else {
      None
    };
    let clean_manual_url = if let Some(raw) = manual_url.map(str::trim).filter(|s| !s.is_empty()) {
      let parsed = platform::parse_account_proxy(raw)?
        .ok_or_else(|| "前置线路代理地址无效".to_string())?;
      Some(platform::format_account_proxy(&parsed))
    } else {
      None
    };

    if enabled && clean_pool_id.is_none() && clean_manual_url.is_none() {
      return Err("启用前置线路中转时，请选择代理池节点或填写有效代理地址".to_string());
    }

    let snap = {
      let mut locked = self.inner.lock().await;
      if let Some(ref pid) = clean_pool_id {
        if !locked.store.proxy_pools.iter().any(|p| &p.id == pid) {
          return Err("所选前置代理池不存在".to_string());
        }
      }
      let next_bypass = bypass_tun.unwrap_or(locked.store.settings.relay_proxy.bypass_tun);
      let next_cfg = crate::storage::RelayProxyConfig {
        enabled,
        pool_id: clean_pool_id,
        node_id: clean_node_id,
        manual_url: clean_manual_url,
        bypass_tun: next_bypass,
      };
      if enabled
        && crate::singbox_sidecar::resolve_relay_outbound(&next_cfg, &locked.store.proxy_pools)
          .is_none()
      {
        return Err("所选前置线路节点无效或当前代理池暂无可用节点".to_string());
      }
      let prev = locked.store.settings.relay_proxy.clone();
      locked.store.settings.relay_proxy = next_cfg;
      if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
        locked.store.settings.relay_proxy = prev;
        return Err(err);
      }
      self.mark_store_dirty();
      #[cfg(desktop)]
      {
        let affected_keys: Vec<AccountKey> = locked
          .store
          .accounts
          .iter()
          .filter(|a| a.proxy_via_relay)
          .map(|a| AccountKey {
            provider_id: a.provider_id.clone(),
            uuid: a.uuid.clone(),
          })
          .collect();
        for key in affected_keys {
          locked.prewarm_failed.remove(&key);
          if let Some(entry) = locked.warm_pool.remove(&key) {
            Self::close_warm_entry(app, entry);
          }
        }
      }
      locked.notice = Some(if enabled {
        "已保存并启用全局前置线路中转代理".to_string()
      } else {
        "已关闭全局前置线路中转代理".to_string()
      });
      Self::snapshot_from_locked(&locked)
    };

    self.sync_singbox_runtime(app).await?;
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn test_proxy_pool(
    &self,
    app: &AppHandle,
    raw_provider: &str,
    raw_proxies: &[String],
    subscription_nodes: Option<Vec<SubscriptionNode>>,
    bypass_tun: bool,
  ) -> Result<Vec<ProxyPoolNodeTestResult>, String> {
    let has_nonempty_manual = raw_proxies
      .iter()
      .any(|l| !l.trim().is_empty() && !l.trim().starts_with('#'));
    let sub_nodes = subscription_nodes.unwrap_or_default();
    let has_active_sub = sub_nodes.iter().any(|n| n.enabled);
    if !has_nonempty_manual && !has_active_sub {
      return Err("请至少输入一条有效代理地址或勾选至少 1 个订阅节点".to_string());
    }
    let proxies = if has_nonempty_manual {
      Self::expand_proxy_pool_entries(raw_proxies)?
    } else {
      Vec::new()
    };
    let provider_id =
      ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let pid_str = provider_id.as_str().to_string();
    let sem = Arc::new(tokio::sync::Semaphore::new(12));
    let mut tasks = Vec::with_capacity(proxies.len());
    for proxy in proxies {
      let resolved = platform::resolve_proxy_url_template(&proxy, &pid_str, "probe000", Some("probe"));
      let permit_sem = Arc::clone(&sem);
      tasks.push(tokio::spawn(async move {
        let _permit = permit_sem.acquire_owned().await;
        match platform::test_proxy_node_latency(&resolved).await {
          Ok(res) => ProxyPoolNodeTestResult {
            node_id: None,
            proxy,
            ok: res.ok,
            latency_ms: res.latency_ms,
            message: res.message,
          },
          Err(err) => ProxyPoolNodeTestResult {
            node_id: None,
            proxy,
            ok: false,
            latency_ms: 0,
            message: err,
          },
        }
      }));
    }
    let mut results = Vec::with_capacity(tasks.len());
    for task in tasks {
      if let Ok(item) = task.await {
        results.push(item);
      }
    }

    #[cfg(desktop)]
    if has_active_sub {
      let sub_res =
        crate::singbox_sidecar::test_subscription_nodes_temp(app, &sub_nodes, bypass_tun).await?;
      for (node_id, label, outcome) in sub_res {
        match outcome {
          Ok((ms, msg)) => results.push(ProxyPoolNodeTestResult {
            node_id: Some(node_id),
            proxy: label,
            ok: true,
            latency_ms: ms,
            message: msg,
          }),
          Err(err) => results.push(ProxyPoolNodeTestResult {
            node_id: Some(node_id),
            proxy: label,
            ok: false,
            latency_ms: 0,
            message: err,
          }),
        }
      }
    }
    #[cfg(not(desktop))]
    let (_app, _bypass_tun) = (app, bypass_tun);

    Ok(results)
  }

  pub async fn check_accounts_proxy_health(
    &self,
    raw_provider: &str,
  ) -> Result<Vec<AccountProxyHealthResult>, String> {
    let provider_id =
      ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let spec = resolve_provider(&provider_id)
      .ok_or_else(|| "未找到对应的服务配置".to_string())?;
    let entry_url = spec.info.entry_url;

    let (accounts, pools) = {
      let locked = self.inner.lock().await;
      let accs = locked
        .store
        .accounts
        .iter()
        .filter(|a| a.provider_id == provider_id)
        .cloned()
        .collect::<Vec<_>>();
      (accs, locked.store.proxy_pools.clone())
    };

    let mut unique_proxies = HashSet::new();
    for acc in &accounts {
      if let Some(pid) = acc.proxy_pool_id.as_deref() {
        if let Some(pool) = pools.iter().find(|p| p.id == pid) {
          for p in &pool.proxies {
            unique_proxies.insert(platform::resolve_proxy_url_template(
              p,
              acc.provider_id.as_str(),
              &acc.uuid,
              Some(&acc.alias),
            ));
          }
          for u in crate::singbox_sidecar::get_pool_local_proxies(&pool.id) {
            unique_proxies.insert(u.to_string());
          }
          continue;
        }
      }
      if let Some(p) = acc.proxy_url.as_deref() {
        unique_proxies.insert(platform::resolve_proxy_url_template(
          p,
          acc.provider_id.as_str(),
          &acc.uuid,
          Some(&acc.alias),
        ));
      }
    }

    let mut tasks = Vec::with_capacity(unique_proxies.len());
    for proxy in unique_proxies {
      let target = entry_url.clone();
      tasks.push(tokio::spawn(async move {
        let res = match platform::test_account_proxy(&target, &proxy).await {
          Ok(r) => (r.ok, Some(r.latency_ms), r.message),
          Err(e) => (false, None, e),
        };
        (proxy, res)
      }));
    }

    let mut result_map: HashMap<String, (bool, Option<u64>, String)> = HashMap::new();
    for task in tasks {
      if let Ok((proxy, res)) = task.await {
        result_map.insert(proxy, res);
      }
    }

    let mut out = Vec::with_capacity(accounts.len());
    for acc in accounts {
      if let Some(pid) = acc.proxy_pool_id.as_deref() {
        if let Some(pool) = pools.iter().find(|p| p.id == pid) {
          let mut best_ms: Option<u64> = None;
          let mut ok_count = 0usize;
          let mut total_nodes = pool.proxies.len();
          let mut first_err = None;
          for p in &pool.proxies {
            let resolved_p = platform::resolve_proxy_url_template(
              p,
              acc.provider_id.as_str(),
              &acc.uuid,
              Some(&acc.alias),
            );
            if let Some((ok, ms, msg)) = result_map.get(&resolved_p) {
              if *ok {
                ok_count += 1;
                if let Some(m) = ms {
                  best_ms = Some(best_ms.map_or(*m, |prev| prev.min(*m)));
                }
              } else if first_err.is_none() {
                first_err = Some(msg.clone());
              }
            }
          }
          let sb_nodes = crate::singbox_sidecar::get_pool_local_nodes(&pool.id);
          let mut ordered_names: Vec<String> =
            Vec::with_capacity(pool.proxies.len() + sb_nodes.len());
          let mut ordered_ids: Vec<String> =
            Vec::with_capacity(pool.proxies.len() + sb_nodes.len());
          for p in &pool.proxies {
            ordered_ids.push(format!("manual:{p}"));
            ordered_names.push(p.clone());
          }
          for n in &sb_nodes {
            ordered_ids.push(n.node_id.clone());
            ordered_names.push(n.name.clone());
            if let Some((ok, ms, msg)) = result_map.get(n.url.as_str()) {
              if *ok {
                ok_count += 1;
                if let Some(m) = ms {
                  best_ms = Some(best_ms.map_or(*m, |prev| prev.min(*m)));
                }
              } else if first_err.is_none() {
                first_err = Some(msg.clone());
              }
            }
          }
          total_nodes += sb_nodes.len();
          let route_label = if ordered_names.is_empty() {
            None
          } else {
            let clean_pref = acc
              .proxy_pool_node_id
              .as_deref()
              .map(str::trim)
              .filter(|s| !s.is_empty());
            let (idx, pinned) = match clean_pref.and_then(|pref| {
              ordered_ids.iter().position(|id| id == pref)
            }) {
              Some(i) => (i, true),
              None => (
                crate::proxy_bridge::hash_pool_node_index(&acc.uuid, ordered_names.len()),
                false,
              ),
            };
            Some(format!(
              "{} · {} ({})",
              pool.name,
              ordered_names[idx],
              if pinned { "固定" } else { "自动" }
            ))
          };
          let ok = ok_count > 0;
          let route_prefix = route_label
            .as_ref()
            .map(|r| format!("[{r}] "))
            .unwrap_or_default();
          let message = if ok {
            format!(
              "{route_prefix}代理池「{}」可用 ({}/{} 节点 · {}ms)",
              pool.name,
              ok_count,
              total_nodes,
              best_ms.unwrap_or(0)
            )
          } else {
            format!(
              "{route_prefix}代理池「{}」全部节点不可用：{}",
              pool.name,
              first_err.unwrap_or_else(|| "Connection failed".to_string())
            )
          };
          out.push(AccountProxyHealthResult {
            provider_id: acc.provider_id,
            uuid: acc.uuid,
            configured: true,
            ok,
            latency_ms: best_ms,
            message,
            route_label,
          });
          continue;
        }
      }
      if let Some(raw_proxy) = acc.proxy_url.as_deref() {
        let resolved_single = platform::resolve_proxy_url_template(
          raw_proxy,
          acc.provider_id.as_str(),
          &acc.uuid,
          Some(&acc.alias),
        );
        let (ok, latency_ms, message) = result_map
          .get(&resolved_single)
          .cloned()
          .unwrap_or((false, None, "未检测到代理状态".to_string()));
        out.push(AccountProxyHealthResult {
          provider_id: acc.provider_id,
          uuid: acc.uuid,
          configured: true,
          ok,
          latency_ms,
          message,
          route_label: None,
        });
      } else {
        out.push(AccountProxyHealthResult {
          provider_id: acc.provider_id,
          uuid: acc.uuid,
          configured: false,
          ok: true,
          latency_ms: None,
          message: "未配置独立代理（使用系统网络）".to_string(),
          route_label: None,
        });
      }
    }
    Ok(out)
  }

  pub async fn copy_account_cookie(
    &self,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
  ) -> Result<(), String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: provider_id.clone(),
      uuid,
    };
    let locked = self.inner.lock().await;
    if !locked.conflicts.is_empty() {
      return Err("存在 UUID 归属冲突，请先完成归属裁决".to_string());
    }
    if locked.store.pending_cleanup.contains(&key)
      || !locked.store.accounts.iter().any(|account| {
        account.provider_id == key.provider_id && account.uuid == key.uuid
      })
    {
      return Err("账号归属核对失败，未找到可用的账号".to_string());
    }
    let spec = resolve_provider(&provider_id)
      .ok_or_else(|| "未找到对应的服务配置".to_string())?;
    if !spec.info.enabled {
      return Err("该服务尚未开放应用内嵌".to_string());
    }
    let url = Url::parse(&spec.info.entry_url).map_err(|_| "服务入口地址无效".to_string())?;

    #[cfg(target_os = "macos")]
    {
      drop(locked);
      let uuid = Uuid::parse_str(&key.uuid).map_err(|_| "Invalid account profile identifier".to_string())?;
      let specs =
        platform::read_macos_cookie_specs_for_hosts(app, uuid, spec.allowed_hosts.clone()).await?;
      if specs.is_empty() {
        return Err("This account has no copyable cookie yet; please log in first".to_string());
      }
      if let Ok((_, summary)) = platform::read_macos_cookies_for_url(app, uuid, url).await {
        self.apply_cookie_expiry_summary(app, &key, summary).await;
      }
      let json = platform::format_exported_cookies_json(&specs, (now_ms() / 1000) as i64);
      platform::write_cookie_clipboard(app, json).await
    }
    #[cfg(windows)]
    {
      let urls = Self::collect_provider_cookie_urls(&spec);
      let allowed_hosts = spec.allowed_hosts.clone();
      drop(locked);
      let specs_res = self
        .read_windows_cookie_specs_for_hosts(app, &key, allowed_hosts, urls)
        .await;
      let summary_res = self.read_windows_cookies_for_url(app, &key, url).await;
      let specs = specs_res?;
      if specs.is_empty() {
        return Err("This account has no copyable cookie yet; please log in first".to_string());
      }
      if let Ok((_, summary)) = summary_res {
        self.apply_cookie_expiry_summary(app, &key, summary).await;
      }
      let json = platform::format_exported_cookies_json(&specs, (now_ms() / 1000) as i64);
      platform::write_cookie_clipboard(app, json).await
    }
    #[cfg(mobile)]
    {
      drop(locked);
      let urls = Self::collect_provider_cookie_urls(&spec)
        .into_iter()
        .map(|u| u.to_string())
        .collect::<Vec<_>>();
      let mobile_specs = platform::mobile::export_profile_cookies(
        app,
        &key.uuid,
        spec.allowed_hosts.clone(),
        urls,
      )
      .await?;
      if mobile_specs.is_empty() {
        return Err("This account has no copyable cookie yet; please log in first".to_string());
      }
      let specs: Vec<platform::ImportedCookieSpec> = mobile_specs
        .into_iter()
        .map(|c| platform::ImportedCookieSpec {
          name: c.name,
          value: c.value,
          domain: c.domain,
          path: c.path,
          secure: c.secure,
          http_only: c.http_only,
          same_site: c.same_site,
          max_age_secs: c.max_age_secs,
        })
        .collect();
      let json = platform::format_exported_cookies_json(&specs, (now_ms() / 1000) as i64);
      platform::mobile::copy_profile_cookie(app, &key.uuid, url.as_str(), Some(json)).await
    }
    #[cfg(not(any(target_os = "macos", windows, mobile)))]
    {
      drop(locked);
      let _ = (app, url);
      Err("当前平台不支持复制 Cookie".to_string())
    }
  }

  #[cfg(windows)]
  async fn read_windows_webview_cookies(
    webview: tauri::Webview,
    url: Url,
  ) -> Result<(String, platform::CookieExpirySummary), String> {
    let task = tauri::async_runtime::spawn_blocking(move || {
      let current_ms = now_ms();
      let cookies = webview
        .cookies_for_url(url)
        .map_err(|_| "Failed to read the account cookie".to_string())?;
      let mut pairs = Vec::with_capacity(cookies.len());
      let mut metas = Vec::with_capacity(cookies.len());
      for cookie in &cookies {
        let (session_only, expires_at_ms) = match cookie.expires_datetime() {
          None => (true, None),
          Some(dt) => match platform::unix_secs_i64_to_ms(dt.unix_timestamp()) {
            Some(exp) if exp > current_ms => (false, Some(exp)),
            _ => continue,
          },
        };
        let name = cookie.name().to_string();
        metas.push(platform::CookieMeta {
          name: name.clone(),
          http_only: cookie.http_only().unwrap_or(false),
          session_only,
          expires_at_ms,
        });
        pairs.push(format!("{}={}", cookie.name(), cookie.value()));
      }
      let header = pairs.join("; ");
      let summary = platform::summarize_cookie_expiry(&metas, current_ms);
      Ok((header, summary))
    });
    tokio::time::timeout(std::time::Duration::from_secs(6), task)
      .await
      .map_err(|_| "读取账号 Cookie 超时".to_string())?
      .map_err(|_| "Reading the account cookie was interrupted".to_string())?
  }

  #[cfg(windows)]
  async fn resolve_or_create_windows_cookie_webview(
    &self,
    app: &AppHandle,
    key: &AccountKey,
    label_prefix: &str,
  ) -> Result<Option<(PathBuf, Uuid, tauri::Webview, bool)>, String> {
    let uuid = Uuid::parse_str(&key.uuid).map_err(|_| "Invalid account profile identifier".to_string())?;
    let (profile_dir, existing, proxy) = {
      let locked = self.inner.lock().await;
      let p_dir = locked.app_data_dir.join("profiles").join(&key.uuid);
      let existing_wv = locked
        .warm_pool
        .get(key)
        .and_then(|entry| app.get_webview(&entry.webview_label));
      let proxy_opt = if existing_wv.is_some() {
        None
      } else {
        let account = locked
          .store
          .accounts
          .iter()
          .find(|account| account.provider_id == key.provider_id && account.uuid == key.uuid)
          .ok_or_else(|| "未找到可用的账号".to_string())?;
        Self::resolve_account_effective_proxy(&locked.store, account)?
      };
      (p_dir, existing_wv, proxy_opt)
    };

    if let Some(webview) = existing {
      return Ok(Some((profile_dir, uuid, webview, false)));
    }
    if !profile_dir.is_dir() {
      return Ok(None);
    }

    let retry_until = tokio::time::Instant::now() + std::time::Duration::from_secs(4);
    let webview = loop {
      let window = app
        .get_window("main")
        .ok_or_else(|| "主窗口不存在".to_string())?;
      let instance_id = self.view_counter.fetch_add(1, Ordering::SeqCst);
      let builder = tauri::webview::WebviewBuilder::new(
        format!("{label_prefix}-{instance_id}"),
        tauri::WebviewUrl::External("about:blank".parse().expect("valid blank url")),
      )
      .data_directory(profile_dir.clone())
      .on_navigation(|url| url.as_str() == "about:blank")
      .focused(false);
      let builder =
        platform::with_windows_account_proxy(builder, proxy.as_ref(), &app.config().identifier)?;
      let (position, size) = Self::initial_hidden_child_rect(&window);
      match window.add_child(builder, position, size) {
        Ok(wv) => {
          let _ = wv.hide();
          break wv;
        }
        Err(err) if platform::windows_webview_options_in_use(&err) => {
          if tokio::time::Instant::now() >= retry_until {
            return Err("该账号的会话资料正忙，请稍后重试".to_string());
          }
          tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        }
        Err(_) => return Err("无法打开该账号的会话资料，请重试".to_string()),
      }
    };
    Ok(Some((profile_dir, uuid, webview, true)))
  }

  #[cfg(windows)]
  async fn read_windows_cookies_for_url(
    &self,
    app: &AppHandle,
    key: &AccountKey,
    url: Url,
  ) -> Result<(String, platform::CookieExpirySummary), String> {
    let Some((profile_dir, uuid, webview, temporary)) = self
      .resolve_or_create_windows_cookie_webview(app, key, "cookie")
      .await?
    else {
      return Err("This account has no copyable cookie yet; please log in first".to_string());
    };

    let result = async {
      platform::verify_desktop_profile_binding(&webview, uuid, &profile_dir).await?;
      Self::read_windows_webview_cookies(webview.clone(), url).await
    }
    .await;
    if temporary {
      let _ = webview.close();
    }
    result
  }

  #[cfg(windows)]
  async fn read_windows_cookie_specs_for_hosts(
    &self,
    app: &AppHandle,
    key: &AccountKey,
    allowed_hosts: Vec<String>,
    urls: Vec<Url>,
  ) -> Result<Vec<platform::ImportedCookieSpec>, String> {
    let Some((profile_dir, uuid, webview, temporary)) = self
      .resolve_or_create_windows_cookie_webview(app, key, "sync-cookie")
      .await?
    else {
      return Ok(Vec::new());
    };

    let result = async {
      platform::verify_desktop_profile_binding(&webview, uuid, &profile_dir).await?;
      let wv_clone = webview.clone();
      let task = tauri::async_runtime::spawn_blocking(move || {
        let current_ms = now_ms();
        let mut out = Vec::new();
        let mut seen: HashSet<(String, String, String)> = HashSet::new();
        let map_same_site = |ss: Option<tauri::webview::cookie::SameSite>| -> Option<String> {
          match ss {
            Some(tauri::webview::cookie::SameSite::Lax) => Some("lax".to_string()),
            Some(tauri::webview::cookie::SameSite::Strict) => Some("strict".to_string()),
            Some(tauri::webview::cookie::SameSite::None) => Some("none".to_string()),
            None => None,
          }
        };
        let mut push_win_cookie = |cookie: &tauri::webview::Cookie<'_>, fallback_host: &str| {
          let max_age_secs = match cookie.expires_datetime() {
            None => None,
            Some(dt) => match platform::unix_secs_i64_to_ms(dt.unix_timestamp()) {
              Some(exp) if exp > current_ms => {
                Some(((exp.saturating_sub(current_ms)) / 1000).clamp(1, 365 * 86_400) as i64)
              }
              _ => return,
            },
          };
          let name = cookie.name().to_string();
          if name.is_empty() {
            return;
          }
          let domain = cookie
            .domain()
            .map(|d| d.trim().to_ascii_lowercase())
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| fallback_host.to_string());
          let bare_domain = domain.trim_start_matches('.');
          if bare_domain.is_empty()
            || (!allowed_hosts.is_empty()
              && !allowed_hosts
                .iter()
                .any(|allowed| crate::providers::host_matches(bare_domain, allowed)))
          {
            return;
          }
          let path = cookie
            .path()
            .map(|p| p.to_string())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| "/".to_string());
          let dedup_key = (domain.clone(), path.clone(), name.clone());
          if !seen.insert(dedup_key) {
            return;
          }
          out.push(platform::ImportedCookieSpec {
            name,
            value: cookie.value().to_string(),
            domain,
            path,
            secure: cookie.secure().unwrap_or(true),
            http_only: cookie.http_only().unwrap_or(false),
            same_site: map_same_site(cookie.same_site()),
            max_age_secs,
          });
        };

        if let Ok(all_cookies) = wv_clone.cookies() {
          for cookie in &all_cookies {
            push_win_cookie(cookie, "");
          }
        } else {
          for url in urls {
            let Ok(cookies) = wv_clone.cookies_for_url(url.clone()) else {
              continue;
            };
            let fallback_host = url.host_str().unwrap_or("").to_ascii_lowercase();
            for cookie in &cookies {
              push_win_cookie(cookie, &fallback_host);
            }
          }
        }
        Ok::<Vec<platform::ImportedCookieSpec>, String>(out)
      });
      tokio::time::timeout(std::time::Duration::from_secs(6), task)
        .await
        .map_err(|_| "读取账号 Cookie 超时".to_string())?
        .map_err(|_| "Reading the account cookie was interrupted".to_string())?
    }
    .await;

    if temporary {
      let _ = webview.close();
    }
    result
  }

  async fn write_imported_cookies_to_store(
    &self,
    app: &AppHandle,
    key: &AccountKey,
    url: &Url,
    proxy_raw: &str,
    profile_dir: &Path,
    specs: &[platform::ImportedCookieSpec],
  ) -> Result<Option<platform::CookieExpirySummary>, String> {
    #[cfg(target_os = "macos")]
    {
      let _ = (url, proxy_raw, profile_dir);
      let parsed_uuid = Uuid::parse_str(&key.uuid).map_err(|_| "Invalid account profile identifier".to_string())?;
      platform::write_macos_cookies_to_store(app, parsed_uuid, specs).await?;
      return Ok(None);
    }

    #[cfg(all(desktop, not(target_os = "macos")))]
    {
      let _ = url;
      let parsed_uuid = Uuid::parse_str(&key.uuid).map_err(|_| "Invalid account profile identifier".to_string())?;
      let tauri_cookies = specs
        .iter()
        .map(platform::imported_cookie_to_tauri)
        .collect::<Result<Vec<_>, _>>()?;

      let existing_wv = {
        let locked = self.inner.lock().await;
        locked
          .warm_pool
          .get(key)
          .and_then(|entry| app.get_webview(&entry.webview_label))
      };

      let (wv, created_temp) = match existing_wv {
        Some(wv) => (wv, false),
        None => {
          let proxy = platform::parse_account_proxy(proxy_raw)?;
          let window = app.get_window("main").ok_or_else(|| "主窗口不存在".to_string())?;
          let instance_id = self.view_counter.fetch_add(1, Ordering::SeqCst);
          #[allow(unused_mut)]
          let mut builder = tauri::webview::WebviewBuilder::new(
            format!("cookie-import-{instance_id}"),
            tauri::WebviewUrl::External("about:blank".parse().expect("valid blank url")),
          )
          .on_navigation(|nav_url| nav_url.as_str() == "about:blank")
          .focused(false)
          .data_directory(profile_dir.to_path_buf());
          #[cfg(windows)]
          {
            builder = platform::with_windows_account_proxy(
              builder,
              proxy.as_ref(),
              &app.config().identifier,
            )?;
          }
          let (position, size) = Self::initial_hidden_child_rect(&window);
          let temp_wv = window
            .add_child(builder, position, size)
            .map_err(|_| "无法创建 Cookie 导入视图，请重试".to_string())?;
          let _ = temp_wv.hide();
          (temp_wv, true)
        }
      };

      let apply_res: Result<Option<platform::CookieExpirySummary>, String> = async {
        platform::verify_desktop_profile_binding(&wv, parsed_uuid, profile_dir).await?;
        for cookie in tauri_cookies {
          wv.set_cookie(cookie)
            .map_err(|err| format!("写入 Cookie 失败: {err}"))?;
        }
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        #[cfg(windows)]
        {
          if created_temp {
            let _ = wv.cookies();
            if let Ok((_, summary)) = Self::read_windows_webview_cookies(wv.clone(), url.clone()).await
            {
              return Ok(Some(summary));
            }
          }
        }
        Ok(None)
      }
      .await;

      if created_temp {
        let _ = wv.close();
      }
      apply_res
    }

    #[cfg(mobile)]
    {
      let _ = (self, proxy_raw, profile_dir);
      let headers = specs
        .iter()
        .map(platform::imported_cookie_to_set_cookie_header)
        .collect::<Vec<_>>();
      let mobile_specs = specs
        .iter()
        .map(|s| platform::mobile::MobileImportedCookie {
          name: s.name.clone(),
          value: s.value.clone(),
          domain: s.domain.clone(),
          path: s.path.clone(),
          secure: s.secure,
          http_only: s.http_only,
          same_site: s.same_site.clone(),
          max_age_secs: s.max_age_secs,
        })
        .collect::<Vec<_>>();
      platform::mobile::import_profile_cookies(
        app,
        &key.uuid,
        url.as_str(),
        headers,
        mobile_specs,
      )
      .await?;
      Ok(None)
    }

    #[cfg(not(any(desktop, mobile)))]
    {
      let _ = (self, app, key, url, proxy_raw, profile_dir, specs);
      Err("当前平台不支持导入 Cookie".to_string())
    }
  }

  pub async fn import_account_cookies(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
    raw_cookies: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: provider_id.clone(),
      uuid: uuid.clone(),
    };

    let (spec, url, default_host, proxy_raw, profile_dir) = {
      let locked = self.inner.lock().await;
      if !locked.conflicts.is_empty() {
        return Err("存在 UUID 归属冲突，请先完成归属裁决".to_string());
      }
      if locked.store.pending_cleanup.contains(&key) {
        return Err("该账号正在清理缓存，请稍后再试".to_string());
      }
      let account = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .ok_or_else(|| "未找到对应的账号记录".to_string())?;
      let spec = resolve_provider(&provider_id)
        .ok_or_else(|| "未找到对应的服务配置".to_string())?;
      if !spec.info.enabled {
        return Err("该服务尚未开放应用内嵌".to_string());
      }
      let url = Url::parse(&spec.info.entry_url).map_err(|_| "服务入口地址无效".to_string())?;
      let default_host = url
        .host_str()
        .ok_or_else(|| "服务入口域名无效".to_string())?
        .to_string();
      (
        spec,
        url,
        default_host,
        account.proxy_url.clone().unwrap_or_default(),
        locked.app_data_dir.join("profiles").join(&key.uuid),
      )
    };

    let specs = platform::parse_imported_cookies(
      raw_cookies,
      &default_host,
      &spec.allowed_hosts,
      (now_ms() / 1000) as i64,
    )?;
    let cookie_hint = platform::extract_identity_hint_from_cookies(&specs);

    let win_cold_summary = self
      .write_imported_cookies_to_store(app, &key, &url, &proxy_raw, &profile_dir, &specs)
      .await?;

    #[cfg(desktop)]
    {
      let (was_active, was_warm) = {
        let mut locked = self.inner.lock().await;
        if provider_id.is_hark() && locked.hark_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
          locked.hark_browser_waiting_uuid = None;
        }
        locked.account_page_errors.remove(&key);
        locked.prewarm_failed.remove(&key);
        locked.cookie_checked_at.remove(&key);
        if let Some(hint) = cookie_hint {
          locked.cookie_identity_hints.insert(key.clone(), hint);
        }
        if let Some(target) = locked
          .store
          .accounts
          .iter_mut()
          .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        {
          target.auth_state = AuthState::Unknown;
          target.cookie_expires_at_ms = None;
          target.cookie_session_only = false;
        }
        let _ = save_store_atomic(&locked.store_path, &locked.store);
        let active = locked
          .active_slot
          .as_ref()
          .is_some_and(|s| s.account_key == key);
        let warm = locked.warm_pool.contains_key(&key);
        (active, warm)
      };

      if provider_id.is_cue() {
        return self.refresh_cue_account_status(app, &uuid).await;
      }
      if provider_id.is_xiaodou() || provider_id.is_dot() {
        return self.refresh_lightweight_account_status(app, key, true).await;
      }

      if was_active || was_warm {
        let _ = self.reload_account(app, raw_provider, raw_uuid).await?;
        let snap = {
          let mut locked = self.inner.lock().await;
          locked.notice = Some("Updated the account login state via cookie and refreshed the page".to_string());
          Self::snapshot_from_locked(&locked)
        };
        self.emit_snapshot(app, &snap);
        return Ok(snap);
      }

      if let Some(summary) = win_cold_summary {
        self.apply_cookie_expiry_summary(app, &key, summary).await;
      } else {
        self.refresh_account_cookie_expiry(app, key.clone(), true).await;
      }

      let snap = {
        let mut locked = self.inner.lock().await;
        locked.notice = Some("Updated the account login state via cookie; click the account to load it".to_string());
        Self::snapshot_from_locked(&locked)
      };
      self.emit_snapshot(app, &snap);
      Ok(snap)
    }

    #[cfg(mobile)]
    {
      let _ = win_cold_summary;
      if provider_id.is_cue() {
        return self.refresh_cue_account_status(app, &uuid).await;
      }
      if provider_id.is_xiaodou() || provider_id.is_dot() {
        return self.refresh_lightweight_account_status(app, key, true).await;
      }
      let snap = {
        let mut locked = self.inner.lock().await;
        locked.account_page_errors.remove(&key);
        if let Some(hint) = cookie_hint {
          locked.cookie_identity_hints.insert(key.clone(), hint);
        }
        if let Some(target) = locked
          .store
          .accounts
          .iter_mut()
          .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        {
          target.auth_state = AuthState::Unknown;
        }
        let _ = save_store_atomic(&locked.store_path, &locked.store);
        locked.notice = Some("Updated the account login state via cookie; click the account to open it".to_string());
        Self::snapshot_from_locked(&locked)
      };
      self.emit_snapshot(app, &snap);
      Ok(snap)
    }

    #[cfg(not(any(desktop, mobile)))]
    {
      let _ = (win_cold_summary, cookie_hint);
      Err("当前平台不支持导入 Cookie".to_string())
    }
  }

  pub async fn remove_account(
    &self,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: provider_id.clone(),
      uuid: uuid.clone(),
    };
    if provider_id.is_cue() {
      self.stop_cue_realtime_listener(&uuid);
    }
    if provider_id.is_dot() {
      self.cancel_pending_dot_oauth_for_uuid(&uuid);
    }

    let (closed_desktop_view, removed_via_relay, profile_dir_for_dot) = {
      let mut locked = self.inner.lock().await;
      if !locked.conflicts.is_empty() {
        return Err("存在 UUID 归属冲突，请先完成归属裁决".to_string());
      }
      let idx = locked
        .store
        .accounts
        .iter()
        .position(|a| a.provider_id == provider_id && a.uuid == uuid)
        .ok_or_else(|| "账号归属核对失败，未找到该账号".to_string())?;

      let removed_via_relay = locked.store.accounts[idx].proxy_via_relay;
      locked.store.accounts.remove(idx);
      for group in &mut locked.store.group_chats {
        group
          .members
          .retain(|m| !(m.provider_id == provider_id && m.uuid == uuid));
        group
          .member_roles
          .retain(|mr| !(mr.member.provider_id == provider_id && mr.member.uuid == uuid));
        group
          .thread_bindings
          .retain(|tb| !(tb.member.provider_id == provider_id && tb.member.uuid == uuid));
      }
      #[cfg(desktop)]
      locked
        .group_context_synced
        .retain(|(_, k), _| !(k.provider_id == provider_id && k.uuid == uuid));
      if locked.store.last_committed.as_ref() == Some(&key) {
        locked.store.last_committed = None;
      }
      if locked.last_active_per_provider.get(&provider_id) == Some(&key) {
        locked.last_active_per_provider.remove(&provider_id);
      }
      locked.account_page_errors.remove(&key);
      locked.cookie_identity_hints.remove(&key);
      if !locked.store.pending_cleanup.contains(&key) {
        locked.store.pending_cleanup.push(key.clone());
      }
      save_store_atomic(&locked.store_path, &locked.store)?;
      self.mark_store_dirty();

      let active_matches = locked
        .active_slot
        .as_ref()
        .map(|s| s.account_key == key)
        .unwrap_or(false);
      if active_matches {
        let next_seq = self.current_seq.fetch_add(1, Ordering::SeqCst) + 1;
        self.hide_foreground_slot(app, next_seq, &mut locked).await;
      }

      #[cfg(desktop)]
      {
        locked.prewarm_failed.remove(&key);
        locked.cookie_checked_at.remove(&key);
        let closed = if let Some(warm_entry) = locked.warm_pool.remove(&key) {
          Self::close_warm_entry(app, warm_entry);
          Self::apply_desktop_layout_locked(app, &locked);
          true
        } else {
          false
        };
        let pdir = locked.app_data_dir.join("profiles").join(&uuid);
        (closed, removed_via_relay, pdir)
      }
      #[cfg(not(desktop))]
      {
        let pdir = locked.app_data_dir.join("profiles").join(&uuid);
        (false, removed_via_relay, pdir)
      }
    };

    if provider_id.is_dot() {
      crate::protocol_dot::clear_oauth_credentials(&profile_dir_for_dot);
    }

    if closed_desktop_view {
      tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    }

    if self.delete_profile_for_key(app, &uuid).await.is_ok() {
      let mut locked = self.inner.lock().await;
      locked.store.pending_cleanup.retain(|k| k != &key);
      let _ = save_store_atomic(&locked.store_path, &locked.store);
    }

    if removed_via_relay {
      let _ = self.sync_singbox_runtime(app).await;
    }
    Ok(self.get_snapshot().await)
  }

  pub async fn reorder_accounts(
    &self,
    raw_provider: &str,
    ordered_uuids: Vec<String>,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let mut locked = self.inner.lock().await;
    if !locked.conflicts.is_empty() {
      return Err("存在 UUID 归属冲突，请先处理冲突后再调整顺序".to_string());
    }

    let slot_indices: Vec<usize> = locked
      .store
      .accounts
      .iter()
      .enumerate()
      .filter_map(|(idx, acc)| (acc.provider_id == provider_id).then_some(idx))
      .collect();

    if ordered_uuids.len() != slot_indices.len() {
      return Err("账号数量变化，请刷新后重试".to_string());
    }

    let existing_by_uuid: HashMap<String, usize> = slot_indices
      .iter()
      .map(|&idx| (locked.store.accounts[idx].uuid.clone(), idx))
      .collect();

    let mut seen = HashSet::with_capacity(ordered_uuids.len());
    let mut reordered = Vec::with_capacity(ordered_uuids.len());
    for raw_uuid in ordered_uuids {
      let uuid = normalize_uuid(&raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
      if !seen.insert(uuid.clone()) {
        return Err("存在重复的账号排序项".to_string());
      }
      let &src_idx = existing_by_uuid
        .get(&uuid)
        .ok_or_else(|| "账号列表已变更，请刷新后重试".to_string())?;
      reordered.push(locked.store.accounts[src_idx].clone());
    }

    let unchanged = slot_indices
      .iter()
      .zip(reordered.iter())
      .all(|(&idx, record)| locked.store.accounts[idx].uuid == record.uuid);
    if unchanged {
      return Ok(Self::snapshot_from_locked(&locked));
    }

    let previous = locked.store.accounts.clone();
    for (slot_idx, record) in slot_indices.into_iter().zip(reordered.into_iter()) {
      locked.store.accounts[slot_idx] = record;
    }
    if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
      locked.store.accounts = previous;
      return Err(err);
    }

    Ok(Self::snapshot_from_locked(&locked))
  }

  async fn read_multi_host_cookie_header(
    &self,
    app: &AppHandle,
    key: &AccountKey,
    hosts: Vec<String>,
  ) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
      let parsed_uuid = Uuid::parse_str(&key.uuid).map_err(|_| "无效的账号 UUID".to_string())?;
      let specs = platform::read_macos_cookie_specs_for_hosts(app, parsed_uuid, hosts).await?;
      return Ok(
        specs
          .into_iter()
          .filter(|c| !c.name.trim().is_empty())
          .map(|c| format!("{}={}", c.name.trim(), c.value))
          .collect::<Vec<_>>()
          .join("; "),
      );
    }
    #[cfg(windows)]
    {
      let spec = resolve_provider(&key.provider_id).ok_or_else(|| "未找到对应的服务配置".to_string())?;
      let urls = Self::collect_provider_cookie_urls(&spec);
      let specs = self
        .read_windows_cookie_specs_for_hosts(app, key, hosts, urls)
        .await?;
      return Ok(
        specs
          .into_iter()
          .filter(|c| !c.name.trim().is_empty())
          .map(|c| format!("{}={}", c.name.trim(), c.value))
          .collect::<Vec<_>>()
          .join("; "),
      );
    }
    #[cfg(mobile)]
    {
      let _ = hosts;
      let spec = resolve_provider(&key.provider_id).ok_or_else(|| "未找到对应的服务配置".to_string())?;
      let urls = Self::collect_provider_cookie_urls(&spec)
        .into_iter()
        .map(|u| u.to_string())
        .collect::<Vec<_>>();
      let specs = platform::mobile::export_profile_cookies(app, &key.uuid, spec.allowed_hosts, urls).await?;
      return Ok(
        specs
          .into_iter()
          .filter(|c| !c.name.trim().is_empty())
          .map(|c| format!("{}={}", c.name.trim(), c.value))
          .collect::<Vec<_>>()
          .join("; "),
      );
    }
    #[cfg(not(any(target_os = "macos", windows, mobile)))]
    {
      let _ = (app, key, hosts);
      Ok(String::new())
    }
  }

  async fn read_cue_cookie_header_for_key(&self, app: &AppHandle, key: &AccountKey) -> Result<String, String> {
    self
      .read_multi_host_cookie_header(
        app,
        key,
        vec![
          "cue.im".to_string(),
          "manus.im".to_string(),
          "api.manus.im".to_string(),
        ],
      )
      .await
  }

  async fn read_xiaodou_cookie_header_for_key(&self, app: &AppHandle, key: &AccountKey) -> Result<String, String> {
    self
      .read_multi_host_cookie_header(
        app,
        key,
        vec![
          "doubao.com".to_string(),
          "www.doubao.com".to_string(),
          "api-normal.doubao.com".to_string(),
        ],
      )
      .await
  }

  async fn apply_cue_token_and_verify(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
    token: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: ProviderId::cue(),
      uuid: uuid.clone(),
    };
    let clean_tok = token.trim();
    if clean_tok.is_empty() {
      return Err("Cue 登录 Token 为空".to_string());
    }

    let (proxy_url, proxy_raw, profile_dir) = {
      let locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .ok_or_else(|| "未找到对应的 Cue 账号".to_string())?;
      let proxy_url = Self::resolve_account_effective_proxy(&locked.store, acc)?;
      (
        proxy_url,
        acc.proxy_url.clone().unwrap_or_default(),
        locked.app_data_dir.join("profiles").join(&key.uuid),
      )
    };

    let cookie_header = format!("cue_session_id={clean_tok}; session_id={clean_tok}");
    let identity = match crate::protocol_cue::check_session(proxy_url.as_ref(), &cookie_header).await {
      crate::protocol_client::ProtocolOutcome::Ok(id) => id,
      crate::protocol_client::ProtocolOutcome::NeedsAuth(msg)
      | crate::protocol_client::ProtocolOutcome::FallbackWebView(msg) => {
        return Err(msg);
      }
      crate::protocol_client::ProtocolOutcome::NeedsApproval { approval, .. } => {
        return Err(approval.summary);
      }
    };

    let entry_url = Url::parse("https://cue.im/").map_err(|_| "Cue 入口地址无效".to_string())?;
    let specs = crate::protocol_cue::build_cue_cookie_specs(clean_tok);
    self
      .write_imported_cookies_to_store(app, &key, &entry_url, &proxy_raw, &profile_dir, &specs)
      .await?;

    let resolved_id = identity.email.or(identity.name);
    let _ = self
      .apply_detected_metadata(
        app,
        key.clone(),
        0,
        resolved_id,
        None,
        identity.avatar,
        Some(identity.quota_text.unwrap_or_else(|| "协议已连接".to_string())),
        identity.quota_percent,
        identity.quota_detail,
      )
      .await;
    #[cfg(target_os = "macos")]
    self.refresh_account_cookie_expiry(app, key.clone(), true).await;

    let snap = {
      let mut locked = self.inner.lock().await;
      #[cfg(not(target_os = "macos"))]
      if let Some(target) = locked
        .store
        .accounts
        .iter_mut()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
      {
        target.cookie_expires_at_ms = Some(now_ms() + 90 * 86_400 * 1000);
        target.cookie_session_only = false;
        let _ = save_store_atomic(&locked.store_path, &locked.store);
      }
      if locked.cue_browser_waiting_uuid.as_deref() == Some(key.uuid.as_str()) {
        locked.cue_browser_waiting_uuid = None;
      }
      #[cfg(desktop)]
      if let Some(entry) = locked.warm_pool.remove(&key) {
        Self::close_warm_entry(app, entry);
      }
      #[cfg(desktop)]
      Self::apply_desktop_layout_locked(app, &locked);
      locked.account_page_errors.remove(&key);
      locked.notice = Some("Cue login successful; connected via the native protocol channel".to_string());
      Self::snapshot_from_locked(&locked)
    };
    #[cfg(mobile)]
    {
      let next_seq = self.current_seq.load(Ordering::SeqCst);
      let _ = crate::platform::mobile::close_active_session(app, next_seq).await;
    }
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  #[cfg(desktop)]
  async fn ensure_cue_listener(self: &Arc<Self>, app: &AppHandle) -> Result<(), String> {
    let app_data_dir = { self.inner.lock().await.app_data_dir.clone() };
    let mgr = Arc::clone(self);
    let app_handle = app.clone();
    platform::ensure_cue_callback_listener(&app_data_dir, move |callback_url| {
      let mgr_inner = Arc::clone(&mgr);
      let app_inner = app_handle.clone();
      async move {
        mgr_inner.handle_cue_desktop_callback(&app_inner, &callback_url).await;
      }
    })
    .await
  }

  #[cfg(any(desktop, target_os = "android"))]
  async fn handle_cue_desktop_callback(self: &Arc<Self>, app: &AppHandle, callback_url: &str) {
    #[cfg(desktop)]
    platform::focus_main_window(app);

    let parsed_nonce = url::Url::parse(callback_url)
      .ok()
      .and_then(|u| {
        u.query_pairs()
          .find(|(k, _)| k == "nonce")
          .map(|(_, v)| v.trim().to_string())
      })
      .filter(|s| !s.is_empty());

    let (target_uuid, waiter) = {
      let mut state = self.cue_login_state.lock().unwrap();
      if let Some(ref nonce) = parsed_nonce {
        if let Some((uuid, tx_opt)) = state.nonces.get_mut(nonce) {
          (Some(uuid.clone()), tx_opt.take())
        } else {
          (state.latest_uuid.clone(), None)
        }
      } else {
        (state.latest_uuid.clone(), None)
      }
    };

    let target_uuid = match target_uuid {
      Some(u) => u,
      None => {
        let locked = self.inner.lock().await;
        match locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id.is_cue() && a.auth_state != AuthState::Authenticated)
          .or_else(|| locked.store.accounts.iter().find(|a| a.provider_id.is_cue()))
          .map(|a| a.uuid.clone())
        {
          Some(u) => u,
          None => return,
        }
      }
    };

    let res = match crate::protocol_cue::extract_cue_callback_token(callback_url, None) {
      Ok(token) => self.apply_cue_token_and_verify(app, &target_uuid, &token).await,
      Err(err) => Err(err),
    };
    #[cfg(desktop)]
    platform::focus_main_window(app);

    if let Err(ref err_msg) = res {
      let key = AccountKey {
        provider_id: ProviderId::cue(),
        uuid: target_uuid,
      };
      let snap = {
        let mut locked = self.inner.lock().await;
        locked.account_page_errors.insert(key, err_msg.clone());
        locked.notice = Some(err_msg.clone());
        Self::snapshot_from_locked(&locked)
      };
      self.emit_snapshot(app, &snap);
    }

    if let Some(tx) = waiter {
      let _ = tx.send(res);
    }
  }

  #[cfg(desktop)]
  async fn trigger_cue_browser_login_from_webview(
    self: &Arc<Self>,
    app: &AppHandle,
    uuid: &str,
    oauth_url: &str,
  ) {
    {
      let mut state = self.cue_login_state.lock().unwrap();
      let now = now_ms();
      if let Some((ref prev_uuid, prev_ms)) = state.last_browser_open {
        if prev_uuid == uuid && now.saturating_sub(prev_ms) < 2500 {
          return;
        }
      }
      state.last_browser_open = Some((uuid.to_string(), now));
      state.latest_uuid = Some(uuid.to_string());
      state
        .last_oauth_urls
        .insert(uuid.to_string(), oauth_url.to_string());
    }

    let oauth_owned = oauth_url.to_string();
    let res: Result<(), String> = async {
      self.ensure_cue_listener(app).await?;
      {
        let mut locked = self.inner.lock().await;
        locked.cue_browser_waiting_uuid = Some(uuid.to_string());
        locked.notice = None;
        Self::apply_desktop_layout_locked(app, &locked);
        let snap = Self::snapshot_from_locked(&locked);
        drop(locked);
        self.emit_snapshot(app, &snap);
      }
      tokio::task::spawn_blocking(move || platform::open_external_browser(&oauth_owned))
        .await
        .map_err(|e| format!("拉起系统浏览器失败: {e}"))?
    }
    .await;

    if let Err(err) = res {
      let key = AccountKey {
        provider_id: ProviderId::cue(),
        uuid: uuid.to_string(),
      };
      let snap = {
        let mut locked = self.inner.lock().await;
        if locked.cue_browser_waiting_uuid.as_deref() == Some(uuid) {
          locked.cue_browser_waiting_uuid = None;
        }
        Self::apply_desktop_layout_locked(app, &locked);
        locked.account_page_errors.insert(key, err.clone());
        locked.notice = Some(err);
        Self::snapshot_from_locked(&locked)
      };
      self.emit_snapshot(app, &snap);
    }
  }

  pub async fn cancel_cue_browser_waiting(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    #[cfg(any(desktop, target_os = "android"))]
    {
      let mut state = self.cue_login_state.lock().unwrap();
      state.nonces.retain(|_, (u, _)| u != &uuid);
      #[cfg(desktop)]
      {
        if state
          .last_browser_open
          .as_ref()
          .is_some_and(|(prev, _)| prev == &uuid)
        {
          state.last_browser_open = None;
        }
        state.last_oauth_urls.remove(&uuid);
      }
    }
    let snap = {
      let mut locked = self.inner.lock().await;
      if locked.cue_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
        locked.cue_browser_waiting_uuid = None;
      }
      locked.notice = None;
      #[cfg(desktop)]
      Self::apply_desktop_layout_locked(app, &locked);
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  async fn handle_hark_oauth_callback(
    self: &Arc<Self>,
    app: &AppHandle,
    payload: platform::HarkOAuthCallbackPayload,
  ) {
    let entry = {
      let mut state = self.hark_login_state.lock().unwrap();
      let picked = payload
        .nonce
        .as_deref()
        .and_then(|n| state.nonces.remove(n).map(|v| (n.to_string(), v)))
        .or_else(|| {
          let latest = state.latest_nonce.take()?;
          state.nonces.remove(&latest).map(|v| (latest, v))
        });
      if let Some((ref used_nonce, _)) = picked {
        if state.latest_nonce.as_deref() == Some(used_nonce.as_str()) {
          state.latest_nonce = None;
        }
      }
      picked.map(|(_, v)| v)
    };
    let Some((uuid, verifier, stored_region)) = entry else {
      return;
    };

    if let Some(code) = payload.code.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
      let proxy_url = {
        let locked = self.inner.lock().await;
        locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id.is_hark() && a.uuid == uuid)
          .and_then(|acc| Self::resolve_account_effective_proxy(&locked.store, acc).ok().flatten())
      };
      let region = payload.region.as_deref().or(stored_region.as_deref());
      match crate::protocol_hark::redeem_hark_desktop_code(
        proxy_url.as_ref(),
        code,
        &verifier,
        region,
      )
      .await
      {
        Ok(cookies_json) => {
          {
            let mut state = self.hark_login_state.lock().unwrap();
            state.last_oauth_urls.remove(&uuid);
          }
          match self
            .import_account_cookies(app, "hark", &uuid, &cookies_json)
            .await
          {
            Ok(_) => {
              let snap = {
                let mut locked = self.inner.lock().await;
                if locked.hark_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
                  locked.hark_browser_waiting_uuid = None;
                }
                #[cfg(desktop)]
                {
                  locked.notice = None;
                  Self::apply_desktop_layout_locked(app, &locked);
                }
                #[cfg(mobile)]
                {
                  locked.notice = Some("Hark Google login successful; opening the account…".to_string());
                }
                Self::snapshot_from_locked(&locked)
              };
              self.emit_snapshot(app, &snap);
              #[cfg(desktop)]
              platform::focus_main_window(app);
              #[cfg(mobile)]
              {
                let _ = self
                  .switch_account_internal(
                    app,
                    AccountKey {
                      provider_id: ProviderId::hark(),
                      uuid,
                    },
                    false,
                  )
                  .await;
              }
            }
            Err(err) => self.finish_hark_oauth_error(app, &uuid, err).await,
          }
        }
        Err(err) => self.finish_hark_oauth_error(app, &uuid, err).await,
      }
      return;
    }

    if let Some(raw_cookie) = payload.cookie.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
      {
        let mut state = self.hark_login_state.lock().unwrap();
        state.last_oauth_urls.remove(&uuid);
      }
      match self
        .import_account_cookies(app, "hark", &uuid, raw_cookie)
        .await
      {
        Ok(_) => {
          #[cfg(desktop)]
          platform::focus_main_window(app);
          #[cfg(mobile)]
          {
            let snap = {
              let mut locked = self.inner.lock().await;
              if locked.hark_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
                locked.hark_browser_waiting_uuid = None;
              }
              locked.notice = Some("Hark Google login successful; opening the account…".to_string());
              Self::snapshot_from_locked(&locked)
            };
            self.emit_snapshot(app, &snap);
            let _ = self
              .switch_account_internal(
                app,
                AccountKey {
                  provider_id: ProviderId::hark(),
                  uuid,
                },
                false,
              )
              .await;
          }
        }
        Err(err) => self.finish_hark_oauth_error(app, &uuid, err).await,
      }
      return;
    }

    if let Some(err) = payload.error {
      self
        .finish_hark_oauth_error(app, &uuid, format!("Hark 授权失败: {err}"))
        .await;
    }
  }

  async fn finish_hark_oauth_error(&self, app: &AppHandle, uuid: &str, msg: String) {
    let snap = {
      let mut locked = self.inner.lock().await;
      if locked.hark_browser_waiting_uuid.as_deref() == Some(uuid) {
        locked.hark_browser_waiting_uuid = None;
        #[cfg(desktop)]
        Self::apply_desktop_layout_locked(app, &locked);
      }
      locked.notice = Some(msg);
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    #[cfg(desktop)]
    platform::focus_main_window(app);
  }

  #[cfg(desktop)]
  async fn trigger_hark_browser_login_from_webview(
    self: &Arc<Self>,
    app: &AppHandle,
    uuid: &str,
    oauth_url: &str,
  ) {
    let provider = url::Url::parse(oauth_url)
      .ok()
      .and_then(|u| {
        u.query_pairs()
          .find(|(k, _)| k == "provider")
          .map(|(_, v)| v.to_string())
      })
      .unwrap_or_else(|| "google".to_string());

    let proxy_url = {
      let locked = self.inner.lock().await;
      locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id.is_hark() && a.uuid == uuid)
        .and_then(|acc| Self::resolve_account_effective_proxy(&locked.store, acc).ok().flatten())
    };

    let mgr_cb = Arc::clone(self);
    let app_cb = app.clone();
    let port = match platform::ensure_hark_callback_listener(move |payload| {
      let mgr = Arc::clone(&mgr_cb);
      let app_inner = app_cb.clone();
      async move {
        mgr.handle_hark_oauth_callback(&app_inner, payload).await;
      }
    })
    .await
    {
      Ok(p) => p,
      Err(err) => {
        let snap = {
          let mut locked = self.inner.lock().await;
          locked.notice = Some(err);
          Self::snapshot_from_locked(&locked)
        };
        self.emit_snapshot(app, &snap);
        return;
      }
    };

    let started = match crate::protocol_hark::start_hark_desktop_oauth(
      proxy_url.as_ref(),
      &provider,
      Some(port),
    )
    .await
    {
      Ok(s) => s,
      Err(err) => {
        let snap = {
          let mut locked = self.inner.lock().await;
          if locked.hark_browser_waiting_uuid.as_deref() == Some(uuid) {
            locked.hark_browser_waiting_uuid = None;
            Self::apply_desktop_layout_locked(app, &locked);
          }
          locked.notice = Some(err);
          Self::snapshot_from_locked(&locked)
        };
        self.emit_snapshot(app, &snap);
        return;
      }
    };

    let browser_url = started.browser_url.clone();
    {
      let mut state = self.hark_login_state.lock().unwrap();
      state.nonces.insert(
        started.pkce.nonce.clone(),
        (uuid.to_string(), started.pkce.verifier, started.region),
      );
      state.latest_nonce = Some(started.pkce.nonce);
      state
        .last_oauth_urls
        .insert(uuid.to_string(), browser_url.clone());
    }

    {
      let mut locked = self.inner.lock().await;
      locked.hark_browser_waiting_uuid = Some(uuid.to_string());
      locked.notice = None;
      Self::apply_desktop_layout_locked(app, &locked);
      let snap = Self::snapshot_from_locked(&locked);
      drop(locked);
      self.emit_snapshot(app, &snap);
    }

    let url_to_open = browser_url.clone();
    let res = tokio::task::spawn_blocking(move || platform::open_external_browser(&url_to_open))
      .await
      .map_err(|e| format!("拉起系统浏览器失败: {e}"))
      .and_then(|r| r);
    if let Err(err) = res {
      let snap = {
        let mut locked = self.inner.lock().await;
        locked.notice = Some(err);
        Self::snapshot_from_locked(&locked)
      };
      self.emit_snapshot(app, &snap);
    }
  }

  pub async fn reopen_hark_browser_login(
    &self,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    {
      let locked = self.inner.lock().await;
      if !locked
        .store
        .accounts
        .iter()
        .any(|a| a.provider_id.is_hark() && a.uuid == uuid)
      {
        return Err("未找到对应的 Hark 账号".to_string());
      }
    }
    #[cfg(desktop)]
    {
      let _ = app;
      let url = {
        let state = self.hark_login_state.lock().unwrap();
        state
          .last_oauth_urls
          .get(&uuid)
          .cloned()
          .unwrap_or_else(|| "https://app.hark.com/login".to_string())
      };
      tokio::task::spawn_blocking(move || platform::open_external_browser(&url))
        .await
        .map_err(|e| format!("拉起系统浏览器失败: {e}"))??;
    }
    #[cfg(target_os = "android")]
    {
      let url = {
        let state = self.hark_login_state.lock().unwrap();
        state
          .last_oauth_urls
          .get(&uuid)
          .cloned()
          .unwrap_or_else(|| "https://app.hark.com/login".to_string())
      };
      platform::mobile::open_auth_tab(app, &url).await?;
    }
    #[cfg(target_os = "ios")]
    {
      let _ = app;
    }
    Ok(self.get_snapshot().await)
  }

  pub async fn cancel_hark_browser_waiting(
    &self,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    {
      let mut state = self.hark_login_state.lock().unwrap();
      state.last_oauth_urls.remove(&uuid);
      state.nonces.retain(|_, (u, _, _)| u != &uuid);
    }
    let snap = {
      let mut locked = self.inner.lock().await;
      if locked.hark_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
        locked.hark_browser_waiting_uuid = None;
      }
      locked.notice = None;
      #[cfg(desktop)]
      Self::apply_desktop_layout_locked(app, &locked);
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  #[cfg(desktop)]
  async fn handle_external_google_oauth(
    self: &Arc<Self>,
    app: &AppHandle,
    key: AccountKey,
    view_instance_id: u64,
    oauth_url: String,
  ) {
    if key.provider_id.is_cue() {
      self
        .trigger_cue_browser_login_from_webview(app, &key.uuid, &oauth_url)
        .await;
    } else if key.provider_id.is_hark() {
      self
        .trigger_hark_browser_login_from_webview(app, &key.uuid, &oauth_url)
        .await;
    } else if key.provider_id.is_muse() {
      self
        .trigger_muse_external_google_oauth(app, key, view_instance_id, oauth_url)
        .await;
    } else {
      self
        .notify_external_auth_policy(app, key, view_instance_id)
        .await;
    }
  }

  #[cfg(desktop)]
  async fn trigger_muse_external_google_oauth(
    &self,
    app: &AppHandle,
    key: AccountKey,
    view_instance_id: u64,
    oauth_url: String,
  ) {
    let valid_https = Url::parse(&oauth_url)
      .map(|u| u.scheme() == "https")
      .unwrap_or(false);
    if !valid_https {
      self
        .notify_external_auth_policy(app, key, view_instance_id)
        .await;
      return;
    }

    {
      let locked = self.inner.lock().await;
      let matches = locked
        .active_slot
        .as_ref()
        .map(|s| s.account_key == key && s.view_instance_id == view_instance_id)
        .unwrap_or(false);
      if !matches {
        return;
      }
    }

    let open_url = oauth_url.clone();
    let open_res = tokio::task::spawn_blocking(move || platform::open_external_browser(&open_url))
      .await
      .map_err(|e| format!("拉起系统浏览器任务异常: {e}"))
      .and_then(|r| r);

    let snap_opt = {
      let mut locked = self.inner.lock().await;
      let matches = locked
        .active_slot
        .as_ref()
        .map(|s| s.account_key == key && s.view_instance_id == view_instance_id)
        .unwrap_or(false);
      if !matches {
        None
      } else {
        locked.notice = Some(match open_res {
          Ok(()) => "已在系统浏览器打开 Google 授权页；完成授权后本页连接器状态会自动同步（如回调页提示登录，请在系统浏览器登录同一 Muse 账号）".to_string(),
          Err(err) => format!("拉起系统浏览器完成 Google 授权失败：{err}"),
        });
        Some(Self::snapshot_from_locked(&locked))
      }
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
    }
  }

  pub async fn start_cue_browser_login(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    {
      let locked = self.inner.lock().await;
      if !locked
        .store
        .accounts
        .iter()
        .any(|a| a.provider_id.is_cue() && a.uuid == uuid)
      {
        return Err("未找到对应的 Cue 账号".to_string());
      }
    }

    let nonce = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());

    #[cfg(any(target_os = "macos", windows))]
    {
      self.ensure_cue_listener(app).await?;
      let waiting_oauth_url = {
        let locked = self.inner.lock().await;
        if locked.cue_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
          self
            .cue_login_state
            .lock()
            .unwrap()
            .last_oauth_urls
            .get(&uuid)
            .cloned()
        } else {
          None
        }
      };
      if let Some(oauth_url) = waiting_oauth_url {
        {
          let mut state = self.cue_login_state.lock().unwrap();
          state.latest_uuid = Some(uuid.clone());
        }
        tokio::task::spawn_blocking(move || platform::open_external_browser(&oauth_url))
          .await
          .map_err(|e| format!("拉起系统浏览器失败: {e}"))??;
        return Ok(self.get_snapshot().await);
      }

      let (tx, rx) = tokio::sync::oneshot::channel();
      {
        let mut state = self.cue_login_state.lock().unwrap();
        state.nonces.insert(nonce.clone(), (uuid.clone(), Some(tx)));
        state.latest_uuid = Some(uuid.clone());
      }
      let auth_url = format!(
        "https://cue.im/login?from=desktop&type=signIn&desktopAgents=1&nonce={nonce}&redirectUrl=https%3A%2F%2Fcue.im%2Flogin-success%3FdesktopAgents%3D1%26agentsScheme%3Dcuedev%26nonce%3D{nonce}"
      );
      {
        let mut locked = self.inner.lock().await;
        locked.notice = None;
        let snap = Self::snapshot_from_locked(&locked);
        drop(locked);
        self.emit_snapshot(app, &snap);
      }
      tokio::task::spawn_blocking(move || platform::open_external_browser(&auth_url))
        .await
        .map_err(|e| format!("拉起系统浏览器失败: {e}"))??;
      return match tokio::time::timeout(std::time::Duration::from_secs(600), rx).await {
        Ok(Ok(res)) => res,
        Ok(Err(_)) => Err("Cue 登录回调等待被中断".to_string()),
        Err(_) => Err("Browser authorization wait exceeded 10 minutes; if you later click “Open Wasis” in the browser, the write will still complete automatically".to_string()),
      };
    }

    #[cfg(target_os = "ios")]
    {
      let auth_url = format!(
        "https://cue.im/login?from=desktop&type=signIn&desktopAgents=1&nonce={nonce}&redirectUrl=https%3A%2F%2Fcue.im%2Flogin-success%3FdesktopAgents%3D1%26agentsScheme%3Dcue%26nonce%3D{nonce}"
      );
      let callback_url = platform::mobile::authenticate_web_session(app, &auth_url, "cue", false).await?;
      let token = crate::protocol_cue::extract_cue_callback_token(&callback_url, Some(&nonce))?;
      return self.apply_cue_token_and_verify(app, &uuid, &token).await;
    }

    #[cfg(target_os = "android")]
    {
      let (tx, rx) = tokio::sync::oneshot::channel();
      {
        let mut state = self.cue_login_state.lock().unwrap();
        state.nonces.insert(nonce.clone(), (uuid.clone(), Some(tx)));
        state.latest_uuid = Some(uuid.clone());
      }
      let auth_url = format!(
        "https://cue.im/login?from=desktop&type=signIn&desktopAgents=1&nonce={nonce}&redirectUrl=https%3A%2F%2Fcue.im%2Flogin-success%3FdesktopAgents%3D1%26agentsScheme%3Dcue%26nonce%3D{nonce}"
      );
      {
        let mut locked = self.inner.lock().await;
        locked.notice = None;
        let snap = Self::snapshot_from_locked(&locked);
        drop(locked);
        self.emit_snapshot(app, &snap);
      }
      if let Err(err) = platform::mobile::open_auth_tab(app, &auth_url).await {
        let mut state = self.cue_login_state.lock().unwrap();
        state.nonces.remove(&nonce);
        return Err(err);
      }
      return match tokio::time::timeout(std::time::Duration::from_secs(600), rx).await {
        Ok(Ok(res)) => res,
        Ok(Err(_)) => Err("Cue 登录回调等待被中断".to_string()),
        Err(_) => Err("Browser authorization wait exceeded 10 minutes; after logging in, please return to “Wasis” or paste the token".to_string()),
      };
    }

    #[cfg(not(any(target_os = "macos", windows, target_os = "ios", target_os = "android")))]
    {
      let _ = (app, nonce);
      Err("当前平台请点击「打开系统浏览器登录」，登录后粘贴 Token 或 Cookie".to_string())
    }
  }

  pub async fn import_cue_token_or_cookies(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
    raw_input: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    if let Some(tok) = crate::protocol_cue::extract_cue_token_from_input(raw_input) {
      return self.apply_cue_token_and_verify(app, &uuid, &tok).await;
    }

    let key = AccountKey {
      provider_id: ProviderId::cue(),
      uuid: uuid.clone(),
    };
    let spec = resolve_provider(&ProviderId::cue()).ok_or_else(|| "未找到 Cue 配置".to_string())?;
    let specs = platform::parse_imported_cookies(
      raw_input,
      "cue.im",
      &spec.allowed_hosts,
      (now_ms() / 1000) as i64,
    )?;
    let token = specs
      .iter()
      .find(|c| {
        c.name.eq_ignore_ascii_case("cue_session_id")
          || c.name.eq_ignore_ascii_case("session_id")
      })
      .map(|c| c.value.clone())
      .filter(|s| !s.trim().is_empty())
      .ok_or_else(|| "未在导入内容中找到 Cue 的 cue_session_id / session_id".to_string())?;

    let (proxy_raw, profile_dir) = {
      let locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .ok_or_else(|| "未找到对应的 Cue 账号".to_string())?;
      (
        acc.proxy_url.clone().unwrap_or_default(),
        locked.app_data_dir.join("profiles").join(&key.uuid),
      )
    };
    let entry_url = Url::parse("https://cue.im/").map_err(|_| "Cue 入口地址无效".to_string())?;
    self
      .write_imported_cookies_to_store(app, &key, &entry_url, &proxy_raw, &profile_dir, &specs)
      .await?;
    self.apply_cue_token_and_verify(app, &uuid, &token).await
  }

  pub(crate) fn stop_cue_realtime_listener(&self, uuid: &str) {
    if let Ok(mut map) = self.cue_listeners.lock() {
      if let Some(tx) = map.remove(uuid) {
        let _ = tx.send(true);
      }
    }
  }

  async fn merge_cue_remote_messages(
    self: &Arc<Self>,
    app: &AppHandle,
    uuid: &str,
    cookie_header: Option<&str>,
    proxy_url: Option<&url::Url>,
    thread_url: Option<String>,
    remote_msgs: Vec<crate::protocol_cue::CueRemoteMessage>,
    latest_event_id: Option<String>,
    only_assistant_push: bool,
  ) {
    let has_attachments = remote_msgs.iter().any(|m| !m.attachments.is_empty());
    let media_client = if has_attachments {
      crate::protocol_client::build_protocol_http_client(proxy_url, 20).ok()
    } else {
      None
    };
    let mut prepared = Vec::with_capacity(remote_msgs.len());
    for m in remote_msgs {
      let media = if !m.attachments.is_empty() {
        if let (Some(c), Some(ck)) = (media_client.as_ref(), cookie_header) {
          crate::protocol_cue::convert_attachments_to_media(c, ck, &m.content, m.attachments.clone()).await
        } else {
          Vec::new()
        }
      } else {
        crate::protocol_client::extract_markdown_media(&m.content)
      };
      prepared.push((m, media));
    }

    let key = AccountKey {
      provider_id: ProviderId::cue(),
      uuid: uuid.to_string(),
    };
    let (snap_opt, notify_msg) = {
      let mut locked = self.inner.lock().await;
      let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
      else {
        return;
      };
      if acc.auth_state != AuthState::Authenticated {
        return;
      }
      if Self::is_active_cue_role_custom(acc) {
        return;
      }
      let alias = acc.alias.clone();

      let has_inflight = self
        .direct_inflight_cancels
        .lock()
        .map(|m| m.keys().any(|(p, u, _)| p.is_cue() && u == uuid))
        .unwrap_or(false);

      let pos = locked.store.cue_direct_chats.iter().position(|c| {
        c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id
          && c.account_uuid == uuid
      });
      let pos = match pos {
        Some(p) => p,
        None => {
          if prepared.is_empty() && thread_url.is_none() && latest_event_id.is_none() {
            return;
          }
          locked.store.cue_direct_chats.push(CueDirectChatRecord {
            provider_id: None,
            account_uuid: uuid.to_string(),
            thread_url: None,
            last_remote_event_id: None,
            active_topic_id: None,
            active_topic_title: None,
            archived_topics: Vec::new(),
            messages: Vec::new(),
          });
          locked.store.cue_direct_chats.len() - 1
        }
      };

      let mut dirty = false;
      let mut notify_msg: Option<(String, String)> = None;
      let chat = &mut locked.store.cue_direct_chats[pos];
      if let Some(tu) = thread_url.filter(|s| !s.trim().is_empty()) {
        if chat.thread_url.as_deref() != Some(tu.as_str()) {
          chat.thread_url = Some(tu);
          dirty = true;
        }
      }
      if !has_inflight {
        if let Some(eid) = latest_event_id.filter(|s| !s.trim().is_empty()) {
          if chat.last_remote_event_id.as_deref() != Some(eid.as_str()) {
            chat.last_remote_event_id = Some(eid);
            dirty = true;
          }
        }
      }

      if !has_inflight && !prepared.is_empty() {
        let local_empty = chat.messages.is_empty();
        let min_local_ts = chat
          .messages
          .iter()
          .map(|m| m.created_at_ms)
          .filter(|t| *t > 0)
          .min();
        let other_topic_remote_ids: HashSet<String> = chat
          .archived_topics
          .iter()
          .filter(|t| Some(t.id.as_str()) != chat.active_topic_id.as_deref())
          .flat_map(|t| t.messages.iter())
          .filter_map(|lm| lm.remote_id.clone())
          .collect();
        let total = prepared.len();
        let start_idx = if local_empty && total > 30 { total - 30 } else { 0 };
        let mut skip_custom_role_reply = false;

        for (m, media) in prepared.into_iter().skip(start_idx) {
          let clean_text = m.content.trim().to_string();
          if m.role == "user" {
            let is_custom_tag = clean_text.starts_with("[角色设定]")
              || clean_text.starts_with("[角色设定：")
              || other_topic_remote_ids.contains(&m.id);
            skip_custom_role_reply = is_custom_tag;
            if is_custom_tag {
              continue;
            }
          } else if m.role == "assistant"
            && (other_topic_remote_ids.contains(&m.id) || skip_custom_role_reply)
          {
            continue;
          }
          if only_assistant_push && m.role != "assistant" {
            continue;
          }
          if clean_text.is_empty() && media.is_empty() {
            continue;
          }

          if let Some(existing) = chat
            .messages
            .iter_mut()
            .find(|lm| lm.remote_id.as_deref() == Some(m.id.as_str()))
          {
            if existing.status == GroupReplyStatus::Done
              && !clean_text.is_empty()
              && clean_text != existing.content.trim()
              && clean_text.len() >= existing.content.trim().len()
            {
              existing.content = clean_text;
              if !media.is_empty() {
                existing.media = media;
              }
              dirty = true;
            }
            continue;
          }

          if let Some(min_ts) = min_local_ts {
            if m.created_at_ms > 0 && m.created_at_ms + 60_000 < min_ts {
              continue;
            }
          }

          let matched_local = chat.messages.iter_mut().find(|lm| {
            if lm.remote_id.is_some() || lm.role != m.role {
              return false;
            }
            if m.created_at_ms > 0 && lm.created_at_ms.abs_diff(m.created_at_ms) > 180_000 {
              return false;
            }
            let lt = lm.content.trim();
            if lt.is_empty() {
              return false;
            }
            lt == clean_text
              || (lt.len() >= 12 && (clean_text.starts_with(lt) || lt.starts_with(&clean_text)))
          });
          if let Some(lm) = matched_local {
            lm.remote_id = Some(m.id);
            if lm.status == GroupReplyStatus::Done && clean_text.len() > lm.content.trim().len() {
              lm.content = clean_text;
            }
            if !media.is_empty() && lm.media.is_empty() {
              lm.media = media;
            }
            dirty = true;
            continue;
          }

          if m.role == "assistant" {
            if let Some(err_idx) = chat.messages.iter().rposition(|lm| {
              lm.role == "assistant"
                && lm.remote_id.is_none()
                && lm.status == GroupReplyStatus::Error
            }) {
              let prev_user_ts = chat.messages[..err_idx]
                .iter()
                .rev()
                .find(|u| u.role == "user")
                .map(|u| u.created_at_ms)
                .unwrap_or(0);
              if m.created_at_ms == 0 || m.created_at_ms + 5_000 >= prev_user_ts {
                let preview = Self::format_notification_preview(&clean_text, !media.is_empty());
                if !clean_text.is_empty() || !media.is_empty() {
                  notify_msg = Some((format!("Cue · {alias}"), preview));
                }
                let target = &mut chat.messages[err_idx];
                target.status = GroupReplyStatus::Done;
                target.content = clean_text;
                target.error = None;
                target.stage_label = None;
                target.media = media;
                target.remote_id = Some(m.id);
                dirty = true;
                continue;
              }
            }
          }

          if only_assistant_push
            && m.role == "assistant"
            && (!clean_text.is_empty() || !media.is_empty())
          {
            let preview = Self::format_notification_preview(&clean_text, !media.is_empty());
            notify_msg = Some((format!("Cue · {alias}"), preview));
          }

          let created_at_ms = if m.created_at_ms > 0 { m.created_at_ms } else { now_ms() };
          chat.messages.push(GroupChatMessage {
            id: format!("cue-{}", m.id),
            role: m.role.clone(),
            sender: if m.role == "assistant" {
              Some(key.clone())
            } else {
              None
            },
            sender_name: if m.role == "assistant" {
              alias.clone()
            } else {
              "Saya".to_string()
            },
            content: clean_text,
            created_at_ms,
            status: GroupReplyStatus::Done,
            targets: if m.role == "user" {
              vec![key.clone()]
            } else {
              Vec::new()
            },
            error: None,
            stage_label: None,
            hop_depth: 0,
            auto_routed_channel: None,
            media,
            pending_approval: None,
            remote_id: Some(m.id),
          });
          dirty = true;
        }

        if dirty {
          chat.messages.sort_by_key(|m| m.created_at_ms);
          if chat.messages.len() > 80 {
            let excess = chat.messages.len() - 80;
            chat.messages.drain(..excess);
          }
        }
      }

      if !dirty {
        return;
      }
      if save_store_atomic(&locked.store_path, &locked.store).is_err() {
        return;
      }
      self.mark_store_dirty();
      (Some(Self::snapshot_from_locked(&locked)), notify_msg)
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
      if let Some((title, body)) = notify_msg {
        self
          .notify_ai_reply(
            app,
            "direct",
            title,
            body,
            Some("cue".to_string()),
            Some(uuid.to_string()),
            None,
          )
          .await;
      }
    }
  }

  pub async fn sync_cue_direct_messages(self: &Arc<Self>, app: &AppHandle, raw_uuid: &str) {
    let Some(uuid) = normalize_uuid(raw_uuid) else {
      return;
    };
    let key = AccountKey {
      provider_id: ProviderId::cue(),
      uuid: uuid.clone(),
    };
    let (proxy_url, bound_thread_url) = {
      let locked = self.inner.lock().await;
      let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
      else {
        return;
      };
      if acc.auth_state != AuthState::Authenticated {
        return;
      }
      if Self::is_active_cue_role_custom(acc) {
        return;
      }
      let proxy = Self::resolve_account_effective_proxy(&locked.store, acc).ok().flatten();
      let thread = locked
        .store
        .cue_direct_chats
        .iter()
        .find(|c| c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id && c.account_uuid == uuid)
        .and_then(|c| c.thread_url.clone());
      (proxy, thread)
    };
    let cookie_header = self.read_cue_cookie_header_for_key(app, &key).await.unwrap_or_default();
    if crate::protocol_cue::extract_cue_token(&cookie_header).is_none() {
      return;
    }
    match crate::protocol_cue::fetch_session_messages(
      proxy_url.as_ref(),
      &cookie_header,
      bound_thread_url.as_deref(),
    )
    .await
    {
      crate::protocol_client::ProtocolOutcome::Ok((_, thread_url, msgs, latest_id)) => {
        self
          .merge_cue_remote_messages(
            app,
            &uuid,
            Some(&cookie_header),
            proxy_url.as_ref(),
            Some(thread_url),
            msgs,
            latest_id,
            false,
          )
          .await;
      }
      crate::protocol_client::ProtocolOutcome::NeedsAuth(_) => {
        self.apply_logged_out_state(app, key, 0).await;
      }
      _ => {}
    }
  }

  pub(crate) fn ensure_cue_realtime_listener(self: &Arc<Self>, app: &AppHandle, uuid: String) {
    let cancel_rx = {
      let Ok(mut map) = self.cue_listeners.lock() else {
        return;
      };
      if let Some(existing) = map.get(&uuid) {
        if !existing.is_closed() && !*existing.borrow() {
          return;
        }
      }
      let (tx, rx) = tokio::sync::watch::channel(false);
      map.insert(uuid.clone(), tx);
      rx
    };

    let mgr = Arc::clone(self);
    let app_h = app.clone();
    tauri::async_runtime::spawn(async move {
      let backoffs = [3u64, 6, 15, 30];
      let mut fail_idx = 0usize;
      loop {
        if *cancel_rx.borrow() {
          break;
        }
        let key = AccountKey {
          provider_id: ProviderId::cue(),
          uuid: uuid.clone(),
        };
        let (proxy_url, timezone, bound_thread_url, last_remote_event_id) = {
          let locked = mgr.inner.lock().await;
          let Some(acc) = locked
            .store
            .accounts
            .iter()
            .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
          else {
            break;
          };
          if acc.auth_state != AuthState::Authenticated {
            break;
          }
          if Self::is_active_cue_role_custom(acc) {
            break;
          }
          let proxy = Self::resolve_account_effective_proxy(&locked.store, acc).ok().flatten();
          let tz = acc.timezone.clone().or_else(|| {
            acc.proxy_pool_id.as_deref().and_then(|pid| {
              locked
                .store
                .proxy_pools
                .iter()
                .find(|p| p.id == pid)
                .and_then(|p| p.timezone.clone())
            })
          });
          let chat = locked.store.cue_direct_chats.iter().find(|c| {
            c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id
              && c.account_uuid == uuid
          });
          (
            proxy,
            tz,
            chat.and_then(|c| c.thread_url.clone()),
            chat.and_then(|c| c.last_remote_event_id.clone()),
          )
        };

        let cookie_header = mgr.read_cue_cookie_header_for_key(&app_h, &key).await.unwrap_or_default();
        if crate::protocol_cue::extract_cue_token(&cookie_header).is_none() {
          break;
        }

        mgr.sync_cue_direct_messages(&app_h, &uuid).await;

        let (fresh_thread, fresh_last_id) = {
          let locked = mgr.inner.lock().await;
          let chat = locked.store.cue_direct_chats.iter().find(|c| {
            c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id
              && c.account_uuid == uuid
          });
          (
            chat.and_then(|c| c.thread_url.clone()).or(bound_thread_url),
            chat.and_then(|c| c.last_remote_event_id.clone()).or(last_remote_event_id),
          )
        };

        let (ev_tx, mut ev_rx) = tokio::sync::mpsc::unbounded_channel();
        let mgr_ev = Arc::clone(&mgr);
        let app_ev = app_h.clone();
        let uuid_ev = uuid.clone();
        let ck_ev = cookie_header.clone();
        let px_ev = proxy_url.clone();
        let fwd_task = tauri::async_runtime::spawn(async move {
          while let Some((t_url, latest_id, batch)) = ev_rx.recv().await {
            mgr_ev
              .merge_cue_remote_messages(
                &app_ev,
                &uuid_ev,
                Some(&ck_ev),
                px_ev.as_ref(),
                Some(t_url),
                batch,
                latest_id,
                true,
              )
              .await;
          }
        });

        let outcome = crate::protocol_cue::run_cue_session_listener(
          proxy_url.as_ref(),
          &cookie_header,
          timezone.as_deref(),
          fresh_thread.as_deref(),
          fresh_last_id.as_deref(),
          cancel_rx.clone(),
          ev_tx,
        )
        .await;
        let _ = fwd_task.await;

        match outcome {
          crate::protocol_cue::CueListenerOutcome::Stopped => break,
          crate::protocol_cue::CueListenerOutcome::NeedsAuth(_) => {
            mgr.apply_logged_out_state(&app_h, key, 0).await;
            break;
          }
          crate::protocol_cue::CueListenerOutcome::Disconnected(_) => {
            let secs = backoffs[fail_idx.min(backoffs.len() - 1)];
            fail_idx = fail_idx.saturating_add(1);
            let mut rx_wait = cancel_rx.clone();
            tokio::select! {
              _ = tokio::time::sleep(std::time::Duration::from_secs(secs)) => {}
              _ = rx_wait.changed() => {
                if *rx_wait.borrow() {
                  break;
                }
              }
            }
          }
        }
      }
      if let Ok(mut map) = mgr.cue_listeners.lock() {
        if map.get(&uuid).is_some_and(|tx| *tx.borrow()) {
          map.remove(&uuid);
        }
      }
    });
  }

  pub async fn refresh_cue_account_status(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: ProviderId::cue(),
      uuid: uuid.clone(),
    };
    let proxy_url = {
      let locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .ok_or_else(|| "未找到对应的 Cue 账号".to_string())?;
      Self::resolve_account_effective_proxy(&locked.store, acc)?
    };
    let cookie_header = self.read_cue_cookie_header_for_key(app, &key).await.unwrap_or_default();
    if cookie_header.trim().is_empty()
      || crate::protocol_cue::extract_cue_token(&cookie_header).is_none()
    {
      self.apply_logged_out_state(app, key, 0).await;
      return Ok(self.get_snapshot().await);
    }

    match crate::protocol_cue::check_session(proxy_url.as_ref(), &cookie_header).await {
      crate::protocol_client::ProtocolOutcome::Ok(identity) => {
        let resolved_id = identity.email.or(identity.name);
        let _ = self
          .apply_detected_metadata(
            app,
            key.clone(),
            0,
            resolved_id,
            None,
            identity.avatar,
            Some(identity.quota_text.unwrap_or_else(|| "协议已连接".to_string())),
            identity.quota_percent,
            identity.quota_detail,
          )
          .await;
        #[cfg(target_os = "macos")]
        self.refresh_account_cookie_expiry(app, key, true).await;
        #[cfg(not(target_os = "macos"))]
        let _ = &key;
        if let crate::protocol_client::ProtocolOutcome::Ok(remote_agents) =
          crate::protocol_cue::list_cue_agents(proxy_url.as_ref(), &cookie_header).await
        {
          self.apply_remote_cue_agents(app, &uuid, remote_agents).await;
        }
        self.ensure_cue_realtime_listener(app, uuid.clone());
        let mgr_sync = Arc::clone(self);
        let app_sync = app.clone();
        let uuid_sync = uuid.clone();
        tauri::async_runtime::spawn(async move {
          mgr_sync.sync_cue_direct_messages(&app_sync, &uuid_sync).await;
        });
      }
      crate::protocol_client::ProtocolOutcome::NeedsAuth(_) => {
        self.stop_cue_realtime_listener(&uuid);
        self.apply_logged_out_state(app, key, 0).await;
      }
      crate::protocol_client::ProtocolOutcome::FallbackWebView(err) => {
        let mut locked = self.inner.lock().await;
        locked.notice = Some(err);
        let snap = Self::snapshot_from_locked(&locked);
        drop(locked);
        self.emit_snapshot(app, &snap);
      }
      crate::protocol_client::ProtocolOutcome::NeedsApproval { .. } => {}
    }
    Ok(self.get_snapshot().await)
  }

  pub async fn logout_cue_account(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    self.clear_account_data(app, "cue", raw_uuid).await
  }

  fn merge_remote_cue_agents(
    existing: &[crate::storage::CueAgentProfile],
    remote: Vec<crate::storage::CueAgentProfile>,
  ) -> Vec<crate::storage::CueAgentProfile> {
    let mut merged = Vec::with_capacity(remote.len() + existing.len());
    for mut item in remote {
      if let Some(prev) = existing.iter().find(|e| e.agent_uid == item.agent_uid) {
        if item.role_prompt.is_none() {
          item.role_prompt = prev.role_prompt.clone();
        }
      }
      merged.push(item);
    }
    for custom in existing.iter().filter(|e| e.is_custom) {
      if !merged.iter().any(|m| m.agent_uid == custom.agent_uid) {
        merged.push(custom.clone());
      }
    }
    merged
  }

  fn is_active_cue_role_custom(acc: &AccountRecord) -> bool {
    acc
      .active_cue_agent_uid
      .as_deref()
      .and_then(|aid| acc.cue_agents.iter().find(|p| p.agent_uid == aid))
      .or_else(|| acc.cue_agents.first())
      .is_some_and(|p| p.is_custom)
  }

  fn format_cue_role_prompt(
    prof: &crate::storage::CueAgentProfile,
    content: &str,
  ) -> Option<String> {
    let rp = prof.role_prompt.as_deref().map(str::trim).unwrap_or("");
    if prof.is_custom {
      if rp.is_empty() {
        Some(format!(
          "[角色设定：{}]\n请严格以「{}」身份独立回答以下消息。\n\n[用户消息]\n{content}",
          prof.name, prof.name
        ))
      } else {
        Some(format!("[角色设定：{}]\n{rp}\n\n[用户消息]\n{content}", prof.name))
      }
    } else if !rp.is_empty() {
      Some(format!("[角色设定]\n{rp}\n\n[用户消息]\n{content}"))
    } else {
      None
    }
  }

  async fn apply_remote_cue_agents(
    &self,
    app: &AppHandle,
    uuid: &str,
    remote: Vec<crate::storage::CueAgentProfile>,
  ) {
    if remote.is_empty() {
      return;
    }
    let snap_opt = {
      let mut locked = self.inner.lock().await;
      let Some(acc) = locked
        .store
        .accounts
        .iter_mut()
        .find(|a| a.provider_id.is_cue() && a.uuid == uuid)
      else {
        return;
      };
      let next = Self::merge_remote_cue_agents(&acc.cue_agents, remote);
      let mut next_active = acc.active_cue_agent_uid.clone();
      if next_active
        .as_deref()
        .is_none_or(|aid| !next.iter().any(|p| p.agent_uid == aid))
      {
        next_active = next.first().map(|p| p.agent_uid.clone());
      }
      if acc.cue_agents == next && acc.active_cue_agent_uid == next_active {
        None
      } else {
        acc.cue_agents = next;
        acc.active_cue_agent_uid = next_active;
        let _ = save_store_atomic(&locked.store_path, &locked.store);
        self.mark_store_dirty();
        Some(Self::snapshot_from_locked(&locked))
      }
    };
    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
    }
  }

  pub async fn sync_cue_agents(
    &self,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: ProviderId::cue(),
      uuid: uuid.clone(),
    };
    let proxy_url = {
      let locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .ok_or_else(|| "未找到对应的 Cue 账号".to_string())?;
      Self::resolve_account_effective_proxy(&locked.store, acc)?
    };
    let cookie_header = self.read_cue_cookie_header_for_key(app, &key).await.unwrap_or_default();
    match crate::protocol_cue::list_cue_agents(proxy_url.as_ref(), &cookie_header).await {
      crate::protocol_client::ProtocolOutcome::Ok(remote) => {
        self.apply_remote_cue_agents(app, &uuid, remote).await;
        let snap = {
          let mut locked = self.inner.lock().await;
          let count = locked
            .store
            .accounts
            .iter()
            .find(|a| a.provider_id.is_cue() && a.uuid == uuid)
            .map(|a| a.cue_agents.len())
            .unwrap_or(0);
          locked.notice = Some(format!("Synced the Cue agent/role list ({count} total)"));
          Self::snapshot_from_locked(&locked)
        };
        self.emit_snapshot(app, &snap);
        Ok(snap)
      }
      crate::protocol_client::ProtocolOutcome::NeedsAuth(m) => {
        self.apply_logged_out_state(app, key, 0).await;
        Err(m)
      }
      crate::protocol_client::ProtocolOutcome::FallbackWebView(m) => Err(m),
      crate::protocol_client::ProtocolOutcome::NeedsApproval { .. } => {
        Err("Cue 需要授权确认".to_string())
      }
    }
  }

  pub async fn select_cue_agent(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
    raw_agent_uid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let agent_uid = raw_agent_uid.trim().to_string();
    if agent_uid.is_empty() {
      return Err("无效的 Cue Agent 标识".to_string());
    }
    self.stop_cue_realtime_listener(&uuid);

    let (is_custom_target, snap) = {
      let mut locked = self.inner.lock().await;
      let acc_idx = locked
        .store
        .accounts
        .iter()
        .position(|a| a.provider_id.is_cue() && a.uuid == uuid)
        .ok_or_else(|| "未找到对应的 Cue 账号".to_string())?;
      let target_agent = locked.store.accounts[acc_idx]
        .cue_agents
        .iter()
        .find(|p| p.agent_uid == agent_uid)
        .cloned()
        .ok_or_else(|| "未找到目标 Cue Agent / 角色".to_string())?;

      locked.store.accounts[acc_idx].active_cue_agent_uid = Some(target_agent.agent_uid.clone());

      let chat_pos = locked
        .store
        .cue_direct_chats
        .iter()
        .position(|c| {
          c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &ProviderId::cue()
            && c.account_uuid == uuid
        })
        .unwrap_or_else(|| {
          locked.store.cue_direct_chats.push(CueDirectChatRecord {
            provider_id: None,
            account_uuid: uuid.clone(),
            thread_url: None,
            last_remote_event_id: None,
            active_topic_id: None,
            active_topic_title: None,
            archived_topics: Vec::new(),
            messages: Vec::new(),
          });
          locked.store.cue_direct_chats.len() - 1
        });

      let target_topic_id = format!("cue-agent-{}", target_agent.agent_uid);
      let chat = &mut locked.store.cue_direct_chats[chat_pos];
      if chat.active_topic_id.as_deref() != Some(target_topic_id.as_str()) {
        Self::archive_current_direct_topic(chat);
        if let Some(pos) = chat.archived_topics.iter().position(|t| t.id == target_topic_id) {
          let restored = chat.archived_topics.remove(pos);
          chat.active_topic_id = Some(restored.id);
          chat.active_topic_title = Some(target_agent.name.clone());
          chat.thread_url = restored
            .thread_url
            .or_else(|| Some(format!("https://cue.im/chat/{}", target_agent.session_uid)));
          chat.last_remote_event_id = restored.last_remote_event_id;
          chat.messages = restored.messages;
        } else {
          chat.active_topic_id = Some(target_topic_id);
          chat.active_topic_title = Some(target_agent.name.clone());
          chat.thread_url = Some(format!("https://cue.im/chat/{}", target_agent.session_uid));
          chat.last_remote_event_id = None;
          chat.messages.clear();
        }
      } else if chat.thread_url.is_none() {
        chat.thread_url = Some(format!("https://cue.im/chat/{}", target_agent.session_uid));
      }

      save_store_atomic(&locked.store_path, &locked.store)?;
      self.mark_store_dirty();
      locked.notice = Some(format!("Switched Cue role: {}", target_agent.name));
      (target_agent.is_custom, Self::snapshot_from_locked(&locked))
    };

    if !is_custom_target {
      self.ensure_cue_realtime_listener(app, uuid.clone());
      let mgr_sync = Arc::clone(self);
      let app_sync = app.clone();
      tauri::async_runtime::spawn(async move {
        mgr_sync.sync_cue_direct_messages(&app_sync, &uuid).await;
      });
    }
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn save_cue_custom_role(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
    role_id: Option<&str>,
    raw_name: &str,
    raw_session_uid: Option<&str>,
    raw_role_prompt: Option<&str>,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let name: String = raw_name.trim().chars().take(48).collect();
    if name.is_empty() {
      return Err("角色名称不能为空".to_string());
    }
    let role_prompt = raw_role_prompt
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .map(|s| s.chars().take(2000).collect::<String>());
    let clean_role_id = role_id.map(str::trim).filter(|s| !s.is_empty());

    let resolved_agent_uid: String;
    let snap = {
      let mut locked = self.inner.lock().await;
      let fallback_session = locked
        .store
        .cue_direct_chats
        .iter()
        .find(|c| {
          c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &ProviderId::cue()
            && c.account_uuid == uuid
        })
        .and_then(|c| c.thread_url.as_deref())
        .and_then(crate::protocol_cue::extract_session_uid_from_url);

      let acc = locked
        .store
        .accounts
        .iter_mut()
        .find(|a| a.provider_id.is_cue() && a.uuid == uuid)
        .ok_or_else(|| "未找到对应的 Cue 账号".to_string())?;

      let target_uid = clean_role_id
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("custom-role-{}", Uuid::new_v4().simple()));
      resolved_agent_uid = target_uid.clone();

      let session_uid = raw_session_uid
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| crate::protocol_cue::extract_session_uid_from_url(s).or_else(|| Some(s.to_string())))
        .or_else(|| {
          acc.active_cue_agent_uid.as_deref().and_then(|aid| {
            acc.cue_agents
              .iter()
              .find(|p| p.agent_uid == aid)
              .map(|p| p.session_uid.clone())
          })
        })
        .or_else(|| acc.cue_agents.first().map(|p| p.session_uid.clone()))
        .or(fallback_session)
        .unwrap_or_default();

      if session_uid.is_empty() {
        return Err("请先同步 Cue Agent 或发送一条消息以绑定基础会话 ID".to_string());
      }

      if let Some(existing) = acc.cue_agents.iter_mut().find(|p| p.agent_uid == target_uid) {
        existing.name = name;
        existing.session_uid = session_uid;
        existing.role_prompt = role_prompt;
      } else {
        acc.cue_agents.push(crate::storage::CueAgentProfile {
          agent_uid: target_uid,
          session_uid,
          name,
          description: Some("自定义角色".to_string()),
          avatar_url: None,
          is_manus: false,
          is_custom: true,
          role_prompt,
        });
      }
      save_store_atomic(&locked.store_path, &locked.store)?;
      self.mark_store_dirty();
      Self::snapshot_from_locked(&locked)
    };
    let _ = snap;
    self.select_cue_agent(app, &uuid, &resolved_agent_uid).await
  }

  pub async fn delete_cue_custom_role(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
    raw_role_id: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let role_id = raw_role_id.trim();
    let deleted_topic_id = format!("cue-agent-{role_id}");
    let (next_active_to_select, snap) = {
      let mut locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter_mut()
        .find(|a| a.provider_id.is_cue() && a.uuid == uuid)
        .ok_or_else(|| "未找到对应的 Cue 账号".to_string())?;
      let was_active = acc.active_cue_agent_uid.as_deref() == Some(role_id);
      acc.cue_agents.retain(|p| !(p.is_custom && p.agent_uid == role_id));
      let next_active = if was_active {
        acc.active_cue_agent_uid = acc.cue_agents.first().map(|p| p.agent_uid.clone());
        acc.active_cue_agent_uid.clone()
      } else {
        None
      };
      if let Some(chat) = locked.store.cue_direct_chats.iter_mut().find(|c| {
        c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &ProviderId::cue()
          && c.account_uuid == uuid
      }) {
        chat.archived_topics.retain(|t| t.id != deleted_topic_id);
        if was_active && chat.active_topic_id.as_deref() == Some(deleted_topic_id.as_str()) {
          chat.active_topic_id = None;
          chat.active_topic_title = None;
          chat.last_remote_event_id = None;
          chat.messages.clear();
        }
      }
      save_store_atomic(&locked.store_path, &locked.store)?;
      self.mark_store_dirty();
      (next_active, Self::snapshot_from_locked(&locked))
    };
    if let Some(next_uid) = next_active_to_select {
      return self.select_cue_agent(app, &uuid, &next_uid).await;
    }
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn start_xiaodou_qr_login(
    &self,
    raw_uuid: &str,
  ) -> Result<XiaodouQrStartResult, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let proxy_url = {
      let locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id.is_xiaodou() && a.uuid == uuid)
        .ok_or_else(|| "未找到对应的小豆账号".to_string())?;
      Self::resolve_account_effective_proxy(&locked.store, acc)?
    };
    let qr = crate::protocol_xiaodou::create_qr_login(proxy_url.as_ref()).await?;
    Ok(XiaodouQrStartResult {
      token: qr.token,
      qr_data_url: qr.qr_data_url,
      expire_time: qr.expire_time,
    })
  }

  pub async fn poll_xiaodou_qr_login(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
    token: &str,
  ) -> Result<XiaodouQrPollResult, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: ProviderId::xiaodou(),
      uuid: uuid.clone(),
    };
    let (proxy_url, proxy_raw, profile_dir) = {
      let locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id.is_xiaodou() && a.uuid == uuid)
        .ok_or_else(|| "未找到对应的小豆账号".to_string())?;
      let proxy_url = Self::resolve_account_effective_proxy(&locked.store, acc)?;
      (
        proxy_url,
        acc.proxy_url.clone().unwrap_or_default(),
        locked.app_data_dir.join("profiles").join(&uuid),
      )
    };
    match crate::protocol_xiaodou::poll_qr_login(proxy_url.as_ref(), token).await {
      crate::protocol_xiaodou::XiaodouQrPollOutcome::New => Ok(XiaodouQrPollResult {
        status: "new".to_string(),
        message: None,
        snapshot: None,
      }),
      crate::protocol_xiaodou::XiaodouQrPollOutcome::Scanned => Ok(XiaodouQrPollResult {
        status: "scanned".to_string(),
        message: None,
        snapshot: None,
      }),
      crate::protocol_xiaodou::XiaodouQrPollOutcome::Expired => Ok(XiaodouQrPollResult {
        status: "expired".to_string(),
        message: Some("二维码已过期，请刷新后重试".to_string()),
        snapshot: None,
      }),
      crate::protocol_xiaodou::XiaodouQrPollOutcome::Refused => Ok(XiaodouQrPollResult {
        status: "refused".to_string(),
        message: Some("已在手机端取消本次扫码登录".to_string()),
        snapshot: None,
      }),
      crate::protocol_xiaodou::XiaodouQrPollOutcome::Error(err) => Ok(XiaodouQrPollResult {
        status: "error".to_string(),
        message: Some(err),
        snapshot: None,
      }),
      crate::protocol_xiaodou::XiaodouQrPollOutcome::Confirmed { cookies } => {
        let cookie_hdr = cookies
          .iter()
          .map(|c| format!("{}={}", c.name, c.value))
          .collect::<Vec<_>>()
          .join("; ");
        if crate::protocol_xiaodou::extract_xiaodou_session(&cookie_hdr).is_none() {
          return Ok(XiaodouQrPollResult {
            status: "error".to_string(),
            message: Some("扫码已确认，但未获取到有效小豆会话 Cookie，请重试或粘贴 Cookie".to_string()),
            snapshot: None,
          });
        }
        let entry_url =
          Url::parse("https://www.doubao.com/").map_err(|_| "小豆地址无效".to_string())?;
        let win_cold_summary = self
          .write_imported_cookies_to_store(app, &key, &entry_url, &proxy_raw, &profile_dir, &cookies)
          .await?;
        #[cfg(desktop)]
        if let Some(summary) = win_cold_summary {
          self.apply_cookie_expiry_summary(app, &key, summary).await;
        }
        #[cfg(not(desktop))]
        let _ = win_cold_summary;
        let snap = self.refresh_lightweight_account_status(app, key, true).await?;
        Ok(XiaodouQrPollResult {
          status: "confirmed".to_string(),
          message: None,
          snapshot: Some(snap),
        })
      }
    }
  }

  pub async fn logout_xiaodou_account(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    if let Some(uuid) = normalize_uuid(raw_uuid) {
      let mut locked = self.inner.lock().await;
      locked.xiaodou_sms_pre_cookies.remove(&uuid);
    }
    self.clear_account_data(app, "xiaodou", raw_uuid).await
  }

  pub async fn send_xiaodou_sms_code(
    &self,
    raw_uuid: &str,
    mobile: &str,
  ) -> Result<XiaodouSmsSendResponse, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let proxy_url = {
      let locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id.is_xiaodou() && a.uuid == uuid)
        .ok_or_else(|| "未找到对应的小豆账号".to_string())?;
      Self::resolve_account_effective_proxy(&locked.store, acc)?
    };
    let sent = crate::protocol_xiaodou::send_sms_code(proxy_url.as_ref(), mobile).await?;
    {
      let mut locked = self.inner.lock().await;
      if sent.session_cookies.is_empty() {
        locked.xiaodou_sms_pre_cookies.remove(&uuid);
      } else {
        locked
          .xiaodou_sms_pre_cookies
          .insert(uuid, sent.session_cookies);
      }
    }
    Ok(XiaodouSmsSendResponse {
      retry_after_secs: sent.retry_after_secs,
      message: "验证码已发送，请查收短信".to_string(),
    })
  }

  pub async fn login_xiaodou_sms_code(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
    mobile: &str,
    code: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: ProviderId::xiaodou(),
      uuid: uuid.clone(),
    };
    let (proxy_url, proxy_raw, profile_dir, pre_cookies) = {
      let locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id.is_xiaodou() && a.uuid == uuid)
        .ok_or_else(|| "未找到对应的小豆账号".to_string())?;
      let proxy_url = Self::resolve_account_effective_proxy(&locked.store, acc)?;
      let pre = locked
        .xiaodou_sms_pre_cookies
        .get(&uuid)
        .cloned()
        .unwrap_or_default();
      (
        proxy_url,
        acc.proxy_url.clone().unwrap_or_default(),
        locked.app_data_dir.join("profiles").join(&uuid),
        pre,
      )
    };
    let res = crate::protocol_xiaodou::verify_sms_login(
      proxy_url.as_ref(),
      mobile,
      code,
      &pre_cookies,
    )
    .await?;
    {
      let mut locked = self.inner.lock().await;
      locked.xiaodou_sms_pre_cookies.remove(&uuid);
    }
    let entry_url =
      Url::parse("https://www.doubao.com/").map_err(|_| "小豆地址无效".to_string())?;
    let win_cold_summary = self
      .write_imported_cookies_to_store(
        app,
        &key,
        &entry_url,
        &proxy_raw,
        &profile_dir,
        &res.cookies,
      )
      .await?;
    #[cfg(desktop)]
    if let Some(summary) = win_cold_summary {
      self.apply_cookie_expiry_summary(app, &key, summary).await;
    }
    #[cfg(not(desktop))]
    let _ = win_cold_summary;
    self.refresh_lightweight_account_status(app, key, true).await
  }

  pub async fn open_xiaodou_sso_login(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let parsed_uuid = Uuid::parse_str(&uuid).map_err(|err| format!("非法 UUID: {err}"))?;
    let key = AccountKey {
      provider_id: ProviderId::xiaodou(),
      uuid: uuid.clone(),
    };
    let sso_url =
      Url::parse("https://accounts.doubao.com/").map_err(|_| "小豆认证地址无效".to_string())?;
    let spec = resolve_provider(&key.provider_id)
      .ok_or_else(|| "未找到对应的服务配置".to_string())?;

    let (proxy_url, timezone, profile_dir, account) = {
      let locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .ok_or_else(|| "未找到对应的小豆账号".to_string())?
        .clone();
      let proxy_url = Self::resolve_account_effective_proxy(&locked.store, &acc)?;
      let profile_dir = locked.app_data_dir.join("profiles").join(&uuid);
      (proxy_url, acc.timezone.clone(), profile_dir, acc)
    };

    #[cfg(desktop)]
    {
      let _ = account;
      let label = format!("xiaodou-sso-{uuid}");
      if let Some(existing) = app.get_webview_window(&label) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(self.get_snapshot().await);
      }
      let _ = std::fs::create_dir_all(&profile_dir);

      let spec_nav = spec.clone();
      let mut builder = tauri::WebviewWindowBuilder::new(
        app,
        &label,
        tauri::WebviewUrl::External(sso_url),
      )
      .title("小豆 · 手机号验证码登录")
      .inner_size(460.0, 660.0)
      .resizable(true)
      .center()
      .disable_drag_drop_handler()
      .on_navigation(move |nav_url| {
        matches!(
          classify_top_level_url(&spec_nav, nav_url, true),
          NavigationDecision::AllowBlank | NavigationDecision::AllowHttps
        )
      });

      if let Some(ref tz) = timezone {
        builder = builder.initialization_script(platform::build_timezone_override_init_js(tz));
      }

      #[cfg(target_os = "macos")]
      {
        let _ = &profile_dir;
        builder = builder
          .data_store_identifier(*parsed_uuid.as_bytes())
          .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15");
      }

      #[cfg(not(target_os = "macos"))]
      {
        let _ = &parsed_uuid;
        builder = builder.data_directory(profile_dir.clone());
      }

      #[cfg(windows)]
      if let Some(ref upstream) = proxy_url {
        let effective = crate::proxy_bridge::resolve_local_http_proxy(upstream)?;
        builder = if effective.port().is_some() {
          builder.proxy_url(effective)
        } else {
          builder.additional_browser_args(&platform::windows_proxy_browser_args(&effective))
        };
      }

      let popup = builder
        .build()
        .map_err(|err| format!("打开小豆官方认证窗口失败: {err}"))?;
      let _ = popup.show();
      let _ = popup.set_focus();

      #[cfg(target_os = "macos")]
      if let Some(wv) = app.get_webview(&label) {
        let _ = platform::configure_desktop_proxy(&wv, proxy_url.clone()).await;
      }

      #[cfg(not(target_os = "macos"))]
      let _ = &proxy_url;

      let mgr = Arc::clone(self);
      let app_bg = app.clone();
      let label_bg = label.clone();
      let key_bg = key.clone();
      tauri::async_runtime::spawn(async move {
        for _ in 0..500 {
          tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
          if app_bg.get_webview_window(&label_bg).is_none() {
            break;
          }
          #[cfg(windows)]
          let cookie_hdr_opt = if let Some(wv) = app_bg.get_webview(&label_bg) {
            if let Ok(doubao_url) = Url::parse("https://www.doubao.com/") {
              Self::read_windows_webview_cookies(wv, doubao_url)
                .await
                .ok()
                .map(|(h, _)| h)
            } else {
              None
            }
          } else {
            mgr.read_xiaodou_cookie_header_for_key(&app_bg, &key_bg).await.ok()
          };
          #[cfg(not(windows))]
          let cookie_hdr_opt = mgr.read_xiaodou_cookie_header_for_key(&app_bg, &key_bg).await.ok();

          if let Some(hdr) = cookie_hdr_opt {
            if crate::protocol_xiaodou::extract_xiaodou_session(&hdr).is_some() {
              if let Some(w) = app_bg.get_webview_window(&label_bg) {
                let _ = w.close();
              }
              tokio::time::sleep(std::time::Duration::from_millis(150)).await;
              let _ = mgr.refresh_lightweight_account_status(&app_bg, key_bg.clone(), true).await;
              break;
            }
          }
        }
      });

      return Ok(self.get_snapshot().await);
    }

    #[cfg(mobile)]
    {
      let _ = (parsed_uuid, profile_dir);
      let caps = crate::platform::mobile::check_capabilities(app).await?;
      if !caps.multi_profile_supported {
        return Err("当前设备系统 WebView 不支持独立会话隔离".to_string());
      }
      let expected_seq = self.current_seq.fetch_add(1, Ordering::SeqCst) + 1;
      let view_instance_id = self.view_counter.fetch_add(1, Ordering::SeqCst);
      {
        let mut locked = self.inner.lock().await;
        locked.active_slot = Some(ActiveSessionSlot {
          account_key: key.clone(),
          view_instance_id,
          switch_seq: expected_seq,
          committed: false,
        });
      }
      let timezone_init_script = timezone
        .as_deref()
        .map(platform::build_timezone_override_init_js);
      let resolved_mobile_proxy = proxy_url
        .as_ref()
        .and_then(|upstream| crate::proxy_bridge::resolve_local_http_proxy(upstream).ok())
        .map(|u| platform::format_account_proxy(&u));
      let payload = crate::platform::mobile::OpenMobileAccountPayload {
        provider_id: account.provider_id.as_str().to_string(),
        provider_name: spec.info.short_name,
        uuid: account.uuid.clone(),
        alias: account.alias.clone(),
        auto_alias: account.auto_alias,
        entry_url: sso_url.to_string(),
        allowed_hosts: spec.allowed_hosts,
        proxy_url: resolved_mobile_proxy,
        timezone,
        timezone_init_script,
        switch_seq: expected_seq,
        view_instance_id,
        is_cold_start: false,
      };
      if let Err(err) = crate::platform::mobile::open_account_session(app, payload).await {
        let mut locked = self.inner.lock().await;
        if locked
          .active_slot
          .as_ref()
          .is_some_and(|s| s.switch_seq == expected_seq && s.view_instance_id == view_instance_id)
        {
          locked.active_slot = None;
        }
        return Err(format!("打开小豆官方认证页失败: {err}"));
      }

      let mgr = Arc::clone(self);
      let app_bg = app.clone();
      let key_bg = key.clone();
      tauri::async_runtime::spawn(async move {
        for _ in 0..400 {
          tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
          let still_active = {
            let locked = mgr.inner.lock().await;
            locked.active_slot.as_ref().is_some_and(|s| {
              s.switch_seq == expected_seq && s.view_instance_id == view_instance_id
            })
          };
          if !still_active {
            break;
          }
          if let Ok(hdr) = mgr.read_xiaodou_cookie_header_for_key(&app_bg, &key_bg).await {
            if crate::protocol_xiaodou::extract_xiaodou_session(&hdr).is_some() {
              let _ = crate::platform::mobile::close_active_session(&app_bg, expected_seq).await;
              tokio::time::sleep(std::time::Duration::from_millis(150)).await;
              let _ = mgr.refresh_lightweight_account_status(&app_bg, key_bg.clone(), true).await;
              break;
            }
          }
        }
      });

      return Ok(self.get_snapshot().await);
    }

    #[cfg(not(any(desktop, mobile)))]
    {
      let _ = (app, parsed_uuid, sso_url, spec, proxy_url, timezone, profile_dir, account);
      Err("当前平台不支持打开小豆认证窗口".to_string())
    }
  }

  pub async fn check_xiaodou_login_status(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: ProviderId::xiaodou(),
      uuid,
    };
    self.refresh_lightweight_account_status(app, key, true).await
  }

  fn cancel_pending_dot_oauth_for_uuid(&self, uuid: &str) {
    let mut guard = self.dot_oauth_pending.lock().unwrap();
    if guard.as_ref().is_some_and(|p| p.uuid == uuid) {
      if let Some(mut pending) = guard.take() {
        if let Some(tx) = pending.cancel_tx.take() {
          let _ = tx.send(());
        }
      }
    }
  }

  fn take_all_pending_dot_oauth(&self) {
    let mut guard = self.dot_oauth_pending.lock().unwrap();
    if let Some(mut pending) = guard.take() {
      if let Some(tx) = pending.cancel_tx.take() {
        let _ = tx.send(());
      }
    }
  }

  async fn apply_dot_oauth_credentials(
    self: &Arc<Self>,
    app: &AppHandle,
    uuid: &str,
    creds: crate::protocol_dot::DotOAuthCredentials,
    notice_msg: &str,
  ) -> Result<ManagerSnapshot, String> {
    let key = AccountKey {
      provider_id: ProviderId::dot(),
      uuid: uuid.to_string(),
    };
    let (profile_dir, proxy_url, bound_thread_url) = {
      let locked = self.inner.lock().await;
      let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
      else {
        return Err("未找到对应的 ChatGPT Dot 账号".to_string());
      };
      let proxy_url = Self::resolve_account_effective_proxy(&locked.store, acc)
        .ok()
        .flatten();
      let bound_thread_url = locked
        .store
        .cue_direct_chats
        .iter()
        .find(|c| {
          c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id
            && c.account_uuid == uuid
        })
        .and_then(|c| c.thread_url.clone());
      (
        locked.app_data_dir.join("profiles").join(uuid),
        proxy_url,
        bound_thread_url,
      )
    };

    crate::protocol_dot::save_oauth_credentials(&profile_dir, &creds)?;
    let sess = creds.to_session_info();
    let (dot_avatar, dot_quota) = tokio::join!(
      crate::protocol_dot::fetch_dot_avatar_data_url(
        proxy_url.as_ref(),
        &sess,
        bound_thread_url.as_deref(),
      ),
      crate::protocol_dot::fetch_dot_quota(proxy_url.as_ref(), &sess),
    );
    let resolved_id = sess.email.or(sess.display_name);

    {
      let mut locked = self.inner.lock().await;
      if locked.dot_browser_waiting_uuid.as_deref() == Some(uuid) {
        locked.dot_browser_waiting_uuid = None;
        locked.dot_oauth_authorize_url = None;
      }
      if let Some(target) = locked
        .store
        .accounts
        .iter_mut()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
      {
        target.lightweight_chat = true;
      }
    }

    let _ = self
      .apply_detected_metadata(
        app,
        key,
        0,
        resolved_id,
        None,
        dot_avatar.or(sess.avatar_url),
        dot_quota.summary,
        dot_quota.remaining_percent,
        dot_quota.detail,
      )
      .await;

    let snap = {
      let mut locked = self.inner.lock().await;
      locked.notice = Some(notice_msg.to_string());
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  fn format_dot_oauth_callback_html(ok: bool, title: &str, detail: &str) -> String {
    let accent = if ok { "#10a37f" } else { "#ef4444" };
    let safe_title = title
      .replace('&', "&amp;")
      .replace('<', "&lt;")
      .replace('>', "&gt;");
    let safe_detail = detail
      .replace('&', "&amp;")
      .replace('<', "&lt;")
      .replace('>', "&gt;");
    format!(
      "<!doctype html><html><head><meta charset=\"utf-8\"><title>{safe_title}</title><style>body{{font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;background:#f8fafc;color:#0f172a;display:flex;align-items:center;justify-content:center;min-height:100vh;margin:0;padding:20px}}.card{{background:#fff;border:1px solid #e2e8f0;border-radius:14px;padding:24px 28px;max-width:420px;box-shadow:0 10px 30px rgba(15,23,42,.08);text-align:center}}.dot{{width:12px;height:12px;border-radius:999px;background:{accent};display:inline-block;margin-bottom:10px}}h1{{font-size:18px;margin:0 0 8px}}p{{font-size:13.5px;color:#475569;line-height:1.5;margin:0}}</style></head><body><div class=\"card\"><span class=\"dot\"></span><h1>{safe_title}</h1><p>{safe_detail}</p></div></body></html>"
    )
  }

  pub async fn start_dot_browser_login(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let proxy_url = {
      let locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id.is_dot() && a.uuid == uuid)
        .ok_or_else(|| "未找到对应的 ChatGPT Dot 账号".to_string())?;
      Self::resolve_account_effective_proxy(&locked.store, acc)?
    };

    self.take_all_pending_dot_oauth();

    let mut listener_opt: Option<(tokio::net::TcpListener, u16)> = None;
    let mut last_bind_err = String::new();
    for port in crate::protocol_dot::DOT_OAUTH_PORTS {
      match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(l) => {
          listener_opt = Some((l, port));
          break;
        }
        Err(e) => {
          last_bind_err = format!("127.0.0.1:{port}: {e}");
        }
      }
    }
    let (listener, port) = listener_opt.ok_or_else(|| {
      format!("无法监听本机 OAuth 回调端口 (1455/1457)，请先关闭占用端口的程序（如 Codex CLI）后重试：{last_bind_err}")
    })?;

    let redirect_uri = format!(
      "http://localhost:{port}{}",
      crate::protocol_dot::DOT_OAUTH_CALLBACK_PATH
    );
    let (code_verifier, code_challenge) = crate::protocol_dot::generate_pkce_pair();
    let oauth_state = crate::protocol_dot::generate_oauth_state();
    let auth_url =
      crate::protocol_dot::build_oauth_authorize_url(&redirect_uri, &code_challenge, &oauth_state);

    let (cancel_tx, mut cancel_rx) = tokio::sync::oneshot::channel::<()>();
    {
      let mut guard = self.dot_oauth_pending.lock().unwrap();
      *guard = Some(DotOAuthPending {
        uuid: uuid.clone(),
        state: oauth_state.clone(),
        code_verifier: code_verifier.clone(),
        redirect_uri: redirect_uri.clone(),
        auth_url: auth_url.clone(),
        cancel_tx: Some(cancel_tx),
      });
    }

    let snap = {
      let mut locked = self.inner.lock().await;
      locked.dot_browser_waiting_uuid = Some(uuid.clone());
      locked.dot_oauth_authorize_url = Some(auth_url.clone());
      locked.notice = None;
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);

    let mgr_task = Arc::clone(self);
    let app_task = app.clone();
    let uuid_task = uuid.clone();
    let expected_state = oauth_state.clone();
    let verifier_task = code_verifier.clone();
    let redirect_task = redirect_uri.clone();
    let proxy_task = proxy_url.clone();
    tauri::async_runtime::spawn(async move {
      use tokio::io::{AsyncReadExt, AsyncWriteExt};
      let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(600);
      loop {
        let accept_res = tokio::select! {
          _ = &mut cancel_rx => break,
          _ = tokio::time::sleep_until(deadline) => {
            {
              let mut guard = mgr_task.dot_oauth_pending.lock().unwrap();
              if guard.as_ref().is_some_and(|p| p.uuid == uuid_task && p.state == expected_state) {
                *guard = None;
              }
            }
            let mut locked = mgr_task.inner.lock().await;
            if locked.dot_browser_waiting_uuid.as_deref() == Some(uuid_task.as_str()) {
              locked.dot_browser_waiting_uuid = None;
              locked.dot_oauth_authorize_url = None;
              locked.notice = Some("OpenAI browser authorization timed out (10 minutes); you can click login again".to_string());
              let s = Self::snapshot_from_locked(&locked);
              drop(locked);
              mgr_task.emit_snapshot(&app_task, &s);
            }
            break;
          }
          res = listener.accept() => res,
        };
        let Ok((mut stream, _)) = accept_res else {
          break;
        };
        let mut buf = [0u8; 8192];
        let Ok(n) = stream.read(&mut buf).await else {
          continue;
        };
        if n == 0 {
          continue;
        }
        let req_text = String::from_utf8_lossy(&buf[..n]);
        let first_line = req_text.lines().next().unwrap_or("");
        let req_target = first_line.split_whitespace().nth(1).unwrap_or("/");
        let Ok(parsed_req) = Url::parse(&format!("http://localhost:{port}{req_target}")) else {
          let _ = stream
            .write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\nBad Request")
            .await;
          continue;
        };
        if parsed_req.path() != crate::protocol_dot::DOT_OAUTH_CALLBACK_PATH {
          let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n")
            .await;
          continue;
        }

        let mut code_opt: Option<String> = None;
        let mut state_opt: Option<String> = None;
        let mut err_opt: Option<String> = None;
        for (k, v) in parsed_req.query_pairs() {
          if k == "code" && !v.trim().is_empty() {
            code_opt = Some(v.trim().to_string());
          } else if k == "state" && !v.trim().is_empty() {
            state_opt = Some(v.trim().to_string());
          } else if (k == "error_description" || k == "error") && !v.trim().is_empty() {
            err_opt = Some(v.trim().to_string());
          }
        }

        if let Some(err_msg) = err_opt {
          let html = Self::format_dot_oauth_callback_html(
            false,
            "OpenAI 授权未完成",
            &err_msg,
          );
          let resp = format!(
            "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            html.len(),
            html
          );
          let _ = stream.write_all(resp.as_bytes()).await;
          let _ = stream.shutdown().await;
          let mut locked = mgr_task.inner.lock().await;
          if locked.dot_browser_waiting_uuid.as_deref() == Some(uuid_task.as_str()) {
            locked.dot_browser_waiting_uuid = None;
            locked.dot_oauth_authorize_url = None;
            locked.notice = Some(format!("OpenAI authorization failed: {err_msg}"));
            let s = Self::snapshot_from_locked(&locked);
            drop(locked);
            mgr_task.emit_snapshot(&app_task, &s);
          }
          break;
        }

        let state_ok = state_opt.as_deref() == Some(expected_state.as_str());
        let Some(code) = code_opt.filter(|_| state_ok) else {
          let html = Self::format_dot_oauth_callback_html(
            false,
            "授权校验失败",
            "Callback is missing the authorization code or state does not match; please return to “Wasis” and start login again.",
          );
          let resp = format!(
            "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            html.len(),
            html
          );
          let _ = stream.write_all(resp.as_bytes()).await;
          let _ = stream.shutdown().await;
          continue;
        };

        let exchange_res = crate::protocol_dot::exchange_oauth_code(
          proxy_task.as_ref(),
          &code,
          &verifier_task,
          &redirect_task,
        )
        .await;
        match exchange_res {
          Ok(creds) => {
            let html = Self::format_dot_oauth_callback_html(
              true,
              "授权成功，可关闭此标签页",
              "ChatGPT Dot credentials synced; please return to “Wasis” to continue the conversation.",
            );
            let resp = format!(
              "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
              html.len(),
              html
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
            {
              let mut guard = mgr_task.dot_oauth_pending.lock().unwrap();
              if guard.as_ref().is_some_and(|p| p.uuid == uuid_task && p.state == expected_state) {
                *guard = None;
              }
            }
            let _ = mgr_task
              .apply_dot_oauth_credentials(
                &app_task,
                &uuid_task,
                creds,
                "ChatGPT Dot 授权登录成功",
              )
              .await;
            break;
          }
          Err(err) => {
            let html = Self::format_dot_oauth_callback_html(
              false,
              "换取登录凭据失败",
              &err,
            );
            let resp = format!(
              "HTTP/1.1 502 Bad Gateway\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
              html.len(),
              html
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            let _ = stream.shutdown().await;
            let mut locked = mgr_task.inner.lock().await;
            if locked.dot_browser_waiting_uuid.as_deref() == Some(uuid_task.as_str()) {
              locked.dot_browser_waiting_uuid = None;
              locked.dot_oauth_authorize_url = None;
              locked.notice = Some(err);
              let s = Self::snapshot_from_locked(&locked);
              drop(locked);
              mgr_task.emit_snapshot(&app_task, &s);
            }
            break;
          }
        }
      }
    });

    #[cfg(desktop)]
    {
      let open_url = auth_url.clone();
      tokio::task::spawn_blocking(move || platform::open_external_browser(&open_url))
        .await
        .map_err(|e| format!("拉起系统浏览器失败: {e}"))??;
    }
    #[cfg(mobile)]
    {
      if let Err(err) = platform::mobile::open_external_url(app, &auth_url).await {
        return Err(err);
      }
    }

    Ok(self.get_snapshot().await)
  }

  pub async fn cancel_dot_browser_login(
    &self,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    self.cancel_pending_dot_oauth_for_uuid(&uuid);
    let snap = {
      let mut locked = self.inner.lock().await;
      if locked.dot_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
        locked.dot_browser_waiting_uuid = None;
        locked.dot_oauth_authorize_url = None;
      }
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn complete_dot_oauth_callback(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
    raw_input: &str,
  ) -> Result<ManagerSnapshot, String> {
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let proxy_url = {
      let locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id.is_dot() && a.uuid == uuid)
        .ok_or_else(|| "未找到对应的 ChatGPT Dot 账号".to_string())?;
      Self::resolve_account_effective_proxy(&locked.store, acc)?
    };
    let parsed = crate::protocol_dot::parse_manual_callback_input(raw_input)?;
    let creds = match parsed {
      crate::protocol_dot::DotManualCallbackInput::AccessToken(token) => {
        crate::protocol_dot::credentials_from_tokens(token, None, None, None)
      }
      crate::protocol_dot::DotManualCallbackInput::AuthCode { code, state } => {
        let pending = {
          let guard = self.dot_oauth_pending.lock().unwrap();
          guard
            .as_ref()
            .filter(|p| p.uuid == uuid)
            .map(|p| (p.state.clone(), p.code_verifier.clone(), p.redirect_uri.clone()))
        }
        .ok_or_else(|| "当前没有进行中的 OAuth 授权会话，请先点击「打开系统浏览器登录」".to_string())?;
        if let Some(ref st) = state {
          if st != &pending.0 {
            return Err("回调链接中的 state 与当前授权会话不匹配，请使用本次打开的链接".to_string());
          }
        }
        crate::protocol_dot::exchange_oauth_code(
          proxy_url.as_ref(),
          &code,
          &pending.1,
          &pending.2,
        )
        .await?
      }
    };
    self.cancel_pending_dot_oauth_for_uuid(&uuid);
    self
      .apply_dot_oauth_credentials(app, &uuid, creds, "已导入 ChatGPT Dot 授权凭据")
      .await
  }

  pub async fn logout_dot_account(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    if let Some(uuid) = normalize_uuid(raw_uuid) {
      self.cancel_pending_dot_oauth_for_uuid(&uuid);
    }
    self.clear_account_data(app, "dot", raw_uuid).await
  }

  fn uses_native_direct_stage(acc: &AccountRecord) -> bool {
    acc.provider_id.is_xiaodou()
      || acc.provider_id.is_dot()
      || (acc.auth_state == AuthState::Authenticated
        && (acc.provider_id.is_cue()
          || ((acc.provider_id.is_hark() || acc.provider_id.is_muse())
            && acc.lightweight_chat)))
  }

  async fn read_protocol_cookie_header_for_key(
    &self,
    app: &AppHandle,
    key: &AccountKey,
  ) -> Result<String, String> {
    if key.provider_id.is_cue() {
      return self.read_cue_cookie_header_for_key(app, key).await;
    }
    if key.provider_id.is_xiaodou() {
      return self.read_xiaodou_cookie_header_for_key(app, key).await;
    }
    let spec = resolve_provider(&key.provider_id).ok_or_else(|| "未找到对应的服务配置".to_string())?;
    #[cfg(target_os = "macos")]
    {
      let url = Url::parse(&spec.info.entry_url).map_err(|_| "服务入口地址无效".to_string())?;
      let parsed_uuid = Uuid::parse_str(&key.uuid).map_err(|_| "无效的账号 UUID".to_string())?;
      let (header, _) = platform::read_macos_cookies_for_url(app, parsed_uuid, url).await?;
      return Ok(header);
    }
    #[cfg(windows)]
    {
      let url = Url::parse(&spec.info.entry_url).map_err(|_| "服务入口地址无效".to_string())?;
      let (header, _) = self
        .read_windows_cookies_for_url(app, key, url)
        .await?;
      return Ok(header);
    }
    #[cfg(mobile)]
    {
      let urls = Self::collect_provider_cookie_urls(&spec)
        .into_iter()
        .map(|u| u.to_string())
        .collect::<Vec<_>>();
      let specs = platform::mobile::export_profile_cookies(app, &key.uuid, spec.allowed_hosts, urls).await?;
      return Ok(
        specs
          .into_iter()
          .filter(|c| !c.name.trim().is_empty())
          .map(|c| format!("{}={}", c.name.trim(), c.value))
          .collect::<Vec<_>>()
          .join("; "),
      );
    }
    #[cfg(not(any(target_os = "macos", windows, mobile)))]
    {
      let _ = (app, spec);
      Err("当前平台暂不支持协议 Cookie 读取".to_string())
    }
  }

  fn is_direct_thread_url(provider_id: &ProviderId, raw_url: &str) -> bool {
    let Ok(u) = Url::parse(raw_url.trim()) else {
      return false;
    };
    if u.scheme() != "https" {
      return false;
    }
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    let path = u.path();
    if provider_id.is_hark() {
      return (host == "app.hark.com" || host.ends_with(".hark.com"))
        && path.starts_with("/chat/")
        && path.len() > 6;
    }
    if provider_id.is_muse() {
      return (host == "muse.ai" || host.ends_with(".muse.ai"))
        && ((path.starts_with("/c/") && path.len() > 3)
          || (path.starts_with("/chat/") && path.len() > 6)
          || (path.starts_with("/hatch/") && path.len() > 7));
    }
    if provider_id.is_cue() {
      return (host == "cue.im"
        || host.ends_with(".cue.im")
        || host == "manus.im"
        || host.ends_with(".manus.im"))
        && ((path.starts_with("/app/") && path.len() > 5)
          || (path.starts_with("/task/") && path.len() > 6)
          || (path.starts_with("/chat/") && path.len() > 6));
    }
    if provider_id.is_xiaodou() {
      return (host == "doubao.com" || host.ends_with(".doubao.com"))
        && path.starts_with("/chat/")
        && path.len() > 6;
    }
    if provider_id.is_dot() {
      return (host == "chatgpt.com" || host.ends_with(".chatgpt.com"))
        && ((path.starts_with("/dots/") && path.len() > 6)
          || (path.starts_with("/c/") && path.len() > 3));
    }
    false
  }

  fn build_muse_direct_prompt(messages: &[GroupChatMessage], latest_user_content: &str) -> Option<String> {
    let history: Vec<String> = messages
      .iter()
      .rev()
      .filter(|m| m.status == GroupReplyStatus::Done && !m.content.trim().is_empty())
      .take(6)
      .collect::<Vec<_>>()
      .into_iter()
      .rev()
      .map(|m| {
        let speaker = if m.role == "user" { "用户" } else { "助手" };
        let snippet = m.content.trim().chars().take(600).collect::<String>();
        format!("{}: {}", speaker, snippet)
      })
      .collect();
    if history.is_empty() {
      None
    } else {
      Some(format!(
        "以下是同一会话中的近期上下文，请承接语境继续回复用户最新问题：\n{}\n\n用户最新问题：{}",
        history.join("\n"),
        latest_user_content
      ))
    }
  }

  pub async fn refresh_lightweight_account_status(
    self: &Arc<Self>,
    app: &AppHandle,
    key: AccountKey,
    emit_notice: bool,
  ) -> Result<ManagerSnapshot, String> {
    let (proxy_url, profile_dir, bound_thread_url) = {
      let locked = self.inner.lock().await;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .ok_or_else(|| "未找到对应的账号记录".to_string())?
        .clone();
      let bound_thread_url = locked
        .store
        .cue_direct_chats
        .iter()
        .find(|c| {
          c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id
            && c.account_uuid == key.uuid
        })
        .and_then(|c| c.thread_url.clone());
      (
        Self::resolve_account_effective_proxy(&locked.store, &acc)?,
        locked.app_data_dir.join("profiles").join(&key.uuid),
        bound_thread_url,
      )
    };
    let cookie_header = self
      .read_protocol_cookie_header_for_key(app, &key)
      .await
      .unwrap_or_default();

    if key.provider_id.is_hark() {
      match crate::protocol_hark::fetch_account_status(proxy_url.as_ref(), &cookie_header).await {
        crate::protocol_client::ProtocolOutcome::Ok(st) => {
          let resolved_id = st.email.or(st.name);
          let _ = self
            .apply_detected_metadata(
              app,
              key.clone(),
              0,
              resolved_id,
              None,
              None,
              st.quota_text,
              st.quota_percent,
              st.quota_detail,
            )
            .await;
          #[cfg(target_os = "macos")]
          self.refresh_account_cookie_expiry(app, key.clone(), emit_notice).await;
          let mut locked = self.inner.lock().await;
          if emit_notice {
            locked.notice = Some("Synced the Hark lightweight protocol status and quota".to_string());
          }
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          self.emit_snapshot(app, &snap);
          Ok(snap)
        }
        crate::protocol_client::ProtocolOutcome::NeedsAuth(msg) => {
          self.apply_logged_out_state(app, key, 0).await;
          let mut locked = self.inner.lock().await;
          if emit_notice {
            locked.notice = Some(msg);
          }
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          self.emit_snapshot(app, &snap);
          Ok(snap)
        }
        crate::protocol_client::ProtocolOutcome::FallbackWebView(err) => {
          let mut locked = self.inner.lock().await;
          if emit_notice {
            locked.notice = Some(err);
          }
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          self.emit_snapshot(app, &snap);
          Ok(snap)
        }
        crate::protocol_client::ProtocolOutcome::NeedsApproval { .. } => Ok(self.get_snapshot().await),
      }
    } else if key.provider_id.is_muse() {
      match crate::protocol_muse::fetch_account_status(proxy_url.as_ref(), &cookie_header).await {
        crate::protocol_client::ProtocolOutcome::Ok(st) => {
          let _ = self
            .apply_detected_metadata(
              app,
              key.clone(),
              0,
              None,
              None,
              None,
              st.quota_text,
              st.quota_percent,
              st.quota_detail,
            )
            .await;
          #[cfg(target_os = "macos")]
          self.refresh_account_cookie_expiry(app, key.clone(), emit_notice).await;
          let mut locked = self.inner.lock().await;
          if emit_notice {
            locked.notice = Some("Synced the Muse lightweight protocol status and quota".to_string());
          }
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          self.emit_snapshot(app, &snap);
          Ok(snap)
        }
        crate::protocol_client::ProtocolOutcome::NeedsAuth(msg) => {
          self.apply_logged_out_state(app, key, 0).await;
          let mut locked = self.inner.lock().await;
          if emit_notice {
            locked.notice = Some(msg);
          }
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          self.emit_snapshot(app, &snap);
          Ok(snap)
        }
        crate::protocol_client::ProtocolOutcome::FallbackWebView(err) => {
          let mut locked = self.inner.lock().await;
          if emit_notice {
            locked.notice = Some(err);
          }
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          self.emit_snapshot(app, &snap);
          Ok(snap)
        }
        crate::protocol_client::ProtocolOutcome::NeedsApproval { .. } => Ok(self.get_snapshot().await),
      }
    } else if key.provider_id.is_xiaodou() {
      match crate::protocol_xiaodou::fetch_account_status(proxy_url.as_ref(), &cookie_header).await {
        crate::protocol_client::ProtocolOutcome::Ok(st) => {
          let resolved_id = st.name.or(st.mobile);
          let _ = self
            .apply_detected_metadata(
              app,
              key.clone(),
              0,
              resolved_id,
              None,
              st.avatar_url,
              st.quota_text,
              st.quota_percent,
              st.quota_detail,
            )
            .await;
          #[cfg(target_os = "macos")]
          self.refresh_account_cookie_expiry(app, key.clone(), emit_notice).await;
          let mut locked = self.inner.lock().await;
          if emit_notice {
            locked.notice = Some("Synced the Xiaodou protocol status and quota".to_string());
          }
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          self.emit_snapshot(app, &snap);
          Ok(snap)
        }
        crate::protocol_client::ProtocolOutcome::NeedsAuth(msg) => {
          self.apply_logged_out_state(app, key, 0).await;
          let mut locked = self.inner.lock().await;
          if emit_notice {
            locked.notice = Some(msg);
          }
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          self.emit_snapshot(app, &snap);
          Ok(snap)
        }
        crate::protocol_client::ProtocolOutcome::FallbackWebView(err) => {
          let mut locked = self.inner.lock().await;
          if emit_notice {
            locked.notice = Some(err);
          }
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          self.emit_snapshot(app, &snap);
          Ok(snap)
        }
        crate::protocol_client::ProtocolOutcome::NeedsApproval { .. } => Ok(self.get_snapshot().await),
      }
    } else if key.provider_id.is_dot() {
      match crate::protocol_dot::resolve_session_info(
        &profile_dir,
        proxy_url.as_ref(),
        &cookie_header,
      )
      .await
      {
        crate::protocol_client::ProtocolOutcome::Ok(st) => {
          let (dot_avatar, dot_quota) = tokio::join!(
            crate::protocol_dot::fetch_dot_avatar_data_url(
              proxy_url.as_ref(),
              &st,
              bound_thread_url.as_deref(),
            ),
            crate::protocol_dot::fetch_dot_quota(proxy_url.as_ref(), &st),
          );
          let resolved_id = st.email.or(st.display_name);
          let _ = self
            .apply_detected_metadata(
              app,
              key.clone(),
              0,
              resolved_id,
              None,
              dot_avatar.or(st.avatar_url),
              dot_quota.summary,
              dot_quota.remaining_percent,
              dot_quota.detail,
            )
            .await;
          #[cfg(target_os = "macos")]
          self.refresh_account_cookie_expiry(app, key.clone(), emit_notice).await;
          let mut locked = self.inner.lock().await;
          if emit_notice {
            locked.notice = Some("Synced the ChatGPT Dot protocol status and quota".to_string());
          }
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          self.emit_snapshot(app, &snap);
          Ok(snap)
        }
        crate::protocol_client::ProtocolOutcome::NeedsAuth(msg) => {
          self.apply_logged_out_state(app, key, 0).await;
          let mut locked = self.inner.lock().await;
          if emit_notice {
            locked.notice = Some(msg);
          }
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          self.emit_snapshot(app, &snap);
          Ok(snap)
        }
        crate::protocol_client::ProtocolOutcome::FallbackWebView(err) => {
          let mut locked = self.inner.lock().await;
          if emit_notice {
            locked.notice = Some(err);
          }
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          self.emit_snapshot(app, &snap);
          Ok(snap)
        }
        crate::protocol_client::ProtocolOutcome::NeedsApproval { .. } => Ok(self.get_snapshot().await),
      }
    } else {
      self.refresh_cue_account_status(app, &key.uuid).await
    }
  }

  pub async fn set_account_lightweight_chat(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
    enabled: bool,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    if !provider_id.is_hark() && !provider_id.is_muse() && !provider_id.is_dot() {
      return Err("仅 Hark、Muse 与 Dot 账号支持切换原生轻量单聊模式".to_string());
    }
    let key = AccountKey {
      provider_id: provider_id.clone(),
      uuid: uuid.clone(),
    };
    let (is_active, is_authed, snap) = {
      let mut locked = self.inner.lock().await;
      let idx = locked
        .store
        .accounts
        .iter()
        .position(|a| a.provider_id == provider_id && a.uuid == uuid)
        .ok_or_else(|| "未找到对应的账号记录".to_string())?;
      let changed = locked.store.accounts[idx].lightweight_chat != enabled;
      let mut store_dirty = false;
      if changed {
        locked.store.accounts[idx].lightweight_chat = enabled;
        store_dirty = true;
      }
      let is_active = locked
        .active_slot
        .as_ref()
        .is_some_and(|s| s.account_key == key);
      let is_authed = locked.store.accounts[idx].auth_state == AuthState::Authenticated;
      let alias = locked.store.accounts[idx].alias.clone();
      if enabled {
        #[cfg(desktop)]
        {
          if let Some(entry) = locked.warm_pool.remove(&key) {
            if let Some(wv) = app.get_webview(&entry.webview_label) {
              if let Ok(cur_url) = wv.url() {
                if Self::is_direct_thread_url(&provider_id, cur_url.as_str()) {
                  let url_str = cur_url.to_string();
                  if let Some(chat) = locked.store.cue_direct_chats.iter_mut().find(|c| {
                    c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &provider_id
                      && c.account_uuid == uuid
                  }) {
                    if chat.thread_url.as_deref() != Some(url_str.as_str()) {
                      chat.thread_url = Some(url_str);
                      store_dirty = true;
                    }
                  } else {
                    locked.store.cue_direct_chats.push(CueDirectChatRecord {
                      provider_id: Some(provider_id.clone()),
                      account_uuid: uuid.clone(),
                      thread_url: Some(url_str),
                      last_remote_event_id: None,
                      active_topic_id: None,
                      active_topic_title: None,
                      archived_topics: Vec::new(),
                      messages: Vec::new(),
                    });
                    store_dirty = true;
                  }
                }
              }
            }
            Self::close_warm_entry(app, entry);
          }
          if is_active && is_authed {
            Self::apply_desktop_layout_locked(app, &locked);
          }
        }
        locked.pending_open_urls.remove(&key);
        if changed {
          locked.notice = Some(format!("Enabled native lightweight direct chat for “{}”; the web view has been released", alias));
        }
      } else {
        if let Some(thread_url) = locked
          .store
          .cue_direct_chats
          .iter()
          .find(|c| {
            c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &provider_id
              && c.account_uuid == uuid
          })
          .and_then(|c| c.thread_url.clone())
          .filter(|tu| Self::is_direct_thread_url(&provider_id, tu))
        {
          locked.pending_open_urls.insert(key.clone(), thread_url);
        }
        if changed {
          locked.notice = Some(format!("Switched “{}” back to web mode", alias));
        }
      }
      if store_dirty {
        save_store_atomic(&locked.store_path, &locked.store)?;
      }
      let snap = Self::snapshot_from_locked(&locked);
      (is_active, is_authed, snap)
    };
    self.emit_snapshot(app, &snap);
    if !enabled && is_active {
      return self.switch_account_internal(app, key, true).await;
    }
    if enabled && !is_authed {
      let _ = self.refresh_lightweight_account_status(app, key, false).await;
      return Ok(self.get_snapshot().await);
    }
    Ok(snap)
  }

  #[allow(clippy::too_many_arguments)]
  async fn update_direct_reply(
    self: &Arc<Self>,
    app: &AppHandle,
    provider_id: &ProviderId,
    account_uuid: &str,
    msg_id: &str,
    status: GroupReplyStatus,
    content: Option<String>,
    error: Option<Option<String>>,
    media: Option<Vec<GroupMediaAttachment>>,
    thread_url: Option<String>,
    pending_approval: Option<Option<DirectApprovalRequest>>,
    persist: bool,
  ) {
    let (snap, notify_info) = {
      let mut locked = self.inner.lock().await;
      let display_alias = locked
        .store
        .accounts
        .iter()
        .find(|a| &a.provider_id == provider_id && a.uuid == account_uuid)
        .map(|a| a.alias.clone())
        .or_else(|| {
          locked
            .store
            .external_agents
            .iter()
            .find(|e| provider_id.is_external() && e.id == account_uuid)
            .map(|e| e.name.clone())
        })
        .unwrap_or_else(|| account_uuid.chars().take(6).collect());
      let provider_label = resolve_provider(provider_id)
        .map(|s| s.info.short_name)
        .unwrap_or_else(|| {
          if provider_id.is_external() {
            "外部 Agent".to_string()
          } else {
            provider_id.as_str().to_string()
          }
        });
      let Some(chat) = locked.store.cue_direct_chats.iter_mut().find(|c| {
        c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == provider_id
          && c.account_uuid == account_uuid
      }) else {
        return;
      };
      if let Some(tu) = thread_url.filter(|s| !s.trim().is_empty()) {
        chat.thread_url = Some(tu);
      }
      let Some(msg) = chat.messages.iter_mut().find(|m| m.id == msg_id) else {
        return;
      };
      let prev_status = msg.status;
      msg.status = status;
      msg.stage_label = match status {
        GroupReplyStatus::Sending => Some("思考中…".to_string()),
        GroupReplyStatus::Streaming => Some("输入中…".to_string()),
        GroupReplyStatus::WaitingApproval => Some("等待授权…".to_string()),
        _ => None,
      };
      if let Some(txt) = content {
        msg.content = txt;
      }
      if let Some(err_opt) = error {
        msg.error = err_opt;
      }
      if let Some(items) = media {
        msg.media = items;
      }
      if let Some(ap_opt) = pending_approval {
        msg.pending_approval = ap_opt;
      }
      let has_content = !msg.content.trim().is_empty() || !msg.media.is_empty();
      let notify_info = if prev_status != GroupReplyStatus::Done
        && status == GroupReplyStatus::Done
        && msg.role == "assistant"
        && has_content
      {
        let preview = Self::format_notification_preview(&msg.content, !msg.media.is_empty());
        Some((format!("{provider_label} · {display_alias}"), preview))
      } else {
        None
      };
      if persist {
        let _ = save_store_atomic(&locked.store_path, &locked.store);
        if status == GroupReplyStatus::Done {
          self.mark_store_dirty();
        }
      }
      (Self::snapshot_from_locked(&locked), notify_info)
    };
    self.emit_snapshot(app, &snap);
    if let Some((title, body)) = notify_info {
      self
        .notify_ai_reply(
          app,
          "direct",
          title,
          body,
          Some(provider_id.as_str().to_string()),
          Some(account_uuid.to_string()),
          None,
        )
        .await;
    }
  }

  pub async fn send_cue_direct_message(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
    raw_content: &str,
  ) -> Result<ManagerSnapshot, String> {
    self.send_direct_message(app, "cue", raw_uuid, raw_content, None).await
  }

  pub async fn send_direct_message(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
    raw_content: &str,
    attachments: Option<Vec<crate::protocol_client::DirectUploadAttachment>>,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    if !provider_id.is_cue()
      && !provider_id.is_hark()
      && !provider_id.is_muse()
      && !provider_id.is_xiaodou()
      && !provider_id.is_dot()
      && !provider_id.is_external()
    {
      return Err("该服务暂不支持原生协议单聊".to_string());
    }
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let content = raw_content.trim().chars().take(20000).collect::<String>();
    let atts = attachments.unwrap_or_default();
    if atts.len() > 3 {
      return Err("单次最多附加 3 个文件".to_string());
    }
    let mut user_media = Vec::with_capacity(atts.len());
    for att in &atts {
      if att.data_base64.len() > 14_000_000 {
        return Err(format!("文件「{}」体积超过 10MB 限制", att.name));
      }
      let is_img = att.mime_type.trim().to_ascii_lowercase().starts_with("image/");
      if is_img && att.data_base64.len() <= 350_000 {
        user_media.push(GroupMediaAttachment {
          kind: "image".to_string(),
          url: format!("data:{};base64,{}", att.mime_type.trim(), att.data_base64.trim()),
          mime_type: Some(att.mime_type.clone()),
          name: Some(att.name.clone()),
        });
      } else {
        user_media.push(GroupMediaAttachment {
          kind: "file".to_string(),
          url: String::new(),
          mime_type: Some(att.mime_type.clone()),
          name: Some(att.name.clone()),
        });
      }
    }
    if content.is_empty() && atts.is_empty() {
      return Err("请输入要发送的消息内容".to_string());
    }

    let key = AccountKey {
      provider_id: provider_id.clone(),
      uuid: uuid.clone(),
    };
    let (proxy_url, timezone, external_agent, bound_thread_url, last_remote_event_id, context_prompt, user_msg_id, assistant_msg_id, snap) = {
      let mut locked = self.inner.lock().await;
      let (alias, proxy_url, timezone, external_agent, active_cue_agent) = if provider_id.is_external() {
        let ext = locked
          .store
          .external_agents
          .iter()
          .find(|e| e.account_key() == key)
          .ok_or_else(|| "未找到对应的 API / CLI 成员配置".to_string())?
          .clone();
        (ext.name.clone(), None, None, Some(ext), None)
      } else {
        let spec = resolve_provider(&provider_id)
          .ok_or_else(|| "未找到对应的服务配置".to_string())?;
        let acc = locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
          .ok_or_else(|| format!("未找到对应的 {} 账号", spec.info.short_name))?
          .clone();
        if acc.auth_state != AuthState::Authenticated {
          return Err(format!("请先完成该 {} 账号的登录授权", spec.info.short_name));
        }
        let proxy_url = Self::resolve_account_effective_proxy(&locked.store, &acc)?;
        let timezone = acc.timezone.clone().or_else(|| {
          acc.proxy_pool_id.as_deref().and_then(|pid| {
            locked
              .store
              .proxy_pools
              .iter()
              .find(|p| p.id == pid)
              .and_then(|p| p.timezone.clone())
          })
        });
        let cue_prof = if key.provider_id.is_cue() {
          acc.active_cue_agent_uid
            .as_deref()
            .and_then(|aid| acc.cue_agents.iter().find(|p| p.agent_uid == aid))
            .or_else(|| acc.cue_agents.first())
            .cloned()
        } else {
          None
        };
        (acc.alias, proxy_url, timezone, None, cue_prof)
      };

      let now = now_ms();
      let user_msg_id = Uuid::new_v4().hyphenated().to_string();
      let user_msg = GroupChatMessage {
        id: user_msg_id.clone(),
        role: "user".to_string(),
        sender: None,
        sender_name: "Saya".to_string(),
        content: content.clone(),
        created_at_ms: now,
        status: GroupReplyStatus::Done,
        targets: vec![key.clone()],
        error: None,
        stage_label: None,
        hop_depth: 0,
        auto_routed_channel: None,
        media: user_media,
        pending_approval: None,
        remote_id: None,
      };
      let assistant_id = Uuid::new_v4().hyphenated().to_string();
      let assistant_msg = GroupChatMessage {
        id: assistant_id.clone(),
        role: "assistant".to_string(),
        sender: Some(key.clone()),
        sender_name: alias,
        content: String::new(),
        created_at_ms: now.saturating_add(1),
        status: GroupReplyStatus::Sending,
        targets: Vec::new(),
        error: None,
        stage_label: Some("思考中…".to_string()),
        hop_depth: 0,
        auto_routed_channel: None,
        media: Vec::new(),
        pending_approval: None,
        remote_id: None,
      };

      let pos = locked
        .store
        .cue_direct_chats
        .iter()
        .position(|c| {
          c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id
            && c.account_uuid == uuid
        })
        .unwrap_or_else(|| {
          locked.store.cue_direct_chats.push(CueDirectChatRecord {
            provider_id: if key.provider_id.is_cue() {
              None
            } else {
              Some(key.provider_id.clone())
            },
            account_uuid: uuid.clone(),
            thread_url: None,
            last_remote_event_id: None,
            active_topic_id: None,
            active_topic_title: None,
            archived_topics: Vec::new(),
            messages: Vec::new(),
          });
          locked.store.cue_direct_chats.len() - 1
        });
      if key.provider_id.is_cue() {
        if let Some(ref prof) = active_cue_agent {
          let chat_ref = &mut locked.store.cue_direct_chats[pos];
          if chat_ref.thread_url.is_none() && !prof.session_uid.is_empty() {
            chat_ref.thread_url = Some(format!("https://cue.im/chat/{}", prof.session_uid));
          }
          if chat_ref.active_topic_id.is_none() {
            chat_ref.active_topic_id = Some(format!("cue-agent-{}", prof.agent_uid));
            chat_ref.active_topic_title = Some(prof.name.clone());
          }
        }
      }
      let bound_thread = locked.store.cue_direct_chats[pos].thread_url.clone();
      let last_remote_event_id = locked.store.cue_direct_chats[pos].last_remote_event_id.clone();
      let ctx_prompt = if key.provider_id.is_muse() || key.provider_id.is_external() {
        let base_p = if content.is_empty() && !atts.is_empty() {
          "请查看并处理我上传的附件。"
        } else {
          content.as_str()
        };
        Self::build_muse_direct_prompt(&locked.store.cue_direct_chats[pos].messages, base_p)
      } else if key.provider_id.is_cue() {
        active_cue_agent
          .as_ref()
          .and_then(|prof| Self::format_cue_role_prompt(prof, &content))
      } else {
        None
      };
      let msgs = &mut locked.store.cue_direct_chats[pos].messages;
      msgs.push(user_msg);
      msgs.push(assistant_msg);
      if msgs.len() > 80 {
        let excess = msgs.len() - 80;
        msgs.drain(..excess);
      }
      save_store_atomic(&locked.store_path, &locked.store)?;
      let snap = Self::snapshot_from_locked(&locked);
      (proxy_url, timezone, external_agent, bound_thread, last_remote_event_id, ctx_prompt, user_msg_id, assistant_id, snap)
    };
    self.emit_snapshot(app, &snap);
    self.dispatch_direct_turn(
      app,
      key,
      proxy_url,
      timezone,
      external_agent,
      content,
      atts,
      bound_thread_url,
      last_remote_event_id,
      context_prompt,
      Some(user_msg_id),
      assistant_msg_id,
    );

    Ok(snap)
  }

  #[allow(clippy::too_many_arguments)]
  fn dispatch_direct_turn(
    self: &Arc<Self>,
    app: &AppHandle,
    key: AccountKey,
    proxy_url: Option<Url>,
    timezone: Option<String>,
    external_agent: Option<ExternalAgentRecord>,
    content: String,
    attachments: Vec<crate::protocol_client::DirectUploadAttachment>,
    bound_thread_url: Option<String>,
    last_remote_event_id: Option<String>,
    context_prompt: Option<String>,
    user_msg_id: Option<String>,
    assistant_msg_id: String,
  ) {
    let (cancel_tx, mut cancel_rx) = tokio::sync::oneshot::channel::<()>();
    {
      if let Ok(mut map) = self.direct_inflight_cancels.lock() {
        map.insert((key.provider_id.clone(), key.uuid.clone(), assistant_msg_id.clone()), cancel_tx);
      }
    }

    let mgr = Arc::clone(self);
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
      let cancel_key = (key.provider_id.clone(), key.uuid.clone(), assistant_msg_id.clone());
      if let Some(ext) = external_agent {
        let (prog_tx, mut prog_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let mgr_prog = Arc::clone(&mgr);
        let app_prog = app_handle.clone();
        let pid_prog = key.provider_id.clone();
        let uuid_prog = key.uuid.clone();
        let mid_prog = assistant_msg_id.clone();
        let fwd_handle = tauri::async_runtime::spawn(async move {
          while let Some(partial) = prog_rx.recv().await {
            mgr_prog
              .update_direct_reply(
                &app_prog,
                &pid_prog,
                &uuid_prog,
                &mid_prog,
                GroupReplyStatus::Streaming,
                Some(partial),
                None,
                None,
                None,
                None,
                false,
              )
              .await;
          }
        });

        let prompt_to_send = context_prompt.unwrap_or(content);
        let ext_res = tokio::select! {
          _ = &mut cancel_rx => None,
          res = async {
            match ext.kind {
              ExternalAgentKind::OpenaiApi => {
                crate::group_transport::execute_openai_api_turn(
                  &ext,
                  "你是运行在多智能体管理台中的直连单聊助手，请使用清晰结构化的中文或用户语言直接回复。",
                  &prompt_to_send,
                  |partial| {
                    let _ = prog_tx.send(partial);
                  },
                )
                .await
              }
              ExternalAgentKind::LocalCli => {
                #[cfg(desktop)]
                {
                  crate::group_transport::execute_local_cli_turn(&ext, &prompt_to_send, |partial| {
                    let _ = prog_tx.send(partial);
                  })
                  .await
                }
                #[cfg(not(desktop))]
                {
                  let _ = &prog_tx;
                  Err("移动端暂不支持执行本地 CLI 成员".to_string())
                }
              }
            }
          } => Some(res),
        };
        drop(prog_tx);
        if let Ok(mut map) = mgr.direct_inflight_cancels.lock() {
          map.remove(&cancel_key);
        }
        if ext_res.is_none() {
          fwd_handle.abort();
          let _ = mgr.finalize_cancelled_direct_reply(&app_handle, &key, &assistant_msg_id).await;
          return;
        }
        let _ = fwd_handle.await;
        match ext_res.unwrap() {
          Ok(final_text) => {
            let media = crate::protocol_client::extract_markdown_media(&final_text);
            mgr
              .update_direct_reply(
                &app_handle,
                &key.provider_id,
                &key.uuid,
                &assistant_msg_id,
                GroupReplyStatus::Done,
                Some(final_text),
                Some(None),
                if media.is_empty() { None } else { Some(media) },
                None,
                Some(None),
                true,
              )
              .await;
          }
          Err(err_msg) => {
            mgr
              .update_direct_reply(
                &app_handle,
                &key.provider_id,
                &key.uuid,
                &assistant_msg_id,
                GroupReplyStatus::Error,
                None,
                Some(Some(err_msg)),
                None,
                None,
                Some(None),
                true,
              )
              .await;
          }
        }
        return;
      }

      let dot_profile_dir = {
        let locked = mgr.inner.lock().await;
        locked.app_data_dir.join("profiles").join(&key.uuid)
      };
      let cookie_header = mgr
        .read_protocol_cookie_header_for_key(&app_handle, &key)
        .await
        .unwrap_or_default();
      let has_dot_auth = key.provider_id.is_dot()
        && (crate::protocol_dot::has_oauth_credentials(&dot_profile_dir)
          || crate::protocol_dot::has_dot_auth_cookie(&cookie_header));
      let missing_auth = if key.provider_id.is_dot() {
        !has_dot_auth
      } else {
        cookie_header.trim().is_empty()
          || (key.provider_id.is_cue()
            && crate::protocol_cue::extract_cue_token(&cookie_header).is_none())
          || (key.provider_id.is_xiaodou()
            && crate::protocol_xiaodou::extract_xiaodou_session(&cookie_header).is_none())
      };
      if missing_auth {
        if let Ok(mut map) = mgr.direct_inflight_cancels.lock() {
          map.remove(&cancel_key);
        }
        let hint = if key.provider_id.is_cue() {
          "Missing Cue login credentials; please re-authorize".to_string()
        } else if key.provider_id.is_dot() {
          "Please click “Sign in with your browser” to complete OpenAI authorization".to_string()
        } else if key.provider_id.is_xiaodou() {
          "Missing Xiaodou (Doubao) login cookie; please switch back to web login or import cookies".to_string()
        } else {
          "No login cookie found; please switch back to the web view to refresh or log in again".to_string()
        };
        mgr
          .update_direct_reply(
            &app_handle,
            &key.provider_id,
            &key.uuid,
            &assistant_msg_id,
            GroupReplyStatus::NeedsAuth,
            None,
            Some(Some(hint)),
            None,
            None,
            Some(None),
            true,
          )
          .await;
        return;
      }

      let (prog_tx, mut prog_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
      let mgr_prog = Arc::clone(&mgr);
      let app_prog = app_handle.clone();
      let pid_prog = key.provider_id.clone();
      let uuid_prog = key.uuid.clone();
      let mid_prog = assistant_msg_id.clone();
      let fwd_handle = tauri::async_runtime::spawn(async move {
        let mut last_emit = std::time::Instant::now()
          .checked_sub(std::time::Duration::from_secs(1))
          .unwrap_or_else(std::time::Instant::now);
        let mut latest_text: Option<String> = None;
        while let Some(partial) = prog_rx.recv().await {
          latest_text = Some(partial);
          if last_emit.elapsed() >= std::time::Duration::from_millis(120) {
            if let Some(txt) = latest_text.take() {
              last_emit = std::time::Instant::now();
              mgr_prog
                .update_direct_reply(
                  &app_prog,
                  &pid_prog,
                  &uuid_prog,
                  &mid_prog,
                  GroupReplyStatus::Streaming,
                  Some(txt),
                  None,
                  None,
                  None,
                  None,
                  false,
                )
                .await;
            }
          }
        }
        if let Some(txt) = latest_text {
          mgr_prog
            .update_direct_reply(
              &app_prog,
              &pid_prog,
              &uuid_prog,
              &mid_prog,
              GroupReplyStatus::Streaming,
              Some(txt),
              None,
              None,
              None,
              None,
              false,
            )
            .await;
        }
      });

      let mut cue_meta: Option<(Option<String>, Option<String>, Option<String>)> = None;
      let outcome_opt = tokio::select! {
        _ = &mut cancel_rx => None,
        res = async {
          let initial_outcome = if key.provider_id.is_hark() {
            crate::protocol_hark::send_and_poll_reply(
              proxy_url.as_ref(),
              &cookie_header,
              timezone.as_deref(),
              &content,
              &attachments,
              bound_thread_url.as_deref(),
              Some(prog_tx.clone()),
            )
            .await
          } else if key.provider_id.is_muse() {
            let prompt_to_send = context_prompt.as_deref().unwrap_or(&content);
            crate::protocol_muse::send_and_stream_reply(
              proxy_url.as_ref(),
              &cookie_header,
              prompt_to_send,
              &attachments,
              Some(prog_tx.clone()),
            )
            .await
          } else if key.provider_id.is_xiaodou() {
            let clear_ctx = {
              let mut locked = mgr.inner.lock().await;
              locked.xiaodou_pending_clear.remove(&key)
            };
            crate::protocol_xiaodou::send_and_stream_reply(
              proxy_url.as_ref(),
              &cookie_header,
              &content,
              clear_ctx,
              Some(prog_tx.clone()),
            )
            .await
          } else if key.provider_id.is_dot() {
            crate::protocol_dot::send_and_stream_reply_with_profile(
              &dot_profile_dir,
              proxy_url.as_ref(),
              &cookie_header,
              &content,
              bound_thread_url.as_deref(),
              Some(prog_tx.clone()),
            )
            .await
          } else {
            let cue_prompt = context_prompt.as_deref().unwrap_or(&content);
            match crate::protocol_cue::send_and_stream_reply_with_meta(
              proxy_url.as_ref(),
              &cookie_header,
              timezone.as_deref(),
              cue_prompt,
              bound_thread_url.as_deref(),
              last_remote_event_id.as_deref(),
              Some(prog_tx.clone()),
            )
            .await
            {
              crate::protocol_client::ProtocolOutcome::Ok(res) => {
                cue_meta = Some((res.last_event_id, res.user_remote_id, res.assistant_remote_id));
                crate::protocol_client::ProtocolOutcome::Ok(res.reply)
              }
              crate::protocol_client::ProtocolOutcome::NeedsAuth(m) => {
                crate::protocol_client::ProtocolOutcome::NeedsAuth(m)
              }
              crate::protocol_client::ProtocolOutcome::FallbackWebView(m) => {
                crate::protocol_client::ProtocolOutcome::FallbackWebView(m)
              }
              crate::protocol_client::ProtocolOutcome::NeedsApproval {
                partial_text,
                thread_url,
                approval,
              } => crate::protocol_client::ProtocolOutcome::NeedsApproval {
                partial_text,
                thread_url,
                approval,
              },
            }
          };
          auto_resolve_protocol_approvals(
            &key.provider_id,
            proxy_url.as_ref(),
            &cookie_header,
            bound_thread_url.as_deref(),
            &mgr.auto_approve,
            true,
            initial_outcome,
            Some(prog_tx),
          )
          .await
        } => Some(res),
      };

      if let Ok(mut map) = mgr.direct_inflight_cancels.lock() {
        map.remove(&cancel_key);
      }
      if outcome_opt.is_none() {
        fwd_handle.abort();
        let _ = mgr.finalize_cancelled_direct_reply(&app_handle, &key, &assistant_msg_id).await;
        return;
      }
      let _ = fwd_handle.await;

      match outcome_opt.unwrap() {
        crate::protocol_client::ProtocolOutcome::Ok(reply) => {
          let media = if reply.media.is_empty() {
            None
          } else {
            Some(reply.media)
          };
          if let Some((last_ev_id, user_rid, asst_rid)) = cue_meta {
            let mut locked = mgr.inner.lock().await;
            if let Some(chat) = locked.store.cue_direct_chats.iter_mut().find(|c| {
              c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id
                && c.account_uuid == key.uuid
            }) {
              let in_active_topic = chat.messages.iter().any(|m| m.id == assistant_msg_id);
              if let Some(eid) = last_ev_id {
                if in_active_topic {
                  chat.last_remote_event_id = Some(eid);
                } else if let Some(topic) = chat
                  .archived_topics
                  .iter_mut()
                  .find(|t| t.messages.iter().any(|m| m.id == assistant_msg_id))
                {
                  topic.last_remote_event_id = Some(eid);
                }
              }
              if let Some(ref urid) = user_rid {
                if let Some(uid) = user_msg_id.as_deref() {
                  if let Some(um) = chat.messages.iter_mut().find(|m| m.id == uid) {
                    um.remote_id = Some(urid.clone());
                  } else {
                    for topic in &mut chat.archived_topics {
                      if let Some(um) = topic.messages.iter_mut().find(|m| m.id == uid) {
                        um.remote_id = Some(urid.clone());
                        break;
                      }
                    }
                  }
                }
              }
              if let Some(rid) = asst_rid {
                if let Some(m) = chat.messages.iter_mut().find(|m| m.id == assistant_msg_id) {
                  m.remote_id = Some(rid);
                } else {
                  for topic in &mut chat.archived_topics {
                    if let Some(m) = topic.messages.iter_mut().find(|m| m.id == assistant_msg_id) {
                      m.remote_id = Some(rid);
                      break;
                    }
                  }
                }
              }
            }
          }
          mgr
            .update_direct_reply(
              &app_handle,
              &key.provider_id,
              &key.uuid,
              &assistant_msg_id,
              GroupReplyStatus::Done,
              Some(reply.text),
              Some(None),
              media,
              reply.thread_url,
              Some(None),
              true,
            )
            .await;
          let mgr_q = Arc::clone(&mgr);
          let app_q = app_handle.clone();
          let key_q = key.clone();
          tauri::async_runtime::spawn(async move {
            if key_q.provider_id.is_cue() {
              let _ = mgr_q.refresh_cue_account_status(&app_q, &key_q.uuid).await;
            } else {
              let _ = mgr_q.refresh_lightweight_account_status(&app_q, key_q, false).await;
            }
          });
        }
        crate::protocol_client::ProtocolOutcome::NeedsAuth(msg) => {
          if key.provider_id.is_cue() {
            mgr.stop_cue_realtime_listener(&key.uuid);
          }
          mgr
            .update_direct_reply(
              &app_handle,
              &key.provider_id,
              &key.uuid,
              &assistant_msg_id,
              GroupReplyStatus::NeedsAuth,
              None,
              Some(Some(msg)),
              None,
              None,
              Some(None),
              true,
            )
            .await;
        }
        crate::protocol_client::ProtocolOutcome::NeedsApproval {
          partial_text,
          thread_url,
          approval,
        } => {
          let partial_opt = if partial_text.trim().is_empty() {
            None
          } else {
            Some(partial_text)
          };
          mgr
            .update_direct_reply(
              &app_handle,
              &key.provider_id,
              &key.uuid,
              &assistant_msg_id,
              GroupReplyStatus::WaitingApproval,
              partial_opt,
              Some(None),
              None,
              thread_url,
              Some(Some(approval)),
              true,
            )
            .await;
        }
        crate::protocol_client::ProtocolOutcome::FallbackWebView(msg) => {
          mgr
            .update_direct_reply(
              &app_handle,
              &key.provider_id,
              &key.uuid,
              &assistant_msg_id,
              GroupReplyStatus::Error,
              None,
              Some(Some(msg)),
              None,
              None,
              Some(None),
              true,
            )
            .await;
          if key.provider_id.is_cue() {
            let is_custom = {
              let locked = mgr.inner.lock().await;
              locked
                .store
                .accounts
                .iter()
                .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
                .is_some_and(Self::is_active_cue_role_custom)
            };
            if !is_custom {
              mgr.sync_cue_direct_messages(&app_handle, &key.uuid).await;
              mgr.ensure_cue_realtime_listener(&app_handle, key.uuid.clone());
            }
          }
        }
      }
    });
  }

  async fn finalize_cancelled_direct_reply(
    self: &Arc<Self>,
    app: &AppHandle,
    key: &AccountKey,
    msg_id: &str,
  ) -> ManagerSnapshot {
    let snap = {
      let mut locked = self.inner.lock().await;
      if let Some(chat) = locked.store.cue_direct_chats.iter_mut().find(|c| {
        c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id
          && c.account_uuid == key.uuid
      }) {
        if let Some(msg) = chat.messages.iter_mut().find(|m| m.id == msg_id) {
          if matches!(
            msg.status,
            GroupReplyStatus::Queued | GroupReplyStatus::Sending | GroupReplyStatus::Streaming
          ) {
            msg.stage_label = None;
            if msg.content.trim().is_empty() {
              msg.status = GroupReplyStatus::Error;
              msg.error = Some("已手动停止生成".to_string());
            } else {
              msg.status = GroupReplyStatus::Done;
              msg.error = None;
            }
            let _ = save_store_atomic(&locked.store_path, &locked.store);
          }
        }
      }
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    snap
  }

  pub async fn cancel_direct_message(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
    msg_id: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: provider_id.clone(),
      uuid: uuid.clone(),
    };
    if let Ok(mut map) = self.direct_inflight_cancels.lock() {
      if let Some(tx) = map.remove(&(provider_id, uuid, msg_id.to_string())) {
        let _ = tx.send(());
      }
    }
    Ok(self.finalize_cancelled_direct_reply(app, &key, msg_id).await)
  }

  pub async fn retry_direct_message(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
    msg_id: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    if !provider_id.is_cue()
      && !provider_id.is_hark()
      && !provider_id.is_muse()
      && !provider_id.is_xiaodou()
      && !provider_id.is_dot()
      && !provider_id.is_external()
    {
      return Err("该服务暂不支持原生协议单聊".to_string());
    }
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: provider_id.clone(),
      uuid: uuid.clone(),
    };
    let (proxy_url, timezone, external_agent, content, bound_thread_url, last_remote_event_id, context_prompt, retry_user_id, snap) = {
      let mut locked = self.inner.lock().await;
      let (proxy_url, timezone, external_agent) = if provider_id.is_external() {
        let ext = locked
          .store
          .external_agents
          .iter()
          .find(|e| e.account_key() == key)
          .ok_or_else(|| "未找到对应的 API / CLI 成员配置".to_string())?
          .clone();
        (None, None, Some(ext))
      } else {
        let spec = resolve_provider(&provider_id)
          .ok_or_else(|| "未找到对应的服务配置".to_string())?;
        let acc = locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
          .ok_or_else(|| format!("未找到对应的 {} 账号", spec.info.short_name))?
          .clone();
        if acc.auth_state != AuthState::Authenticated {
          return Err(format!("请先完成该 {} 账号的登录授权", spec.info.short_name));
        }
        let proxy_url = Self::resolve_account_effective_proxy(&locked.store, &acc)?;
        let timezone = acc.timezone.clone().or_else(|| {
          acc.proxy_pool_id.as_deref().and_then(|pid| {
            locked
              .store
              .proxy_pools
              .iter()
              .find(|p| p.id == pid)
              .and_then(|p| p.timezone.clone())
          })
        });
        (proxy_url, timezone, None)
      };
      let cue_role_prof = if key.provider_id.is_cue() {
        locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
          .and_then(|acc| {
            acc
              .active_cue_agent_uid
              .as_deref()
              .and_then(|aid| acc.cue_agents.iter().find(|p| p.agent_uid == aid))
              .or_else(|| acc.cue_agents.first())
              .cloned()
          })
      } else {
        None
      };
      let pos = locked
        .store
        .cue_direct_chats
        .iter()
        .position(|c| {
          c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id
            && c.account_uuid == uuid
        })
        .ok_or_else(|| "未找到对应的单聊会话记录".to_string())?;
      let msg_idx = locked.store.cue_direct_chats[pos]
        .messages
        .iter()
        .position(|m| m.id == msg_id && m.role == "assistant")
        .ok_or_else(|| "Reply message available for retry not found".to_string())?;
      if !matches!(
        locked.store.cue_direct_chats[pos].messages[msg_idx].status,
        GroupReplyStatus::Error | GroupReplyStatus::NeedsAuth
      ) {
        return Err("Retry is only supported for failed or authorization-pending messages".to_string());
      }
      let user_msg = locked.store.cue_direct_chats[pos].messages[..msg_idx]
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .ok_or_else(|| "找不到该回复对应的用户消息".to_string())?;
      let retry_user_id = user_msg.id.clone();
      let prompt = user_msg.content.trim().chars().take(20000).collect::<String>();
      if prompt.is_empty() {
        return Err("纯附件消息请重新选择附件发送".to_string());
      }
      let ctx_prompt = if key.provider_id.is_muse() || key.provider_id.is_external() {
        Self::build_muse_direct_prompt(&locked.store.cue_direct_chats[pos].messages[..msg_idx], &prompt)
      } else if key.provider_id.is_cue() {
        cue_role_prof
          .as_ref()
          .and_then(|prof| Self::format_cue_role_prompt(prof, &prompt))
      } else {
        None
      };
      let bound_thread = locked.store.cue_direct_chats[pos].thread_url.clone();
      let last_remote_event_id = locked.store.cue_direct_chats[pos].last_remote_event_id.clone();
      let target_msg = &mut locked.store.cue_direct_chats[pos].messages[msg_idx];
      target_msg.status = GroupReplyStatus::Sending;
      target_msg.content.clear();
      target_msg.error = None;
      target_msg.stage_label = Some("思考中…".to_string());
      target_msg.media.clear();
      target_msg.pending_approval = None;
      save_store_atomic(&locked.store_path, &locked.store)?;
      let snap = Self::snapshot_from_locked(&locked);
      (proxy_url, timezone, external_agent, prompt, bound_thread, last_remote_event_id, ctx_prompt, retry_user_id, snap)
    };
    self.emit_snapshot(app, &snap);
    self.dispatch_direct_turn(
      app,
      key,
      proxy_url,
      timezone,
      external_agent,
      content,
      Vec::new(),
      bound_thread_url,
      last_remote_event_id,
      context_prompt,
      Some(retry_user_id),
      msg_id.to_string(),
    );
    Ok(snap)
  }

  pub async fn resolve_direct_approval(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
    msg_id: &str,
    decision: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let clean_decision = decision.trim().to_string();
    if clean_decision.is_empty() {
      return Err("审批决策参数不能为空".to_string());
    }
    let key = AccountKey {
      provider_id: provider_id.clone(),
      uuid: uuid.clone(),
    };

    let (proxy_url, bound_thread_url, approval, base_text, snap) = {
      let mut locked = self.inner.lock().await;
      let spec = resolve_provider(&provider_id)
        .ok_or_else(|| "未找到对应的服务配置".to_string())?;
      let acc = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .ok_or_else(|| format!("未找到对应的 {} 账号", spec.info.short_name))?
        .clone();
      if acc.auth_state != AuthState::Authenticated {
        return Err(format!("请先完成该 {} 账号的登录授权", spec.info.short_name));
      }
      let proxy_url = Self::resolve_account_effective_proxy(&locked.store, &acc)?;
      let pos = locked
        .store
        .cue_direct_chats
        .iter()
        .position(|c| {
          c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &key.provider_id
            && c.account_uuid == uuid
        })
        .ok_or_else(|| "未找到对应的单聊会话记录".to_string())?;
      let bound_thread = locked.store.cue_direct_chats[pos].thread_url.clone();
      let msg_idx = locked.store.cue_direct_chats[pos]
        .messages
        .iter()
        .position(|m| m.id == msg_id && m.role == "assistant")
        .ok_or_else(|| "未找到对应的授权消息".to_string())?;
      let approval = locked.store.cue_direct_chats[pos].messages[msg_idx]
        .pending_approval
        .take()
        .ok_or_else(|| "当前消息没有待处理的授权请求".to_string())?;
      let base_text = locked.store.cue_direct_chats[pos].messages[msg_idx]
        .content
        .clone();
      let msg_mut = &mut locked.store.cue_direct_chats[pos].messages[msg_idx];
      msg_mut.status = GroupReplyStatus::Streaming;
      msg_mut.error = None;
      msg_mut.stage_label = Some(if clean_decision.to_ascii_lowercase().contains("deny") {
        "已拒绝，等待回复…".to_string()
      } else {
        "已授权，继续执行…".to_string()
      });
      save_store_atomic(&locked.store_path, &locked.store)?;
      let snap = Self::snapshot_from_locked(&locked);
      (proxy_url, bound_thread, approval, base_text, snap)
    };
    self.emit_snapshot(app, &snap);

    let (cancel_tx, mut cancel_rx) = tokio::sync::oneshot::channel::<()>();
    {
      if let Ok(mut map) = self.direct_inflight_cancels.lock() {
        map.insert((key.provider_id.clone(), key.uuid.clone(), msg_id.to_string()), cancel_tx);
      }
    }

    let mgr = Arc::clone(self);
    let app_handle = app.clone();
    let mid = msg_id.to_string();
    tauri::async_runtime::spawn(async move {
      let cancel_key = (key.provider_id.clone(), key.uuid.clone(), mid.clone());
      let cookie_header = mgr
        .read_protocol_cookie_header_for_key(&app_handle, &key)
        .await
        .unwrap_or_default();
      if cookie_header.trim().is_empty() {
        if let Ok(mut map) = mgr.direct_inflight_cancels.lock() {
          map.remove(&cancel_key);
        }
        mgr
          .update_direct_reply(
            &app_handle,
            &key.provider_id,
            &key.uuid,
            &mid,
            GroupReplyStatus::NeedsAuth,
            None,
            Some(Some("No login cookie found; please switch back to the web view to refresh or log in again".to_string())),
            None,
            None,
            Some(None),
            true,
          )
          .await;
        return;
      }

      let (prog_tx, mut prog_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
      let mgr_prog = Arc::clone(&mgr);
      let app_prog = app_handle.clone();
      let pid_prog = key.provider_id.clone();
      let uuid_prog = key.uuid.clone();
      let mid_prog = mid.clone();
      let base_prog = base_text.clone();
      let fwd_handle = tauri::async_runtime::spawn(async move {
        let mut last_emit = std::time::Instant::now()
          .checked_sub(std::time::Duration::from_secs(1))
          .unwrap_or_else(std::time::Instant::now);
        let mut latest_text: Option<String> = None;
        while let Some(partial) = prog_rx.recv().await {
          let merged = merge_protocol_reply_text(&base_prog, &partial);
          latest_text = Some(merged);
          if last_emit.elapsed() >= std::time::Duration::from_millis(120) {
            if let Some(txt) = latest_text.take() {
              last_emit = std::time::Instant::now();
              mgr_prog
                .update_direct_reply(
                  &app_prog,
                  &pid_prog,
                  &uuid_prog,
                  &mid_prog,
                  GroupReplyStatus::Streaming,
                  Some(txt),
                  None,
                  None,
                  None,
                  None,
                  false,
                )
                .await;
            }
          }
        }
        if let Some(txt) = latest_text {
          mgr_prog
            .update_direct_reply(
              &app_prog,
              &pid_prog,
              &uuid_prog,
              &mid_prog,
              GroupReplyStatus::Streaming,
              Some(txt),
              None,
              None,
              None,
              None,
              false,
            )
            .await;
        }
      });

      let outcome_opt = tokio::select! {
        _ = &mut cancel_rx => None,
        res = async {
          let initial_outcome = if key.provider_id.is_hark() {
            let cid = approval
              .conversation_id
              .as_deref()
              .filter(|s| !s.trim().is_empty())
              .map(ToString::to_string)
              .or_else(|| bound_thread_url.as_deref().and_then(crate::protocol_hark::parse_hark_cid_from_thread_url))
              .unwrap_or_default();
            let did = approval.dispatch_id.as_deref().unwrap_or("");
            crate::protocol_hark::resolve_approval_and_resume(
              proxy_url.as_ref(),
              &cookie_header,
              &cid,
              did,
              &approval.approval_id,
              &clean_decision,
              Some(prog_tx.clone()),
            )
            .await
          } else if key.provider_id.is_muse() {
            crate::protocol_muse::resolve_approval_and_resume(
              proxy_url.as_ref(),
              &cookie_header,
              &approval.approval_id,
              &clean_decision,
              approval.message_revision,
              approval.allow_always_scope.as_deref(),
              Some(prog_tx.clone()),
            )
            .await
          } else {
            crate::protocol_client::ProtocolOutcome::FallbackWebView("该服务暂不支持原地授权确认".to_string())
          };
          auto_resolve_protocol_approvals(
            &key.provider_id,
            proxy_url.as_ref(),
            &cookie_header,
            bound_thread_url.as_deref(),
            &mgr.auto_approve,
            !clean_decision.contains("deny"),
            initial_outcome,
            Some(prog_tx),
          )
          .await
        } => Some(res),
      };

      if let Ok(mut map) = mgr.direct_inflight_cancels.lock() {
        map.remove(&cancel_key);
      }
      if outcome_opt.is_none() {
        fwd_handle.abort();
        let _ = mgr.finalize_cancelled_direct_reply(&app_handle, &key, &mid).await;
        return;
      }
      let _ = fwd_handle.await;

      match outcome_opt.unwrap() {
        crate::protocol_client::ProtocolOutcome::Ok(reply) => {
          let final_text = merge_protocol_reply_text(&base_text, &reply.text);
          let media = if reply.media.is_empty() {
            None
          } else {
            Some(reply.media)
          };
          mgr
            .update_direct_reply(
              &app_handle,
              &key.provider_id,
              &key.uuid,
              &mid,
              GroupReplyStatus::Done,
              Some(final_text),
              Some(None),
              media,
              reply.thread_url,
              Some(None),
              true,
            )
            .await;
          let mgr_q = Arc::clone(&mgr);
          let app_q = app_handle.clone();
          let key_q = key.clone();
          tauri::async_runtime::spawn(async move {
            let _ = mgr_q.refresh_lightweight_account_status(&app_q, key_q, false).await;
          });
        }
        crate::protocol_client::ProtocolOutcome::NeedsAuth(msg) => {
          mgr
            .update_direct_reply(
              &app_handle,
              &key.provider_id,
              &key.uuid,
              &mid,
              GroupReplyStatus::NeedsAuth,
              None,
              Some(Some(msg)),
              None,
              None,
              Some(None),
              true,
            )
            .await;
        }
        crate::protocol_client::ProtocolOutcome::NeedsApproval {
          partial_text,
          thread_url,
          approval: next_ap,
        } => {
          let merged = merge_protocol_reply_text(&base_text, &partial_text);
          let partial_opt = if merged.trim().is_empty() {
            None
          } else {
            Some(merged)
          };
          mgr
            .update_direct_reply(
              &app_handle,
              &key.provider_id,
              &key.uuid,
              &mid,
              GroupReplyStatus::WaitingApproval,
              partial_opt,
              Some(None),
              None,
              thread_url,
              Some(Some(next_ap)),
              true,
            )
            .await;
        }
        crate::protocol_client::ProtocolOutcome::FallbackWebView(msg) => {
          mgr
            .update_direct_reply(
              &app_handle,
              &key.provider_id,
              &key.uuid,
              &mid,
              GroupReplyStatus::Error,
              None,
              Some(Some(msg)),
              None,
              None,
              Some(None),
              true,
            )
            .await;
        }
      }
    });

    Ok(snap)
  }

  pub async fn clear_cue_direct_chat(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    self.clear_direct_chat(app, "cue", raw_uuid).await
  }

  fn build_topic_title_from_messages(messages: &[crate::storage::GroupChatMessage]) -> String {
    let first_user = messages
      .iter()
      .find(|m| m.role == "user" && !m.content.trim().is_empty())
      .or_else(|| messages.iter().find(|m| !m.content.trim().is_empty()))
      .map(|m| m.content.split_whitespace().collect::<Vec<_>>().join(" "));
    match first_user {
      Some(txt) if !txt.trim().is_empty() => {
        let mut chars = txt.trim().chars();
        let head: String = chars.by_ref().take(24).collect();
        if chars.next().is_some() {
          format!("{head}…")
        } else {
          head
        }
      }
      _ => "历史话题".to_string(),
    }
  }

  fn archive_current_direct_topic(chat: &mut CueDirectChatRecord) {
    if chat.messages.is_empty() {
      return;
    }
    let topic_id = chat
      .active_topic_id
      .take()
      .filter(|s| !s.trim().is_empty())
      .unwrap_or_else(|| format!("topic-{}", Uuid::new_v4().simple()));
    let title = chat
      .active_topic_title
      .take()
      .filter(|s| !s.trim().is_empty())
      .unwrap_or_else(|| Self::build_topic_title_from_messages(&chat.messages));
    let archived = DirectChatTopic {
      id: topic_id.clone(),
      title,
      thread_url: chat.thread_url.take(),
      last_remote_event_id: chat.last_remote_event_id.take(),
      updated_at_ms: now_ms(),
      messages: std::mem::take(&mut chat.messages),
    };
    chat.archived_topics.retain(|t| t.id != topic_id);
    chat.archived_topics.insert(0, archived);
    if chat.archived_topics.len() > 30 {
      chat.archived_topics.truncate(30);
    }
  }

  pub async fn clear_direct_chat(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    if provider_id.is_cue() {
      self.stop_cue_realtime_listener(&uuid);
    }
    let snap = {
      let mut locked = self.inner.lock().await;
      let display_label = if provider_id.is_external() {
        locked
          .store
          .external_agents
          .iter()
          .find(|e| e.account_key() == AccountKey { provider_id: provider_id.clone(), uuid: uuid.clone() })
          .map(|e| e.name.clone())
          .unwrap_or_else(|| "API / CLI".to_string())
      } else {
        resolve_provider(&provider_id)
          .ok_or_else(|| "未找到对应的服务配置".to_string())?
          .info
          .short_name
      };
      if let Some(chat) = locked.store.cue_direct_chats.iter_mut().find(|c| {
        c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &provider_id
          && c.account_uuid == uuid
      }) {
        Self::archive_current_direct_topic(chat);
        chat.active_topic_id = Some(format!("topic-{}", Uuid::new_v4().simple()));
        chat.active_topic_title = None;
        chat.thread_url = None;
        chat.last_remote_event_id = None;
        chat.messages.clear();
      }
      if provider_id.is_xiaodou() {
        locked.xiaodou_pending_clear.insert(AccountKey {
          provider_id: provider_id.clone(),
          uuid: uuid.clone(),
        });
      }
      save_store_atomic(&locked.store_path, &locked.store)?;
      self.mark_store_dirty();
      locked.notice = Some(format!("Archived and started a new {} conversation", display_label));
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn switch_direct_chat_topic(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
    topic_id: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    if provider_id.is_cue() {
      self.stop_cue_realtime_listener(&uuid);
    }
    let snap = {
      let mut locked = self.inner.lock().await;
      let chat = locked
        .store
        .cue_direct_chats
        .iter_mut()
        .find(|c| {
          c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &provider_id
            && c.account_uuid == uuid
        })
        .ok_or_else(|| "未找到对应的直聊记录".to_string())?;
      let pos = chat
        .archived_topics
        .iter()
        .position(|t| t.id == topic_id)
        .ok_or_else(|| "未找到目标历史话题".to_string())?;
      let target = chat.archived_topics.remove(pos);
      Self::archive_current_direct_topic(chat);
      chat.active_topic_id = Some(target.id);
      chat.active_topic_title = Some(target.title.clone());
      chat.thread_url = target.thread_url;
      chat.last_remote_event_id = target.last_remote_event_id;
      chat.messages = target.messages;
      save_store_atomic(&locked.store_path, &locked.store)?;
      self.mark_store_dirty();
      locked.notice = Some(format!("Switched to topic: {}", target.title));
      Self::snapshot_from_locked(&locked)
    };
    if provider_id.is_cue() {
      self.ensure_cue_realtime_listener(app, uuid);
    }
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn delete_direct_chat_topic(
    &self,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
    topic_id: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let snap = {
      let mut locked = self.inner.lock().await;
      if let Some(chat) = locked.store.cue_direct_chats.iter_mut().find(|c| {
        c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &provider_id
          && c.account_uuid == uuid
      }) {
        if topic_id == "__current__" {
          chat.messages.clear();
          chat.thread_url = None;
          chat.last_remote_event_id = None;
          chat.active_topic_id = None;
          chat.active_topic_title = None;
        } else {
          chat.archived_topics.retain(|t| t.id != topic_id);
        }
        save_store_atomic(&locked.store_path, &locked.store)?;
        self.mark_store_dirty();
      }
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn add_custom_provider(
    &self,
    app: &AppHandle,
    raw_name: &str,
    raw_short_name: Option<&str>,
    raw_entry_url: &str,
    raw_allowed_hosts: Vec<String>,
  ) -> Result<ManagerSnapshot, String> {
    let name = raw_name.trim().chars().take(40).collect::<String>();
    if name.is_empty() {
      return Err("站点名称不能为空".to_string());
    }
    let parsed_url = Url::parse(raw_entry_url.trim())
      .map_err(|_| "请输入合法的 HTTPS 站点地址（例如 https://chatgpt.com/）".to_string())?;
    if parsed_url.scheme() != "https"
      || parsed_url.host_str().is_none_or(|h| h.trim().is_empty())
    {
      return Err("自定义站点仅支持 HTTPS 协议与有效域名".to_string());
    }
    let short_name = raw_short_name
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .map(|s| s.chars().take(16).collect::<String>())
      .unwrap_or_else(|| name.chars().take(12).collect());
    let mut allowed_hosts = Vec::new();
    for raw in raw_allowed_hosts {
      let clean = raw
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches('.')
        .split('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
      if !clean.is_empty() && !allowed_hosts.contains(&clean) {
        allowed_hosts.push(clean);
      }
    }
    let snap = {
      let mut locked = self.inner.lock().await;
      if locked.store.custom_providers.len() >= 30 {
        return Err("最多支持添加 30 个自定义站点".to_string());
      }
      let id = format!(
        "custom-{}",
        &Uuid::new_v4().simple().to_string()[..8]
      );
      locked.store.custom_providers.push(CustomProviderRecord {
        id: id.clone(),
        name: name.clone(),
        short_name,
        entry_url: parsed_url.to_string(),
        allowed_hosts,
        created_at_ms: now_ms(),
      });
      crate::providers::sync_custom_providers(&locked.store.custom_providers);
      save_store_atomic(&locked.store_path, &locked.store)?;
      self.mark_store_dirty();
      if let Some(pid) = ProviderId::parse(&id) {
        locked.selected_provider_id = pid;
      }
      locked.notice = Some(format!("Added custom isolated site “{name}”"));
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn delete_custom_provider(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider_id: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id =
      ProviderId::parse(raw_provider_id).filter(|p| p.is_custom()).ok_or_else(|| "无效的自定义站点标识".to_string())?;
    #[cfg(desktop)]
    let mut closed_keys = Vec::new();
    let snap = {
      let mut locked = self.inner.lock().await;
      let Some(pos) = locked
        .store
        .custom_providers
        .iter()
        .position(|p| p.id == provider_id.as_str())
      else {
        return Err("未找到目标自定义站点".to_string());
      };
      let removed = locked.store.custom_providers.remove(pos);
      let mut dropped_keys = Vec::new();
      locked.store.accounts.retain(|a| {
        if a.provider_id == provider_id {
          dropped_keys.push(AccountKey {
            provider_id: a.provider_id.clone(),
            uuid: a.uuid.clone(),
          });
          false
        } else {
          true
        }
      });
      for k in &dropped_keys {
        if !locked.store.pending_cleanup.contains(k) {
          locked.store.pending_cleanup.push(k.clone());
        }
        if locked.store.last_committed.as_ref() == Some(k) {
          locked.store.last_committed = None;
        }
        locked.account_page_errors.remove(k);
        locked.cookie_identity_hints.remove(k);
        #[cfg(desktop)]
        if let Some(entry) = locked.warm_pool.remove(k) {
          closed_keys.push((k.clone(), entry));
        }
      }
      for group in &mut locked.store.group_chats {
        group.members.retain(|m| m.provider_id != provider_id);
        group.member_roles.retain(|mr| mr.member.provider_id != provider_id);
        group.thread_bindings.retain(|tb| tb.member.provider_id != provider_id);
      }
      locked.last_active_per_provider.remove(&provider_id);
      if locked
        .active_slot
        .as_ref()
        .is_some_and(|s| s.account_key.provider_id == provider_id)
      {
        locked.active_slot = None;
      }
      if locked.selected_provider_id == provider_id {
        locked.selected_provider_id = ProviderId::muse();
      }
      crate::providers::sync_custom_providers(&locked.store.custom_providers);
      save_store_atomic(&locked.store_path, &locked.store)?;
      self.mark_store_dirty();
      #[cfg(desktop)]
      Self::apply_desktop_layout_locked(app, &locked);
      locked.notice = Some(format!("Deleted custom site “{}”", removed.name));
      Self::snapshot_from_locked(&locked)
    };
    #[cfg(desktop)]
    for (_, entry) in closed_keys {
      Self::close_warm_entry(app, entry);
    }
    self.retry_pending_cleanups(app).await;
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn export_chat_markdown(
    &self,
    app: &AppHandle,
    raw_filename: &str,
    content: &str,
  ) -> Result<ExportChatMarkdownResponse, String> {
    #[cfg(desktop)]
    let filename = {
      let mut cleaned = Self::sanitize_download_filename(raw_filename);
      if !cleaned.to_ascii_lowercase().ends_with(".md") {
        cleaned.push_str(".md");
      }
      cleaned
    };
    #[cfg(not(desktop))]
    let filename = {
      let trimmed = raw_filename.trim();
      if trimmed.is_empty() {
        "chat-export.md".to_string()
      } else if trimmed.to_ascii_lowercase().ends_with(".md") {
        trimmed.to_string()
      } else {
        format!("{trimmed}.md")
      }
    };

    #[cfg(desktop)]
    let (saved_path, download_id) = {
      let base_dir = app
        .path()
        .download_dir()
        .ok()
        .filter(|p| p.exists())
        .unwrap_or_else(|| app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from(".")));
      let mut dest = base_dir.join(&filename);
      if dest.exists() {
        let stem = dest.file_stem().and_then(|s| s.to_str()).unwrap_or("chat");
        dest = base_dir.join(format!("{stem}-{}.md", now_ms() / 1000));
      }
      if std::fs::write(&dest, content.as_bytes()).is_ok() {
        let id = self.download_counter.fetch_add(1, Ordering::SeqCst);
        self.record_recent_download(id, dest.clone());
        let saved_name = dest
          .file_name()
          .and_then(|s| s.to_str())
          .unwrap_or(&filename)
          .to_string();
        let mut locked = self.inner.lock().await;
        locked.notice = Some(format!("Exported the conversation history to the downloads folder: {saved_name}"));
        let snap = Self::snapshot_from_locked(&locked);
        drop(locked);
        self.emit_snapshot(app, &snap);
        (Some(dest.to_string_lossy().to_string()), Some(id))
      } else {
        (None, None)
      }
    };
    #[cfg(not(desktop))]
    let (saved_path, download_id) = {
      let _ = (app, content);
      (None, None)
    };

    Ok(ExportChatMarkdownResponse {
      filename,
      saved_path,
      download_id,
    })
  }

  pub async fn set_protocol_capture_enabled(
    self: &Arc<Self>,
    app: &AppHandle,
    enabled: bool,
  ) -> Result<ManagerSnapshot, String> {
    self.protocol_capture.store(enabled, Ordering::SeqCst);
    #[cfg(desktop)]
    let wv_labels: Vec<String> = {
      let mut locked = self.inner.lock().await;
      locked.protocol_capture_enabled = enabled;
      locked.notice = Some(if enabled {
        "已开启协议抓包诊断：请在账号页面触发一次授权点击或文件上传，再到设置中导出抓包".to_string()
      } else {
        "已关闭协议抓包诊断".to_string()
      });
      locked
        .warm_pool
        .values()
        .map(|e| e.webview_label.clone())
        .collect()
    };
    #[cfg(desktop)]
    {
      let flag = if enabled { "true" } else { "false" };
      let reset_part = if enabled {
        "if (typeof window.__maamProtoCaptureReset === 'function') window.__maamProtoCaptureReset();"
      } else {
        ""
      };
      let js = format!("(() => {{ try {{ window.__maamProtoCapture = {flag}; {reset_part} }} catch (_) {{}} }})()");
      for label in wv_labels {
        if let Some(wv) = app.get_webview(&label) {
          let _ = wv.eval(&js);
        }
      }
    }
    #[cfg(not(desktop))]
    {
      let _ = app;
      let mut locked = self.inner.lock().await;
      locked.protocol_capture_enabled = enabled;
    }
    let snap = self.get_snapshot().await;
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  pub async fn export_protocol_capture(
    &self,
    app: &AppHandle,
  ) -> Result<ExportProtocolCaptureResponse, String> {
    #[cfg(not(desktop))]
    {
      let _ = app;
      Err("协议抓包诊断导出仅支持桌面端".to_string())
    }
    #[cfg(desktop)]
    {
      let (app_data_dir, targets) = {
        let locked = self.inner.lock().await;
        let list = locked
          .warm_pool
          .values()
          .map(|e| {
            let alias = locked
              .store
              .accounts
              .iter()
              .find(|a| a.provider_id == e.account_key.provider_id && a.uuid == e.account_key.uuid)
              .map(|a| a.alias.clone())
              .unwrap_or_else(|| e.account_key.uuid.clone());
            (e.account_key.clone(), alias, e.webview_label.clone())
          })
          .collect::<Vec<_>>();
        (locked.app_data_dir.clone(), list)
      };

      for (_, _, label) in &targets {
        if let Some(wv) = app.get_webview(label) {
          let _ = wv.eval(
            "(() => { try { if (typeof window.__maamScanCaptureScripts === 'function') window.__maamScanCaptureScripts(); } catch (_) {} })()",
          );
        }
      }
      tokio::time::sleep(std::time::Duration::from_millis(1600)).await;

      let mut captured_views = Vec::new();
      let mut entry_count = 0usize;
      let mut script_hint_count = 0usize;
      for (key, alias, label) in targets {
        let Some(wv) = app.get_webview(&label) else {
          continue;
        };
        let (tx, rx) = tokio::sync::oneshot::channel::<String>();
        let tx_cell = Arc::new(std::sync::Mutex::new(Some(tx)));
        let tx_inner = Arc::clone(&tx_cell);
        let eval_script = r#"(() => {
          try {
            return JSON.stringify({
              url: location.href,
              logs: Array.isArray(window.__maamProtoCaptureLogs) ? window.__maamProtoCaptureLogs : [],
              scriptHints: Array.isArray(window.__maamProtoScriptHints) ? window.__maamProtoScriptHints : [],
              scripts: Array.isArray(window.__maamProtoScripts) ? window.__maamProtoScripts : [],
              scanDone: window.__maamProtoScanDone === true
            });
          } catch (e) {
            return JSON.stringify({ url: location.href, error: String(e), logs: [], scriptHints: [], scripts: [], scanDone: false });
          }
        })()"#;
        if wv
          .eval_with_callback(eval_script, move |raw| {
            if let Some(sender) = tx_inner.lock().unwrap().take() {
              let _ = sender.send(raw);
            }
          })
          .is_err()
        {
          continue;
        }
        let Ok(Ok(raw)) = tokio::time::timeout(std::time::Duration::from_millis(1500), rx).await else {
          continue;
        };
        let parsed = serde_json::from_str::<String>(&raw)
          .ok()
          .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
          .or_else(|| serde_json::from_str::<serde_json::Value>(&raw).ok())
          .unwrap_or_else(|| serde_json::json!({ "raw": raw }));
        entry_count += parsed
          .get("logs")
          .and_then(|v| v.as_array())
          .map(|a| a.len())
          .unwrap_or(0);
        script_hint_count += parsed
          .get("scriptHints")
          .and_then(|v| v.as_array())
          .map(|a| a.len())
          .unwrap_or(0);
        captured_views.push(serde_json::json!({
          "providerId": key.provider_id,
          "uuid": key.uuid,
          "alias": alias,
          "capture": parsed,
        }));
      }

      let report = serde_json::json!({
        "exportedAtMs": now_ms(),
        "viewCount": captured_views.len(),
        "entryCount": entry_count,
        "scriptHintCount": script_hint_count,
        "views": captured_views,
      });
      let pretty = serde_json::to_string_pretty(&report)
        .map_err(|e| format!("序列化抓包日志失败: {e}"))?;

      let app_data_file = app_data_dir.join("protocol-capture.json");
      std::fs::write(&app_data_file, pretty.as_bytes())
        .map_err(|e| format!("写入抓包日志失败: {e}"))?;

      let filename = format!("maam-protocol-capture-{}.json", now_ms() / 1000);
      let base_dir = app
        .path()
        .download_dir()
        .ok()
        .filter(|p| p.exists())
        .unwrap_or_else(|| app_data_dir.clone());
      let dl_dest = base_dir.join(&filename);
      let (saved_path, download_id) = if std::fs::write(&dl_dest, pretty.as_bytes()).is_ok() {
        let id = self.download_counter.fetch_add(1, Ordering::SeqCst);
        self.record_recent_download(id, dl_dest.clone());
        (Some(dl_dest.to_string_lossy().to_string()), Some(id))
      } else {
        (None, None)
      };

      let app_data_path = app_data_file.to_string_lossy().to_string();
      let mut locked = self.inner.lock().await;
      locked.notice = Some(format!(
        "已导出抓包诊断（{entry_count} 条请求/帧，{script_hint_count} 条脚本线索）：{app_data_path}"
      ));
      let snap = Self::snapshot_from_locked(&locked);
      drop(locked);
      self.emit_snapshot(app, &snap);

      Ok(ExportProtocolCaptureResponse {
        filename,
        saved_path,
        app_data_path,
        download_id,
        entry_count,
        script_hint_count,
      })
    }
  }

  pub async fn reload_account(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: provider_id.clone(),
      uuid: uuid.clone(),
    };

    #[cfg(desktop)]
    {
      let next_seq = self.current_seq.fetch_add(1, Ordering::SeqCst) + 1;
      let action = {
        let mut locked = self.inner.lock().await;
        let Some(acc) = locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id == provider_id && a.uuid == uuid)
          .cloned()
        else {
          return Err("未找到对应的账号记录".to_string());
        };
        let spec = resolve_provider(&provider_id)
          .ok_or_else(|| "未找到对应的服务配置".to_string())?;
        if !spec.info.enabled {
          return Err("该服务尚未开放应用内嵌".to_string());
        }
        if acc.provider_id.is_cue() && acc.auth_state == AuthState::Authenticated {
          drop(locked);
          return self.refresh_cue_account_status(app, &uuid).await;
        }
        if Self::uses_native_direct_stage(&acc) {
          drop(locked);
          return self.refresh_lightweight_account_status(app, key, true).await;
        }
        if locked.cue_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
          locked.cue_browser_waiting_uuid = None;
        }
        if locked.hark_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
          locked.hark_browser_waiting_uuid = None;
        }
        let was_active = locked
          .active_slot
          .as_ref()
          .is_some_and(|s| s.account_key == key);
        locked.account_page_errors.remove(&key);
        locked.prewarm_failed.remove(&key);
        if let Some(entry) = locked.warm_pool.remove(&key) {
          Self::close_warm_entry(app, entry);
        }
        if was_active {
          self.hide_foreground_slot(app, next_seq, &mut locked).await;
          let app_data_dir = locked.app_data_dir.clone();
          let vid = self.view_counter.fetch_add(1, Ordering::SeqCst);
          Some((acc, app_data_dir, vid))
        } else {
          Self::apply_desktop_layout_locked(app, &locked);
          None
        }
      };

      if let Some((account, app_data_dir, vid)) = action {
        return self
          .open_desktop_session(app, account, app_data_dir, next_seq, vid, false)
          .await;
      }
      return Ok(self.get_snapshot().await);
    }

    #[cfg(not(desktop))]
    {
      let locked = self.inner.lock().await;
      let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .cloned()
      else {
        return Err("未找到对应的账号记录".to_string());
      };
      if acc.provider_id.is_cue() && acc.auth_state == AuthState::Authenticated {
        drop(locked);
        return self.refresh_cue_account_status(app, &uuid).await;
      }
      if Self::uses_native_direct_stage(&acc) {
        drop(locked);
        return self.refresh_lightweight_account_status(app, key, true).await;
      }
      Ok(Self::snapshot_from_locked(&locked))
    }
  }

  pub async fn clear_account_data(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey {
      provider_id: provider_id.clone(),
      uuid: uuid.clone(),
    };
    if provider_id.is_cue() {
      self.stop_cue_realtime_listener(&uuid);
    }
    if provider_id.is_dot() {
      self.cancel_pending_dot_oauth_for_uuid(&uuid);
    }

    let (was_active, closed_desktop_view, dot_profile_dir) = {
      let mut locked = self.inner.lock().await;
      if !locked.conflicts.is_empty() {
        return Err("存在 UUID 归属冲突，请先完成归属裁决".to_string());
      }
      let idx = locked
        .store
        .accounts
        .iter()
        .position(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .ok_or_else(|| "未找到对应的账号记录".to_string())?;

      let active_matches = locked
        .active_slot
        .as_ref()
        .is_some_and(|s| s.account_key == key);
      if active_matches {
        let next_seq = self.current_seq.fetch_add(1, Ordering::SeqCst) + 1;
        self.hide_foreground_slot(app, next_seq, &mut locked).await;
      }

      locked.store.accounts[idx].auth_state = AuthState::LoggedOut;
      locked.store.accounts[idx].quota_detail = None;
      locked.store.accounts[idx].quota_text = None;
      locked.store.accounts[idx].quota_percent = None;
      locked.store.accounts[idx].avatar_url = None;
      locked.store.accounts[idx].cookie_expires_at_ms = None;
      locked.store.accounts[idx].cookie_session_only = false;
      locked.account_page_errors.remove(&key);
      locked.cookie_identity_hints.remove(&key);
      if provider_id.is_dot() && locked.dot_browser_waiting_uuid.as_deref() == Some(uuid.as_str()) {
        locked.dot_browser_waiting_uuid = None;
        locked.dot_oauth_authorize_url = None;
      }
      if !locked.store.pending_cleanup.contains(&key) {
        locked.store.pending_cleanup.push(key.clone());
      }
      save_store_atomic(&locked.store_path, &locked.store)?;

      #[cfg(desktop)]
      let closed = {
        locked.prewarm_failed.remove(&key);
        locked.cookie_checked_at.remove(&key);
        locked.group_context_synced.retain(|(_, k), _| k != &key);
        if let Some(entry) = locked.warm_pool.remove(&key) {
          Self::close_warm_entry(app, entry);
          Self::apply_desktop_layout_locked(app, &locked);
          true
        } else {
          false
        }
      };
      #[cfg(not(desktop))]
      let closed = false;

      let pdir = locked.app_data_dir.join("profiles").join(&uuid);
      (active_matches, closed, pdir)
    };

    if provider_id.is_dot() {
      crate::protocol_dot::clear_oauth_credentials(&dot_profile_dir);
    }

    if closed_desktop_view {
      tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }

    match self.delete_profile_for_key(app, &uuid).await {
      Ok(()) => {
        let snap = {
          let mut locked = self.inner.lock().await;
          locked.store.pending_cleanup.retain(|k| k != &key);
          save_store_atomic(&locked.store_path, &locked.store)?;
          Self::snapshot_from_locked(&locked)
        };
        if was_active {
          return self.switch_account_internal(app, key, false).await;
        }
        Ok(snap)
      }
      Err(err) => {
        let snap = self.get_snapshot().await;
        self.emit_snapshot(app, &snap);
        Err(err)
      }
    }
  }

  #[allow(clippy::too_many_arguments)]
  pub async fn update_app_settings(
    self: &Arc<Self>,
    app: &AppHandle,
    minimize_to_tray: bool,
    raw_shortcut: &str,
    auto_approve: Option<bool>,
    isolate_same_proxy_keep_alive: Option<bool>,
    silent_sync_interval_mins: Option<u16>,
    enable_protocol_transport: Option<bool>,
    ui_zoom_percent: Option<u16>,
    reply_notification_enabled: Option<bool>,
    reply_sound_enabled: Option<bool>,
    reply_sound_preset: Option<String>,
    reply_sound_volume: Option<u8>,
    reply_sound_custom_name: Option<String>,
    reply_sound_custom_data_url: Option<String>,
    clear_reply_sound_custom: Option<bool>,
    notify_only_when_background: Option<bool>,
  ) -> Result<ManagerSnapshot, String> {
    let shortcut = raw_shortcut.trim().to_string();
    if shortcut.chars().count() > 80 {
      return Err("全局快捷键长度过长".to_string());
    }

    let validated_custom_data = if let Some(raw_data) = reply_sound_custom_data_url {
      let trimmed = raw_data.trim().to_string();
      if trimmed.is_empty() {
        None
      } else if !trimmed.starts_with("data:audio/") {
        return Err("自定义通知音格式不支持，请选择常见音频文件".to_string());
      } else if trimmed.len() > 2_900_000 {
        return Err("自定义通知音文件过大，请选择 2MB 以内的音频".to_string());
      } else {
        Some(trimmed)
      }
    } else {
      None
    };

    let validated_custom_name = reply_sound_custom_name
      .map(|s| s.trim().chars().take(120).collect::<String>())
      .filter(|s| !s.is_empty());

    #[cfg(desktop)]
    let (global_shortcut_active, global_shortcut_error) = {
      let (old_shortcut, old_active) = {
        let locked = self.inner.lock().await;
        (
          locked.store.settings.global_shortcut.clone(),
          locked.global_shortcut_active,
        )
      };
      match Self::apply_global_shortcut_on(app, &shortcut).await {
        Ok(active) => (active, None),
        Err(err) => {
          if old_active && !old_shortcut.trim().is_empty() {
            let _ = Self::apply_global_shortcut_on(app, &old_shortcut).await;
          }
          return Err(err);
        }
      }
    };

    #[cfg(not(desktop))]
    let (global_shortcut_active, global_shortcut_error) = {
      let _ = app;
      (false, None)
    };

    let next_auto_approve = auto_approve.unwrap_or_else(|| self.auto_approve.load(Ordering::SeqCst));

    let (snap, warm_labels, became_unisolated) = {
      let mut locked = self.inner.lock().await;
      let previous = locked.store.settings.clone();
      let next_isolate = isolate_same_proxy_keep_alive.unwrap_or(previous.isolate_same_proxy_keep_alive);
      let next_interval = silent_sync_interval_mins
        .map(|v| v.min(120))
        .unwrap_or(previous.silent_sync_interval_mins);
      let next_protocol = enable_protocol_transport.unwrap_or(previous.enable_protocol_transport);
      let next_ui_zoom = ui_zoom_percent
        .map(normalize_ui_zoom_percent)
        .unwrap_or_else(|| normalize_ui_zoom_percent(previous.ui_zoom_percent));
      let next_reply_notif =
        reply_notification_enabled.unwrap_or(previous.reply_notification_enabled);
      let next_reply_sound = reply_sound_enabled.unwrap_or(previous.reply_sound_enabled);
      let next_reply_preset = reply_sound_preset
        .as_deref()
        .map(normalize_reply_sound_preset)
        .unwrap_or_else(|| normalize_reply_sound_preset(&previous.reply_sound_preset));
      let next_reply_volume = reply_sound_volume
        .map(|v| v.min(100))
        .unwrap_or(previous.reply_sound_volume);
      let (next_custom_name, next_custom_data) = if clear_reply_sound_custom.unwrap_or(false) {
        (None, None)
      } else if let Some(data_url) = validated_custom_data {
        let cname = validated_custom_name
          .or_else(|| previous.reply_sound_custom_name.clone())
          .or_else(|| Some("自定义通知音".to_string()));
        (cname, Some(data_url))
      } else {
        (
          previous.reply_sound_custom_name.clone(),
          previous.reply_sound_custom_data_url.clone(),
        )
      };
      let next_notify_bg_only =
        notify_only_when_background.unwrap_or(previous.notify_only_when_background);
      locked.store.settings.minimize_to_tray = minimize_to_tray;
      locked.store.settings.global_shortcut = shortcut;
      locked.store.settings.auto_approve = next_auto_approve;
      locked.store.settings.isolate_same_proxy_keep_alive = next_isolate;
      locked.store.settings.silent_sync_interval_mins = next_interval;
      locked.store.settings.enable_protocol_transport = next_protocol;
      locked.store.settings.ui_zoom_percent = next_ui_zoom;
      locked.store.settings.reply_notification_enabled = next_reply_notif;
      locked.store.settings.reply_sound_enabled = next_reply_sound;
      locked.store.settings.reply_sound_preset = next_reply_preset;
      locked.store.settings.reply_sound_volume = next_reply_volume;
      locked.store.settings.reply_sound_custom_name = next_custom_name;
      locked.store.settings.reply_sound_custom_data_url = next_custom_data;
      locked.store.settings.notify_only_when_background = next_notify_bg_only;
      if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
        locked.store.settings = previous;
        return Err(err);
      }
      self.mark_store_dirty();
      #[cfg(desktop)]
      if next_isolate {
        if let Some(active_key) = locked.active_slot.as_ref().map(|s| s.account_key.clone()) {
          Self::evict_same_proxy_group_warm_entries(app, &mut locked, &active_key);
        } else {
          let mut seen_groups: HashSet<(ProviderId, String)> = HashSet::new();
          let needs_auth_members = Self::group_needs_auth_members(&locked);
          let mut entries: Vec<(AccountKey, u64)> = locked
            .warm_pool
            .iter()
            .map(|(k, e)| (k.clone(), e.last_used_ms))
            .collect();
          entries.sort_by_key(|(_, ts)| std::cmp::Reverse(*ts));
          for (k, _) in entries {
            let group = Self::proxy_group_for_key(&locked, &k);
            if !seen_groups.insert(group)
              && locked.in_flight_group_members.get(&k).copied().unwrap_or(0) == 0
              && !needs_auth_members.contains(&k)
            {
              if let Some(entry) = locked.warm_pool.remove(&k) {
                Self::close_warm_entry(app, entry);
              }
            }
          }
        }
      }
      self.minimize_to_tray.store(minimize_to_tray, Ordering::SeqCst);
      self.auto_approve.store(next_auto_approve, Ordering::SeqCst);
      self.ui_zoom_percent.store(next_ui_zoom, Ordering::SeqCst);
      locked.global_shortcut_active = global_shortcut_active;
      locked.global_shortcut_error = global_shortcut_error;
      #[cfg(desktop)]
      let labels = locked
        .warm_pool
        .values()
        .map(|e| e.webview_label.clone())
        .collect::<Vec<_>>();
      #[cfg(not(desktop))]
      let labels: Vec<String> = Vec::new();
      (
        Self::snapshot_from_locked(&locked),
        labels,
        previous.isolate_same_proxy_keep_alive && !next_isolate,
      )
    };

    #[cfg(desktop)]
    {
      let sync_js = format!(
        "(() => {{ try {{ window.__maamAutoApprove = {}; if (window.__maamAutoApprove && typeof window.__maamScanAutoApprove === 'function') window.__maamScanAutoApprove(); }} catch (_) {{}} }})()",
        if next_auto_approve { "true" } else { "false" }
      );
      for label in &warm_labels {
        if let Some(wv) = app.get_webview(label) {
          let _ = wv.eval(&sync_js);
        }
      }
      Self::apply_ui_zoom_to_webviews(app, snap.settings.ui_zoom_percent, &warm_labels);
      if became_unisolated {
        let mgr_prewarm = Arc::clone(self);
        let app_prewarm = app.clone();
        tauri::async_runtime::spawn(async move {
          mgr_prewarm.prewarm_next_cold_account(&app_prewarm).await;
        });
      }
    }
    #[cfg(not(desktop))]
    {
      Self::apply_ui_zoom_to_webviews(app, snap.settings.ui_zoom_percent, &warm_labels);
      let _ = (warm_labels, became_unisolated);
    }

    if snap.settings.reply_notification_enabled {
      let app_perm = app.clone();
      let _ = tokio::task::spawn_blocking(move || {
        use tauri_plugin_notification::{NotificationExt, PermissionState};
        let notif = app_perm.notification();
        if matches!(
          notif.permission_state(),
          Ok(PermissionState::Prompt | PermissionState::PromptWithRationale)
        ) {
          let _ = notif.request_permission();
        }
      });
    }

    Ok(snap)
  }

  pub async fn reveal_downloaded_file(&self, download_id: u64) -> Result<(), String> {
    #[cfg(desktop)]
    {
      let path = self
        .recent_downloads
        .lock()
        .unwrap()
        .get(&download_id)
        .cloned()
        .ok_or_else(|| "未找到对应的下载文件记录".to_string())?;
      platform::reveal_path_in_file_manager(&path)
    }
    #[cfg(not(desktop))]
    {
      let _ = download_id;
      Err("当前平台不支持打开本地文件夹".to_string())
    }
  }

  #[cfg_attr(target_os = "macos", allow(dead_code))]
  fn collect_provider_cookie_urls(spec: &ProviderSpec) -> Vec<Url> {
    let mut urls = Vec::new();
    let mut seen = HashSet::new();
    if let Ok(u) = Url::parse(&spec.info.entry_url) {
      if seen.insert(u.as_str().to_string()) {
        urls.push(u);
      }
    }
    for host in &spec.allowed_hosts {
      let clean = host.trim().trim_start_matches('.').to_ascii_lowercase();
      if clean.is_empty() {
        continue;
      }
      if let Ok(u) = Url::parse(&format!("https://{clean}/")) {
        if seen.insert(u.as_str().to_string()) {
          urls.push(u);
        }
      }
    }
    urls
  }

  async fn build_sync_bundle_payload(
    &self,
    app: &AppHandle,
    include_proxy: bool,
    account_keys: Option<&[String]>,
  ) -> Result<(crate::sync_bundle::SyncBundlePayload, usize), String> {
    let (accounts, group_chats, external_agents, cue_direct_chats, custom_providers) = {
      let locked = self.inner.lock().await;
      if !locked.conflicts.is_empty() {
        return Err("存在 UUID 归属冲突，请先处理冲突后再导出".to_string());
      }
      let all_accounts = locked
        .store
        .accounts
        .iter()
        .filter(|a| {
          !locked
            .store
            .pending_cleanup
            .iter()
            .any(|p| p.provider_id == a.provider_id && p.uuid == a.uuid)
        })
        .cloned()
        .collect::<Vec<_>>();
      let total_count = all_accounts.len();
      let selected_set = account_keys.map(|keys| {
        keys
          .iter()
          .map(|k| k.trim().to_ascii_lowercase())
          .collect::<HashSet<String>>()
      });
      let accounts = all_accounts
        .into_iter()
        .filter(|a| {
          if let Some(ref set) = selected_set {
            let key = format!(
              "{}:{}",
              a.provider_id.as_str().to_ascii_lowercase(),
              a.uuid.to_ascii_lowercase()
            );
            set.contains(&key)
          } else {
            true
          }
        })
        .map(|mut cloned| {
          if !include_proxy {
            cloned.proxy_url = None;
            cloned.proxy_pool_id = None;
          }
          cloned
        })
        .collect::<Vec<_>>();
      if selected_set.is_some() && total_count > 0 && accounts.is_empty() {
        return Err("请至少选择一个要同步的账号".to_string());
      }
      let group_chats = if accounts.len() < total_count {
        let kept_keys = accounts
          .iter()
          .map(|a| (a.provider_id.clone(), a.uuid.to_ascii_lowercase()))
          .collect::<HashSet<(ProviderId, String)>>();
        locked
          .store
          .group_chats
          .iter()
          .cloned()
          .filter_map(|mut grp| {
            let member_kept = |m: &AccountKey| -> bool {
              m.provider_id.is_external()
                || kept_keys.contains(&(m.provider_id.clone(), m.uuid.to_ascii_lowercase()))
            };
            grp.members.retain(&member_kept);
            grp.member_roles.retain(|r| member_kept(&r.member));
            grp.thread_bindings.retain(|tb| member_kept(&tb.member));
            if grp.members.iter().any(|m| !m.provider_id.is_external()) {
              Some(grp)
            } else {
              None
            }
          })
          .collect::<Vec<_>>()
      } else {
        locked.store.group_chats.clone()
      };
      let cue_direct_chats = if accounts.len() < total_count {
        let kept_keys = accounts
          .iter()
          .map(|a| (a.provider_id.clone(), a.uuid.to_ascii_lowercase()))
          .collect::<HashSet<(ProviderId, String)>>();
        locked
          .store
          .cue_direct_chats
          .iter()
          .cloned()
          .filter(|c| {
            let pid = c.provider_id.clone().unwrap_or_else(ProviderId::cue);
            pid.is_external() || kept_keys.contains(&(pid, c.account_uuid.to_ascii_lowercase()))
          })
          .collect::<Vec<_>>()
      } else {
        locked.store.cue_direct_chats.clone()
      };
      (
        accounts,
        group_chats,
        locked.store.external_agents.clone(),
        cue_direct_chats,
        locked.store.custom_providers.clone(),
      )
    };

    let mut account_cookies: std::collections::BTreeMap<String, Vec<platform::ImportedCookieSpec>> =
      std::collections::BTreeMap::new();
    let mut cookie_account_count = 0usize;

    for acc in &accounts {
      let Some(spec) = resolve_provider(&acc.provider_id) else {
        continue;
      };
      if !spec.info.enabled {
        continue;
      }
      let key_str = format!("{}:{}", acc.provider_id.as_str(), acc.uuid);
      let mut cookie_specs: Vec<platform::ImportedCookieSpec> = Vec::new();

      #[cfg(target_os = "macos")]
      {
        let _ = app;
        if let Ok(parsed_uuid) = Uuid::parse_str(&acc.uuid) {
          if let Ok(list) = platform::read_macos_cookie_specs_for_hosts(
            app,
            parsed_uuid,
            spec.allowed_hosts.clone(),
          )
          .await
          {
            cookie_specs = list;
          }
        }
      }

      #[cfg(windows)]
      {
        let key = AccountKey {
          provider_id: acc.provider_id.clone(),
          uuid: acc.uuid.clone(),
        };
        let urls = Self::collect_provider_cookie_urls(&spec);
        if let Ok(list) = self
          .read_windows_cookie_specs_for_hosts(
            app,
            &key,
            spec.allowed_hosts.clone(),
            urls,
          )
          .await
        {
          cookie_specs = list;
        }
      }

      #[cfg(mobile)]
      {
        let urls = Self::collect_provider_cookie_urls(&spec)
          .into_iter()
          .map(|u| u.to_string())
          .collect::<Vec<_>>();
        if let Ok(list) = platform::mobile::export_profile_cookies(
          app,
          &acc.uuid,
          spec.allowed_hosts.clone(),
          urls,
        )
        .await
        {
          cookie_specs = list
            .into_iter()
            .map(|c| platform::ImportedCookieSpec {
              name: c.name,
              value: c.value,
              domain: c.domain,
              path: c.path,
              secure: c.secure,
              http_only: c.http_only,
              same_site: c.same_site,
              max_age_secs: c.max_age_secs,
            })
            .collect();
        }
      }

      #[cfg(not(any(target_os = "macos", windows, mobile)))]
      {
        let _ = (app, &spec);
      }

      if !cookie_specs.is_empty() {
        cookie_account_count += 1;
        account_cookies.insert(key_str, cookie_specs);
      }
    }

    let payload = crate::sync_bundle::SyncBundlePayload {
      schema_version: 1,
      exported_at_ms: now_ms(),
      source_platform: platform::current_platform_name().to_string(),
      accounts,
      account_cookies,
      group_chats,
      external_agents,
      cue_direct_chats,
      custom_providers,
    };
    Ok((payload, cookie_account_count))
  }

  async fn apply_sync_bundle(
    self: &Arc<Self>,
    app: &AppHandle,
    payload: crate::sync_bundle::SyncBundlePayload,
    include_proxy: bool,
  ) -> Result<ImportSyncBundleResponse, String> {
    let mut added_accounts = 0usize;
    let mut updated_accounts = 0usize;
    let mut merged_groups = 0usize;
    let mut merged_external_agents = 0usize;
    let mut pending_cookie_writes: Vec<(
      AccountKey,
      ProviderSpec,
      String,
      PathBuf,
      Vec<platform::ImportedCookieSpec>,
    )> = Vec::new();

    {
      let mut locked = self.inner.lock().await;
      if !locked.conflicts.is_empty() {
        return Err("存在 UUID 归属冲突，请先处理冲突后再导入".to_string());
      }

      if !payload.custom_providers.is_empty() {
        for cp in payload.custom_providers {
          let Some(pid) = ProviderId::parse(&cp.id).filter(|p| p.is_custom()) else {
            continue;
          };
          let Ok(parsed) = Url::parse(cp.entry_url.trim()) else {
            continue;
          };
          if parsed.scheme() != "https" || cp.name.trim().is_empty() {
            continue;
          }
          if !locked
            .store
            .custom_providers
            .iter()
            .any(|existing| existing.id == pid.as_str())
            && locked.store.custom_providers.len() < 30
          {
            locked.store.custom_providers.push(cp);
          }
        }
        crate::providers::sync_custom_providers(&locked.store.custom_providers);
      }

      for mut incoming in payload.accounts {
        let Some(norm_uuid) = normalize_uuid(&incoming.uuid) else {
          continue;
        };
        if resolve_provider(&incoming.provider_id).is_none() {
          continue;
        }
        incoming.uuid = norm_uuid.clone();
        if locked.store.accounts.iter().any(|existing| {
          existing.uuid == norm_uuid && existing.provider_id != incoming.provider_id
        }) {
          continue;
        }
        let proxy_valid = if include_proxy && platform::SUPPORTS_ACCOUNT_PROXY {
          incoming
            .proxy_url
            .as_deref()
            .and_then(|p| platform::parse_account_proxy(p).ok().flatten())
            .map(|u| platform::format_account_proxy(&u))
        } else {
          None
        };
        let tz_valid = incoming
          .timezone
          .as_deref()
          .and_then(|t| platform::parse_account_timezone(t).ok().flatten());

        if let Some(existing) = locked.store.accounts.iter_mut().find(|a| {
          a.provider_id == incoming.provider_id && a.uuid == incoming.uuid
        }) {
          if !incoming.alias.trim().is_empty() {
            existing.alias = incoming.alias.clone();
            existing.auto_alias = incoming.auto_alias;
          }
          if incoming.created_at_ms > 0
            && (existing.created_at_ms == 0 || incoming.created_at_ms < existing.created_at_ms)
          {
            existing.created_at_ms = incoming.created_at_ms;
          }
          if include_proxy && platform::SUPPORTS_ACCOUNT_PROXY && proxy_valid.is_some() {
            existing.proxy_url = proxy_valid;
          }
          if tz_valid.is_some() {
            existing.timezone = tz_valid;
          }
          if existing.avatar_url.is_none() && incoming.avatar_url.is_some() {
            existing.avatar_url = incoming.avatar_url;
          }
          if incoming.lightweight_chat {
            existing.lightweight_chat = true;
          }
          updated_accounts += 1;
        } else {
          let mut rec = incoming;
          if include_proxy && platform::SUPPORTS_ACCOUNT_PROXY {
            rec.proxy_url = proxy_valid;
            if let Some(ref pid) = rec.proxy_pool_id {
              if !locked.store.proxy_pools.iter().any(|p| p.id == *pid) {
                rec.proxy_pool_id = None;
              }
            }
          } else {
            rec.proxy_url = None;
            rec.proxy_pool_id = None;
          }
          rec.timezone = tz_valid;
          rec.auth_state = AuthState::Unknown;
          rec.cookie_expires_at_ms = None;
          rec.cookie_session_only = false;
          if rec.alias.trim().is_empty() {
            rec.alias = format!("Account {}", locked.store.accounts.len() + 1);
            rec.auto_alias = true;
          }
          locked.store.accounts.push(rec);
          added_accounts += 1;
        }
      }

      for ext in payload.external_agents {
        if ext.id.trim().is_empty() || ext.name.trim().is_empty() {
          continue;
        }
        if !locked.store.external_agents.iter().any(|e| e.id == ext.id) {
          locked.store.external_agents.push(ext);
          merged_external_agents += 1;
        }
      }

      for mut grp in payload.group_chats {
        if grp.id.trim().is_empty() || grp.name.trim().is_empty() {
          continue;
        }
        let accs_snapshot = locked.store.accounts.clone();
        let exts_snapshot = locked.store.external_agents.clone();
        let member_valid = |m: &AccountKey| -> bool {
          if m.provider_id.is_external() {
            exts_snapshot.iter().any(|e| e.account_key() == *m)
          } else {
            accs_snapshot
              .iter()
              .any(|a| a.provider_id == m.provider_id && a.uuid == m.uuid)
          }
        };
        grp.members.retain(&member_valid);
        grp.member_roles.retain(|r| member_valid(&r.member));
        grp.thread_bindings.retain(|tb| member_valid(&tb.member));
        if let Some(existing) = locked.store.group_chats.iter_mut().find(|g| g.id == grp.id) {
          for m in grp.members {
            if !existing.members.contains(&m) {
              existing.members.push(m);
            }
          }
          if existing.shared_context.trim().is_empty() && !grp.shared_context.trim().is_empty() {
            existing.shared_context = grp.shared_context;
          }
          for sk in grp.shared_skills {
            if !existing.shared_skills.iter().any(|s| s.id == sk.id) {
              existing.shared_skills.push(sk);
            }
          }
          for msg in grp.messages {
            if !existing.messages.iter().any(|m| m.id == msg.id) {
              existing.messages.push(msg);
            }
          }
        } else if !grp.members.is_empty() {
          locked.store.group_chats.push(grp);
          merged_groups += 1;
        }
      }

      for mut dc in payload.cue_direct_chats {
        let Some(norm_uuid) = normalize_uuid(&dc.account_uuid) else {
          continue;
        };
        let target_pid = dc.provider_id.clone().unwrap_or_else(ProviderId::cue);
        let owner_exists = if target_pid.is_external() {
          locked.store.external_agents.iter().any(|e| {
            e.account_key()
              == AccountKey {
                provider_id: target_pid.clone(),
                uuid: norm_uuid.clone(),
              }
          })
        } else {
          locked
            .store
            .accounts
            .iter()
            .any(|a| a.provider_id == target_pid && a.uuid == norm_uuid)
        };
        if !owner_exists {
          continue;
        }
        dc.account_uuid = norm_uuid.clone();
        dc.provider_id = if target_pid.is_cue() {
          None
        } else {
          Some(target_pid.clone())
        };
        for m in &mut dc.messages {
          if matches!(
            m.status,
            GroupReplyStatus::Queued | GroupReplyStatus::Sending | GroupReplyStatus::Streaming
          ) {
            m.stage_label = None;
            if m.content.trim().is_empty() {
              m.status = GroupReplyStatus::Error;
              m.error.get_or_insert_with(|| "同步时上轮回复未完成".to_string());
            } else {
              m.status = GroupReplyStatus::Done;
            }
          }
        }
        if let Some(existing) = locked.store.cue_direct_chats.iter_mut().find(|c| {
          c.provider_id.as_ref().unwrap_or(&ProviderId::cue()) == &target_pid
            && c.account_uuid == norm_uuid
        }) {
          if existing.thread_url.is_none() && dc.thread_url.is_some() {
            existing.thread_url = dc.thread_url;
          }
          for msg in dc.messages {
            if !existing.messages.iter().any(|m| m.id == msg.id) {
              existing.messages.push(msg);
            }
          }
          for topic in dc.archived_topics {
            if !existing.archived_topics.iter().any(|t| t.id == topic.id) {
              existing.archived_topics.push(topic);
            }
          }
          if existing.archived_topics.len() > 30 {
            existing.archived_topics.truncate(30);
          }
          if existing.messages.len() > 80 {
            let excess = existing.messages.len() - 80;
            existing.messages.drain(..excess);
          }
        } else {
          locked.store.cue_direct_chats.push(dc);
        }
      }

      let app_data_dir = locked.app_data_dir.clone();
      for acc in &locked.store.accounts {
        let key_str = format!("{}:{}", acc.provider_id.as_str(), acc.uuid);
        let Some(specs) = payload.account_cookies.get(&key_str) else {
          continue;
        };
        if specs.is_empty() {
          continue;
        }
        let Some(spec) = resolve_provider(&acc.provider_id) else {
          continue;
        };
        if !spec.info.enabled {
          continue;
        }
        let mut merged_specs = specs.clone();
        if acc.provider_id.is_cue() {
          let extracted_tok = specs
            .iter()
            .find(|c| {
              c.name.trim().eq_ignore_ascii_case("cue_session_id") && !c.value.trim().is_empty()
            })
            .or_else(|| {
              specs.iter().find(|c| {
                c.name.trim().eq_ignore_ascii_case("session_id") && !c.value.trim().is_empty()
              })
            })
            .map(|c| c.value.trim().to_string());
          if let Some(tok) = extracted_tok {
            for extra in crate::protocol_cue::build_cue_cookie_specs(&tok) {
              let extra_dom = extra.domain.trim().trim_start_matches('.').to_ascii_lowercase();
              let already_has = merged_specs.iter().any(|existing| {
                existing.name.trim().eq_ignore_ascii_case(&extra.name)
                  && existing
                    .domain
                    .trim()
                    .trim_start_matches('.')
                    .to_ascii_lowercase()
                    == extra_dom
              });
              if !already_has {
                merged_specs.push(extra);
              }
            }
          }
        }
        let key = AccountKey {
          provider_id: acc.provider_id.clone(),
          uuid: acc.uuid.clone(),
        };
        pending_cookie_writes.push((
          key,
          spec,
          acc.proxy_url.clone().unwrap_or_default(),
          app_data_dir.join("profiles").join(&acc.uuid),
          merged_specs,
        ));
      }

      save_store_atomic(&locked.store_path, &locked.store)?;
    }

    let mut imported_cookie_accounts = 0usize;
    let mut skipped_cookie_accounts = 0usize;
    let mut first_cookie_err: Option<String> = None;
    let mut refreshed_keys: Vec<AccountKey> = Vec::new();

    for (key, spec, proxy_raw, profile_dir, specs) in pending_cookie_writes {
      let Ok(url) = Url::parse(&spec.info.entry_url) else {
        skipped_cookie_accounts += 1;
        continue;
      };
      match self
        .write_imported_cookies_to_store(app, &key, &url, &proxy_raw, &profile_dir, &specs)
        .await
      {
        Ok(_) => {
          imported_cookie_accounts += 1;
          refreshed_keys.push(key);
        }
        Err(err) => {
          eprintln!(
            "[sync-cookie-import] failed {:?} {}: {}",
            key.provider_id, key.uuid, err
          );
          if first_cookie_err.is_none() {
            first_cookie_err = Some(err);
          }
          skipped_cookie_accounts += 1;
        }
      }
    }

    let snap = {
      let mut locked = self.inner.lock().await;
      for key in &refreshed_keys {
        locked.account_page_errors.remove(key);
        #[cfg(desktop)]
        {
          locked.prewarm_failed.remove(key);
          locked.cookie_checked_at.remove(key);
        }
        if let Some(target) = locked
          .store
          .accounts
          .iter_mut()
          .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        {
          target.auth_state = AuthState::Unknown;
          target.cookie_expires_at_ms = None;
          target.cookie_session_only = false;
        }
      }
      let _ = save_store_atomic(&locked.store_path, &locked.store);
      let mut notice = format!(
        "同步完成：新增 {} 个账号，更新 {} 个账号，写入 {} 个账号登录态",
        added_accounts, updated_accounts, imported_cookie_accounts
      );
      if skipped_cookie_accounts > 0 {
        let reason = first_cookie_err.unwrap_or_else(|| "未知错误".to_string());
        notice.push_str(&format!(
          "，{} 个账号登录态写入失败（{}）",
          skipped_cookie_accounts, reason
        ));
      }
      locked.notice = Some(notice);
      Self::snapshot_from_locked(&locked)
    };

    self.emit_snapshot(app, &snap);

    for key in &refreshed_keys {
      if key.provider_id.is_cue() {
        let _ = self.refresh_cue_account_status(app, &key.uuid).await;
      } else if key.provider_id.is_hark() || key.provider_id.is_muse() {
        let is_lightweight = {
          let locked = self.inner.lock().await;
          locked
            .store
            .accounts
            .iter()
            .any(|a| a.provider_id == key.provider_id && a.uuid == key.uuid && a.lightweight_chat)
        };
        if is_lightweight {
          let _ = self
            .refresh_lightweight_account_status(app, key.clone(), false)
            .await;
        }
      }
    }

    #[cfg(desktop)]
    for key in &refreshed_keys {
      let should_reload = {
        let locked = self.inner.lock().await;
        locked
          .active_slot
          .as_ref()
          .is_some_and(|s| &s.account_key == key)
          || locked.warm_pool.contains_key(key)
      };
      if should_reload {
        let _ = self
          .reload_account(app, key.provider_id.as_str(), &key.uuid)
          .await;
      }
    }

    let final_snap = self.get_snapshot().await;

    Ok(ImportSyncBundleResponse {
      snapshot: final_snap,
      summary: crate::sync_bundle::SyncImportSummary {
        added_accounts,
        updated_accounts,
        imported_cookie_accounts,
        skipped_cookie_accounts,
        merged_groups,
        merged_external_agents,
      },
    })
  }

  pub async fn export_sync_bundle(
    &self,
    app: &AppHandle,
    passphrase: String,
    include_proxy: bool,
    account_keys: Option<Vec<String>>,
  ) -> Result<crate::sync_bundle::ExportSyncBundleResponse, String> {
    let (payload, cookie_account_count) = self
      .build_sync_bundle_payload(app, include_proxy, account_keys.as_deref())
      .await?;
    let account_count = payload.accounts.len();
    let bundle_json = crate::sync_bundle::encrypt_sync_bundle(&payload, &passphrase)?;
    let filename = format!("account-manager-sync-{}.maam", now_ms() / 1000);

    #[cfg(desktop)]
    let (saved_path, download_id) = {
      let base_dir = app
        .path()
        .download_dir()
        .ok()
        .filter(|p| p.exists())
        .unwrap_or_else(|| app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from(".")));
      let dest = base_dir.join(&filename);
      if std::fs::write(&dest, bundle_json.as_bytes()).is_ok() {
        let id = self.download_counter.fetch_add(1, Ordering::SeqCst);
        self
          .recent_downloads
          .lock()
          .unwrap()
          .insert(id, dest.clone());
        (Some(dest.to_string_lossy().to_string()), Some(id))
      } else {
        (None, None)
      }
    };
    #[cfg(not(desktop))]
    let (saved_path, download_id) = {
      let _ = app;
      (None, None)
    };

    Ok(crate::sync_bundle::ExportSyncBundleResponse {
      filename,
      saved_path,
      download_id,
      bundle_json,
      account_count,
      cookie_account_count,
    })
  }

  pub async fn import_sync_bundle(
    self: &Arc<Self>,
    app: &AppHandle,
    bundle_json: String,
    passphrase: String,
    include_proxy: bool,
  ) -> Result<ImportSyncBundleResponse, String> {
    let payload = crate::sync_bundle::decrypt_sync_bundle(&bundle_json, &passphrase)?;
    self.apply_sync_bundle(app, payload, include_proxy).await
  }

  pub async fn start_lan_sync_share(
    &self,
    app: &AppHandle,
    passphrase: Option<String>,
    include_proxy: bool,
    account_keys: Option<Vec<String>>,
  ) -> Result<crate::sync_bundle::LanSyncShareInfo, String> {
    let _ = self.stop_lan_sync_share(app).await;

    let pass = match passphrase.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
      Some(p) => crate::sync_bundle::validate_sync_passphrase(p)?,
      None => crate::sync_bundle::generate_lan_pin(),
    };

    let (payload, cookie_account_count) = self
      .build_sync_bundle_payload(app, include_proxy, account_keys.as_deref())
      .await?;
    let account_count = payload.accounts.len();
    let encrypted = crate::sync_bundle::encrypt_sync_bundle(&payload, &pass)?;
    let started = crate::sync_bundle::spawn_lan_sync_server(encrypted, pass.clone(), 3, 180).await?;

    {
      let mut locked = self.inner.lock().await;
      if let Some(prev) = locked.lan_sync_cancel.take() {
        let _ = prev.send(());
      }
      locked.lan_sync_cancel = Some(started.cancel_tx);
    }

    Ok(crate::sync_bundle::LanSyncShareInfo {
      mode: "lan".to_string(),
      relay_url: None,
      address: started.address,
      passphrase: pass,
      sync_uri: started.sync_uri,
      qr_svg: started.qr_svg,
      expires_at_ms: started.expires_at_ms,
      max_downloads: started.max_downloads,
      account_count,
      cookie_account_count,
    })
  }

  pub async fn start_relay_sync_share(
    &self,
    app: &AppHandle,
    relay_url: Option<String>,
    include_proxy: bool,
    account_keys: Option<Vec<String>>,
  ) -> Result<crate::sync_bundle::LanSyncShareInfo, String> {
    let _ = self.stop_lan_sync_share(app).await;

    let base_url =
      crate::sync_bundle::normalize_relay_base_url(relay_url.as_deref().unwrap_or(""))?;
    let (payload, cookie_account_count) = self
      .build_sync_bundle_payload(app, include_proxy, account_keys.as_deref())
      .await?;
    let account_count = payload.accounts.len();
    let prepared = crate::sync_bundle::prepare_relay_drop(&payload, &base_url, 3, 180)?;
    crate::sync_bundle::upload_relay_drop(app, &base_url, prepared.upload_json).await?;

    {
      let mut locked = self.inner.lock().await;
      locked.active_relay_drop = Some(crate::sync_bundle::ActiveRelayDrop {
        relay_url: base_url.clone(),
        channel_id: prepared.channel_id.clone(),
        delete_token: prepared.delete_token,
      });
    }

    let host = url::Url::parse(&base_url)
      .ok()
      .and_then(|u| u.host_str().map(str::to_string))
      .unwrap_or_else(|| base_url.clone());

    Ok(crate::sync_bundle::LanSyncShareInfo {
      mode: "relay".to_string(),
      relay_url: Some(base_url),
      address: format!("{host} / {}", &prepared.channel_id[..8]),
      passphrase: "每次随机 256-bit 密钥（仅含于二维码）".to_string(),
      sync_uri: prepared.sync_uri,
      qr_svg: prepared.qr_svg,
      expires_at_ms: prepared.expires_at_ms,
      max_downloads: prepared.max_downloads,
      account_count,
      cookie_account_count,
    })
  }

  pub async fn stop_lan_sync_share(&self, app: &AppHandle) -> Result<(), String> {
    let relay_drop = {
      let mut locked = self.inner.lock().await;
      if let Some(cancel) = locked.lan_sync_cancel.take() {
        let _ = cancel.send(());
      }
      locked.active_relay_drop.take()
    };
    if let Some(drop) = relay_drop {
      let _ = crate::sync_bundle::delete_relay_drop(app, &drop).await;
    }
    Ok(())
  }

  pub async fn pull_lan_sync_share(
    self: &Arc<Self>,
    app: &AppHandle,
    address: String,
    passphrase: String,
    include_proxy: bool,
  ) -> Result<ImportSyncBundleResponse, String> {
    if crate::sync_bundle::is_relay_sync_uri(&address) {
      let target = crate::sync_bundle::parse_relay_target(&address, &passphrase)?;
      let resp = crate::sync_bundle::fetch_relay_drop(app, &target).await?;
      let payload = crate::sync_bundle::decrypt_relay_drop(&resp, &target.key)?;
      return self.apply_sync_bundle(app, payload, include_proxy).await;
    }
    let (ip, port, pass) = crate::sync_bundle::parse_lan_target(&address, &passphrase)?;
    let encrypted = crate::sync_bundle::fetch_lan_sync_bundle(ip, port, &pass).await?;
    let payload = crate::sync_bundle::decrypt_sync_bundle(&encrypted, &pass)?;
    self.apply_sync_bundle(app, payload, include_proxy).await
  }

  pub async fn scan_sync_qr_code(&self, app: &AppHandle) -> Result<ScanQrResult, String> {
    #[cfg(mobile)]
    {
      let res = platform::mobile::scan_qr_code(app).await?;
      Ok(ScanQrResult {
        content: res.content,
        cancelled: res.cancelled,
      })
    }
    #[cfg(not(mobile))]
    {
      let _ = app;
      Err("桌面端请使用加密备份文件或输入局域网同步地址".to_string())
    }
  }

  async fn persist_webdav_config(
    &self,
    app: &AppHandle,
    url: &str,
    username: &str,
    password: &str,
    filename: Option<&str>,
    sync_passphrase: Option<&str>,
    exported_at_ms: Option<u64>,
    status_note: Option<&str>,
  ) -> Result<(), String> {
    let clean_file = filename
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .unwrap_or("maam-sync.maam")
      .to_string();
    let snap = {
      let mut locked = self.inner.lock().await;
      let previous = locked.store.settings.webdav.clone();
      let mut next = previous.clone();
      next.url = url.trim().to_string();
      next.username = username.trim().to_string();
      next.password = password.to_string();
      next.filename = clean_file;
      if let Some(pass) = sync_passphrase {
        if !pass.trim().is_empty() {
          next.sync_passphrase = pass.to_string();
        }
      }
      if let Some(ts) = exported_at_ms {
        next.last_sync_at_ms = now_ms();
        if ts > next.last_remote_exported_at_ms {
          next.last_remote_exported_at_ms = ts;
        }
      }
      if let Some(st) = status_note {
        next.last_sync_status = st.to_string();
      }
      locked.store.settings.webdav = next;
      if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
        locked.store.settings.webdav = previous;
        return Err(err);
      }
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(())
  }

  pub async fn test_webdav_sync(
    &self,
    app: &AppHandle,
    url: String,
    username: String,
    password: String,
    filename: Option<String>,
  ) -> Result<crate::sync_bundle::WebDavTestResult, String> {
    let res = crate::sync_bundle::test_webdav_connection(
      app,
      &url,
      &username,
      &password,
      filename.as_deref(),
    )
    .await?;
    let _ = self
      .persist_webdav_config(
        app,
        &url,
        &username,
        &password,
        filename.as_deref(),
        None,
        None,
        Some("WebDAV 连接测试通过"),
      )
      .await;
    Ok(res)
  }

  pub async fn push_webdav_sync(
    &self,
    app: &AppHandle,
    url: String,
    username: String,
    password: String,
    filename: Option<String>,
    passphrase: String,
    include_proxy: bool,
    account_keys: Option<Vec<String>>,
  ) -> Result<crate::sync_bundle::WebDavPushResult, String> {
    let _ = crate::sync_bundle::normalize_webdav_target(&url, filename.as_deref())?;
    let _ = crate::sync_bundle::validate_sync_passphrase(&passphrase)?;
    let _guard = self.webdav_sync_lock.lock().await;
    let ver = self.store_mutation_version.load(Ordering::SeqCst);
    let (payload, cookie_account_count) = self
      .build_sync_bundle_payload(app, include_proxy, account_keys.as_deref())
      .await?;
    let exported_at = payload.exported_at_ms;
    let account_count = payload.accounts.len();
    let encrypted = crate::sync_bundle::encrypt_sync_bundle(&payload, &passphrase)?;
    let size_bytes = encrypted.len();
    let remote_url = crate::sync_bundle::upload_webdav_bundle(
      app,
      &url,
      &username,
      &password,
      filename.as_deref(),
      encrypted,
    )
    .await?;
    self
      .last_pushed_mutation_version
      .store(ver, Ordering::SeqCst);
    let _ = self
      .persist_webdav_config(
        app,
        &url,
        &username,
        &password,
        filename.as_deref(),
        Some(&passphrase),
        Some(exported_at),
        Some("已手动上传到 WebDAV"),
      )
      .await;
    Ok(crate::sync_bundle::WebDavPushResult {
      remote_url,
      account_count,
      cookie_account_count,
      size_bytes,
    })
  }

  pub async fn pull_webdav_sync(
    self: &Arc<Self>,
    app: &AppHandle,
    url: String,
    username: String,
    password: String,
    filename: Option<String>,
    passphrase: String,
    include_proxy: bool,
  ) -> Result<ImportSyncBundleResponse, String> {
    let _ = crate::sync_bundle::normalize_webdav_target(&url, filename.as_deref())?;
    let _ = crate::sync_bundle::validate_sync_passphrase(&passphrase)?;
    let _guard = self.webdav_sync_lock.lock().await;
    let encrypted = crate::sync_bundle::download_webdav_bundle(
      app,
      &url,
      &username,
      &password,
      filename.as_deref(),
    )
    .await?;
    let payload = crate::sync_bundle::decrypt_sync_bundle(&encrypted, &passphrase)?;
    let exported_at = payload.exported_at_ms;
    let _ = self
      .persist_webdav_config(
        app,
        &url,
        &username,
        &password,
        filename.as_deref(),
        Some(&passphrase),
        Some(exported_at),
        Some("已从 WebDAV 拉取并合并"),
      )
      .await;
    self.apply_sync_bundle(app, payload, include_proxy).await
  }

  #[allow(clippy::too_many_arguments)]
  pub async fn update_webdav_auto_sync(
    &self,
    app: &AppHandle,
    url: &str,
    username: &str,
    password: &str,
    filename: Option<&str>,
    sync_passphrase: &str,
    auto_sync_enabled: bool,
    auto_pull_on_startup: bool,
    auto_push_interval_mins: u16,
    auto_include_proxy: bool,
  ) -> Result<ManagerSnapshot, String> {
    let clean_url = url.trim().to_string();
    let clean_file = filename
      .map(str::trim)
      .filter(|s| !s.is_empty())
      .unwrap_or("maam-sync.maam")
      .to_string();
    let clean_pass = sync_passphrase.to_string();
    if auto_sync_enabled {
      let _ = crate::sync_bundle::normalize_webdav_target(&clean_url, Some(&clean_file))?;
      let _ = crate::sync_bundle::validate_sync_passphrase(&clean_pass)?;
    }
    let interval = auto_push_interval_mins.clamp(1, 1440);
    let snap = {
      let mut locked = self.inner.lock().await;
      let previous = locked.store.settings.webdav.clone();
      let mut next = previous.clone();
      next.url = clean_url;
      next.username = username.trim().to_string();
      next.password = password.to_string();
      next.filename = clean_file;
      next.sync_passphrase = clean_pass;
      next.auto_sync_enabled = auto_sync_enabled;
      next.auto_pull_on_startup = auto_pull_on_startup;
      next.auto_push_interval_mins = interval;
      next.auto_include_proxy = auto_include_proxy;
      next.last_sync_status = if auto_sync_enabled {
        format!("已开启自动同步（每 {interval} 分钟）")
      } else {
        "自动同步已关闭".to_string()
      };
      locked.store.settings.webdav = next;
      if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
        locked.store.settings.webdav = previous;
        return Err(err);
      }
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
    Ok(snap)
  }

  async fn update_webdav_sync_meta(
    &self,
    app: &AppHandle,
    sync_at_ms: Option<u64>,
    remote_exported_at_ms: Option<u64>,
    status: String,
  ) {
    let snap_opt = {
      let mut locked = self.inner.lock().await;
      let w = &mut locked.store.settings.webdav;
      if let Some(ts) = sync_at_ms {
        w.last_sync_at_ms = ts;
      }
      if let Some(rts) = remote_exported_at_ms {
        if rts > w.last_remote_exported_at_ms {
          w.last_remote_exported_at_ms = rts;
        }
      }
      w.last_sync_status = status;
      if save_store_atomic(&locked.store_path, &locked.store).is_ok() {
        Some(Self::snapshot_from_locked(&locked))
      } else {
        None
      }
    };
    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
    }
  }

  async fn run_webdav_auto_pull_if_enabled(self: &Arc<Self>, app: &AppHandle) {
    let cfg = {
      let locked = self.inner.lock().await;
      if !locked.conflicts.is_empty() {
        return;
      }
      locked.store.settings.webdav.clone()
    };
    if !cfg.auto_sync_enabled
      || !cfg.auto_pull_on_startup
      || cfg.url.trim().is_empty()
      || cfg.sync_passphrase.trim().len() < 4
    {
      return;
    }
    let _guard = self.webdav_sync_lock.lock().await;
    let encrypted = match crate::sync_bundle::download_webdav_bundle(
      app,
      &cfg.url,
      &cfg.username,
      &cfg.password,
      Some(cfg.filename.as_str()),
    )
    .await
    {
      Ok(data) => data,
      Err(err) => {
        if err.contains("404") || err.contains("不存在") {
          self
            .update_webdav_sync_meta(app, None, None, "云端尚无备份，变更后将自动创建".to_string())
            .await;
        } else {
          self
            .update_webdav_sync_meta(app, None, None, format!("启动自动拉取跳过：{err}"))
            .await;
        }
        return;
      }
    };
    let payload = match crate::sync_bundle::decrypt_sync_bundle(&encrypted, &cfg.sync_passphrase) {
      Ok(p) => p,
      Err(err) => {
        self
          .update_webdav_sync_meta(app, None, None, format!("自动解密失败：{err}"))
          .await;
        return;
      }
    };
    let remote_ts = payload.exported_at_ms;
    if remote_ts <= cfg.last_remote_exported_at_ms {
      self
        .update_webdav_sync_meta(app, Some(now_ms()), None, "启动检查：本地已是最新".to_string())
        .await;
      return;
    }
    match self
      .apply_sync_bundle(app, payload, cfg.auto_include_proxy)
      .await
    {
      Ok(res) => {
        let mut locked = self.inner.lock().await;
        locked.notice = None;
        drop(locked);
        self
          .update_webdav_sync_meta(
            app,
            Some(now_ms()),
            Some(remote_ts),
            format!(
              "启动已自动合并（新增 {} / 更新 {} 账号）",
              res.summary.added_accounts, res.summary.updated_accounts
            ),
          )
          .await;
      }
      Err(err) => {
        self
          .update_webdav_sync_meta(app, None, None, format!("启动自动合并失败：{err}"))
          .await;
      }
    }
  }

  async fn run_webdav_auto_push_if_dirty(self: &Arc<Self>, app: &AppHandle) {
    let cur_ver = self.store_mutation_version.load(Ordering::SeqCst);
    let pushed_ver = self.last_pushed_mutation_version.load(Ordering::SeqCst);
    if cur_ver == 0 || cur_ver == pushed_ver {
      return;
    }
    let cfg = {
      let locked = self.inner.lock().await;
      if !locked.conflicts.is_empty() {
        return;
      }
      locked.store.settings.webdav.clone()
    };
    if !cfg.auto_sync_enabled
      || cfg.url.trim().is_empty()
      || cfg.sync_passphrase.trim().len() < 4
    {
      return;
    }
    let interval_ms = u64::from(cfg.auto_push_interval_mins.max(1)) * 60_000;
    let now = now_ms();
    if cfg.last_sync_at_ms > 0 && now.saturating_sub(cfg.last_sync_at_ms) < interval_ms {
      return;
    }

    let _guard = self.webdav_sync_lock.lock().await;
    let mut remote_ts_seen = cfg.last_remote_exported_at_ms;
    // 先检查云端是否有更新版本，若有则先增量合并防覆盖
    if let Ok(encrypted_remote) = crate::sync_bundle::download_webdav_bundle(
      app,
      &cfg.url,
      &cfg.username,
      &cfg.password,
      Some(cfg.filename.as_str()),
    )
    .await
    {
      if let Ok(remote_payload) =
        crate::sync_bundle::decrypt_sync_bundle(&encrypted_remote, &cfg.sync_passphrase)
      {
        if remote_payload.exported_at_ms > remote_ts_seen {
          remote_ts_seen = remote_payload.exported_at_ms;
          if self
            .apply_sync_bundle(app, remote_payload, cfg.auto_include_proxy)
            .await
            .is_ok()
          {
            let mut locked = self.inner.lock().await;
            locked.notice = None;
          }
        }
      }
    }

    let target_ver = self.store_mutation_version.load(Ordering::SeqCst);
    let (payload, _) = match self
      .build_sync_bundle_payload(app, cfg.auto_include_proxy, None)
      .await
    {
      Ok(v) => v,
      Err(err) => {
        self
          .update_webdav_sync_meta(app, None, Some(remote_ts_seen), format!("自动同步打包失败：{err}"))
          .await;
        return;
      }
    };
    let new_exported_at = payload.exported_at_ms;
    let encrypted = match crate::sync_bundle::encrypt_sync_bundle(&payload, &cfg.sync_passphrase) {
      Ok(b) => b,
      Err(err) => {
        self
          .update_webdav_sync_meta(app, None, Some(remote_ts_seen), format!("自动加密失败：{err}"))
          .await;
        return;
      }
    };
    match crate::sync_bundle::upload_webdav_bundle(
      app,
      &cfg.url,
      &cfg.username,
      &cfg.password,
      Some(cfg.filename.as_str()),
      encrypted,
    )
    .await
    {
      Ok(_) => {
        self
          .last_pushed_mutation_version
          .store(target_ver, Ordering::SeqCst);
        self
          .update_webdav_sync_meta(
            app,
            Some(now_ms()),
            Some(new_exported_at.max(remote_ts_seen)),
            "自动静默同步完成".to_string(),
          )
          .await;
      }
      Err(err) => {
        self
          .update_webdav_sync_meta(app, None, Some(remote_ts_seen), format!("自动上传失败：{err}"))
          .await;
      }
    }
  }

  pub async fn set_modal_active(
    &self,
    app: &AppHandle,
    active: bool,
  ) -> Result<ManagerSnapshot, String> {
    let mut locked = self.inner.lock().await;
    locked.modal_active = active;
    #[cfg(desktop)]
    Self::apply_desktop_layout_locked(app, &locked);
    #[cfg(not(desktop))]
    let _ = app;
    Ok(Self::snapshot_from_locked(&locked))
  }

  pub fn ui_zoom_factor(&self) -> f64 {
    (normalize_ui_zoom_percent(self.ui_zoom_percent.load(Ordering::SeqCst)) as f64) / 100.0
  }

  fn apply_ui_zoom_to_webviews(app: &AppHandle, zoom_percent: u16, warm_labels: &[String]) {
    let factor = (normalize_ui_zoom_percent(zoom_percent) as f64) / 100.0;
    #[cfg(desktop)]
    if let Some(mgr_wv) = app.get_webview("manager") {
      let _ = mgr_wv.set_zoom(factor);
    }
    #[cfg(target_os = "ios")]
    {
      use tauri::Manager;
      if let Some(mgr_wv) = app.get_webview_window("manager") {
        let _ = mgr_wv.set_zoom(factor);
      }
    }
    #[cfg(target_os = "android")]
    let _ = (app, factor);
    #[cfg(desktop)]
    for label in warm_labels {
      if let Some(wv) = app.get_webview(label) {
        let _ = wv.set_zoom(factor);
      }
    }
    #[cfg(not(desktop))]
    let _ = warm_labels;
  }

  pub async fn set_ui_zoom(
    &self,
    app: &AppHandle,
    zoom_percent: u16,
    persist: bool,
  ) -> Result<ManagerSnapshot, String> {
    let next = normalize_ui_zoom_percent(zoom_percent);
    let (snap, warm_labels) = {
      let mut locked = self.inner.lock().await;
      #[cfg(desktop)]
      let labels = locked
        .warm_pool
        .values()
        .flat_map(|e| {
          std::iter::once(e.webview_label.clone()).chain(e.popup_label.clone().into_iter())
        })
        .collect::<Vec<_>>();
      #[cfg(not(desktop))]
      let labels: Vec<String> = Vec::new();
      if persist {
        let previous = locked.store.settings.clone();
        locked.store.settings.ui_zoom_percent = next;
        if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
          locked.store.settings = previous;
          return Err(err);
        }
        self.ui_zoom_percent.store(next, Ordering::SeqCst);
        self.mark_store_dirty();
      }
      (Self::snapshot_from_locked(&locked), labels)
    };
    Self::apply_ui_zoom_to_webviews(app, next, &warm_labels);
    if persist {
      self.emit_snapshot(app, &snap);
    }
    Ok(snap)
  }

  pub async fn set_desktop_drawer_open(
    &self,
    app: &AppHandle,
    open: bool,
  ) -> Result<(), String> {
    let mut locked = self.inner.lock().await;
    locked.desktop_drawer_open = open;
    #[cfg(desktop)]
    Self::apply_desktop_layout_locked(app, &locked);
    #[cfg(not(desktop))]
    let _ = app;
    Ok(())
  }

  pub async fn set_desktop_left_pane_width(
    &self,
    app: &AppHandle,
    width: f64,
    top_offset: Option<f64>,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
  ) -> Result<(), String> {
    let clamped_width = if width.is_finite() {
      width.clamp(0.0, 900.0)
    } else {
      LEFT_PANE_WIDTH
    };
    let clamped_top = top_offset.and_then(|v| {
      if v.is_finite() {
        Some(v.clamp(0.0, 200.0))
      } else {
        None
      }
    });

    #[cfg(desktop)]
    let (next_zoom_x, next_zoom_y) = {
      let win_dims = app.get_window("main").and_then(|main_win| {
        let phys = main_win.inner_size().ok()?;
        let scale = main_win.scale_factor().ok()?;
        if scale > 0.0 {
          Some(((phys.width as f64) / scale, (phys.height as f64) / scale))
        } else {
          None
        }
      });
      if let Some((win_w, win_h)) = win_dims {
        let zx = viewport_width
          .filter(|v| v.is_finite() && *v > 100.0)
          .map(|vw| (win_w / vw).clamp(0.5, 3.0));
        let zy = viewport_height
          .filter(|v| v.is_finite() && *v > 100.0)
          .map(|vh| (win_h / vh).clamp(0.5, 3.0));
        (zx, zy)
      } else {
        (None, None)
      }
    };
    #[cfg(not(desktop))]
    let (next_zoom_x, next_zoom_y): (Option<f64>, Option<f64>) = {
      let _ = (viewport_width, viewport_height);
      (None, None)
    };

    let mut locked = self.inner.lock().await;
    let mut changed = (locked.desktop_left_pane_width - clamped_width).abs() >= 0.25;
    locked.desktop_left_pane_width = clamped_width;

    if let Some(t) = clamped_top {
      if (locked.desktop_top_offset - t).abs() >= 0.25 {
        changed = true;
      }
      locked.desktop_top_offset = t;
    }
    if let Some(zx) = next_zoom_x {
      if (locked.desktop_css_zoom_x - zx).abs() >= 0.005 {
        changed = true;
      }
      locked.desktop_css_zoom_x = zx;
    }
    if let Some(zy) = next_zoom_y {
      if (locked.desktop_css_zoom_y - zy).abs() >= 0.005 {
        changed = true;
      }
      locked.desktop_css_zoom_y = zy;
    }

    if !changed {
      return Ok(());
    }
    #[cfg(desktop)]
    Self::apply_desktop_layout_locked(app, &locked);
    #[cfg(not(desktop))]
    let _ = app;
    Ok(())
  }

  #[cfg(desktop)]
  fn hark_webview_bg_color(effective_dark: bool) -> tauri::webview::Color {
    if effective_dark {
      tauri::webview::Color(17, 17, 17, 255)
    } else {
      tauri::webview::Color(243, 243, 243, 255)
    }
  }

  #[cfg(desktop)]
  fn build_hark_theme_override_js(effective_dark: bool) -> String {
    let init_flag = if effective_dark { "true" } else { "false" };
    format!(
      r#"(() => {{
        const STYLE_ID = '__maam_hark_theme';
        const ATTR = 'data-maam-hark-bg';
        const SCRIM_ATTR = 'data-maam-hark-scrim';
        const PSEUDO_ATTR = 'data-maam-hark-pseudo';
        const INK_ATTR = 'data-maam-hark-ink';
        let currentDark = {init_flag};
        let observer = null;
        let rafPending = false;
        let scanTimer = null;

        const isHarkHost = () => {{
          const host = (location.hostname || '').toLowerCase();
          return host === 'app.hark.com' || host.endsWith('.hark.com');
        }};

        const ensureStyle = () => {{
          let st = document.getElementById(STYLE_ID);
          if (!st && (document.head || document.documentElement)) {{
            st = document.createElement('style');
            st.id = STYLE_ID;
            st.textContent = `
              html, body, #__next, #root {{
                background: #F3F3F3 !important;
                background-image: none !important;
                box-shadow: none !important;
              }}
              [${{ATTR}}="1"] {{
                background: #F3F3F3 !important;
                background-color: #F3F3F3 !important;
                background-image: none !important;
                box-shadow: none !important;
              }}
              [${{SCRIM_ATTR}}="1"] {{
                background: transparent !important;
                background-color: transparent !important;
                background-image: none !important;
                box-shadow: none !important;
              }}
              [${{PSEUDO_ATTR}}="1"]::before,
              [${{PSEUDO_ATTR}}="1"]::after {{
                background: transparent !important;
                background-color: transparent !important;
                background-image: none !important;
                box-shadow: none !important;
              }}
              canvas[${{ATTR}}="1"], img[${{ATTR}}="1"], video[${{ATTR}}="1"], svg[${{ATTR}}="1"] {{
                opacity: 0 !important;
              }}
              [${{INK_ATTR}}="1"] {{
                color: #1f2329 !important;
                text-shadow: none !important;
              }}
            `;
            (document.head || document.documentElement).appendChild(st);
          }}
        }};

        const clearOverrides = () => {{
          const st = document.getElementById(STYLE_ID);
          if (st && st.parentNode) st.parentNode.removeChild(st);
          document.querySelectorAll('[' + ATTR + ']').forEach((el) => el.removeAttribute(ATTR));
          document.querySelectorAll('[' + SCRIM_ATTR + ']').forEach((el) => el.removeAttribute(SCRIM_ATTR));
          document.querySelectorAll('[' + PSEUDO_ATTR + ']').forEach((el) => el.removeAttribute(PSEUDO_ATTR));
          document.querySelectorAll('[' + INK_ATTR + ']').forEach((el) => el.removeAttribute(INK_ATTR));
        }};

        const isDarkBg = (bgStr) => {{
          if (!bgStr || bgStr === 'transparent' || bgStr === 'none') return false;
          const m = bgStr.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,/\s]+([\d.]+%?))?\s*\)/i);
          if (m) {{
            let a = 1;
            if (m[4] !== undefined) {{
              a = m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
            }}
            if (!(a > 0.12)) return false;
            const lum = 0.299 * Number(m[1]) + 0.587 * Number(m[2]) + 0.114 * Number(m[3]);
            return lum < 110;
          }}
          const ok = bgStr.match(/oklch\(\s*([\d.]+%?)(?:[^/)]*(?:\/\s*([\d.]+%?))?)?\s*\)/i);
          if (ok) {{
            const l = ok[1].endsWith('%') ? parseFloat(ok[1]) / 100 : parseFloat(ok[1]);
            let a = 1;
            if (ok[2] !== undefined) {{
              a = ok[2].endsWith('%') ? parseFloat(ok[2]) / 100 : parseFloat(ok[2]);
            }}
            return a > 0.12 && l < 0.45;
          }}
          return false;
        }};

        const hasDarkShadow = (shadowStr) => {{
          if (!shadowStr || shadowStr === 'none') return false;
          const parts = shadowStr.split(/,(?![^(]*\))/);
          for (let i = 0; i < parts.length; i += 1) {{
            const part = parts[i];
            const cm = part.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,/\s]+([\d.]+%?))?\s*\)/i);
            if (!cm) continue;
            let a = 1;
            if (cm[4] !== undefined) {{
              a = cm[4].endsWith('%') ? parseFloat(cm[4]) / 100 : parseFloat(cm[4]);
            }}
            if (!(a > 0.1)) continue;
            const lum = 0.299 * Number(cm[1]) + 0.587 * Number(cm[2]) + 0.114 * Number(cm[3]);
            if (lum >= 110) continue;
            const stripped = part.replace(/rgba?\([^)]*\)/gi, ' ');
            const pxMatches = stripped.match(/-?[\d.]+px/g) || [];
            const nums = pxMatches.map((v) => Math.abs(parseFloat(v)));
            const blurOrSpread = (nums[2] || 0) >= 12 || (nums[3] || 0) >= 12;
            if (blurOrSpread) return true;
          }}
          return false;
        }};

        const isGradientOrImg = (bgImg) => Boolean(bgImg && bgImg !== 'none');

        const styleHasMaskEffect = (cs) => {{
          if (!cs) return false;
          return isGradientOrImg(cs.backgroundImage) || isDarkBg(cs.backgroundColor) || hasDarkShadow(cs.boxShadow);
        }};

        const isLightTextColor = (colorStr) => {{
          if (!colorStr || colorStr === 'transparent') return false;
          const m = colorStr.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)(?:[,/\s]+([\d.]+%?))?\s*\)/i);
          if (m) {{
            let a = 1;
            if (m[4] !== undefined) {{
              a = m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
            }}
            if (!(a > 0.35)) return false;
            const lum = 0.299 * Number(m[1]) + 0.587 * Number(m[2]) + 0.114 * Number(m[3]);
            return lum > 200;
          }}
          const ok = colorStr.match(/oklch\(\s*([\d.]+%?)(?:[^/)]*(?:\/\s*([\d.]+%?))?)?\s*\)/i);
          if (ok) {{
            const l = ok[1].endsWith('%') ? parseFloat(ok[1]) / 100 : parseFloat(ok[1]);
            let a = 1;
            if (ok[2] !== undefined) {{
              a = ok[2].endsWith('%') ? parseFloat(ok[2]) / 100 : parseFloat(ok[2]);
            }}
            return a > 0.35 && l > 0.8;
          }}
          return false;
        }};

        const hasOpaqueDarkAncestor = (el) => {{
          let cur = el;
          while (cur && cur.nodeType === 1 && cur !== document.documentElement && cur !== document.body) {{
            if (cur.getAttribute(ATTR) !== '1' && cur.getAttribute(SCRIM_ATTR) !== '1') {{
              const cs = getComputedStyle(cur);
              if (cs && isDarkBg(cs.backgroundColor)) return true;
            }}
            cur = cur.parentElement;
          }}
          return false;
        }};

        const hasDirectText = (el) => {{
          for (let n = el.firstChild; n; n = n.nextSibling) {{
            if (n.nodeType === 3 && n.textContent && n.textContent.trim().length > 0) return true;
          }}
          return false;
        }};

        const scanBackdrops = () => {{
          rafPending = false;
          if (!isHarkHost() || currentDark || !document.body) return;
          ensureStyle();
          const vw = window.innerWidth || 1000;
          const vh = window.innerHeight || 700;
          const candidates = document.querySelectorAll('div, header, footer, nav, section, aside, main, canvas, img, video, svg');
          for (let i = 0; i < candidates.length; i += 1) {{
            const el = candidates[i];
            if (!el || el.nodeType !== 1) continue;
            if (el.closest('[role="dialog"], [aria-modal="true"]')) continue;
            const rect = el.getBoundingClientRect ? el.getBoundingClientRect() : null;
            if (!rect || rect.width <= 0 || rect.height <= 0) continue;
            const isFullScreen = rect.width >= vw * 0.85 && rect.height >= vh * 0.85;
            const isEdgeBand =
              rect.width >= vw * 0.72 &&
              rect.height < vh * 0.85 &&
              (rect.top <= 48 || rect.bottom >= vh - 48);
            if (!isFullScreen && !isEdgeBand) continue;
            const tag = el.tagName;
            const cs = getComputedStyle(el);
            if (!cs) continue;
            if (tag === 'CANVAS' || tag === 'IMG' || tag === 'VIDEO' || tag === 'SVG') {{
              const z = parseInt(cs.zIndex || '0', 10);
              if (isFullScreen && (cs.pointerEvents === 'none' || !Number.isFinite(z) || z <= 1)) {{
                el.setAttribute(ATTR, '1');
              }} else if (isEdgeBand && cs.pointerEvents === 'none') {{
                el.setAttribute(ATTR, '1');
              }}
              continue;
            }}
            if (styleHasMaskEffect(cs)) {{
              el.setAttribute(isFullScreen ? ATTR : SCRIM_ATTR, '1');
            }}
            const beforeCs = getComputedStyle(el, '::before');
            const afterCs = getComputedStyle(el, '::after');
            if (styleHasMaskEffect(beforeCs) || styleHasMaskEffect(afterCs)) {{
              el.setAttribute(PSEUDO_ATTR, '1');
            }}
          }}
          const textNodes = document.querySelectorAll('div, span, p, time, h1, h2, h3, h4, label, small');
          for (let i = 0; i < textNodes.length; i += 1) {{
            const el = textNodes[i];
            if (!el || el.nodeType !== 1) continue;
            if (el.closest('[role="dialog"], [aria-modal="true"], button, a, input, textarea, svg')) continue;
            if (!hasDirectText(el)) continue;
            const cs = getComputedStyle(el);
            if (cs && isLightTextColor(cs.color) && !hasOpaqueDarkAncestor(el)) {{
              el.setAttribute(INK_ATTR, '1');
            }} else if (el.hasAttribute(INK_ATTR)) {{
              el.removeAttribute(INK_ATTR);
            }}
          }}
        }};

        const scheduleScan = () => {{
          if (currentDark || rafPending || scanTimer !== null) return;
          scanTimer = setTimeout(() => {{
            scanTimer = null;
            if (currentDark || rafPending) return;
            rafPending = true;
            requestAnimationFrame(scanBackdrops);
          }}, 100);
        }};

        window.__maamApplyHarkTheme = (isDark) => {{
          currentDark = Boolean(isDark);
          if (!isHarkHost()) return;
          if (currentDark) {{
            if (scanTimer !== null) {{ clearTimeout(scanTimer); scanTimer = null; }}
            if (observer) {{ observer.disconnect(); observer = null; }}
            clearOverrides();
            return;
          }}
          ensureStyle();
          scanBackdrops();
          if (!observer && document.documentElement) {{
            observer = new MutationObserver(scheduleScan);
            observer.observe(document.documentElement, {{ childList: true, subtree: true, attributes: true, attributeFilter: ['class', 'style'] }});
          }}
        }};

        if (document.readyState === 'loading') {{
          document.addEventListener('DOMContentLoaded', () => window.__maamApplyHarkTheme(currentDark), {{ once: true }});
        }} else {{
          window.__maamApplyHarkTheme(currentDark);
        }}
        window.addEventListener('load', () => window.__maamApplyHarkTheme(currentDark));
      }})();"#
    )
  }

  pub async fn set_app_theme(
    &self,
    app: &AppHandle,
    mode: &str,
    effective_dark: bool,
  ) -> Result<(), String> {
    let mut locked = self.inner.lock().await;
    locked.desktop_effective_dark = effective_dark;
    #[cfg(desktop)]
    {
      let theme = match mode.trim() {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
      };
      if let Some(main_win) = app.get_window("main") {
        let _ = main_win.set_theme(theme);
      }
      let bg = Self::hark_webview_bg_color(effective_dark);
      let eval_js = format!(
        "window.__maamApplyHarkTheme && window.__maamApplyHarkTheme({});",
        if effective_dark { "true" } else { "false" }
      );
      for (key, entry) in &locked.warm_pool {
        if key.provider_id.is_hark() {
          if let Some(wv) = app.get_webview(&entry.webview_label) {
            let _ = wv.set_background_color(Some(bg));
            let _ = wv.eval(&eval_js);
          }
        }
      }
    }
    #[cfg(not(desktop))]
    let _ = (app, mode);
    Ok(())
  }

  pub async fn open_official_site(
    &self,
    app: &AppHandle,
    raw_provider: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let homepage = {
      let locked = self.inner.lock().await;
      let _ = locked;
      resolve_provider(&provider_id)
        .ok_or_else(|| "未找到对应的服务配置".to_string())?
        .info
        .homepage_url
    };

    #[cfg(desktop)]
    {
      let _ = app;
      platform::open_external_browser(&homepage)?;
    }
    #[cfg(mobile)]
    {
      crate::platform::mobile::open_external_url(app, &homepage).await?;
    }

    Ok(self.get_snapshot().await)
  }

  pub async fn resolve_uuid_conflict(
    &self,
    keep_provider_raw: &str,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let keep_provider =
      ProviderId::parse(keep_provider_raw).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;

    let mut locked = self.inner.lock().await;
    let mut kept_first = false;
    for acc in &mut locked.store.accounts {
      if acc.uuid == uuid {
        if acc.provider_id == keep_provider && !kept_first {
          kept_first = true;
        } else {
          acc.uuid = Uuid::new_v4().hyphenated().to_string();
        }
      }
    }
    locked.conflicts = detect_conflicts(&locked.store.accounts);
    if locked.conflicts.is_empty() {
      locked.notice = None;
    }
    save_store_atomic(&locked.store_path, &locked.store)?;
    Ok(Self::snapshot_from_locked(&locked))
  }

  pub async fn dismiss_notice(&self) -> ManagerSnapshot {
    let mut locked = self.inner.lock().await;
    locked.notice = None;
    Self::snapshot_from_locked(&locked)
  }

  pub async fn switch_account(
    self: &Arc<Self>,
    app: &AppHandle,
    raw_provider: &str,
    raw_uuid: &str,
  ) -> Result<ManagerSnapshot, String> {
    let provider_id = ProviderId::parse(raw_provider).ok_or_else(|| "无效的服务标识".to_string())?;
    let uuid = normalize_uuid(raw_uuid).ok_or_else(|| "无效的账号 UUID".to_string())?;
    let key = AccountKey { provider_id, uuid };
    self.switch_account_internal(app, key, false).await
  }

  pub async fn switch_account_by_index(
    self: &Arc<Self>,
    app: &AppHandle,
    index_1_based: u8,
  ) -> Result<ManagerSnapshot, String> {
    if index_1_based == 0 {
      return Ok(self.get_snapshot().await);
    }
    let (provider_id, target_uuid) = {
      let locked = self.inner.lock().await;
      let pid = locked.selected_provider_id.clone();
      let accounts: Vec<_> = locked
        .store
        .accounts
        .iter()
        .filter(|a| a.provider_id == pid)
        .collect();
      let idx = (index_1_based - 1) as usize;
      if let Some(acc) = accounts.get(idx) {
        (pid, acc.uuid.clone())
      } else {
        return Ok(Self::snapshot_from_locked(&locked));
      }
    };
    self.switch_account(app, provider_id.as_str(), &target_uuid).await
  }

  pub async fn trigger_silent_sync(self: &Arc<Self>, app: &AppHandle, force: bool) {
    let now = now_ms();
    let (isolate_same_proxy, interval_mins) = {
      let locked = self.inner.lock().await;
      (
        locked.store.settings.isolate_same_proxy_keep_alive,
        locked.store.settings.silent_sync_interval_mins,
      )
    };
    if !force {
      if interval_mins == 0 {
        return;
      }
      let cooldown_ms = (interval_mins as u64) * 60_000;
      let last = self.last_sync_timestamp.load(Ordering::SeqCst);
      if now > last && now - last < cooldown_ms {
        return;
      }
    }
    self.last_sync_timestamp.store(now, Ordering::SeqCst);

    #[cfg(not(desktop))]
    {
      let _ = isolate_same_proxy;
      let (cue_uuids, lw_keys): (Vec<String>, Vec<AccountKey>) = {
        let locked = self.inner.lock().await;
        let cues = locked
          .store
          .accounts
          .iter()
          .filter(|a| a.provider_id.is_cue() && a.auth_state == AuthState::Authenticated)
          .map(|a| a.uuid.clone())
          .collect();
        let lws = locked
          .store
          .accounts
          .iter()
          .filter(|a| {
            a.auth_state == AuthState::Authenticated
              && a.lightweight_chat
              && (a.provider_id.is_hark()
                || a.provider_id.is_muse()
                || a.provider_id.is_xiaodou()
                || a.provider_id.is_dot())
          })
          .map(|a| AccountKey {
            provider_id: a.provider_id.clone(),
            uuid: a.uuid.clone(),
          })
          .collect();
        (cues, lws)
      };
      for uuid in cue_uuids {
        let mgr_cue = Arc::clone(self);
        let app_cue = app.clone();
        tauri::async_runtime::spawn(async move {
          let _ = mgr_cue.refresh_cue_account_status(&app_cue, &uuid).await;
        });
      }
      for key in lw_keys {
        let mgr_lw = Arc::clone(self);
        let app_lw = app.clone();
        tauri::async_runtime::spawn(async move {
          let _ = mgr_lw.refresh_lightweight_account_status(&app_lw, key, false).await;
        });
      }
    }

    #[cfg(desktop)]
    {
      let warm_targets = {
        let mut locked = self.inner.lock().await;
        if force {
          locked.prewarm_failed.clear();
        }
        let active_key = locked.active_slot.as_ref().map(|s| s.account_key.clone());
        locked
          .warm_pool
          .iter()
          .filter(|(k, _)| force || !isolate_same_proxy || active_key.as_ref() == Some(*k))
          .map(|(k, v)| (k.clone(), v.webview_label.clone(), v.view_instance_id))
          .collect::<Vec<_>>()
      };

      #[cfg(target_os = "macos")]
      let warm_set: HashSet<AccountKey> = warm_targets.iter().map(|(k, _, _)| k.clone()).collect();

      for (idx, (key, wv_label, vid)) in warm_targets.into_iter().enumerate() {
        if idx > 0 {
          tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        }
        if let Some(wv) = app.get_webview(&wv_label) {
          let _ = wv.eval(r#"(() => {
            try {
              if (typeof window.__maamVerifySession === 'function') {
                window.__maamVerifySession(true);
              }
              if (typeof window.__maamRefreshBackendQuota === 'function') {
                window.__maamRefreshBackendQuota(true);
              }
            } catch (_) {}
          })()"#);

          let mgr = Arc::clone(self);
          let app_handle = app.clone();
          tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(850)).await;
            if let Some(probe) = Self::eval_identity_probe(&wv).await {
              if probe.is_auth {
                let resolved_identity = if !probe.email.is_empty() {
                  Some(probe.email)
                } else if !probe.typed.is_empty() {
                  Some(probe.typed)
                } else {
                  let locked = mgr.inner.lock().await;
                  locked.cookie_identity_hints.get(&key).cloned()
                };
                let soft_identity = if resolved_identity.is_none() && !probe.display_name.is_empty() {
                  Some(probe.display_name)
                } else {
                  None
                };
                let (just_authenticated, _) = mgr
                  .apply_detected_metadata(
                    &app_handle,
                    key.clone(),
                    vid,
                    resolved_identity,
                    soft_identity,
                    if probe.avatar.is_empty() {
                      None
                    } else {
                      Some(probe.avatar)
                    },
                    if probe.quota_text.is_empty() {
                      None
                    } else {
                      Some(probe.quota_text)
                    },
                    probe.quota_pct,
                    probe.quota_detail,
                  )
                  .await;
                mgr
                  .refresh_account_cookie_expiry(&app_handle, key, force || just_authenticated)
                  .await;
              } else if probe.logged_out {
                let was_auth = {
                  let locked = mgr.inner.lock().await;
                  locked.store.accounts.iter().any(|a| {
                    a.provider_id == key.provider_id
                      && a.uuid == key.uuid
                      && a.auth_state == AuthState::Authenticated
                  })
                };
                mgr.apply_logged_out_state(&app_handle, key.clone(), vid).await;
                if probe.stale_session && was_auth && probe.typed.is_empty() {
                  if key.provider_id.is_muse() {
                    if let Ok(u) = Url::parse("https://muse.ai/api/logout") {
                      let _ = wv.navigate(u);
                    }
                  } else if key.provider_id.is_hark() {
                    if let Ok(u) = Url::parse("https://app.hark.com/login") {
                      let _ = wv.navigate(u);
                    }
                  } else if key.provider_id.is_cue() {
                    if let Ok(u) = Url::parse("https://cue.im/login?from=desktop&type=signIn&desktopAgents=1&redirectUrl=https%3A%2F%2Fcue.im%2Flogin-success%3FdesktopAgents%3D1%26agentsScheme%3Dcue") {
                      let _ = wv.navigate(u);
                    }
                  } else if key.provider_id.is_xiaodou() {
                    if let Ok(u) = Url::parse("https://www.doubao.com/") {
                      let _ = wv.navigate(u);
                    }
                  } else if key.provider_id.is_dot() {
                    if let Ok(u) = Url::parse("https://chatgpt.com/dots") {
                      let _ = wv.navigate(u);
                    }
                  }
                }
              } else if !probe.page_error.is_empty() {
                mgr
                  .apply_page_error_state(&app_handle, key, vid, probe.page_error)
                  .await;
              }
            }
          });
        }
      }

      #[cfg(target_os = "macos")]
      {
        let cold_auth_keys: Vec<AccountKey> = {
          let locked = self.inner.lock().await;
          locked
            .store
            .accounts
            .iter()
            .filter(|a| a.auth_state == AuthState::Authenticated && !a.provider_id.is_cue())
            .map(|a| AccountKey {
              provider_id: a.provider_id.clone(),
              uuid: a.uuid.clone(),
            })
            .filter(|k| !warm_set.contains(k))
            .collect()
        };
        for key in cold_auth_keys {
          let mgr_cold = Arc::clone(self);
          let app_cold = app.clone();
          tauri::async_runtime::spawn(async move {
            mgr_cold.refresh_account_cookie_expiry(&app_cold, key, force).await;
          });
        }
      }

      {
        let (cue_uuids, lw_keys): (Vec<String>, Vec<AccountKey>) = {
          let locked = self.inner.lock().await;
          let cues = locked
            .store
            .accounts
            .iter()
            .filter(|a| a.provider_id.is_cue() && a.auth_state == AuthState::Authenticated)
            .map(|a| a.uuid.clone())
            .collect();
          let lws = locked
            .store
            .accounts
            .iter()
            .filter(|a| {
              a.auth_state == AuthState::Authenticated
                && a.lightweight_chat
                && (a.provider_id.is_hark()
                  || a.provider_id.is_muse()
                  || a.provider_id.is_xiaodou()
                  || a.provider_id.is_dot())
            })
            .map(|a| AccountKey {
              provider_id: a.provider_id.clone(),
              uuid: a.uuid.clone(),
            })
            .collect();
          (cues, lws)
        };
        for uuid in cue_uuids {
          let mgr_cue = Arc::clone(self);
          let app_cue = app.clone();
          tauri::async_runtime::spawn(async move {
            let _ = mgr_cue.refresh_cue_account_status(&app_cue, &uuid).await;
          });
        }
        for key in lw_keys {
          let mgr_lw = Arc::clone(self);
          let app_lw = app.clone();
          tauri::async_runtime::spawn(async move {
            let _ = mgr_lw.refresh_lightweight_account_status(&app_lw, key, false).await;
          });
        }
      }

      if force || !isolate_same_proxy {
        let mgr_prewarm = Arc::clone(self);
        let app_prewarm = app.clone();
        tauri::async_runtime::spawn(async move {
          mgr_prewarm.prewarm_next_cold_account(&app_prewarm).await;
        });
      }
    }
  }

  async fn switch_account_internal(
    self: &Arc<Self>,
    app: &AppHandle,
    key: AccountKey,
    is_cold_start: bool,
  ) -> Result<ManagerSnapshot, String> {
    {
      let locked = self.inner.lock().await;
      if locked.active_group_id.is_none() {
        if let Some(slot) = &locked.active_slot {
          if slot.committed && slot.account_key == key && !is_cold_start {
            #[cfg(desktop)]
            return Ok(Self::snapshot_from_locked(&locked));
          }
        }
      }
    }

    let next_seq = self.current_seq.fetch_add(1, Ordering::SeqCst) + 1;

    let (needs_cue_probe, needs_lw_probe) = {
      let locked = self.inner.lock().await;
      if !locked.conflicts.is_empty()
        || key.provider_id.is_external()
        || locked.store.pending_cleanup.contains(&key)
      {
        (false, false)
      } else if let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
      {
        (
          key.provider_id.is_cue() && acc.auth_state != AuthState::Authenticated,
          (key.provider_id.is_xiaodou()
            || key.provider_id.is_dot()
            || (cfg!(mobile) && (key.provider_id.is_hark() || key.provider_id.is_muse())))
            && acc.lightweight_chat
            && acc.auth_state != AuthState::Authenticated,
        )
      } else {
        (false, false)
      }
    };
    if needs_cue_probe {
      let cookie_header = self
        .read_cue_cookie_header_for_key(app, &key)
        .await
        .unwrap_or_default();
      if crate::protocol_cue::extract_cue_token(&cookie_header).is_some() {
        let _ = self.refresh_cue_account_status(app, &key.uuid).await;
      }
    } else if needs_lw_probe {
      let _ = self
        .refresh_lightweight_account_status(app, key.clone(), false)
        .await;
    }
    if (needs_cue_probe || needs_lw_probe) && self.current_seq.load(Ordering::SeqCst) != next_seq {
      return Ok(self.get_snapshot().await);
    }

    #[cfg(desktop)]
    {
      enum DesktopSwitchPlan {
        InstantWarm {
          view_instance_id: u64,
          need_identity_watcher: bool,
          probe_notify: Arc<tokio::sync::Notify>,
        },
        #[cfg(target_os = "macos")]
        StageWarmPaint {
          view_instance_id: u64,
          expected_load_gen: u64,
          loaded_url: Url,
          loading_snap: ManagerSnapshot,
        },
        AwaitWarmLoading {
          view_instance_id: u64,
        },
        CreateCold {
          account: AccountRecord,
          app_data_dir: PathBuf,
          view_instance_id: u64,
        },
        Abort(ManagerSnapshot),
      }

      let plan = {
        let mut locked = self.inner.lock().await;
        if !locked.conflicts.is_empty() {
          return Err("存在 UUID 归属冲突，已停留在管理页".to_string());
        }
        if key.provider_id.is_external() {
          let ext = locked
            .store
            .external_agents
            .iter()
            .find(|e| e.account_key() == key)
            .cloned()
            .ok_or_else(|| "未找到对应的 API / CLI 成员配置".to_string())?;
          locked.active_group_id = None;
          locked.cue_browser_waiting_uuid = None;
          locked.hark_browser_waiting_uuid = None;
          locked.notice = None;
          self.hide_foreground_slot(app, next_seq, &mut locked).await;
          let vid = self.view_counter.fetch_add(1, Ordering::SeqCst);
          locked.active_slot = Some(ActiveSessionSlot {
            account_key: key.clone(),
            view_instance_id: vid,
            switch_seq: next_seq,
            committed: true,
          });
          self.active_view_id.store(vid, Ordering::SeqCst);
          if let Some(main_win) = app.get_window("main") {
            let tag = if key.provider_id.is_api() { "API" } else { "CLI" };
            let _ = main_win.set_title(&format!("{tag} · {}", ext.name));
          }
          Self::apply_desktop_layout_locked(app, &locked);
          return Ok(Self::snapshot_from_locked(&locked));
        }
        let spec = resolve_provider(&key.provider_id)
          .ok_or_else(|| "未找到对应的服务配置".to_string())?;
        if !spec.info.enabled {
          return Err(format!("{} 尚未开放应用内嵌", spec.info.name));
        }
        if locked.store.pending_cleanup.contains(&key) {
          self.hide_foreground_slot(app, next_seq, &mut locked).await;
          locked.notice = Some("This account is clearing local data; please try again later or recreate it".to_string());
          DesktopSwitchPlan::Abort(Self::snapshot_from_locked(&locked))
        } else {
          let Some(acc) = locked
            .store
            .accounts
            .iter()
            .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
            .cloned()
          else {
            self.hide_foreground_slot(app, next_seq, &mut locked).await;
            locked.notice = Some("Account ownership check failed; returned to the account manager page".to_string());
            return Ok(Self::snapshot_from_locked(&locked));
          };

          locked.active_group_id = None;
          locked.selected_provider_id = key.provider_id.clone();
          locked.cue_browser_waiting_uuid = None;
          locked.hark_browser_waiting_uuid = None;
          locked.notice = None;
          locked.prewarm_failed.remove(&key);
          self.hide_foreground_slot(app, next_seq, &mut locked).await;
          if Self::uses_native_direct_stage(&acc) {
            if let Some(entry) = locked.warm_pool.remove(&key) {
              Self::close_warm_entry(app, entry);
            }
            let vid = self.view_counter.fetch_add(1, Ordering::SeqCst);
            locked.active_slot = Some(ActiveSessionSlot {
              account_key: key.clone(),
              view_instance_id: vid,
              switch_seq: next_seq,
              committed: true,
            });
            self.active_view_id.store(vid, Ordering::SeqCst);
            if let Some(main_win) = app.get_window("main") {
              let _ = main_win.set_title(&format!("{} · {}", spec.info.short_name, acc.alias));
            }
            Self::apply_desktop_layout_locked(app, &locked);
            let snap = Self::snapshot_from_locked(&locked);
            drop(locked);
            if key.provider_id.is_cue() {
              let mgr_bg = Arc::clone(self);
              let app_bg = app.clone();
              let uuid_bg = key.uuid.clone();
              tauri::async_runtime::spawn(async move {
                let _ = mgr_bg.refresh_cue_account_status(&app_bg, &uuid_bg).await;
              });
            } else if (key.provider_id.is_xiaodou() || key.provider_id.is_dot())
              && acc.auth_state == AuthState::Authenticated
            {
              let mgr_bg = Arc::clone(self);
              let app_bg = app.clone();
              let key_bg = key.clone();
              tauri::async_runtime::spawn(async move {
                let _ = mgr_bg.refresh_lightweight_account_status(&app_bg, key_bg, false).await;
              });
            }
            return Ok(snap);
          }
          if locked.store.settings.isolate_same_proxy_keep_alive {
            Self::evict_same_proxy_group_warm_entries(app, &mut locked, &key);
          }

          let warm_state = locked.warm_pool.get(&key).and_then(|entry| {
            if app.get_webview(&entry.webview_label).is_some() {
              Some((
                entry.view_instance_id,
                entry.paint_ready,
                entry.staged_painted,
                entry.watcher_running,
                Arc::clone(&entry.probe_notify),
                Arc::clone(&entry.load_gen),
                entry.last_url.clone(),
              ))
            } else {
              None
            }
          });

          if let Some((
            vid,
            paint_ready,
            staged_painted,
            watcher_running,
            probe_notify,
            load_gen,
            last_url,
          )) = warm_state
          {
            #[cfg(not(target_os = "macos"))]
            let _ = (staged_painted, &load_gen, &last_url);
            #[cfg(target_os = "macos")]
            let needs_stage_paint = paint_ready && !staged_painted;
            #[cfg(not(target_os = "macos"))]
            let needs_stage_paint = false;

            if needs_stage_paint {
              #[cfg(target_os = "macos")]
              {
                if let Some(entry) = locked.warm_pool.get_mut(&key) {
                  entry.last_used_ms = now_ms();
                }
                locked.active_slot = Some(ActiveSessionSlot {
                  account_key: key.clone(),
                  view_instance_id: vid,
                  switch_seq: next_seq,
                  committed: false,
                });
                self.active_view_id.store(vid, Ordering::SeqCst);
                Self::apply_desktop_layout_locked(app, &locked);
                let fallback_url = Url::parse(&spec.info.entry_url)
                  .unwrap_or_else(|_| Url::parse("about:blank").expect("valid blank url"));
                DesktopSwitchPlan::StageWarmPaint {
                  view_instance_id: vid,
                  expected_load_gen: load_gen.load(Ordering::SeqCst),
                  loaded_url: last_url.unwrap_or(fallback_url),
                  loading_snap: Self::snapshot_from_locked(&locked),
                }
              }
              #[cfg(not(target_os = "macos"))]
              unreachable!()
            } else if paint_ready {
              let prev_last = locked.store.last_committed.clone();
              locked.store.last_committed = Some(key.clone());
              if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
                locked.store.last_committed = prev_last;
                locked.notice = Some(format!("Failed to save the account record: {err}"));
                DesktopSwitchPlan::Abort(Self::snapshot_from_locked(&locked))
              } else {
                locked
                  .last_active_per_provider
                  .insert(key.provider_id.clone(), key.clone());
                locked.active_slot = Some(ActiveSessionSlot {
                  account_key: key.clone(),
                  view_instance_id: vid,
                  switch_seq: next_seq,
                  committed: true,
                });
                self.active_view_id.store(vid, Ordering::SeqCst);
                let title = format!("{} · {}", spec.info.short_name, acc.alias);
                if let Some(main_win) = app.get_window("main") {
                  let _ = main_win.set_title(&title);
                }
                let need_watcher = !watcher_running;
                if let Some(entry) = locked.warm_pool.get_mut(&key) {
                  entry.last_used_ms = now_ms();
                  if need_watcher {
                    entry.watcher_running = true;
                  }
                }
                Self::apply_desktop_layout_locked(app, &locked);
                DesktopSwitchPlan::InstantWarm {
                  view_instance_id: vid,
                  need_identity_watcher: need_watcher,
                  probe_notify,
                }
              }
            } else {
              if let Some(entry) = locked.warm_pool.get_mut(&key) {
                entry.last_used_ms = now_ms();
              }
              locked.active_slot = Some(ActiveSessionSlot {
                account_key: key.clone(),
                view_instance_id: vid,
                switch_seq: next_seq,
                committed: false,
              });
              self.active_view_id.store(vid, Ordering::SeqCst);
              Self::apply_desktop_layout_locked(app, &locked);
              DesktopSwitchPlan::AwaitWarmLoading {
                view_instance_id: vid,
              }
            }
          } else {
            if let Some(entry) = locked.warm_pool.remove(&key) {
              Self::close_warm_entry(app, entry);
            }
            let vid = self.view_counter.fetch_add(1, Ordering::SeqCst);
            let dir = locked.app_data_dir.clone();
            DesktopSwitchPlan::CreateCold {
              account: acc,
              app_data_dir: dir,
              view_instance_id: vid,
            }
          }
        }
      };

      match plan {
        DesktopSwitchPlan::Abort(snap) => Ok(snap),
        DesktopSwitchPlan::InstantWarm {
          view_instance_id,
          need_identity_watcher,
          probe_notify,
        } => {
          if need_identity_watcher {
            self.spawn_desktop_identity_watcher(app.clone(), key, view_instance_id, probe_notify);
          } else {
            probe_notify.notify_one();
          }
          Ok(self.get_snapshot().await)
        }
        #[cfg(target_os = "macos")]
        DesktopSwitchPlan::StageWarmPaint {
          view_instance_id,
          expected_load_gen,
          loaded_url,
          loading_snap,
        } => {
          self.emit_snapshot(app, &loading_snap);
          let mgr_stage = Arc::clone(self);
          let app_stage = app.clone();
          let key_stage = key;
          tauri::async_runtime::spawn(async move {
            mgr_stage
              .wait_paint_and_finalize_desktop(
                &app_stage,
                key_stage,
                view_instance_id,
                loaded_url,
                expected_load_gen,
                true,
              )
              .await;
          });
          Ok(loading_snap)
        }
        DesktopSwitchPlan::AwaitWarmLoading { view_instance_id } => {
          let _ = view_instance_id;
          Ok(self.get_snapshot().await)
        }
        DesktopSwitchPlan::CreateCold {
          account,
          app_data_dir,
          view_instance_id,
        } => {
          self
            .open_desktop_session(
              app,
              account,
              app_data_dir,
              next_seq,
              view_instance_id,
              is_cold_start,
            )
            .await
        }
      }
    }

    #[cfg(mobile)]
    {
      let view_instance_id = self.view_counter.fetch_add(1, Ordering::SeqCst);
      let account_record = {
        let mut locked = self.inner.lock().await;
        if !locked.conflicts.is_empty() {
          return Err("存在 UUID 归属冲突，已停留在管理页".to_string());
        }
        if key.provider_id.is_external() {
          if !locked
            .store
            .external_agents
            .iter()
            .any(|e| e.account_key() == key)
          {
            return Err("未找到对应的 API / CLI 成员配置".to_string());
          }
          locked.active_group_id = None;
          locked.notice = None;
          self.hide_foreground_slot(app, next_seq, &mut locked).await;
          locked.active_slot = Some(ActiveSessionSlot {
            account_key: key,
            view_instance_id,
            switch_seq: next_seq,
            committed: true,
          });
          self.active_view_id.store(view_instance_id, Ordering::SeqCst);
          return Ok(Self::snapshot_from_locked(&locked));
        }
        let spec = resolve_provider(&key.provider_id)
          .ok_or_else(|| "未找到对应的服务配置".to_string())?;
        if !spec.info.enabled {
          return Err(format!("{} 尚未开放应用内嵌", spec.info.name));
        }
        if locked.store.pending_cleanup.contains(&key) {
          self.hide_foreground_slot(app, next_seq, &mut locked).await;
          locked.notice = Some("This account is clearing local data; please try again later or recreate it".to_string());
          return Ok(Self::snapshot_from_locked(&locked));
        }
        let Some(acc) = locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
          .cloned()
        else {
          self.hide_foreground_slot(app, next_seq, &mut locked).await;
          locked.notice = Some("Account ownership check failed; returned to the account manager page".to_string());
          return Ok(Self::snapshot_from_locked(&locked));
        };
        platform::parse_account_proxy(acc.proxy_url.as_deref().unwrap_or_default())?;
        locked.active_group_id = None;
        locked.selected_provider_id = key.provider_id.clone();
        locked.notice = None;
        self.hide_foreground_slot(app, next_seq, &mut locked).await;
        if Self::uses_native_direct_stage(&acc) {
          locked.active_slot = Some(ActiveSessionSlot {
            account_key: key.clone(),
            view_instance_id,
            switch_seq: next_seq,
            committed: true,
          });
          self.active_view_id.store(view_instance_id, Ordering::SeqCst);
          let snap = Self::snapshot_from_locked(&locked);
          drop(locked);
          if key.provider_id.is_cue() {
            let mgr_bg = Arc::clone(self);
            let app_bg = app.clone();
            let uuid_bg = key.uuid.clone();
            tauri::async_runtime::spawn(async move {
              let _ = mgr_bg.refresh_cue_account_status(&app_bg, &uuid_bg).await;
            });
          } else if key.provider_id.is_xiaodou() && acc.auth_state == AuthState::Authenticated {
            let mgr_bg = Arc::clone(self);
            let app_bg = app.clone();
            let key_bg = key.clone();
            tauri::async_runtime::spawn(async move {
              let _ = mgr_bg.refresh_lightweight_account_status(&app_bg, key_bg, false).await;
            });
          }
          return Ok(snap);
        }
        acc
      };

      self
        .open_mobile_session(app, account_record, next_seq, view_instance_id, is_cold_start)
        .await
    }
  }

  #[cfg(desktop)]
  fn extract_download_filename(path: Option<&std::path::Path>, url: &Url) -> String {
    if let Some(name) = path
      .and_then(|p| p.file_name())
      .and_then(|s| s.to_str())
      .map(str::trim)
      .filter(|s| !s.is_empty())
    {
      return name.to_string();
    }
    url
      .path_segments()
      .and_then(|mut segments| segments.rfind(|s| !s.is_empty()))
      .filter(|s| !s.is_empty())
      .unwrap_or("下载文件")
      .to_string()
  }

  #[cfg(desktop)]
  fn record_recent_download(&self, download_id: u64, path: PathBuf) {
    let mut recent = self.recent_downloads.lock().unwrap();
    recent.insert(download_id, path);
    while recent.len() > 32 {
      if let Some(&oldest_id) = recent.keys().min() {
        recent.remove(&oldest_id);
      } else {
        break;
      }
    }
  }

  #[cfg(desktop)]
  fn sanitize_download_filename(raw: &str) -> String {
    let cleaned: String = raw
      .trim()
      .chars()
      .map(|ch| {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
          '_'
        } else {
          ch
        }
      })
      .collect();
    let trimmed = cleaned.trim_matches([' ', '.']);
    if trimmed.is_empty() {
      "download".to_string()
    } else {
      trimmed.to_string()
    }
  }

  #[cfg(desktop)]
  fn resolve_desktop_download_destination(
    app: &AppHandle,
    url: &Url,
    current_dest: &std::path::Path,
  ) -> PathBuf {
    let fallback_dir = app
      .path()
      .download_dir()
      .ok()
      .or_else(|| app.path().desktop_dir().ok())
      .or_else(|| app.path().home_dir().ok())
      .unwrap_or_else(std::env::temp_dir);

    let raw_parent = current_dest
      .parent()
      .filter(|p| !p.as_os_str().is_empty())
      .map(PathBuf::from);
    let target_dir = match raw_parent {
      Some(dir) if dir.is_absolute() && std::fs::create_dir_all(&dir).is_ok() => dir,
      _ => {
        let _ = std::fs::create_dir_all(&fallback_dir);
        fallback_dir
      }
    };

    let raw_name = Self::extract_download_filename(Some(current_dest), url);
    let safe_name = Self::sanitize_download_filename(&raw_name);
    let mut candidate = target_dir.join(&safe_name);
    if !candidate.exists() {
      return candidate;
    }

    let path_obj = std::path::Path::new(&safe_name);
    let stem = path_obj
      .file_stem()
      .and_then(|s| s.to_str())
      .filter(|s| !s.is_empty())
      .unwrap_or("download");
    let ext = path_obj
      .extension()
      .and_then(|s| s.to_str())
      .filter(|s| !s.is_empty());

    for idx in 1..=999u32 {
      let next_name = match ext {
        Some(e) => format!("{stem} ({idx}).{e}"),
        None => format!("{stem} ({idx})"),
      };
      candidate = target_dir.join(next_name);
      if !candidate.exists() {
        return candidate;
      }
    }
    target_dir.join(format!("{stem}-{}", now_ms()))
  }

  #[cfg(desktop)]
  fn is_probable_download_url(url: &Url) -> bool {
    if !matches!(url.scheme(), "https" | "http") {
      return false;
    }
    if let Some(q) = url.query() {
      let ql = q.to_ascii_lowercase();
      if ql.contains("response-content-disposition=")
        || ql.contains("content-disposition=")
        || ql.contains("download=")
        || ql.contains("filename=")
        || ql.contains("attachment")
        || ql.contains("dl=1")
        || ql.contains("x-amz-signature=")
      {
        return true;
      }
    }
    let path_low = url.path().to_ascii_lowercase();
    [
      ".png", ".jpg", ".jpeg", ".webp", ".gif", ".svg", ".mp4", ".webm", ".mov", ".mp3", ".wav",
      ".pdf", ".zip", ".tar", ".gz", ".7z", ".rar", ".csv", ".tsv", ".json", ".md", ".txt", ".docx",
      ".doc", ".xlsx", ".xls", ".pptx", ".ppt", ".py", ".js", ".ts", ".html", ".xml", ".yaml",
      ".yml", ".apk", ".dmg", ".exe", ".msi", ".deb", ".epub",
    ]
    .iter()
    .any(|ext| path_low.ends_with(ext))
  }

  #[cfg(desktop)]
  fn unwrap_link_shim_url(url: &Url) -> Option<Url> {
    let host = url.host_str()?.to_ascii_lowercase();
    if !matches!(
      host.as_str(),
      "l.meta.ai" | "l.facebook.com" | "lm.facebook.com" | "l.instagram.com"
    ) {
      return None;
    }
    for (k, v) in url.query_pairs() {
      if k == "u" {
        if let Ok(parsed) = Url::parse(v.as_ref()) {
          if matches!(parsed.scheme(), "https" | "http") {
            return Some(parsed);
          }
        }
      }
    }
    None
  }

  #[cfg(desktop)]
  fn is_probable_auth_popup_url(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let path = url.path().to_ascii_lowercase();
    let auth_hosts = [
      "auth",
      "login",
      "oauth",
      "accounts",
      "signin",
      "appleid",
      "idmsa",
      "sso",
    ];
    if auth_hosts.iter().any(|kw| host.contains(kw)) {
      return true;
    }
    let auth_paths = ["/login", "/signin", "/oauth", "/authorize", "/auth", "/sso"];
    auth_paths.iter().any(|kw| path.contains(kw))
  }

  #[cfg(desktop)]
  fn format_popup_title(url: &Url) -> String {
    match url.host_str() {
      Some(host) if Self::is_probable_auth_popup_url(url) => format!("登录认证 · {host}"),
      Some(host) => host.to_string(),
      None => "新窗口".to_string(),
    }
  }

  #[cfg(desktop)]
  fn handle_desktop_download_event(
    &self,
    app: &AppHandle,
    pending: &std::sync::Mutex<HashMap<String, VecDeque<(u64, PathBuf)>>>,
    event: tauri::webview::DownloadEvent<'_>,
  ) -> bool {
    match event {
      tauri::webview::DownloadEvent::Requested { url, destination } => {
        let resolved_dest = Self::resolve_desktop_download_destination(app, &url, destination.as_path());
        *destination = resolved_dest.clone();
        let download_id = self.download_counter.fetch_add(1, Ordering::SeqCst);
        let filename = Self::extract_download_filename(Some(resolved_dest.as_path()), &url);
        pending
          .lock()
          .unwrap()
          .entry(url.as_str().to_string())
          .or_default()
          .push_back((download_id, resolved_dest));
        let _ = app.emit(
          "download-event",
          DownloadNoticeEvent {
            id: download_id,
            filename,
            status: "started",
            error: None,
          },
        );
        true
      }
      tauri::webview::DownloadEvent::Finished { url, path, success } => {
        let entry = {
          let mut map = pending.lock().unwrap();
          let popped = map.get_mut(url.as_str()).and_then(VecDeque::pop_front);
          if map.get(url.as_str()).is_some_and(VecDeque::is_empty) {
            map.remove(url.as_str());
          }
          popped
        };
        let (download_id, fallback_path) = match entry {
          Some((id, dest)) => (id, Some(dest)),
          None => (self.download_counter.fetch_add(1, Ordering::SeqCst), None),
        };
        let final_path = path.or(fallback_path);
        let filename = Self::extract_download_filename(final_path.as_deref(), &url);
        if success {
          if let Some(saved_path) = final_path {
            self.record_recent_download(download_id, saved_path);
          }
          let _ = app.emit(
            "download-event",
            DownloadNoticeEvent {
              id: download_id,
              filename,
              status: "completed",
              error: None,
            },
          );
        } else {
          let _ = app.emit(
            "download-event",
            DownloadNoticeEvent {
              id: download_id,
              filename,
              status: "failed",
              error: Some("下载未完成或已取消".to_string()),
            },
          );
        }
        true
      }
      _ => true,
    }
  }

  #[cfg(desktop)]
  #[allow(clippy::too_many_arguments)]
  fn build_desktop_account_webview(
    self: &Arc<Self>,
    app: &AppHandle,
    key: AccountKey,
    provider_spec: ProviderSpec,
    parsed_uuid: Uuid,
    profile_dir: &std::path::Path,
    proxy_url: Option<&Url>,
    timezone: Option<&str>,
    webview_label: &str,
    view_instance_id: u64,
    allow_blank: Arc<AtomicBool>,
    alive_flag: Arc<AtomicBool>,
    load_gen: Arc<AtomicU64>,
    effective_dark: bool,
  ) -> tauri::webview::WebviewBuilder<tauri::Wry> {
    let alive_nav = Arc::clone(&alive_flag);
    let mgr_for_nav = Arc::clone(self);
    let app_for_nav = app.clone();
    let allow_blank_nav = Arc::clone(&allow_blank);
    let spec_for_nav = provider_spec.clone();
    let key_for_nav = key.clone();

    let alive_popup = Arc::clone(&alive_flag);
    let active_vid_popup = Arc::clone(&self.active_view_id);
    let mgr_for_popup = Arc::clone(self);
    let app_for_popup = app.clone();
    let spec_for_popup = provider_spec.clone();
    let key_for_popup = key.clone();
    let popup_counter = Arc::new(AtomicU64::new(1));

    let alive_load = Arc::clone(&alive_flag);
    let load_gen_for_load = Arc::clone(&load_gen);
    let mgr_for_load = Arc::clone(self);
    let app_for_load = app.clone();
    let key_for_load = key;
    let handle_page_load = !cfg!(windows) || proxy_url.is_none();

    let pending_downloads: Arc<std::sync::Mutex<HashMap<String, VecDeque<(u64, PathBuf)>>>> =
      Arc::new(std::sync::Mutex::new(HashMap::new()));
    let mgr_for_dl = Arc::clone(self);
    let app_for_dl = app.clone();
    let pending_for_dl = Arc::clone(&pending_downloads);
    let mgr_for_popup_dl = Arc::clone(self);
    let app_for_popup_dl = app.clone();
    let pending_for_popup_dl = Arc::clone(&pending_downloads);

    let proto_capture_active = self.protocol_capture.load(Ordering::SeqCst);
    #[allow(unused_mut)]
    let mut builder = tauri::webview::WebviewBuilder::new(
      webview_label,
      tauri::WebviewUrl::External("about:blank".parse().expect("valid blank url")),
    )
    .disable_drag_drop_handler()
    .zoom_hotkeys_enabled(true)
    .focused(false)
    .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
    .initialization_script(&format!(
      "window.__maamAutoApprove = {}; window.__maamProtoCapture = {};",
      if self.auto_approve.load(Ordering::SeqCst) {
        "true"
      } else {
        "false"
      },
      if proto_capture_active {
        "true"
      } else {
        "false"
      }
    ))
    .initialization_script(LOGIN_CAPTURE_INIT_JS)
    .initialization_script(BACKGROUND_RAF_INIT_JS)
    .initialization_script(crate::site_adapters::NET_HOOK_INIT_JS)
    .initialization_script(PROTOCOL_CAPTURE_INIT_JS);

    if key_for_load.provider_id.is_hark() {
      let hark_theme_init = Self::build_hark_theme_override_js(effective_dark);
      builder = builder
        .initialization_script(&hark_theme_init)
        .initialization_script(
          r#"(() => {
          document.addEventListener('click', (e) => {
            const target = e.target;
            const btn = target && target.closest ? target.closest('[data-testid="google-sign-in"], button, a') : null;
            if (!btn) return;
            const host = (location.hostname || '').toLowerCase();
            if (host !== 'app.hark.com' && !host.endsWith('.hark.com')) return;
            const testid = (btn.getAttribute && btn.getAttribute('data-testid')) || '';
            const onLogin = (location.pathname || '').startsWith('/login');
            const label = (btn.innerText || btn.textContent || '');
            if (testid === 'google-sign-in' || (onLogin && /google/i.test(label))) {
              e.preventDefault();
              e.stopImmediatePropagation();
              location.assign('https://accounts.google.com/__maam_hark_external_oauth?provider=google');
            } else if (testid === 'apple-sign-in' || (onLogin && /apple/i.test(label))) {
              e.preventDefault();
              e.stopImmediatePropagation();
              location.assign('https://accounts.google.com/__maam_hark_external_oauth?provider=apple');
            }
          }, true);
        })();"#,
        );
    }

    let timezone_js = timezone.map(platform::build_timezone_override_init_js);
    #[cfg(not(windows))]
    if let Some(ref tz_script) = timezone_js {
      builder = builder.initialization_script(tz_script);
    }
    let popup_timezone_js = timezone_js;

    let mut builder = builder
    .on_navigation(move |url| {
      if !alive_nav.load(Ordering::SeqCst) {
        return false;
      }
      if key_for_nav.provider_id.is_cue() && matches!(url.scheme(), "cuedev" | "cue") {
        let mgr_cb = Arc::clone(&mgr_for_nav);
        let app_cb = app_for_nav.clone();
        let cb_url = url.to_string();
        tauri::async_runtime::spawn(async move {
          mgr_cb.handle_cue_desktop_callback(&app_cb, &cb_url).await;
        });
        return false;
      }
      let can_blank = allow_blank_nav.load(Ordering::SeqCst);
      match classify_top_level_url(&spec_for_nav, url, can_blank) {
        NavigationDecision::AllowBlank => true,
        NavigationDecision::AllowHttps => true,
        NavigationDecision::ExternalGoogleOAuth => {
          let mgr_ext = Arc::clone(&mgr_for_nav);
          let app_ext = app_for_nav.clone();
          let key_ext = key_for_nav.clone();
          let oauth_url = url.to_string();
          tauri::async_runtime::spawn(async move {
            mgr_ext
              .handle_external_google_oauth(&app_ext, key_ext, view_instance_id, oauth_url)
              .await;
          });
          false
        }
        NavigationDecision::Deny => {
          if Self::is_probable_download_url(url) {
            let _ = open::that_detached(url.as_str());
          }
          false
        }
      }
    })
    .on_new_window(move |url, features| {
      if !alive_popup.load(Ordering::SeqCst)
        || active_vid_popup.load(Ordering::SeqCst) != view_instance_id
      {
        return tauri::webview::NewWindowResponse::Deny;
      }
      if key_for_popup.provider_id.is_cue() && matches!(url.scheme(), "cuedev" | "cue") {
        let mgr_cb = Arc::clone(&mgr_for_popup);
        let app_cb = app_for_popup.clone();
        let cb_url = url.to_string();
        tauri::async_runtime::spawn(async move {
          mgr_cb.handle_cue_desktop_callback(&app_cb, &cb_url).await;
        });
        return tauri::webview::NewWindowResponse::Deny;
      }
      if let Some(unwrapped) = Self::unwrap_link_shim_url(&url) {
        if matches!(
          classify_top_level_url(&spec_for_popup, &unwrapped, false),
          NavigationDecision::Deny
        ) && !Self::is_probable_download_url(&unwrapped)
        {
          let _ = open::that_detached(unwrapped.as_str());
          return tauri::webview::NewWindowResponse::Deny;
        }
      }
      let decision = classify_top_level_url(&spec_for_popup, &url, true);
      match decision {
        NavigationDecision::ExternalGoogleOAuth => {
          let mgr_ext = Arc::clone(&mgr_for_popup);
          let app_ext = app_for_popup.clone();
          let key_ext = key_for_popup.clone();
          let oauth_url = url.to_string();
          tauri::async_runtime::spawn(async move {
            mgr_ext
              .handle_external_google_oauth(&app_ext, key_ext, view_instance_id, oauth_url)
              .await;
          });
          return tauri::webview::NewWindowResponse::Deny;
        }
        NavigationDecision::Deny => {
          if matches!(url.scheme(), "https" | "http") {
            let _ = open::that_detached(url.as_str());
          }
          return tauri::webview::NewWindowResponse::Deny;
        }
        NavigationDecision::AllowBlank | NavigationDecision::AllowHttps => {}
      }

      let popup_idx = popup_counter.fetch_add(1, Ordering::SeqCst);
      let popup_label = format!("auth-popup-{view_instance_id}-{popup_idx}");
      let popup_label_for_close = popup_label.clone();
      let popup_label_for_slot = popup_label.clone();
      let popup_label_for_dl = popup_label.clone();
      let popup_downloaded = Arc::new(AtomicBool::new(false));
      let popup_downloaded_dl = Arc::clone(&popup_downloaded);

      let alive_popup_nav = Arc::clone(&alive_popup);
      let active_vid_popup_nav = Arc::clone(&active_vid_popup);
      let app_popup_nav = app_for_popup.clone();
      let mgr_popup_nav = Arc::clone(&mgr_for_popup);
      let spec_popup_nav = spec_for_popup.clone();
      let key_popup_nav = key_for_popup.clone();

      let popup_title = Self::format_popup_title(&url);

      let popup_mgr_dl = Arc::clone(&mgr_for_popup_dl);
      let popup_app_dl = app_for_popup_dl.clone();
      let popup_pending_dl = Arc::clone(&pending_for_popup_dl);
      let popup_tz_js = popup_timezone_js.clone();

      let popup_builder = tauri::WebviewWindowBuilder::new(
        &app_for_popup,
        &popup_label,
        tauri::WebviewUrl::External("about:blank".parse().expect("valid blank url")),
      )
      .disable_drag_drop_handler()
      .window_features(features)
      .initialization_script(LOGIN_CAPTURE_INIT_JS);
      let popup_builder = if let Some(ref tz_script) = popup_tz_js {
        popup_builder.initialization_script(tz_script)
      } else {
        popup_builder
      };
      let popup_builder = popup_builder
      .title(&popup_title)
      .on_download(move |_wv, event| {
        let is_requested = matches!(event, tauri::webview::DownloadEvent::Requested { .. });
        let is_finished = matches!(event, tauri::webview::DownloadEvent::Finished { .. });
        let ok = popup_mgr_dl.handle_desktop_download_event(&popup_app_dl, &popup_pending_dl, event);
        if is_requested {
          popup_downloaded_dl.store(true, Ordering::SeqCst);
          if let Some(pw) = popup_app_dl.get_webview_window(&popup_label_for_dl) {
            let _ = pw.hide();
          }
        } else if is_finished && popup_downloaded_dl.load(Ordering::SeqCst) {
          if let Some(pw) = popup_app_dl.get_webview_window(&popup_label_for_dl) {
            let _ = pw.close();
          }
        }
        ok
      })
      .on_navigation(move |nav_url| {
        if !alive_popup_nav.load(Ordering::SeqCst)
          || active_vid_popup_nav.load(Ordering::SeqCst) != view_instance_id
        {
          if let Some(pw) = app_popup_nav.get_webview_window(&popup_label_for_close) {
            let _ = pw.close();
          }
          return false;
        }
        if key_popup_nav.provider_id.is_cue() && matches!(nav_url.scheme(), "cuedev" | "cue") {
          if let Some(pw) = app_popup_nav.get_webview_window(&popup_label_for_close) {
            let _ = pw.close();
          }
          let mgr_cb = Arc::clone(&mgr_popup_nav);
          let app_cb = app_popup_nav.clone();
          let cb_url = nav_url.to_string();
          tauri::async_runtime::spawn(async move {
            mgr_cb.handle_cue_desktop_callback(&app_cb, &cb_url).await;
          });
          return false;
        }
        match classify_top_level_url(&spec_popup_nav, nav_url, true) {
          NavigationDecision::AllowBlank => true,
          NavigationDecision::AllowHttps => {
            if let Some(pw) = app_popup_nav.get_webview_window(&popup_label_for_close) {
              let _ = pw.set_title(&Self::format_popup_title(nav_url));
            }
            true
          }
          NavigationDecision::ExternalGoogleOAuth => {
            if let Some(pw) = app_popup_nav.get_webview_window(&popup_label_for_close) {
              let _ = pw.close();
            }
            let mgr_ext = Arc::clone(&mgr_popup_nav);
            let app_ext = app_popup_nav.clone();
            let key_ext = key_popup_nav.clone();
            let oauth_url = nav_url.to_string();
            tauri::async_runtime::spawn(async move {
              mgr_ext
                .handle_external_google_oauth(&app_ext, key_ext, view_instance_id, oauth_url)
                .await;
            });
            false
          }
          NavigationDecision::Deny => {
            let target = Self::unwrap_link_shim_url(nav_url).unwrap_or_else(|| nav_url.clone());
            if Self::is_probable_download_url(&target) {
              return true;
            }
            if matches!(target.scheme(), "https" | "http") {
              let _ = open::that_detached(target.as_str());
              if let Some(pw) = app_popup_nav.get_webview_window(&popup_label_for_close) {
                let _ = pw.close();
              }
            }
            false
          }
        }
      });

      match popup_builder.build() {
        Ok(popup_window) => {
          let mgr_slot = Arc::clone(&mgr_for_popup);
          let app_slot = app_for_popup.clone();
          let key_slot = key_for_popup.clone();
          tauri::async_runtime::spawn(async move {
            mgr_slot
              .register_desktop_popup(&app_slot, key_slot, view_instance_id, popup_label_for_slot)
              .await;
          });
          tauri::webview::NewWindowResponse::Create {
            window: popup_window,
          }
        }
        Err(_) => tauri::webview::NewWindowResponse::Deny,
      }
    })
    .on_download(move |_wv, event| {
      mgr_for_dl.handle_desktop_download_event(&app_for_dl, &pending_for_dl, event)
    })
    .on_page_load(move |_wv, payload| {
      if payload.url().as_str() == "about:blank" {
        return;
      }
      if !alive_load.load(Ordering::SeqCst) {
        return;
      }
      match payload.event() {
        tauri::webview::PageLoadEvent::Started => {
          load_gen_for_load.fetch_add(1, Ordering::SeqCst);
        }
        tauri::webview::PageLoadEvent::Finished => {
          if !handle_page_load {
            return;
          }
          let expected_gen = load_gen_for_load.fetch_add(1, Ordering::SeqCst) + 1;
          let loaded_url = payload.url().clone();
          let mgr_commit = Arc::clone(&mgr_for_load);
          let app_commit = app_for_load.clone();
          let key_commit = key_for_load.clone();
          tauri::async_runtime::spawn(async move {
            mgr_commit
              .wait_paint_and_finalize_desktop(
                &app_commit,
                key_commit,
                view_instance_id,
                loaded_url,
                expected_gen,
                false,
              )
              .await;
          });
        }
      }
    });

    #[cfg(target_os = "macos")]
    {
      let _ = profile_dir;
      builder = builder
        .data_store_identifier(*parsed_uuid.as_bytes())
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15");
    }

    #[cfg(not(target_os = "macos"))]
    {
      let _ = parsed_uuid;
      builder = builder.data_directory(profile_dir.to_path_buf());
    }

    if provider_spec.info.id.is_hark() {
      builder = builder.background_color(Self::hark_webview_bg_color(effective_dark));
    }

    builder
  }

  #[cfg(desktop)]
  fn initial_hidden_child_rect(
    main_win: &tauri::Window,
  ) -> (tauri::LogicalPosition<f64>, tauri::LogicalSize<f64>) {
    let (win_w, win_h) = match (main_win.inner_size(), main_win.scale_factor()) {
      (Ok(phys), Ok(scale)) if scale > 0.0 => {
        ((phys.width as f64) / scale, (phys.height as f64) / scale)
      }
      _ => (1280.0, 800.0),
    };
    let left_w = win_w.min(LEFT_PANE_WIDTH);
    let right_w = (win_w - left_w).max(600.0);
    let right_h = (win_h - DESKTOP_WEBVIEW_TOP_OFFSET).max(360.0);
    (
      tauri::LogicalPosition::new(win_w.max(2000.0) + 1000.0, DESKTOP_WEBVIEW_TOP_OFFSET),
      tauri::LogicalSize::new(right_w, right_h),
    )
  }

  #[cfg(desktop)]
  fn discard_desktop_view_locked(
    &self,
    app: &AppHandle,
    locked: &mut InnerState,
    key: &AccountKey,
    view_instance_id: u64,
    notice: String,
  ) -> bool {
    if !Self::is_view_instance_valid(locked, key, view_instance_id) {
      return false;
    }
    if let Some(entry) = locked.warm_pool.remove(key) {
      Self::close_warm_entry(app, entry);
    }
    if locked.active_slot.as_ref().is_some_and(|slot| slot.view_instance_id == view_instance_id) {
      locked.active_slot = None;
      self.active_view_id.store(0, Ordering::SeqCst);
      locked.notice = Some(notice);
      Self::apply_desktop_layout_locked(app, locked);
    }
    true
  }

  #[cfg(desktop)]
  #[allow(clippy::too_many_arguments)]
  async fn attach_desktop_account_webview(
    self: &Arc<Self>,
    app: &AppHandle,
    key: &AccountKey,
    parsed_uuid: Uuid,
    profile_dir: &std::path::Path,
    webview_label: &str,
    view_instance_id: u64,
    alive_flag: &Arc<AtomicBool>,
    load_gen: &Arc<AtomicU64>,
  ) -> Result<(), String> {
    let main_win = app.get_window("main").ok_or_else(|| "主窗口不存在".to_string())?;
    let (init_pos, init_size) = Self::initial_hidden_child_rect(&main_win);
    #[cfg(windows)]
    let retry_until = tokio::time::Instant::now() + std::time::Duration::from_secs(5);

    loop {
      let (proxy_url, timezone, provider_spec, effective_dark) = {
        let locked = self.inner.lock().await;
        if !Self::is_view_instance_valid(&locked, key, view_instance_id) {
          return Ok(());
        }
        let spec = resolve_provider(&key.provider_id)
          .ok_or_else(|| "未找到对应的服务配置".to_string())?;
        let account = locked
          .store
          .accounts
          .iter()
          .find(|account| account.provider_id == key.provider_id && account.uuid == key.uuid)
          .ok_or_else(|| "账号不存在，已阻止加载".to_string())?;
        (
          Self::resolve_account_effective_proxy(&locked.store, account)?,
          account.timezone.clone(),
          spec,
          locked.desktop_effective_dark,
        )
      };
      let builder = self.build_desktop_account_webview(
        app,
        key.clone(),
        provider_spec,
        parsed_uuid,
        profile_dir,
        proxy_url.as_ref(),
        timezone.as_deref(),
        webview_label,
        view_instance_id,
        Arc::new(AtomicBool::new(true)),
        Arc::clone(alive_flag),
        Arc::clone(load_gen),
        effective_dark,
      );
      #[cfg(windows)]
      let builder =
        platform::with_windows_account_proxy(builder, proxy_url.as_ref(), &app.config().identifier)?;
      let result = main_win.add_child(builder, init_pos, init_size);

      match result {
        Ok(webview) => {
          let _ = webview.set_zoom(self.ui_zoom_factor());
          let keep_behind = {
            let locked = self.inner.lock().await;
            cfg!(target_os = "macos")
              && locked.active_slot.as_ref().is_none_or(|s| !s.committed)
              && locked.in_flight_group_members.contains_key(key)
          };
          if keep_behind {
            #[cfg(target_os = "macos")]
            if let Some(mgr_wv) = app.get_webview("manager") {
              platform::raise_macos_webview_to_front(&mgr_wv);
            }
          } else {
            let _ = webview.hide();
          }
          return self
            .navigate_desktop_account(app, &webview, key, view_instance_id, load_gen)
            .await;
        }
        #[cfg(windows)]
        Err(err) if platform::windows_webview_options_in_use(&err) => {
          if tokio::time::Instant::now() >= retry_until {
            return Err("该账号的旧 WebView2 会话尚未退出，请稍后重新打开账号".to_string());
          }
          tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        }
        Err(err) => return Err(format!("创建独立账号视图失败: {err}")),
      }
    }
  }

  #[cfg(desktop)]
  async fn navigate_desktop_account(
    self: &Arc<Self>,
    app: &AppHandle,
    webview: &tauri::Webview,
    key: &AccountKey,
    view_instance_id: u64,
    load_gen: &Arc<AtomicU64>,
  ) -> Result<(), String> {
    let _ = load_gen;
    let (proxy_url, timezone, uuid, profile_dir, entry_url_str) = {
      let mut locked = self.inner.lock().await;
      if !Self::is_view_instance_valid(&locked, key, view_instance_id) {
        drop(locked);
        let _ = webview.close();
        return Ok(());
      }
      let spec = resolve_provider(&key.provider_id)
        .ok_or_else(|| "未找到对应的服务配置".to_string())?;
      let pending_url = locked.pending_open_urls.remove(key);
      let account = locked
        .store
        .accounts
        .iter()
        .find(|account| account.provider_id == key.provider_id && account.uuid == key.uuid)
        .ok_or_else(|| "账号不存在，已阻止加载".to_string())?;
      let proxy_url = Self::resolve_account_effective_proxy(&locked.store, account)?;
      let timezone = account.timezone.clone();
      let uuid = Uuid::parse_str(&key.uuid).map_err(|err| format!("非法 UUID: {err}"))?;
      let profile_dir = locked.app_data_dir.join("profiles").join(&key.uuid);
      (proxy_url, timezone, uuid, profile_dir, pending_url.unwrap_or(spec.info.entry_url))
    };
    let uses_proxy = proxy_url.is_some();

    platform::verify_desktop_profile_binding(webview, uuid, &profile_dir).await?;
    #[cfg(windows)]
    platform::configure_windows_timezone(webview, timezone.as_deref()).await?;
    #[cfg(not(windows))]
    let _ = timezone;
    #[cfg(target_os = "macos")]
    platform::configure_desktop_proxy(webview, proxy_url).await?;
    #[cfg(target_os = "macos")]
    if uses_proxy {
      let mgr = Arc::clone(self);
      let app = app.clone();
      let key = key.clone();
      platform::on_macos_navigation_failed(webview, move || {
        let mgr = Arc::clone(&mgr);
        let app = app.clone();
        let key = key.clone();
        tauri::async_runtime::spawn(async move {
          mgr
            .fail_initial_proxy_load(
              &app,
              key,
              view_instance_id,
              "页面加载失败，请检查该账号的代理地址和连接",
            )
            .await;
        });
      })
      .await?;
    }
    #[cfg(windows)]
    if uses_proxy {
      let mgr = Arc::clone(self);
      let app = app.clone();
      let key = key.clone();
      let load_gen_win = Arc::clone(load_gen);
      platform::on_windows_navigation_completed(webview, move |result| {
        let mgr = Arc::clone(&mgr);
        let app = app.clone();
        let key = key.clone();
        let load_gen_cb = Arc::clone(&load_gen_win);
        tauri::async_runtime::spawn(async move {
          match result {
            Ok(url) => {
              let expected_gen = load_gen_cb.fetch_add(1, Ordering::SeqCst) + 1;
              mgr
                .wait_paint_and_finalize_desktop(
                  &app,
                  key,
                  view_instance_id,
                  url,
                  expected_gen,
                  false,
                )
                .await;
            }
            Err(()) => {
              mgr.fail_initial_proxy_load(
                &app,
                key,
                view_instance_id,
                "页面加载失败，请检查该账号的代理地址和连接",
              )
              .await;
            }
          }
        });
      })
      .await?;
    }

    let entry_url = entry_url_str
      .parse()
      .map_err(|err| format!("服务入口地址错误: {err}"))?;
    {
      let locked = self.inner.lock().await;
      if !Self::is_view_instance_valid(&locked, key, view_instance_id) {
        drop(locked);
        let _ = webview.close();
        return Ok(());
      }
    }
    webview.navigate(entry_url).map_err(|err| format!("导航到服务入口失败: {err}"))?;

    if uses_proxy {
      let mgr = Arc::clone(self);
      let app = app.clone();
      let key = key.clone();
      tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        mgr.fail_initial_proxy_load(
          &app,
          key,
          view_instance_id,
          "页面加载超时，请检查该账号的代理地址和连接",
        )
        .await;
      });
    }
    Ok(())
  }

  #[cfg(desktop)]
  async fn fail_initial_proxy_load(
    &self,
    app: &AppHandle,
    key: AccountKey,
    view_instance_id: u64,
    notice: &str,
  ) {
    let mut locked = self.inner.lock().await;
    if locked
      .warm_pool
      .get(&key)
      .is_some_and(|entry| entry.paint_ready || entry.navigation_reached)
    {
      return;
    }
    if self.discard_desktop_view_locked(app, &mut locked, &key, view_instance_id, notice.to_owned()) {
      locked.prewarm_failed.insert(key);
      self.emit_snapshot(app, &Self::snapshot_from_locked(&locked));
    }
  }

  #[cfg(desktop)]
  async fn open_desktop_session(
    self: &Arc<Self>,
    app: &AppHandle,
    account: AccountRecord,
    app_data_dir: PathBuf,
    expected_seq: u64,
    view_instance_id: u64,
    is_cold_start: bool,
  ) -> Result<ManagerSnapshot, String> {
    let parsed_uuid = Uuid::parse_str(&account.uuid).map_err(|e| format!("Invalid UUID: {e}"))?;
    let profile_dir = app_data_dir.join("profiles").join(&account.uuid);

    #[cfg(windows)]
    if is_cold_start && !profile_dir.exists() {
      let mut locked = self.inner.lock().await;
      locked.notice = Some("The Windows WebView2 data directory for the previously submitted account is missing; staying on the account manager page".to_string());
      return Ok(Self::snapshot_from_locked(&locked));
    }
    #[cfg(not(windows))]
    let _ = is_cold_start;

    #[cfg(windows)]
    std::fs::create_dir_all(&profile_dir).map_err(|e| format!("创建资料目录失败: {e}"))?;

    let webview_label = format!("account-{view_instance_id}");
    let alive_flag = Arc::new(AtomicBool::new(true));
    let load_gen = Arc::new(AtomicU64::new(0));
    let key = AccountKey {
      provider_id: account.provider_id,
      uuid: account.uuid.clone(),
    };

    let loading_snap = {
      let mut locked = self.inner.lock().await;
      if self.current_seq.load(Ordering::SeqCst) != expected_seq {
        return Ok(Self::snapshot_from_locked(&locked));
      }
      if let Some(entry) = locked.warm_pool.remove(&key) {
        Self::close_warm_entry(app, entry);
      }
      locked.active_slot = Some(ActiveSessionSlot {
        account_key: key.clone(),
        view_instance_id,
        switch_seq: expected_seq,
        committed: false,
      });
      self.active_view_id.store(view_instance_id, Ordering::SeqCst);
      locked.warm_pool.insert(
        key.clone(),
        WarmDesktopEntry {
          account_key: key.clone(),
          view_instance_id,
          webview_label: webview_label.clone(),
          popup_label: None,
          paint_ready: false,
          staged_painted: false,
          navigation_reached: false,
          load_gen: Arc::clone(&load_gen),
          last_url: None,
          captured_identity_hint: None,
          watcher_running: false,
          probe_notify: Arc::new(tokio::sync::Notify::new()),
          last_used_ms: now_ms(),
          alive_flag: Arc::clone(&alive_flag),
        },
      );
      Self::evict_warm_pool_if_needed(app, &mut locked, Some(&key), MAX_WARM_DESKTOP_VIEWS);
      Self::apply_desktop_layout_locked(app, &locked);
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &loading_snap);

    let mgr_open = Arc::clone(self);
    let app_open = app.clone();
    let key_open = key.clone();
    let profile_dir_open = profile_dir.clone();
    let webview_label_open = webview_label.clone();
    let alive_flag_open = Arc::clone(&alive_flag);
    let load_gen_open = Arc::clone(&load_gen);
    tauri::async_runtime::spawn(async move {
      let result = mgr_open
        .attach_desktop_account_webview(
          &app_open,
          &key_open,
          parsed_uuid,
          &profile_dir_open,
          &webview_label_open,
          view_instance_id,
          &alive_flag_open,
          &load_gen_open,
        )
        .await;
      if let Err(err) = result {
        let snap_opt = {
          let mut locked = mgr_open.inner.lock().await;
          if mgr_open.discard_desktop_view_locked(
            &app_open,
            &mut locked,
            &key_open,
            view_instance_id,
            err,
          ) {
            Some(Self::snapshot_from_locked(&locked))
          } else {
            None
          }
        };
        if let Some(snap) = snap_opt {
          mgr_open.emit_snapshot(&app_open, &snap);
        }
        return;
      }

      let locked = mgr_open.inner.lock().await;
      if locked
        .active_slot
        .as_ref()
        .is_some_and(|slot| {
          slot.account_key == key_open
            && slot.view_instance_id == view_instance_id
            && !slot.committed
        })
      {
        Self::apply_desktop_layout_locked(&app_open, &locked);
      }
    });

    Ok(loading_snap)
  }

  #[cfg(desktop)]
  async fn eval_paint_ready(webview: &tauri::Webview) -> bool {
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let tx_cell = Arc::new(std::sync::Mutex::new(Some(tx)));
    let tx_inner = Arc::clone(&tx_cell);
    if webview
      .eval_with_callback(DOM_PAINT_READY_JS, move |raw| {
        if let Some(sender) = tx_inner.lock().unwrap().take() {
          let _ = sender.send(raw);
        }
      })
      .is_err()
    {
      return false;
    }

    match tokio::time::timeout(std::time::Duration::from_millis(600), rx).await {
      Ok(Ok(raw)) => raw.trim() == "true",
      _ => false,
    }
  }

  #[cfg(desktop)]
  async fn wait_paint_and_finalize_desktop(
    self: &Arc<Self>,
    app: &AppHandle,
    key: AccountKey,
    view_instance_id: u64,
    loaded_url: Url,
    expected_load_gen: u64,
    reset_paint_state: bool,
  ) {
    let wait_params = {
      let mut locked = self.inner.lock().await;
      let Some(spec) = resolve_provider(&key.provider_id) else {
        return;
      };
      if classify_top_level_url(&spec, &loaded_url, false) != NavigationDecision::AllowHttps {
        return;
      }
      locked.warm_pool.get_mut(&key).and_then(|e| {
        if e.view_instance_id == view_instance_id
          && e.load_gen.load(Ordering::SeqCst) == expected_load_gen
        {
          e.navigation_reached = true;
          Some((
            e.webview_label.clone(),
            e.paint_ready,
            Arc::clone(&e.alive_flag),
            Arc::clone(&e.load_gen),
          ))
        } else {
          None
        }
      })
    };

    let Some((wv_label, already_ready, alive_flag, load_gen)) = wait_params else {
      return;
    };

    if let Some(wv) = app.get_webview(&wv_label) {
      let _ = wv.set_zoom(self.ui_zoom_factor());
    }

    if !already_ready || reset_paint_state {
      if reset_paint_state {
        if let Some(wv) = app.get_webview(&wv_label) {
          let _ = wv.eval("window.__maamReadySince = 0; window.__maamReadyFrames = 0;");
        }
      }
      for tick in 0..100 {
        if !alive_flag.load(Ordering::SeqCst)
          || load_gen.load(Ordering::SeqCst) != expected_load_gen
        {
          return;
        }
        let Some(wv) = app.get_webview(&wv_label) else {
          return;
        };
        #[cfg(target_os = "macos")]
        if platform::is_macos_webview_loading(&wv).await {
          tokio::time::sleep(std::time::Duration::from_millis(if tick < 20 { 80 } else { 150 }))
            .await;
          continue;
        }
        if Self::eval_paint_ready(&wv).await {
          tokio::time::sleep(std::time::Duration::from_millis(60)).await;
          if !alive_flag.load(Ordering::SeqCst)
            || load_gen.load(Ordering::SeqCst) != expected_load_gen
          {
            return;
          }
          #[cfg(target_os = "macos")]
          if platform::is_macos_webview_loading(&wv).await {
            continue;
          }
          break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(if tick < 20 { 80 } else { 150 }))
          .await;
      }
      if let Some(wv) = app.get_webview(&wv_label) {
        let _ = wv.set_zoom(self.ui_zoom_factor());
      }
    }

    let check_params = {
      let locked = self.inner.lock().await;
      locked.warm_pool.get(&key).and_then(|e| {
        if e.view_instance_id == view_instance_id {
          Some((
            e.webview_label.clone(),
            locked.app_data_dir.join("profiles").join(&key.uuid),
          ))
        } else {
          None
        }
      })
    };

    let Some((wv_label, expected_dir)) = check_params else {
      return;
    };
    let Ok(parsed_uuid) = Uuid::parse_str(&key.uuid) else {
      return;
    };
    let Some(wv) = app.get_webview(&wv_label) else {
      return;
    };

    if let Err(err) =
      platform::verify_desktop_profile_binding(&wv, parsed_uuid, &expected_dir).await
    {
      let snap = {
        let mut locked = self.inner.lock().await;
        if !self.discard_desktop_view_locked(app, &mut locked, &key, view_instance_id, err) {
          return;
        }
        Self::snapshot_from_locked(&locked)
      };
      self.emit_snapshot(app, &snap);
      return;
    }

    let (snap_opt, start_watcher, probe_notify_opt) = {
      let mut locked = self.inner.lock().await;
      if !locked.conflicts.is_empty() || locked.store.pending_cleanup.contains(&key) {
        if let Some(entry) = locked.warm_pool.remove(&key) {
          Self::close_warm_entry(app, entry);
        }
        return;
      }
      let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .cloned()
      else {
        if let Some(entry) = locked.warm_pool.remove(&key) {
          Self::close_warm_entry(app, entry);
        }
        return;
      };

      let is_foreground_waiting = locked
        .active_slot
        .as_ref()
        .map(|s| s.account_key == key && s.view_instance_id == view_instance_id && !s.committed)
        .unwrap_or(false);

      let mut need_watcher = false;
      let probe_notify;
      if let Some(entry) = locked.warm_pool.get_mut(&key) {
        if entry.view_instance_id != view_instance_id
          || entry.load_gen.load(Ordering::SeqCst) != expected_load_gen
        {
          return;
        }
        entry.paint_ready = true;
        if is_foreground_waiting {
          entry.staged_painted = true;
        }
        entry.last_url = Some(loaded_url);
        if !entry.watcher_running {
          entry.watcher_running = true;
          need_watcher = true;
        }
        probe_notify = Arc::clone(&entry.probe_notify);
      } else {
        return;
      }

      if is_foreground_waiting {
        let prev_last = locked.store.last_committed.clone();
        locked.store.last_committed = Some(key.clone());
        if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
          locked.store.last_committed = prev_last;
          locked.active_slot = None;
          self.active_view_id.store(0, Ordering::SeqCst);
          locked.notice = Some(format!("Failed to save the account record; returned to the account manager page: {err}"));
          Self::apply_desktop_layout_locked(app, &locked);
          (Some(Self::snapshot_from_locked(&locked)), false, None)
        } else {
          if let Some(slot) = &mut locked.active_slot {
            slot.committed = true;
          }
          if let Some(entry) = locked.warm_pool.get_mut(&key) {
            entry.last_used_ms = now_ms();
          }
          locked
            .last_active_per_provider
            .insert(key.provider_id.clone(), key.clone());
          let short_name = resolve_provider(&key.provider_id)
            .map(|s| s.info.short_name)
            .unwrap_or_else(|| key.provider_id.as_str().to_string());
          let title = format!("{short_name} · {}", acc.alias);
          if let Some(main_win) = app.get_window("main") {
            let _ = main_win.set_title(&title);
          }
          Self::apply_desktop_layout_locked(app, &locked);
          (Some(Self::snapshot_from_locked(&locked)), need_watcher, Some(probe_notify))
        }
      } else {
        (Some(Self::snapshot_from_locked(&locked)), need_watcher, Some(probe_notify))
      }
    };

    if let Some(probe_notify) = probe_notify_opt {
      if start_watcher {
        self.spawn_desktop_identity_watcher(app.clone(), key, view_instance_id, probe_notify);
      } else {
        probe_notify.notify_one();
      }
    }

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
    }

    let mgr_next = Arc::clone(self);
    let app_next = app.clone();
    tauri::async_runtime::spawn(async move {
      tokio::time::sleep(std::time::Duration::from_millis(350)).await;
      mgr_next.prewarm_next_cold_account(&app_next).await;
    });
  }

  #[cfg(desktop)]
  async fn prewarm_desktop_account(
    self: &Arc<Self>,
    app: &AppHandle,
    account: AccountRecord,
  ) -> Result<(), String> {
    self
      .prewarm_desktop_account_with_limit(app, account, false)
      .await
  }

  #[cfg(desktop)]
  async fn prewarm_desktop_account_with_limit(
    self: &Arc<Self>,
    app: &AppHandle,
    account: AccountRecord,
    allow_evict_for_group: bool,
  ) -> Result<(), String> {
    let key = AccountKey {
      provider_id: account.provider_id,
      uuid: account.uuid.clone(),
    };
    let app_data_dir = {
      let mut locked = self.inner.lock().await;
      if locked.warm_pool.contains_key(&key) {
        return Ok(());
      }
      if locked.store.pending_cleanup.contains(&key) {
        return Err("账号资料正在清理".to_string());
      }
      if !allow_evict_for_group
        && locked.store.settings.isolate_same_proxy_keep_alive
        && Self::has_warm_proxy_conflict(&locked, &key)
      {
        return Ok(());
      }
      if allow_evict_for_group && locked.warm_pool.len() >= MAX_WARM_DESKTOP_VIEWS {
        Self::evict_warm_pool_if_needed(
          app,
          &mut locked,
          Some(&key),
          MAX_WARM_DESKTOP_VIEWS.saturating_sub(1),
        );
      }
      if locked.warm_pool.len() >= MAX_WARM_DESKTOP_VIEWS {
        return if allow_evict_for_group {
          Err("后台常驻窗口数已达上限，请减少当前群聊或活跃会话后重试".to_string())
        } else {
          Ok(())
        };
      }
      locked.app_data_dir.clone()
    };

    let parsed_uuid = Uuid::parse_str(&account.uuid).map_err(|e| format!("Invalid UUID: {e}"))?;
    let profile_dir = app_data_dir.join("profiles").join(&account.uuid);

    #[cfg(windows)]
    std::fs::create_dir_all(&profile_dir).map_err(|e| format!("创建资料目录失败: {e}"))?;

    let view_instance_id = self.view_counter.fetch_add(1, Ordering::SeqCst);
    let webview_label = format!("account-{view_instance_id}");
    let alive_flag = Arc::new(AtomicBool::new(true));
    let load_gen = Arc::new(AtomicU64::new(0));

    {
      let mut locked = self.inner.lock().await;
      if locked.warm_pool.contains_key(&key)
        || locked.store.pending_cleanup.contains(&key)
        || locked.warm_pool.len() >= MAX_WARM_DESKTOP_VIEWS
        || (!allow_evict_for_group
          && locked.store.settings.isolate_same_proxy_keep_alive
          && Self::has_warm_proxy_conflict(&locked, &key))
        || !locked.store.accounts.iter().any(|record| {
          record.provider_id == key.provider_id && record.uuid == key.uuid
        })
      {
        return Ok(());
      }
      locked.warm_pool.insert(
        key.clone(),
        WarmDesktopEntry {
          account_key: key.clone(),
          view_instance_id,
          webview_label: webview_label.clone(),
          popup_label: None,
          paint_ready: false,
          staged_painted: false,
          navigation_reached: false,
          load_gen: Arc::clone(&load_gen),
          last_url: None,
          captured_identity_hint: None,
          watcher_running: false,
          probe_notify: Arc::new(tokio::sync::Notify::new()),
          last_used_ms: 0,
          alive_flag: Arc::clone(&alive_flag),
        },
      );
    }

    let result = self
      .attach_desktop_account_webview(
        app, &key, parsed_uuid, &profile_dir, &webview_label, view_instance_id, &alive_flag, &load_gen,
      )
      .await;
    if let Err(err) = result {
      let mut locked = self.inner.lock().await;
      if self.discard_desktop_view_locked(app, &mut locked, &key, view_instance_id, err.clone()) {
        return Err(err);
      }
    }

    {
      let locked = self.inner.lock().await;
      if locked.in_flight_group_members.contains_key(&key) {
        Self::apply_desktop_layout_locked(app, &locked);
      }
    }

    Ok(())
  }

  #[cfg(desktop)]
  pub fn prewarm_next_cold_account(
    self: &Arc<Self>,
    app: &AppHandle,
  ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
    let mgr = Arc::clone(self);
    let app_handle = app.clone();
    Box::pin(async move {
      let next_cold = {
        let locked = mgr.inner.lock().await;
        let in_flight = locked.warm_pool.values().filter(|e| !e.paint_ready).count();
        if locked.active_group_id.is_some()
          || locked.warm_pool.len() >= MAX_WARM_DESKTOP_VIEWS
          || in_flight >= MAX_CONCURRENT_PREWARMS
        {
          None
        } else {
          let isolate_same_proxy = locked.store.settings.isolate_same_proxy_keep_alive;
          let occupied_proxy_groups: HashSet<(ProviderId, String)> = if isolate_same_proxy {
            let mut set: HashSet<(ProviderId, String)> = locked
              .warm_pool
              .keys()
              .map(|k| Self::proxy_group_for_key(&locked, k))
              .collect();
            if let Some(slot) = &locked.active_slot {
              set.insert(Self::proxy_group_for_key(&locked, &slot.account_key));
            }
            set
          } else {
            HashSet::new()
          };
          let is_eligible_cold = |a: &&AccountRecord| {
            if a.provider_id.is_cue() || a.provider_id.is_xiaodou() || a.provider_id.is_dot() || a.lightweight_chat {
              return false;
            }
            if !resolve_provider(&a.provider_id).is_some_and(|s| s.info.enabled) {
              return false;
            }
            let k = AccountKey {
              provider_id: a.provider_id.clone(),
              uuid: a.uuid.clone(),
            };
            !locked.warm_pool.contains_key(&k)
              && !locked.store.pending_cleanup.contains(&k)
              && !locked.prewarm_failed.contains(&k)
              && (!isolate_same_proxy
                || !occupied_proxy_groups.contains(&Self::normalized_proxy_group(a)))
          };
          locked
            .store
            .accounts
            .iter()
            .filter(is_eligible_cold)
            .find(|a| a.provider_id == locked.selected_provider_id)
            .or_else(|| locked.store.accounts.iter().find(is_eligible_cold))
            .cloned()
        }
      };

      if let Some(account) = next_cold {
        let failed_key = AccountKey {
          provider_id: account.provider_id.clone(),
          uuid: account.uuid.clone(),
        };
        if mgr.prewarm_desktop_account(&app_handle, account).await.is_err() {
          {
            let mut locked = mgr.inner.lock().await;
            locked.prewarm_failed.insert(failed_key);
          }
          tokio::time::sleep(std::time::Duration::from_millis(400)).await;
          mgr.prewarm_next_cold_account(&app_handle).await;
        }
      }
    })
  }

  #[cfg(not(desktop))]
  pub fn prewarm_next_cold_account(
    self: &Arc<Self>,
    _app: &AppHandle,
  ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
    Box::pin(async move {})
  }

  #[cfg(desktop)]
  async fn register_desktop_popup(
    &self,
    app: &AppHandle,
    key: AccountKey,
    view_instance_id: u64,
    popup_label: String,
  ) {
    let mut locked = self.inner.lock().await;
    if self.active_view_id.load(Ordering::SeqCst) != view_instance_id {
      if let Some(pw) = app.get_webview_window(&popup_label) {
        let _ = pw.close();
      }
      return;
    }
    let Some(entry) = locked.warm_pool.get_mut(&key) else {
      if let Some(pw) = app.get_webview_window(&popup_label) {
        let _ = pw.close();
      }
      return;
    };
    if entry.view_instance_id != view_instance_id {
      if let Some(pw) = app.get_webview_window(&popup_label) {
        let _ = pw.close();
      }
      return;
    }
    if let Some(prev_popup) = entry.popup_label.replace(popup_label) {
      if let Some(pw) = app.get_webview_window(&prev_popup) {
        let _ = pw.close();
      }
    }
  }

  #[cfg(mobile)]
  async fn open_mobile_session(
    self: &Arc<Self>,
    app: &AppHandle,
    account: AccountRecord,
    expected_seq: u64,
    view_instance_id: u64,
    is_cold_start: bool,
  ) -> Result<ManagerSnapshot, String> {
    let caps = match crate::platform::mobile::check_capabilities(app).await {
      Ok(c) => c,
      Err(err) => {
        let mut locked = self.inner.lock().await;
        locked.notice = Some(format!("Failed to check the mobile WebView standalone container capability: {err}"));
        return Ok(Self::snapshot_from_locked(&locked));
      }
    };

    if !caps.multi_profile_supported {
      let mut locked = self.inner.lock().await;
      #[cfg(target_os = "ios")]
      let msg = "当前系统 WKWebView 不支持独立会话隔离（需 iOS 16+）";
      #[cfg(not(target_os = "ios"))]
      let msg = "当前设备系统 WebView 不支持 MULTI_PROFILE 多资料隔离，请先更新 Android System WebView 后重试";
      locked.notice = Some(msg.to_string());
      return Ok(Self::snapshot_from_locked(&locked));
    }

    if is_cold_start && !caps.profile_names.iter().any(|n| n == &account.uuid) {
      let mut locked = self.inner.lock().await;
      locked.notice = Some("The system profile for the previously submitted account is lost; staying on the account manager page".to_string());
      return Ok(Self::snapshot_from_locked(&locked));
    }

    let key = AccountKey {
      provider_id: account.provider_id.clone(),
      uuid: account.uuid.clone(),
    };

    let (spec, target_entry_url) = {
      let mut locked = self.inner.lock().await;
      if self.current_seq.load(Ordering::SeqCst) != expected_seq {
        return Ok(Self::snapshot_from_locked(&locked));
      }
      let spec = resolve_provider(&account.provider_id)
        .ok_or_else(|| "未找到对应的服务配置".to_string())?;
      let target_entry_url = locked
        .pending_open_urls
        .remove(&key)
        .unwrap_or_else(|| spec.info.entry_url.clone());
      locked.active_slot = Some(ActiveSessionSlot {
        account_key: key,
        view_instance_id,
        switch_seq: expected_seq,
        committed: false,
      });
      (spec, target_entry_url)
    };

    let timezone_init_script = account
      .timezone
      .as_deref()
      .map(platform::build_timezone_override_init_js);
    let resolved_mobile_proxy = {
      let locked = self.inner.lock().await;
      Self::resolve_account_effective_proxy(&locked.store, &account)
        .ok()
        .flatten()
    }
    .and_then(|upstream| crate::proxy_bridge::resolve_local_http_proxy(&upstream).ok())
    .map(|u| platform::format_account_proxy(&u));
    let payload = crate::platform::mobile::OpenMobileAccountPayload {
      provider_id: account.provider_id.as_str().to_string(),
      provider_name: spec.info.short_name,
      uuid: account.uuid.clone(),
      alias: account.alias.clone(),
      auto_alias: account.auto_alias,
      entry_url: target_entry_url,
      allowed_hosts: spec.allowed_hosts,
      proxy_url: resolved_mobile_proxy,
      timezone: account.timezone.clone(),
      timezone_init_script,
      switch_seq: expected_seq,
      view_instance_id,
      is_cold_start,
    };

    if let Err(err) = crate::platform::mobile::open_account_session(app, payload).await {
      let mut locked = self.inner.lock().await;
      if self.current_seq.load(Ordering::SeqCst) == expected_seq {
        locked.active_slot = None;
        locked.notice = Some(format!("Failed to open the standalone session page: {err}"));
      }
      return Ok(Self::snapshot_from_locked(&locked));
    }

    Ok(self.get_snapshot().await)
  }

  #[cfg(mobile)]
  async fn trigger_hark_browser_login_mobile(
    self: &Arc<Self>,
    app: &AppHandle,
    uuid: &str,
    switch_seq: u64,
    oauth_url: &str,
  ) {
    {
      let mut state = self.hark_login_state.lock().unwrap();
      let now = now_ms();
      if let Some((ref prev_uuid, prev_ms)) = state.last_browser_open {
        if prev_uuid == uuid && now.saturating_sub(prev_ms) < 2500 {
          return;
        }
      }
      state.last_browser_open = Some((uuid.to_string(), now));
    }

    let provider = url::Url::parse(oauth_url)
      .ok()
      .and_then(|u| {
        u.query_pairs()
          .find(|(k, _)| k == "provider")
          .map(|(_, v)| v.to_string())
      })
      .unwrap_or_else(|| "google".to_string());

    let proxy_url = {
      let locked = self.inner.lock().await;
      locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id.is_hark() && a.uuid == uuid)
        .and_then(|acc| Self::resolve_account_effective_proxy(&locked.store, acc).ok().flatten())
    };

    let _ = crate::platform::mobile::close_active_session(app, switch_seq).await;

    #[cfg(target_os = "ios")]
    {
      tokio::time::sleep(std::time::Duration::from_millis(350)).await;
      let started = match crate::protocol_hark::start_hark_desktop_oauth(
        proxy_url.as_ref(),
        &provider,
        None,
      )
      .await
      {
        Ok(s) => s,
        Err(err) => {
          self.finish_hark_oauth_error(app, uuid, err).await;
          return;
        }
      };

      let callback_url = match crate::platform::mobile::authenticate_web_session(
        app,
        &started.browser_url,
        "hark-desktop",
        false,
      )
      .await
      {
        Ok(u) => u,
        Err(err) => {
          self.finish_hark_oauth_error(app, uuid, err).await;
          return;
        }
      };

      let Some(mut payload) = crate::protocol_hark::parse_hark_callback_url(&callback_url) else {
        self
          .finish_hark_oauth_error(app, uuid, "Hark 授权回调缺少有效凭据".to_string())
          .await;
        return;
      };
      if payload.nonce.is_none() {
        payload.nonce = Some(started.pkce.nonce.clone());
      }
      {
        let mut state = self.hark_login_state.lock().unwrap();
        state.nonces.insert(
          started.pkce.nonce.clone(),
          (uuid.to_string(), started.pkce.verifier, started.region),
        );
        state.latest_nonce = Some(started.pkce.nonce);
      }
      self.handle_hark_oauth_callback(app, payload).await;
    }

    #[cfg(target_os = "android")]
    {
      let mgr_cb = Arc::clone(self);
      let app_cb = app.clone();
      let port = match platform::ensure_hark_callback_listener(move |payload| {
        let mgr = Arc::clone(&mgr_cb);
        let app_inner = app_cb.clone();
        async move {
          mgr.handle_hark_oauth_callback(&app_inner, payload).await;
        }
      })
      .await
      {
        Ok(p) => p,
        Err(err) => {
          self.finish_hark_oauth_error(app, uuid, err).await;
          return;
        }
      };

      let started = match crate::protocol_hark::start_hark_desktop_oauth(
        proxy_url.as_ref(),
        &provider,
        Some(port),
      )
      .await
      {
        Ok(s) => s,
        Err(err) => {
          self.finish_hark_oauth_error(app, uuid, err).await;
          return;
        }
      };

      let browser_url = started.browser_url.clone();
      {
        let mut state = self.hark_login_state.lock().unwrap();
        state.nonces.insert(
          started.pkce.nonce.clone(),
          (uuid.to_string(), started.pkce.verifier, started.region),
        );
        state.latest_nonce = Some(started.pkce.nonce);
        state
          .last_oauth_urls
          .insert(uuid.to_string(), browser_url.clone());
      }

      {
        let mut locked = self.inner.lock().await;
        locked.hark_browser_waiting_uuid = Some(uuid.to_string());
        locked.notice = Some("Opened the Google authorization popup in the app; it will return automatically after authorization…".to_string());
        let snap = Self::snapshot_from_locked(&locked);
        drop(locked);
        self.emit_snapshot(app, &snap);
      }

      if let Err(err) = platform::mobile::open_auth_tab(app, &browser_url).await {
        self.finish_hark_oauth_error(app, uuid, err).await;
      }
    }
  }

  #[cfg(mobile)]
  async fn trigger_muse_external_google_oauth_mobile(
    &self,
    app: &AppHandle,
    key: AccountKey,
    view_instance_id: u64,
    oauth_url: String,
  ) {
    let valid_https = Url::parse(&oauth_url)
      .map(|u| u.scheme() == "https")
      .unwrap_or(false);
    if !valid_https {
      let snap = {
        let mut locked = self.inner.lock().await;
        locked.notice = Some(
          "Google OAuth 按政策需使用系统浏览器，请使用邮箱/手机号登录，或在账号设置中通过「导入 Cookie」载入登录态"
            .to_string(),
        );
        Self::snapshot_from_locked(&locked)
      };
      self.emit_snapshot(app, &snap);
      return;
    }

    #[cfg(target_os = "android")]
    let open_res = platform::mobile::open_auth_tab(app, &oauth_url).await;
    #[cfg(not(target_os = "android"))]
    let open_res = platform::mobile::open_external_url(app, &oauth_url).await;
    let snap_opt = {
      let mut locked = self.inner.lock().await;
      let matches = locked
        .active_slot
        .as_ref()
        .map(|s| s.account_key == key && s.view_instance_id == view_instance_id)
        .unwrap_or(false);
      if !matches {
        None
      } else {
        locked.notice = Some(match open_res {
          Ok(()) => "已在系统浏览器打开 Google 授权页；完成授权后本页连接器状态会自动同步（如回调页提示登录，请在系统浏览器登录同一 Muse 账号）".to_string(),
          Err(err) => format!("拉起系统浏览器完成 Google 授权失败：{err}"),
        });
        Some(Self::snapshot_from_locked(&locked))
      }
    };
    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
    }
  }

  #[cfg(mobile)]
  async fn handle_mobile_event(
    self: &Arc<Self>,
    app: &AppHandle,
    event: crate::platform::mobile::MobileSessionEvent,
  ) {
    use crate::platform::mobile::MobileSessionEvent;
    match event {
      MobileSessionEvent::PageCommitVisible {
        provider_id,
        uuid,
        switch_seq,
        view_instance_id,
        url,
      } => {
        let Some(pid) = ProviderId::parse(&provider_id) else {
          return;
        };
        let Some(norm_uuid) = normalize_uuid(&uuid) else {
          return;
        };
        let Ok(parsed_url) = Url::parse(&url) else {
          return;
        };
        self
          .commit_mobile_session(
            app,
            AccountKey {
              provider_id: pid,
              uuid: norm_uuid,
            },
            view_instance_id,
            switch_seq,
            parsed_url,
          )
          .await;
      }
      MobileSessionEvent::IdentityDetected {
        provider_id,
        uuid,
        switch_seq,
        view_instance_id,
        identity,
        avatar_url,
        quota_text,
        quota_percent,
        quota_detail_json,
      } => {
        let Some(pid) = ProviderId::parse(&provider_id) else {
          return;
        };
        let Some(norm_uuid) = normalize_uuid(&uuid) else {
          return;
        };
        let _ = switch_seq;
        let parsed_detail = quota_detail_json
          .as_deref()
          .and_then(|s| serde_json::from_str::<QuotaDetail>(s).ok());
        self
          .apply_detected_metadata(
            app,
            AccountKey {
              provider_id: pid,
              uuid: norm_uuid,
            },
            view_instance_id,
            if identity.is_empty() { None } else { Some(identity) },
            None,
            avatar_url,
            quota_text,
            quota_percent,
            parsed_detail,
          )
          .await;
      }
      MobileSessionEvent::SessionFailed {
        switch_seq,
        view_instance_id,
        reason,
      } => {
        let snap = {
          let mut locked = self.inner.lock().await;
          if self.current_seq.load(Ordering::SeqCst) != switch_seq {
            return;
          }
          let matches = locked
            .active_slot
            .as_ref()
            .map(|s| s.switch_seq == switch_seq && s.view_instance_id == view_instance_id)
            .unwrap_or(false);
          if !matches {
            return;
          }
          locked.active_slot = None;
          locked.notice = Some(reason);
          Self::snapshot_from_locked(&locked)
        };
        self.emit_snapshot(app, &snap);
      }
      MobileSessionEvent::ActivityClosed {
        switch_seq,
        view_instance_id,
      } => {
        let (snap, closed_xiaodou_key) = {
          let mut locked = self.inner.lock().await;
          let matched_key = locked
            .active_slot
            .as_ref()
            .filter(|s| s.switch_seq == switch_seq && s.view_instance_id == view_instance_id)
            .map(|s| s.account_key.clone());
          let Some(active_key) = matched_key else {
            return;
          };
          locked.active_slot = None;
          locked.pending_external_auth = None;
          let xd_key = if active_key.provider_id.is_xiaodou() {
            Some(active_key)
          } else {
            None
          };
          (Self::snapshot_from_locked(&locked), xd_key)
        };
        self.emit_snapshot(app, &snap);
        if let Some(xd_key) = closed_xiaodou_key {
          let mgr_xd = Arc::clone(self);
          let app_xd = app.clone();
          tauri::async_runtime::spawn(async move {
            let _ = mgr_xd.refresh_lightweight_account_status(&app_xd, xd_key, true).await;
          });
        }
      }
      MobileSessionEvent::ExternalAuthUnavailable {
        switch_seq,
        view_instance_id,
        reason,
        url,
      } => {
        let active_key_opt = {
          let mut locked = self.inner.lock().await;
          let active_key = locked
            .active_slot
            .as_ref()
            .filter(|s| s.switch_seq == switch_seq && s.view_instance_id == view_instance_id)
            .map(|s| s.account_key.clone());
          if active_key.is_some() {
            locked.pending_external_auth = None;
          }
          active_key
        };
        let Some(ak) = active_key_opt else {
          return;
        };
        if ak.provider_id.is_cue() {
          let _ = crate::platform::mobile::close_active_session(app, switch_seq).await;
          #[cfg(target_os = "ios")]
          tokio::time::sleep(std::time::Duration::from_millis(350)).await;
          let mgr_cue = Arc::clone(self);
          let app_cue = app.clone();
          let cue_uuid = ak.uuid;
          tauri::async_runtime::spawn(async move {
            let _ = mgr_cue.start_cue_browser_login(&app_cue, &cue_uuid).await;
          });
        } else if ak.provider_id.is_hark() {
          let mgr_hark = Arc::clone(self);
          let app_hark = app.clone();
          let hark_uuid = ak.uuid;
          let oauth_url = url.unwrap_or_default();
          tauri::async_runtime::spawn(async move {
            mgr_hark
              .trigger_hark_browser_login_mobile(&app_hark, &hark_uuid, switch_seq, &oauth_url)
              .await;
          });
        } else if ak.provider_id.is_muse()
          && url
            .as_deref()
            .and_then(|u| Url::parse(u).ok())
            .is_some_and(|parsed| parsed.scheme() == "https")
        {
          let mgr_muse = Arc::clone(self);
          let app_muse = app.clone();
          let oauth_url = url.unwrap_or_default();
          tauri::async_runtime::spawn(async move {
            mgr_muse
              .trigger_muse_external_google_oauth_mobile(&app_muse, ak, view_instance_id, oauth_url)
              .await;
          });
        } else {
          let snap = {
            let mut locked = self.inner.lock().await;
            locked.notice = Some(reason);
            Self::snapshot_from_locked(&locked)
          };
          self.emit_snapshot(app, &snap);
        }
      }
      MobileSessionEvent::OAuthCallback { url } => {
        let trimmed = url.trim().to_string();
        if let Some(payload) = crate::protocol_hark::parse_hark_callback_url(&trimmed) {
          let mgr_hark = Arc::clone(self);
          let app_hark = app.clone();
          tauri::async_runtime::spawn(async move {
            mgr_hark.handle_hark_oauth_callback(&app_hark, payload).await;
          });
        } else {
          #[cfg(target_os = "android")]
          if let Ok(parsed) = Url::parse(&trimmed) {
            if matches!(parsed.scheme(), "cue" | "cuedev") {
              let mgr_cue = Arc::clone(self);
              let app_cue = app.clone();
              tauri::async_runtime::spawn(async move {
                mgr_cue.handle_cue_desktop_callback(&app_cue, &trimmed).await;
              });
            }
          }
        }
      }
      MobileSessionEvent::RecreateRequested { previous_switch_seq } => {
        let fallback = {
          let mut locked = self.inner.lock().await;
          if self.current_seq.load(Ordering::SeqCst) == previous_switch_seq {
            locked.active_slot = None;
          }
          locked.store.last_committed.clone()
        };
        if let Some(committed_key) = fallback {
          let _ = self.switch_account_internal(app, committed_key, true).await;
        } else {
          let snap = self.get_snapshot().await;
          self.emit_snapshot(app, &snap);
        }
      }
      MobileSessionEvent::UpdateProgress {
        stage,
        downloaded,
        total,
        percent,
        message,
      } => {
        let _ = app.emit(
          "update-progress",
          crate::updater::UpdateProgressEvent {
            stage,
            downloaded,
            total,
            percent,
            message,
          },
        );
      }
      MobileSessionEvent::SessionLoggedOut {
        provider_id,
        uuid,
        switch_seq,
        view_instance_id,
      } => {
        let _ = switch_seq;
        let Some(pid) = ProviderId::parse(&provider_id) else {
          return;
        };
        let Some(norm_uuid) = normalize_uuid(&uuid) else {
          return;
        };
        self
          .apply_logged_out_state(
            app,
            AccountKey {
              provider_id: pid,
              uuid: norm_uuid,
            },
            view_instance_id,
          )
          .await;
      }
    }
  }

  #[cfg(mobile)]
  async fn commit_mobile_session(
    &self,
    app: &AppHandle,
    key: AccountKey,
    view_instance_id: u64,
    expected_seq: u64,
    committed_url: Url,
  ) {
    if self.current_seq.load(Ordering::SeqCst) != expected_seq {
      return;
    }

    let snap_opt = {
      let mut locked = self.inner.lock().await;
      if self.current_seq.load(Ordering::SeqCst) != expected_seq {
        return;
      }
      let Some(spec) = resolve_provider(&key.provider_id) else {
        return;
      };
      if classify_top_level_url(&spec, &committed_url, false) != NavigationDecision::AllowHttps {
        return;
      }
      if !locked.conflicts.is_empty() || locked.store.pending_cleanup.contains(&key) {
        self.hide_foreground_slot(app, expected_seq, &mut locked).await;
        return;
      }
      let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .cloned()
      else {
        self.hide_foreground_slot(app, expected_seq, &mut locked).await;
        return;
      };

      let slot_matches = locked
        .active_slot
        .as_ref()
        .map(|s| {
          s.account_key == key
            && s.view_instance_id == view_instance_id
            && s.switch_seq == expected_seq
        })
        .unwrap_or(false);
      if !slot_matches {
        return;
      }

      let prev_last = locked.store.last_committed.clone();
      locked.store.last_committed = Some(key.clone());
      if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
        locked.store.last_committed = prev_last;
        self.hide_foreground_slot(app, expected_seq, &mut locked).await;
        locked.notice = Some(format!("Failed to save the account record; returned to the account manager page: {err}"));
        Some(Self::snapshot_from_locked(&locked))
      } else {
        if let Some(slot) = &mut locked.active_slot {
          slot.committed = true;
        }
        let title = format!("{} · {}", spec.info.short_name, acc.alias);
        let _ = crate::platform::mobile::update_account_title(app, expected_seq, &title).await;
        Some(Self::snapshot_from_locked(&locked))
      }
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
    }
  }

  #[cfg(desktop)]
  async fn notify_external_auth_policy(
    &self,
    app: &AppHandle,
    key: AccountKey,
    view_instance_id: u64,
  ) {
    let snap_opt = {
      let mut locked = self.inner.lock().await;
      let matches = locked
        .active_slot
        .as_ref()
        .map(|s| s.account_key == key && s.view_instance_id == view_instance_id)
        .unwrap_or(false);
      if !matches {
        return;
      }
      let cur_seq = self.current_seq.load(Ordering::SeqCst);
      let entry_ok = resolve_provider(&key.provider_id)
        .and_then(|spec| {
          Url::parse(&spec.info.entry_url)
            .ok()
            .map(|u| is_verified_callback_origin(&spec, &u))
        })
        .unwrap_or(false);
      locked.pending_external_auth = Some(PendingExternalAuth {
        account_key: key.clone(),
        switch_seq: cur_seq,
        nonce: format!("{}-{}", key.provider_id.as_str(), Uuid::new_v4().simple()),
      });
      if !entry_ok || locked.pending_external_auth.is_some() {
        locked.pending_external_auth = None;
      }
      locked.notice = Some(
        "Google OAuth 按政策禁止内嵌 WebView，请使用邮箱、手机号登录，或点击账号设置使用「导入 Cookie」载入系统浏览器登录态"
          .to_string(),
      );
      Some(Self::snapshot_from_locked(&locked))
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
    }
  }

  #[cfg(desktop)]
  async fn probe_meta_account_center_email(
    self: Arc<Self>,
    app: AppHandle,
    key: AccountKey,
    view_instance_id: u64,
  ) {
    let Ok(meta_url) = Url::parse("https://accountscenter.meta.com/") else {
      return;
    };
    let Ok(parsed_uuid) = Uuid::parse_str(&key.uuid) else {
      return;
    };

    let (proxy_raw, profile_dir) = {
      let locked = self.inner.lock().await;
      if !Self::is_view_instance_valid(&locked, &key, view_instance_id) {
        return;
      }
      let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid && a.auto_alias)
      else {
        return;
      };
      let proxy_str = Self::resolve_account_effective_proxy(&locked.store, acc)
        .ok()
        .flatten()
        .map(|u| u.to_string())
        .or_else(|| acc.proxy_url.clone())
        .unwrap_or_default();
      let p_dir = locked.app_data_dir.join("profiles").join(&key.uuid);
      (proxy_str, p_dir)
    };

    #[cfg(windows)]
    let has_win_cookies = self
      .read_windows_cookies_for_url(&app, &key, meta_url.clone())
      .await
      .is_ok_and(|(hdr, _)| !hdr.trim().is_empty());
    #[cfg(not(windows))]
    let has_win_cookies = true;

    #[cfg(target_os = "macos")]
    {
      let Ok((hdr, _)) =
        platform::read_macos_cookies_for_url(&app, parsed_uuid, meta_url.clone()).await
      else {
        return;
      };
      if hdr.trim().is_empty() {
        return;
      }
    }
    #[cfg(windows)]
    {
      if !has_win_cookies {
        return;
      }
    }
    #[cfg(not(windows))]
    let _ = has_win_cookies;

    let Ok(proxy) = platform::parse_account_proxy(&proxy_raw) else {
      return;
    };
    let Some(window) = app.get_window("main") else {
      return;
    };
    let instance_id = self.view_counter.fetch_add(1, Ordering::SeqCst);
    #[allow(unused_mut)]
    let mut builder = tauri::webview::WebviewBuilder::new(
      format!("meta-id-{instance_id}"),
      tauri::WebviewUrl::External("about:blank".parse().expect("valid blank url")),
    )
    .focused(false)
    .on_navigation(|nav_url| {
      if nav_url.as_str() == "about:blank" {
        return true;
      }
      if nav_url.scheme() != "https" {
        return false;
      }
      nav_url
        .host_str()
        .map(|h| {
          let low = h.to_ascii_lowercase();
          low == "meta.com" || low.ends_with(".meta.com")
        })
        .unwrap_or(false)
    });

    #[cfg(target_os = "macos")]
    {
      let _ = &proxy;
      builder = builder
        .data_store_identifier(*parsed_uuid.as_bytes())
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15");
    }
    #[cfg(not(target_os = "macos"))]
    {
      builder = builder.data_directory(profile_dir.clone());
    }
    #[cfg(windows)]
    {
      let Ok(b) = platform::with_windows_account_proxy(
        builder,
        proxy.as_ref(),
        &app.config().identifier,
      ) else {
        return;
      };
      builder = b;
    }

    let (position, size) = Self::initial_hidden_child_rect(&window);
    let Ok(temp_wv) = window.add_child(builder, position, size) else {
      return;
    };
    let _ = temp_wv.hide();

    let run_probe = async {
      if platform::verify_desktop_profile_binding(&temp_wv, parsed_uuid, &profile_dir)
        .await
        .is_err()
      {
        return;
      }
      if temp_wv.navigate(meta_url).is_err() {
        return;
      }
      for attempt in 0..16 {
        tokio::time::sleep(std::time::Duration::from_millis(if attempt == 0 { 800 } else { 600 }))
          .await;
        let still_needed = {
          let locked = self.inner.lock().await;
          Self::is_view_instance_valid(&locked, &key, view_instance_id)
            && locked
              .store
              .accounts
              .iter()
              .any(|a| a.provider_id == key.provider_id && a.uuid == key.uuid && a.auto_alias)
        };
        if !still_needed {
          break;
        }
        let Some(probe) = Self::eval_identity_probe(&temp_wv).await else {
          continue;
        };
        if probe.logged_out {
          break;
        }
        if !probe.email.is_empty() {
          let _ = self
            .apply_detected_metadata(
              &app,
              key.clone(),
              view_instance_id,
              Some(probe.email),
              None,
              None,
              None,
              None,
              None,
            )
            .await;
          break;
        }
      }
    };

    run_probe.await;
    let _ = temp_wv.close();
  }

  #[cfg(desktop)]
  fn spawn_desktop_identity_watcher(
    self: &Arc<Self>,
    app: AppHandle,
    key: AccountKey,
    view_instance_id: u64,
    probe_notify: Arc<tokio::sync::Notify>,
  ) {
    let mgr = Arc::clone(self);
    tauri::async_runtime::spawn(async move {
      let mut tick_count: u32 = 0;
      let mut consecutive_auth_ticks: u32 = 0;
      let mut consecutive_logged_out: u8 = 0;
      let mut consecutive_page_error: u8 = 0;
      let mut stale_session_reset_done = false;
      let mut has_confirmed_auth = false;
      let mut meta_center_probed = false;
      let mut next_delay_ms: Option<u64> = None;
      loop {
        if let Some(delay_ms) = next_delay_ms.take() {
          if consecutive_logged_out == 1 || consecutive_page_error == 1 {
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
          } else {
            tokio::select! {
              _ = tokio::time::sleep(std::time::Duration::from_millis(delay_ms)) => {},
              _ = probe_notify.notified() => {},
            }
          }
        }
        tick_count = tick_count.saturating_add(1);

        let labels_opt = {
          let locked = mgr.inner.lock().await;
          let account_exists = locked
            .store
            .accounts
            .iter()
            .any(|a| a.provider_id == key.provider_id && a.uuid == key.uuid);
          if !account_exists {
            None
          } else {
            locked.warm_pool.get(&key).and_then(|e| {
              if e.view_instance_id == view_instance_id && e.alive_flag.load(Ordering::SeqCst) {
                Some((e.webview_label.clone(), e.popup_label.clone()))
              } else {
                None
              }
            })
          }
        };

        let Some((wv_label, popup_label)) = labels_opt else {
          let mut locked = mgr.inner.lock().await;
          if let Some(entry) = locked.warm_pool.get_mut(&key) {
            if entry.view_instance_id == view_instance_id {
              entry.watcher_running = false;
            }
          }
          break;
        };

        if let Some(p_label) = popup_label {
          if let Some(p_wv) = app.get_webview(&p_label) {
            if let Some(probe) = Self::eval_identity_probe(&p_wv).await {
              let popup_hint = if !probe.email.is_empty() {
                Some(probe.email)
              } else if !probe.typed.is_empty() {
                Some(probe.typed)
              } else {
                None
              };
              if let Some(hint_val) = popup_hint {
                let mut locked = mgr.inner.lock().await;
                if let Some(entry) = locked.warm_pool.get_mut(&key) {
                  if entry.view_instance_id == view_instance_id {
                    entry.captured_identity_hint = Some(hint_val);
                  }
                }
              }
            }
          }
        }

        let Some(main_wv) = app.get_webview(&wv_label) else {
          let mut locked = mgr.inner.lock().await;
          if let Some(entry) = locked.warm_pool.get_mut(&key) {
            if entry.view_instance_id == view_instance_id {
              entry.watcher_running = false;
            }
          }
          break;
        };
        let Some(probe) = Self::eval_identity_probe(&main_wv).await else {
          next_delay_ms = Some(if tick_count < 6 { 800 } else { 6500 });
          continue;
        };

        if let Some(idx) = probe.pending_hotkey {
          let mgr_hotkey = Arc::clone(&mgr);
          let app_hotkey = app.clone();
          tauri::async_runtime::spawn(async move {
            let _ = mgr_hotkey.switch_account_by_index(&app_hotkey, idx).await;
          });
        }

        let (resolved_identity, soft_identity) = {
          let mut locked = mgr.inner.lock().await;
          let cookie_hint = locked.cookie_identity_hints.get(&key).cloned();
          if let Some(entry) = locked.warm_pool.get_mut(&key) {
            if entry.view_instance_id == view_instance_id {
              if !probe.typed.is_empty() {
                entry.captured_identity_hint = Some(probe.typed.clone());
              }
              if probe.is_auth {
                let strong = if !probe.email.is_empty() {
                  Some(probe.email)
                } else if entry.captured_identity_hint.is_some() {
                  entry.captured_identity_hint.clone()
                } else {
                  cookie_hint
                };
                let soft = if strong.is_none() {
                  if !probe.display_name.is_empty() {
                    Some(probe.display_name)
                  } else if consecutive_auth_ticks >= 3 {
                    Some("已登录账号".to_string())
                  } else {
                    None
                  }
                } else {
                  None
                };
                (strong, soft)
              } else {
                (None, None)
              }
            } else {
              (None, None)
            }
          } else {
            (None, None)
          }
        };

        if probe.is_auth {
          has_confirmed_auth = true;
          consecutive_auth_ticks = consecutive_auth_ticks.saturating_add(1);
          consecutive_logged_out = 0;
          consecutive_page_error = 0;
          stale_session_reset_done = false;
          if key.provider_id.is_muse() && resolved_identity.is_none() && !meta_center_probed {
            let needs_meta_probe = {
              let locked = mgr.inner.lock().await;
              locked
                .store
                .accounts
                .iter()
                .any(|a| a.provider_id == key.provider_id && a.uuid == key.uuid && a.auto_alias)
            };
            if needs_meta_probe {
              meta_center_probed = true;
              tauri::async_runtime::spawn(
                Arc::clone(&mgr).probe_meta_account_center_email(
                  app.clone(),
                  key.clone(),
                  view_instance_id,
                ),
              );
            }
          }
          let (just_authenticated, needs_cookie_check) = mgr
            .apply_detected_metadata(
              &app,
              key.clone(),
              view_instance_id,
              resolved_identity,
              soft_identity,
              if probe.avatar.is_empty() {
                None
              } else {
                Some(probe.avatar)
              },
              if probe.quota_text.is_empty() {
                None
              } else {
                Some(probe.quota_text)
              },
              probe.quota_pct,
              probe.quota_detail,
            )
            .await;
          if just_authenticated || needs_cookie_check {
            let mgr_cookie = Arc::clone(&mgr);
            let app_cookie = app.clone();
            let key_cookie = key.clone();
            tauri::async_runtime::spawn(async move {
              mgr_cookie
                .refresh_account_cookie_expiry(&app_cookie, key_cookie, just_authenticated)
                .await;
            });
          }
          next_delay_ms = Some(if tick_count < 6 { 950 } else { 6500 });
        } else if probe.logged_out {
          consecutive_auth_ticks = 0;
          meta_center_probed = false;
          consecutive_page_error = 0;
          consecutive_logged_out = consecutive_logged_out.saturating_add(1);
          if consecutive_logged_out >= 2 {
            mgr
              .apply_logged_out_state(&app, key.clone(), view_instance_id)
              .await;
            if probe.stale_session
              && !stale_session_reset_done
              && has_confirmed_auth
              && probe.typed.is_empty()
            {
              stale_session_reset_done = true;
              if key.provider_id.is_muse() {
                if let Ok(u) = Url::parse("https://muse.ai/api/logout") {
                  let _ = main_wv.navigate(u);
                }
              } else if key.provider_id.is_hark() {
                if let Ok(u) = Url::parse("https://app.hark.com/login") {
                  let _ = main_wv.navigate(u);
                }
              } else if key.provider_id.is_cue() {
                if let Ok(u) = Url::parse("https://cue.im/login?from=desktop&type=signIn&desktopAgents=1&redirectUrl=https%3A%2F%2Fcue.im%2Flogin-success%3FdesktopAgents%3D1%26agentsScheme%3Dcue") {
                  let _ = main_wv.navigate(u);
                }
              } else if key.provider_id.is_xiaodou() {
                if let Ok(u) = Url::parse("https://www.doubao.com/") {
                  let _ = main_wv.navigate(u);
                }
              } else if key.provider_id.is_dot() {
                if let Ok(u) = Url::parse("https://chatgpt.com/dots") {
                  let _ = main_wv.navigate(u);
                }
              }
            }
            has_confirmed_auth = false;
            next_delay_ms = Some(if tick_count < 6 { 950 } else { 6500 });
          } else {
            next_delay_ms = Some(300);
          }
        } else if !probe.page_error.is_empty() {
          consecutive_auth_ticks = 0;
          consecutive_logged_out = 0;
          consecutive_page_error = consecutive_page_error.saturating_add(1);
          if consecutive_page_error >= 2 {
            mgr
              .record_page_error_diag(&key, &probe.page_error, &probe.page_diag)
              .await;
            mgr
              .apply_page_error_state(&app, key.clone(), view_instance_id, probe.page_error)
              .await;
            next_delay_ms = Some(if tick_count < 6 { 950 } else { 6500 });
          } else {
            next_delay_ms = Some(400);
          }
        } else {
          consecutive_auth_ticks = 0;
          consecutive_logged_out = 0;
          consecutive_page_error = 0;
          next_delay_ms = Some(if tick_count < 6 { 500 } else { 6500 });
        }
      }
    });
  }

  #[cfg(desktop)]
  async fn eval_identity_probe(webview: &tauri::Webview) -> Option<DesktopProbeResult> {
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let tx_cell = Arc::new(std::sync::Mutex::new(Some(tx)));
    let tx_inner = Arc::clone(&tx_cell);
    webview
      .eval_with_callback(IDENTITY_PROBE_JS, move |raw| {
        if let Some(sender) = tx_inner.lock().unwrap().take() {
          let _ = sender.send(raw);
        }
      })
      .ok()?;

    let raw = tokio::time::timeout(std::time::Duration::from_millis(1200), rx)
      .await
      .ok()?
      .ok()?;

    let inner_json = serde_json::from_str::<String>(&raw).ok()?;
    let val = serde_json::from_str::<serde_json::Value>(&inner_json).ok()?;
    let is_auth = val.get("auth").and_then(|v| v.as_bool()).unwrap_or(false);
    let logged_out = val.get("loggedOut").and_then(|v| v.as_bool()).unwrap_or(false);
    let stale_session = val.get("staleSession").and_then(|v| v.as_bool()).unwrap_or(false);
    let page_error = val
      .get("pageError")
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .trim()
      .to_string();
    let page_diag = val
      .get("pageDiag")
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .trim()
      .to_string();
    let typed = val
      .get("typed")
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .trim()
      .to_string();
    let email = val
      .get("email")
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .trim()
      .to_string();
    let display_name = val
      .get("displayName")
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .trim()
      .to_string();
    let avatar = val
      .get("avatar")
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .trim()
      .to_string();
    let quota_text = val
      .get("quotaText")
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .trim()
      .to_string();
    let quota_pct = val
      .get("quotaPct")
      .and_then(|v| v.as_u64())
      .map(|n| n.min(100) as u8);
    let quota_detail = val
      .get("quotaDetail")
      .filter(|v| !v.is_null())
      .and_then(|v| serde_json::from_value::<QuotaDetail>(v.clone()).ok())
      .filter(|d| !d.plan_label.trim().is_empty() || !d.plan_value.trim().is_empty());
    let pending_hotkey = val
      .get("pendingHotkey")
      .and_then(|v| v.as_u64())
      .map(|n| n as u8);

    Some(DesktopProbeResult {
      is_auth,
      logged_out,
      stale_session,
      page_error,
      page_diag,
      typed,
      email,
      display_name,
      avatar,
      quota_text,
      quota_pct,
      quota_detail,
      pending_hotkey,
    })
  }

  fn is_view_instance_valid(locked: &InnerState, key: &AccountKey, view_instance_id: u64) -> bool {
    if view_instance_id == 0
      && (key.provider_id.is_cue()
        || key.provider_id.is_hark()
        || key.provider_id.is_muse()
        || key.provider_id.is_xiaodou()
        || key.provider_id.is_dot())
    {
      return true;
    }
    #[cfg(desktop)]
    {
      locked
        .warm_pool
        .get(key)
        .map(|e| e.view_instance_id == view_instance_id)
        .unwrap_or(false)
    }
    #[cfg(not(desktop))]
    {
      locked
        .active_slot
        .as_ref()
        .map(|s| s.account_key == *key && s.view_instance_id == view_instance_id)
        .unwrap_or(false)
    }
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  fn apply_page_error_state_locked(
    locked: &mut InnerState,
    key: AccountKey,
    view_instance_id: u64,
    message: &str,
  ) -> Option<ManagerSnapshot> {
    let trimmed = message.trim().to_string();
    if trimmed.is_empty() || !Self::is_view_instance_valid(locked, &key, view_instance_id) {
      return None;
    }
    if !locked
      .store
      .accounts
      .iter()
      .any(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
    {
      return None;
    }
    if locked.account_page_errors.get(&key) == Some(&trimmed) {
      return None;
    }
    locked.account_page_errors.insert(key, trimmed);
    Some(Self::snapshot_from_locked(locked))
  }

  #[cfg(desktop)]
  async fn record_page_error_diag(&self, key: &AccountKey, error: &str, diag: &str) {
    use std::io::Write;
    let path = {
      let locked = self.inner.lock().await;
      locked.app_data_dir.join("page_error_diag.log")
    };
    let ts = now_ms();
    let line = format!(
      "ts={ts} provider={} uuid={} error={} diag={}\n",
      key.provider_id.as_str(),
      key.uuid,
      error,
      diag
    );
    if let Ok(existing) = std::fs::read_to_string(&path) {
      if existing.len() > 256 * 1024 {
        let _ = std::fs::write(&path, line.as_bytes());
        return;
      }
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
      let _ = f.write_all(line.as_bytes());
    }
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  async fn apply_page_error_state(
    &self,
    app: &AppHandle,
    key: AccountKey,
    view_instance_id: u64,
    message: String,
  ) {
    let snap_opt = {
      let mut locked = self.inner.lock().await;
      Self::apply_page_error_state_locked(&mut locked, key, view_instance_id, &message)
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
    }
  }

  fn apply_logged_out_state_locked(
    locked: &mut InnerState,
    key: &AccountKey,
    view_instance_id: u64,
  ) -> Option<ManagerSnapshot> {
    if !Self::is_view_instance_valid(locked, key, view_instance_id) {
      return None;
    }

    #[cfg(desktop)]
    locked.cookie_checked_at.remove(key);
    locked.cookie_identity_hints.remove(key);
    let cleared_err = locked.account_page_errors.remove(key).is_some();

    let target = locked
      .store
      .accounts
      .iter_mut()
      .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)?;

    let revert_placeholder = target.auto_alias && target.alias == "已登录账号";
    let store_changed = revert_placeholder
      || !(target.auth_state == AuthState::LoggedOut
        && target.quota_detail.is_none()
        && target.quota_text.is_none()
        && target.quota_percent.is_none()
        && target.cookie_expires_at_ms.is_none()
        && !target.cookie_session_only);

    if !store_changed && !cleared_err {
      return None;
    }

    if store_changed {
      target.auth_state = AuthState::LoggedOut;
      if revert_placeholder {
        target.alias = "待登录账号".to_string();
      }
      target.quota_detail = None;
      target.quota_text = None;
      target.quota_percent = None;
      target.cookie_expires_at_ms = None;
      target.cookie_session_only = false;

      if save_store_atomic(&locked.store_path, &locked.store).is_err() {
        return None;
      }
    }

    Some(Self::snapshot_from_locked(locked))
  }

  async fn apply_logged_out_state(
    &self,
    app: &AppHandle,
    key: AccountKey,
    view_instance_id: u64,
  ) {
    if key.provider_id.is_cue() {
      self.stop_cue_realtime_listener(&key.uuid);
    }
    let snap_opt = {
      let mut locked = self.inner.lock().await;
      Self::apply_logged_out_state_locked(&mut locked, &key, view_instance_id)
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
      self.check_and_alert_account_health(app, &key).await;
    }
  }

  #[cfg(desktop)]
  #[allow(dead_code)]
  async fn apply_cookie_expiry_summary(
    &self,
    app: &AppHandle,
    key: &AccountKey,
    summary: platform::CookieExpirySummary,
  ) {
    let checked_at = now_ms();
    let snap_opt = {
      let mut locked = self.inner.lock().await;
      let Some(idx) = locked
        .store
        .accounts
        .iter()
        .position(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
      else {
        return;
      };
      if locked.store.accounts[idx].auth_state == AuthState::LoggedOut {
        return;
      }
      if summary.expires_at_ms.is_some() || summary.session_only {
        locked.cookie_checked_at.insert(key.clone(), checked_at);
      }
      let target = &mut locked.store.accounts[idx];
      if target.cookie_expires_at_ms == summary.expires_at_ms
        && target.cookie_session_only == summary.session_only
      {
        return;
      }
      target.cookie_expires_at_ms = summary.expires_at_ms;
      target.cookie_session_only = summary.session_only;
      if save_store_atomic(&locked.store_path, &locked.store).is_err() {
        return;
      }
      Some(Self::snapshot_from_locked(&locked))
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
      self.check_and_alert_account_health(app, key).await;
    }
  }

  #[cfg(desktop)]
  #[allow(dead_code)]
  async fn refresh_account_cookie_expiry(
    self: &Arc<Self>,
    app: &AppHandle,
    key: AccountKey,
    force: bool,
  ) {
    const COOKIE_CHECK_COOLDOWN_MS: u64 = 10 * 60 * 1000;
    let now = now_ms();

    #[cfg(not(any(target_os = "macos", windows)))]
    {
      let _ = (app, key, force, now, COOKIE_CHECK_COOLDOWN_MS);
      return;
    }

    #[cfg(any(target_os = "macos", windows))]
    {
      let url_opt = {
        let locked = self.inner.lock().await;
        let Some(account) = locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        else {
          return;
        };
        if account.auth_state == AuthState::LoggedOut {
          return;
        }
        if !force {
          if let Some(&last_checked) = locked.cookie_checked_at.get(&key) {
            if now.saturating_sub(last_checked) < COOKIE_CHECK_COOLDOWN_MS {
              return;
            }
          }
        }
        let Some(spec) = resolve_provider(&key.provider_id) else {
          return;
        };
        if !spec.info.enabled {
          return;
        }
        let Ok(url) = Url::parse(&spec.info.entry_url) else {
          return;
        };

        #[cfg(target_os = "macos")]
        let platform_target = Uuid::parse_str(&key.uuid).ok().map(|uuid| (url, uuid));

        #[cfg(windows)]
        let platform_target = locked
          .warm_pool
          .get(&key)
          .and_then(|entry| app.get_webview(&entry.webview_label))
          .map(|webview| (url, webview));

        platform_target
      };

      let Some((url, handle)) = url_opt else {
        return;
      };

      #[cfg(target_os = "macos")]
      let summary_res = platform::read_macos_cookies_for_url(app, handle, url)
        .await
        .map(|(_, summary)| summary);

      #[cfg(windows)]
      let summary_res = Self::read_windows_webview_cookies(handle, url)
        .await
        .map(|(_, summary)| summary);

      if let Ok(summary) = summary_res {
        self.apply_cookie_expiry_summary(app, &key, summary).await;
      }
    }
  }

  #[allow(clippy::too_many_arguments)]
  fn apply_detected_metadata_locked(
    locked: &mut InnerState,
    key: &AccountKey,
    view_instance_id: u64,
    identity_opt: Option<String>,
    soft_identity_opt: Option<String>,
    avatar_opt: Option<String>,
    quota_text_opt: Option<String>,
    quota_pct_opt: Option<u8>,
    quota_detail_opt: Option<QuotaDetail>,
  ) -> (Option<ManagerSnapshot>, bool, bool, Option<String>) {
    if !Self::is_view_instance_valid(locked, key, view_instance_id) {
      return (None, false, false, None);
    }

    let cleared_err = locked.account_page_errors.remove(key).is_some();

    let Some(target) = locked
      .store
      .accounts
      .iter_mut()
      .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
    else {
      return (None, false, false, None);
    };

    let mut changed = false;
    let mut became_authenticated = false;
    let mut alias_updated = None;

    if target.auth_state != AuthState::Authenticated {
      target.auth_state = AuthState::Authenticated;
      became_authenticated = true;
      changed = true;
    }

    if target.auto_alias {
      if let Some(raw_id) = identity_opt {
        let cleaned = raw_id.trim();
        if !cleaned.is_empty() && cleaned.len() <= 80 {
          if target.alias != cleaned {
            target.alias = cleaned.to_string();
            alias_updated = Some(cleaned.to_string());
          }
          target.auto_alias = false;
          changed = true;
        }
      } else if let Some(raw_soft) = soft_identity_opt {
        let cleaned = raw_soft.trim();
        if !cleaned.is_empty() && cleaned.len() <= 80 {
          let should_apply_soft = target.alias == "待登录账号"
            || (cleaned != "已登录账号" && target.alias != cleaned);
          if should_apply_soft {
            target.alias = cleaned.to_string();
            alias_updated = Some(cleaned.to_string());
            changed = true;
          }
        }
      }
    }

    if let Some(av) = avatar_opt {
      if av.starts_with("data:image/") && av.len() < 480_000 && target.avatar_url.as_ref() != Some(&av) {
        target.avatar_url = Some(av);
        changed = true;
      }
    }

    if let Some(detail) = quota_detail_opt {
      if target.quota_detail.as_ref() != Some(&detail) {
        target.quota_detail = Some(detail);
        changed = true;
      }
    }

    if let Some(qt) = quota_text_opt {
      let cleaned_qt = qt.trim();
      if !cleaned_qt.is_empty() && cleaned_qt.len() <= 60 {
        let is_placeholder = cleaned_qt == "额度充足" || cleaned_qt == "正在同步额度…";
        let should_overwrite = match (&target.quota_text, is_placeholder) {
          (Some(existing), true) if existing != "额度充足" && existing != "正在同步额度…" => false,
          (Some(existing), _) if existing == cleaned_qt && target.quota_percent == quota_pct_opt => false,
          _ => true,
        };
        if should_overwrite {
          target.quota_text = Some(cleaned_qt.to_string());
          target.quota_percent = quota_pct_opt;
          changed = true;
        }
      }
    }

    let needs_cookie_check =
      became_authenticated || (target.cookie_expires_at_ms.is_none() && !target.cookie_session_only);

    let snap_opt = if changed {
      if save_store_atomic(&locked.store_path, &locked.store).is_ok() {
        Some(Self::snapshot_from_locked(locked))
      } else {
        None
      }
    } else if cleared_err {
      Some(Self::snapshot_from_locked(locked))
    } else {
      None
    };

    let fg_title = if snap_opt.is_some() {
      alias_updated.and_then(|new_alias| {
        let is_fg = locked
          .active_slot
          .as_ref()
          .map(|s| s.committed && &s.account_key == key)
          .unwrap_or(false);
        if is_fg {
          let short_name = resolve_provider(&key.provider_id)
            .map(|s| s.info.short_name)
            .unwrap_or_else(|| key.provider_id.as_str().to_string());
          Some(format!("{short_name} · {new_alias}"))
        } else {
          None
        }
      })
    } else {
      None
    };

    (snap_opt, became_authenticated, needs_cookie_check, fg_title)
  }

  #[allow(clippy::too_many_arguments)]
  async fn apply_detected_metadata(
    self: &Arc<Self>,
    app: &AppHandle,
    key: AccountKey,
    view_instance_id: u64,
    identity_opt: Option<String>,
    soft_identity_opt: Option<String>,
    avatar_opt: Option<String>,
    quota_text_opt: Option<String>,
    quota_pct_opt: Option<u8>,
    quota_detail_opt: Option<QuotaDetail>,
  ) -> (bool, bool) {
    let (snap_opt, became_authenticated, needs_cookie_check, fg_title) = {
      let mut locked = self.inner.lock().await;
      Self::apply_detected_metadata_locked(
        &mut locked,
        &key,
        view_instance_id,
        identity_opt,
        soft_identity_opt,
        avatar_opt,
        quota_text_opt,
        quota_pct_opt,
        quota_detail_opt,
      )
    };

    if let Some(title) = fg_title {
      #[cfg(desktop)]
      if let Some(main_win) = app.get_window("main") {
        let _ = main_win.set_title(&title);
      }
      #[cfg(mobile)]
      {
        let seq_opt = {
          let locked = self.inner.lock().await;
          locked.active_slot.as_ref().map(|s| s.switch_seq)
        };
        if let Some(seq) = seq_opt {
          let _ = crate::platform::mobile::update_account_title(app, seq, &title).await;
        }
      }
    }

    #[allow(unused_mut)]
    if let Some(mut snap) = snap_opt {
      if became_authenticated && key.provider_id.is_hark() {
        #[cfg(desktop)]
        {
          let mut locked = self.inner.lock().await;
          if locked.hark_browser_waiting_uuid.as_deref() == Some(key.uuid.as_str()) {
            locked.hark_browser_waiting_uuid = None;
            Self::apply_desktop_layout_locked(app, &locked);
            snap = Self::snapshot_from_locked(&locked);
          }
        }
      }
      if became_authenticated && key.provider_id.is_cue() && view_instance_id > 0 {
        #[cfg(desktop)]
        {
          let mut locked = self.inner.lock().await;
          if let Some(entry) = locked.warm_pool.remove(&key) {
            Self::close_warm_entry(app, entry);
          }
          Self::apply_desktop_layout_locked(app, &locked);
          snap = Self::snapshot_from_locked(&locked);
        }
        #[cfg(mobile)]
        {
          let next_seq = self.current_seq.load(Ordering::SeqCst);
          let _ = crate::platform::mobile::close_active_session(app, next_seq).await;
        }
      }
      if became_authenticated && key.provider_id.is_xiaodou() && view_instance_id > 0 {
        let should_close = {
          let locked = self.inner.lock().await;
          locked
            .store
            .accounts
            .iter()
            .any(|a| a.provider_id == key.provider_id && a.uuid == key.uuid && a.lightweight_chat)
        };
        if should_close {
          #[cfg(desktop)]
          {
            let mut locked = self.inner.lock().await;
            if let Some(entry) = locked.warm_pool.remove(&key) {
              Self::close_warm_entry(app, entry);
            }
            Self::apply_desktop_layout_locked(app, &locked);
            snap = Self::snapshot_from_locked(&locked);
          }
          #[cfg(mobile)]
          {
            let next_seq = self.current_seq.load(Ordering::SeqCst);
            let _ = crate::platform::mobile::close_active_session(app, next_seq).await;
          }
        }
        let mgr_xd = Arc::clone(self);
        let app_xd = app.clone();
        let key_xd = key.clone();
        tauri::async_runtime::spawn(async move {
          let proxy_url = {
            let locked = mgr_xd.inner.lock().await;
            locked
              .store
              .accounts
              .iter()
              .find(|a| a.provider_id == key_xd.provider_id && a.uuid == key_xd.uuid)
              .and_then(|acc| Self::resolve_account_effective_proxy(&locked.store, acc).ok().flatten())
          };
          if let Ok(cookie_header) = mgr_xd.read_protocol_cookie_header_for_key(&app_xd, &key_xd).await {
            if let crate::protocol_client::ProtocolOutcome::Ok(st) =
              crate::protocol_xiaodou::fetch_account_status(proxy_url.as_ref(), &cookie_header).await
            {
              let resolved_id = st.name.or(st.mobile);
              let snap_opt = {
                let mut locked = mgr_xd.inner.lock().await;
                Self::apply_detected_metadata_locked(
                  &mut locked,
                  &key_xd,
                  0,
                  resolved_id,
                  None,
                  st.avatar_url,
                  st.quota_text,
                  st.quota_percent,
                  st.quota_detail,
                )
                .0
              };
              if let Some(snap) = snap_opt {
                mgr_xd.emit_snapshot(&app_xd, &snap);
              }
            }
          }
        });
      }
      self.emit_snapshot(app, &snap);
      self.check_and_alert_account_health(app, &key).await;
    }

    (became_authenticated, needs_cookie_check)
  }

  fn resolve_member_alias_locked(locked: &InnerState, key: &AccountKey) -> Option<String> {
    if key.provider_id.is_external() {
      locked
        .store
        .external_agents
        .iter()
        .find(|e| e.account_key() == *key)
        .map(|e| e.name.clone())
    } else {
      locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        .map(|a| a.alias.clone())
    }
  }

  fn is_account_group_eligible(acc: &AccountRecord, now: u64) -> bool {
    resolve_provider(&acc.provider_id).is_some_and(|s| s.info.enabled)
      && acc.auth_state == AuthState::Authenticated
      && acc.cookie_expires_at_ms.is_none_or(|exp| exp > now)
  }

  fn normalize_group_members(
    locked: &InnerState,
    raw_members: Vec<AccountKey>,
    allowed_existing: Option<&[AccountKey]>,
  ) -> Result<Vec<AccountKey>, String> {
    let now = now_ms();
    let mut members = Vec::new();
    for raw in raw_members {
      let Some(uuid) = normalize_uuid(&raw.uuid) else {
        continue;
      };
      let key = AccountKey {
        provider_id: raw.provider_id,
        uuid,
      };
      if members.contains(&key) {
        continue;
      }
      if key.provider_id.is_external() {
        if !locked
          .store
          .external_agents
          .iter()
          .any(|e| e.account_key() == key)
        {
          return Err("The selected API/CLI member does not exist or has been removed".to_string());
        }
        members.push(key);
        continue;
      }
      let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
      else {
        return Err("The selected account does not exist or has been removed".to_string());
      };
      if acc.auth_state == AuthState::LoggedOut {
        return Err(format!("Account \"{}\" is logged out and cannot join the group", acc.alias));
      }
      let already_member = allowed_existing.is_some_and(|ex| ex.contains(&key));
      if !already_member && !Self::is_account_group_eligible(acc, now) {
        return Err(format!(
          "Account \"{}\" has not completed a valid login (or its login has expired)",
          acc.alias
        ));
      }
      members.push(key);
    }

    if members.is_empty() {
      return Err("Please select at least 1 available member".to_string());
    }
    if members.len() > MAX_GROUP_MEMBERS {
      return Err(format!("A single group chat supports at most {} members", MAX_GROUP_MEMBERS));
    }
    Ok(members)
  }

  fn set_group_window_title(app: &AppHandle, group_name: Option<&str>) {
    #[cfg(desktop)]
    if let Some(main_win) = app.get_window("main") {
      let title = match group_name {
        Some(name) if !name.trim().is_empty() => format!("{APP_TITLE} · 群聊 · {}", name.trim()),
        _ => format!("{APP_TITLE} · 群聊"),
      };
      let _ = main_win.set_title(&title);
    }
    #[cfg(not(desktop))]
    let _ = (app, group_name);
  }

  fn starts_with_ignore_case(haystack: &str, needle: &str) -> Option<usize> {
    let n_chars: Vec<char> = needle.chars().flat_map(|c| c.to_lowercase()).collect();
    if n_chars.is_empty() {
      return None;
    }
    let mut matched_idx = 0usize;
    for (byte_idx, ch) in haystack.char_indices() {
      for lc in ch.to_lowercase() {
        if matched_idx >= n_chars.len() || lc != n_chars[matched_idx] {
          return None;
        }
        matched_idx += 1;
      }
      if matched_idx == n_chars.len() {
        return Some(byte_idx + ch.len_utf8());
      }
    }
    None
  }

  fn member_mention_provider_tag(provider_id: &ProviderId) -> &'static str {
    if provider_id.is_muse() {
      "Muse"
    } else if provider_id.is_hark() {
      "Hark"
    } else if provider_id.is_cue() {
      "Cue"
    } else if provider_id.is_xiaodou() {
      "小豆"
    } else if provider_id.is_dot() {
      "Dot"
    } else if provider_id.is_api() {
      "API"
    } else if provider_id.is_cli() {
      "CLI"
    } else {
      "AI"
    }
  }

  fn build_member_mention_tokens(members: &[(AccountKey, String)]) -> Vec<(&AccountKey, String)> {
    let mut out = Vec::with_capacity(members.len() * 3);
    for (k, alias) in members {
      let trimmed = alias.trim();
      if trimmed.is_empty() {
        continue;
      }
      let tag = Self::member_mention_provider_tag(&k.provider_id);
      out.push((k, format!("{trimmed}({tag})")));
      out.push((k, format!("{tag}:{trimmed}")));
      out.push((k, trimmed.to_string()));
    }
    out.sort_by_key(|(_, token)| std::cmp::Reverse(token.chars().count()));
    out
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  fn parse_at_mentions(
    content: &str,
    members: &[(AccountKey, String)],
  ) -> (bool, Vec<AccountKey>) {
    let sorted_aliases = Self::build_member_mention_tokens(members);

    let mut mentioned = Vec::new();
    for (idx, ch) in content.char_indices() {
      if ch != '@' {
        continue;
      }
      if idx > 0
        && content[..idx]
          .chars()
          .next_back()
          .is_some_and(|prev| prev.is_ascii_alphanumeric())
      {
        continue;
      }
      let after = &content[idx + 1..];
      if after.starts_with("全体成员")
        || after.starts_with("全体")
        || after.starts_with("所有人")
      {
        return (true, Vec::new());
      }
      if let Some(end) = Self::starts_with_ignore_case(after, "all") {
        if !after[end..]
          .chars()
          .next()
          .is_some_and(|next| next.is_ascii_alphanumeric() || next == '_' || next == '-')
        {
          return (true, Vec::new());
        }
      }
      // Indonesian "@semua" (the frontend mention menu offers "semua" as the
      // mention-all keyword alongside "all").
      if let Some(end) = Self::starts_with_ignore_case(after, "semua") {
        if !after[end..]
          .chars()
          .next()
          .is_some_and(|next| next.is_ascii_alphanumeric() || next == '_' || next == '-')
        {
          return (true, Vec::new());
        }
      }
      for (key, alias) in &sorted_aliases {
        if let Some(end) = Self::starts_with_ignore_case(after, alias) {
          let needs_ascii_boundary = alias
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_alphanumeric());
          if needs_ascii_boundary
            && after[end..]
              .chars()
              .next()
              .is_some_and(|next| next.is_ascii_alphanumeric())
          {
            continue;
          }
          if !mentioned.contains(*key) {
            mentioned.push((*key).clone());
          }
          break;
        }
      }
    }
    (false, mentioned)
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  fn strip_routing_mentions(content: &str, members: &[(AccountKey, String)]) -> String {
    let sorted_aliases: Vec<String> = Self::build_member_mention_tokens(members)
      .into_iter()
      .map(|(_, tok)| tok)
      .collect();

    let mut out = String::with_capacity(content.len());
    let mut cursor = 0usize;
    while cursor < content.len() {
      let rest = &content[cursor..];
      let Some(ch) = rest.chars().next() else {
        break;
      };
      if ch != '@' {
        out.push(ch);
        cursor += ch.len_utf8();
        continue;
      }
      let preceded_by_alnum = cursor > 0
        && content[..cursor]
          .chars()
          .next_back()
          .is_some_and(|prev| prev.is_ascii_alphanumeric());
      if preceded_by_alnum {
        out.push(ch);
        cursor += ch.len_utf8();
        continue;
      }

      let after = &content[cursor + 1..];
      let mut matched_len: Option<usize> = None;
      for kw in ["全体成员", "所有人", "全体"] {
        if after.starts_with(kw) {
          matched_len = Some(kw.len());
          break;
        }
      }
      if matched_len.is_none() {
        if let Some(end) = Self::starts_with_ignore_case(after, "all") {
          if !after[end..]
            .chars()
            .next()
            .is_some_and(|next| next.is_ascii_alphanumeric() || next == '_' || next == '-')
          {
            matched_len = Some(end);
          }
        }
      }
      if matched_len.is_none() {
        for alias in &sorted_aliases {
          if let Some(end) = Self::starts_with_ignore_case(after, alias) {
            let needs_ascii_boundary = alias
              .chars()
              .last()
              .is_some_and(|c| c.is_ascii_alphanumeric());
            if needs_ascii_boundary
              && after[end..]
                .chars()
                .next()
                .is_some_and(|next| next.is_ascii_alphanumeric())
            {
              continue;
            }
            matched_len = Some(end);
            break;
          }
        }
      }

      if let Some(m_len) = matched_len {
        cursor += 1 + m_len;
        while let Some(sep) = content[cursor..].chars().next() {
          if sep == ' ' || sep == '\t' || sep == '、' {
            cursor += sep.len_utf8();
          } else {
            break;
          }
        }
      } else {
        out.push(ch);
        cursor += ch.len_utf8();
      }
    }

    let cleaned = out
      .trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, '，' | ',' | '、' | '：' | ':')
      })
      .trim()
      .to_string();
    if cleaned.is_empty() {
      content.trim().to_string()
    } else {
      cleaned
    }
  }

  fn compute_group_knowledge_fingerprint(group: &GroupChatRecord, member: &AccountKey) -> u64 {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    group.shared_context.hash(&mut hasher);
    for skill in &group.shared_skills {
      if skill.enabled {
        skill.id.hash(&mut hasher);
        skill.name.hash(&mut hasher);
        skill.content.hash(&mut hasher);
      }
    }
    if let Some(role_entry) = group.member_roles.iter().find(|r| &r.member == member) {
      role_entry.role.hash(&mut hasher);
    }
    hasher.finish()
  }

  pub async fn select_group_chat(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: Option<String>,
  ) -> Result<ManagerSnapshot, String> {
    let next_seq = self.current_seq.fetch_add(1, Ordering::SeqCst) + 1;
    let (snap, group_name) = {
      let mut locked = self.inner.lock().await;
      let cleaned_id = group_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
      let resolved = match cleaned_id {
        Some(ref gid) => {
          let found = locked
            .store
            .group_chats
            .iter()
            .find(|g| &g.id == gid)
            .cloned()
            .ok_or_else(|| "Group chat not found".to_string())?;
          Some(found)
        }
        None => locked.store.group_chats.first().cloned(),
      };

      self.hide_foreground_slot(app, next_seq, &mut locked).await;
      locked.notice = None;
      locked.active_group_id = resolved.as_ref().map(|g| g.id.clone());
      #[cfg(desktop)]
      Self::apply_desktop_layout_locked(app, &locked);
      (Self::snapshot_from_locked(&locked), resolved.map(|g| g.name))
    };

    Self::set_group_window_title(app, group_name.as_deref());
    Ok(snap)
  }

  pub async fn create_group_chat(
    self: &Arc<Self>,
    app: &AppHandle,
    name: String,
    members: Vec<AccountKey>,
    workflow_mode: Option<GroupWorkflowMode>,
    free_chat: Option<bool>,
    moderator: Option<AccountKey>,
  ) -> Result<ManagerSnapshot, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
      return Err("Group name cannot be empty".to_string());
    }
    if clean_name.chars().count() > 32 {
      return Err("Group name cannot exceed 32 characters".to_string());
    }

    let next_seq = self.current_seq.fetch_add(1, Ordering::SeqCst) + 1;
    let (snap, final_name) = {
      let mut locked = self.inner.lock().await;
      let valid_members = Self::normalize_group_members(&locked, members, None)?;
      // MusK v2.1: group settings are chosen at creation time. A moderator
      // must be one of the members being added.
      if let Some(ref mod_key) = moderator {
        if !valid_members.contains(mod_key) {
          return Err("The moderator must be a member of this group".to_string());
        }
      }
      let record = GroupChatRecord {
        id: Uuid::new_v4().hyphenated().to_string(),
        name: clean_name.to_string(),
        members: valid_members,
        created_at_ms: now_ms(),
        messages: Vec::new(),
        shared_context: String::new(),
        shared_skills: Vec::new(),
        member_roles: Vec::new(),
        workflow_mode: workflow_mode.unwrap_or_default(),
        max_relay_hops: 2,
        thread_bindings: Vec::new(),
        free_chat: free_chat.unwrap_or(false),
        moderator,
      };
      let new_id = record.id.clone();
      locked.store.group_chats.push(record);
      if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
        locked.store.group_chats.pop();
        return Err(err);
      }
      self.mark_store_dirty();

      self.hide_foreground_slot(app, next_seq, &mut locked).await;
      locked.active_group_id = Some(new_id);
      locked.notice = None;
      #[cfg(desktop)]
      Self::apply_desktop_layout_locked(app, &locked);
      (Self::snapshot_from_locked(&locked), clean_name.to_string())
    };

    Self::set_group_window_title(app, Some(&final_name));
    Ok(snap)
  }

  pub async fn update_group_chat(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: String,
    name: String,
    members: Vec<AccountKey>,
    workflow_mode: Option<GroupWorkflowMode>,
    free_chat: Option<bool>,
    moderator: Option<Option<AccountKey>>,
  ) -> Result<ManagerSnapshot, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
      return Err("Group name cannot be empty".to_string());
    }
    if clean_name.chars().count() > 32 {
      return Err("Group name cannot exceed 32 characters".to_string());
    }

    let (snap, active_name) = {
      let mut locked = self.inner.lock().await;
      let idx = locked
        .store
        .group_chats
        .iter()
        .position(|g| g.id == group_id)
        .ok_or_else(|| "Group chat not found".to_string())?;
      let existing_members = locked.store.group_chats[idx].members.clone();
      let valid_members =
        Self::normalize_group_members(&locked, members, Some(&existing_members))?;

      let prev_name = locked.store.group_chats[idx].name.clone();
      let prev_roles = locked.store.group_chats[idx].member_roles.clone();
      let prev_bindings = locked.store.group_chats[idx].thread_bindings.clone();
      // MusK v2.1: group settings travel with the edit dialog. An explicit
      // moderator of None clears it; an omitted one keeps the stored value
      // (and a stored moderator dropped from the member list is cleared).
      let prev_workflow_mode = locked.store.group_chats[idx].workflow_mode;
      let prev_free_chat = locked.store.group_chats[idx].free_chat;
      let prev_moderator = locked.store.group_chats[idx].moderator.clone();
      let new_workflow_mode = workflow_mode.unwrap_or(prev_workflow_mode);
      let new_free_chat = free_chat.unwrap_or(prev_free_chat);
      let new_moderator = match moderator {
        Some(m) => {
          if let Some(ref mod_key) = m {
            if !valid_members.contains(mod_key) {
              return Err("The moderator must be a member of this group".to_string());
            }
          }
          m
        }
        None => match prev_moderator.clone() {
          Some(ref k) if !valid_members.contains(k) => None,
          other => other,
        },
      };
      locked.store.group_chats[idx].name = clean_name.to_string();
      locked.store.group_chats[idx].members = valid_members.clone();
      locked.store.group_chats[idx].workflow_mode = new_workflow_mode;
      locked.store.group_chats[idx].free_chat = new_free_chat;
      locked.store.group_chats[idx].moderator = new_moderator;
      locked.store.group_chats[idx]
        .member_roles
        .retain(|mr| valid_members.contains(&mr.member));
      locked.store.group_chats[idx]
        .thread_bindings
        .retain(|tb| valid_members.contains(&tb.member));
      if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
        locked.store.group_chats[idx].name = prev_name;
        locked.store.group_chats[idx].members = existing_members;
        locked.store.group_chats[idx].member_roles = prev_roles;
        locked.store.group_chats[idx].thread_bindings = prev_bindings;
        locked.store.group_chats[idx].workflow_mode = prev_workflow_mode;
        locked.store.group_chats[idx].free_chat = prev_free_chat;
        locked.store.group_chats[idx].moderator = prev_moderator;
        return Err(err);
      }

      #[cfg(desktop)]
      locked
        .group_context_synced
        .retain(|(gid, k), _| gid != &group_id || valid_members.contains(k));

      let is_active = locked.active_group_id.as_deref() == Some(group_id.as_str());
      (
        Self::snapshot_from_locked(&locked),
        if is_active {
          Some(clean_name.to_string())
        } else {
          None
        },
      )
    };

    if let Some(active_name) = active_name {
      Self::set_group_window_title(app, Some(&active_name));
    }
    Ok(snap)
  }

  pub async fn update_group_knowledge(
    &self,
    group_id: String,
    shared_context: String,
    shared_skills: Vec<GroupSharedSkill>,
    member_roles: Vec<GroupMemberRole>,
  ) -> Result<ManagerSnapshot, String> {
    let clean_context: String = shared_context.trim().chars().take(8000).collect();

    let mut clean_skills = Vec::new();
    let mut seen_ids = HashSet::new();
    for sk in shared_skills {
      let name: String = sk.name.trim().chars().take(40).collect();
      let content: String = sk.content.trim().chars().take(2000).collect();
      if name.is_empty() || content.is_empty() {
        continue;
      }
      if clean_skills.len() >= 30 {
        return Err("A single group chat supports at most 30 shared skills".to_string());
      }
      let id = if sk.id.trim().is_empty() || seen_ids.contains(sk.id.trim()) {
        Uuid::new_v4().hyphenated().to_string()
      } else {
        sk.id.trim().to_string()
      };
      seen_ids.insert(id.clone());
      clean_skills.push(GroupSharedSkill {
        id,
        name,
        description: sk.description.trim().chars().take(120).collect(),
        content,
        enabled: sk.enabled,
      });
    }

    let mut locked = self.inner.lock().await;
    let idx = locked
      .store
      .group_chats
      .iter()
      .position(|g| g.id == group_id)
      .ok_or_else(|| "Group chat not found".to_string())?;
    let members = locked.store.group_chats[idx].members.clone();

    let mut clean_roles: Vec<GroupMemberRole> = Vec::new();
    for mr in member_roles {
      let Some(uuid) = normalize_uuid(&mr.member.uuid) else {
        continue;
      };
      let key = AccountKey {
        provider_id: mr.member.provider_id,
        uuid,
      };
      let role_str: String = mr.role.trim().chars().take(120).collect();
      let cue_agent_uid = mr
        .cue_agent_uid
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
      if (role_str.is_empty() && cue_agent_uid.is_none())
        || !members.contains(&key)
        || clean_roles.iter().any(|existing| existing.member == key)
      {
        continue;
      }
      clean_roles.push(GroupMemberRole {
        member: key,
        role: role_str,
        cue_agent_uid,
      });
    }

    let prev_ctx = locked.store.group_chats[idx].shared_context.clone();
    let prev_skills = locked.store.group_chats[idx].shared_skills.clone();
    let prev_roles = locked.store.group_chats[idx].member_roles.clone();
    let mut changed_cue_role_members: HashSet<(ProviderId, String)> = HashSet::new();
    for mr in &clean_roles {
      let prev_uid = prev_roles
        .iter()
        .find(|p| p.member == mr.member)
        .and_then(|p| p.cue_agent_uid.as_deref());
      if mr.cue_agent_uid.as_deref() != prev_uid {
        changed_cue_role_members.insert((mr.member.provider_id.clone(), mr.member.uuid.clone()));
      }
    }
    locked.store.group_chats[idx].shared_context = clean_context;
    locked.store.group_chats[idx].shared_skills = clean_skills;
    locked.store.group_chats[idx].member_roles = clean_roles;
    if !changed_cue_role_members.is_empty() {
      locked.store.group_chats[idx].thread_bindings.retain(|tb| {
        !changed_cue_role_members.contains(&(tb.member.provider_id.clone(), tb.member.uuid.clone()))
      });
    }
    if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
      locked.store.group_chats[idx].shared_context = prev_ctx;
      locked.store.group_chats[idx].shared_skills = prev_skills;
      locked.store.group_chats[idx].member_roles = prev_roles;
      return Err(err);
    }

    #[cfg(desktop)]
    locked
      .group_context_synced
      .retain(|(gid, _), _| gid != &group_id);

    Ok(Self::snapshot_from_locked(&locked))
  }

  pub async fn append_group_shared_context(
    &self,
    group_id: String,
    snippet: String,
  ) -> Result<ManagerSnapshot, String> {
    let clean_snippet = snippet.trim();
    if clean_snippet.is_empty() {
      return Err("Content to save cannot be empty".to_string());
    }

    let mut locked = self.inner.lock().await;
    let idx = locked
      .store
      .group_chats
      .iter()
      .position(|g| g.id == group_id)
      .ok_or_else(|| "Group chat not found".to_string())?;

    let prev = locked.store.group_chats[idx].shared_context.clone();
    let combined = if prev.trim().is_empty() {
      clean_snippet.to_string()
    } else {
      format!("{}\n\n{}", prev.trim(), clean_snippet)
    };
    let final_ctx: String = if combined.chars().count() > 8000 {
      let skip = combined.chars().count() - 8000;
      combined.chars().skip(skip).collect()
    } else {
      combined
    };

    locked.store.group_chats[idx].shared_context = final_ctx;
    if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
      locked.store.group_chats[idx].shared_context = prev;
      return Err(err);
    }

    #[cfg(desktop)]
    locked
      .group_context_synced
      .retain(|(gid, _), _| gid != &group_id);

    Ok(Self::snapshot_from_locked(&locked))
  }

  pub async fn delete_group_chat(
    &self,
    app: &AppHandle,
    group_id: String,
  ) -> Result<ManagerSnapshot, String> {
    let (snap, next_title, is_group_view) = {
      let mut locked = self.inner.lock().await;
      let idx = locked
        .store
        .group_chats
        .iter()
        .position(|g| g.id == group_id)
        .ok_or_else(|| "Group chat not found".to_string())?;
      let removed = locked.store.group_chats.remove(idx);
      if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
        locked.store.group_chats.insert(idx, removed);
        return Err(err);
      }
      self.mark_store_dirty();
      #[cfg(desktop)]
      locked
        .group_context_synced
        .retain(|(gid, _), _| gid != &group_id);
      let was_active = locked.active_group_id.as_deref() == Some(group_id.as_str());
      if was_active {
        locked.active_group_id = locked.store.group_chats.first().map(|g| g.id.clone());
      }
      let next_name = locked
        .active_group_id
        .as_ref()
        .and_then(|gid| locked.store.group_chats.iter().find(|g| &g.id == gid))
        .map(|g| g.name.clone());
      (Self::snapshot_from_locked(&locked), next_name, was_active)
    };

    if is_group_view {
      Self::set_group_window_title(app, next_title.as_deref());
    }
    Ok(snap)
  }

  #[allow(clippy::too_many_arguments)]
  pub async fn upsert_external_agent(
    &self,
    id: Option<String>,
    kind: ExternalAgentKind,
    name: String,
    base_url: String,
    api_key: String,
    model: String,
    command: String,
    args: Vec<String>,
    workdir: Option<String>,
  ) -> Result<ManagerSnapshot, String> {
    let mut locked = self.inner.lock().await;
    let existing_pos = id
      .as_deref()
      .and_then(normalize_uuid)
      .and_then(|norm_id| locked.store.external_agents.iter().position(|e| e.id == norm_id));
    let created_at = existing_pos.map(|pos| locked.store.external_agents[pos].created_at_ms);

    let record = group_transport::normalize_external_agent_input(
      id.as_deref(),
      kind,
      &name,
      &base_url,
      &api_key,
      &model,
      &command,
      args,
      workdir.as_deref(),
      created_at,
    )?;

    let prev_agents = locked.store.external_agents.clone();
    let prev_groups = locked.store.group_chats.clone();
    if let Some(pos) = existing_pos {
      let old_key = locked.store.external_agents[pos].account_key();
      let new_key = record.account_key();
      locked.store.external_agents[pos] = record;
      if old_key != new_key {
        for group in &mut locked.store.group_chats {
          for m in &mut group.members {
            if *m == old_key {
              *m = new_key.clone();
            }
          }
          for mr in &mut group.member_roles {
            if mr.member == old_key {
              mr.member = new_key.clone();
            }
          }
          for tb in &mut group.thread_bindings {
            if tb.member == old_key {
              tb.member = new_key.clone();
            }
          }
        }
      }
    } else {
      locked.store.external_agents.push(record);
    }

    if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
      locked.store.external_agents = prev_agents;
      locked.store.group_chats = prev_groups;
      return Err(err);
    }

    Ok(Self::snapshot_from_locked(&locked))
  }

  pub async fn delete_external_agent(&self, id: String) -> Result<ManagerSnapshot, String> {
    let norm_id = normalize_uuid(&id).ok_or_else(|| "External member ID format is invalid".to_string())?;
    let mut locked = self.inner.lock().await;
    let pos = locked
      .store
      .external_agents
      .iter()
      .position(|e| e.id == norm_id)
      .ok_or_else(|| "External member not found".to_string())?;
    let removed_key = locked.store.external_agents[pos].account_key();
    let prev_agents = locked.store.external_agents.clone();
    let prev_groups = locked.store.group_chats.clone();

    locked.store.external_agents.remove(pos);
    locked.store.cue_direct_chats.retain(|c| {
      !(c.provider_id.as_ref() == Some(&removed_key.provider_id)
        && c.account_uuid == removed_key.uuid)
    });
    if locked
      .active_slot
      .as_ref()
      .is_some_and(|s| s.account_key == removed_key)
    {
      locked.active_slot = None;
    }
    for group in &mut locked.store.group_chats {
      group.members.retain(|m| m != &removed_key);
      group.member_roles.retain(|mr| mr.member != removed_key);
      group.thread_bindings.retain(|tb| tb.member != removed_key);
    }

    if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
      locked.store.external_agents = prev_agents;
      locked.store.group_chats = prev_groups;
      return Err(err);
    }

    #[cfg(desktop)]
    locked
      .group_context_synced
      .retain(|(_, k), _| k != &removed_key);

    Ok(Self::snapshot_from_locked(&locked))
  }

  pub async fn update_group_workflow(
    &self,
    group_id: String,
    workflow_mode: GroupWorkflowMode,
    max_relay_hops: u8,
  ) -> Result<ManagerSnapshot, String> {
    let clamped_hops = max_relay_hops.clamp(1, 3);
    let mut locked = self.inner.lock().await;
    let idx = locked
      .store
      .group_chats
      .iter()
      .position(|g| g.id == group_id)
      .ok_or_else(|| "Group chat not found".to_string())?;
    let prev_mode = locked.store.group_chats[idx].workflow_mode;
    let prev_hops = locked.store.group_chats[idx].max_relay_hops;
    locked.store.group_chats[idx].workflow_mode = workflow_mode;
    locked.store.group_chats[idx].max_relay_hops = clamped_hops;

    if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
      locked.store.group_chats[idx].workflow_mode = prev_mode;
      locked.store.group_chats[idx].max_relay_hops = prev_hops;
      return Err(err);
    }

    Ok(Self::snapshot_from_locked(&locked))
  }

  pub async fn update_group_a2a_options(
    &self,
    group_id: String,
    free_chat: bool,
    moderator: Option<AccountKey>,
  ) -> Result<ManagerSnapshot, String> {
    let mut locked = self.inner.lock().await;
    let idx = locked
      .store
      .group_chats
      .iter()
      .position(|g| g.id == group_id)
      .ok_or_else(|| "Group chat not found".to_string())?;
    if let Some(ref mod_key) = moderator {
      if !locked.store.group_chats[idx].members.contains(mod_key) {
        return Err("The moderator must be a member of this group".to_string());
      }
    }
    let prev_free = locked.store.group_chats[idx].free_chat;
    let prev_mod = locked.store.group_chats[idx].moderator.clone();
    locked.store.group_chats[idx].free_chat = free_chat;
    locked.store.group_chats[idx].moderator = moderator;
    if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
      locked.store.group_chats[idx].free_chat = prev_free;
      locked.store.group_chats[idx].moderator = prev_mod;
      return Err(err);
    }
    // Changing A2A options clears any pending stop so a fresh chain can run.
    locked.stopped_group_chains.remove(&group_id);

    Ok(Self::snapshot_from_locked(&locked))
  }

  pub async fn stop_group_chain(&self, group_id: String) -> Result<ManagerSnapshot, String> {
    let mut locked = self.inner.lock().await;
    if !locked
      .store
      .group_chats
      .iter()
      .any(|g| g.id == group_id)
    {
      return Err("Group chat not found".to_string());
    }
    locked.stopped_group_chains.insert(group_id);
    Ok(Self::snapshot_from_locked(&locked))
  }

  pub async fn summarize_group_discussion(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: String,
  ) -> Result<ManagerSnapshot, String> {
    let (snap, summarizer, summary_msg_id, last_user_msg_id, summary_prompt) = {
      let mut locked = self.inner.lock().await;
      let g_idx = locked
        .store
        .group_chats
        .iter()
        .position(|g| g.id == group_id)
        .ok_or_else(|| "Group chat not found".to_string())?;
      let group = &locked.store.group_chats[g_idx];
      if group.messages.is_empty() {
        return Err("This group has no messages to summarize yet".to_string());
      }
      let eligible = Self::collect_group_eligible_members_locked(&locked, g_idx);
      if eligible.is_empty() {
        return Err("No available members can write the summary (please check member login or configuration status)".to_string());
      }
      let summarizer = group
        .moderator
        .clone()
        .filter(|m| eligible.iter().any(|(k, _)| k == m))
        .or_else(|| eligible.first().map(|(k, _)| k.clone()))
        .ok_or_else(|| "No available members can write the summary".to_string())?;

      // Transcript: last ~20 finished messages, full text, capped at ~6000
      // chars (oldest lines dropped first).
      let mut lines: Vec<String> = group
        .messages
        .iter()
        .filter(|m| m.status == GroupReplyStatus::Done && !m.content.trim().is_empty())
        .rev()
        .take(20)
        .map(|m| {
          if m.role == "user" {
            format!("User: {}", m.content.trim())
          } else {
            format!("{}: {}", m.sender_name, m.content.trim())
          }
        })
        .collect();
      lines.reverse();
      while lines.iter().map(|l| l.chars().count()).sum::<usize>() > 6000 && lines.len() > 1 {
        lines.remove(0);
      }
      let transcript = lines.join("\n");
      let summary_prompt = format!(
        "Please summarize this group discussion: list the agreed conclusions and decisions made so far. Reply in the same language used in the discussion (English or Indonesian). Keep it concise and structured.\n\nDiscussion so far:\n{transcript}"
      );

      let last_user_msg_id = group
        .messages
        .iter()
        .rev()
        .find(|m| m.role == "user")
        .map(|m| m.id.clone())
        .unwrap_or_default();
      let summarizer_alias = Self::resolve_member_alias_locked(&locked, &summarizer)
        .unwrap_or_else(|| summarizer.uuid.chars().take(6).collect());
      let summary_msg_id = Uuid::new_v4().hyphenated().to_string();
      locked.store.group_chats[g_idx].messages.push(GroupChatMessage {
        id: summary_msg_id.clone(),
        role: "assistant".to_string(),
        sender: Some(summarizer.clone()),
        sender_name: summarizer_alias,
        content: String::new(),
        created_at_ms: now_ms(),
        status: GroupReplyStatus::Queued,
        targets: Vec::new(),
        error: None,
        stage_label: Some("Summary".to_string()),
        hop_depth: 0,
        auto_routed_channel: None,
        media: Vec::new(),
        pending_approval: None,
        remote_id: None,
      });
      save_store_atomic(&locked.store_path, &locked.store)?;
      (
        Self::snapshot_from_locked(&locked),
        summarizer,
        summary_msg_id,
        last_user_msg_id,
        summary_prompt,
      )
    };

    // The summary arrives via snapshot updates; return immediately.
    let mgr = Arc::clone(self);
    let app_handle = app.clone();
    let gid = group_id.clone();
    tauri::async_runtime::spawn(async move {
      let _ = mgr
        .run_group_member_turn_with_failover(
          &app_handle,
          &gid,
          &summarizer,
          &summary_msg_id,
          &last_user_msg_id,
          &summary_prompt,
          None,
          None,
          None,
          0,
          None,
        )
        .await;
    });

    Ok(snap)
  }

  pub async fn reset_group_thread_binding(
    &self,
    group_id: String,
    member: AccountKey,
  ) -> Result<ManagerSnapshot, String> {
    let norm_uuid = normalize_uuid(&member.uuid).ok_or_else(|| "Member identifier format is invalid".to_string())?;
    let target_key = AccountKey {
      provider_id: member.provider_id,
      uuid: norm_uuid,
    };
    let mut locked = self.inner.lock().await;
    let idx = locked
      .store
      .group_chats
      .iter()
      .position(|g| g.id == group_id)
      .ok_or_else(|| "Group chat not found".to_string())?;
    let prev_bindings = locked.store.group_chats[idx].thread_bindings.clone();
    locked.store.group_chats[idx]
      .thread_bindings
      .retain(|tb| tb.member != target_key);
    if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
      locked.store.group_chats[idx].thread_bindings = prev_bindings;
      return Err(err);
    }
    #[cfg(desktop)]
    locked
      .group_context_synced
      .remove(&(group_id, target_key));
    Ok(Self::snapshot_from_locked(&locked))
  }

  pub async fn get_site_adapters(&self) -> SiteAdaptersSnapshot {
    let app_data_dir = {
      let locked = self.inner.lock().await;
      locked.app_data_dir.clone()
    };
    site_adapters::get_adapters_snapshot(&app_data_dir)
  }

  pub async fn save_site_adapter_overrides(
    &self,
    raw_json: String,
  ) -> Result<SiteAdaptersSnapshot, String> {
    let app_data_dir = {
      let locked = self.inner.lock().await;
      locked.app_data_dir.clone()
    };
    site_adapters::validate_and_save_overrides(&app_data_dir, &raw_json)
  }

  pub async fn reset_site_adapter_overrides(&self) -> Result<SiteAdaptersSnapshot, String> {
    let app_data_dir = {
      let locked = self.inner.lock().await;
      locked.app_data_dir.clone()
    };
    site_adapters::reset_overrides(&app_data_dir)
  }

  pub async fn clear_group_messages(
    &self,
    group_id: String,
  ) -> Result<ManagerSnapshot, String> {
    let mut locked = self.inner.lock().await;
    let idx = locked
      .store
      .group_chats
      .iter()
      .position(|g| g.id == group_id)
      .ok_or_else(|| "Group chat not found".to_string())?;
    let prev = std::mem::take(&mut locked.store.group_chats[idx].messages);
    if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
      locked.store.group_chats[idx].messages = prev;
      return Err(err);
    }
    #[cfg(desktop)]
    locked
      .group_context_synced
      .retain(|(gid, _), _| gid != &group_id);
    Ok(Self::snapshot_from_locked(&locked))
  }

  pub async fn start_group_new_topic(
    &self,
    group_id: String,
    keep_shared_context: bool,
  ) -> Result<ManagerSnapshot, String> {
    let mut locked = self.inner.lock().await;
    let idx = locked
      .store
      .group_chats
      .iter()
      .position(|g| g.id == group_id)
      .ok_or_else(|| "Group chat not found".to_string())?;
    if locked.store.group_chats[idx].messages.iter().any(|m| {
      matches!(
        m.status,
        GroupReplyStatus::Queued | GroupReplyStatus::Sending | GroupReplyStatus::Streaming
      )
    }) {
      return Err("A member is still replying. Please wait for it to finish before starting a new topic".to_string());
    }
    let prev_msgs = std::mem::take(&mut locked.store.group_chats[idx].messages);
    let prev_bindings = std::mem::take(&mut locked.store.group_chats[idx].thread_bindings);
    let prev_ctx = locked.store.group_chats[idx].shared_context.clone();
    if !keep_shared_context {
      locked.store.group_chats[idx].shared_context.clear();
    }
    if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
      let g = &mut locked.store.group_chats[idx];
      g.messages = prev_msgs;
      g.thread_bindings = prev_bindings;
      g.shared_context = prev_ctx;
      return Err(err);
    }
    #[cfg(desktop)]
    locked
      .group_context_synced
      .retain(|(gid, _), _| gid != &group_id);
    locked
      .group_channel_last_account
      .retain(|(gid, _), _| gid != &group_id);
    Ok(Self::snapshot_from_locked(&locked))
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  fn collect_group_eligible_members_locked(
    locked: &InnerState,
    g_idx: usize,
  ) -> Vec<(AccountKey, String)> {
    let mut eligible_members = Vec::new();
    for member in &locked.store.group_chats[g_idx].members {
      if member.provider_id.is_external() {
        if let Some(ext) = locked
          .store
          .external_agents
          .iter()
          .find(|e| &e.account_key() == member)
        {
          eligible_members.push((member.clone(), ext.name.clone()));
        }
      } else if let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == member.provider_id && a.uuid == member.uuid)
      {
        if acc.auth_state != AuthState::LoggedOut
          && resolve_provider(&acc.provider_id).is_some_and(|s| s.info.enabled)
          && !locked.account_page_errors.contains_key(member)
        {
          eligible_members.push((member.clone(), acc.alias.clone()));
        }
      }
    }
    eligible_members
  }

  /// Diagnostic companion to `collect_group_eligible_members_locked` (P0,
  /// v2.5): for every group member the shared eligibility helper excludes,
  /// report WHY. The eligibility decision itself lives in the shared
  /// helper; this only explains it for the relay log, using the same check
  /// order (logged_out, then provider_disabled, then account_page_error).
  /// Returns (alias-or-uuid, reason) pairs.
  fn group_member_eligibility_rejections_locked(
    locked: &InnerState,
    g_idx: usize,
  ) -> Vec<(String, String)> {
    let mut rejected = Vec::new();
    for member in &locked.store.group_chats[g_idx].members {
      if member.provider_id.is_external() {
        if !locked
          .store
          .external_agents
          .iter()
          .any(|e| &e.account_key() == member)
        {
          rejected.push((member.uuid.clone(), "missing_external_agent".to_string()));
        }
        continue;
      }
      let Some(acc) = locked.store.accounts.iter().find(|a| {
        a.provider_id == member.provider_id && a.uuid == member.uuid
      }) else {
        rejected.push((member.uuid.clone(), "missing_account".to_string()));
        continue;
      };
      if acc.auth_state == AuthState::LoggedOut {
        rejected.push((acc.alias.clone(), "logged_out".to_string()));
      } else if !resolve_provider(&acc.provider_id).is_some_and(|s| s.info.enabled) {
        rejected.push((acc.alias.clone(), "provider_disabled".to_string()));
      } else if locked.account_page_errors.contains_key(member) {
        rejected.push((acc.alias.clone(), "account_page_error".to_string()));
      }
    }
    rejected
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  fn channel_display_label_locked(_locked: &InnerState, channel_pid: &ProviderId) -> String {
    if channel_pid.is_api() {
      return "OpenAI API".to_string();
    }
    if channel_pid.is_cli() {
      return "Local CLI".to_string();
    }
    resolve_provider(channel_pid)
      .map(|s| s.info.short_name)
      .unwrap_or_else(|| channel_pid.as_str().to_string())
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  fn select_auto_channel_account_locked(
    locked: &InnerState,
    group_id: &str,
    channel_pid: &ProviderId,
    eligible_members: &[(AccountKey, String)],
    excluded: &[AccountKey],
    now: u64,
  ) -> Result<(AccountKey, String), String> {
    let channel_label = Self::channel_display_label_locked(locked, channel_pid);
    let channel_members: Vec<(AccountKey, String)> = eligible_members
      .iter()
      .filter(|(k, _)| &k.provider_id == channel_pid && !excluded.contains(k))
      .cloned()
      .collect();

    if channel_members.is_empty() {
      return Err(format!(
        "No available members under channel '{channel_label}' (all logged out or expired)"
      ));
    }

    let group_messages = locked
      .store
      .group_chats
      .iter()
      .find(|g| g.id == group_id)
      .map(|g| g.messages.as_slice())
      .unwrap_or(&[]);

    #[derive(Clone)]
    struct Candidate {
      key: AccountKey,
      alias: String,
      quota: AccountQuotaEval,
      is_busy: bool,
      in_cooldown: bool,
      last_assigned: u64,
    }

    let mut usable: Vec<Candidate> = Vec::new();
    for (key, alias) in channel_members {
      let latest_msg = group_messages
        .iter()
        .rev()
        .find(|m| m.role == "assistant" && m.sender.as_ref() == Some(&key));
      if latest_msg.is_some_and(|m| m.status == GroupReplyStatus::NeedsAuth) {
        continue;
      }

      let quota = if key.provider_id.is_external() {
        AccountQuotaEval {
          depleted: false,
          sticky_ok: true,
          tier: 3,
          effective_used_pct: 50,
        }
      } else if let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
      {
        evaluate_account_quota(acc)
      } else {
        continue;
      };

      if quota.depleted {
        continue;
      }

      #[cfg(desktop)]
      let in_flight = locked
        .in_flight_group_members
        .get(&key)
        .copied()
        .unwrap_or(0)
        > 0;
      #[cfg(not(desktop))]
      let in_flight = false;

      let msg_busy = group_messages.iter().any(|m| {
        m.sender.as_ref() == Some(&key)
          && matches!(
            m.status,
            GroupReplyStatus::Queued | GroupReplyStatus::Sending | GroupReplyStatus::Streaming
          )
      });
      let is_busy = in_flight || msg_busy;
      let in_cooldown = locked
        .account_cooldown_until_ms
        .get(&key)
        .is_some_and(|&until| until > now);
      let last_assigned = locked
        .account_last_assigned_ms
        .get(&key)
        .copied()
        .unwrap_or(0);

      usable.push(Candidate {
        key,
        alias,
        quota,
        is_busy,
        in_cooldown,
        last_assigned,
      });
    }

    if usable.is_empty() {
      return Err(format!(
        "All accounts under channel '{channel_label}' are out of quota or need authorization. Please switch channels or handle authorization"
      ));
    }

    if let Some(last_key) = locked
      .group_channel_last_account
      .get(&(group_id.to_string(), channel_pid.clone()))
    {
      if let Some(sticky) = usable.iter().find(|c| &c.key == last_key) {
        if !sticky.is_busy && !sticky.in_cooldown && sticky.quota.sticky_ok {
          return Ok((sticky.key.clone(), sticky.alias.clone()));
        }
      }
    }

    usable.sort_by_key(|c| {
      (
        c.in_cooldown,
        c.is_busy,
        c.quota.tier,
        c.quota.effective_used_pct,
        c.last_assigned,
      )
    });
    let best = &usable[0];
    Ok((best.key.clone(), best.alias.clone()))
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  fn resolve_group_dispatch_targets_locked(
    locked: &mut InnerState,
    group_id: &str,
    trimmed_content: &str,
    eligible_members: &[(AccountKey, String)],
    target_members: Option<Vec<AccountKey>>,
    auto_channels: Option<Vec<String>>,
    now: u64,
  ) -> Result<Vec<(AccountKey, String, Option<ProviderId>)>, String> {
    let (mention_all, mentioned_keys) = Self::parse_at_mentions(trimmed_content, eligible_members);
    if mention_all {
      return Ok(
        eligible_members
          .iter()
          .map(|(k, a)| (k.clone(), a.clone(), None))
          .collect(),
      );
    }

    let requested_keys: Vec<AccountKey> = target_members
      .unwrap_or_default()
      .into_iter()
      .filter_map(|k| {
        normalize_uuid(&k.uuid).map(|uuid| AccountKey {
          provider_id: k.provider_id,
          uuid,
        })
      })
      .collect();

    let has_inline_mentions = !mentioned_keys.is_empty();
    let explicit_targets: Vec<(AccountKey, String)> = if has_inline_mentions {
      mentioned_keys
        .into_iter()
        .filter_map(|mk| {
          eligible_members
            .iter()
            .find(|(ek, _)| ek == &mk)
            .cloned()
        })
        .collect()
    } else if !requested_keys.is_empty() {
      let mut seen = Vec::new();
      requested_keys
        .iter()
        .filter_map(|rk| {
          if seen.contains(&rk) {
            return None;
          }
          let found = eligible_members.iter().find(|(ek, _)| ek == rk).cloned()?;
          seen.push(rk);
          Some(found)
        })
        .collect()
    } else {
      Vec::new()
    };

    if has_inline_mentions && explicit_targets.is_empty() {
      return Err("The specified @member is not logged in or is unavailable. Please choose again".to_string());
    }

    let mut parsed_channels: Vec<ProviderId> = Vec::new();
    for raw_ch in auto_channels.unwrap_or_default() {
      if let Some(pid) = ProviderId::parse(&raw_ch) {
        if !parsed_channels.contains(&pid) {
          parsed_channels.push(pid);
        }
      }
    }

    let explicit_providers: std::collections::HashSet<ProviderId> = explicit_targets
      .iter()
      .map(|(k, _)| k.provider_id.clone())
      .collect();

    let mut auto_targets: Vec<(AccountKey, String, Option<ProviderId>)> = Vec::new();
    let mut excluded: Vec<AccountKey> = explicit_targets.iter().map(|(k, _)| k.clone()).collect();
    for channel_pid in parsed_channels {
      if explicit_providers.contains(&channel_pid) {
        continue;
      }
      let (picked_key, picked_alias) = Self::select_auto_channel_account_locked(
        locked,
        group_id,
        &channel_pid,
        eligible_members,
        &excluded,
        now,
      )?;
      locked
        .account_last_assigned_ms
        .insert(picked_key.clone(), now);
      excluded.push(picked_key.clone());
      auto_targets.push((picked_key, picked_alias, Some(channel_pid)));
    }

    if explicit_targets.is_empty() && auto_targets.is_empty() {
      if !requested_keys.is_empty() {
        return Err("The specified @member is not logged in or is unavailable. Please choose again".to_string());
      }
      return Ok(
        eligible_members
          .iter()
          .map(|(k, a)| (k.clone(), a.clone(), None))
          .collect(),
      );
    }

    let mut combined: Vec<(AccountKey, String, Option<ProviderId>)> = explicit_targets
      .into_iter()
      .map(|(k, a)| (k, a, None))
      .collect();
    combined.extend(auto_targets);
    Ok(combined)
  }

  pub async fn send_group_message(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: String,
    content: String,
    target_members: Option<Vec<AccountKey>>,
    auto_channels: Option<Vec<String>>,
  ) -> Result<ManagerSnapshot, String> {
      let trimmed = content.trim().to_string();
      if trimmed.is_empty() {
        return Err("Message content cannot be empty".to_string());
      }
      if trimmed.chars().count() > 4000 {
        return Err("A single group message cannot exceed 4000 characters".to_string());
      }

      let (snap, user_msg_id, workflow_mode, dispatch_jobs) = {
        let mut locked = self.inner.lock().await;
        if !locked.conflicts.is_empty() {
          return Err("There is a UUID ownership conflict. Please resolve the conflict before sending a message".to_string());
        }
        let g_idx = locked
          .store
          .group_chats
          .iter()
          .position(|g| g.id == group_id)
          .ok_or_else(|| "Group chat not found".to_string())?;
        // A fresh user message starts a new chain: clear any pending stop.
        locked.stopped_group_chains.remove(&group_id);

        let eligible_members = Self::collect_group_eligible_members_locked(&locked, g_idx);
        if eligible_members.is_empty() {
          return Err("No available members can receive the message (please check member login or configuration status)".to_string());
        }

        let ts = now_ms();
        let target_accounts = Self::resolve_group_dispatch_targets_locked(
          &mut locked,
          &group_id,
          &trimmed,
          &eligible_members,
          target_members,
          auto_channels,
          ts,
        )?;

        let workflow_mode = locked.store.group_chats[g_idx].workflow_mode;
        let user_id = Uuid::new_v4().hyphenated().to_string();
        let target_keys: Vec<AccountKey> =
          target_accounts.iter().map(|(k, _, _)| k.clone()).collect();
        locked.store.group_chats[g_idx].messages.push(GroupChatMessage {
          id: user_id.clone(),
          role: "user".to_string(),
          sender: None,
          sender_name: "Saya".to_string(),
          content: trimmed.clone(),
          created_at_ms: ts,
          status: GroupReplyStatus::Done,
          targets: target_keys,
          error: None,
          stage_label: None,
          hop_depth: 0,
          auto_routed_channel: None,
          media: Vec::new(),
          pending_approval: None,
          remote_id: None,
        });

        let total_targets = target_accounts.len();
        let mut jobs = Vec::with_capacity(total_targets);
        for (offset, (member_key, alias, auto_ch)) in target_accounts.into_iter().enumerate() {
          let stage_label = if workflow_mode == GroupWorkflowMode::Review && total_targets >= 2 {
            if offset == 0 {
              Some("Initial Draft".to_string())
            } else if offset + 1 == total_targets && total_targets >= 3 {
              Some("Final Summary".to_string())
            } else {
              Some("Cross Review".to_string())
            }
          } else {
            None
          };
          // Single-chain A2A dispatch: only the first target gets a Queued
          // placeholder up front. Later members get their placeholder from
          // the relay chain as their turn comes up, so no member can answer
          // twice per round. Review and Parallel still need all placeholders.
          if workflow_mode == GroupWorkflowMode::A2aRelay && offset > 0 {
            continue;
          }
          let reply_msg_id = Uuid::new_v4().hyphenated().to_string();
          locked.store.group_chats[g_idx].messages.push(GroupChatMessage {
            id: reply_msg_id.clone(),
            role: "assistant".to_string(),
            sender: Some(member_key.clone()),
            sender_name: alias,
            content: String::new(),
            created_at_ms: ts + (offset as u64) + 1,
            status: GroupReplyStatus::Queued,
            targets: Vec::new(),
            error: None,
            stage_label: stage_label.clone(),
            hop_depth: 0,
            auto_routed_channel: auto_ch.as_ref().map(|p| p.as_str().to_string()),
            media: Vec::new(),
            pending_approval: None,
            remote_id: None,
          });
          jobs.push((offset, member_key, reply_msg_id, stage_label, auto_ch));
        }

        let msgs = &mut locked.store.group_chats[g_idx].messages;
        if msgs.len() > 120 {
          let excess = msgs.len() - 120;
          msgs.drain(..excess);
        }

        save_store_atomic(&locked.store_path, &locked.store)?;
        (
          Self::snapshot_from_locked(&locked),
          user_id,
          workflow_mode,
          jobs,
        )
      };

      self.emit_snapshot(app, &snap);

      match workflow_mode {
        GroupWorkflowMode::Review if dispatch_jobs.len() >= 2 => {
          let mgr = Arc::clone(self);
          let app_handle = app.clone();
          let gid = group_id.clone();
          let uid = user_msg_id.clone();
          let raw_content = trimmed.clone();
          tauri::async_runtime::spawn(async move {
            mgr
              .run_group_review_pipeline(app_handle, gid, uid, raw_content, dispatch_jobs)
              .await;
          });
        }
        GroupWorkflowMode::A2aRelay => {
          // Single-chain dispatch: spawn ONE chain starting with the first
          // dispatch member. Later members join only as relay targets
          // selected by run_group_a2a_chain (one per hop), so the
          // conversation is a strictly linear chain and no member answers
          // twice per round. (Previously one chain was spawned per dispatch
          // member, so members answered in parallel and then relayed again.)
          // Relay-by-default: do NOT pre-mark dispatch members as visited.
          // The chain starts with an empty visited list; run_group_a2a_chain
          // adds the speaker after its turn completes, so every other member
          // stays eligible as a relay target. (Previously all dispatch members
          // were marked visited up front, so select_a2a_relay_targets always
          // found zero targets and the chain died after round 1.)
          if let Some((order_idx, member_key, msg_id, _, _)) =
            dispatch_jobs.into_iter().next()
          {
            let mgr = Arc::clone(self);
            let app_handle = app.clone();
            let gid = group_id.clone();
            let uid = user_msg_id.clone();
            let raw_content = trimmed.clone();
            let visited: Vec<AccountKey> = Vec::new();
            debug_assert_eq!(order_idx, 0);
            tauri::async_runtime::spawn(async move {
              mgr
                .run_group_a2a_chain(
                  app_handle,
                  gid,
                  member_key,
                  msg_id,
                  uid,
                  raw_content,
                  0,
                  visited,
                )
                .await;
            });
          }
        }
        _ => {
          for (order_idx, member_key, msg_id, stage_label, auto_ch) in dispatch_jobs {
            let mgr = Arc::clone(self);
            let app_handle = app.clone();
            let gid = group_id.clone();
            let uid = user_msg_id.clone();
            let raw_content = trimmed.clone();
            tauri::async_runtime::spawn(async move {
              if order_idx > 0 {
                tokio::time::sleep(std::time::Duration::from_millis((order_idx as u64) * 40))
                  .await;
              }
              let _ = mgr
                .run_group_member_turn_with_failover(
                  &app_handle,
                  &gid,
                  &member_key,
                  &msg_id,
                  &uid,
                  &raw_content,
                  stage_label.as_deref(),
                  None,
                  None,
                  0,
                  auto_ch.as_ref(),
                )
                .await;
            });
          }
        }
      }

      Ok(snap)
  }

  #[allow(clippy::too_many_arguments)]
  async fn run_group_member_turn_with_failover(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: &str,
    member_key: &AccountKey,
    msg_id: &str,
    user_msg_id: &str,
    raw_user_content: &str,
    stage_instruction: Option<&str>,
    fallback_stage_instruction: Option<&str>,
    attachment: Option<&GroupAttachment>,
    hop_depth: u8,
    auto_channel: Option<&ProviderId>,
  ) -> Option<(AccountKey, String)> {
    if let Some(reply) = self
      .run_group_member_turn(
        app,
        group_id,
        member_key,
        msg_id,
        user_msg_id,
        raw_user_content,
        stage_instruction,
        fallback_stage_instruction,
        attachment,
        hop_depth,
      )
      .await
    {
      let mut locked = self.inner.lock().await;
      locked.group_channel_last_account.insert(
        (group_id.to_string(), member_key.provider_id.clone()),
        member_key.clone(),
      );
      locked.account_cooldown_until_ms.remove(member_key);
      return Some((member_key.clone(), reply));
    }

    let now = now_ms();
    let failover_snap = {
      let mut locked = self.inner.lock().await;
      locked
        .account_cooldown_until_ms
        .insert(member_key.clone(), now + AUTO_ROUTE_COOLDOWN_MS);
      if let Some(channel_pid) = auto_channel {
        let Some(g_idx) = locked
          .store
          .group_chats
          .iter()
          .position(|g| g.id == group_id)
        else {
          return None;
        };
        let can_failover = locked.store.group_chats[g_idx]
          .messages
          .iter()
          .find(|m| m.id == msg_id)
          .is_some_and(|m| m.content.trim().is_empty());
        if !can_failover {
          return None;
        }
        let eligible_members = Self::collect_group_eligible_members_locked(&locked, g_idx);
        let excluded = [member_key.clone()];
        let Ok((next_key, next_alias)) = Self::select_auto_channel_account_locked(
          &locked,
          group_id,
          channel_pid,
          &eligible_members,
          &excluded,
          now,
        ) else {
          return None;
        };

        locked
          .account_last_assigned_ms
          .insert(next_key.clone(), now);
        if let Some(m) = locked.store.group_chats[g_idx]
          .messages
          .iter_mut()
          .find(|m| m.id == msg_id)
        {
          m.sender = Some(next_key.clone());
          m.sender_name = next_alias;
          m.status = GroupReplyStatus::Queued;
          m.error = None;
          m.content.clear();
        }
        if let Some(um) = locked.store.group_chats[g_idx]
          .messages
          .iter_mut()
          .find(|m| m.id == user_msg_id && m.role == "user")
        {
          if let Some(slot) = um.targets.iter_mut().find(|t| *t == member_key) {
            *slot = next_key.clone();
          }
        }
        let _ = save_store_atomic(&locked.store_path, &locked.store);
        Some((next_key, Self::snapshot_from_locked(&locked)))
      } else {
        None
      }
    };

    if let Some((next_key, snap)) = failover_snap {
      self.emit_snapshot(app, &snap);
      if let Some(reply) = self
        .run_group_member_turn(
          app,
          group_id,
          &next_key,
          msg_id,
          user_msg_id,
          raw_user_content,
          stage_instruction,
          fallback_stage_instruction,
          attachment,
          hop_depth,
        )
        .await
      {
        let mut locked = self.inner.lock().await;
        locked.group_channel_last_account.insert(
          (group_id.to_string(), next_key.provider_id.clone()),
          next_key.clone(),
        );
        locked.account_cooldown_until_ms.remove(&next_key);
        return Some((next_key, reply));
      } else {
        let mut locked = self.inner.lock().await;
        locked
          .account_cooldown_until_ms
          .insert(next_key, now_ms() + AUTO_ROUTE_COOLDOWN_MS);
      }
    }

    None
  }

  pub async fn retry_group_message(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: String,
    msg_id: String,
  ) -> Result<ManagerSnapshot, String> {
      let (snap, member_key, user_msg_id, raw_content, stage_label, hop_depth, auto_ch) = {
        let mut locked = self.inner.lock().await;
        if !locked.conflicts.is_empty() {
          return Err("There is a UUID ownership conflict. Please resolve the conflict before retrying".to_string());
        }
        let g_idx = locked
          .store
          .group_chats
          .iter()
          .position(|g| g.id == group_id)
          .ok_or_else(|| "Group chat not found".to_string())?;
        let msg_idx = locked.store.group_chats[g_idx]
          .messages
          .iter()
          .position(|m| m.id == msg_id && m.role == "assistant")
          .ok_or_else(|| "Reply message available for retry not found".to_string())?;

        let target_msg = &locked.store.group_chats[g_idx].messages[msg_idx];
        if !matches!(
          target_msg.status,
          GroupReplyStatus::Error | GroupReplyStatus::NeedsAuth
        ) {
          return Err("Retry is only supported for failed or authorization-pending messages".to_string());
        }
        let member_key = target_msg
          .sender
          .clone()
          .ok_or_else(|| "The member for this message could not be found".to_string())?;
        let stage_label = target_msg.stage_label.clone();
        let hop_depth = target_msg.hop_depth;
        let auto_ch = target_msg
          .auto_routed_channel
          .as_deref()
          .and_then(ProviderId::parse);

        let member_available = if member_key.provider_id.is_external() {
          locked
            .store
            .external_agents
            .iter()
            .any(|e| e.account_key() == member_key)
        } else {
          locked
            .store
            .accounts
            .iter()
            .find(|a| a.provider_id == member_key.provider_id && a.uuid == member_key.uuid)
            .is_some_and(|acc| {
              acc.auth_state != AuthState::LoggedOut
                && resolve_provider(&acc.provider_id).is_some_and(|s| s.info.enabled)
            })
        };
        if !member_available {
          return Err("This member is not logged in or is not configured. Please check the member's status first".to_string());
        }

        let (user_msg_id, raw_content) = locked.store.group_chats[g_idx].messages[..msg_idx]
          .iter()
          .rev()
          .find(|m| m.role == "user" && !m.content.trim().is_empty())
          .map(|m| (m.id.clone(), m.content.clone()))
          .ok_or_else(|| "The original question message could not be found. Please send it again".to_string())?;

        let msg_mut = &mut locked.store.group_chats[g_idx].messages[msg_idx];
        let prev_status = msg_mut.status;
        let prev_content = std::mem::take(&mut msg_mut.content);
        let prev_error = msg_mut.error.take();
        msg_mut.status = GroupReplyStatus::Queued;
        if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
          let msg_revert = &mut locked.store.group_chats[g_idx].messages[msg_idx];
          msg_revert.status = prev_status;
          msg_revert.content = prev_content;
          msg_revert.error = prev_error;
          return Err(err);
        }

        (
          Self::snapshot_from_locked(&locked),
          member_key,
          user_msg_id,
          raw_content,
          stage_label,
          hop_depth,
          auto_ch,
        )
      };

      self.emit_snapshot(app, &snap);

      let mgr = Arc::clone(self);
      let app_handle = app.clone();
      let gid = group_id.clone();
      let mid = msg_id.clone();
      tauri::async_runtime::spawn(async move {
        let _ = mgr
          .run_group_member_turn_with_failover(
            &app_handle,
            &gid,
            &member_key,
            &mid,
            &user_msg_id,
            &raw_content,
            stage_label.as_deref(),
            None,
            None,
            hop_depth,
            auto_ch.as_ref(),
          )
          .await;
      });

      Ok(snap)
  }

  pub async fn sync_group_message_reply(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: String,
    msg_id: String,
  ) -> Result<ManagerSnapshot, String> {
    #[cfg(not(desktop))]
    {
      let _ = (app, group_id, msg_id);
      Err("Group chat is only supported on desktop for now".to_string())
    }

    #[cfg(desktop)]
    {
      let (member_key, raw_user_content, app_data_dir) = {
        let locked = self.inner.lock().await;
        if !locked.conflicts.is_empty() {
          return Err("There is a UUID ownership conflict. Please resolve the conflict before syncing".to_string());
        }
        let g_idx = locked
          .store
          .group_chats
          .iter()
          .position(|g| g.id == group_id)
          .ok_or_else(|| "Group chat not found".to_string())?;
        let msg_idx = locked.store.group_chats[g_idx]
          .messages
          .iter()
          .position(|m| m.id == msg_id && m.role == "assistant")
          .ok_or_else(|| "Reply message available for syncing not found".to_string())?;

        let target_msg = &locked.store.group_chats[g_idx].messages[msg_idx];
        if matches!(
          target_msg.status,
          GroupReplyStatus::Queued | GroupReplyStatus::Sending | GroupReplyStatus::Streaming
        ) {
          return Err("This message is still being generated. Please wait a moment".to_string());
        }
        let member_key = target_msg
          .sender
          .clone()
          .ok_or_else(|| "The member for this message could not be found".to_string())?;
        if member_key.provider_id.is_external() {
          return Err("API/CLI members do not support syncing from the page. Please use retry instead".to_string());
        }
        if member_key.provider_id.is_cue() {
          return Err("Cue uses the native protocol channel. Please click Retry directly".to_string());
        }
        let member_available = locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id == member_key.provider_id && a.uuid == member_key.uuid)
          .is_some_and(|acc| {
            acc.auth_state != AuthState::LoggedOut
              && resolve_provider(&acc.provider_id).is_some_and(|s| s.info.enabled)
          });
        if !member_available {
          return Err("This member is not logged in or is not configured. Please check the member's status first".to_string());
        }
        let raw_user_content = locked.store.group_chats[g_idx].messages[..msg_idx]
          .iter()
          .rev()
          .find(|m| m.role == "user" && !m.content.trim().is_empty())
          .map(|m| m.content.clone())
          .unwrap_or_default();

        (member_key, raw_user_content, locked.app_data_dir.clone())
      };

      let (wv, _) = self
        .ensure_group_member_webview_ready(app, &member_key)
        .await?;
      Self::wake_and_settle_group_webview(&wv).await;

      let host = wv
        .url()
        .ok()
        .and_then(|u| u.host_str().map(|s| s.to_ascii_lowercase()))
        .unwrap_or_default();
      let adapter = site_adapters::resolve_adapter_for_host(&app_data_dir, &host);
      let is_hark = host.contains("hark.com");

      let sync_js = build_group_sync_latest_js(&adapter, &raw_user_content);
      let res = Self::eval_json_callback(&wv, &sync_js)
        .await
        .ok_or_else(|| "Timed out reading this account's page. Please confirm on the native page and retry".to_string())?;
      let raw_text = res
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
      let mut final_text = Self::clean_extracted_reply_text(&raw_text);
      if is_hark && !final_text.trim().is_empty() {
        final_text = self
          .extract_hark_expanded_card_if_needed(&wv, &final_text)
          .await;
        final_text = Self::clean_extracted_reply_text(&final_text);
      }
      if final_text.trim().is_empty() {
        let err_hint = res
          .get("error")
          .and_then(|v| v.as_str())
          .filter(|s| !s.trim().is_empty())
          .unwrap_or("No valid reply was read from this account's native page yet. Please confirm on the page and then sync");
        return Err(err_hint.to_string());
      }

      let snap = {
        let mut locked = self.inner.lock().await;
        let g = locked
          .store
          .group_chats
          .iter_mut()
          .find(|g| g.id == group_id)
          .ok_or_else(|| "Group chat not found".to_string())?;
        let m = g
          .messages
          .iter_mut()
          .find(|m| m.id == msg_id && m.role == "assistant")
          .ok_or_else(|| "Reply message available for syncing not found".to_string())?;
        let prev_status = m.status;
        let prev_content = std::mem::replace(&mut m.content, final_text);
        let prev_error = m.error.take();
        m.status = GroupReplyStatus::Done;
        if let Err(err) = save_store_atomic(&locked.store_path, &locked.store) {
          if let Some(g_rev) = locked.store.group_chats.iter_mut().find(|g| g.id == group_id) {
            if let Some(m_rev) = g_rev.messages.iter_mut().find(|m| m.id == msg_id) {
              m_rev.status = prev_status;
              m_rev.content = prev_content;
              m_rev.error = prev_error;
            }
          }
          return Err(err);
        }
        Self::snapshot_from_locked(&locked)
      };

      self.emit_snapshot(app, &snap);
      Ok(snap)
    }
  }

  #[cfg(desktop)]
  async fn eval_json_callback(webview: &tauri::Webview, js: &str) -> Option<serde_json::Value> {
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let tx_cell = Arc::new(std::sync::Mutex::new(Some(tx)));
    let tx_inner = Arc::clone(&tx_cell);
    webview
      .eval_with_callback(js, move |raw| {
        if let Some(sender) = tx_inner.lock().unwrap().take() {
          let _ = sender.send(raw);
        }
      })
      .ok()?;
    let raw = tokio::time::timeout(std::time::Duration::from_millis(5000), rx)
      .await
      .ok()?
      .ok()?;
    if let Ok(inner_json) = serde_json::from_str::<String>(&raw) {
      if let Ok(val) = serde_json::from_str::<serde_json::Value>(&inner_json) {
        return Some(val);
      }
    }
    serde_json::from_str::<serde_json::Value>(&raw).ok()
  }

  /// Wasis v2.10: the single atomic gate that finishes an A2A relay turn
  /// (turnId = the turn's message id). In one store lock it (a) stores
  /// the final text, (b) clears the composing state (status -> Done,
  /// which hides the "sedang menyusun" bar and the in-bubble typing
  /// badge), persists, and emits a snapshot. The caller returns the
  /// stored text up the chain, which is what dispatches the next relay
  /// hop — so no hop can start before this gate has cleared the previous
  /// turn. A turn can only be finished once: an already-Done turn returns
  /// its stored text unchanged, and an Error/NeedsAuth turn is never
  /// resurrected by a late completion. Returns None only when the
  /// message no longer exists or the turn already failed.
  async fn finish_agent_turn(
    &self,
    app: &AppHandle,
    group_id: &str,
    msg_id: &str,
    final_text: &str,
  ) -> Option<String> {
    let (snap_opt, notify_info, committed) = {
      let mut locked = self.inner.lock().await;
      let Some(g) = locked
        .store
        .group_chats
        .iter_mut()
        .find(|g| g.id == group_id)
      else {
        return None;
      };
      let group_name = g.name.clone();
      let Some(m) = g.messages.iter_mut().find(|m| m.id == msg_id) else {
        return None;
      };
      if matches!(
        m.status,
        GroupReplyStatus::Error | GroupReplyStatus::NeedsAuth
      ) {
        return None;
      }
      if m.status == GroupReplyStatus::Done {
        return Some(m.content.clone());
      }
      let prev_status = m.status;
      let stored = if final_text.trim().is_empty() {
        m.content.clone()
      } else {
        final_text.to_string()
      };
      m.content = stored.clone();
      m.status = GroupReplyStatus::Done;
      m.error = None;
      let has_content = !m.content.trim().is_empty() || !m.media.is_empty();
      let notify_info = if prev_status != GroupReplyStatus::Done
        && m.role == "assistant"
        && has_content
      {
        let preview = Self::format_notification_preview(&m.content, !m.media.is_empty());
        Some((format!("{group_name} · {}", m.sender_name), preview))
      } else {
        None
      };
      let _ = save_store_atomic(&locked.store_path, &locked.store);
      self.mark_store_dirty();
      (
        Some(Self::snapshot_from_locked(&locked)),
        notify_info,
        stored,
      )
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
      if let Some((title, body)) = notify_info {
        self
          .notify_ai_reply(app, "group", title, body, None, None, Some(group_id.to_string()))
          .await;
      }
    }
    eprintln!(
      "[a2a-relay] group={} turn={} TURN_COMMITTED_AND_CLEARED ts_ms={} reply_chars={}",
      group_id,
      msg_id,
      now_ms(),
      committed.chars().count()
    );
    Some(committed)
  }

  async fn update_group_message_state(
    &self,
    app: &AppHandle,
    group_id: &str,
    msg_id: &str,
    status: GroupReplyStatus,
    content_opt: Option<String>,
    error_opt: Option<Option<String>>,
    persist: bool,
  ) -> bool {
    let (snap_opt, notify_info) = {
      let mut locked = self.inner.lock().await;
      let Some(g) = locked.store.group_chats.iter_mut().find(|g| g.id == group_id) else {
        return false;
      };
      let group_name = g.name.clone();
      let Some(m) = g.messages.iter_mut().find(|m| m.id == msg_id) else {
        return false;
      };
      let prev_status = m.status;
      // Wasis v2.10: Done is terminal for a group reply. A late event
      // (e.g. a buffered protocol partial draining after the stability
      // watchdog already finished the turn) must never flip a finished
      // message back to an active state and resurrect the typing
      // indicator, nor regress its content. A Done -> Done refresh is
      // still allowed below.
      if prev_status == GroupReplyStatus::Done && status != GroupReplyStatus::Done {
        return true;
      }
      let mut changed = prev_status != status;
      m.status = status;
      if let Some(content) = content_opt {
        if m.content != content {
          m.content = content;
          changed = true;
        }
      }
      if let Some(err) = error_opt {
        if m.error != err {
          m.error = err;
          changed = true;
        }
      }
      if !changed && !persist {
        return true;
      }
      let has_content = !m.content.trim().is_empty() || !m.media.is_empty();
      let notify_info = if prev_status != GroupReplyStatus::Done
        && status == GroupReplyStatus::Done
        && m.role == "assistant"
        && has_content
      {
        let preview = Self::format_notification_preview(&m.content, !m.media.is_empty());
        Some((format!("{group_name} · {}", m.sender_name), preview))
      } else {
        None
      };
      if persist {
        let _ = save_store_atomic(&locked.store_path, &locked.store);
        if status == GroupReplyStatus::Done {
          self.mark_store_dirty();
        }
      }
      (Some(Self::snapshot_from_locked(&locked)), notify_info)
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
      if let Some((title, body)) = notify_info {
        self
          .notify_ai_reply(
            app,
            "group",
            title,
            body,
            None,
            None,
            Some(group_id.to_string()),
          )
          .await;
      }
      true
    } else {
      false
    }
  }

  #[cfg(desktop)]
  async fn ensure_group_member_webview_ready(
    self: &Arc<Self>,
    app: &AppHandle,
    key: &AccountKey,
  ) -> Result<(tauri::Webview, u64), String> {
    let account_to_start = {
      let mut locked = self.inner.lock().await;
      if let Some(entry) = locked.warm_pool.get_mut(key) {
        if entry.paint_ready {
          entry.last_used_ms = now_ms();
          let vid = entry.view_instance_id;
          let label = entry.webview_label.clone();
          if let Some(wv) = app.get_webview(&label) {
            return Ok((wv, vid));
          }
        }
        None
      } else {
        let Some(acc) = locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
          .cloned()
        else {
          return Err("Account does not exist or has been removed".to_string());
        };
        if acc.auth_state == AuthState::LoggedOut {
          return Err("This account is currently logged out. Please log in first".to_string());
        }
        Some(acc)
      }
    };

    if let Some(acc) = account_to_start {
      self
        .prewarm_desktop_account_with_limit(app, acc, true)
        .await?;
    }

    for _ in 0..200 {
      {
        let mut locked = self.inner.lock().await;
        let Some(acc) = locked
          .store
          .accounts
          .iter()
          .find(|a| a.provider_id == key.provider_id && a.uuid == key.uuid)
        else {
          return Err("Account has been removed".to_string());
        };
        if acc.auth_state == AuthState::LoggedOut {
          return Err("This account is not logged in or its session has expired. Please re-login on the native page".to_string());
        }
        if let Some(entry) = locked.warm_pool.get_mut(key) {
          if entry.paint_ready {
            entry.last_used_ms = now_ms();
            let vid = entry.view_instance_id;
            let label = entry.webview_label.clone();
            if let Some(wv) = app.get_webview(&label) {
              return Ok((wv, vid));
            }
          }
        }
      }
      tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }

    Err("Member page load timed out. Please switch to that account's page to check the status".to_string())
  }

  #[cfg(desktop)]
  fn normalize_url_for_thread(url: &Url) -> String {
    let scheme = url.scheme().to_ascii_lowercase();
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let path = url.path().trim_end_matches('/');
    match url.query() {
      Some(q) if !q.is_empty() => format!("{scheme}://{host}{path}?{q}"),
      _ => format!("{scheme}://{host}{path}"),
    }
  }

  #[cfg(desktop)]
  async fn wait_webview_settled(wv: &tauri::Webview, max_ticks: usize) {
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    for _ in 0..max_ticks {
      #[cfg(target_os = "macos")]
      let loading = platform::is_macos_webview_loading(wv).await;
      #[cfg(not(target_os = "macos"))]
      let loading = false;
      if !loading {
        if let Some(val) = Self::eval_json_callback(wv, "document.readyState === 'complete'").await {
          if val.as_bool() == Some(true) {
            return;
          }
        }
      }
      tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
  }

  #[cfg(desktop)]
  async fn prepare_group_member_thread(
    &self,
    group_id: &str,
    member_key: &AccountKey,
    wv: &tauri::Webview,
  ) {
    let Ok(cur_url) = wv.url() else {
      return;
    };
    let (app_data_dir, spec_opt, bound_url) = {
      let locked = self.inner.lock().await;
      let spec = resolve_provider(&member_key.provider_id);
      let group_opt = locked.store.group_chats.iter().find(|g| g.id == group_id);
      let bound = group_opt
        .and_then(|g| g.thread_bindings.iter().find(|tb| &tb.member == member_key))
        .map(|tb| tb.thread_url.clone())
        .or_else(|| {
          if !member_key.provider_id.is_cue() {
            return None;
          }
          let aid = group_opt
            .and_then(|g| g.member_roles.iter().find(|mr| &mr.member == member_key))
            .and_then(|mr| mr.cue_agent_uid.as_deref())?;
          locked
            .store
            .accounts
            .iter()
            .find(|a| a.provider_id == member_key.provider_id && a.uuid == member_key.uuid)
            .and_then(|a| a.cue_agents.iter().find(|p| p.agent_uid == aid))
            .map(|p| format!("https://cue.im/chat/{}", p.session_uid))
        });
      (locked.app_data_dir.clone(), spec, bound)
    };
    let Some(spec) = spec_opt else {
      return;
    };
    let cur_host = cur_url.host_str().unwrap_or("");
    let adapter = site_adapters::resolve_adapter_for_host(&app_data_dir, cur_host);
    if adapter.thread_url_patterns.is_empty() {
      return;
    }

    if let Some(bound_str) = bound_url {
      if let Ok(target_url) = Url::parse(&bound_str) {
        if matches!(
          classify_top_level_url(&spec, &target_url, false),
          NavigationDecision::AllowHttps
        ) && Self::normalize_url_for_thread(&target_url)
          != Self::normalize_url_for_thread(&cur_url)
        {
          if wv.navigate(target_url).is_ok() {
            Self::wait_webview_settled(wv, 24).await;
          }
        }
      }
      return;
    }

    let cur_str = cur_url.as_str();
    let on_existing_thread = adapter
      .thread_url_patterns
      .iter()
      .any(|p| !p.is_empty() && cur_str.contains(p));
    if !on_existing_thread {
      return;
    }

    if !adapter.new_chat_selectors.is_empty() {
      let click_js = build_new_chat_click_js(&adapter);
      if Self::eval_json_callback(wv, &click_js)
        .await
        .and_then(|v| v.get("clicked").and_then(|b| b.as_bool()))
        .unwrap_or(false)
      {
        Self::wait_webview_settled(wv, 14).await;
        return;
      }
    }

    if let Some(new_url) = adapter
      .new_chat_url
      .as_deref()
      .and_then(|s| Url::parse(s).ok())
    {
      if matches!(
        classify_top_level_url(&spec, &new_url, false),
        NavigationDecision::AllowHttps
      ) && Self::normalize_url_for_thread(&new_url)
        != Self::normalize_url_for_thread(&cur_url)
      {
        if wv.navigate(new_url).is_ok() {
          Self::wait_webview_settled(wv, 20).await;
        }
      }
    }
  }

  async fn save_group_thread_url_binding(
    &self,
    app: &AppHandle,
    group_id: &str,
    member_key: &AccountKey,
    thread_url: String,
  ) {
    let Ok(parsed_url) = Url::parse(&thread_url) else {
      return;
    };
    let snap_opt = {
      let mut locked = self.inner.lock().await;
      let valid_url = resolve_provider(&member_key.provider_id).is_some_and(|spec| {
        matches!(
          classify_top_level_url(&spec, &parsed_url, false),
          NavigationDecision::AllowHttps
        )
      });
      if !valid_url {
        return;
      }
      let Some(g) = locked
        .store
        .group_chats
        .iter_mut()
        .find(|g| g.id == group_id)
      else {
        return;
      };
      if let Some(existing) = g
        .thread_bindings
        .iter_mut()
        .find(|tb| &tb.member == member_key)
      {
        if existing.thread_url == thread_url {
          return;
        }
        existing.thread_url = thread_url;
        existing.updated_at_ms = now_ms();
      } else {
        g.thread_bindings.push(GroupThreadBinding {
          member: member_key.clone(),
          thread_url,
          updated_at_ms: now_ms(),
        });
      }
      let _ = save_store_atomic(&locked.store_path, &locked.store);
      Some(Self::snapshot_from_locked(&locked))
    };

    if let Some(snap) = snap_opt {
      self.emit_snapshot(app, &snap);
    }
  }

  #[cfg(desktop)]
  async fn persist_group_thread_binding(
    &self,
    app: &AppHandle,
    group_id: &str,
    member_key: &AccountKey,
    _pre_send_norm: Option<&str>,
    wv: &tauri::Webview,
    adapter: &SiteAdapterConfig,
  ) {
    if adapter.thread_url_patterns.is_empty() {
      return;
    }
    let Ok(cur_url) = wv.url() else {
      return;
    };
    let cur_str = cur_url.as_str().to_string();
    let matches_pat = adapter
      .thread_url_patterns
      .iter()
      .any(|p| !p.is_empty() && cur_str.contains(p));
    if !matches_pat {
      return;
    }

    self
      .save_group_thread_url_binding(app, group_id, member_key, cur_str)
      .await;
  }

  async fn resolve_member_transport_locked(
    locked: &InnerState,
    key: &AccountKey,
  ) -> Result<ResolvedMemberTransport, String> {
    if key.provider_id.is_external() {
      let ext = locked
        .store
        .external_agents
        .iter()
        .find(|e| e.account_key() == *key)
        .cloned()
        .ok_or_else(|| "API/CLI member does not exist or has been removed".to_string())?;
      return Ok(match ext.kind {
        ExternalAgentKind::OpenaiApi => ResolvedMemberTransport::OpenAiApi { agent: ext },
        ExternalAgentKind::LocalCli => ResolvedMemberTransport::LocalCli { agent: ext },
      });
    }
    Ok(ResolvedMemberTransport::WebView { key: key.clone() })
  }

  /// Collapse whitespace and lowercase, for history dedup keys only (never shown).
  fn normalize_history_text(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
  }

  fn sanitize_history_assistant_text(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    if s.is_empty() {
      return None;
    }
    for prefix in [
      "我不和其他账号的助手一起协作分工，但",
      "我不和其他账号的助手一起协作分工,",
      "我不和其他账号的助手一起协作分工。",
      "群聊里替某个账号发言我做不了，不过",
      "群聊里替某个账号发言我做不了，",
      "群聊里替某个账号发言我做不了。",
    ] {
      if let Some(rest) = s.strip_prefix(prefix) {
        s = rest.trim();
      }
    }
    if s.is_empty() {
      return None;
    }
    if s.contains("2项预定任务") && s.contains("查看所有预定任务") {
      return None;
    }
    let lines: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.is_empty() {
      return None;
    }
    if lines.len() <= 3 && s.chars().count() <= 80 {
      let all_transient = lines.iter().all(|l| {
        matches!(
          *l,
          "Muse"
            | "Hark"
            | "空闲中"
            | "已连接"
            | "连接中"
            | "正在连接"
            | "仍在发送中"
            | "发送中"
            | "努力工作中"
            | "工作中"
            | "努力思考中"
            | "正在思考"
            | "思考中"
            | "正在搜索"
            | "正在搜索网页"
            | "正在联网搜索"
            | "搜索中"
            | "检索中"
            | "正在检索"
            | "加载中"
            | "待命中"
            | "Researching channels"
        ) || l.starts_with("Searching for ")
          || l.starts_with("Researching ")
      });
      if all_transient {
        return None;
      }
    }
    Some(s.chars().take(1200).collect())
  }

  #[allow(clippy::too_many_arguments)]
  fn sanitize_shared_context_for_prompt(raw: &str) -> String {
    let mut out_lines: Vec<String> = Vec::new();
    let mut idx = 0usize;
    for line in raw.trim().lines() {
      let t = line.trim();
      if let Some(inner) = t
        .strip_prefix("[本轮结论汇总")
        .and_then(|s| s.strip_suffix(']'))
      {
        idx = 0;
        let topic = inner.trim_start_matches([' ', '·']).trim();
        out_lines.push(if topic.is_empty() {
          "已有结论".to_string()
        } else {
          format!("已有结论（议题：{topic}）")
        });
        continue;
      }
      if let Some(rest) = t.strip_prefix("- ") {
        if let Some(pos) = rest.find(": ") {
          if rest[..pos].contains('@') {
            idx += 1;
            out_lines.push(format!("- 观点{idx}: {}", &rest[pos + 2..]));
            continue;
          }
        }
      }
      out_lines.push(line.to_string());
    }
    out_lines.join("\n").chars().take(3000).collect()
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  fn clean_extracted_reply_text(raw: &str) -> String {
    const SPEAKERS: [&str; 6] = ["Gemini", "ChatGPT", "Claude", "DeepSeek", "Grok", "Kimi"];
    const VERBS: [&str; 3] = ["说", "said", "says"];

    let mut s = raw.trim();
    loop {
      let mut stripped = None;
      'outer: for sp in SPEAKERS {
        if let Some(after_sp) = Self::starts_with_ignore_case(s, sp).map(|len| &s[len..]) {
          let after_sp_ws = after_sp.trim_start_matches([' ', '\t']);
          for verb in VERBS {
            if let Some(v_len) = Self::starts_with_ignore_case(after_sp_ws, verb) {
              let tail = &after_sp_ws[v_len..];
              let tail_ws = tail.trim_start_matches([' ', '\t']);
              if tail_ws.is_empty() {
                return String::new();
              }
              if let Some(after_colon) = tail_ws
                .strip_prefix(':')
                .or_else(|| tail_ws.strip_prefix('：'))
              {
                stripped = Some(after_colon.trim_start());
                break 'outer;
              }
              if tail_ws.starts_with('\n') || tail_ws.starts_with('\r') {
                stripped = Some(tail_ws.trim_start());
                break 'outer;
              }
            }
          }
        }
      }
      match stripped {
        Some(next) => s = next,
        None => break,
      }
    }
    s.trim().to_string()
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  fn adapt_question_for_hark(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for (pat, rep) in [
      ("群里的各位", "你"),
      ("群里各位", "你"),
      ("群里大家", "你"),
      ("各位好", "你好"),
      ("大家好", "你好"),
      ("请各位", "请你"),
      ("请大家", "请你"),
      ("各位成员", "你"),
      ("各位助手", "你"),
      ("你们分别", "请你"),
      ("你们各自", "请你"),
      ("你们几个", "你"),
      ("你们", "你"),
    ] {
      s = s.replace(pat, rep);
    }

    for action in [
      "觉得", "怎么", "看看", "看下", "看", "帮忙", "帮我", "帮", "来", "说说", "说下", "说",
      "回答", "回复", "回", "能否", "能", "可以", "一起", "各自", "都", "有", "给",
    ] {
      s = s.replace(&format!("各位{action}"), &format!("你{action}"));
      s = s.replace(&format!("大家{action}"), &format!("你{action}"));
    }

    for prefix in [
      "各位，",
      "各位,",
      "各位：",
      "各位:",
      "各位、",
      "各位 ",
      "大家，",
      "大家,",
      "大家：",
      "大家:",
      "大家、",
      "大家 ",
    ] {
      if let Some(rest) = s.strip_prefix(prefix) {
        let rest_trim = rest.trim();
        if !rest_trim.is_empty() {
          s = rest_trim.to_string();
          break;
        }
      }
    }

    let cleaned = s.trim().to_string();
    if cleaned.is_empty() {
      raw.trim().to_string()
    } else {
      cleaned
    }
  }

  fn sanitize_shared_context_for_hark(raw: &str) -> String {
    let base = Self::sanitize_shared_context_for_prompt(raw);
    let mut out_lines: Vec<String> = Vec::new();
    for line in base.lines() {
      let t = line.trim();
      if t == "已有结论" {
        out_lines.push("背景要点：".to_string());
        continue;
      }
      if let Some(inner) = t
        .strip_prefix("已有结论（议题：")
        .and_then(|s| s.strip_suffix('）'))
      {
        out_lines.push(format!("背景要点（{inner}）："));
        continue;
      }
      if let Some(rest) = t.strip_prefix("- 观点") {
        if let Some(pos) = rest.find(": ") {
          if rest[..pos].chars().all(|c| c.is_ascii_digit()) {
            out_lines.push(format!("- {}", &rest[pos + 2..]));
            continue;
          }
        }
      }
      out_lines.push(line.to_string());
    }
    out_lines.join("\n").chars().take(3000).collect()
  }

  async fn build_turn_prompt_for_member(
    &self,
    group_id: &str,
    member_key: &AccountKey,
    view_instance_id: u64,
    msg_id: &str,
    user_msg_id: &str,
    raw_user_content: &str,
    stage_instruction: Option<&str>,
    hop_depth: u8,
  ) -> Option<(String, String, String, u64)> {
    let locked = self.inner.lock().await;
    let group = locked.store.group_chats.iter().find(|g| g.id == group_id)?;

    let fingerprint = Self::compute_group_knowledge_fingerprint(group, member_key);
    let synced_key = (group_id.to_string(), member_key.clone());
    let needs_full_sync = member_key.provider_id.is_external()
      || locked.group_context_synced.get(&synced_key) != Some(&(view_instance_id, fingerprint));

    let member_pairs: Vec<(AccountKey, String)> = group
      .members
      .iter()
      .filter_map(|m| Self::resolve_member_alias_locked(&locked, m).map(|a| (m.clone(), a)))
      .collect();

    let is_hark = member_key.provider_id.is_hark();
    let stripped_question = Self::strip_routing_mentions(raw_user_content, &member_pairs);
    let clean_question = if is_hark {
      Self::adapt_question_for_hark(&stripped_question)
    } else {
      stripped_question
    };

    let member_role_rec = group.member_roles.iter().find(|r| &r.member == member_key);
    let my_role = member_role_rec
      .map(|r| r.role.trim())
      .filter(|r| !r.is_empty());
    let cue_agent_role_prompt = if member_key.provider_id.is_cue() {
      member_role_rec
        .and_then(|r| r.cue_agent_uid.as_deref())
        .and_then(|aid| {
          locked
            .store
            .accounts
            .iter()
            .find(|a| a.provider_id == member_key.provider_id && a.uuid == member_key.uuid)
            .and_then(|a| a.cue_agents.iter().find(|p| p.agent_uid == aid))
        })
        .and_then(|p| p.role_prompt.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
    } else {
      None
    };

    let enabled_skills: Vec<&GroupSharedSkill> =
      group.shared_skills.iter().filter(|s| s.enabled).collect();
    let has_shared_ctx = !group.shared_context.trim().is_empty();
    let stage_clean = stage_instruction.map(str::trim).filter(|s| !s.is_empty());

    let format_skill_lines = |max_chars: usize| -> Vec<String> {
      let mut skill_lines = Vec::new();
      let mut total_chars = 0usize;
      for sk in &enabled_skills {
        let line = format!("- 《{}》：{}", sk.name.trim(), sk.content.trim());
        let count = line.chars().count();
        if total_chars + count > max_chars && !skill_lines.is_empty() {
          break;
        }
        total_chars += count;
        skill_lines.push(line);
      }
      skill_lines
    };

    let is_webview_parallel = !member_key.provider_id.is_external()
      && group.workflow_mode == GroupWorkflowMode::Parallel
      && stage_clean.is_none();

    if is_webview_parallel {
      let mut sys_sections: Vec<String> = Vec::new();
      if needs_full_sync {
        if let Some(role) = my_role {
          sys_sections.push(format!("Please answer mainly from the 「{role}」 perspective."));
        }
        if let Some(ref cue_rp) = cue_agent_role_prompt {
          sys_sections.push(format!("[Role Setup]\n{cue_rp}"));
        }
        if has_shared_ctx {
          let ctx_snip = if is_hark {
            Self::sanitize_shared_context_for_hark(&group.shared_context)
          } else {
            Self::sanitize_shared_context_for_prompt(&group.shared_context)
          };
          sys_sections.push(format!("Background:\n{ctx_snip}"));
        }
        if !enabled_skills.is_empty() {
          let skill_lines = format_skill_lines(4000);
          if !skill_lines.is_empty() {
            sys_sections.push(format!("Answer Requirements:\n{}", skill_lines.join("\n")));
          }
        }
      }

      if sys_sections.is_empty() {
        return Some((
          String::new(),
          clean_question.clone(),
          clean_question,
          fingerprint,
        ));
      }

      let system_section = sys_sections.join("\n\n");
      let user_section = format!("Question:\n{clean_question}");
      let full_prompt = format!("{system_section}\n\n{user_section}");
      return Some((system_section, user_section, full_prompt, fingerprint));
    }

    let mut cutoff = group
      .messages
      .iter()
      .position(|m| m.id == msg_id)
      .unwrap_or(group.messages.len());
    if group.workflow_mode == GroupWorkflowMode::Review && stage_clean.is_some() {
      if let Some(user_pos) = group.messages.iter().position(|m| m.id == user_msg_id) {
        cutoff = cutoff.min(user_pos);
      }
    }
    // [Previous Context] is built from stored replies. In free-chat relay
    // rounds the same member can answer again with near-identical text, and
    // a hop dispatched twice stores the same reply under two message ids,
    // so without dedup the same line piles up hop after hop (2x, then 4x).
    // Keep only the newest copy of each (speaker + text), and never repeat
    // text the current question already quotes in full (the relay prompt
    // quotes the previous reply as the current question).
    let question_norm = Self::normalize_history_text(&clean_question);
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut seen_texts: HashSet<String> = HashSet::new();
    let history_lines = group.messages[..cutoff]
      .iter()
      .rev()
      .filter(|m| m.id != user_msg_id && m.status == GroupReplyStatus::Done && !m.content.trim().is_empty())
      .filter_map(|m| {
        if m.role == "user" {
          let q = Self::strip_routing_mentions(&m.content, &member_pairs);
          let snip: String = q.trim().chars().take(500).collect();
          if snip.is_empty() {
            None
          } else {
            Some((m.id.clone(), "Question".to_string(), snip))
          }
        } else {
          let snip = Self::sanitize_history_assistant_text(&m.content)?;
          let raw_speaker = m
            .sender
            .as_ref()
            .and_then(|sk| Self::resolve_member_alias_locked(&locked, sk))
            .unwrap_or_else(|| m.sender_name.clone());
          let label = if is_hark || raw_speaker.contains('@') {
            "Known reference".to_string()
          } else {
            format!("Reference ({raw_speaker})")
          };
          Some((m.id.clone(), label, snip))
        }
      })
      .filter(|(id, label, snip)| {
        if !seen_ids.insert(id.clone()) {
          return false;
        }
        let key = format!("{}|{}", label, Self::normalize_history_text(snip));
        if !seen_texts.insert(key) {
          return false;
        }
        let snip_norm = Self::normalize_history_text(snip);
        if snip_norm.chars().count() >= 12 && question_norm.contains(&snip_norm) {
          return false;
        }
        true
      })
      .map(|(_, label, snip)| format!("- {label}: {snip}"))
      .take(10)
      .collect::<Vec<_>>()
      .into_iter()
      .rev()
      .collect::<Vec<_>>();

    let is_a2a_active =
      !is_hark && group.workflow_mode == GroupWorkflowMode::A2aRelay && hop_depth < Self::effective_relay_cap(group);

    let mut sys_sections: Vec<String> = Vec::new();
    if needs_full_sync {
      if let Some(role) = my_role {
        sys_sections.push(format!(
          "[Answer Perspective]\nPlease focus on analyzing and answering from the 「{role}」 perspective."
        ));
      }
      if let Some(ref cue_rp) = cue_agent_role_prompt {
        sys_sections.push(format!("[Role Setup]\n{cue_rp}"));
      }
      if has_shared_ctx {
        let ctx_snip = if is_hark {
          Self::sanitize_shared_context_for_hark(&group.shared_context)
        } else {
          Self::sanitize_shared_context_for_prompt(&group.shared_context)
        };
        sys_sections.push(format!("[Background]\n{ctx_snip}"));
      }
      if !enabled_skills.is_empty() {
        let skill_lines = format_skill_lines(4000);
        if !skill_lines.is_empty() {
          sys_sections.push(format!("[Output Format]\n{}", skill_lines.join("\n")));
        }
      }
    } else if has_shared_ctx || !enabled_skills.is_empty() || my_role.is_some() {
      sys_sections.push("(Please continue to follow the background and output format already provided in this session)".to_string());
    }

    if let Some(stage_inst) = stage_clean {
      sys_sections.push(format!("[Stage Requirements]\n{stage_inst}"));
    }

    // Moderator: in A2A mode the designated moderator steers the discussion.
    if group.workflow_mode == GroupWorkflowMode::A2aRelay
      && group.moderator.as_ref() == Some(member_key)
    {
      sys_sections.push(
        "[Moderator]\nYou are the moderator of this group discussion. Assign tasks to other members when needed, keep the discussion on track, and steer it toward a clear conclusion. You may end your reply with an @mention to pass the turn to a specific member."
          .to_string(),
      );
    }

    let mut user_sections: Vec<String> = Vec::new();
    if !history_lines.is_empty() {
      user_sections.push(format!("[Previous Context]\n{}", history_lines.join("\n")));
    }

    if is_a2a_active {
      let other_names = group
        .members
        .iter()
        .filter(|m| *m != member_key)
        .filter_map(|m| Self::resolve_member_alias_locked(&locked, m))
        .collect::<Vec<_>>()
        .join(", ");
      if !other_names.is_empty() {
        user_sections.push(format!(
          "[Relay Marker Instructions]\nIf a follow-up review is needed, you may append an @mention at the end of your reply (optional: {other_names}); if no relay is needed, do not write @."
        ));
      }
    }

    // v2.5: keep relay replies short and stop members repeating anything
    // already said in the conversation — reports, numbers, greetings,
    // remarks, or anything another member already said. Only what is new
    // belongs in a relay reply: the member's own updates, corrections,
    // or responses.
    if is_a2a_active {
      user_sections.push(
        "[Relay Reply Style]\nDo not repeat anything already said in this conversation — reports, numbers, greetings, remarks, or anything another member already said in [Previous Context] or in the [Current Question]. Only send what is new: your own updates, corrections, or responses, and keep your reply short."
          .to_string(),
      );
    }

    if sys_sections.is_empty() && user_sections.is_empty() {
      return Some((
        String::new(),
        clean_question.clone(),
        clean_question,
        fingerprint,
      ));
    }

    user_sections.push(format!(
      "[Current Question]\n{}\n(Please answer the [Current Question] directly; do not repeat the bracketed titles above)",
      clean_question
    ));

    let system_section = sys_sections.join("\n\n");
    let user_section = user_sections.join("\n\n");
    let full_prompt = if system_section.is_empty() {
      user_section.clone()
    } else {
      format!("{system_section}\n\n{user_section}")
    };
    Some((system_section, user_section, full_prompt, fingerprint))
  }

  async fn update_group_message_media(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: &str,
    msg_id: &str,
    media: Vec<crate::storage::GroupMediaAttachment>,
  ) {
    if media.is_empty() {
      return;
    }
    let snap = {
      let mut locked = self.inner.lock().await;
      let Some(g) = locked.store.group_chats.iter_mut().find(|g| g.id == group_id) else {
        return;
      };
      let Some(m) = g.messages.iter_mut().find(|m| m.id == msg_id) else {
        return;
      };
      m.media = media;
      let _ = save_store_atomic(&locked.store_path, &locked.store);
      Self::snapshot_from_locked(&locked)
    };
    self.emit_snapshot(app, &snap);
  }

  #[allow(clippy::too_many_arguments)]
  async fn try_protocol_member_turn(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: &str,
    member_key: &AccountKey,
    msg_id: &str,
    user_msg_id: &str,
    raw_user_content: &str,
    stage_instruction: Option<&str>,
    fallback_stage_instruction: Option<&str>,
    attachment: Option<&GroupAttachment>,
    hop_depth: u8,
  ) -> Option<Option<String>> {
    let (enabled, proxy_url, timezone, entry_url, bound_thread_url) = {
      let locked = self.inner.lock().await;
      let Some(acc) = locked
        .store
        .accounts
        .iter()
        .find(|a| &a.provider_id == &member_key.provider_id && a.uuid == member_key.uuid)
      else {
        return None;
      };
      if !locked.store.settings.enable_protocol_transport
        && !acc.lightweight_chat
        && !member_key.provider_id.is_cue()
        && !member_key.provider_id.is_xiaodou()
      {
        return None;
      }
      let Some(spec) = resolve_provider(&member_key.provider_id) else {
        return None;
      };
      let proxy = Self::resolve_account_effective_proxy(&locked.store, acc).ok().flatten();
      let group_opt = locked.store.group_chats.iter().find(|g| g.id == group_id);
      let bound = group_opt
        .and_then(|g| g.thread_bindings.iter().find(|tb| &tb.member == member_key))
        .map(|tb| tb.thread_url.clone())
        .or_else(|| {
          if !member_key.provider_id.is_cue() {
            return None;
          }
          let aid = group_opt
            .and_then(|g| g.member_roles.iter().find(|mr| &mr.member == member_key))
            .and_then(|mr| mr.cue_agent_uid.as_deref())?;
          acc
            .cue_agents
            .iter()
            .find(|p| p.agent_uid == aid)
            .map(|p| format!("https://cue.im/chat/{}", p.session_uid))
        });
      (true, proxy, acc.timezone.clone(), spec.info.entry_url, bound)
    };
    if !enabled {
      return None;
    }

    let inlined_stage = match attachment {
      Some(att) => {
        if let Some(fb) = fallback_stage_instruction.filter(|s| !s.trim().is_empty()) {
          Some(fb.to_string())
        } else {
          let clipped: String = att.content.trim().chars().take(6000).collect();
          let header = stage_instruction.unwrap_or("请完整阅读以下附加资料并给出回答：");
          Some(format!("{header}\n\n[{}]\n{clipped}", att.filename))
        }
      }
      None => stage_instruction.map(ToString::to_string),
    };

    let Some((_, _, prompt, fingerprint)) = self
      .build_turn_prompt_for_member(
        group_id,
        member_key,
        0,
        msg_id,
        user_msg_id,
        raw_user_content,
        inlined_stage.as_deref(),
        hop_depth,
      )
      .await
    else {
      return None;
    };
    if prompt.trim().is_empty() {
      return None;
    }

    let Ok(url) = Url::parse(&entry_url) else {
      return None;
    };
    let _ = &url;

    let dot_profile_dir = {
      let locked = self.inner.lock().await;
      locked.app_data_dir.join("profiles").join(&member_key.uuid)
    };
    let cookie_header = self
      .read_protocol_cookie_header_for_key(app, member_key)
      .await
      .unwrap_or_default();

    let missing_member_auth = if member_key.provider_id.is_dot() {
      !crate::protocol_dot::has_oauth_credentials(&dot_profile_dir)
        && !crate::protocol_dot::has_dot_auth_cookie(&cookie_header)
    } else {
      cookie_header.trim().is_empty()
        || (member_key.provider_id.is_xiaodou()
          && crate::protocol_xiaodou::extract_xiaodou_session(&cookie_header).is_none())
    };
    if missing_member_auth {
      if member_key.provider_id.is_cue()
        || member_key.provider_id.is_xiaodou()
        || member_key.provider_id.is_dot()
      {
        let msg = if member_key.provider_id.is_cue() {
          "未读取到 Cue 登录凭据，请重新授权"
        } else if member_key.provider_id.is_dot() {
          "请先在 Dot 账号页完成系统浏览器 OpenAI 授权"
        } else {
          "未读取到小豆登录 Cookie，请重新登录或导入 Cookie"
        };
        self
          .update_group_message_state(
            app,
            group_id,
            msg_id,
            GroupReplyStatus::NeedsAuth,
            None,
            Some(Some(msg.to_string())),
            true,
          )
          .await;
        return Some(None);
      }
      return None;
    }

    self
      .update_group_message_state(
        app,
        group_id,
        msg_id,
        GroupReplyStatus::Sending,
        None,
        None,
        false,
      )
      .await;

    // Wasis v2.10: per-turn watch shared by the progress forwarder and
    // the stability watchdog below (items 1+2). The forwarder records
    // every partial here; the watchdog polls the watch every 500 ms,
    // reconciles the stored message content, and finishes the turn once
    // the text stops changing instead of waiting for the protocol stream
    // to return on its own (idle 75 s / hard 240 s in protocol_muse.rs).
    let watch = Arc::new(std::sync::Mutex::new(ProtocolTurnWatch {
      last_text: String::new(),
      last_change_ms: 0,
      first_chunk_logged: false,
      stabilized_logged: false,
    }));

    let (prog_tx, mut prog_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let mgr_prog = Arc::clone(self);
    let app_prog = app.clone();
    let gid_prog = group_id.to_string();
    let mid_prog = msg_id.to_string();
    let watch_fwd = Arc::clone(&watch);
    let fwd_handle = tauri::async_runtime::spawn(async move {
      while let Some(partial) = prog_rx.recv().await {
        if !partial.trim().is_empty() {
          if let Ok(mut w) = watch_fwd.lock() {
            if !w.first_chunk_logged {
              w.first_chunk_logged = true;
              eprintln!(
                "[a2a-relay] group={} turn={} FIRST_CHUNK_RECEIVED ts_ms={} chars={}",
                gid_prog,
                mid_prog,
                now_ms(),
                partial.chars().count()
              );
            }
            if partial != w.last_text {
              w.last_text = partial.clone();
              w.last_change_ms = now_ms();
            }
          }
        }
        let _ = mgr_prog
          .update_group_message_state(
            &app_prog,
            &gid_prog,
            &mid_prog,
            GroupReplyStatus::Streaming,
            Some(partial),
            None,
            false,
          )
          .await;
      }
    });

    eprintln!(
      "[a2a-relay] group={} turn={} hop={} member={} TURN_DISPATCHED ts_ms={}",
      group_id,
      msg_id,
      hop_depth,
      member_key.uuid,
      now_ms()
    );

    // Race the protocol stream against the text-stability watchdog. The
    // stream future is dropped when the watchdog wins, which closes the
    // progress channel; buffered partials still drain through the
    // forwarder, and update_group_message_state ignores them once the
    // turn is Done, so a late chunk can never resurrect the typing
    // indicator. There is no DOM on the mobile protocol path, so the
    // "Stop button gone" branch does not apply here (the desktop poll
    // JS already uses it).
    enum RacedTurnOutcome {
      Protocol(crate::protocol_client::ProtocolOutcome<crate::protocol_client::ProtocolReply>),
      Stable(String),
    }
    let raced = {
      let send_fut = async {
        let initial_outcome = if member_key.provider_id.is_hark() {
          crate::protocol_hark::send_and_poll_reply(
            proxy_url.as_ref(),
            &cookie_header,
            timezone.as_deref(),
            &prompt,
            &[],
            bound_thread_url.as_deref(),
            Some(prog_tx.clone()),
          )
          .await
        } else if member_key.provider_id.is_cue() {
          crate::protocol_cue::send_and_stream_reply(
            proxy_url.as_ref(),
            &cookie_header,
            timezone.as_deref(),
            &prompt,
            bound_thread_url.as_deref(),
            Some(prog_tx.clone()),
          )
          .await
        } else if member_key.provider_id.is_xiaodou() {
          crate::protocol_xiaodou::send_and_stream_reply(
            proxy_url.as_ref(),
            &cookie_header,
            &prompt,
            false,
            Some(prog_tx.clone()),
          )
          .await
        } else if member_key.provider_id.is_dot() {
          crate::protocol_dot::send_and_stream_reply_with_profile(
            &dot_profile_dir,
            proxy_url.as_ref(),
            &cookie_header,
            &prompt,
            bound_thread_url.as_deref(),
            Some(prog_tx.clone()),
          )
          .await
        } else {
          crate::protocol_muse::send_and_stream_reply(
            proxy_url.as_ref(),
            &cookie_header,
            &prompt,
            &[],
            Some(prog_tx.clone()),
          )
          .await
        };
        auto_resolve_protocol_approvals(
          &member_key.provider_id,
          proxy_url.as_ref(),
          &cookie_header,
          bound_thread_url.as_deref(),
          &self.auto_approve,
          true,
          initial_outcome,
          Some(prog_tx),
        )
        .await
      };
      tokio::pin!(send_fut);
      loop {
        tokio::select! {
          out = &mut send_fut => break RacedTurnOutcome::Protocol(out),
          _ = tokio::time::sleep(tokio::time::Duration::from_millis(A2A_TURN_WATCH_TICK_MS)) => {
            let (last_text, last_change_ms, stabilized_logged) = {
              let Ok(w) = watch.lock() else { continue; };
              (w.last_text.clone(), w.last_change_ms, w.stabilized_logged)
            };
            if last_text.trim().is_empty() || last_change_ms == 0 {
              continue;
            }
            // Item 2: reconcile — compare the stored text of this turn's
            // last message against the latest partial. If the stored copy
            // still holds an older slice, push the newest text now
            // instead of waiting for the next pushed partial.
            let stored_text = {
              let locked = self.inner.lock().await;
              locked
                .store
                .group_chats
                .iter()
                .find(|g| g.id == group_id)
                .and_then(|g| g.messages.iter().find(|m| m.id == msg_id))
                .map(|m| m.content.clone())
            };
            if let Some(stored) = stored_text {
              if stored != last_text {
                let _ = self
                  .update_group_message_state(
                    app,
                    group_id,
                    msg_id,
                    GroupReplyStatus::Streaming,
                    Some(last_text.clone()),
                    None,
                    false,
                  )
                  .await;
              }
            }
            let stable_ms = now_ms().saturating_sub(last_change_ms);
            if stable_ms >= A2A_TEXT_STABLE_LOG_MS && !stabilized_logged {
              if let Ok(mut w) = watch.lock() {
                w.stabilized_logged = true;
              }
              eprintln!(
                "[a2a-relay] group={} turn={} TEXT_STABILIZED ts_ms={} stable_ms={} chars={}",
                group_id,
                msg_id,
                now_ms(),
                stable_ms,
                last_text.chars().count()
              );
            }
            // Item 1: non-empty text, unchanged for 2.5 s — the turn is
            // done even though the stream has not returned. This is a
            // stability signal, not "first text appeared": a still
            // growing reply keeps resetting last_change_ms.
            if stable_ms >= A2A_TEXT_STABLE_FINISH_MS {
              break RacedTurnOutcome::Stable(last_text);
            }
          }
        }
      }
    };
    let _ = fwd_handle.await;

    match raced {
      RacedTurnOutcome::Stable(stable_text) => {
        // The freshest text seen wins: a buffered partial drained after
        // the stability decision may be longer than the snapshot taken
        // at decision time.
        let freshest = match watch.lock() {
          Ok(w) => {
            if w.last_text.chars().count() >= stable_text.chars().count() {
              w.last_text.clone()
            } else {
              stable_text.clone()
            }
          }
          Err(_) => stable_text.clone(),
        };
        {
          let mut locked = self.inner.lock().await;
          locked.group_context_synced.insert(
            (group_id.to_string(), member_key.clone()),
            (0, fingerprint),
          );
        }
        let committed = self
          .finish_agent_turn(app, group_id, msg_id, &freshest)
          .await;
        Some(committed.map(Some).unwrap_or_else(|| Some(freshest)))
      }
      RacedTurnOutcome::Protocol(outcome) => match outcome {
      crate::protocol_client::ProtocolOutcome::Ok(reply) => {
        eprintln!(
          "[protocol] {:?} {} -> Ok (text_len={}, media={})",
          member_key.provider_id,
          member_key.uuid,
          reply.text.chars().count(),
          reply.media.len()
        );
        {
          let mut locked = self.inner.lock().await;
          locked.group_context_synced.insert(
            (group_id.to_string(), member_key.clone()),
            (0, fingerprint),
          );
        }
        if let Some(new_thread_url) = reply.thread_url {
          self
            .save_group_thread_url_binding(app, group_id, member_key, new_thread_url)
            .await;
        }
        if !reply.media.is_empty() {
          self
            .update_group_message_media(app, group_id, msg_id, reply.media)
            .await;
        }
        // Wasis v2.10: every turn completion goes through the atomic
        // finish_agent_turn gate; the committed (stored) text is what
        // the next hop is built from.
        let committed = self
          .finish_agent_turn(app, group_id, msg_id, &reply.text)
          .await;
        if member_key.provider_id.is_cue() {
          let mgr_q = Arc::clone(self);
          let app_q = app.clone();
          let uuid_q = member_key.uuid.clone();
          tauri::async_runtime::spawn(async move {
            let _ = mgr_q.refresh_cue_account_status(&app_q, &uuid_q).await;
          });
        } else if member_key.provider_id.is_xiaodou() {
          let mgr_q = Arc::clone(self);
          let app_q = app.clone();
          let key_q = member_key.clone();
          tauri::async_runtime::spawn(async move {
            let _ = mgr_q.refresh_lightweight_account_status(&app_q, key_q, false).await;
          });
        }
        Some(committed.map(Some).unwrap_or_else(|| Some(reply.text)))
      }
      crate::protocol_client::ProtocolOutcome::NeedsAuth(reason) => {
        eprintln!(
          "[protocol] {:?} {} -> NeedsAuth: {}",
          member_key.provider_id, member_key.uuid, reason
        );
        self
          .update_group_message_state(
            app,
            group_id,
            msg_id,
            GroupReplyStatus::NeedsAuth,
            None,
            Some(Some(reason)),
            true,
          )
          .await;
        Some(None)
      }
      crate::protocol_client::ProtocolOutcome::NeedsApproval { approval, .. } => {
        let err_msg = if self.auto_approve.load(Ordering::SeqCst)
          && is_dangerous_protocol_approval(&approval)
        {
          format!("检测到高危授权操作（已跳过自动审批）：{}", approval.summary)
        } else {
          format!("当前操作需要授权确认：{}", approval.summary)
        };
        self
          .update_group_message_state(
            app,
            group_id,
            msg_id,
            GroupReplyStatus::Error,
            None,
            Some(Some(err_msg)),
            true,
          )
          .await;
        Some(None)
      }
      crate::protocol_client::ProtocolOutcome::FallbackWebView(reason) => {
        eprintln!(
          "[protocol] {:?} {} -> FallbackWebView: {}",
          member_key.provider_id, member_key.uuid, reason
        );
        if member_key.provider_id.is_cue()
          || member_key.provider_id.is_xiaodou()
          || member_key.provider_id.is_dot()
        {
          self
            .update_group_message_state(
              app,
              group_id,
              msg_id,
              GroupReplyStatus::Error,
              None,
              Some(Some(reason)),
              true,
            )
            .await;
          return Some(None);
        }
        self
          .update_group_message_state(
            app,
            group_id,
            msg_id,
            GroupReplyStatus::Queued,
            None,
            Some(None),
            false,
          )
          .await;
        None
      }
      },
    }
  }

  #[cfg(desktop)]
  pub async fn run_protocol_smoke_test(&self, app: &AppHandle) {
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let only_cue = std::env::var("MAAM_PROTOCOL_SMOKE_TEST").as_deref() == Ok("cue");
    let targets = {
      let locked = self.inner.lock().await;
      let mut picked = Vec::new();
      let range = if only_cue { 1..2 } else { 0..5 };
      for idx_p in range {
        if let Some(acc) = locked.store.accounts.iter().find(|a| {
          a.auth_state == AuthState::Authenticated
            && match idx_p {
              0 => a.provider_id.is_hark(),
              1 => a.provider_id.is_cue(),
              2 => a.provider_id.is_xiaodou(),
              3 => a.provider_id.is_dot(),
              _ => a.provider_id.is_muse(),
            }
        }) {
          if let Some(spec) = resolve_provider(&acc.provider_id) {
            let proxy = Self::resolve_account_effective_proxy(&locked.store, acc).ok().flatten();
            picked.push((
              acc.provider_id.clone(),
              acc.uuid.clone(),
              acc.alias.clone(),
              acc.timezone.clone(),
              proxy,
              spec.info.entry_url,
            ));
          }
        }
      }
      picked
    };

    eprintln!("[smoke] found {} authenticated targets", targets.len());
    for (pid, uuid, alias, tz, proxy, entry_url) in targets {
      let Ok(url) = Url::parse(&entry_url) else { continue };
      let cookie_header = {
        #[cfg(target_os = "macos")]
        {
          let Ok(u) = Uuid::parse_str(&uuid) else { continue };
          platform::read_macos_cookies_for_url(app, u, url)
            .await
            .map(|(h, _)| h)
            .unwrap_or_default()
        }
        #[cfg(not(target_os = "macos"))]
        {
          String::new()
        }
      };
      eprintln!(
        "[smoke] testing {:?} '{}' cookie_len={} proxy={:?}",
        pid,
        alias,
        cookie_header.len(),
        proxy.as_ref().map(|u| u.as_str())
      );
      if pid.is_hark() {
        let sess = crate::protocol_hark::check_session(proxy.as_ref(), &cookie_header).await;
        eprintln!("[smoke] hark check_session => {:?}", sess);
        let reply = crate::protocol_hark::send_and_poll_reply(
          proxy.as_ref(),
          &cookie_header,
          tz.as_deref(),
          "请只回复两个字母：OK",
          &[],
          None,
          None,
        )
        .await;
        eprintln!("[smoke] hark send_and_poll_reply => {:?}", reply);
      } else if pid.is_cue() {
        let cookie_all = {
          #[cfg(target_os = "macos")]
          {
            let Ok(u) = Uuid::parse_str(&uuid) else { continue };
            platform::read_macos_cookie_specs_for_hosts(
              app,
              u,
              vec!["cue.im".into(), "manus.im".into(), "api.manus.im".into()],
            )
            .await
            .map(|specs| {
              specs
                .into_iter()
                .filter(|c| !c.name.trim().is_empty())
                .map(|c| format!("{}={}", c.name.trim(), c.value))
                .collect::<Vec<_>>()
                .join("; ")
            })
            .unwrap_or_default()
          }
          #[cfg(not(target_os = "macos"))]
          {
            cookie_header.clone()
          }
        };
        let sess = crate::protocol_cue::check_session(proxy.as_ref(), &cookie_all).await;
        eprintln!("[smoke] cue check_session => {:?}", sess);
        let reply = crate::protocol_cue::send_and_stream_reply(
          proxy.as_ref(),
          &cookie_all,
          tz.as_deref(),
          "请只回复两个字母：OK",
          None,
          None,
        )
        .await;
        eprintln!("[smoke] cue send_and_stream_reply => {:?}", reply);
      } else if pid.is_xiaodou() {
        let key_xd = AccountKey {
          provider_id: pid.clone(),
          uuid: uuid.clone(),
        };
        let cookie_all = self
          .read_xiaodou_cookie_header_for_key(app, &key_xd)
          .await
          .unwrap_or(cookie_header);
        let st = crate::protocol_xiaodou::fetch_account_status(proxy.as_ref(), &cookie_all).await;
        eprintln!("[smoke] xiaodou status => {:?}", st);
        let reply = crate::protocol_xiaodou::send_and_stream_reply(
          proxy.as_ref(),
          &cookie_all,
          "请只回复两个字母：OK",
          false,
          None,
        )
        .await;
        eprintln!("[smoke] xiaodou send_and_stream_reply => {:?}", reply);
      } else if pid.is_dot() {
        let dot_pdir = {
          let locked = self.inner.lock().await;
          locked.app_data_dir.join("profiles").join(&uuid)
        };
        let sess = crate::protocol_dot::resolve_session_info(&dot_pdir, proxy.as_ref(), &cookie_header).await;
        eprintln!("[smoke] dot resolve_session_info => {:?}", sess);
        let reply = crate::protocol_dot::send_and_stream_reply_with_profile(
          &dot_pdir,
          proxy.as_ref(),
          &cookie_header,
          "请只回复两个字母：OK",
          None,
          None,
        )
        .await;
        eprintln!("[smoke] dot send_and_stream_reply => {:?}", reply);
      } else {
        let auth = crate::protocol_muse::auth_check(proxy.as_ref(), &cookie_header).await;
        eprintln!("[smoke] muse auth_check => {:?}", auth);
        let reply = crate::protocol_muse::send_and_stream_reply(
          proxy.as_ref(),
          &cookie_header,
          "请只回复两个字母：OK",
          &[],
          None,
        )
        .await;
        eprintln!("[smoke] muse send_and_stream_reply => {:?}", reply);
      }
    }
    eprintln!("[smoke] done, exiting");
    app.exit(0);
  }

  #[allow(clippy::too_many_arguments)]
  async fn run_group_member_turn(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: &str,
    member_key: &AccountKey,
    msg_id: &str,
    user_msg_id: &str,
    raw_user_content: &str,
    stage_instruction: Option<&str>,
    fallback_stage_instruction: Option<&str>,
    attachment: Option<&GroupAttachment>,
    hop_depth: u8,
  ) -> Option<String> {
    let transport = {
      let locked = self.inner.lock().await;
      Self::resolve_member_transport_locked(&locked, member_key).await
    };

    let transport = match transport {
      Ok(t) => t,
      Err(err) => {
        self
          .update_group_message_state(
            app,
            group_id,
            msg_id,
            GroupReplyStatus::Error,
            None,
            Some(Some(err)),
            true,
          )
          .await;
        return None;
      }
    };

    match transport {
      ResolvedMemberTransport::WebView { .. } => {
        if member_key.provider_id.is_hark()
          || member_key.provider_id.is_muse()
          || member_key.provider_id.is_cue()
          || member_key.provider_id.is_xiaodou()
          || member_key.provider_id.is_dot()
        {
          if let Some(proto_res) = self
            .try_protocol_member_turn(
              app,
              group_id,
              member_key,
              msg_id,
              user_msg_id,
              raw_user_content,
              stage_instruction,
              fallback_stage_instruction,
              attachment,
              hop_depth,
            )
            .await
          {
            return proto_res;
          }
          if member_key.provider_id.is_cue() || member_key.provider_id.is_xiaodou() {
            let msg = if member_key.provider_id.is_cue() {
              "Cue 原生协议调用未能启动，请检查账号凭据后重试"
            } else {
              "小豆原生协议调用未能启动，请检查账号 Cookie 后重试"
            };
            self
              .update_group_message_state(
                app,
                group_id,
                msg_id,
                GroupReplyStatus::Error,
                None,
                Some(Some(msg.to_string())),
                true,
              )
              .await;
            return None;
          }
        }
        #[cfg(desktop)]
        {
          let member_lock = {
            let mut locked = self.inner.lock().await;
            *locked
              .in_flight_group_members
              .entry(member_key.clone())
              .or_insert(0) += 1;
            Self::apply_desktop_layout_locked(app, &locked);
            Arc::clone(
              locked
                .group_member_locks
                .entry(member_key.clone())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
            )
          };
          let _member_guard = member_lock.lock_owned().await;
          let reply = if let Ok(_permit) = Arc::clone(&self.group_worker_semaphore).acquire_owned().await {
            self
              .execute_webview_member_turn(
                app,
                group_id,
                member_key,
                msg_id,
                user_msg_id,
                raw_user_content,
                stage_instruction,
                fallback_stage_instruction,
                attachment,
                hop_depth,
              )
              .await
          } else {
            None
          };

          {
            let mut locked = self.inner.lock().await;
            if let Some(cnt) = locked.in_flight_group_members.get_mut(member_key) {
              *cnt = cnt.saturating_sub(1);
              if *cnt == 0 {
                locked.in_flight_group_members.remove(member_key);
              }
            }
            if let Some(entry) = locked.warm_pool.get_mut(member_key) {
              entry.last_used_ms = now_ms();
            }
            Self::apply_desktop_layout_locked(app, &locked);
          }
          reply
        }
        #[cfg(not(desktop))]
        {
          let _ = (fallback_stage_instruction, attachment);
          self
            .update_group_message_state(
              app,
              group_id,
              msg_id,
              GroupReplyStatus::Error,
              None,
              Some(Some("On mobile, only Hark / Muse direct protocol connections or OpenAI API members are supported. Please confirm the account is logged in and direct protocol is enabled".to_string())),
              true,
            )
            .await;
          None
        }
      }
      ResolvedMemberTransport::OpenAiApi { agent }
      | ResolvedMemberTransport::LocalCli { agent } => {
        self
          .execute_external_member_turn(
            app,
            group_id,
            member_key,
            &agent,
            msg_id,
            user_msg_id,
            raw_user_content,
            stage_instruction,
            hop_depth,
          )
          .await
      }
    }
  }

  #[allow(clippy::too_many_arguments)]
  async fn execute_external_member_turn(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: &str,
    member_key: &AccountKey,
    agent: &ExternalAgentRecord,
    msg_id: &str,
    user_msg_id: &str,
    raw_user_content: &str,
    stage_instruction: Option<&str>,
    hop_depth: u8,
  ) -> Option<String> {
    if !self
      .update_group_message_state(
        app,
        group_id,
        msg_id,
        GroupReplyStatus::Sending,
        None,
        Some(None),
        false,
      )
      .await
    {
      return None;
    }

    let Some((system_section, user_section, full_prompt, _fingerprint)) = self
      .build_turn_prompt_for_member(
        group_id,
        member_key,
        0,
        msg_id,
        user_msg_id,
        raw_user_content,
        stage_instruction,
        hop_depth,
      )
      .await
    else {
      return None;
    };

    if !self
      .update_group_message_state(
        app,
        group_id,
        msg_id,
        GroupReplyStatus::Streaming,
        None,
        Some(None),
        false,
      )
      .await
    {
      return None;
    }

    let (prog_tx, mut prog_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let mgr_prog = Arc::clone(self);
    let app_prog = app.clone();
    let gid_prog = group_id.to_string();
    let mid_prog = msg_id.to_string();
    let first_chunk_logged = Arc::new(AtomicBool::new(false));
    let first_chunk_flag = Arc::clone(&first_chunk_logged);
    let fwd_handle = tauri::async_runtime::spawn(async move {
      while let Some(partial) = prog_rx.recv().await {
        // Wasis v2.10: [a2a-relay] FIRST_CHUNK_RECEIVED marker.
        if !partial.trim().is_empty()
          && !first_chunk_flag.swap(true, Ordering::SeqCst)
        {
          eprintln!(
            "[a2a-relay] group={} turn={} FIRST_CHUNK_RECEIVED ts_ms={} chars={}",
            gid_prog,
            mid_prog,
            now_ms(),
            partial.chars().count()
          );
        }
        let _ = mgr_prog
          .update_group_message_state(
            &app_prog,
            &gid_prog,
            &mid_prog,
            GroupReplyStatus::Streaming,
            Some(partial),
            None,
            false,
          )
          .await;
      }
    });

    eprintln!(
      "[a2a-relay] group={} turn={} hop={} member={} TURN_DISPATCHED ts_ms={}",
      group_id,
      msg_id,
      hop_depth,
      member_key.uuid,
      now_ms()
    );

    let result = match agent.kind {
      ExternalAgentKind::OpenaiApi => {
        group_transport::execute_openai_api_turn(agent, &system_section, &user_section, |partial| {
          let _ = prog_tx.send(partial);
        })
        .await
      }
      ExternalAgentKind::LocalCli => {
        #[cfg(desktop)]
        {
          let _ = &full_prompt;
          group_transport::execute_local_cli_turn(agent, &full_prompt, |partial| {
            let _ = prog_tx.send(partial);
          })
          .await
        }
        #[cfg(not(desktop))]
        {
          let _ = &full_prompt;
          Err("Local CLI members are not supported on mobile yet".to_string())
        }
      }
    };

    drop(prog_tx);
    let _ = fwd_handle.await;

    match result {
      Ok(final_text) => {
        let ext_media = crate::protocol_client::extract_markdown_media(&final_text);
        if !ext_media.is_empty() {
          self
            .update_group_message_media(app, group_id, msg_id, ext_media)
            .await;
        }
        // Wasis v2.10: turn completion goes through the atomic
        // finish_agent_turn gate.
        let committed = self
          .finish_agent_turn(app, group_id, msg_id, &final_text)
          .await;
        Some(committed.unwrap_or(final_text))
      }
      Err(err_msg) => {
        self
          .update_group_message_state(
            app,
            group_id,
            msg_id,
            GroupReplyStatus::Error,
            None,
            Some(Some(err_msg)),
            true,
          )
          .await;
        None
      }
    }
  }

  #[cfg(desktop)]
  async fn wake_and_settle_group_webview(wv: &tauri::Webview) {
    let wake_js = r#"(() => {
      try {
        window.dispatchEvent(new Event('focus'));
        document.dispatchEvent(new Event('visibilitychange'));
        window.dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }));
        const txt = (document.body && document.body.innerText) || '';
        const connecting = /(?:正在连接|连接中|Connecting|Reconnecting|离线|重连中)/i.test(txt.slice(0, 600));
        return JSON.stringify({ connecting });
      } catch (_) {
        return JSON.stringify({ connecting: false });
      }
    })()"#;
    let first = Self::eval_json_callback(wv, wake_js).await;
    tokio::time::sleep(std::time::Duration::from_millis(380)).await;
    if first
      .and_then(|v| v.get("connecting").and_then(|b| b.as_bool()))
      .unwrap_or(false)
    {
      for _ in 0..7 {
        tokio::time::sleep(std::time::Duration::from_millis(450)).await;
        let still = Self::eval_json_callback(wv, wake_js)
          .await
          .and_then(|v| v.get("connecting").and_then(|b| b.as_bool()))
          .unwrap_or(false);
        if !still {
          break;
        }
      }
    }
  }

  #[cfg(desktop)]
  async fn discard_hung_group_webview(&self, app: &AppHandle, group_id: &str, key: &AccountKey) {
    let mut locked = self.inner.lock().await;
    locked
      .group_context_synced
      .remove(&(group_id.to_string(), key.clone()));
    if locked.active_slot.as_ref().map(|s| &s.account_key) != Some(key) {
      if let Some(entry) = locked.warm_pool.remove(key) {
        Self::close_warm_entry(app, entry);
      }
    }
  }

  #[cfg(desktop)]
  async fn try_attach_file_in_webview(
    wv: &tauri::Webview,
    adapter: &SiteAdapterConfig,
    attachment: &GroupAttachment,
  ) -> bool {
    let attach_js = build_group_attach_file_js(adapter, attachment);
    let dispatched = Self::eval_json_callback(wv, &attach_js)
      .await
      .and_then(|v| v.get("dispatched").and_then(|b| b.as_bool()))
      .unwrap_or(false);
    if !dispatched {
      return false;
    }
    let check_js = build_group_check_attached_js(adapter, &attachment.filename);
    for _ in 0..6 {
      tokio::time::sleep(std::time::Duration::from_millis(400)).await;
      if Self::eval_json_callback(wv, &check_js)
        .await
        .and_then(|v| v.get("ready").and_then(|b| b.as_bool()))
        .unwrap_or(false)
      {
        return true;
      }
    }
    false
  }

  #[cfg(desktop)]
  async fn extract_hark_expanded_card_if_needed(
    &self,
    wv: &tauri::Webview,
    preview_text: &str,
  ) -> String {
    let click_js = build_hark_click_preview_card_js(preview_text);
    let Some(click_res) = Self::eval_json_callback(wv, &click_js).await else {
      return preview_text.to_string();
    };
    if !click_res
      .get("clicked")
      .and_then(|v| v.as_bool())
      .unwrap_or(false)
    {
      return preview_text.to_string();
    }

    let intro_prefix = click_res
      .get("introPrefix")
      .and_then(|v| v.as_str())
      .unwrap_or("")
      .trim()
      .to_string();
    let card_preview = click_res
      .get("cardPreview")
      .and_then(|v| v.as_str())
      .unwrap_or(preview_text)
      .trim()
      .to_string();

    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    let read_js = build_hark_read_expanded_js(&card_preview);
    let mut best_expanded = String::new();
    let mut stable_hits = 0usize;
    for _ in 0..8 {
      if let Some(res) = Self::eval_json_callback(wv, &read_js).await {
        let cur = res
          .get("text")
          .and_then(|v| v.as_str())
          .map(Self::clean_extracted_reply_text)
          .unwrap_or_default();
        if cur.chars().count() > card_preview.chars().count() + 24 {
          if cur == best_expanded {
            stable_hits += 1;
            if stable_hits >= 1 {
              break;
            }
          } else {
            best_expanded = cur;
            stable_hits = 0;
          }
        }
      }
      tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    }

    let _ = Self::eval_json_callback(wv, &build_hark_close_expanded_js()).await;
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;

    if best_expanded.chars().count() <= card_preview.chars().count() + 24 {
      return preview_text.to_string();
    }
    if intro_prefix.is_empty() {
      best_expanded
    } else if best_expanded.starts_with(&intro_prefix) {
      best_expanded
    } else {
      format!("{intro_prefix}\n\n{best_expanded}")
    }
  }

  #[cfg(desktop)]
  #[allow(clippy::too_many_arguments)]
  async fn execute_webview_member_turn(
    self: &Arc<Self>,
    app: &AppHandle,
    group_id: &str,
    member_key: &AccountKey,
    msg_id: &str,
    user_msg_id: &str,
    raw_user_content: &str,
    stage_instruction: Option<&str>,
    fallback_stage_instruction: Option<&str>,
    attachment: Option<&GroupAttachment>,
    hop_depth: u8,
  ) -> Option<String> {
    if !self
      .update_group_message_state(
        app,
        group_id,
        msg_id,
        GroupReplyStatus::Sending,
        None,
        Some(None),
        false,
      )
      .await
    {
      return None;
    }

    let (mut wv, mut view_instance_id) =
      match self.ensure_group_member_webview_ready(app, member_key).await {
        Ok(pair) => pair,
        Err(err) => {
          self
            .update_group_message_state(
              app,
              group_id,
              msg_id,
              GroupReplyStatus::Error,
              Some(String::new()),
              Some(Some(err)),
              true,
            )
            .await;
          return None;
        }
      };

    self
      .prepare_group_member_thread(group_id, member_key, &wv)
      .await;

    // Wasis v2.10: TURN_DISPATCHED is logged once, at the first
    // successful prompt send (a reload retry re-sends the same turn).
    let mut turn_dispatched_logged = false;
    for retry_round in 0..2usize {
      Self::wake_and_settle_group_webview(&wv).await;

      let Some((_, _, prompt_text, fingerprint)) = self
        .build_turn_prompt_for_member(
          group_id,
          member_key,
          view_instance_id,
          msg_id,
          user_msg_id,
          raw_user_content,
          stage_instruction,
          hop_depth,
        )
        .await
      else {
        return None;
      };

      let (adapter, pre_send_norm) = {
        let locked = self.inner.lock().await;
        let app_data_dir = locked.app_data_dir.clone();
        let url_opt = wv.url().ok();
        let host = url_opt
          .as_ref()
          .and_then(|u| u.host_str())
          .unwrap_or("")
          .to_string();
        let pre = url_opt.as_ref().map(Self::normalize_url_for_thread);
        (
          site_adapters::resolve_adapter_for_host(&app_data_dir, &host),
          pre,
        )
      };

      let mut effective_stage_instruction = stage_instruction;
      let mut effective_prompt_text = prompt_text;
      if let Some(att) = attachment {
        let attached_ok = Self::try_attach_file_in_webview(&wv, &adapter, att).await;
        if !attached_ok {
          if let Some(fb_stage) = fallback_stage_instruction {
            effective_stage_instruction = Some(fb_stage);
            if let Some((_, _, fb_prompt, _)) = self
              .build_turn_prompt_for_member(
                group_id,
                member_key,
                view_instance_id,
                msg_id,
                user_msg_id,
                raw_user_content,
                effective_stage_instruction,
                hop_depth,
              )
              .await
            {
              effective_prompt_text = fb_prompt;
            }
          }
        }
      }

      let mut send_js = build_group_send_js(&adapter, msg_id, &effective_prompt_text);
      let mut send_res_opt = None;
      let mut send_eval_misses = 0usize;
      let mut recovered_dead_wv = false;
      for attempt in 0..24 {
        let send_res = match Self::eval_json_callback(&wv, &send_js).await {
          Some(v) => {
            send_eval_misses = 0;
            v
          }
          None => {
            send_eval_misses += 1;
            if !recovered_dead_wv && (app.get_webview(wv.label()).is_none() || send_eval_misses >= 4)
            {
              recovered_dead_wv = true;
              send_eval_misses = 0;
              self
                .discard_hung_group_webview(app, group_id, member_key)
                .await;
              if let Ok((new_wv, new_vid)) =
                self.ensure_group_member_webview_ready(app, member_key).await
              {
                wv = new_wv;
                view_instance_id = new_vid;
                Self::wake_and_settle_group_webview(&wv).await;
                if let Some((_, _, rebuilt, _)) = self
                  .build_turn_prompt_for_member(
                    group_id,
                    member_key,
                    view_instance_id,
                    msg_id,
                    user_msg_id,
                    raw_user_content,
                    effective_stage_instruction,
                    hop_depth,
                  )
                  .await
                {
                  send_js = build_group_send_js(&adapter, msg_id, &rebuilt);
                }
                continue;
              }
            }
            if app.get_webview(wv.label()).is_none() || send_eval_misses >= 6 || attempt == 23 {
              self
                .update_group_message_state(
                  app,
                  group_id,
                  msg_id,
                  GroupReplyStatus::Error,
                  Some(String::new()),
                  Some(Some("Could not inject the message script into this account's page".to_string())),
                  true,
                )
                .await;
              return None;
            }
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            continue;
          }
        };
        let ok = send_res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
        let status_str = send_res.get("status").and_then(|v| v.as_str()).unwrap_or("error");
        if ok || status_str != "no_composer" || attempt == 23 {
          send_res_opt = Some(send_res);
          break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
      }
      let send_res = send_res_opt?;

      if !send_res.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        let status_str = send_res.get("status").and_then(|v| v.as_str()).unwrap_or("error");
        let err_msg = send_res
          .get("error")
          .and_then(|v| v.as_str())
          .unwrap_or("Failed to send the message to this account")
          .to_string();
        let final_status = if status_str == "logged_out" || status_str == "needs_auth" {
          self
            .apply_logged_out_state(app, member_key.clone(), view_instance_id)
            .await;
          GroupReplyStatus::NeedsAuth
        } else if status_str == "page_error" {
          self
            .apply_page_error_state(app, member_key.clone(), view_instance_id, err_msg.clone())
            .await;
          GroupReplyStatus::Error
        } else {
          GroupReplyStatus::Error
        };
        self
          .update_group_message_state(
            app,
            group_id,
            msg_id,
            final_status,
            Some(String::new()),
            Some(Some(err_msg)),
            true,
          )
          .await;
        return None;
      }

      if !turn_dispatched_logged {
        turn_dispatched_logged = true;
        eprintln!(
          "[a2a-relay] group={} turn={} hop={} member={} TURN_DISPATCHED ts_ms={}",
          group_id,
          msg_id,
          hop_depth,
          member_key.uuid,
          now_ms()
        );
      }

      {
        let mut locked = self.inner.lock().await;
        locked.group_context_synced.insert(
          (group_id.to_string(), member_key.clone()),
          (view_instance_id, fingerprint),
        );
      }

      if !self
        .update_group_message_state(
          app,
          group_id,
          msg_id,
          GroupReplyStatus::Streaming,
          Some(String::new()),
          Some(None),
          false,
        )
        .await
      {
        return None;
      }

      let poll_js = build_group_poll_js(&adapter, msg_id);
      let mut last_pushed_text = String::new();
      let mut last_pushed_at_ms = 0u64;
      let mut last_pushed_is_transient = false;
      let mut poll_eval_misses = 0usize;
      let mut trigger_reload_retry = false;
      for _ in 0..420 {
        tokio::time::sleep(std::time::Duration::from_millis(450)).await;
        let res = match Self::eval_json_callback(&wv, &poll_js).await {
          Some(v) => {
            poll_eval_misses = 0;
            v
          }
          None => {
            poll_eval_misses += 1;
            if app.get_webview(wv.label()).is_some() && poll_eval_misses < 6 {
              continue;
            }
            if retry_round == 0 && last_pushed_text.is_empty() {
              trigger_reload_retry = true;
              break;
            }
            self
              .update_group_message_state(
                app,
                group_id,
                msg_id,
                GroupReplyStatus::Error,
                Some(if last_pushed_is_transient {
                  String::new()
                } else {
                  last_pushed_text
                }),
                Some(Some("The page view was closed or refreshed; the connection was interrupted".to_string())),
                true,
              )
              .await;
            return None;
          }
        };

        let state = res.get("state").and_then(|v| v.as_str()).unwrap_or("streaming");
        let is_transient = res.get("transient").and_then(|v| v.as_bool()).unwrap_or(false);
        let raw_text = res
          .get("text")
          .and_then(|v| v.as_str())
          .unwrap_or("")
          .trim()
          .to_string();
        let text = if is_transient {
          raw_text
        } else {
          Self::clean_extracted_reply_text(&raw_text)
        };
        let err_opt = res
          .get("error")
          .and_then(|v| v.as_str())
          .map(|s| s.trim().to_string())
          .filter(|s| !s.is_empty());

        match state {
          "stalled_retry" if retry_round == 0 => {
            trigger_reload_retry = true;
            break;
          }
          "stalled_retry" => {
            self
              .update_group_message_state(
                app,
                group_id,
                msg_id,
                GroupReplyStatus::Error,
                Some(String::new()),
                Some(Some("The message is still sending and has not been sent yet. Please switch to that account's page to check the network and retry".to_string())),
                true,
              )
              .await;
            return None;
          }
          "done" => {
            let mut final_text = if !text.is_empty() {
              text
            } else if !last_pushed_is_transient {
              last_pushed_text
            } else {
              String::new()
            };
            if adapter.id == "hark" && !final_text.trim().is_empty() {
              final_text = self.extract_hark_expanded_card_if_needed(&wv, &final_text).await;
            }
            // Wasis v2.10: the poll JS reports done only once the DOM text
            // is stable (Stop button gone + stability threshold), so the
            // time since the last pushed chunk is the stabilized span.
            if last_pushed_at_ms > 0 {
              eprintln!(
                "[a2a-relay] group={} turn={} TEXT_STABILIZED ts_ms={} stable_ms={} chars={}",
                group_id,
                msg_id,
                now_ms(),
                now_ms().saturating_sub(last_pushed_at_ms),
                final_text.chars().count()
              );
            }
            // Wasis v2.10: turn completion goes through the atomic
            // finish_agent_turn gate.
            let committed = self
              .finish_agent_turn(app, group_id, msg_id, &final_text)
              .await;
            self
              .persist_group_thread_binding(
                app,
                group_id,
                member_key,
                pre_send_norm.as_deref(),
                &wv,
                &adapter,
              )
              .await;
            return Some(committed.unwrap_or(final_text));
          }
          "needs_auth" => {
            let final_text = if !text.is_empty() {
              text
            } else if !last_pushed_is_transient {
              last_pushed_text
            } else {
              String::new()
            };
            self
              .update_group_message_state(
                app,
                group_id,
                msg_id,
                GroupReplyStatus::NeedsAuth,
                Some(final_text),
                Some(Some(
                  err_opt.unwrap_or_else(|| "An authorization confirmation dialog was detected. Please go to that account's page and click Allow".to_string()),
                )),
                true,
              )
              .await;
            return None;
          }
          "error" => {
            let final_text = if !text.is_empty() {
              text
            } else if !last_pushed_is_transient {
              last_pushed_text
            } else {
              String::new()
            };
            self
              .update_group_message_state(
                app,
                group_id,
                msg_id,
                GroupReplyStatus::Error,
                Some(final_text),
                Some(Some(err_opt.unwrap_or_else(|| "Failed to generate a reply".to_string()))),
                true,
              )
              .await;
            return None;
          }
          _ => {
            if !is_transient && !text.is_empty() && text != last_pushed_text {
              // Wasis v2.10: [a2a-relay] FIRST_CHUNK_RECEIVED marker.
              // This branch already compares the polled DOM text against
              // the last pushed text (item 2): a growing reply updates
              // the stored message on the next 450 ms poll cycle.
              if last_pushed_text.is_empty() {
                eprintln!(
                  "[a2a-relay] group={} turn={} FIRST_CHUNK_RECEIVED ts_ms={} chars={}",
                  group_id,
                  msg_id,
                  now_ms(),
                  text.chars().count()
                );
              }
              last_pushed_text = text.clone();
              last_pushed_at_ms = now_ms();
              last_pushed_is_transient = false;
              if !self
                .update_group_message_state(
                  app,
                  group_id,
                  msg_id,
                  GroupReplyStatus::Streaming,
                  Some(text),
                  None,
                  false,
                )
                .await
              {
                return None;
              }
            }
          }
        }
      }

      if trigger_reload_retry {
        {
          let mut locked = self.inner.lock().await;
          locked
            .group_context_synced
            .remove(&(group_id.to_string(), member_key.clone()));
        }
        let _ = self
          .update_group_message_state(
            app,
            group_id,
            msg_id,
            GroupReplyStatus::Sending,
            Some(String::new()),
            Some(None),
            false,
          )
          .await;
        if app.get_webview(wv.label()).is_some() {
          let _ = wv.eval("window.location.reload()");
          Self::wait_webview_settled(&wv, 18).await;
          tokio::time::sleep(std::time::Duration::from_millis(900)).await;
        } else {
          self
            .discard_hung_group_webview(app, group_id, member_key)
            .await;
          if let Ok((new_wv, new_vid)) =
            self.ensure_group_member_webview_ready(app, member_key).await
          {
            wv = new_wv;
            view_instance_id = new_vid;
          } else {
            break;
          }
        }
        continue;
      }

      if !last_pushed_text.is_empty() && !last_pushed_is_transient {
        let final_text = if adapter.id == "hark" {
          self
            .extract_hark_expanded_card_if_needed(&wv, &last_pushed_text)
            .await
        } else {
          last_pushed_text
        };
        // Wasis v2.10: turn completion goes through the atomic
        // finish_agent_turn gate.
        let committed = self
          .finish_agent_turn(app, group_id, msg_id, &final_text)
          .await;
        self
          .persist_group_thread_binding(
            app,
            group_id,
            member_key,
            pre_send_norm.as_deref(),
            &wv,
            &adapter,
          )
          .await;
        return Some(committed.unwrap_or(final_text));
      }
      break;
    }

    self
      .update_group_message_state(
        app,
        group_id,
        msg_id,
        GroupReplyStatus::Error,
        Some(String::new()),
        Some(Some("Timed out waiting for a reply. Please switch to that account's page to check the details".to_string())),
        true,
      )
      .await;
    None
  }

  /// Effective A2A hop cap for a group: free-chat groups may relay up to 10
  /// hops, otherwise the group's configured 1..=3 limit applies.
  fn effective_relay_cap(group: &GroupChatRecord) -> u8 {
    if group.free_chat {
      10
    } else {
      group.max_relay_hops.clamp(1, 3)
    }
  }

  #[cfg_attr(not(desktop), allow(dead_code))]
  fn select_a2a_relay_targets(
    reply_text: &str,
    speaker: &AccountKey,
    eligible_members: &[(AccountKey, String)],
    visited: &[AccountKey],
    max_per_hop: usize,
  ) -> Vec<AccountKey> {
    let (mention_all, mentioned) = Self::parse_at_mentions(reply_text, eligible_members);
    // Relay-by-default: explicitly @mentioned members go first (or everyone on
    // @all / @全体成员), then fill remaining slots with every other
    // not-yet-visited eligible member. Previously a reply with no @mention
    // produced zero targets, so the chain never continued unless a model
    // happened to @mention another account.
    let mut targets: Vec<AccountKey> = Vec::new();
    let first: Vec<AccountKey> = if mention_all {
      eligible_members.iter().map(|(k, _)| k.clone()).collect()
    } else {
      mentioned
    };
    for k in first.iter().chain(eligible_members.iter().map(|(k, _)| k)) {
      if k != speaker && !visited.contains(k) && !targets.contains(k) {
        targets.push(k.clone());
      }
      if targets.len() >= max_per_hop {
        break;
      }
    }
    targets
  }

  async fn run_group_review_pipeline(
    self: Arc<Self>,
    app: AppHandle,
    group_id: String,
    user_msg_id: String,
    raw_user_content: String,
    jobs: Vec<(usize, AccountKey, String, Option<String>, Option<ProviderId>)>,
  ) {
    let mut completed: Vec<(String, String)> = Vec::new();
    for (pos, (idx, member_key, msg_id, stage_label, auto_ch)) in jobs.iter().enumerate() {
      let is_hark = member_key.provider_id.is_hark();
      let is_external = member_key.provider_id.is_external();
      let (stage_inst, fallback_stage_inst, attachment) = if *idx == 0 {
        let s = if is_hark {
          "Please provide a clear and complete initial plan for the [Current Question], with key supporting reasons. Output the full content directly in your reply body — do not omit anything.".to_string()
        } else {
          "Please provide a clear and complete initial plan for the [Current Question], with key supporting reasons.".to_string()
        };
        (s, None, None)
      } else {
        let full_prev_summary = completed
          .iter()
          .enumerate()
          .map(|(i, (speaker, text))| {
            let clean_label = if is_hark {
              format!("Draft Points {}", i + 1)
            } else if speaker.contains('@') {
              format!("Stage {} Draft", i + 1)
            } else {
              format!("Previous Draft ({speaker})")
            };
            format!("### {clean_label}\n{}", text.trim())
          })
          .collect::<Vec<_>>()
          .join("\n\n");

        let format_with_body = |body: &str| -> String {
          if is_hark {
            if stage_label.as_deref() == Some("Final Summary") {
              format!(
                "Please combine the following draft plan and revision suggestions and organize them into a final, directly actionable complete conclusion. Output the full content directly in your reply body — do not omit anything:\n{body}"
              )
            } else {
              format!(
                "The following is a draft plan that needs improvement. Please directly point out its gaps, boundary risks, and omissions, and give specific revision suggestions. Output the full content directly in your reply body — do not omit anything:\n{body}"
              )
            }
          } else if stage_label.as_deref() == Some("Final Summary") {
            format!("Please combine the following draft and review comments and integrate them into a final, directly actionable complete conclusion:\n{body}")
          } else {
            format!("Please check the following draft for gaps, boundary risks, and omissions, and give specific revision suggestions:\n{body}")
          }
        };

        let char_count = full_prev_summary.chars().count();
        if is_external || char_count <= REVIEW_INLINE_CHAR_LIMIT {
          (format_with_body(&full_prev_summary), None, None)
        } else {
          let filename = format!("review-stage-{pos}.md");
          let attachment_note = if is_hark {
            if stage_label.as_deref() == Some("Final Summary") {
              format!(
                "Please read the attached `{filename}` document in full (it contains the earlier plan and revision suggestions) and organize a final, directly actionable complete conclusion. Output the full content directly in your reply body — do not omit anything."
              )
            } else {
              format!(
                "Please read the attached `{filename}` document in full (it contains the draft plan to improve) and directly point out its gaps, boundary risks, and omissions, and give specific revision suggestions. Output the full content directly in your reply body — do not omit anything."
              )
            }
          } else if stage_label.as_deref() == Some("Final Summary") {
            format!(
              "Please read the attached `{filename}` in full for the draft and review comments, and integrate them into a final, directly actionable complete conclusion."
            )
          } else {
            format!(
              "Please read the attached `{filename}` in full for the earlier plan, and check it for gaps, boundary risks, and omissions, and give specific revision suggestions."
            )
          };
          let truncated_body: String = full_prev_summary
            .chars()
            .take(REVIEW_FALLBACK_CHAR_LIMIT)
            .collect();
          let fallback_body = if char_count > REVIEW_FALLBACK_CHAR_LIMIT {
            format!("{truncated_body}\n...(remaining overlong content omitted)")
          } else {
            truncated_body
          };
          (
            attachment_note,
            Some(format_with_body(&fallback_body)),
            Some(GroupAttachment {
              filename,
              mime_type: "text/markdown".to_string(),
              content: full_prev_summary,
            }),
          )
        }
      };

      let reply_opt = self
        .run_group_member_turn_with_failover(
          &app,
          &group_id,
          member_key,
          msg_id,
          &user_msg_id,
          &raw_user_content,
          Some(&stage_inst),
          fallback_stage_inst.as_deref(),
          attachment.as_ref(),
          0,
          auto_ch.as_ref(),
        )
        .await;

      if let Some((actual_key, reply_text)) = reply_opt {
        let alias = {
          let locked = self.inner.lock().await;
          Self::resolve_member_alias_locked(&locked, &actual_key)
            .unwrap_or_else(|| actual_key.uuid.chars().take(6).collect())
        };
        completed.push((alias, reply_text));
      } else {
        for (_, _, rem_msg_id, _, _) in &jobs[pos + 1..] {
          self
            .update_group_message_state(
              &app,
              &group_id,
              rem_msg_id,
              GroupReplyStatus::Error,
              None,
              Some(Some("A previous review stage did not complete; the remaining stages have been aborted".to_string())),
              true,
            )
            .await;
        }
        break;
      }
    }
  }

  #[allow(clippy::too_many_arguments)]
  fn run_group_a2a_chain(
    self: Arc<Self>,
    app: AppHandle,
    group_id: String,
    member_key: AccountKey,
    msg_id: String,
    user_msg_id: String,
    raw_user_content: String,
    hop_depth: u8,
    visited: Vec<AccountKey>,
  ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
    Box::pin(async move {
      // In-flight guard: the same (group, user message, hop) must never run
      // two chains at once. A double dispatch used to deliver the same relay
      // prompt two or three times within seconds and store the same reply
      // under several message ids, which then piled up in [Previous Context].
      let chain_key = (group_id.clone(), user_msg_id.clone(), hop_depth);
      let already_running = {
        let mut locked = self.inner.lock().await;
        !locked.in_flight_a2a_chains.insert(chain_key.clone())
      };
      if already_running {
        return;
      }
      Arc::clone(&self)
        .run_group_a2a_chain_inner(
          app,
          group_id,
          member_key,
          msg_id,
          user_msg_id,
          raw_user_content,
          hop_depth,
          visited,
        )
        .await;
      let mut locked = self.inner.lock().await;
      locked.in_flight_a2a_chains.remove(&chain_key);
    })
  }

  #[allow(clippy::too_many_arguments)]
  fn run_group_a2a_chain_inner(
    self: Arc<Self>,
    app: AppHandle,
    group_id: String,
    member_key: AccountKey,
    msg_id: String,
    user_msg_id: String,
    raw_user_content: String,
    hop_depth: u8,
    visited: Vec<AccountKey>,
  ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
    Box::pin(async move {
    // Stop flag (set by stop_group_chain): terminate immediately and consume
    // the flag so a later chain is not affected.
    {
      let mut locked = self.inner.lock().await;
      if locked.stopped_group_chains.remove(&group_id) {
        return;
      }
    }
    let stage_hint = if hop_depth > 0 {
      Some(format!("A2A Relay Hop {hop_depth}"))
    } else {
      None
    };
    let auto_ch = if hop_depth == 0 {
      let locked = self.inner.lock().await;
      locked
        .store
        .group_chats
        .iter()
        .find(|g| g.id == group_id)
        .and_then(|g| g.messages.iter().find(|m| m.id == msg_id))
        .and_then(|m| m.auto_routed_channel.as_deref())
        .and_then(ProviderId::parse)
    } else {
      None
    };
    // P1 (v2.5): log each relay turn's outcome so "not selected" can be
    // told apart from "selected but failed".
    eprintln!(
      "[a2a-relay] group={} hop={} member={} turn_started",
      group_id, hop_depth, member_key.uuid
    );
    let Some((actual_key, reply_text)) = self
      .run_group_member_turn_with_failover(
        &app,
        &group_id,
        &member_key,
        &msg_id,
        &user_msg_id,
        &raw_user_content,
        stage_hint.as_deref(),
        None,
        None,
        hop_depth,
        auto_ch.as_ref(),
      )
      .await
    else {
      eprintln!(
        "[a2a-relay] group={} hop={} member={} turn_failed",
        group_id, hop_depth, member_key.uuid
      );
      return;
    };

    if reply_text.trim().is_empty() {
      eprintln!(
        "[a2a-relay] group={} hop={} member={} turn_no_reply",
        group_id, hop_depth, actual_key.uuid
      );
      return;
    }
    eprintln!(
      "[a2a-relay] group={} hop={} member={} turn_succeeded reply_chars={}",
      group_id,
      hop_depth,
      actual_key.uuid,
      reply_text.chars().count()
    );

    let mut active_visited = visited;
    if !active_visited.contains(&actual_key) {
      active_visited.push(actual_key.clone());
    }

    let next_hops = {
      let mut locked = self.inner.lock().await;
      let Some(g_idx) = locked
        .store
        .group_chats
        .iter()
        .position(|g| g.id == group_id)
      else {
        return;
      };
      if locked.store.group_chats[g_idx].workflow_mode != GroupWorkflowMode::A2aRelay
        || hop_depth >= Self::effective_relay_cap(&locked.store.group_chats[g_idx])
      {
        return;
      }
      // P0 (v2.5): the A2A relay uses the SAME eligibility definition as
      // the manual / @mention path (collect_group_eligible_members_locked):
      // logged-out, provider-disabled, and page-error members are
      // excluded, but a stale cookie_expires_at_ms alone no longer drops
      // a member silently. A truly-expired account may now become a
      // candidate and fail visibly at the native request instead.
      let eligible_members: Vec<(AccountKey, String)> =
        Self::collect_group_eligible_members_locked(&locked, g_idx);
      let speaker_alias = Self::resolve_member_alias_locked(&locked, &actual_key)
        .unwrap_or_else(|| actual_key.uuid.chars().take(6).collect());
      // P1 (v2.5): log the candidate set plus the reason every other
      // member was excluded, so "not selected" can be told apart from
      // "selected but failed".
      let rejected = Self::group_member_eligibility_rejections_locked(&locked, g_idx);
      eprintln!(
        "[a2a-relay] group={} hop={} speaker={} candidates={:?} visited={:?} rejected={:?}",
        group_id,
        hop_depth,
        speaker_alias,
        eligible_members
          .iter()
          .map(|(_, alias)| alias.clone())
          .collect::<Vec<_>>(),
        active_visited
          .iter()
          .map(|k| k.uuid.clone())
          .collect::<Vec<_>>(),
        rejected
      );

      // Strictly linear chain: at most one relay target per hop, so no member
      // can answer twice in one round. In free-chat mode, once every member
      // has spoken, start a new round with only the current speaker marked
      // visited so the conversation can continue up to the free-chat cap.
      let (next_targets, next_visited) = {
        let first = Self::select_a2a_relay_targets(
          &reply_text,
          &actual_key,
          &eligible_members,
          &active_visited,
          1,
        );
        if !first.is_empty() {
          let mut v = active_visited.clone();
          for k in &first {
            if !v.contains(k) {
              v.push(k.clone());
            }
          }
          (first, v)
        } else if locked.store.group_chats[g_idx].free_chat {
          let reset_visited = vec![actual_key.clone()];
          let second = Self::select_a2a_relay_targets(
            &reply_text,
            &actual_key,
            &eligible_members,
            &reset_visited,
            1,
          );
          let mut v = reset_visited;
          for k in &second {
            if !v.contains(k) {
              v.push(k.clone());
            }
          }
          (second, v)
        } else {
          (Vec::new(), active_visited.clone())
        }
      };
      // P1 (v2.5): log what the relay selected and why, so "not
      // selected" can be told apart from "selected but failed".
      {
        let (mention_all, mentioned) = Self::parse_at_mentions(&reply_text, &eligible_members);
        let reason = if mention_all {
          "mention_all"
        } else if next_targets.iter().any(|k| mentioned.contains(k)) {
          "mention"
        } else {
          "order-fallback"
        };
        eprintln!(
          "[a2a-relay] group={} hop={} speaker={} targets={:?} reason={} max_per_hop={}",
          group_id,
          hop_depth,
          speaker_alias,
          next_targets
            .iter()
            .map(|k| k.uuid.clone())
            .collect::<Vec<_>>(),
          reason,
          1
        );
      }
      if next_targets.is_empty() {
        return;
      }

      let next_hop = hop_depth + 1;
      let stage_label = format!("A2A Relay #{next_hop}");

      let ts = now_ms();
      // Full reply relay: pass up to 4000 chars so the next member sees the
      // whole previous answer, not just a 600-char snippet.
      let snippet: String = reply_text.trim().chars().take(4000).collect();
      let relay_prompt = format!(
        "Please relay-respond to the previous hop's collaboration result from 「{speaker_alias}」:\n{snippet}"
      );
      let mut spawned = Vec::with_capacity(next_targets.len());
      for (offset, target_key) in next_targets.into_iter().enumerate() {
        let alias = Self::resolve_member_alias_locked(&locked, &target_key)
          .unwrap_or_else(|| target_key.uuid.chars().take(6).collect());
        let reply_msg_id = Uuid::new_v4().hyphenated().to_string();
        locked.store.group_chats[g_idx].messages.push(GroupChatMessage {
          id: reply_msg_id.clone(),
          role: "assistant".to_string(),
          sender: Some(target_key.clone()),
          sender_name: alias,
          content: String::new(),
          created_at_ms: ts + (offset as u64) + 1,
          status: GroupReplyStatus::Queued,
          targets: Vec::new(),
          error: None,
          stage_label: Some(stage_label.clone()),
          hop_depth: next_hop,
          auto_routed_channel: None,
          media: Vec::new(),
          pending_approval: None,
          remote_id: None,
        });
        spawned.push((target_key, reply_msg_id, relay_prompt.clone(), next_visited.clone()));
      }
      if save_store_atomic(&locked.store_path, &locked.store).is_err() {
        return;
      }
      let snap = Self::snapshot_from_locked(&locked);
      Some((snap, spawned, next_hop))
    };

    if let Some((snap, spawned, next_hop)) = next_hops {
      self.emit_snapshot(&app, &snap);
      for (target_key, new_msg_id, relay_prompt, next_visited) in spawned {
        let mgr = Arc::clone(&self);
        let app_h = app.clone();
        let gid = group_id.clone();
        let uid = user_msg_id.clone();
        tauri::async_runtime::spawn(mgr.run_group_a2a_chain(
          app_h,
          gid,
          target_key,
          new_msg_id,
          uid,
          relay_prompt,
          next_hop,
          next_visited,
        ));
      }
    }
    })
  }
}

#[cfg(desktop)]
struct DesktopProbeResult {
  is_auth: bool,
  logged_out: bool,
  stale_session: bool,
  page_error: String,
  page_diag: String,
  typed: String,
  email: String,
  display_name: String,
  avatar: String,
  quota_text: String,
  quota_pct: Option<u8>,
  quota_detail: Option<QuotaDetail>,
  pending_hotkey: Option<u8>,
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::storage::save_store_atomic;

  fn make_test_account(provider_id: ProviderId, uuid: &str, alias: &str) -> AccountRecord {
    AccountRecord {
      provider_id,
      uuid: uuid.to_string(),
      alias: alias.to_string(),
      created_at_ms: 1,
      auto_alias: false,
      proxy_url: None,
      proxy_via_relay: false,
      proxy_pool_id: None,
      proxy_pool_node_id: None,
      timezone: None,
      avatar_url: None,
      quota_text: None,
      quota_percent: None,
      quota_detail: None,
      auth_state: AuthState::Unknown,
      cookie_expires_at_ms: None,
      cookie_session_only: false,
      lightweight_chat: false,
      cue_agents: Vec::new(),
      active_cue_agent_uid: None,
    }
  }

  #[tokio::test]
  async fn reorder_accounts_updates_only_target_provider_and_validates() {
    let temp_dir = std::env::temp_dir().join(format!("maam-reorder-test-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let store_path = temp_dir.join("accounts.json");

    let m1 = "00000000-0000-4000-8000-000000000001";
    let h1 = "00000000-0000-4000-8000-000000000002";
    let m2 = "00000000-0000-4000-8000-000000000003";
    let m3 = "00000000-0000-4000-8000-000000000004";
    let h2 = "00000000-0000-4000-8000-000000000005";

    let initial = AccountsStoreFile {
      version: crate::storage::STORE_VERSION,
      accounts: vec![
        make_test_account(ProviderId::muse(), m1, "m1"),
        make_test_account(ProviderId::hark(), h1, "h1"),
        make_test_account(ProviderId::muse(), m2, "m2"),
        make_test_account(ProviderId::muse(), m3, "m3"),
        make_test_account(ProviderId::hark(), h2, "h2"),
      ],
      last_committed: None,
      pending_cleanup: Vec::new(),
      group_chats: Vec::new(),
      external_agents: Vec::new(),
      cue_direct_chats: Vec::new(),
      proxy_pools: Vec::new(),
      custom_providers: Vec::new(),
      settings: AppSettings::default(),
    };
    save_store_atomic(&store_path, &initial).unwrap();

    let mgr = SessionManager::new(temp_dir.clone());
    let snap = mgr
      .reorder_accounts("muse", vec![m3.to_string(), m1.to_string(), m2.to_string()])
      .await
      .unwrap();
    let aliases: Vec<&str> = snap.accounts.iter().map(|a| a.alias.as_str()).collect();
    assert_eq!(aliases, vec!["m3", "h1", "m1", "m2", "h2"]);

    let reloaded = SessionManager::new(temp_dir.clone()).get_snapshot().await;
    let reloaded_aliases: Vec<&str> = reloaded.accounts.iter().map(|a| a.alias.as_str()).collect();
    assert_eq!(reloaded_aliases, vec!["m3", "h1", "m1", "m2", "h2"]);

    assert!(mgr
      .reorder_accounts("muse", vec![m1.to_string(), m2.to_string()])
      .await
      .is_err());
    assert!(mgr
      .reorder_accounts("muse", vec![m1.to_string(), m1.to_string(), m3.to_string()])
      .await
      .is_err());
    assert!(mgr
      .reorder_accounts("muse", vec![m1.to_string(), h1.to_string(), m3.to_string()])
      .await
      .is_err());

    let _ = std::fs::remove_dir_all(&temp_dir);
  }

  #[test]
  fn builtin_provider_navigation_policy() {
    let muse = resolve_provider(&ProviderId::muse()).unwrap();
    let google_oauth = Url::parse("https://accounts.google.com/o/oauth2/v2/auth").unwrap();
    assert_eq!(
      classify_top_level_url(&muse, &google_oauth, false),
      NavigationDecision::ExternalGoogleOAuth
    );
    let http_url = Url::parse("http://muse.ai/").unwrap();
    assert_eq!(
      classify_top_level_url(&muse, &http_url, false),
      NavigationDecision::Deny
    );
    let blob_null = Url::parse("blob:null/12345678-90ab-cdef-1234-567890abcdef").unwrap();
    assert_eq!(
      classify_top_level_url(&muse, &blob_null, false),
      NavigationDecision::AllowBlank
    );
    let space_asset = Url::parse("https://x.s.metaaiusercontent.com/a").unwrap();
    assert_eq!(
      classify_top_level_url(&muse, &space_asset, false),
      NavigationDecision::AllowHttps
    );
    let space_worker = Url::parse("https://app.meta-agents-apps.workers.dev/").unwrap();
    assert_eq!(
      classify_top_level_url(&muse, &space_worker, false),
      NavigationDecision::AllowHttps
    );
  }

  #[tokio::test]
  async fn group_chat_eligibility_and_member_validation() {
    let temp_dir = std::env::temp_dir().join(format!("maam-group-test-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let store_path = temp_dir.join("accounts.json");

    let valid_uuid = "00000000-0000-4000-8000-000000000101";
    let expired_uuid = "00000000-0000-4000-8000-000000000102";
    let logged_out_uuid = "00000000-0000-4000-8000-000000000103";

    let mut valid_acc = make_test_account(ProviderId::muse(), valid_uuid, "Muse1");
    valid_acc.auth_state = AuthState::Authenticated;
    valid_acc.cookie_expires_at_ms = Some(now_ms() + 86_400_000);

    let mut expired_acc = make_test_account(ProviderId::hark(), expired_uuid, "HarkExpired");
    expired_acc.auth_state = AuthState::Authenticated;
    expired_acc.cookie_expires_at_ms = Some(1_000);

    let mut logged_out_acc = make_test_account(ProviderId::muse(), logged_out_uuid, "Out");
    logged_out_acc.auth_state = AuthState::LoggedOut;

    let initial = AccountsStoreFile {
      version: crate::storage::STORE_VERSION,
      accounts: vec![valid_acc.clone(), expired_acc.clone(), logged_out_acc.clone()],
      last_committed: None,
      pending_cleanup: Vec::new(),
      group_chats: Vec::new(),
      external_agents: Vec::new(),
      cue_direct_chats: Vec::new(),
      proxy_pools: Vec::new(),
      custom_providers: Vec::new(),
      settings: AppSettings::default(),
    };
    save_store_atomic(&store_path, &initial).unwrap();

    let mgr = SessionManager::new(temp_dir.clone());
    let locked = mgr.inner.lock().await;
    let valid_key = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: valid_uuid.to_string(),
    };
    let expired_key = AccountKey {
      provider_id: ProviderId::hark(),
      uuid: expired_uuid.to_string(),
    };
    let out_key = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: logged_out_uuid.to_string(),
    };

    let deduped = SessionManager::normalize_group_members(
      &locked,
      vec![valid_key.clone(), valid_key.clone()],
      None,
    )
    .unwrap();
    assert_eq!(deduped, vec![valid_key]);
    assert!(SessionManager::normalize_group_members(&locked, vec![expired_key], None).is_err());
    assert!(SessionManager::normalize_group_members(&locked, vec![out_key], None).is_err());
    assert!(SessionManager::normalize_group_members(&locked, vec![], None).is_err());

    drop(locked);
    let _ = std::fs::remove_dir_all(&temp_dir);
  }

  #[test]
  fn parse_at_mentions_resolves_order_longest_match_and_all() {
    let k1 = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000001".to_string(),
    };
    let k2 = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000002".to_string(),
    };
    let k3 = AccountKey {
      provider_id: ProviderId::hark(),
      uuid: "00000000-0000-4000-8000-000000000003".to_string(),
    };
    let members = vec![
      (k1.clone(), "m1".to_string()),
      (k2.clone(), "m10".to_string()),
      (k3.clone(), "小脑袋".to_string()),
    ];

    assert_eq!(
      SessionManager::parse_at_mentions("test @m10 请和 @小脑袋帮我看看 @m1 @m10", &members),
      (false, vec![k2.clone(), k3.clone(), k1.clone()])
    );
    assert_eq!(
      SessionManager::parse_at_mentions("email test@m1.com 不应触发", &members),
      (false, vec![])
    );
    assert_eq!(
      SessionManager::parse_at_mentions("请 @全体成员 给出结论", &members),
      (true, vec![])
    );
    assert_eq!(
      SessionManager::parse_at_mentions("@all 总结", &members),
      (true, vec![])
    );

    let dup_muse = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000004".to_string(),
    };
    let dup_cue = AccountKey {
      provider_id: ProviderId::cue(),
      uuid: "00000000-0000-4000-8000-000000000005".to_string(),
    };
    let dup_members = vec![
      (dup_muse.clone(), "same@gmail.com".to_string()),
      (dup_cue.clone(), "same@gmail.com".to_string()),
    ];
    assert_eq!(
      SessionManager::parse_at_mentions("@same@gmail.com(Cue) 你好", &dup_members),
      (false, vec![dup_cue.clone()])
    );
    assert_eq!(
      SessionManager::strip_routing_mentions("@same@gmail.com(Cue) 你好", &dup_members),
      "你好"
    );
  }

  #[cfg(desktop)]
  #[tokio::test]
  async fn group_turn_prompt_differential_sync_relay_and_rename() {
    let temp_dir = std::env::temp_dir().join(format!("maam-group-prompt-test-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let store_path = temp_dir.join("accounts.json");

    let u1 = "00000000-0000-4000-8000-000000000201";
    let u2 = "00000000-0000-4000-8000-000000000202";
    let u_removed = "00000000-0000-4000-8000-000000000203";

    let mut a1 = make_test_account(ProviderId::muse(), u1, "架构师-小明");
    a1.auth_state = AuthState::Authenticated;
    let mut a2 = make_test_account(ProviderId::hark(), u2, "代码审查-小红");
    a2.auth_state = AuthState::Authenticated;

    let k1 = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: u1.to_string(),
    };
    let k2 = AccountKey {
      provider_id: ProviderId::hark(),
      uuid: u2.to_string(),
    };
    let k_removed = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: u_removed.to_string(),
    };

    let group_id = "grp-prompt-1".to_string();
    let group = GroupChatRecord {
      id: group_id.clone(),
      name: "架构评审群".to_string(),
      members: vec![k1.clone(), k2.clone()],
      created_at_ms: 100,
      shared_context: "核心约束：低内存，禁止写注释".to_string(),
      shared_skills: vec![
        GroupSharedSkill {
          id: "sk1".to_string(),
          name: "简洁输出".to_string(),
          description: String::new(),
          content: "只输出结论与风险".to_string(),
          enabled: true,
        },
        GroupSharedSkill {
          id: "sk2".to_string(),
          name: "已禁用".to_string(),
          description: String::new(),
          content: "不应注入此条技能".to_string(),
          enabled: false,
        },
      ],
      member_roles: vec![GroupMemberRole {
        member: k2.clone(),
        role: "审查并发与边界条件".to_string(),
        cue_agent_uid: None,
      }],
      workflow_mode: GroupWorkflowMode::Parallel,
      max_relay_hops: 2,
      thread_bindings: Vec::new(),
      free_chat: false,
      moderator: None,
      messages: vec![
        GroupChatMessage {
          id: "msg-old-removed".to_string(),
          role: "assistant".to_string(),
          sender: Some(k_removed),
          sender_name: "离职成员-旧名".to_string(),
          content: "历史保留正文内容".to_string(),
          created_at_ms: 90,
          status: GroupReplyStatus::Done,
          targets: Vec::new(),
          error: None,
          stage_label: None,
          hop_depth: 0,
          auto_routed_channel: None,
          media: Vec::new(),
          pending_approval: None,
          remote_id: None,
        },
        GroupChatMessage {
          id: "msg-u-1".to_string(),
          role: "user".to_string(),
          sender: None,
          sender_name: "Saya".to_string(),
          content: "@架构师-小明 @代码审查-小红 请评审".to_string(),
          created_at_ms: 100,
          status: GroupReplyStatus::Done,
          targets: vec![k1.clone(), k2.clone()],
          error: None,
          stage_label: None,
          hop_depth: 0,
          auto_routed_channel: None,
          media: Vec::new(),
          pending_approval: None,
          remote_id: None,
        },
        GroupChatMessage {
          id: "msg-a-1".to_string(),
          role: "assistant".to_string(),
          sender: Some(k1.clone()),
          sender_name: "架构师-小明".to_string(),
          content: "建议保持上限 2 并发以控制内存".to_string(),
          created_at_ms: 101,
          status: GroupReplyStatus::Done,
          targets: Vec::new(),
          error: None,
          stage_label: None,
          hop_depth: 0,
          auto_routed_channel: None,
          media: Vec::new(),
          pending_approval: None,
          remote_id: None,
        },
        GroupChatMessage {
          id: "msg-a-2".to_string(),
          role: "assistant".to_string(),
          sender: Some(k2.clone()),
          sender_name: "代码审查-小红".to_string(),
          content: String::new(),
          created_at_ms: 102,
          status: GroupReplyStatus::Queued,
          targets: Vec::new(),
          error: None,
          stage_label: None,
          hop_depth: 0,
          auto_routed_channel: None,
          media: Vec::new(),
          pending_approval: None,
          remote_id: None,
        },
      ],
    };

    let initial = AccountsStoreFile {
      version: crate::storage::STORE_VERSION,
      accounts: vec![a1, a2],
      last_committed: None,
      pending_cleanup: Vec::new(),
      group_chats: vec![group],
      external_agents: Vec::new(),
      cue_direct_chats: Vec::new(),
      proxy_pools: Vec::new(),
      custom_providers: Vec::new(),
      settings: AppSettings::default(),
    };
    save_store_atomic(&store_path, &initial).unwrap();

    let mgr = SessionManager::new(temp_dir.clone());

    let (_, _, p1, fp1) = mgr
      .build_turn_prompt_for_member(
        &group_id,
        &k2,
        11,
        "msg-a-2",
        "msg-u-1",
        "@架构师-小明 @代码审查-小红 请评审",
        None,
        0,
      )
      .await
      .unwrap();
    assert!(p1.contains("Please answer mainly from the 「审查并发与边界条件」 perspective."));
    assert!(p1.contains("Background:\n核心约束：低内存，禁止写注释"));
    assert!(p1.contains("Answer Requirements:\n- 《简洁输出》：只输出结论与风险"));
    assert!(!p1.contains("不应注入此条技能"));
    assert!(!p1.contains("[Previous Context]"));
    assert!(p1.contains("Question:\n请评审"));
    assert!(!p1.contains("@架构师-小明"));
    assert!(!p1.contains("协同"));
    assert!(!p1.contains("分工"));

    let email_members = vec![
      (k1.clone(), "alice@example.com".to_string()),
      (k2.clone(), "bob@example.com".to_string()),
    ];
    let stripped = SessionManager::strip_routing_mentions(
      "@alice@example.com @bob@example.com 帮我分析一下市面上有哪些渠道可以免费试用该模型",
      &email_members,
    );
    assert_eq!(stripped, "帮我分析一下市面上有哪些渠道可以免费试用该模型");
    assert_eq!(SessionManager::sanitize_history_assistant_text("仍在发送中\n空闲中"), None);
    assert_eq!(
      SessionManager::sanitize_history_assistant_text("我不和其他账号的助手一起协作分工，但直接找我能查资料"),
      Some("直接找我能查资料".to_string())
    );

    {
      let mut locked = mgr.inner.lock().await;
      locked
        .group_context_synced
        .insert((group_id.clone(), k2.clone()), (11, fp1));
    }
    let (_, _, p2, fp2) = mgr
      .build_turn_prompt_for_member(&group_id, &k2, 11, "msg-a-2", "msg-u-1", "继续确认", None, 0)
      .await
      .unwrap();
    assert_eq!(fp1, fp2);
    assert_eq!(p2, "继续确认");

    let (_, _, p3, _) = mgr
      .build_turn_prompt_for_member(&group_id, &k2, 22, "msg-a-2", "msg-u-1", "重连后继续", None, 0)
      .await
      .unwrap();
    assert!(p3.contains("Background:\n核心约束：低内存，禁止写注释"));

    let new_skill = vec![GroupSharedSkill {
      id: "sk1".to_string(),
      name: "简洁输出".to_string(),
      description: String::new(),
      content: "只输出结论与风险".to_string(),
      enabled: true,
    }];
    let new_roles = vec![GroupMemberRole {
      member: k2.clone(),
      role: "审查并发与边界条件".to_string(),
      cue_agent_uid: None,
    }];
    mgr
      .update_group_knowledge(
        group_id.clone(),
        "新上下文：已通过压力测试".to_string(),
        new_skill,
        new_roles,
      )
      .await
      .unwrap();
    let (_, _, p4, _) = mgr
      .build_turn_prompt_for_member(&group_id, &k2, 11, "msg-a-2", "msg-u-1", "检查新上下文", None, 0)
      .await
      .unwrap();
    assert!(p4.contains("Background:\n新上下文：已通过压力测试"));

    {
      let mut locked = mgr.inner.lock().await;
      locked.store.accounts[0].alias = "资深架构-大明".to_string();
    }
    let (_, _, p5, _) = mgr
      .build_turn_prompt_for_member(
        &group_id,
        &k2,
        11,
        "msg-a-2",
        "msg-u-1",
        "复核备注同步",
        Some("请做交叉评审"),
        0,
      )
      .await
      .unwrap();
    assert!(p5.contains("[Stage Requirements]\n请做交叉评审"));
    assert!(p5.contains("[Background]\n新上下文：已通过压力测试"));
    assert!(p5.contains("- Known reference: 建议保持上限 2 并发以控制内存"));
    assert!(p5.contains("- Known reference: 历史保留正文内容"));
    assert!(!p5.contains("资深架构-大明"));

    let (_, _, p5_muse, _) = mgr
      .build_turn_prompt_for_member(
        &group_id,
        &k1,
        11,
        "msg-a-2",
        "msg-u-1",
        "复核备注同步",
        Some("请做交叉评审"),
        0,
      )
      .await
      .unwrap();
    assert!(p5_muse.contains("- Reference (资深架构-大明): 建议保持上限 2 并发以控制内存"));
    assert!(p5_muse.contains("- Reference (离职成员-旧名): 历史保留正文内容"));

    let _ = std::fs::remove_dir_all(&temp_dir);
  }

  // v2.2 regression: the same relay reply used to pile up in [Previous
  // Context] (2x, then 4x) when a hop was dispatched twice or when
  // free-chat rounds repeated the same short answer.
  #[cfg(desktop)]
  #[tokio::test]
  async fn group_turn_prompt_dedupes_repeated_relay_history() {
    let temp_dir = std::env::temp_dir().join(format!("maam-group-dedup-test-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let store_path = temp_dir.join("accounts.json");

    let sopo_uuid = "00000000-0000-4000-8000-000000000301";
    let miu_uuid = "00000000-0000-4000-8000-000000000302";
    let aera_uuid = "00000000-0000-4000-8000-000000000303";
    let mut sopo_acc = make_test_account(ProviderId::muse(), sopo_uuid, "Sopo");
    sopo_acc.auth_state = AuthState::Authenticated;
    let mut miu_acc = make_test_account(ProviderId::muse(), miu_uuid, "Miu");
    miu_acc.auth_state = AuthState::Authenticated;
    let mut aera_acc = make_test_account(ProviderId::muse(), aera_uuid, "Ae-ra");
    aera_acc.auth_state = AuthState::Authenticated;

    let ks = AccountKey { provider_id: ProviderId::muse(), uuid: sopo_uuid.to_string() };
    let km = AccountKey { provider_id: ProviderId::muse(), uuid: miu_uuid.to_string() };
    let ka = AccountKey { provider_id: ProviderId::muse(), uuid: aera_uuid.to_string() };

    let reply = "Siap, paham. Aku kerjain ONE PELLET (4 part), kanvas 3:4 1080x1440, video 16:9 di-crop tengah jadi 1:1, tiap part 3-4 menit, frame pertama wajib udah ada tikusnya, adegan paling seru di awal, tone agak kebiruan, terus upload ke folder Edit.";
    let msg = |id: &str, sender: AccountKey, alias: &str, content: &str, created: u64, status: GroupReplyStatus| GroupChatMessage {
      id: id.to_string(),
      role: "assistant".to_string(),
      sender: Some(sender),
      sender_name: alias.to_string(),
      content: content.to_string(),
      created_at_ms: created,
      status,
      targets: Vec::new(),
      error: None,
      stage_label: None,
      hop_depth: 0,
      auto_routed_channel: None,
      media: Vec::new(),
      pending_approval: None,
      remote_id: None,
    };

    let group_id = "grp-dedup-1".to_string();
    let group = GroupChatRecord {
      id: group_id.clone(),
      name: "Edit rat".to_string(),
      members: vec![ka.clone(), km.clone(), ks.clone()],
      created_at_ms: 100,
      shared_context: String::new(),
      shared_skills: Vec::new(),
      member_roles: Vec::new(),
      workflow_mode: GroupWorkflowMode::A2aRelay,
      max_relay_hops: 3,
      thread_bindings: Vec::new(),
      free_chat: true,
      moderator: None,
      messages: vec![
        GroupChatMessage {
          id: "msg-u-1".to_string(),
          role: "user".to_string(),
          sender: None,
          sender_name: "Saya".to_string(),
          content: "Absen, batch 34 lagi jalan".to_string(),
          created_at_ms: 100,
          status: GroupReplyStatus::Done,
          targets: vec![ka.clone(), km.clone(), ks.clone()],
          error: None,
          stage_label: None,
          hop_depth: 0,
          auto_routed_channel: None,
          media: Vec::new(),
          pending_approval: None,
          remote_id: None,
        },
        msg("msg-a-1", ks.clone(), "Sopo", reply, 101, GroupReplyStatus::Done),
        // Same reply stored again under a new id (hop dispatched twice).
        msg("msg-a-2", ks.clone(), "Sopo", reply, 102, GroupReplyStatus::Done),
        // Same text from another speaker (repeated round): kept once.
        msg("msg-a-3", km.clone(), "Miu", reply, 103, GroupReplyStatus::Done),
        msg("msg-a-4", ka.clone(), "Ae-ra", "", 104, GroupReplyStatus::Queued),
      ],
    };
    let initial = AccountsStoreFile {
      version: crate::storage::STORE_VERSION,
      accounts: vec![sopo_acc, miu_acc, aera_acc],
      last_committed: None,
      pending_cleanup: Vec::new(),
      group_chats: vec![group],
      external_agents: Vec::new(),
      cue_direct_chats: Vec::new(),
      proxy_pools: Vec::new(),
      custom_providers: Vec::new(),
      settings: AppSettings::default(),
    };
    save_store_atomic(&store_path, &initial).unwrap();
    let mgr = SessionManager::new(temp_dir.clone());

    // Relay prompt quoting another member: history keeps one line per speaker.
    let (_, _, p1, _) = mgr
      .build_turn_prompt_for_member(
        &group_id,
        &ka,
        11,
        "msg-a-4",
        "msg-u-1",
        "Please relay-respond to the previous hop's collaboration result from 「Jarwo」:\nAntrean dibagi biar nggak tabrakan.",
        Some("A2A Relay Hop 4"),
        4,
      )
      .await
      .unwrap();
    assert_eq!(p1.matches("Siap, paham").count(), 2);

    // Relay prompt quoting Sopo's own reply: history must not repeat it,
    // the quoted text appears only in [Current Question].
    let (_, _, p2, _) = mgr
      .build_turn_prompt_for_member(
        &group_id,
        &ka,
        11,
        "msg-a-4",
        "msg-u-1",
        &format!("Please relay-respond to the previous hop's collaboration result from 「Sopo」:\n{reply}"),
        Some("A2A Relay Hop 4"),
        4,
      )
      .await
      .unwrap();
    assert_eq!(p2.matches("Siap, paham").count(), 1);
    assert!(!p2.contains("[Previous Context]"));

    let _ = std::fs::remove_dir_all(&temp_dir);
  }

  #[cfg(desktop)]
  #[tokio::test]
  async fn hybrid_external_agents_a2a_anti_loop_and_thread_bindings() {
    let temp_dir = std::env::temp_dir().join(format!("maam-hybrid-group-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let mgr = SessionManager::new(temp_dir.clone());

    let api_snap = mgr
      .upsert_external_agent(
        None,
        ExternalAgentKind::OpenaiApi,
        "DeepSeek-API".to_string(),
        "https://api.deepseek.com/v1".to_string(),
        "sk-demo".to_string(),
        "deepseek-chat".to_string(),
        String::new(),
        vec![],
        None,
      )
      .await
      .expect("create api agent");
    assert_eq!(api_snap.external_agents.len(), 1);
    let api_key = api_snap.external_agents[0].account_key();

    let cli_snap = mgr
      .upsert_external_agent(
        None,
        ExternalAgentKind::LocalCli,
        "ClaudeCLI".to_string(),
        String::new(),
        String::new(),
        String::new(),
        "claude".to_string(),
        vec!["-p".to_string()],
        None,
      )
      .await
      .expect("create cli agent");
    assert_eq!(cli_snap.external_agents.len(), 2);
    let cli_key = cli_snap.external_agents[1].account_key();

    let k3 = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000333".to_string(),
    };
    let members = vec![
      (api_key.clone(), "DeepSeek-API".to_string()),
      (cli_key.clone(), "ClaudeCLI".to_string()),
      (k3.clone(), "Muse-C".to_string()),
    ];
    let picked = SessionManager::select_a2a_relay_targets(
      "我先给出初稿，请 @DeepSeek-API 自查无意义，请 @ClaudeCLI 复核，也可问 @Muse-C",
      &api_key,
      &members,
      &[api_key.clone()],
      2,
    );
    assert_eq!(picked, vec![cli_key.clone(), k3.clone()]);

    let visited_blocked = SessionManager::select_a2a_relay_targets(
      "再交回 @DeepSeek-API 或 @ClaudeCLI",
      &k3,
      &members,
      &[api_key.clone(), cli_key.clone(), k3.clone()],
      2,
    );
    assert!(visited_blocked.is_empty());

    let mut acc = make_test_account(ProviderId::muse(), &k3.uuid, "Muse-C");
    acc.auth_state = AuthState::Authenticated;
    {
      let mut locked = mgr.inner.lock().await;
      locked.store.accounts.push(acc);
      locked.store.group_chats.push(GroupChatRecord {
        id: "g-hybrid-1".to_string(),
        name: "混合群".to_string(),
        members: vec![api_key.clone(), cli_key.clone(), k3.clone()],
        created_at_ms: 1,
        messages: vec![],
        shared_context: "背景约束：低功耗".to_string(),
        shared_skills: vec![],
        member_roles: vec![],
        workflow_mode: GroupWorkflowMode::A2aRelay,
        max_relay_hops: 2,
        thread_bindings: vec![GroupThreadBinding {
          member: k3.clone(),
          thread_url: "https://muse.ai/c/bound-1".to_string(),
          updated_at_ms: 1,
        }],
        free_chat: false,
        moderator: None,
      });
    }

    let (sys, usr, full, _) = mgr
      .build_turn_prompt_for_member("g-hybrid-1", &api_key, 0, "m1", "u1", "开始评审", None, 0)
      .await
      .unwrap();
    assert!(sys.contains("[Background]\n背景约束：低功耗"));
    assert!(usr.contains("[Relay Marker Instructions]"));
    assert!(full.contains("ClaudeCLI"));

    let wf_snap = mgr
      .update_group_workflow("g-hybrid-1".to_string(), GroupWorkflowMode::Review, 3)
      .await
      .unwrap();
    assert_eq!(wf_snap.group_chats[0].workflow_mode, GroupWorkflowMode::Review);
    assert_eq!(wf_snap.group_chats[0].max_relay_hops, 3);

    let reset_snap = mgr
      .reset_group_thread_binding("g-hybrid-1".to_string(), k3.clone())
      .await
      .unwrap();
    assert!(reset_snap.group_chats[0].thread_bindings.is_empty());

    let del_snap = mgr.delete_external_agent(api_key.uuid).await.unwrap();
    assert_eq!(del_snap.external_agents.len(), 1);
    assert!(!del_snap.group_chats[0].members.iter().any(|m| m.provider_id.is_api()));

    let _ = std::fs::remove_dir_all(&temp_dir);
  }

  #[tokio::test]
  async fn evaluate_account_quota_handles_muse_extra_hark_caps_and_remaining_fallback() {
    let sanitized = SessionManager::sanitize_shared_context_for_prompt(
      "核心约束：低内存\n[本轮结论汇总 · 可以帮我做什么]\n- a@gmail.com: 回复一\n- b@x.com: 回复二\n- 备注: 保留",
    );
    assert_eq!(
      sanitized,
      "核心约束：低内存\n已有结论（议题：可以帮我做什么）\n- 观点1: 回复一\n- 观点2: 回复二\n- 备注: 保留"
    );
    let mut muse_healthy = make_test_account(
      ProviderId::muse(),
      "00000000-0000-4000-8000-000000000401",
      "Muse-Healthy",
    );
    muse_healthy.quota_detail = Some(QuotaDetail {
      plan_label: "5小时".to_string(),
      plan_value: "剩余 80%".to_string(),
      plan_subtext: None,
      plan_used_percent: Some(20),
      extra_label: None,
      extra_value: None,
      extra_subtext: None,
      extra_used_percent: None,
    });
    let eval_healthy = evaluate_account_quota(&muse_healthy);
    assert!(!eval_healthy.depleted);
    assert!(eval_healthy.sticky_ok);
    assert_eq!(eval_healthy.tier, 0);
    assert_eq!(eval_healthy.effective_used_pct, 20);

    let mut muse_using_extra = make_test_account(
      ProviderId::muse(),
      "00000000-0000-4000-8000-000000000402",
      "Muse-Extra",
    );
    muse_using_extra.quota_detail = Some(QuotaDetail {
      plan_label: "5小时".to_string(),
      plan_value: "用尽".to_string(),
      plan_subtext: None,
      plan_used_percent: Some(100),
      extra_label: Some("额外".to_string()),
      extra_value: Some("剩余 70%".to_string()),
      extra_subtext: None,
      extra_used_percent: Some(30),
    });
    let eval_extra = evaluate_account_quota(&muse_using_extra);
    assert!(!eval_extra.depleted);
    assert_eq!(eval_extra.tier, 1);
    assert_eq!(eval_extra.effective_used_pct, 30);

    let mut hark_monthly_full = make_test_account(
      ProviderId::hark(),
      "00000000-0000-4000-8000-000000000403",
      "Hark-MonthFull",
    );
    hark_monthly_full.quota_detail = Some(QuotaDetail {
      plan_label: "每日".to_string(),
      plan_value: "剩余 90%".to_string(),
      plan_subtext: None,
      plan_used_percent: Some(10),
      extra_label: Some("月上限".to_string()),
      extra_value: Some("已满".to_string()),
      extra_subtext: None,
      extra_used_percent: Some(100),
    });
    let eval_hark = evaluate_account_quota(&hark_monthly_full);
    assert!(eval_hark.depleted);
    assert!(!eval_hark.sticky_ok);

    let mut rem_fallback = make_test_account(
      ProviderId::muse(),
      "00000000-0000-4000-8000-000000000404",
      "Muse-RemFallback",
    );
    rem_fallback.quota_percent = Some(10);
    let eval_rem = evaluate_account_quota(&rem_fallback);
    assert!(!eval_rem.depleted);
    assert!(!eval_rem.sticky_ok);
    assert_eq!(eval_rem.effective_used_pct, 90);
    assert_eq!(eval_rem.tier, 1);
  }

  #[tokio::test]
  async fn auto_channel_routing_sticky_quota_switch_cooldown_and_failover() {
    let temp_dir = std::env::temp_dir().join(format!("maam-auto-route-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let mgr = SessionManager::new(temp_dir.clone());

    let k1 = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000501".to_string(),
    };
    let k2 = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000502".to_string(),
    };
    let k3 = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000503".to_string(),
    };

    let mut a1 = make_test_account(ProviderId::muse(), &k1.uuid, "Muse-1");
    a1.auth_state = AuthState::Authenticated;
    a1.quota_percent = Some(60); // 40% used
    let mut a2 = make_test_account(ProviderId::muse(), &k2.uuid, "Muse-2");
    a2.auth_state = AuthState::Authenticated;
    a2.quota_percent = Some(90); // 10% used (highest remaining)
    let mut a3 = make_test_account(ProviderId::muse(), &k3.uuid, "Muse-3");
    a3.auth_state = AuthState::Authenticated;
    a3.quota_percent = Some(0); // depleted

    let mut locked = mgr.inner.lock().await;
    locked.store.accounts = vec![a1, a2, a3];
    locked.store.group_chats.push(GroupChatRecord {
      id: "g-auto-1".to_string(),
      name: "自动轮换群".to_string(),
      members: vec![k1.clone(), k2.clone(), k3.clone()],
      created_at_ms: 1,
      messages: Vec::new(),
      shared_context: String::new(),
      shared_skills: Vec::new(),
      member_roles: Vec::new(),
      workflow_mode: GroupWorkflowMode::Parallel,
      max_relay_hops: 2,
      thread_bindings: Vec::new(),
      free_chat: false,
      moderator: None,
    });
    let eligible = SessionManager::collect_group_eligible_members_locked(&locked, 0);

    // 首次选择剩余额度最高的 Muse-2
    let (picked1, _) = SessionManager::select_auto_channel_account_locked(
      &locked,
      "g-auto-1",
      &ProviderId::muse(),
      &eligible,
      &[],
      1_000,
    )
    .unwrap();
    assert_eq!(picked1, k2);

    // 粘性复用：即使 Muse-2 用量涨到 70%（仍 <85%），且 Muse-1 更空闲，仍继续粘性复用 Muse-2
    locked
      .group_channel_last_account
      .insert(("g-auto-1".to_string(), ProviderId::muse()), k2.clone());
    locked.store.accounts[1].quota_percent = Some(30); // 70% used
    let (picked_sticky, _) = SessionManager::select_auto_channel_account_locked(
      &locked,
      "g-auto-1",
      &ProviderId::muse(),
      &eligible,
      &[],
      2_000,
    )
    .unwrap();
    assert_eq!(picked_sticky, k2);

    // 阈值切换：Muse-2 用量 >=85% 后自动切换到剩余最多的 Muse-1
    locked.store.accounts[1].quota_percent = Some(10); // 90% used
    let (picked_switch, _) = SessionManager::select_auto_channel_account_locked(
      &locked,
      "g-auto-1",
      &ProviderId::muse(),
      &eligible,
      &[],
      3_000,
    )
    .unwrap();
    assert_eq!(picked_switch, k1);

    // 冷却与故障转移排除：Muse-1 进入冷却后，即使 Muse-2 偏低也优先于冷却中的 Muse-1；且耗尽的 Muse-3 不会被选到
    locked
      .account_cooldown_until_ms
      .insert(k1.clone(), 50_000);
    let (picked_cooldown_avoid, _) = SessionManager::select_auto_channel_account_locked(
      &locked,
      "g-auto-1",
      &ProviderId::muse(),
      &eligible,
      &[],
      4_000,
    )
    .unwrap();
    assert_eq!(picked_cooldown_avoid, k2);

    // 仅剩耗尽账号时返回清晰错误
    let err = SessionManager::select_auto_channel_account_locked(
      &locked,
      "g-auto-1",
      &ProviderId::muse(),
      &eligible,
      &[k1, k2],
      5_000,
    )
    .unwrap_err();
    assert!(err.contains("耗尽") || err.contains("待授权"));

    drop(locked);
    let _ = std::fs::remove_dir_all(&temp_dir);
  }

  #[tokio::test]
  async fn resolve_group_dispatch_targets_enforces_same_channel_mutual_exclusion() {
    let temp_dir = std::env::temp_dir().join(format!("maam-auto-mutex-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let mgr = SessionManager::new(temp_dir.clone());

    let m1 = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000601".to_string(),
    };
    let m2 = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000602".to_string(),
    };
    let h1 = AccountKey {
      provider_id: ProviderId::hark(),
      uuid: "00000000-0000-4000-8000-000000000603".to_string(),
    };
    let h2 = AccountKey {
      provider_id: ProviderId::hark(),
      uuid: "00000000-0000-4000-8000-000000000604".to_string(),
    };

    let mut am1 = make_test_account(ProviderId::muse(), &m1.uuid, "Muse1");
    am1.auth_state = AuthState::Authenticated;
    am1.quota_percent = Some(50);
    let mut am2 = make_test_account(ProviderId::muse(), &m2.uuid, "Muse2");
    am2.auth_state = AuthState::Authenticated;
    am2.quota_percent = Some(90);
    let mut ah1 = make_test_account(ProviderId::hark(), &h1.uuid, "Hark1");
    ah1.auth_state = AuthState::Authenticated;
    ah1.quota_percent = Some(20);
    let mut ah2 = make_test_account(ProviderId::hark(), &h2.uuid, "Hark2");
    ah2.auth_state = AuthState::Authenticated;
    ah2.quota_percent = Some(80);

    let mut locked = mgr.inner.lock().await;
    locked.store.accounts = vec![am1, am2, ah1, ah2];
    locked.store.group_chats.push(GroupChatRecord {
      id: "g-mutex-1".to_string(),
      name: "互斥测试群".to_string(),
      members: vec![m1.clone(), m2.clone(), h1.clone(), h2.clone()],
      created_at_ms: 1,
      messages: Vec::new(),
      shared_context: String::new(),
      shared_skills: Vec::new(),
      member_roles: Vec::new(),
      workflow_mode: GroupWorkflowMode::Parallel,
      max_relay_hops: 2,
      thread_bindings: Vec::new(),
      free_chat: false,
      moderator: None,
    });
    let eligible = SessionManager::collect_group_eligible_members_locked(&locked, 0);

    // 显式点名 @Muse1 + 同时传 auto_channels=["muse", "hark"]：
    // Muse 渠道与 @Muse1 互斥被过滤；跨渠道的 Hark 自动按最高剩余额度选中 Hark2
    let routed = SessionManager::resolve_group_dispatch_targets_locked(
      &mut locked,
      "g-mutex-1",
      "@Muse1 请看下",
      &eligible,
      Some(vec![m2.clone()]),
      Some(vec!["muse".to_string(), "hark".to_string()]),
      10_000,
    )
    .unwrap();
    assert_eq!(routed.len(), 2);
    assert_eq!(routed[0].0, m1);
    assert_eq!(routed[0].2, None);
    assert_eq!(routed[1].0, h2);
    assert_eq!(routed[1].2, Some(ProviderId::hark()));

    // 无正文 @，仅传 target_members=[Muse1] + auto_channels=["muse", "hark"]
    let routed_chip = SessionManager::resolve_group_dispatch_targets_locked(
      &mut locked,
      "g-mutex-1",
      "对比这两种实现",
      &eligible,
      Some(vec![m1.clone()]),
      Some(vec!["muse".to_string(), "hark".to_string()]),
      11_000,
    )
    .unwrap();
    assert_eq!(routed_chip.len(), 2);
    assert_eq!(routed_chip[0].0, m1);
    assert_eq!(routed_chip[0].2, None);
    assert_eq!(routed_chip[1].0, h2);
    assert_eq!(routed_chip[1].2, Some(ProviderId::hark()));

    drop(locked);
    let _ = std::fs::remove_dir_all(&temp_dir);
  }

  #[test]
  fn clean_reply_text_and_hark_prompt_adaptation() {
    assert_eq!(
      SessionManager::clean_extracted_reply_text("Gemini 说\n收到！你好，有什么我可以帮你的吗？"),
      "收到！你好，有什么我可以帮你的吗？"
    );
    assert_eq!(
      SessionManager::clean_extracted_reply_text("Gemini said: Hello there"),
      "Hello there"
    );
    assert_eq!(
      SessionManager::clean_extracted_reply_text("Gemini 说"),
      ""
    );
    assert_eq!(
      SessionManager::clean_extracted_reply_text("Gemini 说的是对的，确实如此。"),
      "Gemini 说的是对的，确实如此。"
    );

    assert_eq!(
      SessionManager::adapt_question_for_hark("各位好，收到请回复"),
      "你好，收到请回复"
    );
    assert_eq!(
      SessionManager::adapt_question_for_hark("大家觉得这个方案怎么样"),
      "你觉得这个方案怎么样"
    );
    assert_eq!(
      SessionManager::adapt_question_for_hark("大部分情况不受影响"),
      "大部分情况不受影响"
    );

    let hark_ctx = SessionManager::sanitize_shared_context_for_hark(
      "[本轮结论汇总 · API方案]\n- a@gmail.com: 使用 REST\n- 约束: 低内存",
    );
    assert!(hark_ctx.contains("背景要点（API方案）："));
    assert!(hark_ctx.contains("- 使用 REST"));
    assert!(!hark_ctx.contains("观点1"));
  }

  #[tokio::test]
  async fn page_error_state_tracks_excludes_group_members_and_clears_on_recovery_or_logout() {
    let temp_dir = std::env::temp_dir().join(format!("maam-page-err-test-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let store_path = temp_dir.join("accounts.json");

    let mut a1 = make_test_account(
      ProviderId::muse(),
      "00000000-0000-4000-8000-000000000901",
      "Muse-Err",
    );
    a1.auth_state = AuthState::Authenticated;
    let mut a2 = make_test_account(
      ProviderId::muse(),
      "00000000-0000-4000-8000-000000000902",
      "Muse-Ok",
    );
    a2.auth_state = AuthState::Authenticated;

    let k1 = AccountKey {
      provider_id: a1.provider_id.clone(),
      uuid: a1.uuid.clone(),
    };
    let k2 = AccountKey {
      provider_id: a2.provider_id.clone(),
      uuid: a2.uuid.clone(),
    };

    let initial = AccountsStoreFile {
      version: crate::storage::STORE_VERSION,
      accounts: vec![a1, a2],
      last_committed: None,
      pending_cleanup: Vec::new(),
      group_chats: vec![GroupChatRecord {
        id: "g-err-1".to_string(),
        name: "异常状态测试群".to_string(),
        members: vec![k1.clone(), k2.clone()],
        created_at_ms: 1,
        messages: vec![],
        shared_context: String::new(),
        shared_skills: vec![],
        member_roles: vec![],
        workflow_mode: GroupWorkflowMode::Parallel,
        max_relay_hops: 2,
        thread_bindings: vec![],
        free_chat: false,
        moderator: None,
      }],
      external_agents: Vec::new(),
      cue_direct_chats: Vec::new(),
      proxy_pools: Vec::new(),
      custom_providers: Vec::new(),
      settings: AppSettings::default(),
    };
    save_store_atomic(&store_path, &initial).unwrap();

    let mgr = SessionManager::new(temp_dir.clone());
    let vid = 42u64;
    let mut locked = mgr.inner.lock().await;
    #[cfg(desktop)]
    locked.warm_pool.insert(
      k1.clone(),
      WarmDesktopEntry {
        account_key: k1.clone(),
        view_instance_id: vid,
        webview_label: "wv-err-test".to_string(),
        popup_label: None,
        paint_ready: true,
        staged_painted: true,
        navigation_reached: true,
        load_gen: Arc::new(AtomicU64::new(1)),
        last_url: None,
        captured_identity_hint: None,
        watcher_running: false,
        probe_notify: Arc::new(tokio::sync::Notify::new()),
        last_used_ms: 1,
        alive_flag: Arc::new(AtomicBool::new(true)),
      },
    );
    #[cfg(not(desktop))]
    {
      locked.active_slot = Some(ActiveSessionSlot {
        account_key: k1.clone(),
        view_instance_id: vid,
        switch_seq: 1,
        committed: true,
      });
    }

    let snap_err = SessionManager::apply_page_error_state_locked(
      &mut locked,
      k1.clone(),
      vid,
      "页面出错，请检查代理或清理重登",
    )
    .expect("should emit snapshot on page error");
    assert_eq!(snap_err.account_errors.len(), 1);
    assert_eq!(snap_err.account_errors[0].uuid, k1.uuid);
    assert_eq!(
      snap_err.account_errors[0].message,
      "页面出错，请检查代理或清理重登"
    );

    let eligible = SessionManager::collect_group_eligible_members_locked(&locked, 0);
    assert_eq!(eligible, vec![(k2.clone(), "Muse-Ok".to_string())]);

    let (snap_recovered, became_auth, _, _) = SessionManager::apply_detected_metadata_locked(
      &mut locked,
      &k1,
      vid,
      None,
      None,
      None,
      None,
      None,
      None,
    );
    assert!(!became_auth);
    let snap_recovered = snap_recovered.expect("should emit snapshot when clearing page error");
    assert!(snap_recovered.account_errors.is_empty());
    assert_eq!(
      SessionManager::collect_group_eligible_members_locked(&locked, 0).len(),
      2
    );

    SessionManager::apply_page_error_state_locked(
      &mut locked,
      k1.clone(),
      vid,
      "登录态异常，请退出或清理重登",
    )
    .expect("re-insert page error");
    let snap_logged_out = SessionManager::apply_logged_out_state_locked(&mut locked, &k1, vid)
      .expect("should emit snapshot when transitioning to logged_out");
    assert!(snap_logged_out.account_errors.is_empty());
    assert_eq!(
      snap_logged_out
        .accounts
        .iter()
        .find(|a| a.uuid == k1.uuid)
        .unwrap()
        .auth_state,
      AuthState::LoggedOut
    );

    let _ = SessionManager::apply_page_error_state_locked(
      &mut locked,
      k1.clone(),
      vid,
      "二次异常",
    )
    .expect("insert page error while already logged out");
    let snap_still_logged_out =
      SessionManager::apply_logged_out_state_locked(&mut locked, &k1, vid)
        .expect("clearing error on already logged_out account must still emit snapshot");
    assert!(snap_still_logged_out.account_errors.is_empty());

    drop(locked);
    let _ = std::fs::remove_dir_all(&temp_dir);
  }

  #[tokio::test]
  async fn soft_identity_upgrades_to_strong_email_and_reverts_placeholder_on_logout() {
    let temp_dir = std::env::temp_dir().join(format!("maam-soft-id-test-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let store_path = temp_dir.join("accounts.json");

    let mut acc = make_test_account(
      ProviderId::muse(),
      "00000000-0000-4000-8000-000000000903",
      "待登录账号",
    );
    acc.auto_alias = true;
    acc.auth_state = AuthState::Unknown;

    let key = AccountKey {
      provider_id: acc.provider_id.clone(),
      uuid: acc.uuid.clone(),
    };

    let initial = AccountsStoreFile {
      version: crate::storage::STORE_VERSION,
      accounts: vec![acc],
      last_committed: None,
      pending_cleanup: Vec::new(),
      group_chats: Vec::new(),
      external_agents: Vec::new(),
      cue_direct_chats: Vec::new(),
      proxy_pools: Vec::new(),
      custom_providers: Vec::new(),
      settings: AppSettings::default(),
    };
    save_store_atomic(&store_path, &initial).unwrap();

    let mgr = SessionManager::new(temp_dir.clone());
    let vid = 77u64;
    let mut locked = mgr.inner.lock().await;
    #[cfg(desktop)]
    locked.warm_pool.insert(
      key.clone(),
      WarmDesktopEntry {
        account_key: key.clone(),
        view_instance_id: vid,
        webview_label: "wv-soft-test".to_string(),
        popup_label: None,
        paint_ready: true,
        staged_painted: true,
        navigation_reached: true,
        load_gen: Arc::new(AtomicU64::new(1)),
        last_url: None,
        captured_identity_hint: None,
        watcher_running: false,
        probe_notify: Arc::new(tokio::sync::Notify::new()),
        last_used_ms: 1,
        alive_flag: Arc::new(AtomicBool::new(true)),
      },
    );
    #[cfg(not(desktop))]
    {
      locked.active_slot = Some(ActiveSessionSlot {
        account_key: key.clone(),
        view_instance_id: vid,
        switch_seq: 1,
        committed: true,
      });
    }

    // 1. Soft fallback updates alias to "已登录账号" while keeping auto_alias = true.
    let (snap1, became_auth1, _, _) = SessionManager::apply_detected_metadata_locked(
      &mut locked,
      &key,
      vid,
      None,
      Some("已登录账号".to_string()),
      None,
      None,
      None,
      None,
    );
    assert!(became_auth1);
    assert!(snap1.is_some());
    assert_eq!(locked.store.accounts[0].alias, "已登录账号");
    assert!(locked.store.accounts[0].auto_alias);

    // 2. Display name replaces generic "已登录账号" while still keeping auto_alias = true.
    let (snap2, _, _, _) = SessionManager::apply_detected_metadata_locked(
      &mut locked,
      &key,
      vid,
      None,
      Some("Alice Meta".to_string()),
      None,
      None,
      None,
      None,
    );
    assert!(snap2.is_some());
    assert_eq!(locked.store.accounts[0].alias, "Alice Meta");
    assert!(locked.store.accounts[0].auto_alias);

    // 3. Strong email overrides soft identity and clears auto_alias.
    let (snap3, _, _, _) = SessionManager::apply_detected_metadata_locked(
      &mut locked,
      &key,
      vid,
      Some("alice@gmail.com".to_string()),
      None,
      None,
      None,
      None,
      None,
    );
    assert!(snap3.is_some());
    assert_eq!(locked.store.accounts[0].alias, "alice@gmail.com");
    assert!(!locked.store.accounts[0].auto_alias);

    // 4. Logout on a soft-fallback placeholder reverts "已登录账号" -> "待登录账号".
    locked.store.accounts[0].alias = "已登录账号".to_string();
    locked.store.accounts[0].auto_alias = true;
    let snap_out = SessionManager::apply_logged_out_state_locked(&mut locked, &key, vid)
      .expect("logout should emit snapshot");
    let out_acc = &snap_out.accounts[0];
    assert_eq!(out_acc.auth_state, AuthState::LoggedOut);
    assert_eq!(out_acc.alias, "待登录账号");
    assert!(out_acc.auto_alias);

    drop(locked);
    let _ = std::fs::remove_dir_all(&temp_dir);
  }

  #[test]
  fn format_notification_preview_truncates_and_handles_media() {
    assert_eq!(
      SessionManager::format_notification_preview("  第一行\n\n第二行  ", false),
      "第一行 第二行"
    );
    assert_eq!(
      SessionManager::format_notification_preview("   ", true),
      "[收到图片/附件回复]"
    );
    let long = "啊".repeat(90);
    let out = SessionManager::format_notification_preview(&long, false);
    assert_eq!(out.chars().count(), 81);
    assert!(out.ends_with('…'));
  }

  #[cfg(desktop)]
  #[test]
  fn popup_url_helpers_unwrap_shims_titles_and_downloads() {
    let shim = Url::parse(
      "https://l.meta.ai/?u=https%3A%2F%2Fexample.com%2Freport.zip&e=abc",
    )
    .unwrap();
    let unwrapped = SessionManager::unwrap_link_shim_url(&shim).unwrap();
    assert_eq!(unwrapped.as_str(), "https://example.com/report.zip");

    let regular = Url::parse("https://muse.ai/chat/123").unwrap();
    assert!(SessionManager::unwrap_link_shim_url(&regular).is_none());

    assert_eq!(SessionManager::format_popup_title(&shim), "l.meta.ai");
    assert_eq!(
      SessionManager::format_popup_title(&Url::parse("https://accounts.google.com/o/oauth2").unwrap()),
      "登录认证 · accounts.google.com"
    );
    assert_eq!(
      SessionManager::format_popup_title(&Url::parse("https://muse.ai/login").unwrap()),
      "登录认证 · muse.ai"
    );

    assert!(SessionManager::is_probable_download_url(
      &Url::parse("https://cdn.example.com/files/doc.pdf").unwrap()
    ));
    assert!(SessionManager::is_probable_download_url(
      &Url::parse("https://bucket.example.com/obj?response-content-disposition=attachment").unwrap()
    ));
    assert!(SessionManager::is_probable_download_url(
      &Url::parse("https://s3.example.com/obj?X-Amz-Signature=deadbeef").unwrap()
    ));
    assert!(!SessionManager::is_probable_download_url(
      &Url::parse("https://example.com/docs/overview").unwrap()
    ));
  }

  // v2.5 P0 fixture: one member per eligibility case.
  fn a2a_eligibility_fixture_accounts() -> Vec<AccountRecord> {
    let now = now_ms();
    let mut valid = make_test_account(
      ProviderId::muse(),
      "00000000-0000-4000-8000-000000000701",
      "Valid",
    );
    valid.auth_state = AuthState::Authenticated;
    valid.cookie_expires_at_ms = Some(now + 86_400_000);

    let mut stale = make_test_account(
      ProviderId::muse(),
      "00000000-0000-4000-8000-000000000702",
      "Stale",
    );
    stale.auth_state = AuthState::Authenticated;
    stale.cookie_expires_at_ms = Some(1_000);

    let mut page_err = make_test_account(
      ProviderId::muse(),
      "00000000-0000-4000-8000-000000000703",
      "PageErr",
    );
    page_err.auth_state = AuthState::Authenticated;
    page_err.cookie_expires_at_ms = Some(now + 86_400_000);

    let mut logged_out = make_test_account(
      ProviderId::muse(),
      "00000000-0000-4000-8000-000000000704",
      "LoggedOut",
    );
    logged_out.auth_state = AuthState::LoggedOut;

    let mut unknown_provider = make_test_account(
      ProviderId::parse("custom-disabled").unwrap(),
      "00000000-0000-4000-8000-000000000705",
      "CustomDisabled",
    );
    unknown_provider.auth_state = AuthState::Authenticated;
    unknown_provider.cookie_expires_at_ms = Some(now + 86_400_000);

    vec![valid, stale, page_err, logged_out, unknown_provider]
  }

  fn a2a_eligibility_fixture_group(members: Vec<AccountKey>) -> GroupChatRecord {
    GroupChatRecord {
      id: "g-a2a-elig".to_string(),
      name: "a2a eligibility".to_string(),
      members,
      created_at_ms: 1,
      messages: Vec::new(),
      shared_context: String::new(),
      shared_skills: Vec::new(),
      member_roles: Vec::new(),
      workflow_mode: GroupWorkflowMode::A2aRelay,
      max_relay_hops: 2,
      thread_bindings: Vec::new(),
      free_chat: false,
      moderator: None,
    }
  }

  #[tokio::test]
  async fn a2a_uses_same_eligibility_as_manual_mention() {
    let temp_dir = std::env::temp_dir().join(format!("maam-a2a-elig-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let mgr = SessionManager::new(temp_dir.clone());

    let accounts = a2a_eligibility_fixture_accounts();
    let keys: Vec<AccountKey> = accounts
      .iter()
      .map(|a| AccountKey {
        provider_id: a.provider_id.clone(),
        uuid: a.uuid.clone(),
      })
      .collect();
    let mut locked = mgr.inner.lock().await;
    locked.store.accounts = accounts;
    locked
      .store
      .group_chats
      .push(a2a_eligibility_fixture_group(keys.clone()));
    // PageErr has a live page error, like a Muse page that failed to load.
    locked
      .account_page_errors
      .insert(keys[2].clone(), "page failed to load".to_string());
    let eligible = SessionManager::collect_group_eligible_members_locked(&locked, 0);
    let eligible_keys: Vec<AccountKey> =
      eligible.iter().map(|(k, _)| k.clone()).collect();
    // The manual / @mention path and (since P0) the A2A relay path both
    // call this exact helper, so they can no longer disagree: Valid and
    // Stale are in, PageErr / LoggedOut / CustomDisabled are out.
    assert_eq!(eligible_keys, vec![keys[0].clone(), keys[1].clone()]);
    let rejected = SessionManager::group_member_eligibility_rejections_locked(&locked, 0);
    assert_eq!(rejected.len(), 3);
    assert!(rejected
      .iter()
      .any(|(alias, reason)| alias == "PageErr" && reason == "account_page_error"));
    assert!(rejected
      .iter()
      .any(|(alias, reason)| alias == "LoggedOut" && reason == "logged_out"));
    assert!(rejected
      .iter()
      .any(|(alias, reason)| alias == "CustomDisabled" && reason == "provider_disabled"));
    drop(locked);
    let _ = std::fs::remove_dir_all(&temp_dir);
  }

  #[tokio::test]
  async fn a2a_does_not_skip_stale_cookie_metadata() {
    let temp_dir = std::env::temp_dir().join(format!("maam-a2a-stale-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let mgr = SessionManager::new(temp_dir.clone());

    let accounts = a2a_eligibility_fixture_accounts();
    let stale_acc = accounts[1].clone();
    let valid_acc = accounts[0].clone();
    let keys: Vec<AccountKey> = accounts
      .iter()
      .map(|a| AccountKey {
        provider_id: a.provider_id.clone(),
        uuid: a.uuid.clone(),
      })
      .collect();
    let mut locked = mgr.inner.lock().await;
    locked.store.accounts = accounts;
    locked
      .store
      .group_chats
      .push(a2a_eligibility_fixture_group(keys.clone()));
    let eligible = SessionManager::collect_group_eligible_members_locked(&locked, 0);
    let eligible_keys: Vec<AccountKey> =
      eligible.iter().map(|(k, _)| k.clone()).collect();
    // A stale cookie_expires_at_ms alone must NOT drop a member from the
    // relay: the stored value may be outdated while the session is alive.
    assert!(eligible_keys.contains(&keys[1]));
    // The join-time check is deliberately unchanged by P0: joining a group
    // still requires a fresh cookie.
    assert!(!SessionManager::is_account_group_eligible(&stale_acc, now_ms()));
    assert!(SessionManager::is_account_group_eligible(&valid_acc, now_ms()));
    drop(locked);
    let _ = std::fs::remove_dir_all(&temp_dir);
  }

  #[tokio::test]
  async fn a2a_excludes_page_error_consistently() {
    let temp_dir = std::env::temp_dir().join(format!("maam-a2a-pageerr-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let mgr = SessionManager::new(temp_dir.clone());

    let accounts = a2a_eligibility_fixture_accounts();
    let keys: Vec<AccountKey> = accounts
      .iter()
      .map(|a| AccountKey {
        provider_id: a.provider_id.clone(),
        uuid: a.uuid.clone(),
      })
      .collect();
    let mut locked = mgr.inner.lock().await;
    locked.store.accounts = accounts;
    locked
      .store
      .group_chats
      .push(a2a_eligibility_fixture_group(keys.clone()));
    locked
      .account_page_errors
      .insert(keys[2].clone(), "page failed to load".to_string());
    let excluded = SessionManager::collect_group_eligible_members_locked(&locked, 0);
    assert!(!excluded.iter().any(|(k, _)| *k == keys[2]));
    // Clearing the page error (account reload / cookie import / restart)
    // makes the member eligible again on both paths.
    locked.account_page_errors.remove(&keys[2]);
    let included = SessionManager::collect_group_eligible_members_locked(&locked, 0);
    assert!(included.iter().any(|(k, _)| *k == keys[2]));
    drop(locked);
    let _ = std::fs::remove_dir_all(&temp_dir);
  }

  #[test]
  fn a2a_respects_visited_members() {
    let speaker = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000711".to_string(),
    };
    let miu = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000712".to_string(),
    };
    let jarwo = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000713".to_string(),
    };
    let sopo = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000714".to_string(),
    };
    let members = vec![
      (speaker.clone(), "Ae-ra".to_string()),
      (miu.clone(), "Miu".to_string()),
      (jarwo.clone(), "Jarwo".to_string()),
      (sopo.clone(), "Sopo".to_string()),
    ];
    // A visited member is never targeted again in the same chain.
    let targets = SessionManager::select_a2a_relay_targets(
      "lanjut",
      &speaker,
      &members,
      &[miu.clone()],
      1,
    );
    assert_eq!(targets, vec![jarwo.clone()]);
    // Everyone visited: the chain stops.
    let none = SessionManager::select_a2a_relay_targets(
      "lanjut",
      &speaker,
      &members,
      &[speaker.clone(), miu.clone(), jarwo.clone(), sopo.clone()],
      1,
    );
    assert!(none.is_empty());
  }

  #[test]
  fn a2a_stops_at_configured_hop_limit() {
    fn cap_group(max_relay_hops: u8, free_chat: bool) -> GroupChatRecord {
      GroupChatRecord {
        id: "g-a2a-cap".to_string(),
        name: "hop cap".to_string(),
        members: Vec::new(),
        created_at_ms: 1,
        messages: Vec::new(),
        shared_context: String::new(),
        shared_skills: Vec::new(),
        member_roles: Vec::new(),
        workflow_mode: GroupWorkflowMode::A2aRelay,
        max_relay_hops,
        thread_bindings: Vec::new(),
        free_chat,
        moderator: None,
      }
    }
    assert_eq!(SessionManager::effective_relay_cap(&cap_group(2, false)), 2);
    assert_eq!(SessionManager::effective_relay_cap(&cap_group(3, false)), 3);
    assert_eq!(SessionManager::effective_relay_cap(&cap_group(1, false)), 1);
    // Out-of-range settings clamp to 1..=3.
    assert_eq!(SessionManager::effective_relay_cap(&cap_group(0, false)), 1);
    assert_eq!(SessionManager::effective_relay_cap(&cap_group(9, false)), 3);
    // Free chat may relay up to 10 hops regardless of the setting.
    assert_eq!(SessionManager::effective_relay_cap(&cap_group(2, true)), 10);
  }

  #[test]
  fn a2a_explicit_mention_gets_priority() {
    let aera = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000721".to_string(),
    };
    let miu = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000722".to_string(),
    };
    let jarwo = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000723".to_string(),
    };
    let sopo = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000724".to_string(),
    };
    let members = vec![
      (aera.clone(), "Ae-ra".to_string()),
      (miu.clone(), "Miu".to_string()),
      (jarwo.clone(), "Jarwo".to_string()),
      (sopo.clone(), "Sopo".to_string()),
    ];
    // An explicit @mention jumps the queue even though Miu is first.
    let targets = SessionManager::select_a2a_relay_targets(
      "setuju, @Sopo lanjut",
      &aera,
      &members,
      &[aera.clone()],
      1,
    );
    assert_eq!(targets, vec![sopo.clone()]);
    // No mention: the first unvisited member in order.
    let targets = SessionManager::select_a2a_relay_targets(
      "lanjut",
      &aera,
      &members,
      &[aera.clone()],
      1,
    );
    assert_eq!(targets, vec![miu.clone()]);
    // @all: everyone unvisited, capped by max_per_hop.
    let targets = SessionManager::select_a2a_relay_targets(
      "@all lanjut",
      &aera,
      &members,
      &[aera.clone()],
      2,
    );
    assert_eq!(targets, vec![miu.clone(), jarwo.clone()]);
  }

  #[cfg(desktop)]
  #[tokio::test]
  async fn a2a_relay_prompt_tells_members_not_to_repeat() {
    let temp_dir = std::env::temp_dir().join(format!("maam-a2a-norepeat-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&temp_dir).unwrap();
    let mgr = SessionManager::new(temp_dir.clone());

    let aera = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000731".to_string(),
    };
    let miu = AccountKey {
      provider_id: ProviderId::muse(),
      uuid: "00000000-0000-4000-8000-000000000732".to_string(),
    };
    let mut aera_acc = make_test_account(ProviderId::muse(), &aera.uuid, "Ae-ra");
    aera_acc.auth_state = AuthState::Authenticated;
    let mut miu_acc = make_test_account(ProviderId::muse(), &miu.uuid, "Miu");
    miu_acc.auth_state = AuthState::Authenticated;
    {
      let mut locked = mgr.inner.lock().await;
      locked.store.accounts = vec![aera_acc, miu_acc];
      locked.store.group_chats.push(GroupChatRecord {
        id: "g-a2a-norepeat".to_string(),
        name: "no repeat".to_string(),
        members: vec![aera.clone(), miu.clone()],
        created_at_ms: 1,
        messages: Vec::new(),
        shared_context: String::new(),
        shared_skills: Vec::new(),
        member_roles: Vec::new(),
        workflow_mode: GroupWorkflowMode::A2aRelay,
        max_relay_hops: 2,
        thread_bindings: Vec::new(),
        free_chat: false,
        moderator: None,
      });
    }
    let (_, _, full, _) = mgr
      .build_turn_prompt_for_member(
        "g-a2a-norepeat",
        &aera,
        11,
        "msg-a-1",
        "msg-u-1",
        "Please relay-respond to the previous hop's collaboration result from 「Miu」:\nLaporan kelar.",
        Some("A2A Relay Hop 1"),
        1,
      )
      .await
      .unwrap();
    // The relay template tells members not to repeat anything already
    // said, and the existing relay markers are intact.
    assert!(full.contains("[Relay Reply Style]"));
    assert!(full.contains("Do not repeat anything already said in this conversation"));
    assert!(full.contains("[Relay Marker Instructions]"));
    assert!(full.contains("[Current Question]"));
    let _ = std::fs::remove_dir_all(&temp_dir);
  }
}
