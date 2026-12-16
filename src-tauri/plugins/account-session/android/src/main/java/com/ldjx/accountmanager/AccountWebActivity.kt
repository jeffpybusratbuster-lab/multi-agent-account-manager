package com.ldjx.accountmanager

import android.Manifest
import android.annotation.SuppressLint
import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.MutableContextWrapper
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Message
import android.text.TextUtils
import android.util.Base64
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.webkit.DownloadListener
import android.webkit.JavascriptInterface
import android.webkit.MimeTypeMap
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.URLUtil
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AlertDialog
import androidx.appcompat.app.AppCompatActivity
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.lifecycle.Lifecycle
import androidx.webkit.ProxyConfig
import androidx.webkit.ProxyController
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.InputStream
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.URL
import java.net.URLDecoder
import java.util.UUID
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicLong

class AccountWebActivity : AppCompatActivity() {

    private lateinit var headerTitleView: TextView
    private lateinit var backBtn: Button
    private lateinit var refreshBtn: Button
    private lateinit var closePopupBtn: Button
    private lateinit var mainWebContainer: FrameLayout
    private lateinit var loadingView: ProgressBar
    private lateinit var popupOverlayRoot: LinearLayout
    private lateinit var popupDomainLabel: TextView
    private lateinit var popupWebContainer: FrameLayout
    private lateinit var downloadBannerRoot: LinearLayout
    private lateinit var downloadBannerText: TextView
    private lateinit var downloadOpenBtn: Button
    private lateinit var downloadDirBtn: Button
    private lateinit var fullscreenContainer: FrameLayout
    private var customView: View? = null
    private var customViewCallback: WebChromeClient.CustomViewCallback? = null

    private var currentSpec: AndroidAccountSessionSpec? = null
    private var mainWebView: WebView? = null
    private var committedAuthority: String? = null
    private var popupWebView: WebView? = null
    private var mainInputEnabled: Boolean = false
    private var popupInputEnabled: Boolean = false
    private var closingFromManager: Boolean = false
    private var capturedIdentityHint: String? = null
    private var pendingFilePathCallback: ValueCallback<Array<Uri>>? = null
    private var pendingWebPermissionRequest: PermissionRequest? = null
    private var pendingWebPermissionAllowedResources: Array<String>? = null
    private val uiHandler = Handler(Looper.getMainLooper())
    private var identityProbeRunnable: Runnable? = null
    private var probeAwaitingConfirm: Boolean = false
    private val downloadExecutor = Executors.newSingleThreadExecutor()
    private val probeExecutor = Executors.newCachedThreadPool()
    private val activeSessionGeneration = AtomicLong(1L)
    private val blobLock = Any()
    private val pendingBlobTokens = HashMap<String, BlobInitMeta>()
    private val activeBlobSessions = HashMap<String, BlobTransferSession>()
    private val blobBridge = AndroidBlobDownloadBridge()
    private val desktopBridge = AndroidDesktopBridge()
    private var downloadBannerHideRunnable: Runnable? = null
    private var lastDownloadedUri: Uri? = null
    private var lastDownloadedMime: String = "*/*"
    private var lastDownloadedFallbackDir: File? = null

    private data class BlobInitMeta(
        val generation: Long,
        val defaultName: String,
        val fallbackMime: String,
    )

    private data class BlobTransferSession(
        val token: String,
        val generation: Long,
        val defaultName: String,
        val tempFile: File,
        val stream: FileOutputStream,
        var mimeType: String,
        var hintName: String,
        var totalBytes: Long = 0L,
    )

