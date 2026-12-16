# 叠号（Multi-Agent Account Manager）

**简体中文** | [English](README.en.md)

[![Website](https://img.shields.io/badge/Website-diehao.ldjx7.qzz.io-1556e8?style=flat-square)](https://diehao.ldjx7.qzz.io)
[![X](https://img.shields.io/badge/X-@ldjx__7-000000?style=flat-square&logo=x&logoColor=white)](https://x.com/ldjx_7)
[![Release](https://img.shields.io/github/v/release/ldjx7/multi-agent-account-manager?style=flat-square&label=Release)](https://github.com/ldjx7/multi-agent-account-manager/releases)
[![Platforms](https://img.shields.io/badge/Platforms-macOS%20%7C%20Windows%20%7C%20Android%20%7C%20iOS-2ea44f?style=flat-square)](#下载与安装)
[![License](https://img.shields.io/badge/License-Apache--2.0-blue?style=flat-square)](LICENSE)
[![LINUX DO](https://img.shields.io/badge/Community-LINUX%20DO-0064e0?style=flat-square)](https://linux.do/)

> **官网**：[https://diehao.ldjx7.qzz.io](https://diehao.ldjx7.qzz.io) ｜ **X**：[@ldjx_7](https://x.com/ldjx_7) ｜ **Telegram**：[加入交流群](https://t.me/+MvesIGdQFGxiODk9) ｜ **QQ 群**：**`1134249277`**

[支持服务](#支持服务与核心特性) · [使用说明](#核心功能使用说明) · [电脑操控与 MCP](#10-内置大脑与本地--远程电脑操控computer-use) · [界面预览](#界面预览) · [下载与安装](#下载与安装) · [本地开发](#本地开发)

## 加入交流群

<p>
  <img src="public/community-qr.jpg" alt="叠号 QQ 交流群二维码" width="180" />
  <img src="public/community-wechat-qr.jpg" alt="叠号微信交流群二维码" width="180" />
</p>

> 问题反馈 · 许愿新 AI 平台适配 · 交流多账号与智能体玩法｜QQ 群号 **`1134249277`** · 微信扫码入群 · [Telegram](https://t.me/+MvesIGdQFGxiODk9) · [X (`@ldjx_7`)](https://x.com/ldjx_7)

## Token 赞助

如果「叠号」帮你省下了时间，欢迎赞助一点 AI Token 续命 ☕（开源免费、纯属自愿，感谢每一份支持！）

<p>
  <img src="public/sponsor-wechat.jpg" alt="微信支付二维码" width="180" />
  <img src="public/sponsor-alipay.jpg" alt="支付宝二维码" width="180" />
  <img src="public/sponsor-binance.png" alt="币安支付二维码" width="180" />
</p>

---

基于 Tauri 2 构建的跨平台（macOS / Windows / Android / iOS）AI 助手多账号隔离、多智能体群聊编排与本地/远程桌面操控工作台，安装后应用名称为 **叠号**。

## 支持服务与核心特性

| 服务 | 状态 | 说明 |
| --- | --- | --- |
| **Muse · Meta** | 已启用 | 独立会话隔离、原生 Noise/Protobuf 协议通道（含富媒体回传）、邮箱识别、额度明细与额外额度同步、Space 预览 |
| **Hark** | 已启用 | 独立会话隔离、原生协议收发与系统浏览器 PKCE 免粘贴登录、邮箱识别、每日/每月双上限额度同步 |
| **Cue · Manus（`cue.im`）** | 已启用 | 原生 RPC + Socket.IO 流式协议、Google OAuth 免粘贴登录、多角色（官方 Agent 同步 + 自定义角色独立会话与群聊绑定）、每日/额外积分同步 |
| **小豆 · 豆包（原生通道）** | 已启用 | 纯原生协议流式单聊与群聊协作，支持手机号验证码、手机扫码、Cookie 三种方式免网页接入 |
| **ChatGPT · Dot** | 已启用 | OpenAI 官方 OAuth PKCE（`localhost:1455` 自动回调）、原生 `aeon` 协议直连单聊/群聊、5 小时/周限额与 Credits 额度实时同步 |
| **Instinct / Grok Bot** | 网页隔离 | 内置独立容器隔离与独立代理路由（支持 `app.instinct.com`、`x.com/i/chat` 及 Cookie 导入登录） |
| **内置大脑 / 外部 API / CLI / 自定义站点** | 单聊/群聊可用 | 内置大脑支持视觉识图、电脑操控与 MCP 工具调用；支持 OpenAI 兼容 API（自动拉取模型列表）、本地 CLI 协同及添加 ChatGPT / Claude / Gemini 等自定义隔离站点 |

- **桌面端微信风格三栏布局、自定义排序与紧凑额度展示**：
  - 顶部支持 **「导航」「列表」** 独立折叠切换，配合左侧栏可拖拽窄栏自动折叠；支持自定义拖拽/调整 **服务平台列表排序** 与 **群聊列表排序**。
  - 账号列表提供左侧 **紧凑额度进度条与简短重置倒计时**，鼠标悬浮自动弹出非遮挡 **完整额度 / 额外额度 / Credits 悬浮明细卡**。
  - 顶部工具栏内置 **「智能切号」**（一键切至同平台剩余额度最高账号）、**「额度排序」**、**「刷额度」**、**「总览」** 与 **「+ 自定义站点」**；支持自定义文件 **下载目录**。
- **内置大脑 & 本地 / 远程电脑操控（Computer Use）**：
  - 支持配置主大模型作为 **内置大脑**（内置 Magpie 本地、OpenAI、OpenRouter、Gemini 兼容、DeepSeek、Ollama 本地预设，支持 Vision 视觉识图与自动拉取模型列表），移动端可独立配置「本机内置大脑」不覆盖桌面端配置。
  - 桌面端提供 **10 项原生电脑操控工具**（UI 树识别、截屏识图、键鼠操控、剪贴板、应用启动、文件读写、Shell 命令、浏览器控制与本机文件回传），**Muse / Hark / Cue / 内置大脑均可直接调用**（无需强制配置大脑）。
  - 内置 **三级安全审批策略**（键鼠自动+高危审批 / 每步确认 / 仅黑名单拦截）、前台应用黑名单、单次最大轮次上限与急停快捷键 **`Cmd/Ctrl+Shift+Esc`**；配合自建实时同步可开启 **端到端加密跨设备远程控电脑**（手机远程指挥电脑执行任务并回传文件）。
- **双向 MCP 桥接（Local MCP Server + 外部 MCP 工具）**：
  - **本地 MCP Server（对外开放）**：桌面端可在 `127.0.0.1` 启动带 Bearer Token 鉴权的 HTTP JSON-RPC 2.0 MCP 服务（`/mcp`），一键复制配置供 **Claude Code / Codex** 等外部工具调用叠号桌面能力（遵循安全审批策略）。
  - **外部 MCP Client（对内接入）**：支持 **Stdio** 与 **HTTP（含 SSE / Bearer Token）** 两种传输协议接入外部 MCP Server（内置 Playwright 浏览器、桌面文件系统、HTTP MCP 预设），支持一键测试连接与工具发现，供内置大脑自动调用。
- **原生级多账号隔离**：macOS 与 iOS（iOS 17+）使用独立 UUID `WKWebsiteDataStore`，Windows 使用独立 WebView2 `UserDataFolder`，Android 使用独立 WebView `MULTI_PROFILE`。
- **原生轻量单聊 & 协议直连通道（全端）**：
  - **Muse**：基于 GraphQL 网关与 `Noise_XX_25519_AESGCM_SHA256` 加密 WebSocket + Protobuf 协议直连对话与多媒体回传，受限或异常时自动回退 WebView。
  - **Hark**：基于 `/api/conversations/main`、`/api/sync/poll`、`/api/messages/send` 实现原生收发与附件抓取；支持拉起系统默认浏览器完成 PKCE + Loopback OAuth 自动授权并写入 `.hark.com` Cookie。
  - **Cue（`cue.im`）**：基于 `UserService` / `SessionService` RPC 与 Socket.IO 流式通道实现原生单聊、群聊与积分同步，支持顶部 **角色栏**（一键 **「同步 Agent」** 拉取官方云端 Agent，或点击 **「+ 角色」** 创建独立历史的本地自定义角色，避免串聊）。
  - **小豆 / ChatGPT Dot**：全协议原生直连通道（Dot 支持 `localhost:1455` 官方 OAuth 回调与 `/backend-api/wham/usage` 实时限额同步），无需驻留对应网页即可收发与参与群聊。
  - **轻量单聊卡片（Hark / Muse 一键切换）**：支持在账号行 ⚡ 图标或「账号设置」中开启原生轻量单聊（直接对话、自动审批与交互授权卡片、Markdown 链接外链跳转、导出对话与全文搜索），也支持在设置中一键将 Muse / Hark 全部切至轻量模式，释放右侧/后台 WebView 内存；遇到复杂网页操作可一键切回网页端。
- **Chrome / Edge 浏览器伴侣扩展（桌面端）**：
  - 内置 Chromium 浏览器扩展（`v0.2.7`），在浏览器侧边栏直接调用叠号多账号问答与读取当前网页内容，也可下达自动化任务自动点击/输入/翻页/保存笔记（密码框、付款、删除等高危操作前强制人工确认，并支持网页人工接管浮层）。
  - 桌面端 **设置 → 扩展与通道** 提供 **「一键准备扩展目录」** 引导拖拽安装，且扩展版本随叠号客户端在空闲时自动热更新重载，支持中英文随侧栏/浏览器切换。
- **外部消息通道（微信 iLink / QQ 机器人，桌面端）**：
  - 支持通过 **微信扫码绑定（iLink）** 或 **QQ 机器人（AppID / AppSecret）** 接入外部聊天软件，直接在微信/QQ 中向叠号指定单聊账号或群聊发消息并接收回复。
  - 支持发送者白名单防误触、一键加入白名单，以及 **智能汇总 / 全部成员回复** 两种回推模式。
- **全局笔记本与 AI 读写（全端）**：
  - 内置跨端同步的 **Markdown 全局笔记本**，支持新建、置顶、标签分类、Markdown 预览、导出 `.md`、引用插入单聊/群聊上下文，以及一键收藏 AI 回复。
  - 可在设置中开启 **「允许 AI 读写全局笔记本」**，让单聊、群聊与浏览器伴侣自动读取目录、检索或追加笔记；改写或删除整篇笔记前强制弹窗确认并支持一键 **撤销**。
- **字体与界面缩放 & 中英文切换**：
  - 支持在设置中选择 **「界面语言」**（简体中文 / English 实时生效）。
  - 支持 **「字体与界面缩放」**（`70%–150%`，常用档位 `80% / 90% / 100% / 110% / 125%`），实时预览且取消自动回滚，主界面与右侧内置网页零空隙同步缩放；桌面端同时支持 `Cmd/Ctrl + +/-/0` 快捷缩放与右侧网页 `Ctrl + 滚轮` 微调。
- **消息提醒与通知音效**：
  - 支持协议直聊与群聊 AI 回复 **弹出系统通知**、**播放提示音**、**提示音音量（10%–100%）** 与 **仅窗口后台或非当前会话时提醒**。
  - 内置 **4 套无版权原创提示音**（**清脆琉璃 / 轻快气泡 / 温暖木琴 / 柔和钢琴**），并支持上传 `MP3 / WAV / M4A / OGG`（`2MB` 以内）自定义音频与一键试听。
- **移动端微信 / QQ 风格布局（iOS / Android）**：
  - 底部提供 **「消息」「联系人」「我的」** 三栏导航，支持右上角 `+` 快捷菜单；「联系人」采用 QQ 风格可折叠分组（我的群聊 / Muse / Hark / Cue / 小豆 / Dot / API·CLI 成员 / 自定义站点）与即时搜索；单聊与群聊采用全屏沉浸布局、左右对称头像与居中 5 分钟/跨日时间分段；全局同步、设置、主题、代理池管理与检查更新统一收拢于 **「我的」** 页面。
- **多账号群聊协作 & 富媒体收发（全端）**：
  - 桌面端支持混编网页与协议成员，移动端（iOS / Android）通过原生协议直连与 OpenAI API 参与群聊；支持 **Cue 角色绑定** 及 `@成员(渠道)` 消除跨渠道同名账号歧义。
  - 支持 **并行讨论**、**评审流**、**A2A 接力** 与 **指挥官派活**（指定指挥官自动拆解任务、并行派发成员执行并汇总，支持 `1–3` 轮）四种协作模式，支持 `@成员`、`@渠道` 与 `@全体` 点名路由；按渠道自动选号时基于剩余额度智能选择并支持失败自动冷却切换。
  - **富媒体与附件体验升级**：单聊与群聊均支持拖拽/粘贴上传图片、视频与文件，协议渠道收到的图片、视频、音频、文档与代码支持直接在聊天气泡内预览（含内置 **PDF 多页在线预览**）、复制全文与一键保存到下载目录。
  - 支持 **共享上下文 & 技能（Skills）**、**成员角色设定**、**沉淀本轮结论**、**新建话题**、**站点选择器适配器自定义覆盖** 等进阶编排能力；Windows WebView2 支持文件拖拽与下载接管。
- **多端端到端加密同步（四端互通）**：
  - **支持按账号勾选同步/导出** 与独立 **「包含账号代理与代理池配置」** 开关（默认关闭，跨设备推荐关闭），可一并增量合并 **代理池与全局笔记本**。
  - **局域网直传扫码**：自动过滤代理 TUN / 虚拟网卡并识别真实物理局域网 IP，使用 `AES-256-GCM` 端到端加密，3 分钟或最多 3 次拉取后自动关闭；iOS / Android 支持原生相机扫码一键拉取合并。
  - **可选 Cloudflare 零知识加密中转通道（默认关闭）**：跨网或开启代理不便局域网直连时可手动开启（默认接入 `https://sync.ldjx7.qzz.io`，也可自建 [`relay-worker/`](relay-worker)）；本地生成一次性 256-bit 密钥且仅含于二维码/同步串中，服务端仅暂存密文、3 分钟或拉取后立即销毁。
  - **自建实时同步服务 & WebDAV 无感同步**：支持部署自己的 **Docker 同步镜像**（`ghcr.io/ldjx7/diehao-sync-server:latest`，[`sync-server/`](sync-server)）或 **Cloudflare Workers 一键部署**（[`sync-server-cf/`](sync-server-cf)，[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/ldjx7/multi-agent-account-manager/tree/main/sync-server-cf)），实现 WebSocket 毫秒级实时收发群聊/单聊/笔记与端到端加密媒体互通；也保留 **WebDAV**（坚果云/Nextcloud/AList/NAS）加密自动同步、3 秒变更自动推送、切回前台自动恢复及 `maam-cloud-cfg://` 配置二维码一键绑定。
  - **`.maam` 加密备份文件**：支持导出与导入账号配置、代理、时区、群聊及隔离容器 Cookie 登录态；落盘采用只增不删的增量合并，保留本地已有数据。
- **同代理防限流、保活上限与检测频控（桌面端）**：
  - 支持「同代理仅保活当前账号」、自定义 **「后台保活窗口上限」（`2–24`）**、**「后台空闲自动回收」（分钟）** 与「后台静默保活 / 额度检测间隔」（`0–120` 分钟，设为 `0` 仅手动刷新）。
- **工具权限自动审批 & 登录态校验恢复（全端）**：
  - 自动识别协议直连及保活网页中的安全读写授权请求并拦截删除/注销/退出/支付等高危操作；自动检测掉线/异常受限页并提供一键 **清理重登**。
- **四端代理池进阶（含移动端内置 sing-box）、IPv6、动态轮换 IP & 全局前置二级中转**：
  - 支持每个账号独立 `HTTP / HTTPS / SOCKS5` 代理，以及 **四端通用路由器代理池**（桌面端与 iOS / Android 均内置 sing-box 引擎，支持机场订阅 Clash/Base64 与 `vmess / vless / ss / trojan / hysteria2 / tuic / anytls` 节点解析、地区过滤、按目标平台入口真实测速、**IPv6 路由开关**、**绕过系统 TUN 直连节点**、单账号固定节点、**动态轮换模式**、Resin `{account}` / `{session}` 粘性会话与 `{rand}` 每次请求换 IP、账号行一键 **「换 IP」** 以及故障自动切换）。
  - 支持 **全局前置线路代理（二级中转）**：可在代理池或单账号开启 `前置线路 → 落地 IP` 双层链式代理，本机无需开启 Clash / 小火箭系统代理即可经前置节点访问落地代理。
- **快捷切号、托盘与更新**：
  - 支持 `⌘1~9` / `Ctrl+1~9` 及 `⌘↑`/`⌘↓`/`⌘[`/`⌘]` 快捷切号，全局呼出/隐藏快捷键，关闭最小化到系统托盘，Cookie 有效期展示与一键复制，以及应用内 GitHub Releases `SHA-256` 校验覆盖更新。

---

## 核心功能使用说明

### 1. 应用设置全览（桌面端 / 移动端）

桌面端点击左下角 **「设置」**（分 **常规 / 智能与保活 / 消息提醒 / 扩展与通道 / 网络与诊断** 五个标签页，移动端前往 **「我的 → 应用设置」**）即可统一配置界面、协议、通知与保活策略：

| 设置项 | 默认值 / 选项 | 说明 |
| --- | --- | --- |
| **界面语言** | `简体中文` / `English` | 切换后实时生效，支持中英文完整界面。 |
| **字体与界面缩放** | `70%–150%`（常用 `80/90/100/110/125%`） | 实时预览主界面与内置网页字号（零空隙联动）；桌面端支持 `Cmd/Ctrl + +/-/0`，右侧网页支持 `Ctrl + 滚轮` 微调，点「取消」自动回滚。 |
| **文件下载目录**（桌面） | 系统默认下载目录 | 自定义单聊/群聊附件与网页文件的本地保存路径，支持一键恢复默认。 |
| **内置大脑 / 电脑控制 / MCP** | 左侧栏「内置大脑」入口 | 统一配置主大模型（含视觉识图）、本地/远程电脑操控审批策略与黑名单、本地 MCP Server 及外部 MCP 扩展工具。 |
| **关闭主窗口时最小化到系统托盘**（桌面） | 开启 | 关闭主窗口时不退出进程，保留托盘图标与后台协议消息收发；可在托盘菜单彻底退出。 |
| **自动审批权限请求** | 开启 | 自动允许协议单聊/群聊及保活网页中的安全读写授权，拦截删除、注销、退出登录、支付、改密等高危操作。 |
| **启用协议直连加速** | 开启 | 覆盖 Hark / Muse / Cue / 小豆（Dot 固定原生协议），异常或受限时自动回退右侧 WebView。 |
| **允许 AI 读写全局笔记本** | 开启 | 允许单聊、群聊与浏览器伴侣读取、新建或追加笔记；改写或删除整篇前仍需人工确认且支持撤销。 |
| **同代理仅保活当前账号**（桌面） | 关闭 | 开启后未配独立代理或共用同一代理的同平台账号仅保持当前活跃窗口，切号自动释放旧窗口防 IP 限流；已配动态轮换代理的账号不受此限制。 |
| **后台保活窗口上限 / 空闲回收**（桌面） | `10` 个（`2–24`）/ `30 分钟` | 控制同时保留在后台的网页实例数及空闲超时自动释放（切入群聊不再清空，最低保留一半热槽位；设为 `0` 不自动回收）。 |
| **Muse / Hark 一键轻量切换**（桌面） | 快捷操作 | 一键将全部 Muse / Hark 账号切为轻量模式（不占网页内存）或切回网页端。 |
| **消息提醒与提示音** | 通知 + `清脆琉璃`（音量 `85%`） | 覆盖协议直聊与群聊 AI 回复，支持「仅窗口后台或非当前会话时提醒」、4 套内置音效（清脆琉璃 / 轻快气泡 / 温暖木琴 / 柔和钢琴）、音量调节、自定义上传音频（`2MB` 以内）与「测试通知 / 试听」。 |
| **后台静默保活 / 额度检测间隔**（桌面） | `15 分钟`（`0–120`） | 快捷档位 `5 分钟 / 15 分钟 / 30 分钟 / 仅手动 (0)`；约束切回窗口与定时轮询频率。 |
| **Chrome 浏览器伴侣 & 外部消息通道**（桌面） | 扩展与通道页 | 配置本地桥接端口/配对密钥/自动步数上限并一键定位扩展目录；配置微信 iLink 扫码与 QQ 机器人转发目标。 |
| **全局呼出 / 隐藏快捷键**（桌面） | `CommandOrControl+Shift+M` | 任意应用中快速呼出/隐藏主窗口，预设支持 `Alt+Space`、`Cmd/Ctrl+Alt+A` 或禁用。 |
| **多账号独立代理池** | 快捷入口 | 直接跳转管理路由器代理池与全局前置中转线路。 |
| **协议接口抓包诊断**（桌面） | 关闭 | 调试权限弹窗与文件上传接口用，点击「导出抓包」会自动脱敏 Cookie 与密钥。 |

<p align="center">
  <img src="docs/screenshots/desktop-v05-settings-general.png" alt="桌面端设置：语言、字体与界面缩放、保活与协议直连" width="49%" />
  <img src="docs/screenshots/desktop-v05-settings-notify.png" alt="桌面端设置：消息提醒与内置/自定义提示音、保活间隔与快捷键" width="49%" />
</p>

### 2. ChatGPT Dot 与小豆原生协议接入

1. **ChatGPT · Dot**：点击 `ChatGPT · Dot` 右侧 `+ 新增`，选择 **官方 OAuth 登录** 拉起系统浏览器完成 OpenAI 授权后自动回调 `localhost:1455` 接入 `aeon` 原生通道；账号栏自动同步 **5 小时限额、周限额与 Credits 余额**（鼠标悬浮账号行展示完整明细），支持直接单聊或加入多 AI 群聊。
2. **小豆（豆包原生通道）**：点击 `+ 新增` 可通过 **手机号验证码（打开官方安全认证窗口）**、**抖音 / 豆包 / 小豆 App 扫码** 或 **粘贴 Cookie** 接入，纯协议直连无需加载豆包网页端。

### 3. Cue 多角色（Agent 同步 + 自定义角色）与群聊绑定

1. **官方 Agent vs 自定义角色**：进入任意 Cue 会话顶部可见 **角色栏**：
   - **「同步 Agent」**：从 Cue 云端拉取账号下配置的官方 Agent 列表（每个官方 Agent 使用各自云端独立对话）。
   - **「+ 角色」**：创建本地自定义角色（指定名称与系统设定/人设）。每个自定义角色拥有 **完全隔离的本地消息记录与 Topic**，切换角色时不会与主会话或其他角色串聊。
2. **群聊角色绑定**：在创建或编辑多 AI 群聊时，已登录的 Cue 成员可在成员角色设置中绑定指定官方 Agent 或自定义角色，让同一 Cue 账号以特定专业身份参与并行/评审/A2A 协作。

<p align="center">
  <img src="docs/screenshots/desktop-v05-cue-roles.png" alt="Cue 多角色栏：官方 Agent 与本地自定义角色独立会话（隐私已打码）" width="84%" />
</p>

### 4. 多账号群聊协作 & 富媒体收发

1. 桌面端点击左侧栏 **「多 AI 协同群聊 +」**（移动端在 **「联系人 → 我的群聊 +」** 或顶部 `+` 菜单发起），勾选网页或协议成员（含 Cue / 小豆 / Dot / Hark / Muse）或添加 **「API/CLI」** 外部模型。
2. 在顶部工具栏可设置 **共享上下文 & 技能**、编辑成员角色与绑定 Cue 角色、**指定群聊指挥官**、**沉淀本轮结论**、开启 **新话题** 或配置 **站点适配器**。
3. 在输入框下方选择 **并行 / 评审流 / A2A 接力 / 指挥官派活（1–3 轮）** 模式，可拖拽或粘贴图片、视频、PDF 等文件（单次最多 3 个、单文件 `≤ 20MB`），并用 `@成员`、`@渠道` 或 `全体成员` 发起协作。
4. AI 回传的图片、视频、音频与文档支持直接内联预览（含多页 **PDF 在线渲染**）、复制全文与保存到下载目录。

### 5. 代理池、订阅测速与全局二级中转代理（桌面端 / 移动端）

#### 方式一：内置「路由器代理池」（推荐，支持订阅解析、测速与多对多绑定）

1. 在左侧栏切换到 **「代理池」** 或从 **设置 → 管理代理池** 打开弹窗，点击 **「+ 新建池」**，支持两种节点来源：
   - **订阅节点（桌面端 / iOS / Android 内置 sing-box）**：直接粘贴机场订阅链接（Clash YAML / Base64）或 `vmess://` / `vless://` / `ss://` / `trojan://` / `hysteria2://` / `tuic://` / `anytls://` 节点链接并点击 **「拉取解析」**；支持关键词/地区过滤（如 `美国|日本|新加坡`）、勾选启用节点、开启 **IPv6 路由**，并在内置随机本机端口隔离转发，不修改系统代理。
   - **手动节点 & 动态轮换代理**：支持每行一条 `HTTP / HTTPS / SOCKS5` 节点、端口区间展开，以及开启 **「动态轮换模式」**（适配按请求/连接自动换 IP 的住宅代理，自动免除同代理保活冲突）；支持 `{account}` / `{session}`（按账号粘性会话，编辑账号时可一键 **「换 IP」**）与 `{rand}`（每次连接随机换 IP）模板占位符：

     ```text
     http://{account}:TOKEN@127.0.0.1:2260
     socks5://user-session-{session}:pass@us.example.com:1000
     socks5://user-session-{rand}:pass@us.example.com:1000
     http://127.0.0.1:17891-17895
     ```

2. 点击 **「测速」** 按当前所选服务入口真实探测延迟并支持按延迟排序或「仅留可用」；勾选 **「绕过系统 TUN 直连节点」** 可避免与本机小火箭/Clash 形成双层死循环代理；在右侧勾选批量绑定的账号并可选 **「联动默认时区」**。
3. 账号也可在 **「账号设置 → 池内指定节点」** 中固定使用池内某个节点，或在池内开启故障自动转移切换；搭配 [Resin](https://github.com/Resinat/Resin) 的 `http://{account}:TOKEN@host:port` 模板即可实现零端口维护的粘性 IP 分配。

#### 方式二：全局前置线路代理（二级链式代理：前置线路 → 落地 IP）

1. 当需要让家宽/静态住宅落地 IP 经由高速中转线路访问，且本机不想开启系统全局代理时，在 **「路由器代理池」** 顶部勾选 **「全局前置线路代理（二级中转，免开本机系统代理）」**。
2. 选择一个中转代理池（或特定池内节点）或直接手填前置节点地址（如 `http://127.0.0.1:7890` / `socks5://...`），按需勾选 **「绕过系统 TUN 直连节点」** 后点击 **「保存前置线路」**。
3. 打开对应账号的 **「账号设置」**，勾选 **「经全局前置线路中转（二级链式代理：前置线路 → 落地 IP）」**，叠号会在本地自动建立链式隧道完成「前置线路 → 落地 IP」双层访问。

<p align="center">
  <img src="docs/screenshots/desktop-v05-proxy-pool.png" alt="路由器代理池与全局前置线路二级中转设置（订阅与节点隐私已打码）" width="84%" />
</p>

#### 方式三：单账号绑定 Clash Verge 多端口（Windows / macOS）

1. **添加全局扩展脚本**：打开 **Clash Verge**，进入左侧 **「订阅」** 页面，找到 **「全局扩展脚本」**，右键选择 **「编辑文件」**，写入以下脚本：

   <p align="center">
     <img src="docs/screenshots/clash-verge-script.jpg" alt="Clash Verge 全局扩展脚本右键编辑" width="76%" />
   </p>

   ```js
   function main(config) {
     const count = 5;          // 代理数量可自行更改
     const startPort = 17891;  // 起始端口号可自行更改
     const allNames = (config.proxies || []).map(p => p.name);

     const accGroups = [];
     const accListeners = [];
     for (let i = 1; i <= count; i++) {
       const name = `账号${i}出口`;
       accGroups.push({ name, type: "select", proxies: [...allNames] });
       accListeners.push({
         name: `acc${i}`,
         type: "http",
         port: startPort + i - 1,
         listen: "127.0.0.1",
         proxy: name,
       });
     }

     config["proxy-groups"] = [...accGroups, ...(config["proxy-groups"] || [])];
     config.listeners = [...(config.listeners || []), ...accListeners];
     return config;
   }
   ```

2. **为每个出口分组选择节点**：保存并启用脚本后，在 Clash Verge 左侧 **「代理」** 页面会出现 `账号1出口`、`账号2出口` 等策略组，分别为每个分组选择不同的代理节点。

   <p align="center">
     <img src="docs/screenshots/clash-verge-groups.jpg" alt="Clash Verge 为每个账号策略组选择不同节点" width="76%" />
   </p>
3. **在叠号中绑定端口并测试**：打开叠号对应账号的 **「账号设置」**，在 **「独立代理（HTTP / HTTPS / SOCKS5）」** 中填入对应本地代理地址（如 `http://127.0.0.1:17891` ～ `http://127.0.0.1:17895`），点击 **「测速查IP」** 验证出口 IP 即可；也可在下方搭配 **「自定义时区」**。

> **移动端说明**：iOS 与 Android 均已内置原生 **sing-box 引擎**，可直接使用「订阅节点」代理池与单账号 `HTTP / HTTPS / SOCKS5` 独立代理（Android WebView 通过 `ProxyController` 按当前账号切换隔离代理，附件下载同步走账号代理）；若仅使用 Shadowrocket 等单入口系统代理，推荐直接使用叠号内置订阅代理池。

<p align="center">
  <img src="docs/screenshots/proxy-muse1.jpg" alt="Muse1 独立代理配置" width="240" />
  <img src="docs/screenshots/proxy-muse2.jpg" alt="Muse2 独立代理配置" width="240" />
  <img src="docs/screenshots/proxy-muse3.jpg" alt="Muse3 独立代理配置" width="240" />
</p>

### 6. 导入 Cookie 登录（解决 Google OAuth 无法内嵌登录）

1. **两种 Cookie 导入方式的区别（Muse · Meta）**：
   - **仅导入 `muse.ai` 的 Cookie**（如复制 `Cookie:` 请求头或仅导出 `muse.ai` 单域）：可以**正常登录使用 Muse 对话、Space 与同步额度**；但由于 `muse.ai` 页面本身不返回邮箱且缺少 `.meta.com` 凭据，**无法自动识别邮箱**（Muse 设置里点「Meta 账户」也会处于未登录状态）。此时账号会显示为「已登录账号」，可在新增时填写备注名，或点击卡片下方的 **「手动改名」** 自行命名。
   - **同时导入 `muse.ai` + `meta.com` 的 Cookie（推荐）**：不仅能正常使用 Muse，应用还会**自动从 Meta 账户中心（`accountscenter.meta.com`）识别并更新真实邮箱**，点开「Meta 账户」也会保持已登录状态。
2. **多域名 Cookie 导出方法**：推荐使用 Chrome 插件 **Get cookies.txt LOCALLY**，点击 **Export All Cookies**（或在 `muse.ai` 与 `accountscenter.meta.com` 页面分别点右上角 **Copy** 后上下拼接）得到 Netscape `cookies.txt` 或 JSON 数组后直接粘贴；应用会自动过滤，只导入当前服务允许域名（`.muse.ai`、`.meta.com` 等）的 Cookie，无需担心混入其他网站。
3. **导入操作入口**：点击服务栏右上角 **「+ 新增」**，在 **「导入 Cookie（可选）」** 中粘贴后点击 **「创建并打开」** 即可直接进入已登录状态；也可在已有账号的 **「账号设置（编辑图标）」** 中粘贴并点击 **「导入 Cookie」** 覆盖更新。

### 7. 多端加密同步（桌面端 ↔ iOS / Android）

1. **同步范围控制**：同步面板顶部可展开 **「选择账号」** 按需勾选同步成员，并可按需勾选 **「同步 / 导出时包含账号代理配置」**（跨设备默认关闭）。
2. **局域网直传扫码（默认）**：
   - 发送端在桌面端 **「同步」** 或移动端 **「我的 → 多端加密同步」** 点击 **「开启共享」**，自动过滤 TUN/虚拟网卡并生成二维码（3 分钟或最多 3 次拉取后关闭）。
   - iOS / Android 端在同局域网下点击 **「扫码直接同步」** 即可完成拉取、解密与增量合并；桌面端也可直接粘贴 `maam-sync://...` 同步串拉取。
3. **官网 / Cloudflare 加密中转通道（默认关闭，按需开启）**：
   - 跨网络或代理限制局域网直连时，可在发送端勾选 **「启用官网 / Cloudflare 加密中转通道」**（内置默认通道 `https://sync.ldjx7.qzz.io`，也支持自建 `relay-worker/`）。
   - 每次同步本地随机生成一次性 256-bit 密钥做 `AES-256-GCM` 端到端加密，密钥仅含于二维码/同步串 `#` 片段中且绝不上传服务端，3 分钟或拉取上限后自动彻底销毁。
4. **自建实时同步服务 & WebDAV（端到端加密无感同步）**：
   - 切换至 **「云端自动同步」** 标签页选择 **「自建同步服务」**（推荐，支持 WebSocket 毫秒级实时推拉与图片/视频/文件密文传输）或 **「WebDAV」**，输入至少 4 位端到端加密口令即可同步；支持生成 `maam-cloud-cfg://` 配置二维码跨设备一键绑定。
   - 自建部署（零知识，服务端仅存 AES-256-GCM 密文）：
     - **Cloudflare Workers 一键部署**：[![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/ldjx7/multi-agent-account-manager/tree/main/sync-server-cf)（部署后可在控制台环境变量调整 `ALLOW_REGISTER` / `INVITE_CODE` 并绑定自定义域名）。
     - **Docker 一键启动**：镜像 `ghcr.io/ldjx7/diehao-sync-server:latest`，在 [`sync-server/`](sync-server) 目录运行 `docker compose up -d`。
5. **`.maam` 加密备份文件**：
   - 切换至 **「加密备份文件」** 标签页，设置口令即可导出/导入 `.maam` 加密包，落盘按只增不删原则合并，保留接收端已有数据（支持包含代理、代理池与全局笔记本）。

### 8. Chrome / Edge 浏览器伴侣扩展（桌面端）

1. 打开桌面端 **设置 → 扩展与通道**，点击 **「应用并启用」** 生成本地配对密钥并启动 `127.0.0.1` 桥接服务。
2. 点击 **「一键准备扩展目录」**（自动定位并选中 `browser-extension` 文件夹，也可从 GitHub Release 下载 `account-manager-browser-extension.zip` 解压）。
3. 点击 **「复制 chrome://extensions」** 在 Chrome / Edge 打开扩展页并开启右上角 **开发者模式**，直接把选中的 `browser-extension` 文件夹拖入扩展页面（或点击「加载未打包的扩展程序」选择该文件夹）。
4. 点开扩展图标打开侧边栏，填入桌面端显示的 **本地端口** 与 **配对密钥** 并保存连接即可：
   - **侧栏问答**：选中任意可用叠号账号直接提问，可选附带当前网页内容/截图，并将结果存入全局笔记本。
   - **网页自动化**：输入操作目标后由选定账号自动分步操作当前标签页；涉及密码输入、付款、删除等高危操作会先弹出人工确认，扩展随叠号版本升级后在空闲时自动热更新重载。

### 9. 外部消息通道与全局笔记本

1. **外部消息通道（桌面端 设置 → 扩展与通道）**：
   - **微信 iLink**：点击 **「+ 添加微信 iLink」**，勾选绑定目标（某个单聊账号或群聊）与回复模式（智能汇总 / 全部成员回复），使用微信扫码完成绑定后即可通过微信直接向叠号发送指令。
   - **QQ 机器人**：点击 **「+ 添加 QQ 机器人」**，填入 QQ 开放平台 `AppID` 与 `AppSecret`（按需勾选沙箱模式）并配置发送者白名单后保存启用。
2. **全局笔记本（左侧栏「笔记本」）**：
   - 支持新建、置顶、标签筛选、Markdown 实时预览与导出 `.md`，聊天中的任意 AI 回复可一键 **「存到笔记本」**，也可从输入框引用笔记发给单聊或写入群聊共享上下文。
   - 默认允许 AI 读取、新建与追加笔记；整篇改写或删除会生成确认卡片，执行后仍可一键 **「撤销」**。

### 10. 内置大脑与本地 / 远程电脑操控（Computer Use）

1. **配置内置大脑（左侧栏「内置大脑」 / 移动端「我的 → 本机内置大脑」）**：
   - 支持 **Magpie 本地 / OpenAI / OpenRouter / Gemini 兼容 / DeepSeek / Ollama 本地** 快捷预设或任意 OpenAI 兼容接口，支持自动拉取模型列表与开启 **视觉识图（Vision）**。
   - 移动端配置仅作用于本机，不会覆盖桌面端已配置的大脑；在手机端消息列表可直接点击在线的 **`💻` 电脑 Agent** 发起远程控制。
2. **本地电脑操控（内置大脑 → 电脑控制）**：
   - 勾选 **「允许叠号中的 AI 助手控制当前电脑」** 后，不仅内置大脑可用，**Muse / Hark / Cue 等协议与网页 AI 助手也可直接调用桌面工具**（无需强制配置内置大脑）。
   - 内置 10 项桌面能力：`desktop_ui_tree`（UI 树）、`desktop_screenshot`（截屏）、`desktop_mouse`（鼠标）、`desktop_keyboard`（键盘）、`desktop_clipboard`（剪贴板）、`desktop_open`（启动应用）、`desktop_file`（文件读写）、`desktop_shell`（终端命令）、`desktop_browser`（浏览器控制）、`desktop_send_file`（回传本机文件到会话）。
   - **安全防护与审批**：支持 **「键鼠自动 · Shell/写文件审批（推荐）」**、**「每步操作前都确认」**、**「全部自动执行（仅黑名单拦截）」** 三种模式，可配置前台应用安全黑名单与单次最大轮次（`0` 为不限）；macOS 内置屏幕录制与辅助功能权限检测，执行过程中随时按 **`Cmd/Ctrl+Shift+Esc`** 一键急停。
3. **跨设备端到端加密远程控电脑**：
   - 在桌面端登录 **自建实时同步** 后，勾选 **「允许已同步设备远程控制本机」**（默认关闭），即可在手机（iOS / Android）或其他已同步电脑上远程下达操作指令、实时审批高危步骤并接收电脑回传文件，全程经端到端加密通道传输。

### 11. 双向 MCP 桥接（Local MCP Server & 外部 MCP 扩展）

在桌面端 **内置大脑 → MCP 工具** 标签页统一管理：

1. **本地 MCP Server（对外开放给 Claude Code / Codex）**：
   - 勾选 **「开启本地 HTTP MCP 服务」**（仅监听 `127.0.0.1`，协议为 MCP JSON-RPC 2.0 `2024-11-05`，支持自定义端口与 Bearer Token 鉴权及密钥重置），点击 **「复制 Claude / Codex 配置」** 即可接入外部编码代理调用叠号桌面控制工具。
   - 工具调用严格遵循桌面控制开关与安全审批策略（如「每次询问」模式仅允许只读工具，高危 Shell/写文件需开启完全自动模式）。
2. **外部 MCP Client（对内接入供内置大脑调用）**：
   - 支持 **Stdio**（本地命令行进程，如 `npx @playwright/mcp@latest`）与 **HTTP（支持 JSON / SSE 与可选 Bearer Token）** 两种接入方式，内置 **Playwright 浏览器 / 桌面文件 / HTTP MCP** 快捷预设。
   - 添加后可一键 **「测试连接」** 自动发现并展示工具列表，启用后内置大脑在对话与任务执行时自动调用对应外部 MCP 工具。

---

## 界面预览

### 桌面端实机预览（v0.5，敏感信息已脱敏）

<p align="center">
  <img src="docs/screenshots/desktop-v05-overview.png" alt="v0.5 桌面端主界面：微信风格三栏布局、全平台列表与紧凑额度行" width="90%" />
</p>

<p align="center">
  <img src="docs/screenshots/desktop-v05-settings-general.png" alt="桌面端设置：语言、字体与界面缩放、托盘、自动审批与协议直连" width="49%" />
  <img src="docs/screenshots/desktop-v05-settings-notify.png" alt="桌面端设置：消息提醒与提示音、保活间隔与快捷键" width="49%" />
</p>

<p align="center">
  <img src="docs/screenshots/desktop-v05-proxy-pool.png" alt="路由器代理池：订阅节点解析与全局前置线路二级中转" width="49%" />
  <img src="docs/screenshots/desktop-v05-cue-roles.png" alt="Cue 多角色栏：官方 Agent 同步与自定义角色独立会话" width="49%" />
</p>

### 群聊与导入登录（桌面端）

<p align="center">
  <img src="docs/screenshots/desktop-group-chat.png" alt="多账号群聊协作（A2A 接力与外部 Agent）" width="49%" />
  <img src="docs/screenshots/desktop-cookie-import.png" alt="新增账号直接导入 Cookie" width="49%" />
</p>

### macOS

<p align="center">
  <img src="docs/screenshots/macos-muse.png" alt="macOS Muse 多账号管理与额度同步" width="49%" />
  <img src="docs/screenshots/macos-hark.png" alt="macOS Hark 账号与双上限额度" width="49%" />
</p>

### Windows

<p align="center">
  <img src="docs/screenshots/windows-muse.png" alt="Windows Muse 多账号管理与额度同步" width="49%" />
  <img src="docs/screenshots/windows-hark.png" alt="Windows Hark 账号与双上限额度" width="49%" />
</p>

### Android

<p align="center">
  <img src="docs/screenshots/android-muse-accounts.png" alt="Android Muse 多账号与额度" width="210" />
  <img src="docs/screenshots/android-hark-accounts.png" alt="Android Hark 账号与双上限额度" width="210" />
  <img src="docs/screenshots/android-muse-chat.png" alt="Android 独立会话隔离界面" width="210" />
  <img src="docs/screenshots/android-update-modal.png" alt="Android 应用内检查更新" width="210" />
</p>

---

## 下载与安装

前往 [GitHub Releases](https://github.com/ldjx7/multi-agent-account-manager/releases) 下载对应平台安装包：

| 平台 | 下载文件 | 架构 / 系统要求 |
| --- | --- | --- |
| macOS | `account-manager-macos-universal.dmg` | Apple Silicon & Intel（macOS 14.0+） |
| Windows | `account-manager-windows-x64-setup.exe` | x64（Windows 10 / 11） |
| Android | `account-manager-android-universal-release.apk` | 通用 ABI（Android 7.0+） |
| iOS | `account-manager-ios-unsigned.ipa` | arm64 未签名安装包（iOS 17.0+，需自签） |
| Chrome 浏览器伴侣扩展 | `account-manager-browser-extension.zip` | Chrome / Edge 解压安装（开发者模式） |

> `account-manager-macos-universal.app.tar.gz` 仅用于 macOS 应用内自动更新，首次安装请下载 `.dmg`。

### macOS 安装注意事项

1. **拖入应用程序目录**：打开 `account-manager-macos-universal.dmg` 后，请务必将 `叠号.app` 拖入 `/Applications`（应用程序）文件夹再启动。切勿直接在 DMG 挂载镜像中运行，否则无法写入替换，应用内自动更新将改为打开解压目录提示手动替换。
2. **提示「“叠号”已损坏，无法打开」或「无法验证开发者」**：
   - 因未购买 Apple 付费开发者证书签名与公证（Notarization），macOS Gatekeeper 会对浏览器下载的应用附加隔离属性 `com.apple.quarantine`，从而触发「已损坏」拦截提示。
   - **解决方法一（推荐，终端移除隔离属性）**：

     ```bash
     xattr -rd com.apple.quarantine /Applications/叠号.app
     ```

     若提示权限不足，可使用：

     ```bash
     sudo xattr -rd com.apple.quarantine /Applications/叠号.app
     ```

   - **解决方法二（系统设置放行）**：先点击一次「取消」，随后打开「系统设置 → 隐私与安全性」，在页面底部找到被拦截提示并点击「仍要打开」。
   - 若直接打开 `.dmg` 也提示异常，可先在终端对 `.dmg` 执行一次 `xattr -d com.apple.quarantine ~/Downloads/account-manager-macos-universal.dmg`。
3. **数据保留**：账号配置保存在 `~/Library/Application Support/com.ldjx.accountmanager/`，Web 登录态保存在系统 `WKWebsiteDataStore` 中。后续覆盖安装或应用内更新均不会丢失已登录账号。

### Windows 安装注意事项

1. **SmartScreen 安全拦截（「Windows 已保护你的电脑」）**：
   - 因安装包未使用付费 EV/OV 代码签名证书签名，首次运行 `account-manager-windows-x64-setup.exe` 时 Microsoft Defender SmartScreen 可能弹出拦截窗口。
   - 点击窗口中的 **「更多信息」**，再点击 **「仍要运行」** 即可正常安装。
2. **安全软件误报与校验**：
   - 若杀毒软件误报拦截，可在 Release 页面查看 `latest.json` 中 `platforms.windows.sha256` 的官方哈希，与本地安装包核对一致后放行：

     ```powershell
     Get-FileHash .\account-manager-windows-x64-setup.exe -Algorithm SHA256
     ```

3. **WebView2 运行时依赖**：
   - 依赖系统内置的 Microsoft Edge WebView2 Runtime。Windows 11 默认已自带；部分精简版或老旧 Windows 10 若首次打开空白或无法启动，请前往 [Microsoft Edge WebView2 官方下载页](https://developer.microsoft.com/microsoft-edge/webview2/) 安装「常青独立安装程序（x64）」。
4. **安装权限与数据保留**：
   - 如安装到受系统保护目录需通过 UAC 授权。账号配置与各账号独立 WebView2 数据目录均保存在 `%APPDATA%\com.ldjx.accountmanager\`，覆盖安装或应用内更新均不会清除已有登录状态。

### Android 安装注意事项

1. **允许安装未知来源应用**：首次安装 `.apk` 以及使用应用内更新时，系统会要求授予「允许安装未知来源应用」权限，授权后返回即可调起系统安装器覆盖更新。
2. **WebView 内核要求**：多账号隔离依赖 Android System WebView 的 `MULTI_PROFILE` 能力；如提示不支持，请在应用商店或系统更新中升级 Android System WebView（或 Chrome）。
3. **签名一致说明**：所有 Release APK 均使用固定发布密钥签名，可直接覆盖升级并完整保留多账号登录态。

### iOS 安装注意事项

1. **自签安装**：`account-manager-ios-unsigned.ipa` 为未签名构建，可使用 **Sideloadly / SideStore / AltStore** 搭配个人 Apple ID 自签安装到 iPhone（需 iOS 17.0+）。
2. **首次打开信任证书**：安装后首次打开若提示「未受信任的开发者」，请前往 **「设置 → 通用 → VPN 与设备管理」** 信任对应开发者证书（iOS 16+ 如提示开启开发者模式，前往 **「设置 → 隐私与安全性 → 开发者模式」** 打开并重启即可）。
3. **7 天续签与数据保留**：免费个人 Apple ID 签名有效期为 7 天，到期前使用同一工具和账号原位重签/续期即可保留本地账号与登录态（也可通过 SideStore 无线续签）。
4. **权限说明**：使用扫码直传同步功能时，请按系统弹窗授予「相机」与「本地网络」权限。

---

## 应用内更新与发版

- **客户端检查更新**：桌面端点击左侧栏底部「更新」按钮，移动端在 **「我的 → 检查更新」** 检查最新版本，可一键下载校验安装（iOS 跳转至发布页下载最新 IPA）；启动后也会静默检查一次并展示红点提醒。
- **维护者发布新版本**：
  1. 同步更新 `package.json`、`package-lock.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock` 和 `src-tauri/tauri.conf.json` 中的应用版本号。
  2. 提交并推送 `v*` 标签（GitHub Actions 将自动编译四端安装包并打包 `account-manager-browser-extension.zip`、生成 `latest.json` 并创建 Release）：

     ```bash
     git tag v0.7.0
     git push origin v0.7.0
     ```

---

## 本地开发

环境要求：Node.js 22+、Rust 1.85+；移动端内置 sing-box 编译需 Go 1.25+；Android 构建需配置 Android SDK 与 NDK 26+；iOS 构建需在 macOS 上安装 Xcode。

```bash
npm ci
npm run tauri -- dev
npm run tauri -- build
bash scripts/build-ios-ipa.sh
cd relay-worker && npx wrangler deploy
cd sync-server && docker compose up -d
cd sync-server-cf && npx wrangler deploy
```

---

## 参考与致谢

- [qybaihe/botark](https://github.com/qybaihe/botark)：参考了其原生协议直连工作台思路，用于完善 Muse（Noise + Protobuf）、Hark 原生会话收发及富媒体协议回传能力。
- [Resinat/Resin](https://github.com/Resinat/Resin)：参考了其代理池网关的粘性路由（Sticky Session）与 `{account}` 会话分流设计，用于构建叠号内置路由器代理池与故障自动转移机制。
- 本项目已加入并致谢 [LINUX DO](https://linux.do/) 开源社区，基于 [Apache-2.0](LICENSE) 协议开源。
- **社区版与官方发行版说明**：本开源仓库包含全部核心功能并可完全独立构建（社区版）；官方 Releases 安装包沿用同一应用名称「叠号」，除全部开源功能外可能额外集成闭源 Pro 扩展模块。
