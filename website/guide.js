(() => {
  const CLASH_SCRIPT = `function main(config) {
  const count = 5;          // 代理数量可自行更改
  const startPort = 17891;  // 起始端口号可自行更改
  const allNames = (config.proxies || []).map(p => p.name);

  const accGroups = [];
  const accListeners = [];
  for (let i = 1; i <= count; i++) {
    const name = \`账号\${i}出口\`;
    accGroups.push({ name, type: "select", proxies: [...allNames] });
    accListeners.push({
      name: \`acc\${i}\`,
      type: "http",
      port: startPort + i - 1,
      listen: "127.0.0.1",
      proxy: name,
    });
  }

  config["proxy-groups"] = [...accGroups, ...(config["proxy-groups"] || [])];
  config.listeners = [...(config.listeners || []), ...accListeners];
  return config;
}`;

  const RESIN_TEMPLATES = `http://{account}:TOKEN@127.0.0.1:2260
socks5://user-session-{session}:pass@us.example.com:1000
socks5://user-session-{rand}:pass@us.example.com:1000
http://127.0.0.1:17891-17895`;

  const DOCKER_SYNC_CMD = `docker run -d --name diehao-sync \\
  -p 8787:8787 -v diehao_sync:/data \\
  ghcr.io/ldjx7/diehao-sync-server:latest`;

  const MCP_EXAMPLE = `Local MCP Server Endpoint:
http://127.0.0.1:<PORT>/mcp
Authorization: Bearer <TOKEN>

External Stdio MCP Preset (Playwright):
npx -y @playwright/mcp@latest`;

  const MAC_XATTR_CMD = `xattr -rd com.apple.quarantine /Applications/叠号.app`;

  const CHAPTERS = [
    {
      id: "accounts",
      num: "01",
      zh: {
        shortTitle: "账号隔离与登录",
        title: "第一章 · 多账号隔离、协议接入与常规设置",
        subtitle: "从首次安装、原生容器多开、ChatGPT Dot / 小豆直连、导入 Cookie 到个性化常规设置全流程",
        overview:
          "叠号为每一个账号分配操作系统级别的独立存储容器（macOS / iOS 使用独立 UUID 的 WKWebsiteDataStore，Windows 使用独立 WebView2 数据目录，Android 使用 MULTI_PROFILE）。同一平台可同时登录任意多个账号，Cookie、LocalStorage 与登录态彻底隔离，互不串号。",
        tags: ["Muse · Meta", "Hark", "Cue · Manus", "小豆 · 豆包", "ChatGPT · Dot", "Instinct", "Grok Bot", "自定义站点"],
        sections: [
          {
            id: "accounts-overview",
            num: "1.1",
            title: "首次安装、多账号创建与实时额度总览",
            subtitle: "掌握三栏工作台布局、平台自定义排序、协议直连与内嵌 WebView 自由切换",
            summary: "打开叠号即可看到微信风格的三栏主界面：最左侧为服务平台与功能导航，中间为隔离账号与群聊列表，右侧为独立对话区或内嵌网页视图。",
            bullets: [
              ["首次安装提示（macOS）：", "打开 DMG 后请务必先将「叠号.app」拖入 /Applications 目录；若弹出「已损坏」或「无法验证开发者」，执行下方终端命令移除隔离属性即可正常打开。"],
              ["创建隔离账号：", "在左侧栏选中对应服务（如 Muse · Meta、Hark、Cue · Manus、Instinct、Grok Bot 等），点击右上角「+ 新增」，即可分配独立容器打开登录窗口。"],
              ["轻量直连 ↔ WebView 切换：", "协议型服务登录后默认进入轻量直连聊天界面，回复流畅且节省资源；需要操作网页端完整设置或重新验证时，可随时一键切换为内嵌 WebView 窗口。"],
              ["实时额度与自定义排序：", "账号行紧凑展示剩余额度与状态，当主号限流或耗尽时自动切换到剩余最高账号；点击排序按钮可自由调整左侧平台顺序。"],
            ],
            code: {
              label: "macOS 移除 Gatekeeper 隔离属性命令",
              text: MAC_XATTR_CMD,
            },
            images: [
              { src: "./assets/desktop-v05-overview.png", caption: "图 1-1：桌面端三栏主界面 — 全平台隔离账号列表、实时额度行与独立工作区" },
            ],
            callout: "提示：左侧底部支持「+ 添加自定义站点」，可将任意未内置的 AI 网站纳入系统原生隔离容器，并配置额度提取与加入多 AI 群聊。",
          },
          {
            id: "accounts-native",
            num: "1.2",
            title: "ChatGPT · Dot 与小豆（豆包）原生协议接入",
            subtitle: "无需繁琐配置，通过 OAuth、手机号验证或扫码直连原生通道并同步完整额度",
            summary: "除常规网页容器外，叠号对 ChatGPT · Dot 与小豆提供了高稳定性的原生协议接入能力。",
            bullets: [
              ["ChatGPT · Dot 官方 OAuth 登录：", "点击 ChatGPT · Dot 右侧「+ 新增」，选择「官方 OAuth 登录」，应用将拉起系统默认浏览器完成 OpenAI 授权并自动回调 localhost:1455 接入 aeon 原生通道。"],
              ["查看 Dot 完整额度明细：", "接入后账号栏自动同步 5 小时限额、周限额与 Credits 余额，将鼠标悬浮在账号行上即可查看完整明细，支持单聊与加入多 AI 群聊。"],
              ["小豆（豆包原生通道）：", "点击「+ 新增」提供三种接入方式：手机号验证码（打开官方安全认证窗口）、抖音 / 豆包 / 小豆 App 扫码，或粘贴 Cookie，全程纯协议直连无需加载豆包网页端。"],
            ],
          },
          {
            id: "accounts-cookie",
            num: "1.3",
            title: "导入 Cookie 登录（解决 Google OAuth 内嵌限制）",
            subtitle: "单域与双域 Cookie 区别详解，以及 Chrome 一键导出粘贴操作步骤",
            summary: "如果某个平台（如 Muse · Meta）使用 Google 第三方登录时受内嵌 WebView 限制，可直接把日常浏览器里已登录的 Cookie 导出后粘贴到叠号中。",
            bullets: [
              ["单域 vs 双域 Cookie 的关键区别（以 Muse · Meta 为例）：", "仅导入 muse.ai 单域 Cookie 可正常对话、使用 Space 与同步额度，但因缺少 .meta.com 凭据无法自动识别邮箱（可点击「手动改名」自定义备注）；同时导入 muse.ai + meta.com 双域 Cookie（推荐）会自动从 Meta 账户中心同步真实邮箱并保持账户中心已登录。"],
              ["推荐使用插件导出：", "在 Chrome 安装扩展 Get cookies.txt LOCALLY，点击 Export All Cookies（或在 muse.ai 与 accountscenter.meta.com 分别复制后上下拼接），获得 Netscape cookies.txt 或 JSON 数组。"],
              ["导入入口与自动域名过滤：", "点击「+ 新增」在「导入 Cookie（可选）」粘贴并点击「创建并打开」，或在已有账号的「账号设置（编辑图标）」中覆盖导入。叠号会自动过滤，仅写入当前服务允许的域名，绝不混入无关站点 Cookie。"],
            ],
            images: [
              { src: "./assets/guide/desktop-cookie-import.png", caption: "图 1-2：新增账号弹窗 — 直接粘贴 Netscape cookies.txt 或 JSON Cookie 一键进入已登录状态" },
            ],
          },
          {
            id: "accounts-settings",
            num: "1.4",
            title: "常规设置、自动审批、消息提醒与下载目录",
            subtitle: "按个人习惯配置字体缩放、系统托盘、保活刷新间隔、提示音与自定义保存目录",
            summary: "点击界面左下角齿轮打开「设置」，两大核心标签页分别管理工作台行为与提醒保活策略。",
            bullets: [
              ["常规工作台设置：", "切换中/英文界面、调节字号与全局缩放比例、开启关闭按钮最小化到系统托盘、开启 Muse 自动审批与协议直连开关，并可指定「自定义文件下载目录」（AI 生成的文档与媒体统一保存到该目录）。"],
              ["消息提醒与后台保活：", "自定义任务完成提示音与系统弹窗通知、调整后台保活与额度自动刷新间隔，以及绑定全局呼出主窗口快捷键。"],
            ],
            images: [
              { src: "./assets/guide/desktop-v05-settings-general.png", caption: "图 1-3：常规设置 — 语言、界面缩放、系统托盘、自动审批、协议直连与下载目录" },
              { src: "./assets/guide/desktop-v05-settings-notify.png", caption: "图 1-4：通知与保活 — 提示音、系统通知、保活间隔与快捷键配置" },
            ],
          },
        ],
      },
      en: {
        shortTitle: "Accounts & Login",
        title: "Chapter 1 · Account Isolation, Login & Preferences",
        subtitle: "First-run setup, OS-native containers, ChatGPT Dot / Xiaodou protocols, Cookie import & settings",
        overview:
          "Diehao assigns every account its own OS-native storage container (UUID WKWebsiteDataStore on macOS/iOS, isolated WebView2 folders on Windows, MULTI_PROFILE on Android) so cookies and sessions never collide.",
        tags: ["Muse · Meta", "Hark", "Cue · Manus", "Xiaodou", "ChatGPT · Dot", "Instinct", "Grok Bot", "Custom Sites"],
        sections: [
          {
            id: "accounts-overview",
            num: "1.1",
            title: "Installation, Isolated Accounts & Live Quota Dashboard",
            subtitle: "Three-pane workspace, custom provider ordering, and protocol ↔ WebView switching",
            summary: "Launch Diehao to access the three-pane workspace: provider sidebar, isolated account/group list with live quotas, and the active conversation or web view.",
            bullets: [
              ["macOS First-Run Note:", "Drag Diehao.app into /Applications before opening. If Gatekeeper flags the unnotarized build, run the xattr command below."],
              ["Add Isolated Accounts:", "Select any provider (Muse, Hark, Cue, Instinct, Grok Bot, etc.) and click + Add to launch a clean login container."],
              ["Lightweight Chat ↔ WebView:", "Protocol accounts default to fast lightweight messaging; switch to the embedded WebView anytime you need full web UI."],
              ["Quota Failover & Sorting:", "View live remaining quotas per row with automatic failover on exhaustion, and reorder providers freely."],
            ],
            code: { label: "Clear macOS Gatekeeper quarantine", text: MAC_XATTR_CMD },
            images: [
              { src: "./assets/desktop-v05-overview.png", caption: "Fig 1-1: Desktop three-pane workspace with live quotas" },
            ],
            callout: "Tip: Add any custom AI website via + Custom Site at the bottom of the sidebar.",
          },
          {
            id: "accounts-native",
            num: "1.2",
            title: "ChatGPT · Dot & Xiaodou Native Protocol Onboarding",
            subtitle: "OAuth loopback sign-in, SMS / QR login, and live multi-window quota sync",
            summary: "Connect ChatGPT · Dot and Xiaodou natively without loading heavy web UIs.",
            bullets: [
              ["ChatGPT · Dot OAuth:", "Click + Add → Official OAuth Login to sign in via your system browser with automatic localhost:1455 callback."],
              ["Dot Quota Breakdown:", "Hover any Dot account row to inspect 5-hour limits, weekly caps, and Credits balance."],
              ["Xiaodou (Doubao Native):", "Sign in via phone SMS verification, Douyin/Doubao/Xiaodou QR scan, or Cookie paste."],
            ],
          },
          {
            id: "accounts-cookie",
            num: "1.3",
            title: "Cookie Import Login (Bypass Google OAuth Blocks)",
            subtitle: "Single-domain vs dual-domain cookies and Chrome export workflow",
            summary: "When Google OAuth blocks embedded browsers, export cookies from Chrome and paste them directly.",
            bullets: [
              ["Single vs Dual Domain (Muse · Meta):", "muse.ai alone works for chat & quotas; adding meta.com automatically syncs your real Meta email and keeps Account Center signed in."],
              ["Recommended Exporter:", "Install Get cookies.txt LOCALLY in Chrome and export Netscape cookies.txt or JSON."],
              ["Automatic Filtering:", "Paste inside + Add → Import Cookies or edit an existing account. Only allowed domains for that provider are imported."],
            ],
            images: [
              { src: "./assets/guide/desktop-cookie-import.png", caption: "Fig 1-2: Direct Netscape/JSON cookie import during account creation" },
            ],
          },
          {
            id: "accounts-settings",
            num: "1.4",
            title: "General Settings, Notifications & Download Directory",
            subtitle: "UI zoom, tray mode, auto-approval, keep-alive intervals & custom download path",
            summary: "Open Settings in the bottom-left corner to customize workspace behavior and alerts.",
            bullets: [
              ["General & Downloads:", "Configure language, scaling, tray minimization, Muse auto-approve, protocol acceleration, and custom download folder."],
              ["Alerts & Keep-Alive:", "Set completion sounds, desktop notifications, refresh intervals, and global window shortcuts."],
            ],
            images: [
              { src: "./assets/guide/desktop-v05-settings-general.png", caption: "Fig 1-3: General settings" },
              { src: "./assets/guide/desktop-v05-settings-notify.png", caption: "Fig 1-4: Notification & keep-alive settings" },
            ],
          },
        ],
      },
    },

    {
      id: "group",
      num: "02",
      zh: {
        shortTitle: "群聊编排与角色",
        title: "第二章 · 多 AI 协同群聊编排与 Cue 多角色",
        subtitle: "把多个平台 AI 账号、内置大脑与外部 API / CLI 拉进同一个群，分工协作并绑定专属角色",
        overview:
          "多 AI 群聊打破了平台边界：你可以让 Muse、Hark、Cue、ChatGPT · Dot、小豆以及外部 Claude/OpenAI API 或本地 CLI 留在同一个聊天室内，按任务选择并行、评审、接力或指挥官派活。",
        tags: ["并行讨论", "评审流", "A2A 接力", "指挥官派活 1–3 轮", "@渠道自动选号", "多页 PDF 预览", "Cue 多角色"],
        sections: [
          {
            id: "group-modes",
            num: "2.1",
            title: "创建多 AI 群聊与 4 种协作编排模式详解",
            subtitle: "并行、评审流、A2A 接力与指挥官派活的适用场景及 @精准点名规则",
            summary: "桌面端点击左侧栏「多 AI 协同群聊 +」（移动端在「联系人 → 我的群聊 +」或顶部 + 菜单）即可自由拉群，支持自定义群聊列表排序。",
            bullets: [
              ["模式 1 · 并行讨论：", "将同一问题同时发给群内多个模型并行输出，适合方案发散、交叉核验与多视角头脑风暴。"],
              ["模式 2 · 评审流：", "按成员顺序串行执行，后一位自动看到前一位的回答并补充、纠错或重构，适合代码审查与文章精修。"],
              ["模式 3 · A2A 接力：", "智能体之间自动交接上下文，逐步推进多阶段复杂任务。"],
              ["模式 4 · 指挥官派活（1–3 轮）：", "在顶部指定一名「指挥官」，由其拆解子任务分派给不同专家执行，最后汇总终稿，支持设置 1–3 轮闭环迭代。"],
              ["@成员 / @渠道 / @全体：", "输入 @渠道 时，系统会自动挑选该平台当前剩余额度最高且健康的账号发言；若遇限流失败，自动进入冷却并无缝切换下一个备用号。"],
            ],
            images: [
              { src: "./assets/desktop-group-chat.png", caption: "图 2-1：多 AI 协同群聊 — 混编多平台账号与外部 Agent，支持 A2A 接力、@点名与富媒体回传" },
            ],
          },
          {
            id: "group-context",
            num: "2.2",
            title: "共享上下文、技能（Skills）、沉淀结论与富媒体收发",
            subtitle: "保持长程任务不跑偏，支持拖拽上传附件与多页 PDF 在线渲染",
            summary: "群聊顶部工具栏提供了一整套上下文与知识管理工具，避免长对话 token 混乱。",
            bullets: [
              ["共享上下文 & 技能（Skills）：", "在顶部统一维护项目背景、输出规范或复用 Skills，所有成员发言时自动生效；开启「新话题」可快速开启干净上下文。"],
              ["沉淀本轮结论：", "多轮激辩结束后点击「沉淀本轮结论」，自动提炼核心共识并可一键存入全局 Markdown 笔记本。"],
              ["富媒体与 PDF 在线渲染：", "支持拖拽或粘贴图片、视频、音频与 PDF（单次最多 3 个、单文件 ≤ 20MB）；AI 回传的多页 PDF 可直接在聊天窗口翻页预览、复制全文或一键保存到下载目录。"],
            ],
            callout: "提示：单聊与群聊均支持引用任意历史消息进行精准追问，并可配置自定义站点适配器。",
          },
          {
            id: "group-cue-roles",
            num: "2.3",
            title: "Cue 多角色隔离与群聊角色绑定",
            subtitle: "同一 Cue 账号拆分出多个互不串聊的官方 Agent 与本地自定义角色",
            summary: "进入任意 Cue 会话顶部可见「角色栏」，把单个 Cue 账号变成一支多专长团队。",
            bullets: [
              ["「同步 Agent」拉取官方角色：", "一键从 Cue 云端同步该账号下已配置的官方 Agent 列表，每个官方 Agent 对应各自独立的云端会话。"],
              ["「+ 角色」创建本地自定义人设：", "指定角色名称与系统设定（System Prompt），每个自定义角色拥有完全隔离的本地聊天记录与 Topic，切换角色绝不与主会话串聊。"],
              ["绑定到多 AI 群聊：", "在创建或编辑多 AI 群聊的成员角色设置中，可为该 Cue 成员绑定指定的官方 Agent 或本地自定义角色，让其以特定专业身份参与协作。"],
            ],
            images: [
              { src: "./assets/desktop-v05-cue-roles.png", caption: "图 2-2：Cue 顶部角色栏 — 官方云端 Agent 同步与本地隔离自定义角色" },
            ],
          },
        ],
      },
      en: {
        shortTitle: "Groups & Roles",
        title: "Chapter 2 · Multi-AI Group Chat & Cue Multi-Roles",
        subtitle: "Combine web accounts, direct protocols, Built-in Brain & external API/CLI agents in one room",
        overview:
          "Orchestrate multiple AI platforms together with 4 collaboration modes, shared context & Skills, inline multi-page PDF previews, and per-member Cue role binding.",
        tags: ["Parallel", "Review Pipeline", "A2A Relay", "Commander 1–3 Rounds", "@channel Failover", "Inline PDF", "Cue Roles"],
        sections: [
          {
            id: "group-modes",
            num: "2.1",
            title: "Create Group Chats & 4 Orchestration Modes",
            subtitle: "Parallel, Review Pipeline, A2A Relay, Commander Delegation & smart @mentions",
            summary: "Create a group via + beside Group Chats in the sidebar (or Contacts → My Groups on mobile) and reorder groups anytime.",
            bullets: [
              ["Parallel:", "Query multiple models simultaneously to compare perspectives."],
              ["Review Pipeline:", "Run agents sequentially so each member reviews and improves the previous response."],
              ["A2A Relay:", "Hand off structured context across agents in multi-stage workflows."],
              ["Commander Delegation (1–3 Rounds):", "Designate a Commander to break down work, delegate subtasks, and synthesize final results."],
              ["@member / @channel / @all:", "@channel automatically picks the highest-quota healthy account with automatic cooldown failover."],
            ],
            images: [
              { src: "./assets/desktop-group-chat.png", caption: "Fig 2-1: Multi-AI group chat with A2A relay and rich media" },
            ],
          },
          {
            id: "group-context",
            num: "2.2",
            title: "Shared Context, Skills, Round Summaries & Rich Media",
            subtitle: "Keep multi-agent sessions focused with reusable Skills and inline PDF rendering",
            summary: "Manage shared rules, Skills, clean topics, and media attachments right from the group toolbar.",
            bullets: [
              ["Shared Context & Skills:", "Apply shared knowledge and reusable Skills across all members, or start a fresh New Topic."],
              ["Round Summaries:", "Capture key takeaways in one click and optionally save them to the Global Notebook."],
              ["Attachments & Inline PDF:", "Drop up to 3 files (≤ 20MB each); preview images, video, audio, and multi-page PDFs inline."],
            ],
            callout: "Tip: Quote any past message in 1-on-1 or group chats for pinpoint follow-ups.",
          },
          {
            id: "group-cue-roles",
            num: "2.3",
            title: "Cue Multi-Roles & Group Role Binding",
            subtitle: "Sync official cloud Agents or create isolated local personas under one Cue account",
            summary: "Use the Role Bar at the top of any Cue thread to maintain isolated specialist personas.",
            bullets: [
              ["Sync Official Agents:", "Pull cloud Agents configured on your Cue account, each backed by its own cloud thread."],
              ["+ Custom Role:", "Define local personas with custom system prompts and isolated history & Topics."],
              ["Bind in Group Chats:", "Assign a specific Cue Agent or custom role to each Cue member in group settings."],
            ],
            images: [
              { src: "./assets/desktop-v05-cue-roles.png", caption: "Fig 2-2: Cue Role Bar with cloud Agents and local personas" },
            ],
          },
        ],
      },
    },

    {
      id: "proxy",
      num: "03",
      zh: {
        shortTitle: "四端代理池与 IP",
        title: "第三章 · 四端代理池、动态换 IP 与 Clash Verge 分流",
        subtitle: "桌面与 iOS / Android 全端内置原生 sing-box，实现单账号独立出口 IP、二级链式代理与一键换 IP",
        overview:
          "无论在 macOS、Windows 还是 iOS、Android，叠号均内置原生 sing-box 引擎。你可以直接导入机场订阅测速绑定、使用 Resin 模板动态轮换 IP、开启全局前置二级中转，或配合 Clash Verge 多端口精细分流。",
        tags: ["四端内置 sing-box", "Clash / Base64 订阅", "HTTP / HTTPS / SOCKS5", "IPv6 开关", "Resin 动态换 IP", "二级链式代理", "绕过系统 TUN"],
        sections: [
          {
            id: "proxy-pool",
            num: "3.1",
            title: "内置路由器代理池与全局前置二级链式代理（推荐）",
            subtitle: "订阅拉取、关键词过滤、真实入口测速、绕过系统 TUN 与「前置线路 → 落地 IP」中转",
            summary: "切换到左侧栏「代理池」（或「设置 → 管理代理池」），点击「+ 新建池」，在内置随机本机端口隔离转发，绝不篡改系统全局代理。",
            bullets: [
              ["订阅节点解析（全端支持）：", "粘贴 Clash YAML / Base64 订阅或 vmess:// / vless:// / ss:// / trojan:// / hysteria2:// / tuic:// 链接点击「拉取解析」；支持地区关键词过滤（如 美国|日本|新加坡）、开启 IPv6 路由与一键真实延迟测速（「按延迟排序」/「仅留可用」）。"],
              ["避免双层代理冲突：", "若本机已开 Clash / 小火箭等 TUN 模式，勾选「绕过系统 TUN 直连节点」即可直连节点，防止死循环。"],
              ["批量绑定与固定节点：", "右侧勾选批量绑定的账号并可选「联动默认时区」；也可在「账号设置 → 池内指定节点」固定单节点，或启用故障自动转移。"],
              ["全局前置线路（二级链式代理）：", "不想开系统全局代理又想让静态住宅落地 IP 走高速中转？在代理池顶部勾选「全局前置线路代理」，选定中转池或手填前置地址（如 http://127.0.0.1:7890）并保存，再到对应账号勾选「经全局前置线路中转」即可建立双层链式隧道。"],
            ],
            images: [
              { src: "./assets/desktop-v05-proxy-pool.png", caption: "图 3-1：路由器代理池 — 订阅节点解析、测速筛选、批量绑定与全局前置二级链式代理" },
            ],
          },
          {
            id: "proxy-resin",
            num: "3.2",
            title: "手动节点、端口区间与 Resin 动态轮换 IP 模板",
            subtitle: "零端口维护实现单账号粘性 IP，触发风控或限流时一键刷新换 IP",
            summary: "在手动节点池中每行填写一条 HTTP / HTTPS / SOCKS5 节点，支持端口区间自动展开与动态会话占位符。",
            bullets: [
              ["{account} / {session} 粘性会话：", "配合 Resin 或住宅代理使用，每个账号自动锁定专属出口 IP；若某账号遇到风控或限流，打开账号编辑页点击「换 IP」即可瞬间切换全新出口。"],
              ["{rand} 每次连接随机：", "适合无状态高频请求，并可勾选「动态轮换模式」自动免除同代理保活冲突。"],
              ["移动端原生支持：", "iOS 与 Android 均已内置原生 sing-box，可直接使用订阅代理池与单账号 HTTP / HTTPS / SOCKS5 代理（Android WebView 通过 ProxyController 按当前账号切换隔离代理，附件下载同步走账号代理）。"],
            ],
            code: {
              label: "动态轮换模板与端口区间写法（支持复制）",
              text: RESIN_TEMPLATES,
            },
          },
          {
            id: "proxy-clash",
            num: "3.3",
            title: "Clash Verge 多端口扩展脚本与单账号绑定实操（桌面端）",
            subtitle: "三步完成脚本写入、策略组逐号选节点与叠号端口绑定「测速查IP」",
            summary: "若桌面端习惯在 Clash Verge 中可视化管理每个账号的专属线路，可通过全局扩展脚本一次映射多个本地 HTTP 端口。",
            bullets: [
              ["第 1 步 · 写入全局扩展脚本：", "打开 Clash Verge → 左侧「订阅」→ 找到「全局扩展脚本」右键「编辑文件」，粘贴下方 JS 脚本保存并启用（默认生成 17891–17895 共 5 个出口，可按需修改 count 与 startPort）。"],
              ["第 2 步 · 为每个账号组选择不同节点：", "进入 Clash Verge 左侧「代理」页，找到新出现的「账号1出口」「账号2出口」……策略组，分别为各组选择不同地区节点。"],
              ["第 3 步 · 在叠号绑定并测速查 IP：", "打开叠号各账号的「账号设置」，在「独立代理（HTTP / HTTPS / SOCKS5）」依次填入 http://127.0.0.1:17891 ～ 17895，点击「测速查IP」确认每个账号出口 IP 互不相同，还可搭配「自定义时区」。"],
            ],
            code: {
              label: "Clash Verge 全局扩展脚本（JS）",
              text: CLASH_SCRIPT,
            },
            images: [
              { src: "./assets/guide/clash-verge-script.jpg", caption: "图 3-2：Clash Verge 订阅页右键编辑「全局扩展脚本」" },
              { src: "./assets/guide/clash-verge-groups.jpg", caption: "图 3-3：代理页为每个账号出口策略组分配不同节点" },
            ],
            extraImages: [
              { src: "./assets/guide/proxy-muse1.jpg", caption: "图 3-4：账号 1 绑定 17891 测速查 IP" },
              { src: "./assets/guide/proxy-muse2.jpg", caption: "图 3-5：账号 2 绑定 17892 测速查 IP" },
              { src: "./assets/guide/proxy-muse3.jpg", caption: "图 3-6：账号 3 绑定 17893 测速查 IP" },
            ],
          },
        ],
      },
      en: {
        shortTitle: "Proxy Pool & IPs",
        title: "Chapter 3 · Proxy Pool, Dynamic IP Rotation & Clash Verge",
        subtitle: "Embedded native sing-box on macOS, Windows, iOS & Android with 2-hop chaining and 1-click IP rotation",
        overview:
          "Parse Clash/Base64 subscriptions natively, benchmark real latency, assign dedicated exit IPs per account, rotate residential IPs with Resin templates, or chain through a global pre-proxy.",
        tags: ["Embedded sing-box", "Clash / Base64", "HTTP / HTTPS / SOCKS5", "IPv6", "Resin IP Rotation", "2-Hop Pre-Proxy", "Bypass TUN"],
        sections: [
          {
            id: "proxy-pool",
            num: "3.1",
            title: "Built-In Router Proxy Pool & 2-Hop Pre-Proxy (Recommended)",
            subtitle: "Subscription parsing, region filters, latency tests, bypass-TUN & pre-proxy chaining",
            summary: "Open Proxy Pool in the sidebar and click + New Pool to run isolated per-account local listeners without altering system proxy settings.",
            bullets: [
              ["Subscription Import:", "Paste Clash YAML / Base64 subscriptions or node links (vmess/vless/ss/trojan/hysteria2/tuic), filter by region, enable IPv6, and benchmark latency."],
              ["Bypass System TUN:", "Check Bypass System TUN when running Clash/Shadowrocket TUN to avoid routing loops."],
              ["Global Pre-Proxy (2-Hop):", "Enable Global Pre-Proxy at the top of Proxy Pool, then opt in per account to route residential exit IPs via a fast relay."],
            ],
            images: [
              { src: "./assets/desktop-v05-proxy-pool.png", caption: "Fig 3-1: Router Proxy Pool & 2-hop pre-proxy settings" },
            ],
          },
          {
            id: "proxy-resin",
            num: "3.2",
            title: "Manual Nodes, Port Ranges & Resin Dynamic IP Rotation",
            subtitle: "Sticky per-account exit IPs with one-click Rotate IP on rate limits",
            summary: "Add HTTP / HTTPS / SOCKS5 lines, port ranges, and placeholder templates.",
            bullets: [
              ["{account} / {session} Sticky IP:", "Locks a dedicated IP per account; click Rotate IP in Account Settings anytime to refresh."],
              ["{rand} Per-Connection Random:", "Rotates exit IP on every connection when Dynamic Rotation Mode is enabled."],
              ["Mobile Support:", "iOS and Android embed native sing-box for subscriptions and per-account proxies."],
            ],
            code: { label: "Dynamic Rotation & Port Range Syntax", text: RESIN_TEMPLATES },
          },
          {
            id: "proxy-clash",
            num: "3.3",
            title: "Clash Verge Multi-Port Script & Per-Account Binding",
            subtitle: "Map multiple local HTTP ports and verify each account's exit IP",
            summary: "Expose 17891–17895 in Clash Verge and bind each port to a distinct Diehao account.",
            bullets: [
              ["Step 1 · Script:", "In Clash Verge → Profiles → right-click Global Extend Script → Edit File and paste the script below."],
              ["Step 2 · Pick Nodes:", "Under Proxies, pick a distinct node for each generated account group."],
              ["Step 3 · Bind & Verify:", "Fill http://127.0.0.1:17891–17895 into each account's Independent Proxy field and click Test & Check IP."],
            ],
            code: { label: "Clash Verge Global Extend Script (JS)", text: CLASH_SCRIPT },
            images: [
              { src: "./assets/guide/clash-verge-script.jpg", caption: "Fig 3-2: Edit Clash Verge global extend script" },
              { src: "./assets/guide/clash-verge-groups.jpg", caption: "Fig 3-3: Select distinct nodes per account group" },
            ],
            extraImages: [
              { src: "./assets/guide/proxy-muse1.jpg", caption: "Fig 3-4: Account 1 on port 17891" },
              { src: "./assets/guide/proxy-muse2.jpg", caption: "Fig 3-5: Account 2 on port 17892" },
              { src: "./assets/guide/proxy-muse3.jpg", caption: "Fig 3-6: Account 3 on port 17893" },
            ],
          },
        ],
      },
    },

    {
      id: "sync",
      num: "04",
      zh: {
        shortTitle: "多端同步与移动端",
        title: "第四章 · 多端零知识加密同步与移动端使用指南",
        subtitle: "局域网扫码直传、Cloudflare 加密中转、Docker / CF Workers 自建实时同步、WebDAV 与 .maam 加密备份",
        overview:
          "在电脑上登录好的几十个账号、群聊配置、代理池与笔记本，无需在手机上重新逐个登录。所有同步数据均在本地经 AES-256-GCM 端到端加密，任何服务端仅接触不可解密的密文。",
        tags: ["AES-256-GCM 零知识", "局域网扫码", "CF 加密中转", "Docker / CF 实时同步", "WebDAV", ".maam 快照", "iOS / Android"],
        sections: [
          {
            id: "sync-lan",
            num: "4.1",
            title: "桌面端选号共享：局域网扫码直传与加密中转通道",
            subtitle: "精细勾选同步范围，生成 3 分钟或最多 3 次拉取即销毁的一次性加密二维码",
            summary: "打开桌面端「同步」面板，即可一键把桌面账号安全共享给 iOS / Android 或另一台电脑。",
            bullets: [
              ["按需选择同步账号：", "展开面板顶部「选择账号」可只勾选需要同步的成员；按需决定是否勾选「同步 / 导出时包含账号代理配置」（跨设备默认关闭，防止把桌面本地端口同步给手机）。"],
              ["局域网直传（默认）：", "点击「开启共享」自动过滤 TUN / 虚拟网卡生成局域网二维码（3 分钟或最多 3 次拉取后自动关闭）；桌面端之间也可直接复制粘贴 maam-sync://... 同步串。"],
              ["跨网络加密中转（按需开启）：", "不在同一局域网或受路由器隔离限制时，可勾选「启用官网 / Cloudflare 加密中转通道」（支持自建 relay-worker/）。一次性 256-bit 密钥仅存在于二维码 # 片段中，绝不上传服务端。"],
            ],
            images: [
              { src: "./assets/guide/sync-panel-1.png", caption: "图 4-1：桌面端「多端加密同步」面板入口" },
              { src: "./assets/guide/sync-select.jpg", caption: "图 4-2：展开按需勾选同步账号与代理配置选项" },
              { src: "./assets/guide/sync-qr.jpg", caption: "图 4-3：生成一次性端到端加密二维码（3 分钟自动失效）" },
            ],
            wideThree: true,
          },
          {
            id: "sync-mobile",
            num: "4.2",
            title: "iOS / Android 移动端扫码合并、日常使用与应用内更新",
            subtitle: "遵循「只增不删」增量合并原则，保留手机已有账号，支持全功能移动对话与代理隔离",
            summary: "手机端扫描桌面二维码后自动拉取、本地解密并安全合并数据，即刻畅聊全部已同步账号。",
            bullets: [
              ["手机扫码同步：", "打开移动端「我的 → 多端加密同步」，点击「扫码直接同步」对准桌面二维码，几秒内即可完成账号、登录态与群聊配置同步。"],
              ["移动端原生能力：", "随时查看所有平台剩余额度、开启单账号独立容器会话与原生 sing-box 代理；Android 还支持应用内检测新版本并经 SHA-256 哈希校验后一键更新。"],
            ],
            images: [
              { src: "./assets/guide/mobile-sync-first.png", caption: "图 4-4：移动端扫码同步入口" },
              { src: "./assets/guide/android-muse-accounts.png", caption: "图 4-5：移动端多账号列表与额度" },
              { src: "./assets/guide/android-muse-chat.png", caption: "图 4-6：移动端独立隔离会话" },
              { src: "./assets/guide/android-update-modal.png", caption: "图 4-7：Android 应用内校验更新" },
            ],
          },
          {
            id: "sync-selfhost",
            num: "4.3",
            title: "自建 WebSocket 实时同步（Docker / CF Workers）、WebDAV 与 .maam 备份",
            subtitle: "毫秒级无感多端同步、图片/视频/文件密文互通，并解锁手机远程控电脑",
            summary: "在「同步 → 云端自动同步」中选择「自建同步服务」（推荐）或「WebDAV」，设置 ≥ 4 位端到端加密口令即可自动同步。",
            bullets: [
              ["Docker 一键部署：", "使用官方 GHCR 镜像（或克隆仓库 sync-server/ 运行 docker compose up -d）即可拥有私有 WebSocket 实时同步与加密媒体存储。"],
              ["Cloudflare Workers 零服务器部署：", "前往官网下载区点击「一键部署 CF 同步服务」，部署后可在 CF 控制台设置 ALLOW_REGISTER / INVITE_CODE 并绑定自定义域名。"],
              ["配置二维码一键绑设备：", "在一台设备配置好后可生成 maam-cloud-cfg:// 配置二维码，其他电脑和手机扫码即可免手填绑定。"],
              [".maam 加密快照备份：", "切换至「加密备份文件」设置口令导出或导入 .maam 加密包（支持包含代理池与全局笔记本），落盘按只增不删合并。"],
            ],
            code: {
              label: "Docker 一键启动自建零知识同步服务",
              text: DOCKER_SYNC_CMD,
            },
          },
        ],
      },
      en: {
        shortTitle: "Sync & Mobile",
        title: "Chapter 4 · Zero-Knowledge Sync & Mobile Guide",
        subtitle: "LAN QR direct transfer, encrypted relay, self-hosted WebSocket sync, WebDAV & .maam backups",
        overview:
          "Sync accounts, group chats, proxy pools, and notebooks across desktop and mobile with local AES-256-GCM encryption so servers only ever store ciphertext.",
        tags: ["AES-256-GCM", "LAN QR", "Encrypted Relay", "Docker / CF Sync", "WebDAV", ".maam Snapshot", "iOS / Android"],
        sections: [
          {
            id: "sync-lan",
            num: "4.1",
            title: "Desktop Selective Sharing: LAN QR & Encrypted Relay",
            subtitle: "Choose specific accounts and issue a short-lived one-time encrypted QR code",
            summary: "Open Sync on desktop to share selected accounts directly over LAN or via an optional encrypted relay.",
            bullets: [
              ["Selective Scope:", "Expand Select Accounts to choose members and decide whether to include proxy configs."],
              ["LAN Direct (Default):", "Auto-filters TUN adapters and creates a QR valid for 3 minutes or 3 pulls (or copy maam-sync:// between desktops)."],
              ["Cross-Network Relay (Optional):", "Enable the Cloudflare encrypted relay when off the same Wi-Fi; the 256-bit key remains strictly in the QR #fragment."],
            ],
            images: [
              { src: "./assets/guide/sync-panel-1.png", caption: "Fig 4-1: Desktop Sync panel" },
              { src: "./assets/guide/sync-select.jpg", caption: "Fig 4-2: Select accounts & proxy options" },
              { src: "./assets/guide/sync-qr.jpg", caption: "Fig 4-3: Short-lived encrypted QR code" },
            ],
            wideThree: true,
          },
          {
            id: "sync-mobile",
            num: "4.2",
            title: "Scan to Merge on iOS / Android & Mobile Daily Use",
            subtitle: "Add-only incremental merge preserves existing mobile accounts",
            summary: "Scan on iOS or Android to decrypt and merge accounts, sessions, and group configs.",
            bullets: [
              ["Scan on Mobile:", "Open Me → Encrypted Sync → Scan to Sync on iOS/Android."],
              ["Full Mobile Capabilities:", "Monitor live quotas, use isolated containers and embedded sing-box proxies, and verify Android updates via SHA-256."],
            ],
            images: [
              { src: "./assets/guide/mobile-sync-first.png", caption: "Fig 4-4: Mobile sync entry" },
              { src: "./assets/guide/android-muse-accounts.png", caption: "Fig 4-5: Mobile accounts & quotas" },
              { src: "./assets/guide/android-muse-chat.png", caption: "Fig 4-6: Isolated mobile chat" },
              { src: "./assets/guide/android-update-modal.png", caption: "Fig 4-7: SHA-256 verified update" },
            ],
          },
          {
            id: "sync-selfhost",
            num: "4.3",
            title: "Self-Hosted Realtime Sync (Docker / CF Workers), WebDAV & .maam",
            subtitle: "Millisecond WebSocket sync, encrypted media transfer & remote Computer Use",
            summary: "Connect a self-hosted sync server or WebDAV under Cloud Auto-Sync with a local passphrase (≥ 4 chars).",
            bullets: [
              ["Docker One-Liner:", "Run the official GHCR container below for private WebSocket sync & encrypted media storage."],
              ["Cloudflare Workers:", "Deploy serverlessly with one click from the Download section and optionally set ALLOW_REGISTER / INVITE_CODE."],
              ["One-Scan Pairing & .maam:", "Generate a maam-cloud-cfg:// QR to pair other devices, or export/import encrypted .maam snapshots."],
            ],
            code: { label: "Self-Hosted Sync Server (Docker)", text: DOCKER_SYNC_CMD },
          },
        ],
      },
    },

    {
      id: "brain",
      num: "05",
      zh: {
        shortTitle: "大脑·控电脑·MCP",
        title: "第五章 · 内置大脑、本地/远程控电脑与双向 MCP 桥接",
        subtitle: "6 大模型预设、无大脑直驱 10 项桌面工具、手机端到端远程控电脑、Local MCP Server 与外部 MCP 接入",
        overview:
          "叠号内置完整的智能体执行底座：点击桌面左侧栏「内置大脑」（手机端「我的 → 本机内置大脑」），即可一站式管理大模型大脑、电脑操控权限审批、跨设备远程控制以及双向 MCP 桥接。",
        tags: ["6 大模型预设", "Vision 视觉识图", "10 项桌面工具", "无大脑直驱", "E2EE 远程控电脑", "Local HTTP MCP", "Stdio / HTTP MCP"],
        sections: [
          {
            id: "brain-setup",
            num: "5.1",
            title: "配置内置大脑（可选）与多端独立策略",
            subtitle: "一键接入主流 OpenAI 兼容模型、自动拉取模型列表与视觉识图开关",
            summary: "配置内置大脑后可直接进行本地智能体对话、工具调用与自动化编排；不配置时，Muse / Hark / Cue 等账号同样可驱动电脑控制。",
            bullets: [
              ["6 大开箱预设：", "内置 Magpie 本地、OpenAI、OpenRouter、Gemini 兼容、DeepSeek 与 Ollama 本地快捷预设，也支持任意 OpenAI 兼容 Base URL。"],
              ["自动拉取模型 & Vision：", "填入 API Key 后点击自动拉取可用模型列表，并按模型能力开启「视觉识图（Vision）」以支持屏幕截图理解。"],
              ["移动端独立生效：", "手机端「我的 → 本机内置大脑」配置仅作用于手机本地，绝不覆盖桌面端已配置的大脑；手机消息列表可直接点击在线的 💻 电脑 Agent 下发远程任务。"],
            ],
          },
          {
            id: "brain-computer-use",
            num: "5.2",
            title: "本地与跨设备远程电脑操控（Computer Use）",
            subtitle: "10 项原生桌面工具、3 级审批策略、前台黑名单、macOS 权限检测与全局一键急停",
            summary: "切换到「内置大脑 → 电脑控制」，勾选「允许叠号中的 AI 助手控制当前电脑」，不仅内置大脑可用，Muse / Hark / Cue 等协议与网页助手也可直接调用桌面工具。",
            bullets: [
              ["10 项原生桌面工具：", "desktop_ui_tree（读取 UI 树）、desktop_screenshot（截屏）、desktop_mouse（鼠标点击/拖拽/滚轮）、desktop_keyboard（键入与快捷键）、desktop_clipboard（剪贴板）、desktop_open（启动应用/网址）、desktop_file（文件读写）、desktop_shell（终端命令）、desktop_browser（浏览器控制）、desktop_send_file（把电脑上的文件直接回传到当前对话）。"],
              ["3 种安全审批策略：", "支持「键鼠自动 · Shell/写文件审批（推荐）」「每步操作前都确认」「全部自动执行（仅黑名单拦截）」，可配置前台应用安全黑名单（如密码管理器、支付窗口）与单次最大轮次（0 为不限）。"],
              ["macOS 权限检测与全局急停：", "macOS 自动检测屏幕录制与辅助功能授权状态；自动化执行过程中，任何时候按下 Cmd/Ctrl + Shift + Esc 立即终止全部操作。"],
              ["手机端到端远程控电脑：", "桌面端登录自建实时同步后，按需勾选「允许已同步设备远程控制本机」（默认关闭），即可在 iOS / Android 或另一台电脑上远程发送指令、实时审批高危步骤并接收电脑回传的文件，全程 AES-256-GCM 端到端加密。"],
            ],
            callout: "安全提示：远程控制开关默认关闭，高危 Shell / 写文件操作默认必须由你本人确认后才会执行。",
          },
          {
            id: "brain-mcp",
            num: "5.3",
            title: "双向 MCP 桥接（Local MCP Server & 外部 MCP Client）",
            subtitle: "对外开放给 Claude Code / Codex 调用桌面工具，对内挂载 Playwright 等外部 MCP",
            summary: "切换到「内置大脑 → MCP 工具」，在同一页面同时管理对外服务端与对内外部工具扩展。",
            bullets: [
              ["本地 HTTP MCP Server（对外开放）：", "勾选「开启本地 HTTP MCP 服务」，仅监听本机回环地址 127.0.0.1（MCP JSON-RPC 2.0，协议 2024-11-05），启用 Bearer Token 鉴权并支持随时重置密钥；点击「复制 Claude / Codex 配置」即可一键接入外部编码代理。"],
              ["严格继承安全策略：", "外部代理经 MCP 调用桌面工具时，依然严格遵守你的电脑控制开关与审批策略（例如「每次询问」模式仅允许只读工具，高危 Shell/写文件需开启对应授权）。"],
              ["外部 MCP Client（对内接入）：", "支持 Stdio（本地命令行进程，如 npx -y @playwright/mcp@latest）与 HTTP（支持 JSON / SSE 与可选 Bearer Token），内置 Playwright 浏览器 / 桌面文件 / HTTP MCP 预设；点击「测试连接」自动发现工具列表，启用后内置大脑即可自动调用。"],
            ],
            code: {
              label: "本地 MCP Server 端点与外部 Stdio 预设参考",
              text: MCP_EXAMPLE,
            },
          },
        ],
      },
      en: {
        shortTitle: "Brain · Control · MCP",
        title: "Chapter 5 · Built-in Brain, Computer Use & MCP Bridge",
        subtitle: "6 LLM presets, 10 desktop tools (works with or without brain), E2EE remote control & bidirectional MCP",
        overview:
          "Manage your Built-in Brain, local & remote desktop automation policies, and both outbound/inbound MCP servers from the Built-in Brain workspace.",
        tags: ["6 LLM Presets", "Vision", "10 Desktop Tools", "No-Brain Direct Drive", "E2EE Remote Control", "Local MCP Server", "Stdio / HTTP MCP"],
        sections: [
          {
            id: "brain-setup",
            num: "5.1",
            title: "Configure Built-in Brain (Optional) & Mobile Independence",
            subtitle: "6 presets, auto model discovery, Vision toggle & independent mobile configs",
            summary: "Set up a Built-in Brain for local tool-calling workflows, or drive Computer Use directly from Muse, Hark, and Cue.",
            bullets: [
              ["6 Quick Presets:", "Magpie Local, OpenAI, OpenRouter, Gemini-compatible, DeepSeek, and Ollama Local, plus any OpenAI-compatible base URL."],
              ["Auto Model Fetch & Vision:", "Fetch models automatically and enable Vision for screenshot comprehension."],
              ["Mobile Independence:", "Mobile settings stay local; tap any online 💻 Desktop Agent in mobile chats to control your computer remotely."],
            ],
          },
          {
            id: "brain-computer-use",
            num: "5.2",
            title: "Local & Cross-Device Computer Use",
            subtitle: "10 native desktop tools, 3 approval levels, app blocklists & instant kill switch",
            summary: "Enable desktop control under Built-in Brain → Computer Control so either the Built-in Brain or Muse/Hark/Cue can automate tasks safely.",
            bullets: [
              ["10 Native Tools:", "desktop_ui_tree, desktop_screenshot, desktop_mouse, desktop_keyboard, desktop_clipboard, desktop_open, desktop_file, desktop_shell, desktop_browser, and desktop_send_file."],
              ["3 Approval Policies:", "Auto GUI / Ask Shell (Recommended), Always Ask, or Auto All (blocklist-guarded), with foreground app blocklists and max-turn caps."],
              ["Instant Emergency Stop:", "Press Cmd/Ctrl + Shift + Esc anytime to halt automation immediately. macOS includes Screen Recording & Accessibility checks."],
              ["E2EE Remote Control:", "Opt in after signing in to self-hosted realtime sync to send commands, approve risky steps, and receive files from mobile over E2EE."],
            ],
            callout: "Security: Remote control is off by default and sensitive operations require explicit approval.",
          },
          {
            id: "brain-mcp",
            num: "5.3",
            title: "Bidirectional MCP Bridge (Server & Client)",
            subtitle: "Expose desktop tools to Claude Code / Codex and attach external Stdio/HTTP MCP servers",
            summary: "Configure both outbound and inbound MCP connections under Built-in Brain → MCP Tools.",
            bullets: [
              ["Local HTTP MCP Server:", "Listens strictly on 127.0.0.1 (JSON-RPC 2.0, 2024-11-05) with Bearer Token auth and 1-click Claude Code / Codex config copy."],
              ["Policy Enforcement:", "MCP calls strictly obey your Computer Control toggle and approval mode."],
              ["External MCP Client:", "Add Stdio processes (e.g. Playwright MCP) or HTTP/SSE servers with 1-click Test Connection & tool discovery."],
            ],
            code: { label: "Local MCP Endpoint & Stdio Preset", text: MCP_EXAMPLE },
          },
        ],
      },
    },

    {
      id: "ecosystem",
      num: "06",
      zh: {
        shortTitle: "扩展·通道·笔记本",
        title: "第六章 · 浏览器伴侣扩展、外部消息通道与全局笔记本",
        subtitle: "Chrome / Edge 侧栏多号问答与网页自动化、微信 iLink / QQ 机器人远程召唤、AI 可读写 Markdown 笔记本",
        overview:
          "把叠号的能力延伸到浏览器与常用即时通讯软件中，并把每次高价值对话沉淀到可检索、可共享的 Markdown 全局笔记本。",
        tags: ["Chrome / Edge 扩展", "自动热更新", "网页自动化", "微信 iLink", "QQ 机器人", "AI 全局笔记本"],
        sections: [
          {
            id: "eco-extension",
            num: "6.1",
            title: "安装与使用 Chrome / Edge 浏览器伴侣扩展（桌面端）",
            subtitle: "本机 127.0.0.1 配对桥接、侧栏多号问答、网页分步自动化与空闲热更新",
            summary: "在桌面端「设置 → 扩展与通道」开启本地桥接后，即可在 Chrome 或 Edge 任意网页侧栏随时调用叠号账号。",
            bullets: [
              ["第 1 步 · 启动桥接服务：", "打开桌面端「设置 → 扩展与通道」，点击「应用并启用」生成本地端口与配对密钥并启动 127.0.0.1 桥接服务。"],
              ["第 2 步 · 准备并加载扩展目录：", "点击「一键准备扩展目录」自动定位并选中 browser-extension 文件夹（也可从 GitHub Release 下载 ZIP 解压）；在 Chrome / Edge 打开 chrome://extensions，开启右上角「开发者模式」，将文件夹拖入扩展页即可加载。"],
              ["第 3 步 · 配对与侧栏问答：", "点击扩展图标打开侧边栏，填入桌面端显示的本地端口与配对密钥；可任选可用叠号账号直接提问、附带当前网页正文或截图，并将结果一键存入全局笔记本。"],
              ["网页自动化与自动热更新：", "在侧栏输入目标即可让选定账号分步操作当前标签页（涉及密码输入、付款、删除等高危操作会先弹出人工确认）；叠号升级后扩展会在空闲时自动热更新重载，免重新安装。"],
            ],
            code: {
              label: "Chrome / Edge 扩展管理页地址",
              text: "chrome://extensions",
            },
          },
          {
            id: "eco-channels",
            num: "6.2",
            title: "外部消息通道：微信 iLink 与 QQ 机器人",
            subtitle: "出门在外无需打开电脑客户端，直接通过微信或 QQ 驱动叠号单聊与多 AI 群聊",
            summary: "同样在桌面端「设置 → 扩展与通道」中管理外部消息通道，随时随地远程发号施令。",
            bullets: [
              ["微信 iLink 扫码接入：", "点击「+ 添加微信 iLink」，勾选要绑定的目标（任意单聊账号或已建多 AI 群聊）与回复模式（智能汇总 / 全部成员回复），使用微信扫码完成绑定即可直接对话。"],
              ["QQ 机器人接入：", "点击「+ 添加 QQ 机器人」，填入 QQ 开放平台的 AppID 与 AppSecret（按需勾选沙箱模式）并配置发送者白名单，保存启用后即可在 QQ 中远程交互。"],
            ],
          },
          {
            id: "eco-notebook",
            num: "6.3",
            title: "AI 可读写 Markdown 全局笔记本",
            subtitle: "跨平台长期记忆沉淀、聊天一键收藏、引用注入上下文与安全撤销机制",
            summary: "点击左侧栏「笔记本」管理个人 Markdown 知识库，让不同平台的 AI 共享同一份长期记忆。",
            bullets: [
              ["整理与双向流转：", "支持新建、置顶、标签筛选、Markdown 实时渲染预览与导出 .md 文件；单聊或群聊中任意一条 AI 回复可一键「存到笔记本」，输入框也可直接引用笔记发给单聊或注入群聊共享上下文。"],
              ["权限分级与一键撤销：", "默认允许 AI 读取、新建与追加笔记内容；如果 AI 需要整篇改写或删除已有笔记，系统会生成人工确认卡片，且即使执行后仍支持一键「撤销」恢复。"],
            ],
            callout: "提示：全局笔记本内容会随云端实时同步与 .maam 加密备份文件一同安全同步到你的其他设备。",
          },
        ],
      },
      en: {
        shortTitle: "Extension & IM",
        title: "Chapter 6 · Browser Companion, IM Channels & Notebook",
        subtitle: "Chrome/Edge sidebar Q&A & page automation, WeChat iLink / QQ Bot remote chat & Markdown memory",
        overview:
          "Extend Diehao into your browser sidebar and IM apps while capturing long-term knowledge inside an AI-accessible Markdown notebook.",
        tags: ["Chrome / Edge Extension", "Auto Hot-Update", "Web Automation", "WeChat iLink", "QQ Bot", "AI Global Notebook"],
        sections: [
          {
            id: "eco-extension",
            num: "6.1",
            title: "Chrome / Edge Browser Companion Extension",
            subtitle: "127.0.0.1 pairing, sidebar Q&A, step-by-step web automation & auto hot-updates",
            summary: "Enable the local bridge in Desktop Settings → Extensions & Channels to use any Diehao account directly in your browser sidebar.",
            bullets: [
              ["Step 1 · Enable Bridge:", "Click Apply & Enable to generate a local port and pairing key on 127.0.0.1."],
              ["Step 2 · Load Unpacked:", "Click Prepare Extension Folder, open chrome://extensions with Developer Mode on, and drag browser-extension onto the page."],
              ["Step 3 · Sidebar Q&A & Automation:", "Enter the port and key to ask any account with page content/screenshots, save replies to Notebook, or run step-by-step page automation (passwords, payments, and deletions require confirmation). Hot-updates automatically when Diehao upgrades."],
            ],
            code: { label: "Browser Extensions URL", text: "chrome://extensions" },
          },
          {
            id: "eco-channels",
            num: "6.2",
            title: "External IM Channels: WeChat iLink & QQ Bot",
            subtitle: "Trigger single accounts or multi-AI groups remotely from WeChat or QQ",
            summary: "Configure external messaging bridges under Settings → Extensions & Channels.",
            bullets: [
              ["WeChat iLink:", "Click + Add WeChat iLink, bind an account or group with Smart Summary or All Members reply mode, and scan via WeChat."],
              ["QQ Bot:", "Click + Add QQ Bot, enter QQ Open Platform AppID & AppSecret (sandbox supported), and configure a sender allowlist."],
            ],
          },
          {
            id: "eco-notebook",
            num: "6.3",
            title: "AI-Accessible Markdown Global Notebook",
            subtitle: "Cross-platform memory with one-click save, context injection & undoable AI edits",
            summary: "Keep structured Markdown notes accessible across all providers and devices.",
            bullets: [
              ["Organize & Reuse:", "Pin, tag, live-preview, and export .md; save any AI reply in one click or cite notes in 1-on-1 and group chats."],
              ["Safe AI Edits with Undo:", "AI can read, create, and append by default, while full rewrites or deletions require confirmation and support 1-click Undo."],
            ],
            callout: "Tip: Global Notebook syncs securely via self-hosted sync and .maam encrypted snapshots.",
          },
        ],
      },
    },
  ];

  const I18N = {
    zh: {
      skip: "跳到主要内容",
      brand: "叠号",
      guide_badge: "图文教程",
      nav_home: "返回首页",
      nav_c1: "账号与登录",
      nav_c2: "群聊与角色",
      nav_c3: "代理池",
      nav_c4: "多端同步",
      nav_c5: "大脑与控电脑",
      nav_c6: "扩展与通道",
      nav_download_btn: "下载安装包",
      doc_kicker: "叠号 v0.7.0 完整使用手册 · 实机图文指引",
      back_home: "← 返回官网首页",
      doc_title: "功能介绍与完整图文使用教程",
      doc_desc:
        "涵盖全部 6 大核心模块与 18 个实战小节：从首次装机、多账号容器隔离与 Cookie 导入，到多 AI 群聊编排、Cue 角色隔离、四端 sing-box 代理池、零知识跨端实时同步、本地/远程电脑操控与双向 MCP 桥接。点击任意截图即可放大查看细节。",
      toc_title: "目录导航",
      toc_meta: "6 章 · 18 节",
      zoom_hint: "点击放大",
      copy: "复制",
      copied: "已复制",
      footer_sub: "Multi-Agent Account Manager",
      footer_community: "交流群",
    },
    en: {
      skip: "Skip to content",
      brand: "Diehao",
      guide_badge: "Visual Guide",
      nav_home: "Home",
      nav_c1: "Accounts",
      nav_c2: "Groups",
      nav_c3: "Proxies",
      nav_c4: "Sync",
      nav_c5: "Brain & MCP",
      nav_c6: "Ecosystem",
      nav_download_btn: "Download",
      doc_kicker: "Diehao v0.7.0 Complete Handbook · Illustrated Walkthrough",
      back_home: "← Back to Home",
      doc_title: "Complete Features & Illustrated Guide",
      doc_desc:
        "All 6 core modules across 18 detailed sections: installation, OS-native account isolation, Cookie import, multi-AI group orchestration, Cue multi-roles, embedded sing-box proxy pools, zero-knowledge sync, Computer Use, and bidirectional MCP. Click any screenshot to zoom.",
      toc_title: "Contents",
      toc_meta: "6 Ch · 18 Sec",
      zoom_hint: "Click to zoom",
      copy: "Copy",
      copied: "Copied",
      footer_sub: "Multi-Agent Account Manager",
      footer_community: "Community",
    },
  };

  let currentLang = "zh";
  let tocObserver = null;

  function safeStorageGet(key) {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  }

  function safeStorageSet(key, val) {
    try {
      localStorage.setItem(key, val);
    } catch {
      // ignore
    }
  }

  function applyTheme(theme) {
    if (theme === "dark" || theme === "light") {
      document.documentElement.setAttribute("data-theme", theme);
      safeStorageSet("diehao-theme", theme);
    }
  }

  function getResolvedTheme() {
    const explicit = document.documentElement.getAttribute("data-theme");
    if (explicit === "dark" || explicit === "light") return explicit;
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }

  function openLightbox(src, caption) {
    const box = document.getElementById("lightbox");
    const img = document.getElementById("lightbox-img");
    const cap = document.getElementById("lightbox-caption");
    if (!box || !img || !cap) return;
    img.src = src;
    img.alt = caption || "";
    cap.textContent = caption || "";
    box.hidden = false;
  }

  function closeLightbox() {
    const box = document.getElementById("lightbox");
    if (box) box.hidden = true;
  }

  async function copyToClipboard(text, btn) {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      const original = btn.textContent;
      btn.textContent = I18N[currentLang].copied;
      window.setTimeout(() => {
        btn.textContent = original;
      }, 1500);
    } catch {
      // ignore
    }
  }

  function buildGallery(images, wideThree) {
    const cols = Math.min(images.length, 4);
    const gallery = document.createElement("div");
    gallery.className = `guide-gallery cols-${cols}${wideThree ? " is-wide-thumbs" : ""}`;

    images.forEach((item) => {
      const fig = document.createElement("figure");
      fig.className = "guide-figure";
      fig.tabIndex = 0;
      fig.setAttribute("role", "button");
      fig.setAttribute("aria-label", `${item.caption} (${I18N[currentLang].zoom_hint})`);

      const img = document.createElement("img");
      img.src = item.src;
      img.alt = item.caption;
      img.loading = "lazy";

      const cap = document.createElement("figcaption");
      const capText = document.createElement("span");
      capText.textContent = item.caption;
      const hint = document.createElement("span");
      hint.className = "zoom-hint";
      hint.textContent = I18N[currentLang].zoom_hint;
      cap.append(capText, hint);

      fig.append(img, cap);
      const trigger = () => openLightbox(item.src, item.caption);
      fig.addEventListener("click", trigger);
      fig.addEventListener("keydown", (e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          trigger();
        }
      });

      gallery.appendChild(fig);
    });

    return gallery;
  }

  function setupTocTracking() {
    if (tocObserver) tocObserver.disconnect();
    if (!("IntersectionObserver" in window)) return;

    const links = new Map();
    document.querySelectorAll(".doc-toc-sublink").forEach((a) => {
      const id = a.getAttribute("href")?.slice(1);
      if (id) links.set(id, a);
    });

    tocObserver = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            links.forEach((el) => el.classList.remove("is-active"));
            const active = links.get(entry.target.id);
            if (active) active.classList.add("is-active");
          }
        });
      },
      { rootMargin: "-15% 0px -70% 0px", threshold: 0 }
    );

    document.querySelectorAll(".doc-sub-card[id]").forEach((sec) => tocObserver.observe(sec));
  }

  function renderPage() {
    const quickEl = document.getElementById("doc-quick-links");
    const tocEl = document.getElementById("doc-toc-nav");
    const articleEl = document.getElementById("doc-article");
    if (!quickEl || !tocEl || !articleEl) return;

    quickEl.innerHTML = "";
    tocEl.innerHTML = "";
    articleEl.innerHTML = "";

    CHAPTERS.forEach((chapter) => {
      const ch = chapter[currentLang];

      const pill = document.createElement("a");
      pill.className = "doc-quick-pill glass-chip";
      pill.href = `#${chapter.id}`;
      const pillNum = document.createElement("span");
      pillNum.className = "mono";
      pillNum.textContent = chapter.num;
      const pillTxt = document.createElement("span");
      pillTxt.textContent = ch.shortTitle;
      pill.append(pillNum, pillTxt);
      quickEl.appendChild(pill);

      const tocGroup = document.createElement("div");
      tocGroup.className = "doc-toc-group";

      const tocChLink = document.createElement("a");
      tocChLink.className = "doc-toc-chlink";
      tocChLink.href = `#${chapter.id}`;
      const chNum = document.createElement("span");
      chNum.className = "doc-toc-num mono";
      chNum.textContent = chapter.num;
      const chTxt = document.createElement("span");
      chTxt.textContent = ch.shortTitle;
      tocChLink.append(chNum, chTxt);
      tocGroup.appendChild(tocChLink);

      const tocSubList = document.createElement("div");
      tocSubList.className = "doc-toc-sublist";
      ch.sections.forEach((sec) => {
        const subLink = document.createElement("a");
        subLink.className = "doc-toc-sublink";
        subLink.href = `#${sec.id}`;
        const sNum = document.createElement("span");
        sNum.className = "mono";
        sNum.textContent = sec.num;
        const sTxt = document.createElement("span");
        sTxt.textContent = sec.title;
        subLink.append(sNum, sTxt);
        tocSubList.appendChild(subLink);
      });
      tocGroup.appendChild(tocSubList);
      tocEl.appendChild(tocGroup);

      const chBlock = document.createElement("section");
      chBlock.className = "doc-chapter glass-panel";
      chBlock.id = chapter.id;

      const chHeader = document.createElement("header");
      chHeader.className = "doc-chapter-head";

      const chBadge = document.createElement("span");
      chBadge.className = "showcase-tag mono";
      chBadge.textContent = `CHAPTER ${chapter.num}`;

      const chH2 = document.createElement("h2");
      chH2.textContent = ch.title;

      const chSub = document.createElement("p");
      chSub.className = "doc-chapter-sub";
      chSub.textContent = ch.subtitle;

      const chOverview = document.createElement("p");
      chOverview.className = "doc-chapter-overview";
      chOverview.textContent = ch.overview;

      const chTags = document.createElement("div");
      chTags.className = "guide-tags";
      ch.tags.forEach((t) => {
        const chip = document.createElement("span");
        chip.className = "mini-glass";
        chip.textContent = t;
        chTags.appendChild(chip);
      });

      chHeader.append(chBadge, chH2, chSub, chOverview, chTags);
      chBlock.appendChild(chHeader);

      const secList = document.createElement("div");
      secList.className = "doc-sub-list";

      ch.sections.forEach((sec) => {
        const card = document.createElement("article");
        card.className = "doc-sub-card glass-subcard";
        card.id = sec.id;

        const head = document.createElement("div");
        head.className = "doc-sub-head";

        const num = document.createElement("span");
        num.className = "step-num mono";
        num.textContent = sec.num;

        const titles = document.createElement("div");
        titles.className = "doc-sub-titles";

        const h3 = document.createElement("h3");
        h3.textContent = sec.title;

        const sub = document.createElement("p");
        sub.className = "doc-sub-subtitle";
        sub.textContent = sec.subtitle;

        titles.append(h3, sub);
        head.append(num, titles);
        card.appendChild(head);

        if (sec.summary) {
          const p = document.createElement("p");
          p.className = "guide-step-summary";
          p.textContent = sec.summary;
          card.appendChild(p);
        }

        if (sec.bullets && sec.bullets.length) {
          const ul = document.createElement("ul");
          ul.className = "guide-step-list";
          sec.bullets.forEach(([lead, body]) => {
            const li = document.createElement("li");
            const strong = document.createElement("strong");
            strong.textContent = lead;
            li.append(strong, document.createTextNode(body));
            ul.appendChild(li);
          });
          card.appendChild(ul);
        }

        if (sec.code) {
          const codeBox = document.createElement("div");
          codeBox.className = "guide-code-block";

          const codeHead = document.createElement("div");
          codeHead.className = "guide-code-head";

          const label = document.createElement("span");
          label.textContent = sec.code.label;

          const copyBtn = document.createElement("button");
          copyBtn.className = "copy-btn";
          copyBtn.type = "button";
          copyBtn.textContent = I18N[currentLang].copy;
          copyBtn.addEventListener("click", () => copyToClipboard(sec.code.text, copyBtn));

          codeHead.append(label, copyBtn);

          const pre = document.createElement("pre");
          const code = document.createElement("code");
          code.className = "mono";
          code.textContent = sec.code.text;
          pre.appendChild(code);

          codeBox.append(codeHead, pre);
          card.appendChild(codeBox);
        }

        if (sec.images && sec.images.length) {
          card.appendChild(buildGallery(sec.images, Boolean(sec.wideThree)));
        }

        if (sec.extraImages && sec.extraImages.length) {
          card.appendChild(buildGallery(sec.extraImages, true));
        }

        if (sec.callout) {
          const callout = document.createElement("div");
          callout.className = "guide-callout";
          callout.textContent = sec.callout;
          card.appendChild(callout);
        }

        secList.appendChild(card);
      });

      chBlock.appendChild(secList);
      articleEl.appendChild(chBlock);
    });

    setupTocTracking();
  }

  function applyLanguage(lang) {
    currentLang = lang === "en" ? "en" : "zh";
    safeStorageSet("diehao-lang", currentLang);
    document.documentElement.lang = currentLang === "en" ? "en" : "zh-CN";
    document.title =
      currentLang === "en"
        ? "Complete Features & Illustrated Guide · Diehao"
        : "功能介绍与图文使用教程 · 叠号";

    const dict = I18N[currentLang];
    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const key = el.getAttribute("data-i18n");
      if (key && dict[key]) el.textContent = dict[key];
    });

    const langBtn = document.getElementById("lang-toggle");
    if (langBtn) langBtn.textContent = currentLang === "en" ? "中文" : "EN";

    renderPage();
  }

  function init() {
    const savedTheme = safeStorageGet("diehao-theme");
    if (savedTheme) applyTheme(savedTheme);

    const savedLang = safeStorageGet("diehao-lang");
    if (savedLang) {
      currentLang = savedLang === "en" ? "en" : "zh";
    } else if (navigator.language && !navigator.language.toLowerCase().startsWith("zh")) {
      currentLang = "en";
    }

    document.getElementById("theme-toggle")?.addEventListener("click", () => {
      applyTheme(getResolvedTheme() === "dark" ? "light" : "dark");
    });

    document.getElementById("lang-toggle")?.addEventListener("click", () => {
      applyLanguage(currentLang === "zh" ? "en" : "zh");
    });

    document.getElementById("lightbox-backdrop")?.addEventListener("click", closeLightbox);
    document.getElementById("lightbox-close")?.addEventListener("click", closeLightbox);
    document.addEventListener("keydown", (e) => {
      if (e.key === "Escape") closeLightbox();
    });

    applyLanguage(currentLang);

    if (window.location.hash) {
      const target = document.getElementById(window.location.hash.slice(1));
      if (target) {
        requestAnimationFrame(() => target.scrollIntoView());
      }
    }
  }

  document.addEventListener("DOMContentLoaded", init);
})();
