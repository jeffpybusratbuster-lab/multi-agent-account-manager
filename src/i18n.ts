import { english } from "./locales/en";
import { indonesian } from "./locales/id";

export type AppLanguage = "id" | "en";

const LANGUAGE_STORAGE_KEY = "maam_language";
const translations: Readonly<Record<AppLanguage, Readonly<Record<string, string>>>> = {
  id: indonesian,
  en: english,
};

function loadLanguage(): AppLanguage {
  try {
    const saved = localStorage.getItem(LANGUAGE_STORAGE_KEY);
    if (saved === "id" || saved === "en") return saved;
    // A saved Chinese preference from before the MusK v2 language switch
    // becomes Indonesian; Chinese is no longer offered.
    if (saved === "zh-CN") return "id";
  } catch {
  }
  return /^id(?:-|$)/i.test(navigator.language) ? "id" : "en";
}

let language = loadLanguage();
document.documentElement.lang = language;
document.title = "Wasis · AI Account Manager";

export function getLanguage(): AppLanguage {
  return language;
}

export function setLanguage(next: AppLanguage): void {
  language = next;
  document.documentElement.lang = next;
  document.title = "Wasis · AI Account Manager";
  try {
    localStorage.setItem(LANGUAGE_STORAGE_KEY, next);
  } catch {
  }
}