    private val fileChooserLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        val callback = pendingFilePathCallback ?: return@registerForActivityResult
        pendingFilePathCallback = null
        if (result.resultCode != RESULT_OK) {
            callback.onReceiveValue(null)
            return@registerForActivityResult
        }
        val data = result.data
        val clip = data?.clipData
        val uris = if (clip != null && clip.itemCount > 0) {
            Array(clip.itemCount) { i -> clip.getItemAt(i).uri }
        } else {
            WebChromeClient.FileChooserParams.parseResult(result.resultCode, data)
        }
        callback.onReceiveValue(uris)
    }

    private val mediaPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions()
    ) { _ ->
        val req = pendingWebPermissionRequest ?: return@registerForActivityResult
        val targetResources = pendingWebPermissionAllowedResources ?: emptyArray()
        pendingWebPermissionRequest = null
        pendingWebPermissionAllowedResources = null
        val granted = targetResources.filter { res ->
            when (res) {
                PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID -> true
                PermissionRequest.RESOURCE_AUDIO_CAPTURE ->
                    ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
                PermissionRequest.RESOURCE_VIDEO_CAPTURE ->
                    ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED
                else -> false
            }
        }.toTypedArray()
        if (granted.isNotEmpty()) {
            runCatching { req.grant(granted) }.onFailure { runCatching { req.deny() } }
        } else {
            runCatching { req.deny() }
        }
    }

    companion object {
        private var proxyOwner: java.lang.ref.WeakReference<AccountWebActivity>? = null

        private const val QUOTA_HOOK_INIT_SCRIPT = """
            (() => {
              try {
                if (location.protocol !== 'https:') return;
                if (window !== window.top) return;
                if (window.__maamNetHooked) return;
                window.__maamNetHooked = true;
                const initHost = (location.hostname || '').toLowerCase();
                const isPrimaryHost = initHost === 'muse.ai' || initHost.endsWith('.muse.ai') || initHost === 'app.hark.com' || initHost.endsWith('.hark.com') || initHost === 'cue.im' || initHost.endsWith('.cue.im') || initHost === 'manus.im' || initHost.endsWith('.manus.im') || initHost === 'doubao.com' || initHost.endsWith('.doubao.com');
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
                window.__maamRefreshHarkQuota = async (force) => {
                  if (window.__maamQuotaInflight) return;
                  const now = Date.now();
                  if (!force && window.__maamQuotaFetchedAt && now - window.__maamQuotaFetchedAt < 90000) return;
                  const curHost = (location.hostname || '').toLowerCase();
                  if (curHost !== 'app.hark.com' && !curHost.endsWith('.hark.com')) return;
                  window.__maamQuotaInflight = true;
                  try {
                    const fetchFn = window.__maamOrigFetch || window.fetch;
                    const res = await fetchFn.call(window, '/api/billing/summary', {
                      credentials: 'include',
                      headers: { Accept: 'application/json' }
                    });
                    if (res && res.ok) {
                      const data = await res.json();
                      const mapped = mapHarkSub(data);
                      if (mapped) {
                        window.__maamQuotaFetchedAt = Date.now();
                        saveDetail(mapped);
                      }
                    }
                    if (!window.__maamApiEmail) {
                      try {
                        const profRes = await fetchFn.call(window, '/api/profile', {
                          credentials: 'include',
                          headers: { Accept: 'application/json' }
                        });
                        if (profRes && profRes.ok) {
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
                };
                const inspectNode = (node, depth, skipSub) => {
                  if (!node || typeof node !== 'object' || depth > 6) return;
                  if (Array.isArray(node)) {
                    for (let i = 0; i < node.length && i < 15; i++) inspectNode(node[i], depth + 1, skipSub);
                    return;
                  }
                  if (typeof node.email === 'string' && /^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$/.test(node.email.trim())) {
                    window.__maamApiEmail = node.email.trim().toLowerCase();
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
                  for (let i = 0; i < keys.length && i < 24; i++) {
                    const v = node[keys[i]];
                    if (v && typeof v === 'object') inspectNode(v, depth + 1, nextSkipSub);
                  }
                };
                const inspectText = (txt) => {
                  if (typeof txt !== 'string' || txt.length < 2 || txt.length > 600000) return;
                  if (!/percent_used|percentUsed|quota_status|quotaStatus|usage_row_value_label|usageRowValueLabel|topup_balance|topupBalance|remaining_credits|credit_balance|out_of_credits|UNLIMITED|email|credits|allowance|balance|usage|tokens|billing|subscription|harkTokens|dailyLimit|dailyUsed|poolLimit|poolUsed|dailyResetsAt|poolResetsAt|meters/i.test(txt)) return;
                  try {
                    inspectNode(JSON.parse(txt), 0, false);
                    return;
                  } catch (_) {}
                  const lines = txt.split('\n');
                  for (let i = 0; i < lines.length && i < 80; i++) {
                    const idx = lines[i].indexOf(':');
                    if (idx > 0 && idx < 12) {
                      const rest = lines[i].slice(idx + 1).trim();
                      if (rest.startsWith('{') || rest.startsWith('[')) {
                        try { inspectNode(JSON.parse(rest), 0, false); } catch (_) {}
                      }
                    }
                  }
                };
                if (isPrimaryHost) {
                  const origFetch = window.fetch;
                  if (typeof origFetch === 'function') {
                    window.__maamOrigFetch = origFetch;
                    const UPLOAD_PATH_RE = /\/(?:fs\/|upload|files\/|attachments?\/|media\/|presign|blob)/i;
                    const isBinaryReqBody = (body) => {
                      if (!body) return false;
                      try {
                        if (typeof FormData !== 'undefined' && body instanceof FormData) return true;
                        if (typeof Blob !== 'undefined' && body instanceof Blob) return true;
                        if (body instanceof ArrayBuffer || ArrayBuffer.isView(body)) return true;
                        if (typeof ReadableStream !== 'undefined' && body instanceof ReadableStream) return true;
                      } catch (_) {}
                      return false;
                    };
                    window.fetch = function(...args) {
                      const reqUrl = typeof args[0] === 'string' ? args[0] : (args[0] && args[0].url) || '';
                      const reqInit = args[1];
                      const reqMethod = String((reqInit && reqInit.method) || (args[0] && args[0].method) || 'GET').toUpperCase();
                      const isUploadReq = reqMethod === 'PUT' || isBinaryReqBody(reqInit && reqInit.body);
                      const p = origFetch.apply(this, args);
                      p.then((res) => {
                        try {
                          let reqPath = '';
                          try {
                            const parsedUrl = new URL(reqUrl || '', location.origin);
                            if (parsedUrl.origin === location.origin || parsedUrl.hostname === 'api.manus.im') {
                              reqPath = parsedUrl.pathname;
                            }
                          } catch (_) {}
                          const ct = (res.headers && res.headers.get('content-type')) || '';
                          const contentLen = parseInt((res.headers && res.headers.get('content-length')) || '0', 10) || 0;
                          const skipBodyClone = !reqPath || isUploadReq || res.bodyUsed || contentLen > 1048576 || UPLOAD_PATH_RE.test(reqPath);
                          if (!skipBodyClone && !ct.includes('event-stream') && !ct.includes('ndjson') && !ct.includes('stream') && (ct.includes('json') || ct.includes('text'))) {
                            res.clone().text().then(inspectText).catch(() => {});
                          }
                          if (reqUrl.includes('/api/messages') && initHost.endsWith('hark.com')) {
                            clearTimeout(window.__maamPostHarkChatTimer);
                            window.__maamPostHarkChatTimer = setTimeout(() => {
                              if (typeof window.__maamRefreshHarkQuota === 'function') {
                                window.__maamRefreshHarkQuota(true);
                              }
                            }, 6000);
                          }
                        } catch (_) {}
                      }).catch(() => {});
                      return p;
                    };
                  }
                  const OrigWS = window.WebSocket;
                  const skipWsHook = ['muse.ai', 'metaaivm.com', 'ecto1usercontent.com', 'metaaiusercontent.com', 'hatch.ai', 'meta.ai', 'meta.com'].some((d) => initHost === d || initHost.endsWith('.' + d));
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
                }
              } catch (_) {}
            })();
        """

        private const val ANDROID_DOWNLOAD_BRIDGE_NAME = "__maamAndroidDownload"
        private const val MAX_BLOB_DOWNLOAD_BYTES = 256L * 1024L * 1024L
        private const val BLOB_DOWNLOAD_INIT_SCRIPT = """
            (() => {
              try {
                if (window !== window.top || window.__maamBlobDownloads) return;
                const objectUrls = new Map();
                const downloads = new Map();
                window.__maamBlobDownloads = downloads;
                const createObjectURL = URL.createObjectURL.bind(URL);
                const revokeObjectURL = URL.revokeObjectURL.bind(URL);
                URL.createObjectURL = (object) => {
                  const url = createObjectURL(object);
                  if (object instanceof Blob) objectUrls.set(url, object);
                  return url;
                };
                URL.revokeObjectURL = (url) => {
                  objectUrls.delete(String(url));
                  return revokeObjectURL(url);
                };
                const remember = (link) => {
                  const url = link?.href;
                  if (!url || !url.startsWith('blob:')) return;
                  const expiresAt = Date.now() + 15000;
                  downloads.set(url, { name: link.download, blob: objectUrls.get(url), expiresAt });
                  setTimeout(() => {
                    if (downloads.get(url)?.expiresAt === expiresAt) downloads.delete(url);
                  }, 15000);
                };
                const click = HTMLAnchorElement.prototype.click;
                HTMLAnchorElement.prototype.click = function () {
                  remember(this);
                  return click.call(this);
                };
                document.addEventListener('click', (event) => {
                  const path = typeof event.composedPath === 'function' ? event.composedPath() : null;
                  let link = path ? path.find((el) => el instanceof HTMLAnchorElement && el.hasAttribute('href')) : null;
                  if (!link) link = event.target?.closest?.('a[href]');
                  if (link instanceof HTMLAnchorElement) remember(link);
                }, true);
              } catch (_) {}
            })();
        """

        private val DOWNLOAD_HINT_EXTENSIONS = setOf(
            "pdf", "zip", "rar", "7z", "tar", "gz", "tgz",
            "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "ico",
            "mp4", "mov", "webm", "mkv", "avi", "mp3", "wav", "m4a", "ogg", "flac",
            "csv", "tsv", "json", "txt", "md", "xml", "yaml", "yml",
            "doc", "docx", "xls", "xlsx", "ppt", "pptx", "apk",
        )

        private fun sanitizeAndroidUserAgent(raw: String): String {
            return raw
                .replace("; wv)", ")")
                .replace(Regex("""Version/\d+(?:\.\d+)*\s+"""), "")
        }

        private fun parseContentDispositionFilename(header: String?): String? {
            if (header.isNullOrBlank()) return null
            val extMatch = Regex("""filename\*\s*=\s*(?:UTF-8|utf-8)''([^;\r\n]+)""").find(header)
            if (extMatch != null) {
                val decoded = runCatching {
                    URLDecoder.decode(extMatch.groupValues[1].trim().trim('"', '\''), "UTF-8")
                }.getOrNull()?.trim()
                if (!decoded.isNullOrEmpty()) return decoded
            }
            val plainMatch = Regex("""filename\s*=\s*(?:"([^"\r\n]+)"|([^;\r\n]+))""", RegexOption.IGNORE_CASE).find(header)
            val raw = plainMatch?.groupValues?.get(1)?.ifEmpty { plainMatch.groupValues[2] }?.trim()
            return raw?.trim('"', '\'')?.takeIf { it.isNotEmpty() }
        }

        private fun sanitizeDownloadFilename(rawName: String?, mimeType: String?): String {
            val cleaned = (rawName ?: "")
                .substringAfterLast('/')
                .substringAfterLast('\\')
                .replace(Regex("""[\r\n\t\u0000-\u001F]"""), "")
                .replace(Regex("""[:*?"<>|]"""), "_")
                .trim()
                .trimStart('.')
            val base = if (cleaned.isEmpty()) "download_${System.currentTimeMillis()}" else cleaned
            val cleanMime = mimeType?.substringBefore(';')?.trim()?.lowercase().orEmpty()
            val hasExt = base.contains('.') && base.substringAfterLast('.').length in 1..8
            if (!hasExt && cleanMime.isNotEmpty() && cleanMime != "application/octet-stream") {
                val ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(cleanMime)
                if (!ext.isNullOrEmpty()) {
                    return "$base.$ext"
                }
            }
            return base
        }

        private fun resolveMimeType(filename: String, declaredMime: String?): String {
            val trimmed = declaredMime?.substringBefore(';')?.trim()?.lowercase().orEmpty()
            if (trimmed.isNotEmpty() && trimmed != "application/octet-stream") {
                return trimmed
            }
            val ext = filename.substringAfterLast('.', "").lowercase()
            if (ext.isNotEmpty()) {
                MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext)?.let { return it }
            }
            return trimmed.ifEmpty { "application/octet-stream" }
        }

        private fun shouldInterceptUrlAsDownload(uri: Uri?, checkExtension: Boolean): Boolean {
            if (uri == null) return false
            val scheme = uri.scheme?.lowercase().orEmpty()
            if (scheme == "data") return true
            if (scheme != "https" && scheme != "http") return false
            val queryNames = runCatching { uri.queryParameterNames }.getOrDefault(emptySet())
            if (queryNames.any {
                    it.equals("response-content-disposition", ignoreCase = true) ||
                        it.equals("content-disposition", ignoreCase = true) ||
                        it.equals("rscd", ignoreCase = true) ||
                        it.equals("download", ignoreCase = true) ||
                        it.equals("x-amz-signature", ignoreCase = true)
                }
            ) {
                return true
            }
            val disp = runCatching { uri.getQueryParameter("response-content-disposition") }.getOrNull().orEmpty()
            if (disp.contains("attachment", ignoreCase = true)) {
                return true
            }
            if (checkExtension) {
                val lastSeg = uri.lastPathSegment.orEmpty().lowercase()
                val ext = lastSeg.substringAfterLast('.', "")
                if (ext in DOWNLOAD_HINT_EXTENSIONS) {
                    return true
                }
            }
            return false
        }

        private fun isSameSiteOrAllowedHost(initialHost: String?, targetHost: String?, allowedHosts: List<String>): Boolean {
            if (initialHost.isNullOrBlank() || targetHost.isNullOrBlank()) return false
            val a = initialHost.lowercase()
            val b = targetHost.lowercase()
            if (a == b) return true
            for (allowed in allowedHosts) {
                if (allowed == "*") continue
                val clean = allowed.lowercase()
                val aMatch = a == clean || a.endsWith(".$clean")
                val bMatch = b == clean || b.endsWith(".$clean")
                if (aMatch && bMatch) return true
            }
            return false
        }

        private const val IDENTITY_PROBE_SCRIPT = QUOTA_HOOK_INIT_SCRIPT + BLOB_DOWNLOAD_INIT_SCRIPT + """
            (() => {
              try {
                if (!window.__maamHooked) {
                  window.__maamHooked = true;
                  const saveVal = (el) => {
                    if (!el || typeof el.value !== 'string') return;
                    const v = el.value.trim();
                    if (/^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$/.test(v)) {
                      window.__maamTyped = v.toLowerCase();
                      try { sessionStorage.setItem('__maam_typed_identity__', window.__maamTyped); } catch (_) {}
                    }
                  };
                  document.addEventListener('input', (e) => saveVal(e.target), true);
                  document.addEventListener('change', (e) => saveVal(e.target), true);
                }
                document.querySelectorAll('input').forEach((el) => {
                  const v = (el.value || '').trim();
                  if (/^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$/.test(v)) {
                    window.__maamTyped = v.toLowerCase();
                    try { sessionStorage.setItem('__maam_typed_identity__', window.__maamTyped); } catch (_) {}
                  }
                });
                let typed = window.__maamTyped || '';
                try { typed = typed || sessionStorage.getItem('__maam_typed_identity__') || ''; } catch (_) {}
                const host = (location.hostname || '').toLowerCase();
                const path = (location.pathname || '').toLowerCase();
                const isCustom = Boolean(window.__maamIsCustom);
                const customHost = (window.__maamCustomHost || '').toLowerCase();
                const matchesDomain = (h, d) => Boolean(d) && (h === d || h.endsWith('.' + d));
                const baseDomain = (h) => {
                  const parts = (h || '').split('.').filter(Boolean);
                  return parts.length >= 2 ? parts.slice(-2).join('.') : h;
                };
                const customBase = isCustom ? baseDomain(customHost) : '';
                const isPrimary = isCustom
                  ? (matchesDomain(host, customHost) || matchesDomain(host, customBase))
                  : (host === 'muse.ai' || host.endsWith('.muse.ai') || host === 'app.hark.com' || host.endsWith('.hark.com') || host === 'cue.im' || host.endsWith('.cue.im') || host === 'manus.im' || host.endsWith('.manus.im') || host === 'doubao.com' || host.endsWith('.doubao.com'));
                const isExternalLoginHost =
                  host === 'meta.com' || host.endsWith('.meta.com') ||
                  host === 'facebook.com' || host.endsWith('.facebook.com') ||
                  host === 'appleid.apple.com' ||
                  (isCustom && (
                    matchesDomain(host, 'auth.openai.com') ||
                    matchesDomain(host, 'auth0.openai.com') ||
                    matchesDomain(host, 'accounts.anthropic.com') ||
                    matchesDomain(host, 'accounts.x.ai') ||
                    matchesDomain(host, 'login.microsoftonline.com') ||
                    matchesDomain(host, 'login.live.com') ||
                    matchesDomain(host, 'accounts.google.com')
                  ));
                const makeLoggedOut = () => {
                  window.__maamQuota = null;
                  window.__maamQuotaDetail = null;
                  try {
                    localStorage.removeItem('__maam_cached_quota__');
                    localStorage.removeItem('__maam_cached_quota_detail_v2__');
                  } catch (_) {}
                  return JSON.stringify({ auth: false, loggedOut: true, typed, email: '' });
                };
                const makeLoading = () => JSON.stringify({ auth: false, loggedOut: false, typed, email: '' });
                if (document.readyState === 'loading') {
                  return makeLoading();
                }
                const loginInputs = document.querySelectorAll('input[type="email"], input[type="password"], input[autocomplete="one-time-code"], input[placeholder*="邮箱"], input[placeholder*="手机"], input[placeholder*="email" i], input[placeholder*="phone" i]');
                const hasVisibleLoginInput = () => {
                  for (const inp of loginInputs) {
                    if (inp.disabled || inp.readOnly) continue;
                    const r = inp.getBoundingClientRect();
                    if (r.width > 20 && r.height > 15) return true;
                  }
                  return false;
                };
                const hasChatComposer = Array.from(document.querySelectorAll('textarea, [contenteditable="true"]')).some((el) => {
                  if (el.disabled || el.readOnly) return false;
                  const r = el.getBoundingClientRect();
                  return r.width > 120 && r.height > 20;
                });
                if (isExternalLoginHost) {
                  if (/^\/(login|signin|signup|auth)\b/.test(path) || hasVisibleLoginInput()) {
                    return makeLoggedOut();
                  }
                  return makeLoading();
                }
                if (!isPrimary) {
                  return makeLoading();
                }
                if (host === 'cue.im' || host.endsWith('.cue.im')) {
                  const hasCueTok = /(?:^|;\s*)(?:cue_session_id|session_id)=[^;]+/.test(document.cookie || '');
                  if (path === '/' || path === '') {
                    if (!hasCueTok) {
                      location.replace('/login?from=desktop&type=signIn&desktopAgents=1&redirectUrl=' + encodeURIComponent('https://cue.im/login-success?desktopAgents=1&agentsScheme=cue'));
                      return makeLoggedOut();
                    }
                    location.replace('/login-success?desktopAgents=1&agentsScheme=cue');
                    return makeLoading();
                  }
                }
                if (/^\/(login|signin|signup|auth|sso|verify-phone)(?:\/|$)/.test(path)) {
                  return makeLoggedOut();
                }
                const bodyText = (document.body && document.body.innerText) || '';
                const isDomLoginSuspected =
                  (!hasChatComposer && !/^\/(settings|profile|account)\b/.test(path) && hasVisibleLoginInput()) ||
                  (!hasChatComposer && /登录或创建账户|Log in or sign up|Sign in to|登录以继续|通过 Google 继续|Continue with Google|通过 Apple 继续|Continue with Apple/i.test(bodyText));
                if (isDomLoginSuspected) {
                  if (host.endsWith('muse.ai')) {
                    const mState = window.__maamMuseAuth || (window.__maamMuseAuth = { status: 'unknown', checkedAt: 0, inflight: false });
                    const nowMuseTs = Date.now();
                    if (!mState.inflight && (!mState.checkedAt || nowMuseTs - mState.checkedAt > 8000)) {
                      mState.inflight = true;
                      const fetchFn = window.__maamOrigFetch || window.fetch;
                      fetchFn.call(window, '/api/auth/check', {
                        method: 'POST',
                        credentials: 'include',
                        cache: 'no-store'
                      }).then(r => {
                        mState.checkedAt = Date.now();
                        if (r && (r.status === 401 || r.status === 403)) {
                          mState.status = 'invalid';
                        } else if (r && r.ok) {
                          mState.status = 'ok';
                        }
                      }).catch(() => {
                        mState.checkedAt = Date.now();
                      }).finally(() => {
                        mState.inflight = false;
                      });
                    }
                    if (mState.status === 'invalid') {
                      return makeLoggedOut();
                    }
                    if (mState.status !== 'ok') {
                      return makeLoading();
                    }
                  } else {
                    return makeLoggedOut();
                  }
                }
                if (document.readyState !== 'complete') {
                  return makeLoading();
                }
                if (host === 'doubao.com' || host.endsWith('.doubao.com')) {
                  const dbState = window.__maamDoubaoAuth || (window.__maamDoubaoAuth = { status: 'unknown', checkedAt: 0, inflight: false, name: '', avatar: '' });
                  const nowTs = Date.now();
                  if (!dbState.inflight && (!dbState.checkedAt || nowTs - dbState.checkedAt > 8000)) {
                    dbState.inflight = true;
                    const fetchFn = window.__maamOrigFetch || window.fetch;
                    fetchFn.call(window, 'https://www.doubao.com/passport/account/info/v2/?aid=1068172', {
                      credentials: 'include',
                      cache: 'no-store'
                    }).then(r => (r && r.ok ? r.json() : null)).then(j => {
                      dbState.checkedAt = Date.now();
                      const uid = j && j.data && j.data.user_id_str ? String(j.data.user_id_str).trim() : '';
                      if (j && j.message === 'success' && uid) {
                        dbState.status = 'ok';
                        dbState.name = String(j.data.screen_name || j.data.name || j.data.mobile || '').trim();
                        dbState.avatar = String(j.data.avatar_url || '').trim();
                      } else {
                        dbState.status = 'invalid';
                      }
                    }).catch(() => {
                      dbState.checkedAt = Date.now();
                    }).finally(() => {
                      dbState.inflight = false;
                    });
                  }
                  if (dbState.status === 'invalid') {
                    return makeLoggedOut();
                  }
                  if (dbState.status !== 'ok') {
                    return makeLoading();
                  }
                  return JSON.stringify({ auth: true, loggedOut: false, typed: dbState.name || typed, email: '', avatar: dbState.avatar || '', quotaText: '', quotaPct: null, quotaDetail: '' });
                }
                const bad = /^(support|privacy|help|legal|press|noreply|no-reply|info|security|contact|abuse|feedback|sales|terms)@/i;
                const re = /[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}/g;
                const candidates = [];
                if (window.__maamApiEmail) candidates.push(window.__maamApiEmail);
                document.querySelectorAll('[data-email],[aria-label*="@"],[title*="@"],a[href^="mailto:"]').forEach((el) => {
                  const raw = (el.getAttribute('data-email') || el.getAttribute('aria-label') || el.getAttribute('title') || el.getAttribute('href') || '').replace(/^mailto:/i, '');
                  const m = raw.match(re);
                  if (m) candidates.push(...m);
                });
                try {
                  for (let i = 0; i < localStorage.length; i++) {
                    const k = localStorage.key(i);
                    const val = k ? localStorage.getItem(k) : '';
                    if (val && val.includes('@') && val.length < 4000) {
                      const m = val.match(re);
                      if (m) candidates.push(...m);
                    }
                  }
                } catch (_) {}
                const textMatches = bodyText.match(re);
                if (textMatches) candidates.push(...textMatches);
                const extractAvatar = () => {
                  const list = document.querySelectorAll('[data-hatch-media-owner="avatar-layer"], [data-hatch-avatar-host] img, [data-hatch-avatar-host] video, [class*="hatch-avatar"] img, [class*="avatar" i] img');
                  for (const el of list) {
                    if (el.closest && el.closest('.landing-rebus-avatar-slot')) continue;
                    const r = el.getBoundingClientRect();
                    if (r.width < 16 || r.height < 16 || r.width > 520) continue;
                    try {
                      const sw = el.tagName === 'VIDEO' ? el.videoWidth : el.naturalWidth;
                      const sh = el.tagName === 'VIDEO' ? el.videoHeight : el.naturalHeight;
                      if (!sw || !sh) continue;
                      const c = document.createElement('canvas');
                      c.width = 72; c.height = 72;
                      const ctx = c.getContext('2d');
                      if (!ctx) continue;
                      const side = Math.min(sw, sh);
                      ctx.drawImage(el, (sw - side) / 2, (sh - side) / 2, side, side, 0, 0, 72, 72);
                      const px = ctx.getImageData(0, 0, 72, 72).data;
                      let vis = 0;
                      for (let i = 3; i < px.length; i += 64) { if (px[i] > 12 && ++vis >= 4) break; }
                      if (vis < 4) continue;
                      const d = c.toDataURL('image/webp', 0.85);
                      if (d && d.startsWith('data:image/')) return d;
                    } catch (_) {}
                  }
                  return '';
                };
                if ((host === 'cue.im' || host.endsWith('.cue.im') || host === 'manus.im' || host.endsWith('.manus.im')) && !window.__maamApiEmail && !window.__maamCueIdInflight) {
                  window.__maamCueIdInflight = true;
                  const fetchFn = window.__maamOrigFetch || window.fetch;
                  const mTok = (document.cookie || '').match(/(?:^|;\s*)(?:cue_session_id|session_id)=([^;]+)/);
                  const tok = mTok ? decodeURIComponent(mTok[1]).trim() : '';
                  Promise.resolve(tok ? fetchFn.call(window, 'https://api.manus.im/user.v1.UserService/UserInfo', {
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
                  }) : null).then(r => (r && r.ok ? r.json() : null)).then(j => {
                    if (j && typeof j.email === 'string' && j.email.includes('@')) {
                      window.__maamApiEmail = j.email.trim().toLowerCase();
                    }
                  }).catch(() => {}).finally(() => {
                    window.__maamCueIdInflight = false;
                  });
                }
                if ((host === 'muse.ai' || host.endsWith('.muse.ai')) && !window.__maamQuotaInflight && (!window.__maamQuotaFetchedAt || Date.now() - window.__maamQuotaFetchedAt > 90000)) {
                  const tpGlobal = globalThis.TURBOPACK;
                  if (tpGlobal && !Array.isArray(tpGlobal) && typeof tpGlobal.push === 'function') {
                    window.__maamQuotaInflight = true;
                    (async () => {
                      try {
                        if (!window.__maamTp) {
                          tpGlobal.push(['__maam_init__', 999999991, (ctx) => { window.__maamTp = ctx; }]);
                          tpGlobal.push(['__maam_run__', { otherChunks: [], runtimeModuleIds: [999999991] }]);
                        }
                        const tp = window.__maamTp;
                        if (!tp) return;
                        if (!window.__maamSubActionId && !window.__maamScriptsScanned) {
                          window.__maamScriptsScanned = true;
                          const fetchFn = window.__maamOrigFetch || window.fetch;
                          for (const sc of document.querySelectorAll('script[src*="/_next/static/"]')) {
                            if (!sc.src) continue;
                            try {
                              const txt = await fetchFn.call(window, sc.src, { cache: 'force-cache' }).then((r) => r.text());
                              const mPre = txt.match(/\.A\((\d+)\)\.then\(\(\{preloadHatchSettingsData\b/);
                              if (mPre) window.__maamPreloadModId = parseInt(mPre[1], 10);
                              const mAct = txt.match(/createServerReference\)\("([0-9a-f]{32,64})"[^)]*"fetchSubscriptionAction"\)/);
                              if (mAct) window.__maamSubActionId = mAct[1];
                            } catch (_) {}
                          }
                        }
                        if (window.__maamPreloadModId && !window.__maamSubActionId && typeof tp.A === 'function') {
                          const origPush = tpGlobal.push.bind(tpGlobal);
                          tpGlobal.push = (...items) => {
                            for (const ch of items) {
                              if (!Array.isArray(ch)) continue;
                              for (let i = 0; i < ch.length; i++) {
                                if (typeof ch[i] === 'function') {
                                  const src = String(ch[i]);
                                  const m = src.match(/createServerReference\)\("([0-9a-f]{32,64})"[^)]*"fetchSubscriptionAction"\)/);
                                  if (m) window.__maamSubActionId = m[1];
                                }
                              }
                            }
                            return origPush(...items);
                          };
                          await tp.A(window.__maamPreloadModId).catch(() => {});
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
                        if (callServerFn && aid && typeof window.__maamMapSub === 'function') {
                          const res = await callServerFn(aid, [{ includeAgreement: true }]);
                          const mapped = window.__maamMapSub(res);
                          if (mapped) {
                            window.__maamQuotaFetchedAt = Date.now();
                            if (typeof window.__maamSaveDetail === 'function') {
                              window.__maamSaveDetail(mapped);
                            } else {
                              window.__maamQuotaDetail = mapped;
                              try { localStorage.setItem('__maam_cached_quota_detail_v2__', JSON.stringify(mapped)); } catch (_) {}
                            }
                          }
                        }
                      } catch (_) {
                      } finally {
                        window.__maamQuotaInflight = false;
                      }
                    })();
                  }
                }
                if ((host === 'app.hark.com' || host.endsWith('.hark.com')) && typeof window.__maamRefreshHarkQuota === 'function') {
                  window.__maamRefreshHarkQuota(false);
                }
                let qText = isCustom ? '' : '正在同步额度…';
                let qPct = -1;
                let qDetailStr = '';
                let dObj = isCustom ? null : (window.__maamQuotaDetail || null);
                if (!isCustom && !dObj) {
                  try {
                    const cached = localStorage.getItem('__maam_cached_quota_detail_v2__');
                    if (cached) dObj = JSON.parse(cached);
                  } catch (_) {}
                }
                if ((!dObj || !dObj.planLabel) && host.endsWith('hark.com')) {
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
                    dObj = dPct !== null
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
                    if (typeof window.__maamSaveDetail === 'function') window.__maamSaveDetail(dObj);
                  }
                }
                if ((!dObj || !dObj.planLabel) && host.endsWith('hark.com')) {
                  const creditEls = document.querySelectorAll('[class*="credit" i], [class*="usage" i], [data-testid*="credit"], [data-testid*="usage"]');
                  for (const el of creditEls) {
                    const txt = (el.innerText || '').trim();
                    const m = txt.match(/(\d+(?:\.\d+)?)\s*\/\s*(\d+(?:\.\d+)?)/);
                    if (m) {
                      const cur = parseFloat(m[1]);
                      const max = parseFloat(m[2]);
                      if (max > 0) {
                        const pct = Math.max(0, Math.min(100, Math.round((cur / max) * 100)));
                        dObj = {
                          planLabel: 'Hark 用量',
                          planValue: '已使用 ' + pct + '%',
                          planSubtext: '当前 ' + cur + ' / ' + max,
                          planUsedPercent: pct,
                          extraLabel: null,
                          extraValue: null,
                          extraSubtext: null,
                          extraUsedPercent: null
                        };
                        if (typeof window.__maamSaveDetail === 'function') window.__maamSaveDetail(dObj);
                        break;
                      }
                    }
                  }
                }
                if (!isCustom && dObj && dObj.planLabel) {
                  window.__maamQuotaDetail = dObj;
                  qText = dObj.planValue || dObj.planLabel;
                  if (typeof dObj.planUsedPercent === 'number') qPct = Math.max(0, 100 - dObj.planUsedPercent);
                  qDetailStr = JSON.stringify(dObj);
                } else if (!isCustom) {
                  let qObj = window.__maamQuota || null;
                  if (!qObj) {
                    try {
                      const cachedQ = localStorage.getItem('__maam_cached_quota__');
                      if (cachedQ) qObj = JSON.parse(cachedQ);
                    } catch (_) {}
                  }
                  if (qObj && qObj.text) {
                    window.__maamQuota = qObj;
                    qText = qObj.text;
                    if (typeof qObj.pct === 'number') qPct = qObj.pct;
                  }
                }
                const av = extractAvatar();
                for (const c of candidates) {
                  const clean = c.toLowerCase();
                  if (!bad.test(clean) && !clean.endsWith('@example.com') && !clean.endsWith('@sentry.io')) {
                    return JSON.stringify({ auth: true, loggedOut: false, typed, email: clean, avatar: av, quotaText: qText, quotaPct: qPct, quotaDetail: qDetailStr });
                  }
                }
                return JSON.stringify({ auth: true, loggedOut: false, typed, email: '', avatar: av, quotaText: qText, quotaPct: qPct, quotaDetail: qDetailStr });
              } catch (_) {
                return JSON.stringify({ auth: false, loggedOut: false, typed: '', email: '' });
              }
            })()
        """
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        AccountSessionLanguage.init(this)
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        AccountSessionCoordinator.attachActivity(this)
        buildNativeHierarchy()
        WindowCompat.getInsetsController(window, window.decorView).apply {
            isAppearanceLightStatusBars = true
            isAppearanceLightNavigationBars = true
        }

        onBackPressedDispatcher.addCallback(
            this,
            object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    if (customView != null) {
                        hideFullscreenCustomView()
                        return
                    }
                    if (popupWebView != null) {
                        destroyPopupWebView()
                        return
                    }
                    returnToAccountList()
                }
            },
        )

        val resolvedSpec = if (savedInstanceState != null) {
            AccountSessionCoordinator.recoverSpecOnActivityRecreate()
        } else {
            AccountSessionCoordinator.currentActiveSpec()
        }

        if (resolvedSpec == null) {
            closingFromManager = true
            finish()
            return
        }

        bindSessionSpec(resolvedSpec)
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(Bundle())
    }

    override fun onResume() {
        super.onResume()
        val spec = currentSpec
        if (spec != null && !spec.proxyUrl.isNullOrBlank() && proxyOwner?.get() !== this) {
            applyAndroidProxyIfNeeded(spec) {}
        }
        mainWebView?.onResume()
        popupWebView?.onResume()
        if (mainInputEnabled) spec?.let(::startIdentityProbeLoop)
    }

    override fun onPause() {
        stopIdentityProbeLoop()
        mainWebView?.onPause()
        popupWebView?.onPause()
        super.onPause()
    }

    override fun onDestroy() {
        val spec = currentSpec
        cancelDownloadBannerTimer()
        cancelPendingWebPermissionRequest()
        releaseSessionViews()
        clearAndroidProxyOverride()
        downloadExecutor.shutdownNow()
        probeExecutor.shutdownNow()
        AccountSessionCoordinator.detachActivity(this)
        if (!closingFromManager && isFinishing && spec != null) {
            AccountSessionCoordinator.emitActivityClosed(spec.switchSeq, spec.viewInstanceId)
        }
        super.onDestroy()
    }

    private fun dp(value: Int): Int {
        return TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            value.toFloat(),
            resources.displayMetrics,
        ).toInt()
    }

    private fun buildNativeHierarchy() {
        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.parseColor("#F7F7F7"))
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }

        val column = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }

        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.parseColor("#EDEDED"))
            setPadding(dp(10), dp(6), dp(12), dp(6))
            minimumHeight = dp(52)
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            )
        }

        backBtn = Button(this).apply {
            textSize = 13f
            isAllCaps = false
            setOnClickListener {
                if (popupWebView != null) {
                    destroyPopupWebView()
                } else {
                    returnToAccountList()
                }
            }
        }

        headerTitleView = TextView(this).apply {
            setTextColor(Color.parseColor("#191919"))
            textSize = 15f
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            setPadding(dp(10), 0, dp(10), 0)
            layoutParams = LinearLayout.LayoutParams(
                0,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                1f,
            )
        }

        refreshBtn = Button(this).apply {
            textSize = 13f
            isAllCaps = false
            setOnClickListener {
                val target = popupWebView ?: mainWebView
                if (target != null) {
                    if (target.url.isNullOrBlank()) {
                        currentSpec?.let { target.loadUrl(it.entryUrl) }
                    } else {
                        target.reload()
                    }
                }
            }
        }

        topBar.addView(backBtn)
        topBar.addView(headerTitleView)
        topBar.addView(refreshBtn)

        val contentFrame = FrameLayout(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                0,
                1f,
            )
        }

        loadingView = ProgressBar(this).apply {
            layoutParams = FrameLayout.LayoutParams(
                dp(36),
                dp(36),
                Gravity.CENTER,
            )
        }

        mainWebContainer = FrameLayout(this).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }

        contentFrame.addView(loadingView)
        contentFrame.addView(mainWebContainer)
        column.addView(topBar)
        column.addView(contentFrame)

        popupOverlayRoot = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            visibility = View.GONE
            setBackgroundColor(Color.WHITE)
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }

        val popupHeader = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.parseColor("#F2F5FA"))
            setPadding(dp(12), dp(6), dp(10), dp(6))
            minimumHeight = dp(48)
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
            )
        }

        popupDomainLabel = TextView(this).apply {
            text = ""
            setTextColor(Color.parseColor("#111827"))
            textSize = 13f
            maxLines = 1
            ellipsize = TextUtils.TruncateAt.END
            layoutParams = LinearLayout.LayoutParams(
                0,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                1f,
            )
        }

        closePopupBtn = Button(this).apply {
            textSize = 12f
            isAllCaps = false
            setOnClickListener {
                destroyPopupWebView()
            }
        }

        popupHeader.addView(popupDomainLabel)
        popupHeader.addView(closePopupBtn)

        popupWebContainer = FrameLayout(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                0,
                1f,
            )
        }

        popupOverlayRoot.addView(popupHeader)
        popupOverlayRoot.addView(popupWebContainer)

        downloadBannerRoot = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            visibility = View.GONE
            setPadding(dp(12), dp(8), dp(8), dp(8))
            elevation = dp(6).toFloat()
            background = GradientDrawable().apply {
                setColor(Color.WHITE)
                cornerRadius = dp(12).toFloat()
                setStroke(dp(1), Color.parseColor("#CBD5E1"))
            }
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM,
            ).apply {
                setMargins(dp(10), 0, dp(10), dp(10))
            }
        }

        downloadBannerText = TextView(this).apply {
            text = ""
            setTextColor(Color.parseColor("#111827"))
            textSize = 12.5f
            maxLines = 2
            ellipsize = TextUtils.TruncateAt.END
            layoutParams = LinearLayout.LayoutParams(
                0,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                1f,
            )
        }

        downloadOpenBtn = Button(this).apply {
            textSize = 12f
            isAllCaps = false
            visibility = View.GONE
            minWidth = 0
            minimumWidth = 0
            setPadding(dp(8), dp(4), dp(8), dp(4))
            setOnClickListener { openLastDownloadedFile() }
        }

        downloadDirBtn = Button(this).apply {
            textSize = 12f
            isAllCaps = false
            visibility = View.GONE
            minWidth = 0
            minimumWidth = 0
            setPadding(dp(8), dp(4), dp(8), dp(4))
            setOnClickListener { openDownloadsFolder() }
        }

        val closeBannerBtn = Button(this).apply {
            text = "✕"
            textSize = 12f
            isAllCaps = false
            minWidth = 0
            minimumWidth = 0
            setPadding(dp(6), dp(4), dp(6), dp(4))
            setOnClickListener { hideDownloadBanner() }
        }

        downloadBannerRoot.addView(downloadBannerText)
        downloadBannerRoot.addView(downloadOpenBtn)
        downloadBannerRoot.addView(downloadDirBtn)
        downloadBannerRoot.addView(closeBannerBtn)

        fullscreenContainer = FrameLayout(this).apply {
            visibility = View.GONE
            setBackgroundColor(Color.BLACK)
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }

        root.addView(column)
        root.addView(popupOverlayRoot)
        root.addView(downloadBannerRoot)
        root.addView(fullscreenContainer)
        ViewCompat.setOnApplyWindowInsetsListener(root) { _, insets ->
            val sysBars = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout()
            )
            val ime = insets.getInsets(WindowInsetsCompat.Type.ime())
            val bottomInset = maxOf(sysBars.bottom, ime.bottom)
            topBar.minimumHeight = dp(52) + sysBars.top
            topBar.setPadding(
                dp(10) + sysBars.left,
                dp(6) + sysBars.top,
                dp(12) + sysBars.right,
                dp(6),
            )
            popupHeader.minimumHeight = dp(48) + sysBars.top
            popupHeader.setPadding(
                dp(12) + sysBars.left,
                dp(6) + sysBars.top,
                dp(10) + sysBars.right,
                dp(6),
            )
            contentFrame.setPadding(sysBars.left, 0, sysBars.right, bottomInset)
            popupWebContainer.setPadding(sysBars.left, 0, sysBars.right, bottomInset)
            val lp = downloadBannerRoot.layoutParams as FrameLayout.LayoutParams
            lp.setMargins(sysBars.left + dp(10), 0, sysBars.right + dp(10), bottomInset + dp(10))
            downloadBannerRoot.layoutParams = lp
            WindowInsetsCompat.CONSUMED
        }
        setContentView(root)
        ViewCompat.requestApplyInsets(root)
    }

    @SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
    fun bindSessionSpec(spec: AndroidAccountSessionSpec) {
        releaseSessionViews(keepPage = true)
        if (!spec.proxyUrl.isNullOrBlank()) RecentAccountPages.discardAll()

        currentSpec = spec
        activeSessionGeneration.incrementAndGet()
        mainInputEnabled = false
        backBtn.text = AccountSessionLanguage.text("← 账号", "← Accounts")
        refreshBtn.text = AccountSessionLanguage.text("刷新", "Refresh")
        closePopupBtn.text = AccountSessionLanguage.text("关闭认证", "Close")
        downloadOpenBtn.text = AccountSessionLanguage.text("打开", "Open")
        downloadDirBtn.text = AccountSessionLanguage.text("下载目录", "Downloads")
        headerTitleView.text = AccountSessionLanguage.text("正在核验会话…", "Verifying session…")
        loadingView.visibility = View.VISIBLE

        if (!WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            AccountSessionCoordinator.emitSessionFailed(
                spec.switchSeq,
                spec.viewInstanceId,
                AccountSessionLanguage.text(
                    "设备系统 WebView 不支持 MULTI_PROFILE",
                    "System WebView does not support MULTI_PROFILE",
                ),
            )
            closingFromManager = true
            finish()
            return
        }

        val cached = RecentAccountPages.take(this, spec)
        var wv: WebView? = cached
        try {
            val created = wv ?: WebView(MutableContextWrapper(applicationContext))
            wv = created
            if (cached == null) WebViewCompat.setProfile(created, spec.uuid)
            val actualProfile = WebViewCompat.getProfile(created).name
            if (actualProfile != spec.uuid) {
                created.destroy()
                AccountSessionCoordinator.emitSessionFailed(
                    spec.switchSeq,
                    spec.viewInstanceId,
                    AccountSessionLanguage.text(
                        "Android WebView Profile 核对不匹配，已阻止加载",
                        "Android WebView profile verification failed",
                    ),
                )
                closingFromManager = true
                finish()
                return
            }

            (created.context as MutableContextWrapper).baseContext = this
            created.visibility = View.INVISIBLE
            created.isFocusable = false
            created.isFocusableInTouchMode = false
            created.setOnTouchListener { _, _ -> !mainInputEnabled }

            configureAccountWebView(
                wv = created,
                spec = spec,
                supportMultipleWindows = true,
                applyInitialSettings = cached == null,
                isPopup = false,
            )

            var mainLoadFailed = false
            created.webViewClient = object : WebViewClient() {
                override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) {
                    if (view !== mainWebView || currentSpec !== spec) return
                    mainLoadFailed = false
                    committedAuthority = null
                    spec.timezoneInitScript?.takeIf { it.isNotBlank() }?.let { tzScript ->
                        view.evaluateJavascript(tzScript, null)
                    }
                }

                override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
                    if (view === mainWebView && currentSpec === spec && request.isForMainFrame) {
                        mainLoadFailed = true
                        committedAuthority = null
                    }
                }

                override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, errorResponse: WebResourceResponse) {
                    if (view === mainWebView && currentSpec === spec && request.isForMainFrame) {
                        mainLoadFailed = true
                        committedAuthority = null
                    }
                }

                override fun shouldOverrideUrlLoading(
                    view: WebView,
                    request: WebResourceRequest,
                ): Boolean {
                    val scheme = request.url?.scheme?.lowercase() ?: ""
                    if (scheme !in setOf("http", "https", "about", "blob", "data")) {
                        return true
                    }
                    if (!request.isForMainFrame) {
                        return false
                    }
                    if (!ownsMainView(view, spec)) return true
                    return decideMainFrameOverride(view, spec, request, isPopup = false)
                }

                override fun onPageCommitVisible(view: WebView, url: String) {
                    if (!ownsMainView(view, spec)) return
                    val boundName = try {
                        WebViewCompat.getProfile(view).name
                    } catch (ignored: Throwable) {
                        ""
                    }
                    val uri = Uri.parse(url)
                    if (boundName != spec.uuid ||
                        !AccountSessionCoordinator.hostMatchesAllowed(uri, spec.allowedHosts)
                    ) {
                        AccountSessionCoordinator.emitSessionFailed(
                            spec.switchSeq,
                            spec.viewInstanceId,
                            AccountSessionLanguage.text(
                                "顶层页面来源或资料归属核验未通过，已回退管理页",
                                "Top-level page origin or profile ownership check failed",
                            ),
                        )
                        closeAndFinishFromManager()
                        return
                    }

                    committedAuthority = if (mainLoadFailed) null else uri.encodedAuthority
                    AccountSessionCoordinator.emitPageCommitVisible(spec, url)
                }

                override fun onPageFinished(view: WebView, url: String?) {
                    if (!ownsMainView(view, spec)) return
                    spec.desktopBridgeScript?.takeIf { it.isNotBlank() }?.let { bridgeJs ->
                        view.evaluateJavascript(bridgeJs, null)
                    }
                    val runnable = identityProbeRunnable
                    if (runnable != null && mainInputEnabled &&
                        lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED) &&
                        !probeAwaitingConfirm
                    ) {
                        uiHandler.removeCallbacks(runnable)
                        uiHandler.post(runnable)
                    }
                }

                override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                    if (view === mainWebView && currentSpec === spec) {
                        AccountSessionCoordinator.emitSessionFailed(
                            spec.switchSeq,
                            spec.viewInstanceId,
                            AccountSessionLanguage.text(
                                "账号页面已被系统回收，请重新打开",
                                "Account page was reclaimed by the system. Please reopen.",
                            ),
                        )
                        closeAndFinishFromManager()
                    }
                    return true
                }
            }

            created.webChromeClient = object : WebChromeClient() {
                override fun onCreateWindow(
                    view: WebView,
                    isDialog: Boolean,
                    isUserGesture: Boolean,
                    resultMsg: Message?,
                ): Boolean {
                    if (!isUserGesture || resultMsg == null || popupWebView != null) {
                        return false
                    }
                    if (!ownsMainView(view, spec)) return false
                    return createBoundAuthPopup(spec, resultMsg)
                }

                override fun onPermissionRequest(request: PermissionRequest) {
                    uiHandler.post { handleWebPermissionRequest(request) }
                }

                override fun onPermissionRequestCanceled(request: PermissionRequest) {
                    if (pendingWebPermissionRequest === request) {
                        pendingWebPermissionRequest = null
                        pendingWebPermissionAllowedResources = null
                    }
                }

                override fun onShowCustomView(view: View?, callback: CustomViewCallback?) {
                    if (view == null) {
                        callback?.onCustomViewHidden()
                        return
                    }
                    hideFullscreenCustomView()
                    customView = view
                    customViewCallback = callback
                    fullscreenContainer.removeAllViews()
                    fullscreenContainer.addView(
                        view,
                        FrameLayout.LayoutParams(
                            ViewGroup.LayoutParams.MATCH_PARENT,
                            ViewGroup.LayoutParams.MATCH_PARENT,
                        ),
                    )
                    fullscreenContainer.visibility = View.VISIBLE
                }

                override fun onHideCustomView() {
                    hideFullscreenCustomView()
                }

                override fun onShowFileChooser(
                    webView: WebView,
                    filePathCallback: ValueCallback<Array<Uri>>,
                    fileChooserParams: FileChooserParams?,
                ): Boolean {
                    if (!ownsMainView(webView, spec)) {
                        filePathCallback.onReceiveValue(null)
                        return true
                    }
                    cancelPendingFileChooser()
                    pendingFilePathCallback = filePathCallback
                    val allowMultiple = fileChooserParams?.mode == FileChooserParams.MODE_OPEN_MULTIPLE
                    val primaryIntent = runCatching {
                        fileChooserParams?.createIntent()?.apply {
                            if (allowMultiple) putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
                        }
                    }.getOrNull()
                    if (primaryIntent != null && runCatching { fileChooserLauncher.launch(primaryIntent) }.isSuccess) {
                        return true
                    }
                    val fallbackIntent = Intent(Intent.ACTION_GET_CONTENT).apply {
                        addCategory(Intent.CATEGORY_OPENABLE)
                        type = "*/*"
                        if (allowMultiple) putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
                    }
                    if (runCatching { fileChooserLauncher.launch(fallbackIntent) }.isSuccess) {
                        return true
                    }
                    cancelPendingFileChooser()
                    return false
                }
            }

            mainWebView = created
            mainWebContainer.addView(
                created,
                FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT,
                ),
            )
            val restoredUrl = cached?.url
            applyAndroidProxyIfNeeded(spec) {
                if (isDestroyed || isFinishing || !ownsMainView(created, spec)) return@applyAndroidProxyIfNeeded
                if (restoredUrl == null) {
                    created.loadUrl(spec.entryUrl)
                } else {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        created.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, false)
                    }
                    created.onResume()
                    spec.timezoneInitScript?.takeIf { it.isNotBlank() }?.let { tzScript ->
                        created.evaluateJavascript(tzScript, null)
                    }
                    spec.desktopBridgeScript?.takeIf { it.isNotBlank() }?.let { bridgeJs ->
                        created.evaluateJavascript(bridgeJs, null)
                    }
                    committedAuthority = Uri.parse(restoredUrl).encodedAuthority
                    AccountSessionCoordinator.emitPageCommitVisible(spec, restoredUrl)
                }
            }
        } catch (t: Throwable) {
            mainWebView = null
            mainWebContainer.removeAllViews()
            runCatching { wv?.destroy() }
            val detail = t.message ?: t.javaClass.simpleName
            AccountSessionCoordinator.emitSessionFailed(
                spec.switchSeq,
                spec.viewInstanceId,
                AccountSessionLanguage.text(
                    "打开 Android WebView 会话失败: $detail",
                    "Failed to open Android WebView session: $detail",
                ),
            )
            closingFromManager = true
            finish()
            return
        }
    }

    private fun isSupportedAndroidProxyRule(rule: String): Boolean {
        if (rule.isEmpty() || rule.any { it.isWhitespace() } || rule.contains('@')) {
            return false
        }
        val lower = rule.lowercase()
        return lower.startsWith("http://") ||
            lower.startsWith("https://") ||
            lower.startsWith("socks://") ||
            lower.startsWith("socks4://") ||
            lower.startsWith("socks5://")
    }

    private fun applyAndroidProxyIfNeeded(spec: AndroidAccountSessionSpec, onReady: () -> Unit) {
        val cleaned = spec.proxyUrl?.trim()?.trimEnd('/').orEmpty()
        val hasProxySupport = WebViewFeature.isFeatureSupported(WebViewFeature.PROXY_OVERRIDE)
        if (cleaned.isEmpty() && !hasProxySupport) {
            onReady()
            return
        }
        val executor = java.util.concurrent.Executor { r -> uiHandler.post(r) }
        try {
            if (cleaned.isEmpty()) {
                ProxyController.getInstance().clearProxyOverride(executor) { onReady() }
                proxyOwner = null
            } else {
                check(hasProxySupport && isSupportedAndroidProxyRule(cleaned))
                val cfg = ProxyConfig.Builder()
                    .addProxyRule(cleaned)
                    .addBypassRule("localhost")
                    .addBypassRule("127.0.0.1")
                    .addBypassRule("[::1]")
                    .addBypassRule("tauri.localhost")
                    .addBypassRule("*.localhost")
                    .build()
                proxyOwner = java.lang.ref.WeakReference(this)
                ProxyController.getInstance().setProxyOverride(cfg, executor) { onReady() }
            }
        } catch (_: Throwable) {
            AccountSessionCoordinator.emitSessionFailed(
                spec.switchSeq,
                spec.viewInstanceId,
                AccountSessionLanguage.text(
                    "Android WebView 无法应用账号代理",
                    "Android WebView could not apply the account proxy",
                ),
            )
            closeAndFinishFromManager()
        }
    }

    private fun clearAndroidProxyOverride() {
        if (proxyOwner?.get() !== this) return
        proxyOwner = null
        try {
            ProxyController.getInstance().clearProxyOverride({ it.run() }, {})
        } catch (_: Throwable) {
        }
    }

    private fun ownsMainView(view: WebView, spec: AndroidAccountSessionSpec) =
        view === mainWebView && currentSpec === spec &&
            AccountSessionCoordinator.isCurrent(spec.switchSeq, spec.viewInstanceId)

    @SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
    private fun createBoundAuthPopup(
        spec: AndroidAccountSessionSpec,
        resultMsg: Message,
    ): Boolean {
        val popup = WebView(this)
        try {
            WebViewCompat.setProfile(popup, spec.uuid)
            if (WebViewCompat.getProfile(popup).name != spec.uuid) {
                popup.destroy()
                return false
            }
        } catch (ignored: Throwable) {
            popup.destroy()
            return false
        }

        popupInputEnabled = false
        popup.visibility = View.INVISIBLE
        popup.isFocusable = false
        popup.isFocusableInTouchMode = false
        popup.setOnTouchListener { _, _ -> !popupInputEnabled }

        configureAccountWebView(
            wv = popup,
            spec = spec,
            supportMultipleWindows = false,
            applyInitialSettings = true,
            isPopup = true,
        )

        popup.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(
                view: WebView,
                request: WebResourceRequest,
            ): Boolean {
                val scheme = request.url?.scheme?.lowercase() ?: ""
                if (scheme !in setOf("http", "https", "about", "blob", "data")) {
                    return true
                }
                if (!request.isForMainFrame) {
                    return false
                }
                if (view !== popupWebView || !AccountSessionCoordinator.isCurrent(spec.switchSeq, spec.viewInstanceId)) {
                    return true
                }
                return decideMainFrameOverride(view, spec, request, isPopup = true)
            }

            override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) {
                if (view !== popupWebView || !AccountSessionCoordinator.isCurrent(spec.switchSeq, spec.viewInstanceId)) {
                    return
                }
                spec.timezoneInitScript?.takeIf { it.isNotBlank() }?.let { tzScript ->
                    view.evaluateJavascript(tzScript, null)
                }
            }

            override fun onPageCommitVisible(view: WebView, url: String) {
                if (view !== popupWebView || !AccountSessionCoordinator.isCurrent(spec.switchSeq, spec.viewInstanceId)) {
                    return
                }
                if (url == "about:blank") {
                    return
                }
                val boundName = try {
                    WebViewCompat.getProfile(view).name
                } catch (ignored: Throwable) {
                    ""
                }
                val uri = Uri.parse(url)
                if (boundName != spec.uuid ||
                    !AccountSessionCoordinator.hostMatchesAllowed(uri, spec.allowedHosts)
                ) {
                    destroyPopupWebView()
                    return
                }
                val host = uri.host ?: ""
                popupDomainLabel.text = AccountSessionLanguage.text("认证域名 · $host", "Sign-in domain · $host")
                popupOverlayRoot.visibility = View.VISIBLE
                view.visibility = View.VISIBLE
                view.isFocusable = true
                view.isFocusableInTouchMode = true
                popupInputEnabled = true
            }

            override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                if (view === popupWebView) destroyPopupWebView()
                return true
            }
        }

        popup.webChromeClient = object : WebChromeClient() {
            override fun onCloseWindow(window: WebView?) {
                if (window === popupWebView) destroyPopupWebView()
            }

            override fun onPermissionRequest(request: PermissionRequest) {
                uiHandler.post { handleWebPermissionRequest(request) }
            }

            override fun onPermissionRequestCanceled(request: PermissionRequest) {
                if (pendingWebPermissionRequest === request) {
                    pendingWebPermissionRequest = null
                    pendingWebPermissionAllowedResources = null
                }
            }
        }

        popupWebView = popup
        popupDomainLabel.text = ""
        popupOverlayRoot.visibility = View.GONE
        popupWebContainer.removeAllViews()
        popupWebContainer.addView(
            popup,
            FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            ),
        )

        val transport = resultMsg.obj as? WebView.WebViewTransport ?: run {
            destroyPopupWebView()
            return false
        }
        transport.webView = popup
        resultMsg.sendToTarget()
        return true
    }

    fun revealCommittedSession(switchSeq: Long, viewInstanceId: Long, title: String) {
        val spec = currentSpec ?: return
        if (spec.switchSeq != switchSeq || spec.viewInstanceId != viewInstanceId) {
            return
        }
        val wv = mainWebView ?: return
        headerTitleView.text = AccountSessionLanguage.localizeTitle(title)
        loadingView.visibility = View.GONE
        wv.visibility = View.VISIBLE
        wv.isFocusable = true
        wv.isFocusableInTouchMode = true
        mainInputEnabled = true
        if (lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) startIdentityProbeLoop(spec)
    }

    private fun stopIdentityProbeLoop() {
        identityProbeRunnable?.let { uiHandler.removeCallbacks(it) }
        identityProbeRunnable = null
        probeAwaitingConfirm = false
    }

    private data class ProbeData(
        val auth: Boolean,
        val loggedOut: Boolean,
        val typed: String,
        val email: String,
        val avatar: String,
        val quotaText: String,
        val quotaPct: Int?,
        val quotaDetailJson: String,
    )

    private fun buildProbeScript(spec: AndroidAccountSessionSpec): String {
        val isCustom = spec.providerId != "muse" && spec.providerId != "hark"
        if (!isCustom) return IDENTITY_PROBE_SCRIPT
        val customHost = runCatching { Uri.parse(spec.entryUrl).host?.lowercase().orEmpty() }.getOrDefault("")
        return "window.__maamIsCustom = true; window.__maamCustomHost = ${JSONObject.quote(customHost)};\n$IDENTITY_PROBE_SCRIPT"
    }

    private fun startIdentityProbeLoop(spec: AndroidAccountSessionSpec) {
        stopIdentityProbeLoop()
        val probeScript = buildProbeScript(spec)
        var consecutiveLoggedOut = 0
        var loggedOutReported = false
        val task = object : Runnable {
            override fun run() {
                if (!AccountSessionCoordinator.isCurrent(spec.switchSeq, spec.viewInstanceId)) {
                    stopIdentityProbeLoop()
                    return
                }
                val popup = popupWebView
                popup?.evaluateJavascript(probeScript) { raw ->
                    if (identityProbeRunnable !== this || popup !== popupWebView ||
                        !AccountSessionCoordinator.isCurrent(spec.switchSeq, spec.viewInstanceId)) return@evaluateJavascript
                    parseProbeOutput(raw)?.let { parsed ->
                        if (parsed.typed.isNotEmpty()) {
                            capturedIdentityHint = parsed.typed
                        }
                    }
                }
                mainWebView?.evaluateJavascript(probeScript) { raw ->
                    if (identityProbeRunnable !== this ||
                        !AccountSessionCoordinator.isCurrent(spec.switchSeq, spec.viewInstanceId)) return@evaluateJavascript
                    val parsed = parseProbeOutput(raw)
                    if (parsed != null) {
                        if (parsed.typed.isNotEmpty()) {
                            capturedIdentityHint = parsed.typed
                        }
                        if (parsed.auth) {
                            consecutiveLoggedOut = 0
                            probeAwaitingConfirm = false
                            loggedOutReported = false
                            val resolved = parsed.email.ifEmpty { capturedIdentityHint.orEmpty() }
                            AccountSessionCoordinator.emitIdentityDetected(
                                spec,
                                resolved,
                                parsed.avatar.ifEmpty { null },
                                parsed.quotaText.ifEmpty { null },
                                parsed.quotaPct,
                                parsed.quotaDetailJson.ifEmpty { null },
                            )
                        } else if (parsed.loggedOut) {
                            consecutiveLoggedOut += 1
                            if (consecutiveLoggedOut == 1) {
                                probeAwaitingConfirm = true
                                uiHandler.removeCallbacks(this)
                                uiHandler.postDelayed(this, 350L)
                            } else if (consecutiveLoggedOut >= 2 && !loggedOutReported) {
                                probeAwaitingConfirm = false
                                loggedOutReported = true
                                AccountSessionCoordinator.emitSessionLoggedOut(spec)
                            } else {
                                probeAwaitingConfirm = false
                            }
                        } else {
                            consecutiveLoggedOut = 0
                            probeAwaitingConfirm = false
                        }
                    }
                }
                uiHandler.postDelayed(this, 4500L)
            }
        }
        identityProbeRunnable = task
        uiHandler.postDelayed(task, 250L)
    }

    private fun parseProbeOutput(raw: String?): ProbeData? {
        if (raw.isNullOrBlank() || raw == "null") return null
        return try {
            val decoded = org.json.JSONTokener(raw).nextValue() as? String ?: return null
            val obj = JSONObject(decoded)
            val pctRaw = obj.optInt("quotaPct", -1)
            ProbeData(
                auth = obj.optBoolean("auth", false),
                loggedOut = obj.optBoolean("loggedOut", false),
                typed = obj.optString("typed", ""),
                email = obj.optString("email", ""),
                avatar = obj.optString("avatar", ""),
                quotaText = obj.optString("quotaText", ""),
                quotaPct = if (pctRaw in 0..100) pctRaw else null,
                quotaDetailJson = obj.optString("quotaDetail", ""),
            )
        } catch (ignored: Throwable) {
            null
        }
    }

    fun closeAndFinishFromManager(keepPage: Boolean = false) {
        closingFromManager = true
        releaseSessionViews(keepPage)
        clearAndroidProxyOverride()
        if (!isFinishing) {
            finish()
        }
    }

    private fun returnToAccountList() {
        val spec = currentSpec
        closingFromManager = true
        releaseSessionViews(keepPage = true)
        clearAndroidProxyOverride()
        if (spec != null) {
            AccountSessionCoordinator.emitActivityClosed(spec.switchSeq, spec.viewInstanceId)
        }
        finish()
    }

    private fun cancelPendingFileChooser() {
        pendingFilePathCallback?.onReceiveValue(null)
        pendingFilePathCallback = null
    }

    private fun cancelPendingWebPermissionRequest() {
        pendingWebPermissionRequest?.let { req ->
            runCatching { req.deny() }
        }
        pendingWebPermissionRequest = null
        pendingWebPermissionAllowedResources = null
    }

    private fun hideFullscreenCustomView() {
        val view = customView ?: return
        val cb = customViewCallback
        customView = null
        customViewCallback = null
        fullscreenContainer.removeView(view)
        fullscreenContainer.visibility = View.GONE
        runCatching { cb?.onCustomViewHidden() }
    }

    private fun destroyPopupWebView() {
        val popup = popupWebView
        popupWebView = null
        popupInputEnabled = false
        popupOverlayRoot.visibility = View.GONE
        popupDomainLabel.text = ""
        popupWebContainer.removeAllViews()
        popup?.setDownloadListener(null)
        popup?.removeJavascriptInterface(ANDROID_DOWNLOAD_BRIDGE_NAME)
        popup?.destroy()
    }

    private fun releaseSessionViews(keepPage: Boolean = false) {
        val spec = currentSpec
        val view = mainWebView
        val retain = keepPage && spec?.proxyUrl.isNullOrBlank() && mainInputEnabled &&
            popupWebView == null && committedAuthority != null &&
            view?.url?.let(Uri::parse)?.encodedAuthority == committedAuthority
        activeSessionGeneration.incrementAndGet()
        cancelAllBlobTransfers()
        mainWebView = null
        currentSpec = null
        committedAuthority = null
        stopIdentityProbeLoop()
        cancelPendingFileChooser()
        cancelPendingWebPermissionRequest()
        hideFullscreenCustomView()
        capturedIdentityHint = null
        mainInputEnabled = false
        destroyPopupWebView()
        mainWebContainer.removeAllViews()
        if (view == null) return
        view.setDownloadListener(null)
        view.removeJavascriptInterface(ANDROID_DOWNLOAD_BRIDGE_NAME)
        view.removeJavascriptInterface("__diehaoDesktop")
        if (retain && spec != null) {
            view.visibility = View.INVISIBLE
            view.clearFocus()
            view.setOnTouchListener(null)
            view.webChromeClient = null
            RecentAccountPages.park(view, spec)
        } else {
            view.destroy()
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun configureAccountWebView(
        wv: WebView,
        spec: AndroidAccountSessionSpec,
        supportMultipleWindows: Boolean,
        applyInitialSettings: Boolean,
        isPopup: Boolean,
    ) {
        runCatching {
            val cm = WebViewCompat.getProfile(wv).cookieManager
            cm.setAcceptCookie(true)
            cm.setAcceptThirdPartyCookies(wv, true)
        }
        if (applyInitialSettings) {
            wv.settings.apply {
                javaScriptEnabled = true
                domStorageEnabled = true
                databaseEnabled = true
                setSupportMultipleWindows(supportMultipleWindows)
                javaScriptCanOpenWindowsAutomatically = false
                allowFileAccess = false
                allowContentAccess = false
                mediaPlaybackRequiresUserGesture = false
                useWideViewPort = true
                loadWithOverviewMode = true
                mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
                val cleanUa = sanitizeAndroidUserAgent(userAgentString)
                if (cleanUa != userAgentString) {
                    userAgentString = cleanUa
                }
            }
            if (!isPopup && WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
                runCatching {
                    WebViewCompat.addDocumentStartJavaScript(
                        wv,
                        QUOTA_HOOK_INIT_SCRIPT,
                        setOf(
                            "https://muse.ai",
                            "https://*.muse.ai",
                            "https://app.hark.com",
                            "https://*.hark.com",
                            "https://cue.im",
                            "https://*.cue.im",
                            "https://manus.im",
                            "https://*.manus.im",
                        ),
                    )
                }
            }
            if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
                runCatching {
                    WebViewCompat.addDocumentStartJavaScript(wv, BLOB_DOWNLOAD_INIT_SCRIPT, setOf("*"))
                }
            }
            spec.timezoneInitScript?.takeIf { it.isNotBlank() }?.let { tzScript ->
                if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
                    runCatching {
                        WebViewCompat.addDocumentStartJavaScript(
                            wv,
                            tzScript,
                            setOf("*"),
                        )
                    }
                }
            }
        }
        wv.addJavascriptInterface(blobBridge, ANDROID_DOWNLOAD_BRIDGE_NAME)
        if (!isPopup) {
            wv.addJavascriptInterface(desktopBridge, "__diehaoDesktop")
        }
        wv.setDownloadListener(DownloadListener { url, userAgent, contentDisposition, mimeType, _ ->
            handleDownloadRequest(wv, spec, url, userAgent, contentDisposition, mimeType, isPopup)
        })
    }

    private fun handleWebPermissionRequest(request: PermissionRequest) {
        val spec = currentSpec
        if (spec == null || isFinishing || isDestroyed) {
            runCatching { request.deny() }
            return
        }
        val originTrusted = AccountSessionCoordinator.hostMatchesAllowed(request.origin, spec.allowedHosts)
        val requested = request.resources ?: emptyArray()
        val targetResources = ArrayList<String>()
        for (res in requested) {
            when (res) {
                PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID -> targetResources.add(res)
                PermissionRequest.RESOURCE_AUDIO_CAPTURE,
                PermissionRequest.RESOURCE_VIDEO_CAPTURE -> {
                    if (originTrusted) targetResources.add(res)
                }
            }
        }
        if (targetResources.isEmpty()) {
            runCatching { request.deny() }
            return
        }
        val missingPerms = ArrayList<String>()
        if (PermissionRequest.RESOURCE_AUDIO_CAPTURE in targetResources &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED
        ) {
            missingPerms.add(Manifest.permission.RECORD_AUDIO)
        }
        if (PermissionRequest.RESOURCE_VIDEO_CAPTURE in targetResources &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED
        ) {
            missingPerms.add(Manifest.permission.CAMERA)
        }
        if (missingPerms.isEmpty()) {
            runCatching { request.grant(targetResources.toTypedArray()) }
                .onFailure { runCatching { request.deny() } }
            return
        }
        cancelPendingWebPermissionRequest()
        pendingWebPermissionRequest = request
        pendingWebPermissionAllowedResources = targetResources.toTypedArray()
        mediaPermissionLauncher.launch(missingPerms.toTypedArray())
    }

    private fun decideMainFrameOverride(
        view: WebView,
        spec: AndroidAccountSessionSpec,
        request: WebResourceRequest,
        isPopup: Boolean,
    ): Boolean {
        val uri = request.url
        val raw = uri.toString()
        if (isPopup && raw == "about:blank") {
            return false
        }
        if (raw == "about:srcdoc") {
            return false
        }
        if (raw.startsWith("blob:", ignoreCase = true)) {
            val innerUri = runCatching { Uri.parse(raw.substring(5)) }.getOrNull()
            val allowed = AccountSessionCoordinator.hostMatchesAllowed(innerUri, spec.allowedHosts)
            if (allowed) {
                handleDownloadRequest(view, spec, raw, null, null, null, isPopup)
            } else if (isPopup) {
                destroyPopupWebView()
            }
            return true
        }
        if (AccountSessionCoordinator.isGoogleOAuthHost(uri) && !spec.allowedHosts.any { it == "*" }) {
            if (isPopup) destroyPopupWebView()
            AccountSessionCoordinator.emitExternalAuthUnavailable(
                spec.switchSeq,
                spec.viewInstanceId,
                AccountSessionLanguage.text(
                    "Google OAuth 按政策需使用系统浏览器，请使用邮箱/手机号登录，或在账号设置中通过「导入 Cookie」载入登录态",
                    "Google OAuth requires the system browser. Sign in with email/phone or import cookies in Account Settings.",
                ),
                raw,
            )
            return true
        }
        val allowed = AccountSessionCoordinator.hostMatchesAllowed(uri, spec.allowedHosts)
        val downloadHint = shouldInterceptUrlAsDownload(uri, checkExtension = request.isRedirect || !allowed)
        val sourceUrl = if (isPopup && popupOverlayRoot.visibility != View.VISIBLE) mainWebView?.url else view.url
        val probeAttachment = !allowed && !downloadHint && uri.scheme.equals("https", ignoreCase = true) &&
            request.method == "GET" && (request.hasGesture() || request.isRedirect || isPopup) &&
            AccountSessionCoordinator.hostMatchesAllowed(sourceUrl?.let(Uri::parse), spec.allowedHosts)
        if (downloadHint || probeAttachment) {
            handleDownloadRequest(
                view = view,
                spec = spec,
                url = raw,
                userAgent = view.settings.userAgentString,
                contentDisposition = null,
                mimeType = null,
                isPopup = isPopup,
                probeAttachment = probeAttachment,
            )
            return true
        }
        if (!allowed && isPopup) {
            destroyPopupWebView()
        }
        return !allowed
    }

    private fun handleDownloadRequest(
        view: WebView,
        spec: AndroidAccountSessionSpec,
        url: String?,
        userAgent: String?,
        contentDisposition: String?,
        mimeType: String?,
        isPopup: Boolean,
        probeAttachment: Boolean = false,
    ) {
        if (url.isNullOrBlank()) return
        if (currentSpec !== spec || !AccountSessionCoordinator.isCurrent(spec.switchSeq, spec.viewInstanceId)) {
            return
        }
        val gen = activeSessionGeneration.get()
        val hiddenPopup = isPopup && popupOverlayRoot.visibility != View.VISIBLE
        when {
            url.startsWith("blob:", ignoreCase = true) -> {
                val defaultName = sanitizeDownloadFilename(
                    parseContentDispositionFilename(contentDisposition),
                    mimeType,
                )
                val source = if (hiddenPopup) mainWebView ?: view else view
                startBlobDownload(source, gen, url, defaultName, mimeType, hiddenPopup && source === view)
            }
            url.startsWith("data:", ignoreCase = true) -> {
                startDataDownload(gen, url, contentDisposition, mimeType)
            }
            url.startsWith("https://", ignoreCase = true) || url.startsWith("http://", ignoreCase = true) -> {
                val guessed = parseContentDispositionFilename(contentDisposition)
                    ?: runCatching { URLUtil.guessFileName(url, contentDisposition, mimeType) }.getOrNull()
                val initialName = sanitizeDownloadFilename(guessed, mimeType)
                val profileCookies = runCatching {
                    WebViewCompat.getProfile(view).cookieManager
                }.getOrNull()
                val refererUrl = view.url?.takeIf { it.startsWith("https://") || it.startsWith("http://") }
                    ?: mainWebView?.url
                val effectiveUa = userAgent?.takeIf { it.isNotBlank() } ?: view.settings.userAgentString
                startHttpDownload(
                    sessionGen = gen,
                    spec = spec,
                    rawUrl = url,
                    initialName = initialName,
                    declaredMime = mimeType,
                    userAgent = effectiveUa,
                    refererUrl = refererUrl,
                    profileCookieManager = profileCookies,
                    probeAttachment = probeAttachment,
                )
            }
            else -> {
                showDownloadStatus(
                    AccountSessionLanguage.text("暂不支持此下载链接协议", "Unsupported download link protocol"),
                    canOpen = false, showDir = false, isError = true, autoHide = true,
                )
            }
        }
        if (hiddenPopup && (!url.startsWith("blob:", ignoreCase = true) || mainWebView != null)) {
            uiHandler.post {
                if (view === popupWebView && popupOverlayRoot.visibility != View.VISIBLE) destroyPopupWebView()
            }
        }
    }

    private fun resolveJavaNetProxy(proxyUrl: String?): Proxy? {
        val cleaned = proxyUrl?.trim().orEmpty()
        if (cleaned.isEmpty()) return null
        return runCatching {
            val u = Uri.parse(cleaned)
            val scheme = u.scheme?.lowercase().orEmpty()
            val host = u.host?.takeIf { it.isNotBlank() } ?: return@runCatching null
            val port = if (u.port > 0) u.port else return@runCatching null
            when (scheme) {
                "http", "https" -> Proxy(Proxy.Type.HTTP, InetSocketAddress(host, port))
                "socks", "socks4", "socks5", "socks5h" -> Proxy(Proxy.Type.SOCKS, InetSocketAddress(host, port))
                else -> null
            }
        }.getOrNull()
    }

    private fun startHttpDownload(
        sessionGen: Long,
        spec: AndroidAccountSessionSpec,
        rawUrl: String,
        initialName: String,
        declaredMime: String?,
        userAgent: String,
        refererUrl: String?,
        profileCookieManager: android.webkit.CookieManager?,
        probeAttachment: Boolean,
    ) {
        if (!probeAttachment) {
            showDownloadStatus(
                AccountSessionLanguage.text("正在下载：$initialName…", "Downloading $initialName…"),
                canOpen = false, showDir = false, isError = false, autoHide = false,
            )
        }
        val executor = if (probeAttachment) probeExecutor else downloadExecutor
        executor.execute {
            if (sessionGen != activeSessionGeneration.get()) return@execute
            var conn: HttpURLConnection? = null
            var confirmedDownload = !probeAttachment
            try {
                val downloadProxy = resolveJavaNetProxy(spec.proxyUrl)
                check(spec.proxyUrl.isNullOrBlank() || downloadProxy != null) {
                    AccountSessionLanguage.text("下载无法应用账号代理", "Could not apply the account proxy to the download")
                }
                val initialParsed = URL(rawUrl)
                var currentUrl = initialParsed
                for (hop in 0 until 10) {
                    if (sessionGen != activeSessionGeneration.get()) return@execute
                    val scheme = currentUrl.protocol.lowercase()
                    if (scheme != "https" && (probeAttachment || scheme != "http")) {
                        throw IllegalArgumentException(AccountSessionLanguage.text("不支持的下载地址协议", "Unsupported download URL protocol"))
                    }
                    val rawConn = if (downloadProxy != null) {
                        currentUrl.openConnection(downloadProxy)
                    } else {
                        currentUrl.openConnection()
                    }
                    val connection = (rawConn as HttpURLConnection).apply {
                        connectTimeout = if (probeAttachment) 8_000 else 20_000
                        readTimeout = 60_000
                        requestMethod = "GET"
                        instanceFollowRedirects = false
                        if (userAgent.isNotEmpty()) setRequestProperty("User-Agent", userAgent)
                        if (!probeAttachment && isSameSiteOrAllowedHost(initialParsed.host, currentUrl.host, spec.allowedHosts)) {
                            profileCookieManager?.getCookie(currentUrl.toString())
                                ?.takeIf { it.isNotEmpty() }
                                ?.let { setRequestProperty("Cookie", it) }
                            if (!refererUrl.isNullOrBlank() &&
                                isSameSiteOrAllowedHost(initialParsed.host, Uri.parse(refererUrl).host, spec.allowedHosts)
                            ) {
                                setRequestProperty("Referer", refererUrl)
                            }
                        }
                    }
                    conn = connection
                    val code = connection.responseCode
                    if (code == HttpURLConnection.HTTP_MOVED_PERM ||
                        code == HttpURLConnection.HTTP_MOVED_TEMP ||
                        code == HttpURLConnection.HTTP_SEE_OTHER ||
                        code == 307 ||
                        code == 308
                    ) {
                        val loc = connection.getHeaderField("Location")
                        connection.disconnect()
                        conn = null
                        if (loc.isNullOrBlank()) throw IllegalStateException(AccountSessionLanguage.text("下载重定向缺少目标地址", "Download redirect missing target URL"))
                        currentUrl = URL(currentUrl, loc)
                        continue
                    }
                    break
                }
                if (sessionGen != activeSessionGeneration.get()) return@execute
                val response = conn ?: throw IllegalStateException(AccountSessionLanguage.text("下载重定向次数过多", "Too many download redirects"))
                val status = response.responseCode
                if (status !in 200..299) {
                    throw IllegalStateException(AccountSessionLanguage.text("服务器返回错误状态（HTTP $status）", "Server error (HTTP $status)"))
                }
                val contentDisp = response.getHeaderField("Content-Disposition")
                val serverMime = response.contentType ?: declaredMime
                if (probeAttachment &&
                    !contentDisp?.substringBefore(';')?.trim().equals("attachment", ignoreCase = true) &&
                    !serverMime?.substringBefore(';')?.trim().equals("application/octet-stream", ignoreCase = true)
                ) {
                    return@execute
                }
                val rawName = parseContentDispositionFilename(contentDisp)
                    ?: runCatching { URLUtil.guessFileName(currentUrl.toString(), contentDisp, serverMime) }.getOrNull()
                    ?: initialName
                val finalName = sanitizeDownloadFilename(rawName, serverMime)
                val finalMime = resolveMimeType(finalName, serverMime)
                confirmedDownload = true
                if (probeAttachment) {
                    uiHandler.post {
                        if (activeSessionGeneration.get() == sessionGen) {
                            showDownloadStatus(
                                AccountSessionLanguage.text("正在下载：$finalName…", "Downloading $finalName…"),
                                canOpen = false, showDir = false, isError = false, autoHide = false,
                            )
                        }
                    }
                }
                val saved = response.inputStream.use { input ->
                    AndroidDownloads.save(applicationContext, finalName, finalMime) { out ->
                        copyStreamWithCheck(input, out, sessionGen)
                    }
                }
                onDownloadCompleted(sessionGen, saved)
            } catch (t: Throwable) {
                if (confirmedDownload) {
                    onDownloadFailed(sessionGen, t.message ?: AccountSessionLanguage.text("网络下载失败", "Network download failed"))
                }
            } finally {
                conn?.disconnect()
            }
        }
    }

    private fun startDataDownload(
        sessionGen: Long,
        dataUrl: String,
        contentDisposition: String?,
        declaredMime: String?,
    ) {
        val commaIdx = dataUrl.indexOf(',')
        if (commaIdx <= 5) {
            showDownloadStatus(
                AccountSessionLanguage.text("无效的数据下载链接", "Invalid data download link"),
                canOpen = false, showDir = false, isError = true, autoHide = true,
            )
            return
        }
        val meta = dataUrl.substring(5, commaIdx)
        val payload = dataUrl.substring(commaIdx + 1)
        val isBase64 = meta.split(';').any { it.trim().equals("base64", ignoreCase = true) }
        val dataMime = meta.substringBefore(';').trim().ifEmpty { declaredMime ?: "application/octet-stream" }
        val fileName = sanitizeDownloadFilename(parseContentDispositionFilename(contentDisposition), dataMime)
        showDownloadStatus(
            AccountSessionLanguage.text("正在保存：$fileName…", "Saving $fileName…"),
            canOpen = false, showDir = false, isError = false, autoHide = false,
        )
        downloadExecutor.execute {
            try {
                val bytes = if (isBase64) {
                    Base64.decode(payload, Base64.DEFAULT)
                } else {
                    URLDecoder.decode(payload, "UTF-8").toByteArray(Charsets.UTF_8)
                }
                val finalMime = resolveMimeType(fileName, dataMime)
                val saved = AndroidDownloads.save(applicationContext, fileName, finalMime) { out ->
                    out.write(bytes)
                }
                onDownloadCompleted(sessionGen, saved)
            } catch (t: Throwable) {
                onDownloadFailed(sessionGen, t.message ?: AccountSessionLanguage.text("保存数据失败", "Failed to save data"))
            }
        }
    }

    private fun startBlobDownload(
        view: WebView,
        sessionGen: Long,
        blobUrl: String,
        defaultName: String,
        mimeType: String?,
        isPopup: Boolean,
    ) {
        val token = UUID.randomUUID().toString()
        synchronized(blobLock) {
            pendingBlobTokens[token] = BlobInitMeta(
                generation = sessionGen,
                defaultName = defaultName,
                fallbackMime = mimeType?.trim().orEmpty(),
            )
        }
        showDownloadStatus(
            AccountSessionLanguage.text("正在下载：$defaultName…", "Downloading $defaultName…"),
            canOpen = false, showDir = false, isError = false, autoHide = false,
        )
        val quotedToken = JSONObject.quote(token)
        val quotedUrl = JSONObject.quote(blobUrl)
        val js = """
            (() => {
              const token = $quotedToken;
              const blobUrl = $quotedUrl;
              const bridge = window.$ANDROID_DOWNLOAD_BRIDGE_NAME;
              if (!bridge) return;
              (async () => {
                try {
                  const pending = window.__maamBlobDownloads;
                  const request = pending?.get(blobUrl);
                  pending?.delete(blobUrl);
                  const hintName = request?.name || '';
                  let blob = request?.blob;
                  if (!blob) {
                    const response = await fetch(blobUrl);
                    if (!response.ok) throw new Error('HTTP ' + response.status);
                    blob = await response.blob();
                  }
                  if (blob.size > $MAX_BLOB_DOWNLOAD_BYTES) {
                    throw new Error(${JSONObject.quote(AccountSessionLanguage.text("文件超过 256MB 大小限制", "File exceeds 256MB limit"))});
                  }
                  const mime = blob.type || '';
                  bridge.beginBlobDownload(token, hintName, mime);
                  const chunkSize = 384 * 1024;
                  let offset = 0;
                  while (offset < blob.size) {
                    const slice = blob.slice(offset, offset + chunkSize);
                    const buf = await slice.arrayBuffer();
                    const bytes = new Uint8Array(buf);
                    let binary = '';
                    const step = 0x8000;
                    for (let i = 0; i < bytes.length; i += step) {
                      binary += String.fromCharCode.apply(null, bytes.subarray(i, i + step));
                    }
                    bridge.appendBlobChunk(token, btoa(binary));
                    offset += chunkSize;
                  }
                  bridge.finishBlobDownload(token, ${if (isPopup) "true" else "false"});
                } catch (e) {
                  try {
                    bridge.failBlobDownload(token, (e && e.message) ? String(e.message) : ${JSONObject.quote(AccountSessionLanguage.text("读取 Blob 文件失败", "Failed to read blob file"))}, ${if (isPopup) "true" else "false"});
                  } catch (_) {}
                }
              })();
            })();
        """.trimIndent()
        view.evaluateJavascript(js, null)
    }

    private inner class AndroidBlobDownloadBridge {
        @JavascriptInterface
        fun beginBlobDownload(token: String, hintName: String, mimeType: String) {
            val meta = synchronized(blobLock) {
                val m = pendingBlobTokens.remove(token) ?: return
                if (m.generation != activeSessionGeneration.get()) return
                m
            }
            val effectiveMime = mimeType.trim().ifEmpty { meta.fallbackMime }
            val resolvedName = sanitizeDownloadFilename(
                hintName.trim().ifEmpty { meta.defaultName },
                effectiveMime,
            )
            val tmpDir = File(applicationContext.cacheDir, "dl_tmp").apply { mkdirs() }
            val tempFile = File(tmpDir, "blob_${UUID.randomUUID()}.part")
            try {
                val fos = FileOutputStream(tempFile)
                val session = BlobTransferSession(
                    token = token,
                    generation = meta.generation,
                    defaultName = resolvedName,
                    tempFile = tempFile,
                    stream = fos,
                    mimeType = effectiveMime,
                    hintName = hintName.trim(),
                )
                synchronized(blobLock) {
                    if (meta.generation != activeSessionGeneration.get()) {
                        runCatching { fos.close() }
                        tempFile.delete()
                        return
                    }
                    activeBlobSessions[token] = session
                }
                uiHandler.post {
                    if (activeSessionGeneration.get() == meta.generation) {
                        showDownloadStatus(
                            AccountSessionLanguage.text("正在下载：$resolvedName…", "Downloading $resolvedName…"),
                            canOpen = false, showDir = false, isError = false, autoHide = false,
                        )
                    }
                }
            } catch (t: Throwable) {
                tempFile.delete()
                onDownloadFailed(meta.generation, t.message ?: AccountSessionLanguage.text("无法创建临时下载文件", "Failed to create temporary download file"))
            }
        }

        @JavascriptInterface
        fun appendBlobChunk(token: String, base64Chunk: String) {
            val session = synchronized(blobLock) { activeBlobSessions[token] } ?: return
            if (session.generation != activeSessionGeneration.get()) {
                abortBlobSession(token)
                return
            }
            try {
                val bytes = Base64.decode(base64Chunk, Base64.DEFAULT)
                synchronized(blobLock) {
                    val active = activeBlobSessions[token] ?: return
                    if (active.generation != activeSessionGeneration.get()) {
                        activeBlobSessions.remove(token)
                        runCatching { active.stream.close() }
                        active.tempFile.delete()
                        return
                    }
                    if (active.totalBytes + bytes.size > MAX_BLOB_DOWNLOAD_BYTES) {
                        activeBlobSessions.remove(token)
                        runCatching { active.stream.close() }
                        active.tempFile.delete()
                        onDownloadFailed(active.generation, AccountSessionLanguage.text("文件超过 256MB 大小限制", "File exceeds 256MB limit"))
                        return
                    }
                    active.stream.write(bytes)
                    active.totalBytes += bytes.size
                }
            } catch (t: Throwable) {
                abortBlobSession(token)
                onDownloadFailed(session.generation, t.message ?: AccountSessionLanguage.text("写入下载分片失败", "Failed to write download chunk"))
            }
        }

        @JavascriptInterface
        fun finishBlobDownload(token: String, closeHiddenPopup: Boolean) {
            val session = synchronized(blobLock) { activeBlobSessions.remove(token) }
            if (closeHiddenPopup) {
                uiHandler.post {
                    if ((session == null || session.generation == activeSessionGeneration.get()) &&
                        popupOverlayRoot.visibility != View.VISIBLE
                    ) {
                        destroyPopupWebView()
                    }
                }
            }
            if (session == null) return
            runCatching {
                session.stream.flush()
                session.stream.close()
            }
            if (closeHiddenPopup) {
                uiHandler.post {
                    if (session.generation == activeSessionGeneration.get() && popupOverlayRoot.visibility != View.VISIBLE) {
                        destroyPopupWebView()
                    }
                }
            }
            if (session.generation != activeSessionGeneration.get()) {
                session.tempFile.delete()
                return
            }
            val finalName = sanitizeDownloadFilename(
                session.hintName.ifEmpty { session.defaultName },
                session.mimeType,
            )
            val finalMime = resolveMimeType(finalName, session.mimeType)
            downloadExecutor.execute {
                try {
                    val saved = FileInputStream(session.tempFile).use { input ->
                        AndroidDownloads.save(applicationContext, finalName, finalMime) { out ->
                            copyStreamWithCheck(input, out, session.generation)
                        }
                    }
                    onDownloadCompleted(session.generation, saved)
                } catch (t: Throwable) {
                    onDownloadFailed(session.generation, t.message ?: AccountSessionLanguage.text("导出文件失败", "Failed to export file"))
                } finally {
                    session.tempFile.delete()
                }
            }
        }

        @JavascriptInterface
        fun failBlobDownload(token: String, reason: String, closeHiddenPopup: Boolean) {
            val gen = abortBlobSession(token) ?: synchronized(blobLock) {
                pendingBlobTokens.remove(token)?.generation
            }
            if (closeHiddenPopup) {
                uiHandler.post {
                    if ((gen == null || gen == activeSessionGeneration.get()) && popupOverlayRoot.visibility != View.VISIBLE) {
                        destroyPopupWebView()
                    }
                }
            }
            if (gen != null) {
                onDownloadFailed(gen, reason.ifBlank { AccountSessionLanguage.text("下载失败", "Download failed") })
            }
        }
    }

    fun evaluateMainWebViewJs(script: String) {
        val wv = mainWebView ?: return
        wv.evaluateJavascript(script, null)
    }

    private fun isDesktopActionReadOnly(tool: String, args: JSONObject?): Boolean {
        return when (tool.lowercase()) {
            "desktop_ui_tree", "desktop_screenshot", "desktop_browser" -> true
            "desktop_file" -> args?.optString("action", "read")?.lowercase() != "write"
            "desktop_clipboard" -> args?.optString("action", "read")?.lowercase() == "read"
            else -> false
        }
    }

    private fun parseDesktopActionBatch(rawJson: String): Pair<Boolean, String>? {
        val parsed = runCatching { JSONTokener(rawJson.trim()).nextValue() }.getOrNull() ?: return null
        val arr = when (parsed) {
            is JSONArray -> parsed
            is JSONObject -> JSONArray().put(parsed)
            else -> return null
        }
        if (arr.length() == 0 || arr.length() > 6) return null
        var allReadOnly = true
        val lines = ArrayList<String>(arr.length())
        for (i in 0 until arr.length()) {
            val item = arr.optJSONObject(i) ?: return null
            val tool = (item.optString("tool").ifBlank { item.optString("name") }).trim()
            if (tool.isBlank()) return null
            val args = item.optJSONObject("args") ?: item.optJSONObject("arguments")
            if (!isDesktopActionReadOnly(tool, args)) {
                allReadOnly = false
            }
            val target = (item.optString("target").ifBlank {
                item.optString("device").ifBlank { item.optString("host") }
            }).trim()
            val detail = when (tool.lowercase()) {
                "desktop_shell" -> args?.optString("command")?.take(120) ?: ""
                "desktop_file", "desktop_send_file" -> args?.optString("path")?.take(120) ?: ""
                "desktop_open" -> args?.optString("target")?.take(120) ?: ""
                else -> ""
            }
            val head = if (target.isNotEmpty()) "$tool @ $target" else tool
            lines.add(if (detail.isNotEmpty()) "• $head: $detail" else "• $head")
        }
        return Pair(allReadOnly, lines.joinToString("\n"))
    }

    private fun notifyDesktopActionRejected(requestId: String) {
        val reqJson = JSONObject.quote(requestId)
        val payload = JSONObject().apply {
            put("ok", false)
            put("hostName", AccountSessionLanguage.text("本机", "Local"))
            put("summaryText", AccountSessionLanguage.text("用户已拒绝在远程电脑执行该操作", "User declined remote desktop action"))
        }.toString()
        evaluateMainWebViewJs("window.__diehaoOnDesktopResult && window.__diehaoOnDesktopResult($reqJson, $payload);")
    }

    private inner class AndroidDesktopBridge {
        @JavascriptInterface
        fun postAction(requestId: String, rawJson: String, @Suppress("UNUSED_PARAMETER") ignoredApproved: Boolean) {
            val spec = currentSpec ?: return
            val parsed = parseDesktopActionBatch(rawJson)
            if (parsed == null) {
                runOnUiThread { notifyDesktopActionRejected(requestId) }
                return
            }
            val (allReadOnly, summary) = parsed
            if (allReadOnly) {
                AccountSessionCoordinator.emitDesktopActionRequested(
                    spec = spec,
                    requestId = requestId,
                    rawJson = rawJson,
                    approvedByUser = false,
                )
                return
            }
            runOnUiThread {
                if (isFinishing || isDestroyed) {
                    notifyDesktopActionRejected(requestId)
                    return@runOnUiThread
                }
                AlertDialog.Builder(this@AccountWebActivity)
                    .setTitle(AccountSessionLanguage.text("确认远程执行电脑操作", "Confirm Remote Desktop Action"))
                    .setMessage(summary)
                    .setPositiveButton(AccountSessionLanguage.text("允许执行", "Allow")) { _, _ ->
                        AccountSessionCoordinator.emitDesktopActionRequested(
                            spec = spec,
                            requestId = requestId,
                            rawJson = rawJson,
                            approvedByUser = true,
                        )
                    }
                    .setNegativeButton(AccountSessionLanguage.text("拒绝", "Deny")) { _, _ ->
                        notifyDesktopActionRejected(requestId)
                    }
                    .setOnCancelListener {
                        notifyDesktopActionRejected(requestId)
                    }
                    .show()
            }
        }
    }

    private fun abortBlobSession(token: String): Long? {
        val session = synchronized(blobLock) { activeBlobSessions.remove(token) } ?: return null
        runCatching { session.stream.close() }
        session.tempFile.delete()
        return session.generation
    }

    private fun cancelAllBlobTransfers() {
        val sessions = synchronized(blobLock) {
            pendingBlobTokens.clear()
            activeBlobSessions.values.toList().also { activeBlobSessions.clear() }
        }
        for (s in sessions) {
            runCatching { s.stream.close() }
            s.tempFile.delete()
        }
    }

    private fun copyStreamWithCheck(input: InputStream, output: OutputStream, sessionGen: Long) {
        val buf = ByteArray(16 * 1024)
        while (true) {
            if (Thread.currentThread().isInterrupted || sessionGen != activeSessionGeneration.get()) {
                throw InterruptedException(AccountSessionLanguage.text("会话已切换", "Session switched"))
            }
            val n = input.read(buf)
            if (n <= 0) break
            output.write(buf, 0, n)
        }
        output.flush()
    }

    private fun onDownloadCompleted(sessionGen: Long, saved: AndroidDownloads.Saved) {
        uiHandler.post {
            if (isFinishing || isDestroyed || sessionGen != activeSessionGeneration.get()) return@post
            lastDownloadedUri = saved.openUri
            lastDownloadedMime = saved.mimeType
            lastDownloadedFallbackDir = saved.directory
            val prefix = if (saved.publicDownloads) {
                AccountSessionLanguage.text("已保存到「下载」：", "Saved to Downloads: ")
            } else {
                AccountSessionLanguage.text("已保存（应用下载目录）：", "Saved to app downloads: ")
            }
            showDownloadStatus(
                text = "$prefix${saved.filename}",
                canOpen = saved.openUri != null,
                showDir = saved.publicDownloads,
                isError = false,
                autoHide = true,
            )
        }
    }

    private fun onDownloadFailed(sessionGen: Long, reason: String) {
        uiHandler.post {
            if (isFinishing || isDestroyed || sessionGen != activeSessionGeneration.get()) return@post
            lastDownloadedUri = null
            showDownloadStatus(
                text = AccountSessionLanguage.text("下载失败：$reason", "Download failed: $reason"),
                canOpen = false,
                showDir = false,
                isError = true,
                autoHide = true,
            )
        }
    }

    private fun showDownloadStatus(
        text: String,
        canOpen: Boolean,
        showDir: Boolean,
        isError: Boolean,
        autoHide: Boolean,
    ) {
        cancelDownloadBannerTimer()
        downloadBannerText.text = text
        downloadBannerText.setTextColor(
            Color.parseColor(if (isError) "#B91C1C" else "#111827")
        )
        downloadOpenBtn.visibility = if (canOpen) View.VISIBLE else View.GONE
        downloadDirBtn.visibility = if (showDir) View.VISIBLE else View.GONE
        downloadBannerRoot.visibility = View.VISIBLE
        if (autoHide) {
            val task = Runnable { hideDownloadBanner() }
            downloadBannerHideRunnable = task
            uiHandler.postDelayed(task, 10_000L)
        }
    }

    private fun cancelDownloadBannerTimer() {
        downloadBannerHideRunnable?.let { uiHandler.removeCallbacks(it) }
        downloadBannerHideRunnable = null
    }

    private fun hideDownloadBanner() {
        cancelDownloadBannerTimer()
        downloadBannerRoot.visibility = View.GONE
    }

    private fun openLastDownloadedFile() {
        val uri = lastDownloadedUri ?: return
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, lastDownloadedMime)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        try {
            startActivity(intent)
        } catch (_: ActivityNotFoundException) {
            val generic = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "*/*")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            if (runCatching { startActivity(generic) }.isFailure) {
                showDownloadStatus(
                    text = AccountSessionLanguage.text(
                        "暂无可直接打开此格式的应用，请点「下载目录」查看",
                        "No app can open this file type. Find it in Downloads.",
                    ),
                    canOpen = false,
                    showDir = true,
                    isError = false,
                    autoHide = true,
                )
            }
        } catch (_: Throwable) {
            openDownloadsFolder()
        }
    }

    private fun openDownloadsFolder() {
        val openedDownloads = runCatching {
            startActivity(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS))
        }.isSuccess
        if (openedDownloads) return

        val openedDoc = runCatching {
            val docIntent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE)
                type = "*/*"
            }
            startActivity(docIntent)
        }.isSuccess
        if (!openedDoc) {
            val hint = lastDownloadedFallbackDir?.absolutePath
                ?: AccountSessionLanguage.text("系统「文件管理 -> 下载」", "Files → Downloads")
            showDownloadStatus(
                text = AccountSessionLanguage.text("请前往 $hint 查看已下载文件", "Find downloaded files in $hint"),
                canOpen = lastDownloadedUri != null,
                showDir = false,
                isError = false,
                autoHide = true,
            )
        }
    }
}
