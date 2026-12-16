# Multi-Agent Account Manager (Diehao)

[简体中文](README.md) | **English**

[![Website](https://img.shields.io/badge/Website-diehao.ldjx7.qzz.io-1556e8?style=flat-square)](https://diehao.ldjx7.qzz.io)
[![X](https://img.shields.io/badge/X-@ldjx__7-000000?style=flat-square&logo=x&logoColor=white)](https://x.com/ldjx_7)
[![Release](https://img.shields.io/github/v/release/ldjx7/multi-agent-account-manager?style=flat-square&label=Release)](https://github.com/ldjx7/multi-agent-account-manager/releases)
[![Platforms](https://img.shields.io/badge/Platforms-macOS%20%7C%20Windows%20%7C%20Android%20%7C%20iOS-2ea44f?style=flat-square)](#download--installation)
[![License](https://img.shields.io/badge/License-Apache--2.0-blue?style=flat-square)](LICENSE)
[![LINUX DO](https://img.shields.io/badge/Community-LINUX%20DO-0064e0?style=flat-square)](https://linux.do/)

> **Website**: [https://diehao.ldjx7.qzz.io](https://diehao.ldjx7.qzz.io) | **X**: [@ldjx_7](https://x.com/ldjx_7) | **Telegram**: [Join Group](https://t.me/+MvesIGdQFGxiODk9) | **QQ Group**: **`1134249277`**

[Features](#supported-services--key-features) · [Usage Guide](#core-usage-guide) · [Computer Use & MCP](#10-built-in-brain--localremote-computer-use) · [Screenshots](#screenshots) · [Download](#download--installation) · [Development](#local-development)

## Join the Community

<p>
  <img src="public/community-qr.jpg" alt="QQ Group QR Code" width="180" />
  <img src="public/community-wechat-qr.jpg" alt="WeChat Group QR Code" width="180" />
</p>

> Bug reports, feature requests, and multi-account workflows | QQ Group: **`1134249277`** | WeChat QR above | [Telegram](https://t.me/+MvesIGdQFGxiODk9) | [X (`@ldjx_7`)](https://x.com/ldjx_7)

## Token Sponsor

If Diehao saves you time, feel free to sponsor a few AI tokens ☕ (free & open source, completely optional!).

<p>
  <img src="public/sponsor-wechat.jpg" alt="WeChat Pay QR Code" width="180" />
  <img src="public/sponsor-alipay.jpg" alt="Alipay QR Code" width="180" />
  <img src="public/sponsor-binance.png" alt="Binance Pay QR Code" width="180" />
</p>

---

A cross-platform (macOS / Windows / Android / iOS) multi-account isolation, multi-agent group orchestration, and local/remote computer-use workbench built with Tauri 2. Installed app name: **叠号** (English UI supported).

## Supported Services & Key Features

| Service | Status | Highlights |
| --- | --- | --- |
| **Muse · Meta** | Enabled | Isolated sessions, native Noise/Protobuf direct protocol (with rich-media delivery), email detection, quota breakdown & extra quota sync, Space preview |
| **Hark** | Enabled | Isolated sessions, native messaging & system-browser PKCE login (no cookie copy needed), email detection, daily/monthly quota sync |
| **Cue · Manus (`cue.im`)** | Enabled | Native RPC + Socket.IO streaming, Google OAuth auto-login, multi-role support (official Cloud Agents + isolated local custom roles), daily/extra credits sync |
| **Xiaodou · Doubao (Native)** | Enabled | Pure native streaming protocol for direct & group chats; sign in via SMS OTP, app QR scan, or Cookie without loading the web page |
| **ChatGPT · Dot** | Enabled | Official OpenAI OAuth PKCE (`localhost:1455` auto-callback), native `aeon` protocol for direct/group chat, real-time 5h/weekly limits & Credits sync |
| **Instinct / Grok Bot** | Web Isolated | Built-in container isolation and per-account proxy routing (`app.instinct.com`, `x.com/i/chat`, with Cookie import support) |
| **Built-in Brain / External API / CLI / Custom Sites** | Direct & Group | Built-in Brain with Vision, Computer Use & MCP tools; OpenAI-compatible APIs (auto model fetch), local CLI agents, and isolated custom web apps (ChatGPT, Claude, Gemini, etc.) |

- **Desktop Three-Column Layout, Custom Sorting & Compact Quota Indicators**:
  - Independently collapsible **Navigation** and **Account List** panels, drag-to-resize auto-collapse, and customizable **provider list order** and **group chat list order**.
  - Compact **quota progress bars and reset countdowns** on account rows, with a non-blocking hover card showing full quota, extra quota, and Credits details.
  - Built-in toolbar actions: **Smart Switch** (jump to the account with the most remaining quota on the same platform), **Sort by Quota**, **Refresh Quotas**, **Dashboard**, **+ Custom Site**, and configurable **default download directory**.
- **Built-in Brain & Local / Remote Computer Use**:
  - Configure a primary **Built-in Brain** model (presets for Magpie Local, OpenAI, OpenRouter, Gemini-compatible, DeepSeek, Ollama Local; Vision & automatic model list fetching supported). Mobile devices maintain an independent local Brain without overwriting the desktop Brain.
  - Desktop exposes **10 native Computer Use tools** (accessibility UI tree, screenshot capture, mouse, keyboard, clipboard, app launcher, file read/write, shell execution, browser control, and sending local files back to chat), usable by **Muse / Hark / Cue as well as the Built-in Brain**.
  - Built-in **3-tier safety approval** (auto GUI + confirm Shell/file write, always ask, or auto with app blocklist), foreground app blocklist, per-run max step limit, and emergency stop shortcut **`Cmd/Ctrl+Shift+Esc`**; supports **end-to-end encrypted remote computer control** from synced phones or desktops via Self-Hosted Realtime Sync.
- **Bidirectional MCP Bridge (Local MCP Server + External MCP Clients)**:
  - **Local MCP Server**: Expose Diehao's desktop control tools on `127.0.0.1` via authenticated HTTP JSON-RPC 2.0 (`/mcp`), with one-click config copy for **Claude Code / Codex** (governed by your Computer Use approval policy).
  - **External MCP Clients**: Connect external **Stdio** or **HTTP (JSON / SSE + optional Bearer Token)** MCP servers (presets for Playwright, Desktop Filesystem, HTTP MCP) with one-click tool discovery for the Built-in Brain.
- **OS-Level Multi-Account Container Isolation**: Separate UUID `WKWebsiteDataStore` on macOS & iOS (iOS 17+), isolated WebView2 `UserDataFolder` on Windows, and isolated WebView `MULTI_PROFILE` on Android.
- **Native Lightweight Chat & Direct Protocol Channels (All Platforms)**:
  - **Muse**: GraphQL + `Noise_XX_25519_AESGCM_SHA256` encrypted WebSocket + Protobuf channel with automatic WebView fallback when restricted.
  - **Hark**: Native `/api/conversations/main`, `/api/sync/poll`, and `/api/messages/send` messaging with attachment download and PKCE + Loopback OAuth.
  - **Cue (`cue.im`)**: `UserService` / `SessionService` RPC + Socket.IO streaming with top **Role Bar** (**Sync Agents** for cloud Agents + **+ Role** for isolated local personas with separate history).
  - **Xiaodou / ChatGPT Dot**: Full native protocol channels (Dot includes `/backend-api/wham/usage` real-time quota sync) with lightweight messaging and on-demand WebView switching.
  - **Lightweight Chat Cards (One-Click Switch for Hark / Muse)**: Toggle native lightweight chat from the ⚡ icon on an account row or in **Account Settings** (or batch-switch all Hark/Muse accounts in Settings) to save RAM and switch instantly across dozens of accounts; switch back to **WebView** anytime for interactive verification.
- **Chrome / Edge Browser Companion Extension (Desktop)**:
  - Built-in Chromium extension (`v0.2.7`) letting you query any Diehao account directly from Chrome's side panel, attach page text/tabs/screenshots, or run multi-step browser automation (enforces manual approval before password/payment/delete/submit actions, with a live takeover overlay).
  - **Settings → Integrations** includes **Prepare & Open Extension Folder** for drag-and-drop installation, auto hot-reload when Diehao updates, silent `/health` probing, and full English / Chinese localization.
- **External IM Channels — WeChat iLink & QQ Bot (Desktop)**:
  - Connect **WeChat (QR binding)** or a **QQ Bot (`AppID` / `AppSecret`)** to message any Diehao direct account or group chat remotely from WeChat or QQ.
  - Supports sender allowlists (with one-click allow from recent senders) and **Smart Summary** or **All Member Replies** push modes.
- **Global Notebook with AI Read/Write (All Platforms)**:
  - Built-in encrypted-syncable **Markdown Global Notebook** supporting create, edit, pin, tags, Markdown preview, `.md` export, one-click **Save to notebook** on any AI reply, and inserting notes into chats.
  - Optional **Allow AI to Read/Write Notebook** setting lets direct chats, group chats, and the Browser Companion search, create, or append notes; full-note overwrites or deletions require explicit confirmation and support one-click **Undo**.
- **Multi-Account Group Collaboration & Rich Media (All Platforms)**:
  - Mix WebView, native protocol, and external API/CLI members in group chats on desktop (native protocol + API members on iOS/Android), with **Cue role binding** and `@member(provider)` disambiguation.
  - Four orchestration modes: **Parallel**, **Review**, **A2A Relay**, and **Commander Dispatch** (a designated Commander breaks down tasks, dispatches members in parallel, and synthesizes results over `1–3` rounds), with `@member`, `@provider`, and `@all` routing plus quota-aware fallback.
  - **Rich Media & File Previews**: Drag/paste/upload images, videos, and files (`≤ 20MB`) in both direct and group chats; inline preview for AI-returned images, videos, audio, code/docs, and multi-page **PDF rendering**, with one-click Save to Downloads.
  - Includes **Shared Context & Skills**, per-member system prompts, **Distill Conclusions**, **New Topic**, and custom site selector overrides.
- **Zero-Knowledge Multi-Device Encrypted Sync (All 4 Platforms)**:
  - Select specific accounts to sync/export and toggle **Include account proxy and pool settings** (off by default); syncs accounts, login cookies, groups, **proxy pools**, and **Global Notebook** notes.
  - **LAN QR Direct Sync**: Auto-filters TUN/virtual adapters to detect the physical LAN IP with `AES-256-GCM` encryption (auto-expires after 3 minutes or 3 pulls; iOS/Android native camera QR scan).
  - **Optional Cloudflare Encrypted Relay (Off by Default)**: Enable cross-network relay via `https://sync.ldjx7.qzz.io` or self-host [`relay-worker/`](relay-worker); one-time 256-bit key stays strictly in the QR/URI `#fragment`.
  - **Self-Hosted Realtime Sync & WebDAV**: Deploy your own zero-knowledge sync backend via **Docker** (`ghcr.io/ldjx7/diehao-sync-server:latest`, [`sync-server/`](sync-server)) or **Cloudflare Workers** ([`sync-server-cf/`](sync-server-cf), [![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/ldjx7/multi-agent-account-manager/tree/main/sync-server-cf)) for millisecond WebSocket realtime sync of groups, direct chats, notes, and encrypted media; **WebDAV** auto-sync, 3-second post-change push, foreground recovery pull, and `maam-cloud-cfg://` quick-bind QR codes are also supported.
  - **`.maam` Encrypted Backup Files**: Non-destructive incremental merge export/import.
- **Keep-Alive Controls, Quota Polling & Cross-Platform Dynamic Proxy Pools (with Embedded Mobile sing-box)**:
  - Customize **Max keep-alive WebViews (`2–24`)**, **Idle background reclaim timeout**, **Background keep-alive / quota polling interval (`0–120` min)**, and **Keep only the active account alive per proxy**.
  - Per-account `HTTP / HTTPS / SOCKS5` proxies and **Router Proxy Pools on all 4 platforms** (embedded native **sing-box** on Desktop, iOS, and Android: Clash/Base64 subscriptions, `vmess/vless/ss/trojan/hysteria2/tuic/anytls`, region filter, real endpoint latency test, **IPv6 routing toggle**, **Bypass system TUN**, **Dynamic rotating mode** with `{account}` / `{session}` sticky IP + one-click **Rotate IP**, and `{rand}` per-connection rotation), plus **Global Pre-Proxy Chaining (`Frontline → Exit IP`)** without enabling a system proxy.
- **Bilingual UI, Font Scaling, Notifications & Shortcuts**:
  - Instant **English / 简体中文** switching, **UI & Font Zoom (`70%–150%`)** synced seamlessly with WebViews, system notifications + 4 built-in alert sounds or custom audio (`≤ 2MB`), `⌘1~9` / `Ctrl+1~9` switching, system tray minimize, and `SHA-256` verified in-app updates.

---

## Core Usage Guide

### 1. Application Settings (Desktop / Mobile)

Open **Settings** from the bottom-left on desktop (5 tabs: **General / AI & Sync / Notifications / Integrations / Network & Debug**) or **Me → Settings** on mobile:

| Setting | Default / Options | Description |
| --- | --- | --- |
| **Language** | `简体中文` / `English` | Switches the full interface immediately. |
| **Font & UI Zoom** | `70%–150%` (`80/90/100/110/125%`) | Live-previews both UI and embedded WebViews (`Cmd/Ctrl + +/-/0`, or `Ctrl + Scroll` inside WebView); cancels cleanly. |
| **Download directory** (Desktop) | System Downloads | Choose a custom local folder for chat attachments and WebView downloads, with one-click reset. |
| **Built-in Brain / Computer Use / MCP** | Sidebar Brain button | Configure the primary Brain model (with Vision), local/remote Computer Use policies & blocklist, Local MCP Server, and external MCP clients. |
| **Minimize to tray on close** (Desktop) | Enabled | Keeps tray icon and background protocol/IM channels running when closing the window. |
| **Auto-approve permission requests** | Enabled | Automatically approves safe read/write tool calls while blocking destructive actions (delete/logout/payment/password change). |
| **Enable direct protocol acceleration** | Enabled | Uses native channels for Hark / Muse / Cue / Xiaodou (Dot always uses native protocol), with automatic WebView fallback. |
| **Allow AI to read/write Global Notebook** | Enabled | Lets direct/group/browser agents read, create, and append notes; full overwrites and deletions require confirmation and can be undone. |
| **Keep only the active account alive per proxy** (Desktop) | Disabled | Releases previous same-provider background WebViews on account switch when sharing an IP (exempts dynamic rotating proxies). |
| **Max keep-alive WebViews / Idle reclaim** (Desktop) | `10` (`2–24`) / `30 min` | Caps concurrent background WebViews and reclaims idle tabs after timeout (`0` disables reclaim). |
| **Muse / Hark batch switch** (Desktop) | Quick action | Switch all Muse / Hark accounts to **Lightweight** mode or back to **WebView** in one click. |
| **Notifications & Sound** | Enabled + `Crystal` (`85%`) | Alerts on direct/group AI replies with 4 built-in sounds or custom `MP3/WAV/M4A/OGG` (`≤ 2MB`). |
| **Keep-alive / Quota interval** (Desktop) | `15 min` (`0–120`) | Controls background refresh/quota polling frequency (`0` = manual only). |
| **Chrome Companion & IM Channels** (Desktop) | Integrations tab | Configure bridge port/token, locate extension folder, and set up WeChat iLink / QQ Bot. |
| **Global shortcut** (Desktop) | `CommandOrControl+Shift+M` | Show/hide the main window from anywhere. |

<p align="center">
  <img src="docs/screenshots/desktop-v05-settings-general.png" alt="Desktop Settings: Language, Zoom, Keep-Alive & Direct Protocol" width="49%" />
  <img src="docs/screenshots/desktop-v05-settings-notify.png" alt="Desktop Settings: Notifications, Sounds, Polling & Shortcuts" width="49%" />
</p>

### 2. ChatGPT Dot & Xiaodou Native Setup

1. **ChatGPT · Dot**: Click `+ Add` next to `ChatGPT · Dot` and choose **Official OAuth Login** to authorize in your system browser (`localhost:1455` callback). 5-hour/weekly limits and Credits sync automatically.
2. **Xiaodou**: Click `+ Add` and connect via **SMS verification**, **Douyin/Doubao/Xiaodou app QR scan**, or **Cookie import**.

### 3. Cue Multi-Roles & Group Binding

1. Open any Cue chat to view the **Role Bar**: **Sync Agents** pulls official Cloud Agents; **+ Role** creates local custom personas with strictly isolated history and topics.
2. When configuring a group chat, bind a specific Cloud Agent or custom persona to any Cue member.

<p align="center">
  <img src="docs/screenshots/desktop-v05-cue-roles.png" alt="Cue Multi-Role Bar" width="84%" />
</p>

### 4. Multi-Account Group Chat & Rich Media

1. Click **Multi-AI Group Chat +** in the sidebar (or **Contacts → My Groups +** on mobile) and select WebView, native protocol, or **API/CLI** members.
2. Configure **Shared Context & Skills**, member prompts, **Commander**, **Distill Conclusions**, or **New Topic** in the top bar.
3. Choose **Parallel**, **Review**, **A2A Relay**, or **Commander Dispatch (1–3 rounds)** below the input box. Drag/paste images, videos, or files (`≤ 3` files, `≤ 20MB` each); AI-returned images, videos, audio, docs, and **PDFs** preview directly inline with Save to Downloads.

### 5. Proxy Pools, Subscriptions & Pre-Proxy Chaining

1. **Router Proxy Pool (Desktop / iOS / Android with embedded sing-box)**: Open **Proxy Pools** in the sidebar → **+ New Pool**. Add Clash/Base64 subscription URLs or node links (`vmess/vless/ss/trojan/hysteria2/tuic/anytls`) for region filtering, **IPv6 routing**, and real endpoint latency tests, or add manual `HTTP / HTTPS / SOCKS5` rules with port ranges and templates:

   ```text
   http://{account}:TOKEN@127.0.0.1:2260
   socks5://user-session-{session}:pass@us.example.com:1000
   socks5://user-session-{rand}:pass@us.example.com:1000
   http://127.0.0.1:17891-17895
   ```

   - Enable **Dynamic rotating mode** for residential rotating gateways, use `{session}` for sticky per-account IP (with one-click **Rotate IP** in Account Settings), or `{rand}` for per-connection IP rotation.
   - Check **Bypass system TUN** to avoid double-proxying loops with Clash/Shadowrocket.
2. **Global Pre-Proxy Chaining (`Frontline → Exit IP`)**: Select a frontline transit pool or manual proxy at the top of Proxy Pools, then enable **Via Global Pre-Proxy** on target accounts so residential exit IPs are reached through your transit node without enabling a system proxy.
3. **Mobile Proxy Support**: Both iOS and Android embed a native **sing-box** engine for subscription proxy pools and per-account `HTTP / HTTPS / SOCKS5` proxies (Android applies per-account WebView & download proxy routing via `ProxyController`).

<p align="center">
  <img src="docs/screenshots/desktop-v05-proxy-pool.png" alt="Router Proxy Pool & Global Pre-Proxy Chaining" width="84%" />
</p>

### 6. Cookie Import Login

For Muse/Meta or services where embedded OAuth is blocked, click **+ Add → Import Cookie (Optional)** and paste Netscape `cookies.txt` or JSON cookies (recommended: export both `muse.ai` and `meta.com` via *Get cookies.txt LOCALLY* for automatic email detection).

### 7. Multi-Device Encrypted Sync (Desktop ↔ iOS / Android)

1. Choose **LAN QR Sync** (default, physical LAN auto-detected, `AES-256-GCM`), **Cloudflare Zero-Knowledge Relay** (off by default; 256-bit key never leaves QR `#fragment`), **Cloud Auto-Sync** (**Self-Hosted Realtime Sync** via `ghcr.io/ldjx7/diehao-sync-server:latest` or Cloudflare Workers [![Deploy to Cloudflare](https://deploy.workers.cloudflare.com/button)](https://deploy.workers.cloudflare.com/?url=https://github.com/ldjx7/multi-agent-account-manager/tree/main/sync-server-cf), plus **WebDAV** and `maam-cloud-cfg://` quick-bind QR), or **`.maam` Encrypted Backup Files**.
2. Optionally toggle **Include proxy & proxy pool settings**; syncs accounts, cookies, groups, proxy pools, and notes incrementally.

### 8. Chrome / Edge Browser Companion Extension (Desktop)

1. Go to **Settings → Integrations**, click **Apply & Enable** to start the `127.0.0.1` bridge and generate a pair token.
2. Click **Prepare & Open Extension Folder** to reveal `browser-extension` (or extract `account-manager-browser-extension.zip` from Releases).
3. Open `chrome://extensions` in Chrome or Edge, enable **Developer mode**, and drag the `browser-extension` folder onto the page (or use **Load unpacked**).
4. Open the extension side panel, enter the **Port** and **Pair Token**, and start chatting with your Diehao accounts or running browser automation tasks. Future updates reload automatically when idle.

### 9. External IM Channels & Global Notebook

1. **External IM Channels (Desktop Settings → Integrations)**: Add **WeChat iLink** (scan QR to link) or **QQ Bot** (`AppID` + `AppSecret`), choose a target account or group chat, configure the sender allowlist, and reply remotely from WeChat/QQ.
2. **Global Notebook (Sidebar → Notes)**: Manage Markdown notes, pin/tag items, export `.md`, or click **Save to notebook** on any chat message. AI note edits/deletes require confirmation and support **Undo**.

### 10. Built-in Brain & Local/Remote Computer Use

1. **Built-in Brain (Sidebar → Brain / Mobile Me → Local Brain)**:
   - Configure a primary OpenAI-compatible model (presets: **Magpie Local / OpenAI / OpenRouter / Gemini-compatible / DeepSeek / Ollama Local**), auto-fetch model lists, and enable **Vision** for screen understanding.
   - Mobile keeps its own local Brain config without overriding desktop; tap an online **`💻` Desktop Agent** in the mobile chat list to remotely control your computer.
2. **Local Computer Use (Brain → Computer Control)**:
   - Once **Allow AI assistants to control this computer** is enabled, **Muse / Hark / Cue as well as the Built-in Brain** can invoke 10 desktop tools (`desktop_ui_tree`, `desktop_screenshot`, `desktop_mouse`, `desktop_keyboard`, `desktop_clipboard`, `desktop_open`, `desktop_file`, `desktop_shell`, `desktop_browser`, `desktop_send_file`).
   - Choose among 3 approval modes (**Auto GUI + confirm Shell/file writes**, **Confirm every step**, or **Auto all with app blocklist**), configure a foreground app blocklist & max steps (`0` = unlimited), check macOS Screen Recording / Accessibility permissions, and abort anytime with **`Cmd/Ctrl+Shift+Esc`**.
3. **Encrypted Remote Computer Control**:
   - Sign into **Self-Hosted Realtime Sync** on desktop and enable **Allow synced devices to remotely control this computer** (off by default) to issue tasks, approve high-risk steps, and receive files from your phone or another synced desktop over end-to-end encryption.

### 11. Bidirectional MCP Bridge (Local MCP Server & External MCP Tools)

Manage both directions under Desktop **Brain → MCP Tools**:

1. **Local MCP Server (For Claude Code / Codex)**:
   - Enable the `127.0.0.1` HTTP JSON-RPC 2.0 MCP endpoint (`/mcp`, protocol `2024-11-05`) with custom port and Bearer Token authentication, and click **Copy Claude / Codex Config** to expose Diehao's desktop tools to external coding agents under your Computer Use approval rules.
2. **External MCP Clients (For Built-in Brain)**:
   - Connect **Stdio** or **HTTP (JSON / SSE + optional Bearer Token)** MCP servers (presets for **Playwright Browser**, **Desktop Filesystem**, and **HTTP MCP**), test & discover tools in one click, and let the Built-in Brain invoke them automatically.

---

## Screenshots

<p align="center">
  <img src="docs/screenshots/desktop-v05-overview.png" alt="Desktop Main Workspace" width="90%" />
</p>

<p align="center">
  <img src="docs/screenshots/desktop-group-chat.png" alt="Multi-Agent Group Chat" width="49%" />
  <img src="docs/screenshots/desktop-cookie-import.png" alt="Cookie Import" width="49%" />
</p>

<p align="center">
  <img src="docs/screenshots/android-muse-accounts.png" alt="Android Muse Accounts" width="210" />
  <img src="docs/screenshots/android-hark-accounts.png" alt="Android Hark Accounts" width="210" />
  <img src="docs/screenshots/android-muse-chat.png" alt="Android Isolated Chat" width="210" />
  <img src="docs/screenshots/android-update-modal.png" alt="Android In-App Updater" width="210" />
</p>

---

## Download & Installation

Download installers from [GitHub Releases](https://github.com/ldjx7/multi-agent-account-manager/releases):

| Platform | File | Requirements |
| --- | --- | --- |
| macOS | `account-manager-macos-universal.dmg` | Apple Silicon & Intel (macOS 14.0+) |
| Windows | `account-manager-windows-x64-setup.exe` | x64 (Windows 10 / 11) |
| Android | `account-manager-android-universal-release.apk` | Universal ABI (Android 7.0+) |
| iOS | `account-manager-ios-unsigned.ipa` | Unsigned arm64 IPA (iOS 17.0+, self-sign) |
| Chrome / Edge Companion Extension | `account-manager-browser-extension.zip` | Load unpacked in Developer mode |

> `account-manager-macos-universal.app.tar.gz` is for macOS in-app auto-updates only. For first-time install, use the `.dmg`.

- **macOS**: Drag `叠号.app` into `/Applications` before launching. Since the app is not Apple-notarized, if macOS reports it is damaged or from an unidentified developer, run `xattr -rd com.apple.quarantine /Applications/叠号.app` (or allow it in **System Settings → Privacy & Security**).
- **Windows**: Click **More info → Run anyway** if SmartScreen prompts. Requires Microsoft Edge WebView2 Runtime (built into Windows 11).
- **Android**: Allow **Install unknown apps** when prompted; relies on Android System WebView `MULTI_PROFILE`.
- **iOS**: Self-sign with Sideloadly / SideStore / AltStore (renew every 7 days for free Apple IDs) and trust the developer profile in **Settings → General → VPN & Device Management**.

---

## Local Development

Requirements: Node.js 22+, Rust 1.85+, Go 1.25+ (for mobile embedded sing-box), Android SDK + NDK 26+ for Android, macOS + Xcode for iOS.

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

## Credits & License

- [qybaihe/botark](https://github.com/qybaihe/botark): Reference for native protocol direct workbench patterns (Muse Noise+Protobuf, Hark, and rich media).
- [Resinat/Resin](https://github.com/Resinat/Resin): Reference for sticky-session `{account}` proxy pool routing and failover design.
- Open-sourced under [Apache-2.0](LICENSE) and active in the [LINUX DO](https://linux.do/) community.
- **Community vs. Official Releases**: This repository is the standalone Apache-2.0 Community Edition and builds independently without private dependencies. Official Releases under the same app name may bundle additional closed-source Pro extensions.