export function escapeHtml(value: string): string {
  return value
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

type MessageValue = string | number | boolean | null | undefined;

function interpolate(message: string, values: MessageValue[]): string {
  if (values.length === 0) return message;
  return message.replace(/\{(\d+)\}/g, (placeholder, index) =>
    Number(index) < values.length ? String(values[Number(index)]) : placeholder
  );
}

function lookup(source: string): string {
  if (Object.hasOwn(translations[language], source)) return translations[language][source];
  if (language !== "en" && Object.hasOwn(translations.en, source)) return translations.en[source];
  return source;
}

export function t(source: string, ...values: MessageValue[]): string {
  return interpolate(lookup(source), values);
}

export function tHtml(source: string, ...values: MessageValue[]): string {
  return interpolate(escapeHtml(lookup(source)), values);
}

const CJK_RE = /[\u4e00-\u9fff]/;

const BACKEND_EXACT_EN: Readonly<Record<string, string>> = {
  "每日上限": "Daily limit",
  "每月上限": "Monthly limit",
  "周限额": "Weekly limit",
  "5小时限额": "5h limit",
  "5小时": "5h",
  "每日": "Daily",
  "月上限": "Monthly",
  "额外": "Extra",
  "额外的使用额度": "Extra usage quota",
  "额外额度": "Extra quota",
  "基础额度": "Base quota",
  "免费额度": "Free quota",
  "订阅版": "Subscribed",
  "赠送版": "Complimentary",
  "免费版": "Free",
  "无限额度": "Unlimited",
  "额度充足": "Sufficient quota",
  "额度偏低": "Low quota",
  "额度已用尽": "Quota depleted",
  "已用尽": "Depleted",
  "已满": "Full",
  "用尽": "Depleted",
  "已限额": "Rate limited",
  "从不过期": "Never expires",
  "正在同步额度…": "Syncing quota…",
  "协议已连接": "Connected",
  "Dot 已连接": "Dot connected",
  "ChatGPT Dot 原生通道": "ChatGPT Dot Protocol",
  "ChatGPT 订阅": "ChatGPT Plan",
  "Hark 额度": "Hark Quota",
  "Hark 用量": "Hark Usage",
  "小豆额度": "Xiaodou Quota",
  "即将重置": "Resetting soon",
  "Credits 可用": "Credits available",
  "Credits 无限": "Unlimited credits",
  "正常": "Normal",
  "可用": "Available",
  "套餐": "Plan",
  "今日": "Today",
  "周": "Weekly",
  "云端连接测试通过": "Cloud connection verified",
  "WebDAV 连接测试通过": "WebDAV connection verified",
  "已手动加密上传至云端": "Encrypted & uploaded to cloud",
  "已从云端拉取并合并": "Pulled and merged from cloud",
  "自动静默同步完成": "Auto sync completed",
  "登录态变更已自动同步至云端": "Session update synced to cloud",
  "自动同步已关闭": "Auto sync is off",
  "云端尚无备份，变更后将自动创建": "No cloud backup yet; will create after changes",
  "Cue 登录成功，已接入原生协议通道": "Cue signed in via direct protocol",
  "Hark Google 登录成功，正在打开账号…": "Hark Google sign-in succeeded. Opening account…",
  "已同步 ChatGPT Dot 协议状态与额度信息": "Synced ChatGPT Dot status and quota",
  "已同步 Hark 轻量协议状态与额度": "Synced Hark status and quota",
  "已同步 Muse 轻量协议状态与额度": "Synced Muse status and quota",
  "已同步小豆协议状态与额度": "Synced Xiaodou status and quota",
  "已通过 Cookie 更新账号登录态并刷新页面": "Session updated via cookie and page reloaded",
  "已通过 Cookie 更新账号登录态，点击账号即可加载": "Session updated via cookie. Click the account to load",
  "已通过 Cookie 更新账号登录态，点击账号即可进入": "Session updated via cookie. Click the account to open",
  "已通过 Cookie 添加一个账号": "Account added via cookie",
  "已保存并启用全局前置线路中转代理": "Global relay proxy saved and enabled",
  "已关闭全局前置线路中转代理": "Global relay proxy disabled",
  "已开启协议抓包诊断：请在账号页面触发一次授权点击或文件上传，再到设置中导出抓包": "Packet diagnostics enabled. Trigger an auth click or upload, then export from Settings.",
  "已关闭协议抓包诊断": "Packet diagnostics disabled",
  "已在应用内打开 Google 授权弹窗，完成授权后将自动返回…": "Google sign-in popup opened. Returns automatically after completion…",
  "已在系统浏览器打开 Google 授权页；完成授权后本页连接器状态会自动同步（如回调页提示登录，请在系统浏览器登录同一 Muse 账号）": "Google sign-in opened in system browser. Sign in to the same Muse account to sync automatically.",
  "Google OAuth 按政策禁止内嵌 WebView，请使用邮箱、手机号登录，或点击账号设置使用「导入 Cookie」载入系统浏览器登录态": "Google OAuth blocks embedded WebViews. Sign in with email/phone or import cookies in Account Settings.",
  "已在系统浏览器打开站点，登录后可在账号设置导入 Cookie": "Opened the site in your browser. Sign in there, then import cookies in Account Settings.",
  "Google OAuth 按政策需使用系统浏览器，请使用邮箱/手机号登录，或在账号设置中通过「导入 Cookie」载入登录态": "Google OAuth requires the system browser. Sign in with email/phone or import cookies in Account Settings.",
  "OpenAI 浏览器授权等待超时（10 分钟），可重新点击登录": "OpenAI browser sign-in timed out (10 min). Try signing in again.",
  "该账号正在清理本地资料，请稍后重试或重新创建": "Account local data is still cleaning up. Retry shortly or recreate.",
  "账号归属核对失败，已回到管理页": "Account ownership check failed; returned to manager.",
  "上次已提交账号的系统 Profile 已丢失，已停留在管理页": "Saved account system profile is missing; stayed on manager.",
  "上次已提交账号的 Windows WebView2 资料目录缺失，已停留在管理页": "Saved Windows WebView2 profile folder is missing; stayed on manager.",
  "上次记录的账号键不存在或已清理，已回到管理页": "Last active account no longer exists; returned to manager.",
  "HTTP 端点认证失败（401/403），请检查认证头与令牌": "HTTP endpoint auth failed (401/403). Check auth header and token.",
  "HTTP 端点认证失败（401/403）": "HTTP endpoint auth failed (401/403)",
  "远端尚无备份文件（404）": "No remote backup file found (404)",
  "远端 HTTP 备份内容为空": "Remote HTTP backup is empty",
  "远端 HTTP 备份体积超出限制": "Remote HTTP backup exceeds size limit",
  "HTTP 同步端点连接成功，已检测到远端加密备份": "HTTP sync endpoint connected; remote encrypted backup found",
  "HTTP 同步端点连通（远端尚无备份，可点击上传创建）": "HTTP sync endpoint reachable (no remote backup yet; click upload to create)",
  "Cloudflare 槽位访问口令不匹配（401/403）": "Cloudflare slot access token mismatch (401/403)",
  "Cloudflare 槽位尚无备份文件（404）": "No backup in Cloudflare slot (404)",
  "Cloudflare 槽位内容为空": "Cloudflare slot content is empty",
  "Cloudflare 槽位体积超出限制": "Cloudflare slot payload exceeds size limit",
  "同步包超过 Cloudflare Worker 大小上限": "Sync bundle exceeds Cloudflare Worker size limit",
  "GitHub Token 无效或缺少 gist 权限": "GitHub Token invalid or missing gist scope",
  "GitHub Token 无效或已过期": "GitHub Token invalid or expired",
  "GitHub 认证失败或缺少 gist 权限（401/403）": "GitHub auth failed or missing gist scope (401/403)",
  "GitHub Token 无效或无权读取该 Gist（401/403）": "GitHub Token invalid or cannot read Gist (401/403)",
  "找不到指定的 GitHub Gist（404）": "GitHub Gist not found (404)",
  "找不到指定的 Gist ID（404），可留空以便上传时自动创建私有 Gist": "Gist ID not found (404). Leave blank to auto-create a private Gist on upload.",
  "找不到指定的 Gist ID（404），请清空 Gist ID 以重新自动创建私有 Gist": "Gist ID not found (404). Clear Gist ID to auto-create a private Gist.",
  "尚未绑定 GitHub Gist ID，请先从源设备上传或填写已有 Gist ID": "GitHub Gist ID is not bound yet. Upload from source device first or enter an existing Gist ID.",
  "尚未绑定 GitHub Gist ID，请先在源设备上传或填写 Gist ID": "GitHub Gist ID is not bound yet. Upload from source device first or enter an existing Gist ID.",
  "请填写有效的 GitHub Token（需包含 gist 权限）": "Enter a valid GitHub Token (with gist scope)",
  "请填写 GitHub Token（需具备 gist 权限）": "Enter a GitHub Token (with gist scope)",
  "请填写 GitHub Token": "Enter a GitHub Token",
  "Cloudflare 槽位访问口令至少需要 8 个字符": "Cloudflare access token must be at least 8 characters",
  "Cloudflare 槽位名仅支持 1~64 位字母、数字、下划线或连字符": "Cloudflare slot ID supports 1–64 alphanumeric, _ or - chars only",
  "正在连接下载服务器...": "Connecting to download server…",
  "正在下载安装包...": "Downloading installer…",
  "正在校验安装包完整性...": "Verifying installer integrity…",
  "安装包 SHA-256 校验失败，请重试": "Installer SHA-256 verification failed. Please retry.",
  "更新包 SHA-256 校验失败，请重试": "Update package SHA-256 verification failed. Please retry.",
  "请先开启“允许安装未知来源应用”，开启后返回再次点击安装": "Enable \"Install unknown apps\" in settings, then return and tap Install again.",
  "已调起系统安装器，请按提示完成覆盖更新": "System installer opened. Follow prompts to update.",
  "已有更新任务正在进行中": "An update task is already in progress",
  "当前仓库尚未发布任何 GitHub Release 版本。": "No GitHub Release has been published yet.",
  "已下载更新包并打开文件": "Update downloaded and opened",
  "已启动安装程序，正在退出并完成替换...": "Installer launched, exiting to update…",
  "已在 Safari 打开新版 IPA 下载地址，下载后请通过自签工具覆盖安装": "Opened new IPA URL in Safari. Install via your sideloading tool.",
  "已打开 DMG 镜像，请将应用拖入 Applications 完成覆盖安装": "Opened DMG image. Drag the app into Applications to update.",
  "Cue 会话有效": "Cue session active",
  "Cue 用户登录态无效": "Cue session invalid",
  "Cue 未找到可用 Agent 会话": "No available Cue agent session found",
  "Cue Agent 返回错误": "Cue Agent returned an error",
  "Cue 未返回有效回复": "Cue did not return a valid reply",
  "ChatGPT Dot 鉴权已过期，请重新登录": "ChatGPT Dot auth expired. Please sign in again.",
  "ChatGPT 当前未登录，请重新授权登录": "ChatGPT is not signed in. Please authorize again.",
  "ChatGPT 触发风控验证，请切回网页端窗口手动完成验证": "ChatGPT triggered verification. Switch to web view to complete it.",
  "Hark 会话无效": "Hark session invalid",
  "Hark 未登录": "Hark is not signed in",
  "Hark 登录已过期": "Hark sign-in expired",
  "Muse 会话未登录": "Muse is not signed in",
  "Muse 登录已过期": "Muse sign-in expired",
  "Muse CVM 机密实例需走网页端": "Muse CVM instance requires web view",
  "Muse VM 暂未分配，回退 WebView": "Muse VM not ready; fell back to WebView",
  "小豆登录态已失效，请重新登录或导入 Cookie": "Xiaodou session expired. Sign in again or import cookies.",
  "小豆未返回有效文本内容": "Xiaodou returned empty text",
  "小豆流式回复失败": "Xiaodou stream reply failed",
  "缺少 Hark 登录 Cookie": "Missing Hark sign-in cookie",
  "缺少小豆（豆包）登录 Cookie": "Missing Xiaodou (Doubao) sign-in cookie",
  "所选代理池内没有可用节点（如已勾选订阅节点请先保存代理池）": "No available nodes in the selected proxy pool (save pool first if using subscription nodes)",
  "当前平台不支持内置 sing-box 二级链式代理测试": "Chained sing-box proxy testing is not supported on this platform",
  "仅账号管理页可以拉取云端同步": "Only Account Manager can pull cloud sync",
  "仅账号管理页可以生成云同步配置二维码": "Only Account Manager can generate cloud sync config QR",
  "仅账号管理页可以导入云同步配置": "Only Account Manager can import cloud sync config",
  "仅账号管理页可以保存云端同步配置": "Only Account Manager can save cloud sync config",
  "仅账号管理页可以测试云端连接": "Only Account Manager can test cloud connection",
  "仅账号管理页可以推送云端同步": "Only Account Manager can push cloud sync",
  "仅账号管理页可以配置浏览器伴侣": "Only Account Manager can configure browser companion",
  "仅账号管理页可以打开浏览器扩展目录": "Only Account Manager can open browser extension folder",
  "仅账号管理页可以预热账号": "Only Account Manager can prewarm accounts",
  "仅账号管理页可以批量切换轻量模式": "Only Account Manager can batch switch lightweight mode",
  "当前没有需要切换的账号": "No accounts need switching",
  "仅账号管理页可以读取媒体缓存": "Only Account Manager can read cached media",
  "仅账号管理页可以保存附件": "Only Account Manager can save attachments",
  "仅账号管理页可以保存消息通道配置": "Only Account Manager can save messaging channel settings",
  "仅账号管理页可以删除消息通道": "Only Account Manager can delete messaging channels",
  "仅账号管理页可以查看消息通道状态": "Only Account Manager can view messaging channel status",
  "仅账号管理页可以发起微信扫码绑定": "Only Account Manager can start WeChat QR sign-in",
  "仅账号管理页可以轮询微信扫码状态": "Only Account Manager can poll WeChat QR sign-in",
  "仅账号管理页可以保存笔记": "Only Account Manager can save notes",
  "仅账号管理页可以删除笔记": "Only Account Manager can delete notes",
  "仅账号管理页可以导出笔记": "Only Account Manager can export notes",
  "仅账号管理页可以切换 AI 笔记本权限": "Only Account Manager can change AI notebook permissions",
  "仅账号管理页可以处理 AI 笔记请求": "Only Account Manager can resolve AI note actions",
  "仅账号管理页可以撤销 AI 笔记操作": "Only Account Manager can undo AI note actions",
  "仅账号管理页可以处理群聊授权": "Only Account Manager can resolve group approvals",
  "仅账号管理页可以查看浏览器伴侣状态": "Only Account Manager can view browser companion status",
  "外部消息通道仅支持桌面端": "External messaging channels are desktop-only",
  "微信 iLink 通道仅支持桌面端": "WeChat iLink channel is desktop-only",
  "浏览器伴侣仅支持桌面端": "Browser companion is desktop-only",
  "无效的缓存文件名": "Invalid cache filename",
  "缓存媒体文件不存在": "Cached media file not found",
  "缓存文件体积过大，请使用保存功能到本地查看": "Cached file is too large for inline preview; use Save to open locally",
  "当前平台暂不支持保存到下载目录": "Saving to Downloads is not supported on this platform",
  "缓存文件已被清理或不存在": "Cached file was cleared or does not exist",
  "仅账号管理页可以刷新代理会话": "Only Account Manager can rotate proxy sessions",
  "仅账号管理页可以登录自建同步服务": "Only Account Manager can sign in to self-hosted sync",
  "仅账号管理页可以查看已登录设备": "Only Account Manager can list signed-in devices",
  "仅账号管理页可以踢出同步设备": "Only Account Manager can revoke sync devices",
  "仅账号管理页可以退出自建同步登录": "Only Account Manager can sign out of self-hosted sync",
  "仅账号管理页可以拉取实时消息": "Only Account Manager can pull realtime messages",
  "请先登录或注册自建同步账号": "Please sign in or register a self-hosted sync account first",
  "请先登录自建同步账号": "Please sign in to self-hosted sync first",
  "自建同步地址格式无效": "Invalid self-hosted sync server URL",
  "自建同步协议无效": "Invalid self-hosted sync protocol",
  "自建同步连接成功，已检测到远端加密快照": "Self-hosted sync connected; remote encrypted snapshot found",
  "自建同步连通（远端尚无快照，可点击上传或发送消息创建）": "Self-hosted sync reachable (no remote snapshot yet)",
  "自建同步服务账号连接成功": "Self-hosted sync account connected",
  "自建同步登录已失效，请重新登录": "Self-hosted sync session expired. Please sign in again",
  "自建同步服务未保存云端快照（404）": "No snapshot saved on self-hosted sync server (404)",
  "自建同步快照内容为空": "Self-hosted sync snapshot is empty",
  "自建同步快照体积超出限制": "Self-hosted sync snapshot exceeds size limit",
  "实时消息已是最新": "Realtime messages are up to date",
  "已退出自建同步账号": "Signed out of self-hosted sync",
  "尚未配置自建同步加密口令": "Self-hosted sync passphrase is not configured",
  "自建同步服务地址格式无效": "Invalid self-hosted sync server URL",
  "自建同步服务协议无效": "Invalid self-hosted sync server protocol",
  "访问令牌包含非法换行符": "Access token contains illegal line breaks",
  "用户名需为 3~64 个字符": "Username must be 3–64 characters",
  "用户名仅支持字母、数字及 . _ - @": "Username supports letters, digits, and . _ - @ only",
  "登录密码长度需为 6~256 个字符": "Password must be 6–256 characters",
  "密码长度需在 6~256 个字符之间": "Password must be between 6 and 256 characters",
  "注册失败": "Registration failed",
  "登录失败": "Sign-in failed",
  "解析自建同步登录响应失败": "Failed to parse self-hosted sync login response",
  "自建同步登录状态已失效，请重新登录": "Self-hosted sync session expired. Please sign in again",
  "自建同步登录已失效或被下线，请重新登录": "Self-hosted sync session expired or revoked. Please sign in again",
  "获取设备列表失败": "Failed to fetch device list",
  "解析设备列表响应失败": "Failed to parse device list response",
  "目标设备 ID 无效": "Invalid target device ID",
  "未找到目标设备": "Target device not found",
  "下线设备失败": "Failed to revoke device",
  "自建同步服务不可达": "Self-hosted sync server unreachable",
  "自建同步服务连通，尚未登录（当前开放注册，请先注册或登录账号）": "Self-hosted sync reachable, not signed in (registration is open; register or sign in first)",
  "自建同步服务连通，尚未登录（请用已有账号密码登录）": "Self-hosted sync reachable, not signed in (sign in with an existing account)",
  "测试自建同步失败": "Failed to test self-hosted sync",
  "自建同步账号已就绪（尚无快照，上传后将自动同步）": "Self-hosted sync ready (no snapshot yet; uploads automatically after changes)",
  "云端快照已被其他设备更新，请先拉取一次再上传": "Cloud snapshot was updated by another device. Pull first before uploading",
  "云端快照已被其他设备更新，请先拉取合并后重试": "Cloud snapshot was updated by another device. Pull and merge before retrying",
  "上传快照到自建服务失败": "Failed to upload snapshot to self-hosted server",
  "从自建服务拉取快照失败": "Failed to pull snapshot from self-hosted server",
  "解析自建服务快照失败": "Failed to parse self-hosted snapshot",
  "自建同步服务尚无云端快照": "No cloud snapshot on self-hosted sync server yet",
  "推送增量事件失败": "Failed to push incremental events",
  "拉取增量事件失败": "Failed to pull incremental events",
  "解析自建服务增量事件失败": "Failed to parse self-hosted incremental events",
  "同步附件 SHA-256 标识无效": "Invalid sync attachment SHA-256",
  "上传加密附件失败": "Failed to upload encrypted attachment",
  "云端暂未同步该附件（请先在原设备上传同步）": "Attachment not synced to cloud yet (sync from the original device first)",
  "下载加密附件失败": "Failed to download encrypted attachment",
  "同步附件哈希校验失败": "Synced attachment hash verification failed",
  "注册邀请码无效": "Invalid registration invite code",
  "服务端已关闭注册": "Registration is closed on the server",
  "已存在管理员账号，服务端已自动关闭公开注册": "Admin account exists; public registration is automatically closed",
  "用户名已存在": "Username already exists",
  "用户名或密码错误": "Invalid username or password",
  "缺少访问令牌": "Missing access token",
  "登录令牌已失效或设备已被下线": "Access token expired or device revoked",
  "快照密文不能为空": "Snapshot ciphertext cannot be empty",
  "快照体积超出服务端限制": "Snapshot exceeds server size limit",
  "事件列表不能为空": "Event list cannot be empty",
  "事件字段无效或超出大小限制": "Invalid event payload or size limit exceeded",
  "单次最多提交 200 条增量事件": "Maximum 200 incremental events per batch",
  "Blob 内容不能为空": "Blob content cannot be empty",
  "Blob 标识必须为 64 位小写十六进制 SHA-256": "Blob ID must be 64 lowercase hex SHA-256 chars",
  "Blob 超出体积限制": "Blob exceeds size limit",
  "内容 SHA-256 与路径不一致": "Content SHA-256 does not match path",
  "未找到目标 Blob": "Target blob not found",
  "保存 Blob 失败": "Failed to save blob",
  "写入 Blob 失败": "Failed to write blob",
  "创建 Blob 目录失败": "Failed to create blob directory",
  "写入快照失败": "Failed to write snapshot",
  "提交事件失败": "Failed to commit events",
  "提交失败": "Commit failed",
  "读取事件失败": "Failed to read events",
  "读取请求体失败": "Failed to read request body",
  "请求体积超出服务端限制": "Request body exceeds server size limit",
  "JSON 格式无效": "Invalid JSON format",
  "JSON 解析失败": "Failed to parse JSON",
  "未知接口路径": "Unknown endpoint path",
  "服务内部繁忙": "Server busy internally",
  "服务繁忙": "Server busy",
  "数据库读取失败": "Failed to read database",
  "事务开启失败": "Failed to begin database transaction",
  "创建用户失败": "Failed to create user",
  "签发设备令牌失败": "Failed to issue device token",
  "查询失败": "Query failed",
  "查询设备失败": "Failed to query devices",
  "Muse 审批 ID 格式无效": "Invalid Muse approval ID format",
  "网页会话收到新回复": "New reply received in web session",
  "同步时上轮回复未完成": "Previous reply incomplete during sync",
  "初始化事件密钥派生失败": "Failed to initialize event key derivation",
  "初始化事件加密器失败": "Failed to initialize event cipher",
  "加密增量事件失败": "Failed to encrypt incremental event",
  "增量事件密文格式无效": "Invalid incremental event ciphertext format",
  "不支持的增量事件加密版本": "Unsupported incremental event encryption version",
  "增量事件 salt 损坏": "Corrupted incremental event salt",
  "增量事件 nonce 损坏": "Corrupted incremental event nonce",
  "增量事件密文损坏": "Corrupted incremental event ciphertext",
  "增量事件加密参数长度无效": "Invalid incremental event cipher parameter length",
  "初始化事件解密器失败": "Failed to initialize event decryptor",
  "同步口令不匹配或增量事件已损坏": "Passphrase mismatch or corrupted incremental event",
  "解析增量事件内容失败": "Failed to parse incremental event payload",
  "附件内容为空": "Attachment content is empty",
  "附件体积超出 14MB 同步上限": "Attachment size exceeds 14MB sync limit",
  "初始化附件加密器失败": "Failed to initialize attachment cipher",
  "加密附件失败": "Failed to encrypt attachment",
  "同步附件密文格式无效": "Invalid sync attachment ciphertext format",
  "不支持的同步附件加密版本": "Unsupported sync attachment encryption version",
  "同步附件 salt 损坏": "Corrupted sync attachment salt",
  "同步附件 nonce 损坏": "Corrupted sync attachment nonce",
  "同步附件密文损坏": "Corrupted sync attachment ciphertext",
  "同步附件加密参数长度无效": "Invalid sync attachment cipher parameter length",
  "初始化附件解密器失败": "Failed to initialize attachment decryptor",
  "同步口令不匹配或附件密文已损坏": "Passphrase mismatch or corrupted attachment ciphertext",
  "绑定的代理池或指定节点不可用": "Bound proxy pool or selected node is unavailable",
  "无法打开目录选择器": "Unable to open folder picker",
  "下载目录路径包含不支持的字符": "Download folder path contains unsupported characters",
  "仅账号管理页可以选择下载目录": "Only Account Manager can pick a download folder",
  "当前平台不支持选择下载目录": "Selecting a download folder is not supported on this platform",
  "订阅节点缺少本地端口": "Subscription node is missing a local port",
  "无法获取下载目录": "Unable to resolve downloads directory",
  "等待页面预热连接后自动发送…": "Waiting for page warm-up before sending…",
  "等待页面就绪，正在重试发送…": "Waiting for page to become ready, retrying send…",
  "Dot 网页模式仅支持桌面端": "Dot web mode is only supported on desktop",
  "已在等待当前 Cue 账号的浏览器授权": "Already waiting for browser authorization for this Cue account",
  "等待浏览器授权超过 10 分钟，请重新登录": "Browser authorization timed out after 10 minutes, please sign in again",
  "Hark 授权已失效，请返回登录页重试": "Hark authorization expired, please return to the sign-in page and retry",
  "Hark 授权回调缺少有效凭据": "Hark authorization callback is missing valid credentials",
  "Hark 登录回调校验失败，请重新登录": "Hark sign-in callback verification failed, please sign in again",
  "写入账号 Cookie 中断": "Interrupted while writing account cookies",
  "写入账号 Cookie 超时": "Timed out while writing account cookies",
  "读取账号 Cookie 失败": "Failed to read account cookies",
  "读取账号 Cookie 中断": "Interrupted while reading account cookies",
  "读取账号 Cookie 超时": "Timed out while reading account cookies",
  "请至少开启「系统弹窗通知」或「提示音」中的一项": "Enable at least one of Desktop Popup Notification or Sound Alert",
  "拉取订阅超时，请检查网络连接或代理设置": "Subscription fetch timed out. Check your network connection or proxy settings.",
};

const BACKEND_PATTERN_RULES: ReadonlyArray<readonly [RegExp, (...args: string[]) => string]> = [
  [/^(.+?)\s*·\s*每日$/, (_, p) => `${tBackend(p)} · Daily`],
  [/^(.+?)\s*·\s*每月$/, (_, p) => `${tBackend(p)} · Monthly`],
  [/^(?:已使用|已用)\s*(\d+(?:\.\d+)?)%$/, (_, pct) => `Used ${pct}%`],
  [/^已用\s*(.+?)\s*\/\s*(.+)$/, (_, u, total) => `Used ${u} / ${total}`],
  [/^(\d+(?:\.\d+)?)%（剩余\s*(.+?)）$/, (_, pct, rem) => `${pct}% (${rem} left)`],
  [/^剩余\s*(\d+(?:\.\d+)?)%$/, (_, pct) => `${pct}% left`],
  [/^剩余(?:额度)?\s*(.+)$/, (_, rem) => `${rem} left`],
  [/^余\s*(.+?)\s*积分$/, (_, rem) => `${rem} credits left`],
  [/^余\s*(.+)$/, (_, rem) => `${rem} left`],
  [/^(.+?)\s*积分$/, (_, n) => `${n} credits`],
  [/^Credits 余额\s*(.+)$/, (_, bal) => `Credits: ${bal}`],
  [/^当前\s*(.+?)\s*\/\s*(.+)$/, (_, cur, max) => `${cur} / ${max}`],
  [/^今天\s*(.+?)\s*重置$/, (_, tm) => `Resets today ${tm}`],
  [/^明天\s*(.+?)\s*重置$/, (_, tm) => `Resets tomorrow ${tm}`],
  [/^(?:将在\s*)?(\d{4})年(\d{1,2})月(\d{1,2})日(?:\s*([0-9:]+))?\s*重置$/, (_, y, m, d, tm) => (tm ? `Resets ${y}-${m}-${d} ${tm}` : `Resets ${y}-${m}-${d}`)],
  [/^(?:将在\s*)?(\d{1,2})月(\d{1,2})日(?:\s*([0-9:]+))?\s*重置$/, (_, m, d, tm) => (tm ? `Resets ${m}/${d} ${tm}` : `Resets ${m}/${d}`)],
  [/^(?:每周限额将在|周限额重置时间[:：]?|将在)\s*(.+?)\s*重置$/, (_, val) => `Resets ${val}`],
  [/^(?:每周限额将在|周限额重置时间[:：]?|将在)\s*(.+)$/, (_, val) => `Resets ${val}`],
  [/^约\s*(\d+)\s*天后重置$/, (_, d) => `Resets in ~${d}d`],
  [/^约\s*(\d+)\s*小时\s*(\d+)\s*分\s*后重置$/, (_, h, m) => `Resets in ~${h}h ${m}m`],
  [/^约\s*(\d+)\s*小时后重置$/, (_, h) => `Resets in ~${h}h`],
  [/^约\s*(\d+)\s*分钟后重置$/, (_, m) => `Resets in ~${m}m`],
  [/^(.+?)\s*重置$/, (_, tm) => `Resets ${tm}`],
  [/^周期[:：]\s*(.+)$/, (_, period) => `Period: ${period}`],
  [/^有效期至\s*(.+)$/, (_, d) => `Valid until ${d}`],
  [/^(.+?)额度$/, (_, name) => `${tBackend(name)} quota`],
  [/^已开启自动同步（每\s*(\d+)\s*分钟\s*\/\s*登录变更即时触发）$/, (_, mins) => `Auto sync on (every ${mins} min / instant on sign-in)`],
  [/^已开启自动同步（每\s*(\d+)\s*分钟）$/, (_, mins) => `Auto sync on (every ${mins} min)`],
  [/^(启动|恢复)检查：本地已是最新$/, (_, phase) => `${phase === "启动" ? "Startup" : "Resume"} check: up to date`],
  [
    /^(启动|恢复)已自动合并（新增\s*(\d+)\s*\/\s*更新\s*(\d+)\s*账号(?:\s*\/\s*同步\s*(\d+)\s*登录态)?）$/,
    (_, phase, a, u, c) =>
      `${phase === "启动" ? "Startup" : "Resume"} auto-merged (+${a} added, ${u} updated${c ? `, ${c} sessions` : ""})`,
  ],
  [/^已注册并登录自建账号\s+(.+)$/, (_, u) => `Registered and signed in as ${u}`],
  [/^已登录自建账号\s+(.+)$/, (_, u) => `Signed in as ${u}`],
  [/^已同步\s*(\d+)\s*条最新消息与变更$/, (_, n) => `Synced ${n} new message(s) and update(s)`],
  [/^自建同步连接成功，云端已有快照（版本\s*#(\d+)）$/, (_, rev) => `Self-hosted sync connected; remote snapshot found (v${rev})`],
  [/^Muse VM 状态异常 \(([^)]+)\)，回退 WebView$/, (_, s) => `Muse VM abnormal state (${s}); fell back to WebView`],
  [/^(启动|恢复)自动拉取跳过：(.*)$/, (_, phase, reason) => `${phase === "启动" ? "Startup" : "Resume"} auto-pull skipped: ${tBackend(reason)}`],
  [/^(启动|恢复)自动合并失败：(.*)$/, (_, phase, reason) => `${phase === "启动" ? "Startup" : "Resume"} auto-merge failed: ${tBackend(reason)}`],
  [
    /^同步完成：新增\s*(\d+)\s*个账号，更新\s*(\d+)\s*个账号，写入\s*(\d+)\s*个账号登录态(?:，合并\s*(\d+)\s*个代理池)?(?:，代理池启动失败（(.*?)）)?(?:，(\d+)\s*个账号登录态写入失败（(.*)）)?$/,
    (_, a, u, c, pools, proxyErr, failCnt, failErr) =>
      `Synced: +${a} added, ${u} updated, ${c} sessions written${pools ? `, ${pools} proxy pools merged` : ""}${proxyErr ? `, proxy pool start failed (${tBackend(proxyErr)})` : ""}${failCnt ? `, ${failCnt} failed (${tBackend(failErr || "")})` : ""}`,
  ],
  [/^自动(上传|加密|解密|同步打包)失败：(.*)$/, (_, kind, reason) => {
    const map: Record<string, string> = { "上传": "upload", "加密": "encryption", "解密": "decryption", "同步打包": "packaging" };
    return `Auto-${map[kind] ?? "sync"} failed: ${tBackend(reason)}`;
  }],
  [/^已同步 Cue Agent\/角色列表（共\s*(\d+)\s*个）$/, (_, count) => `Synced Cue roles (${count} total)`],
  [/^已为「(.+?)」开启原生轻量单聊，已释放网页视图$/, (_, alias) => `Enabled lightweight chat for "${alias}" and released webview`],
  [/^已将「(.+?)」切换回网页端模式$/, (_, alias) => `Switched "${alias}" back to web view`],
  [/^已为「(.+?)」刷新代理会话 IP$/, (_, alias) => `Rotated proxy session IP for "${alias}"`],
  [/^已切换 Cue 角色：(.+)$/, (_, name) => `Switched Cue role: ${name}`],
  [/^已切换到话题：(.+)$/, (_, title) => `Switched topic: ${title}`],
  [/^已归档并开启新的\s*(.+?)\s*对话$/, (_, name) => `Archived and started a new ${tBackend(name)} chat`],
  [/^已添加自定义隔离站点「(.+?)」$/, (_, name) => `Added custom site "${name}"`],
  [/^已删除自定义站点「(.+?)」$/, (_, name) => `Deleted custom site "${name}"`],
  [/^已导出对话记录至下载目录：(.+)$/, (_, file) => `Exported chat to Downloads: ${file}`],
  [/^已导出抓包诊断（(\d+)\s*条请求\/帧，(\d+)\s*条脚本线索）：(.+)$/, (_, r, s, p) => `Exported diagnostics (${r} requests/frames, ${s} script hints): ${p}`],
  [/^Cloudflare 槽位 \[(.+?)\] 连接成功，已检测到云端备份$/, (_, slot) => `Connected to Cloudflare slot [${slot}]; remote backup found`],
  [/^Cloudflare 槽位 \[(.+?)\] 可用（尚无数据，上传后将自动绑定此口令）$/, (_, slot) => `Cloudflare slot [${slot}] ready (empty; first upload binds this token)`],
  [/^GitHub Gist 连接成功，已检测到文件\s*(.+)$/, (_, file) => `Connected to GitHub Gist; found file ${file}`],
  [/^GitHub Gist 连接成功（尚未包含\s*(.+?)，上传后将写入）$/, (_, file) => `Connected to GitHub Gist (${file} not found yet; will create on upload)`],
  [/^GitHub Token 验证通过（(.+?)），首次上传将自动创建私有 Gist$/, (_, login) => `GitHub Token verified (${login}); first upload will create a private Gist`],
  [/^(打开独立会话页面失败|连接云同步服务失败|页面加载失败|OpenAI 授权失败|拉起系统浏览器完成 Google 授权失败|拉起系统浏览器失败|Hark 授权失败|写入 Cookie 失败|读取账号 Cookie 失败|访问 Windows WebView2 失败|提交账号记录写盘失败|下载更新包失败|网络请求失败|拉取交流群配置失败|加密上传失败|上传到 Cloudflare 槽位失败|上传到 GitHub Gist 失败|上传到 HTTP 端点失败|从 GitHub Gist 拉取失败|从 Cloudflare 槽位拉取失败|从 HTTP 端点拉取失败|构造 WS 请求失败|连接实时同步通道失败|创建媒体缓存目录失败|写入下载媒体失败|序列化增量事件失败|编码增量事件失败|编码加密附件失败|Muse lease-vm 失败|无法创建临时下载目录|代理配置未就绪)[:：]?\s*(.*)$/, (_, prefix, rest) => {
    const labelMap: Record<string, string> = {
      "打开独立会话页面失败": "Failed to open session",
      "连接云同步服务失败": "Cloud sync connection failed",
      "页面加载失败": "Page load failed",
      "OpenAI 授权失败": "OpenAI auth failed",
      "拉起系统浏览器完成 Google 授权失败": "Failed to open system browser for Google sign-in",
      "拉起系统浏览器失败": "Failed to open system browser",
      "Hark 授权失败": "Hark authorization failed",
      "写入 Cookie 失败": "Failed to write cookies",
      "读取账号 Cookie 失败": "Failed to read account cookies",
      "访问 Windows WebView2 失败": "Failed to access Windows WebView2",
      "提交账号记录写盘失败": "Failed to save account record",
      "下载更新包失败": "Failed to download update",
      "网络请求失败": "Network request failed",
      "拉取交流群配置失败": "Failed to fetch community info",
      "加密上传失败": "Encrypted upload failed",
      "上传到 Cloudflare 槽位失败": "Cloudflare upload failed",
      "上传到 GitHub Gist 失败": "GitHub Gist upload failed",
      "上传到 HTTP 端点失败": "HTTP endpoint upload failed",
      "从 GitHub Gist 拉取失败": "GitHub Gist pull failed",
      "从 Cloudflare 槽位拉取失败": "Cloudflare pull failed",
      "从 HTTP 端点拉取失败": "HTTP endpoint pull failed",
      "构造 WS 请求失败": "Failed to build WebSocket request",
      "连接实时同步通道失败": "Failed to connect realtime sync channel",
      "创建媒体缓存目录失败": "Failed to create media cache directory",
      "写入下载媒体失败": "Failed to write downloaded media",
      "序列化增量事件失败": "Failed to serialize incremental event",
      "编码增量事件失败": "Failed to encode incremental event",
      "编码加密附件失败": "Failed to encode encrypted attachment",
      "Muse lease-vm 失败": "Muse lease-vm failed",
      "无法创建临时下载目录": "Failed to create temporary download directory",
      "代理配置未就绪": "Proxy configuration is not ready",
    };
    const head = labelMap[prefix] ?? "Operation failed";
    return rest ? `${head}: ${tBackend(rest)}` : head;
  }],
  [/^(?:ChatGPT|Cue) 登录已失效 \(HTTP (\d+)\)$/, (_, code) => `Sign-in expired (HTTP ${code})`],
  [/^小豆(?:会话|登录态)已失效\s*\(([^)]+)\)$/, (_, code) => `Xiaodou session expired (${code})`],
  [/^(.+?)（HTTP\s*(\d+)）$/, (_, msg, code) => `${tBackend(msg)} (HTTP ${code})`],
  [/^(.+?)\s*\(HTTP\s*(\d+)\)$/, (_, msg, code) => `${tBackend(msg)} (HTTP ${code})`],
  [/^解析上传附件「(.+?)」失败[:：]\s*(.*)$/, (_, name, err) => `Failed to parse attachment "${name}": ${tBackend(err)}`],
  [/^缓存上传附件「(.+?)」失败[:：]\s*(.*)$/, (_, name, err) => `Failed to cache attachment "${name}": ${tBackend(err)}`],
  [/^读取缓存媒体失败[:：]\s*(.*)$/, (_, err) => `Failed to read cached media: ${tBackend(err)}`],
  [/^保存文件失败[:：]\s*(.*)$/, (_, err) => `Failed to save file: ${tBackend(err)}`],
  [/^指挥派单\s*·\s*R(\d+)$/, (_, r) => `Commander Dispatch · R${r}`],
  [/^已将\s*(\d+)\s*个账号切换为原生轻量模式$/, (_, n) => `Switched ${n} accounts to native lightweight mode`],
  [/^已将\s*(\d+)\s*个账号切回网页端模式$/, (_, n) => `Switched ${n} accounts back to web view mode`],
];

export function tBackend(source: string): string {
  if (!source || !CJK_RE.test(source)) {
    return source;
  }
  const trimmed = source.trim();
  // Wasis: backend strings are Mandarin; translate for Indonesian UI too
  // (id dict first, then English dict/patterns as fallback).
  const dict = translations[language];
  if (Object.hasOwn(dict, trimmed)) {
    return dict[trimmed];
  }
  if (Object.hasOwn(translations.en, trimmed)) {
    return translations.en[trimmed];
  }
  if (Object.hasOwn(BACKEND_EXACT_EN, trimmed)) {
    return BACKEND_EXACT_EN[trimmed];
  }
  for (const [re, formatter] of BACKEND_PATTERN_RULES) {
    const match = trimmed.match(re);
    if (match) {
      return formatter(...match);
    }
  }
  return source;
}

export function tError(err: unknown): string {
  return tBackend(String(err));
}
