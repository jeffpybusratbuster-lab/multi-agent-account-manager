import Foundation
import Network
import Tauri
import UIKit
import WebKit

struct MobileAccountSessionSpec {
  let providerId: String
  let providerName: String
  let uuid: String
  let alias: String
  let autoAlias: Bool
  let entryUrl: String
  let allowedHosts: [String]
  let proxyUrl: String?
  let timezone: String?
  let timezoneInitScript: String?
  let switchSeq: UInt64
  let viewInstanceId: UInt64
  let isColdStart: Bool
  let desktopBridgeScript: String?
}

private final class WeakScriptMessageProxy: NSObject, WKScriptMessageHandler {
  weak var target: WKScriptMessageHandler?
  init(_ target: WKScriptMessageHandler) {
    self.target = target
  }
  func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
    target?.userContentController(userContentController, didReceive: message)
  }
}

final class LegacyCookieVault {
  static let shared = LegacyCookieVault()

  private struct StoredCookie: Codable {
    let name: String
    let value: String
    let domain: String
    let path: String
    let secure: Bool
    let httpOnly: Bool
    let sameSite: String?
    let expiresAt: Double?
  }

  private let lock = NSLock()
  private let baseDir: URL

  private init() {
    let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
      ?? FileManager.default.temporaryDirectory
    baseDir = appSupport.appendingPathComponent("maam_ios16_profiles", isDirectory: true)
    try? FileManager.default.createDirectory(at: baseDir, withIntermediateDirectories: true)
  }

  private func fileUrl(for uuid: String) -> URL {
    let clean = uuid.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    return baseDir.appendingPathComponent("\(clean).json")
  }

  func listProfileUuids() -> [String] {
    lock.lock()
    defer { lock.unlock() }
    guard let entries = try? FileManager.default.contentsOfDirectory(
      at: baseDir,
      includingPropertiesForKeys: nil,
      options: [.skipsHiddenFiles]
    ) else {
      return []
    }
    return entries.compactMap { url -> String? in
      guard url.pathExtension.lowercased() == "json" else { return nil }
      let stem = url.deletingPathExtension().lastPathComponent.lowercased()
      return UUID(uuidString: stem) != nil ? stem : nil
    }
  }

  func hasProfile(uuid: String) -> Bool {
    lock.lock()
    defer { lock.unlock() }
    return FileManager.default.fileExists(atPath: fileUrl(for: uuid).path)
  }

  func loadCookies(uuid: String) -> [HTTPCookie] {
    lock.lock()
    defer { lock.unlock() }
    return loadCookiesLocked(uuid: uuid)
  }

  private func loadCookiesLocked(uuid: String) -> [HTTPCookie] {
    guard let data = try? Data(contentsOf: fileUrl(for: uuid)),
          let items = try? JSONDecoder().decode([StoredCookie].self, from: data) else {
      return []
    }
    let now = Date().timeIntervalSince1970
    var result: [HTTPCookie] = []
    for item in items {
      if let exp = item.expiresAt, exp <= now {
        continue
      }
      var props: [HTTPCookiePropertyKey: Any] = [
        .name: item.name,
        .value: item.value,
        .domain: item.domain,
        .path: item.path.isEmpty ? "/" : item.path,
      ]
      if let exp = item.expiresAt {
        props[.expires] = Date(timeIntervalSince1970: exp)
      }
      if item.secure {
        props[.secure] = "TRUE"
      }
      if item.httpOnly {
        props[HTTPCookiePropertyKey("HttpOnly")] = "TRUE"
      }
      if let ss = item.sameSite?.lowercased() {
        if ss == "lax" {
          props[.sameSitePolicy] = HTTPCookieStringPolicy.sameSiteLax
        } else if ss == "strict" {
          props[.sameSitePolicy] = HTTPCookieStringPolicy.sameSiteStrict
        }
      }
      if let cookie = HTTPCookie(properties: props) {
        result.append(cookie)
      }
    }
    return result
  }

  func saveCookies(uuid: String, cookies: [HTTPCookie]) {
    guard !cookies.isEmpty else {
      return
    }
    lock.lock()
    defer { lock.unlock() }
    var merged = loadCookiesLocked(uuid: uuid).filter { old in
      let oldDom = old.domain.lowercased()
      return !cookies.contains { inc in
        inc.name == old.name
          && inc.domain.lowercased() == oldDom
          && inc.path == old.path
      }
    }
    merged.append(contentsOf: cookies)
    try? saveCookiesLocked(uuid: uuid, cookies: merged)
  }

  private func saveCookiesLocked(uuid: String, cookies: [HTTPCookie]) throws {
    let now = Date().timeIntervalSince1970
    let items: [StoredCookie] = cookies.compactMap { cookie in
      if let exp = cookie.expiresDate, exp.timeIntervalSince1970 <= now {
        return nil
      }
      var sameSite: String? = nil
      if let ss = cookie.sameSitePolicy?.rawValue.lowercased(), ss == "lax" || ss == "strict" || ss == "none" {
        sameSite = ss
      }
      return StoredCookie(
        name: cookie.name,
        value: cookie.value,
        domain: cookie.domain.lowercased(),
        path: cookie.path.isEmpty ? "/" : cookie.path,
        secure: cookie.isSecure,
        httpOnly: cookie.isHTTPOnly,
        sameSite: sameSite,
        expiresAt: cookie.expiresDate?.timeIntervalSince1970
      )
    }
    try FileManager.default.createDirectory(at: baseDir, withIntermediateDirectories: true)
    let data = try JSONEncoder().encode(items)
    try data.write(to: fileUrl(for: uuid), options: .atomic)
  }

  func mergeAndSaveCookies(
    uuid: String,
    incoming: [HTTPCookie],
    replaceConflicts: [(String, String, String)],
    clearHosts: [String] = []
  ) throws {
    lock.lock()
    defer { lock.unlock() }
    var merged = loadCookiesLocked(uuid: uuid).filter { old in
      let oldName = old.name
      let oldDom = old.domain.lowercased()
      let cleanDom = oldDom.trimmingCharacters(in: CharacterSet(charactersIn: " ."))
      if !clearHosts.isEmpty && clearHosts.contains(where: {
        let ch = $0.trimmingCharacters(in: CharacterSet(charactersIn: " .")).lowercased()
        return !ch.isEmpty && (cleanDom == ch || cleanDom.hasSuffix("." + ch))
      }) {
        return false
      }
      if replaceConflicts.contains(where: { $0.0 == oldName && $0.1 == oldDom && $0.2 == old.path }) {
        return false
      }
      return !incoming.contains(where: {
        $0.name == oldName && $0.domain.lowercased() == oldDom && $0.path == old.path
      })
    }
    merged.append(contentsOf: incoming)
    try saveCookiesLocked(uuid: uuid, cookies: merged)
  }

  func deleteProfile(uuid: String) {
    lock.lock()
    defer { lock.unlock() }
    try? FileManager.default.removeItem(at: fileUrl(for: uuid))
  }
}

final class AccountSessionCoordinator {
  static let shared = AccountSessionCoordinator()

  private let lock = NSLock()
  private var eventChannel: Channel?
  private var latestSwitchSeq: UInt64 = 0
  private var activeSpec: MobileAccountSessionSpec?
  private weak var controllerRef: AccountWebViewController?

  private init() {}

  func setEventChannel(_ channel: Channel) {
    lock.lock()
    eventChannel = channel
    lock.unlock()
  }

  func attachController(_ vc: AccountWebViewController) {
    lock.lock()
    controllerRef = vc
    lock.unlock()
  }

  func detachController(_ vc: AccountWebViewController) {
    lock.lock()
    if controllerRef === vc {
      controllerRef = nil
    }
    lock.unlock()
  }

  func beginSession(_ spec: MobileAccountSessionSpec) -> AccountWebViewController? {
    lock.lock()
    defer { lock.unlock() }
    if spec.switchSeq < latestSwitchSeq {
      return nil
    }
    latestSwitchSeq = spec.switchSeq
    activeSpec = spec
    return controllerRef
  }

  func isCurrent(_ switchSeq: UInt64, _ viewInstanceId: UInt64) -> Bool {
    lock.lock()
    defer { lock.unlock() }
    guard let cur = activeSpec else { return false }
    return latestSwitchSeq == switchSeq
      && cur.switchSeq == switchSeq
      && cur.viewInstanceId == viewInstanceId
  }

  func isUuidActive(_ uuid: String) -> Bool {
    lock.lock()
    defer { lock.unlock() }
    return activeSpec?.uuid.lowercased() == uuid.lowercased()
  }

  func activeWebViewIfMatching(uuid: String) -> WKWebView? {
    lock.lock()
    let matched = activeSpec?.uuid.lowercased() == uuid.lowercased()
    let vc = matched ? controllerRef : nil
    lock.unlock()
    return vc?.currentMainWebView
  }

  func activeWebViewForSwitchSeq(_ switchSeq: UInt64) -> WKWebView? {
    lock.lock()
    let matched = latestSwitchSeq == switchSeq && activeSpec?.switchSeq == switchSeq
    let vc = matched ? controllerRef : nil
    lock.unlock()
    return vc?.currentMainWebView
  }

  func markCommittedAndReveal(_ switchSeq: UInt64, title: String) {
    lock.lock()
    let cur = activeSpec
    let vc = controllerRef
    let valid = cur != nil && latestSwitchSeq == switchSeq && cur?.switchSeq == switchSeq
    lock.unlock()
    guard valid, let spec = cur else { return }
    vc?.revealCommittedSession(switchSeq: spec.switchSeq, viewInstanceId: spec.viewInstanceId, title: title)
  }

  func invalidateAndClose(_ nextSeq: UInt64) -> AccountWebViewController? {
    lock.lock()
    defer { lock.unlock() }
    if nextSeq < latestSwitchSeq {
      return nil
    }
    latestSwitchSeq = nextSeq
    activeSpec = nil
    return controllerRef
  }

  func hostMatchesAllowed(_ url: URL?, allowedHosts: [String]) -> Bool {
    guard let url = url,
          let scheme = url.scheme?.lowercased(),
          scheme == "https",
          let host = url.host?.lowercased(),
          !host.isEmpty else {
      return false
    }
    if allowedHosts.contains("*") {
      return true
    }
    return allowedHosts.contains { allowed in
      let clean = allowed.lowercased()
      return host == clean || host.hasSuffix(".\(clean)")
    }
  }

  func isGoogleOAuthHost(_ url: URL?) -> Bool {
    guard let host = url?.host?.lowercased() else { return false }
    return host == "accounts.google.com" || host.hasSuffix(".accounts.google.com")
  }

  func isGoogleAuthSupportHost(_ url: URL?) -> Bool {
    guard let host = url?.host?.lowercased() else { return false }
    let hosts = [
      "accounts.google.com",
      "accounts.youtube.com",
      "myaccount.google.com",
      "consent.google.com",
      "oauth2.googleapis.com",
      "gds.google.com",
      "apis.google.com",
      "ssl.gstatic.com",
      "www.gstatic.com",
    ]
    return hosts.contains { target in
      host == target || host.hasSuffix(".\(target)")
    }
  }

  private func sendEvent(switchSeq: UInt64, viewInstanceId: UInt64, _ payload: JsonObject) {
    lock.lock()
    let valid = activeSpec != nil
      && latestSwitchSeq == switchSeq
      && activeSpec?.switchSeq == switchSeq
      && activeSpec?.viewInstanceId == viewInstanceId
    let ch = valid ? eventChannel : nil
    lock.unlock()
    ch?.send(.dictionary(payload))
  }

  func emitPageCommitVisible(spec: MobileAccountSessionSpec, url: String) {
    sendEvent(switchSeq: spec.switchSeq, viewInstanceId: spec.viewInstanceId, [
      "kind": "pageCommitVisible",
      "providerId": spec.providerId,
      "uuid": spec.uuid,
      "switchSeq": spec.switchSeq,
      "viewInstanceId": spec.viewInstanceId,
      "url": url,
    ])
  }

  func emitIdentityDetected(
    spec: MobileAccountSessionSpec,
    identity: String,
    avatarUrl: String?,
    quotaText: String?,
    quotaPercent: Int?,
    quotaDetailJson: String?
  ) {
    var payload: JsonObject = [
      "kind": "identityDetected",
      "providerId": spec.providerId,
      "uuid": spec.uuid,
      "switchSeq": spec.switchSeq,
      "viewInstanceId": spec.viewInstanceId,
      "identity": identity,
    ]
    if let avatarUrl = avatarUrl, !avatarUrl.isEmpty { payload["avatarUrl"] = avatarUrl }
    if let quotaText = quotaText, !quotaText.isEmpty { payload["quotaText"] = quotaText }
    if let quotaPercent = quotaPercent { payload["quotaPercent"] = quotaPercent }
    if let quotaDetailJson = quotaDetailJson, !quotaDetailJson.isEmpty {
      payload["quotaDetailJson"] = quotaDetailJson
    }
    sendEvent(switchSeq: spec.switchSeq, viewInstanceId: spec.viewInstanceId, payload)
  }

  func emitSessionLoggedOut(spec: MobileAccountSessionSpec) {
    sendEvent(switchSeq: spec.switchSeq, viewInstanceId: spec.viewInstanceId, [
      "kind": "sessionLoggedOut",
      "providerId": spec.providerId,
      "uuid": spec.uuid,
      "switchSeq": spec.switchSeq,
      "viewInstanceId": spec.viewInstanceId,
    ])
  }

  func emitSessionFailed(spec: MobileAccountSessionSpec, reason: String) {
    sendEvent(switchSeq: spec.switchSeq, viewInstanceId: spec.viewInstanceId, [
      "kind": "sessionFailed",
      "switchSeq": spec.switchSeq,
      "viewInstanceId": spec.viewInstanceId,
      "reason": reason,
    ])
  }

  func emitExternalAuthUnavailable(spec: MobileAccountSessionSpec, reason: String, url: String? = nil) {
    var payload: JsonObject = [
      "kind": "externalAuthUnavailable",
      "switchSeq": spec.switchSeq,
      "viewInstanceId": spec.viewInstanceId,
      "reason": reason,
    ]
    if let url = url, !url.isEmpty {
      payload["url"] = url
    }
    sendEvent(switchSeq: spec.switchSeq, viewInstanceId: spec.viewInstanceId, payload)
  }

  func emitActivityClosed(spec: MobileAccountSessionSpec) {
    lock.lock()
    if latestSwitchSeq == spec.switchSeq && activeSpec?.viewInstanceId == spec.viewInstanceId {
      activeSpec = nil
    }
    let ch = eventChannel
    lock.unlock()
    ch?.send(.dictionary([
      "kind": "activityClosed",
      "switchSeq": spec.switchSeq,
      "viewInstanceId": spec.viewInstanceId,
    ]))
  }

  func emitDesktopActionRequested(
    spec: MobileAccountSessionSpec,
    requestId: String,
    rawJson: String,
    approvedByUser: Bool
  ) {
    sendEvent(switchSeq: spec.switchSeq, viewInstanceId: spec.viewInstanceId, [
      "kind": "desktopActionRequested",
      "switchSeq": spec.switchSeq,
      "viewInstanceId": spec.viewInstanceId,
      "requestId": requestId,
      "rawJson": rawJson,
      "approvedByUser": approvedByUser,
    ])
  }
}

final class AccountWebViewController: UIViewController, WKNavigationDelegate, WKUIDelegate, WKScriptMessageHandler {
  private var currentSpec: MobileAccountSessionSpec
  private var committedSent = false
  private var consecutiveLoggedOutCount = 0
  private var capturedTypedIdentity: String = ""
  private var probeTimer: Timer?
  private var staleResetDone = false
  private var hasConfirmedAuth = false

  private let headerView = UIView()
  private let backButton = UIButton(type: .system)
  private let titleLabel = UILabel()
  private let reloadButton = UIButton(type: .system)
  private let spinner = UIActivityIndicatorView(style: .medium)
  private let contentContainer = UIView()

  private let popupContainer = UIView()
  private let popupHeader = UIView()
  private let popupDomainLabel = UILabel()
  private let popupCloseButton = UIButton(type: .system)
  private let popupWebSlot = UIView()

  private var mainWebView: WKWebView?
  private var popupWebView: WKWebView?
  private var popupCommitted = false
  private var pendingDismiss = false
  private var activeDownloads: [ObjectIdentifier: (download: AnyObject, file: URL?)] = [:]

  var currentMainWebView: WKWebView? { mainWebView }

  private static let safariUserAgent =
    "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1"

  init(initialSpec: MobileAccountSessionSpec) {
    self.currentSpec = initialSpec
    super.init(nibName: nil, bundle: nil)
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) {
    fatalError("init(coder:) has not been implemented")
  }

  override func viewDidLoad() {
    super.viewDidLoad()
    setupUI()
    bindSessionSpec(currentSpec)
  }

  override func viewDidAppear(_ animated: Bool) {
    super.viewDidAppear(animated)
    if pendingDismiss {
      pendingDismiss = false
      if presentingViewController != nil {
        dismiss(animated: true)
      }
    }
  }

  deinit {
    probeTimer?.invalidate()
    mainWebView?.configuration.userContentController.removeScriptMessageHandler(forName: "diehaoDesktop")
    cancelAllDownloads()
    AccountSessionCoordinator.shared.detachController(self)
  }

  private func dismissSafely() {
    if isBeingPresented || presentingViewController == nil {
      pendingDismiss = true
    } else {
      dismiss(animated: true)
    }
  }

  private func cancelAllDownloads() {
    let entries = activeDownloads.values
    activeDownloads.removeAll()
    for entry in entries {
      if #available(iOS 14.5, *), let wk = entry.download as? WKDownload {
        wk.delegate = nil
        wk.cancel(nil)
      }
      if let file = entry.file {
        try? FileManager.default.removeItem(at: file.deletingLastPathComponent())
      }
    }
  }

  private func setupUI() {
    view.backgroundColor = .systemBackground

    headerView.backgroundColor = .secondarySystemBackground
    headerView.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(headerView)

    let separator = UIView()
    separator.backgroundColor = .separator
    separator.translatesAutoresizingMaskIntoConstraints = false
    headerView.addSubview(separator)

    backButton.titleLabel?.font = .systemFont(ofSize: 15, weight: .medium)
    backButton.addTarget(self, action: #selector(handleBackTapped), for: .touchUpInside)
    backButton.translatesAutoresizingMaskIntoConstraints = false
    headerView.addSubview(backButton)

    titleLabel.font = .systemFont(ofSize: 15, weight: .semibold)
    titleLabel.textColor = .label
    titleLabel.textAlignment = .center
    titleLabel.lineBreakMode = .byTruncatingMiddle
    titleLabel.translatesAutoresizingMaskIntoConstraints = false
    headerView.addSubview(titleLabel)

    spinner.hidesWhenStopped = true
    spinner.translatesAutoresizingMaskIntoConstraints = false
    headerView.addSubview(spinner)

    reloadButton.titleLabel?.font = .systemFont(ofSize: 14, weight: .medium)
    reloadButton.addTarget(self, action: #selector(handleReloadTapped), for: .touchUpInside)
    reloadButton.translatesAutoresizingMaskIntoConstraints = false
    headerView.addSubview(reloadButton)

    contentContainer.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(contentContainer)

    popupContainer.isHidden = true
    popupContainer.backgroundColor = .systemBackground
    popupContainer.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(popupContainer)

    popupHeader.backgroundColor = .tertiarySystemBackground
    popupHeader.translatesAutoresizingMaskIntoConstraints = false
    popupContainer.addSubview(popupHeader)

    popupDomainLabel.font = .systemFont(ofSize: 13, weight: .medium)
    popupDomainLabel.textColor = .secondaryLabel
    popupDomainLabel.lineBreakMode = .byTruncatingMiddle
    popupDomainLabel.translatesAutoresizingMaskIntoConstraints = false
    popupHeader.addSubview(popupDomainLabel)

    popupCloseButton.titleLabel?.font = .systemFont(ofSize: 14, weight: .medium)
    popupCloseButton.addTarget(self, action: #selector(handleClosePopupTapped), for: .touchUpInside)
    popupCloseButton.translatesAutoresizingMaskIntoConstraints = false
    popupHeader.addSubview(popupCloseButton)

    popupWebSlot.translatesAutoresizingMaskIntoConstraints = false
    popupContainer.addSubview(popupWebSlot)

    NSLayoutConstraint.activate([
      headerView.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
      headerView.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      headerView.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      headerView.heightAnchor.constraint(equalToConstant: 46),

      separator.leadingAnchor.constraint(equalTo: headerView.leadingAnchor),
      separator.trailingAnchor.constraint(equalTo: headerView.trailingAnchor),
      separator.bottomAnchor.constraint(equalTo: headerView.bottomAnchor),
      separator.heightAnchor.constraint(equalToConstant: 0.5),

      backButton.leadingAnchor.constraint(equalTo: headerView.leadingAnchor, constant: 12),
      backButton.centerYAnchor.constraint(equalTo: headerView.centerYAnchor),

      reloadButton.trailingAnchor.constraint(equalTo: headerView.trailingAnchor, constant: -12),
      reloadButton.centerYAnchor.constraint(equalTo: headerView.centerYAnchor),

      spinner.trailingAnchor.constraint(equalTo: reloadButton.leadingAnchor, constant: -8),
      spinner.centerYAnchor.constraint(equalTo: headerView.centerYAnchor),

      titleLabel.leadingAnchor.constraint(greaterThanOrEqualTo: backButton.trailingAnchor, constant: 8),
      titleLabel.trailingAnchor.constraint(lessThanOrEqualTo: spinner.leadingAnchor, constant: -8),
      titleLabel.centerXAnchor.constraint(equalTo: headerView.centerXAnchor),
      titleLabel.centerYAnchor.constraint(equalTo: headerView.centerYAnchor),

      contentContainer.topAnchor.constraint(equalTo: headerView.bottomAnchor),
      contentContainer.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      contentContainer.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      contentContainer.bottomAnchor.constraint(equalTo: view.bottomAnchor),

      popupContainer.topAnchor.constraint(equalTo: headerView.bottomAnchor),
      popupContainer.leadingAnchor.constraint(equalTo: view.leadingAnchor),
      popupContainer.trailingAnchor.constraint(equalTo: view.trailingAnchor),
      popupContainer.bottomAnchor.constraint(equalTo: view.bottomAnchor),

      popupHeader.topAnchor.constraint(equalTo: popupContainer.topAnchor),
      popupHeader.leadingAnchor.constraint(equalTo: popupContainer.leadingAnchor),
      popupHeader.trailingAnchor.constraint(equalTo: popupContainer.trailingAnchor),
      popupHeader.heightAnchor.constraint(equalToConstant: 40),

      popupDomainLabel.leadingAnchor.constraint(equalTo: popupHeader.leadingAnchor, constant: 12),
      popupDomainLabel.centerYAnchor.constraint(equalTo: popupHeader.centerYAnchor),
      popupDomainLabel.trailingAnchor.constraint(lessThanOrEqualTo: popupCloseButton.leadingAnchor, constant: -8),

      popupCloseButton.trailingAnchor.constraint(equalTo: popupHeader.trailingAnchor, constant: -12),
      popupCloseButton.centerYAnchor.constraint(equalTo: popupHeader.centerYAnchor),

      popupWebSlot.topAnchor.constraint(equalTo: popupHeader.bottomAnchor),
      popupWebSlot.leadingAnchor.constraint(equalTo: popupContainer.leadingAnchor),
      popupWebSlot.trailingAnchor.constraint(equalTo: popupContainer.trailingAnchor),
      popupWebSlot.bottomAnchor.constraint(equalTo: popupContainer.bottomAnchor),
    ])
  }

  func bindSessionSpec(_ spec: MobileAccountSessionSpec) {
    if mainWebView != nil {
      persistLegacyCookiesIfNeeded()
    }
    currentSpec = spec
    committedSent = false
    consecutiveLoggedOutCount = 0
    capturedTypedIdentity = ""
    staleResetDone = false
    hasConfirmedAuth = false
    backButton.setTitle(AccountSessionLanguage.text("← 返回", "← Back"), for: .normal)
    reloadButton.setTitle(AccountSessionLanguage.text("刷新", "Refresh"), for: .normal)
    popupCloseButton.setTitle(AccountSessionLanguage.text("关闭弹窗", "Close"), for: .normal)
    titleLabel.text = AccountSessionLanguage.localizeTitle("\(spec.providerName) · \(spec.alias)")

    closePopupWebView()
    cancelAllDownloads()
    pendingDismiss = false
    probeTimer?.invalidate()
    mainWebView?.configuration.userContentController.removeScriptMessageHandler(forName: "diehaoDesktop")
    mainWebView?.removeFromSuperview()
    mainWebView = nil

    guard let uuid = UUID(uuidString: spec.uuid) else {
      AccountSessionCoordinator.shared.emitSessionFailed(
        spec: spec,
        reason: AccountSessionLanguage.text("iOS 多资料隔离初始化失败", "Failed to initialize iOS isolated profile")
      )
      dismissSafely()
      return
    }

    let dataStore: WKWebsiteDataStore
    if #available(iOS 17.0, *) {
      let persistentStore = WKWebsiteDataStore(forIdentifier: uuid)
      if let proxyRaw = spec.proxyUrl, !proxyRaw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
        guard let proxyCfg = Self.buildHttpConnectProxyConfig(raw: proxyRaw) else {
          AccountSessionCoordinator.shared.emitSessionFailed(
            spec: spec,
            reason: AccountSessionLanguage.text("iOS WebView 无法应用账号代理", "iOS WebView could not apply the account proxy")
          )
          dismissSafely()
          return
        }
        persistentStore.proxyConfigurations = [proxyCfg]
      } else {
        persistentStore.proxyConfigurations = []
      }
      dataStore = persistentStore
    } else {
      if let proxyRaw = spec.proxyUrl, !proxyRaw.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
        AccountSessionCoordinator.shared.emitSessionFailed(
          spec: spec,
          reason: AccountSessionLanguage.text("网页账号代理需要 iOS 17 或更新版本", "Web account proxies require iOS 17 or later")
        )
        dismissSafely()
        return
      }
      dataStore = WKWebsiteDataStore.nonPersistent()
    }

    let config = WKWebViewConfiguration()
    config.websiteDataStore = dataStore
    config.allowsInlineMediaPlayback = true
    config.preferences.javaScriptCanOpenWindowsAutomatically = true
    if #available(iOS 14.0, *) {
      config.defaultWebpagePreferences.allowsContentJavaScript = true
    } else {
      config.preferences.javaScriptEnabled = true
    }
    config.userContentController.add(WeakScriptMessageProxy(self), name: "diehaoDesktop")
    config.userContentController.addUserScript(
      WKUserScript(source: Self.hookInitScript, injectionTime: .atDocumentStart, forMainFrameOnly: true)
    )
    if let tzScript = spec.timezoneInitScript, !tzScript.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
      config.userContentController.addUserScript(
        WKUserScript(source: tzScript, injectionTime: .atDocumentStart, forMainFrameOnly: false)
      )
    }
    if let bridgeScript = spec.desktopBridgeScript, !bridgeScript.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
      config.userContentController.addUserScript(
        WKUserScript(source: bridgeScript, injectionTime: .atDocumentEnd, forMainFrameOnly: true)
      )
    }

    let wv = WKWebView(frame: .zero, configuration: config)
    wv.navigationDelegate = self
    wv.uiDelegate = self
    wv.allowsBackForwardNavigationGestures = true
    wv.customUserAgent = Self.safariUserAgent
    wv.translatesAutoresizingMaskIntoConstraints = false
    contentContainer.addSubview(wv)
    NSLayoutConstraint.activate([
      wv.topAnchor.constraint(equalTo: contentContainer.topAnchor),
      wv.leadingAnchor.constraint(equalTo: contentContainer.leadingAnchor),
      wv.trailingAnchor.constraint(equalTo: contentContainer.trailingAnchor),
      wv.bottomAnchor.constraint(equalTo: contentContainer.bottomAnchor),
    ])
    mainWebView = wv

    if let entryUrl = URL(string: spec.entryUrl) {
      spinner.startAnimating()
      if #available(iOS 17.0, *) {
        let uuid = spec.uuid
        let switchSeq = spec.switchSeq
        let viewInstanceId = spec.viewInstanceId
        dataStore.httpCookieStore.getAllCookies { [weak self, weak wv] existing in
          DispatchQueue.main.async {
            guard let self = self, let wv = wv, self.mainWebView === wv else { return }
            guard AccountSessionCoordinator.shared.isCurrent(switchSeq, viewInstanceId) else { return }
            let savedCookies = existing.isEmpty ? LegacyCookieVault.shared.loadCookies(uuid: uuid) : []
            if savedCookies.isEmpty {
              wv.load(URLRequest(url: entryUrl))
            } else {
              let group = DispatchGroup()
              for cookie in savedCookies {
                group.enter()
                dataStore.httpCookieStore.setCookie(cookie) {
                  group.leave()
                }
              }
              group.notify(queue: .main) { [weak self, weak wv] in
                guard let self = self, let wv = wv, self.mainWebView === wv else { return }
                guard AccountSessionCoordinator.shared.isCurrent(switchSeq, viewInstanceId) else { return }
                wv.load(URLRequest(url: entryUrl))
              }
            }
          }
        }
      } else {
        let savedCookies = LegacyCookieVault.shared.loadCookies(uuid: spec.uuid)
        if savedCookies.isEmpty {
          wv.load(URLRequest(url: entryUrl))
        } else {
          let group = DispatchGroup()
          for cookie in savedCookies {
            group.enter()
            dataStore.httpCookieStore.setCookie(cookie) {
              group.leave()
            }
          }
          group.notify(queue: .main) { [weak self, weak wv] in
            guard let self = self, let wv = wv, self.mainWebView === wv else { return }
            guard AccountSessionCoordinator.shared.isCurrent(spec.switchSeq, spec.viewInstanceId) else { return }
            wv.load(URLRequest(url: entryUrl))
          }
        }
      }
    }

    probeTimer = Timer.scheduledTimer(withTimeInterval: 1.1, repeats: true) { [weak self] _ in
      self?.runProbeTick()
    }
  }

  private func persistLegacyCookiesIfNeeded() {
    guard let cookieStore = mainWebView?.configuration.websiteDataStore.httpCookieStore else {
      return
    }
    let uuid = currentSpec.uuid
    cookieStore.getAllCookies { cookies in
      if !cookies.isEmpty {
        LegacyCookieVault.shared.saveCookies(uuid: uuid, cookies: cookies)
      }
    }
  }

  func revealCommittedSession(switchSeq: UInt64, viewInstanceId: UInt64, title: String) {
    guard currentSpec.switchSeq == switchSeq, currentSpec.viewInstanceId == viewInstanceId else {
      return
    }
    titleLabel.text = AccountSessionLanguage.localizeTitle(title)
  }

  func closeFromManager() {
    persistLegacyCookiesIfNeeded()
    probeTimer?.invalidate()
    probeTimer = nil
    closePopupWebView()
    cancelAllDownloads()
    mainWebView?.stopLoading()
    if presentingViewController != nil {
      dismiss(animated: true)
    }
  }

  private func isDesktopActionReadOnly(tool: String, args: [String: Any]?) -> Bool {
    switch tool.lowercased() {
    case "desktop_ui_tree", "desktop_screenshot", "desktop_browser":
      return true
    case "desktop_file":
      let action = (args?["action"] as? String ?? "read").lowercased()
      return action != "write"
    case "desktop_clipboard":
      let action = (args?["action"] as? String ?? "read").lowercased()
      return action == "read"
    default:
      return false
    }
  }

  private func parseDesktopActionBatch(_ rawJson: String) -> (allReadOnly: Bool, summary: String)? {
    guard let data = rawJson.trimmingCharacters(in: .whitespacesAndNewlines).data(using: .utf8),
          let parsed = try? JSONSerialization.jsonObject(with: data) else {
      return nil
    }
    let items: [[String: Any]]
    if let arr = parsed as? [[String: Any]] {
      items = arr
    } else if let obj = parsed as? [String: Any] {
      items = [obj]
    } else {
      return nil
    }
    guard !items.isEmpty, items.count <= 6 else { return nil }

    var allReadOnly = true
    var lines: [String] = []
    for item in items {
      let rawTool = (item["tool"] as? String) ?? (item["name"] as? String) ?? ""
      let tool = rawTool.trimmingCharacters(in: .whitespacesAndNewlines)
      guard !tool.isEmpty else { return nil }
      let args = (item["args"] as? [String: Any]) ?? (item["arguments"] as? [String: Any])
      if !isDesktopActionReadOnly(tool: tool, args: args) {
        allReadOnly = false
      }
      let target = ((item["target"] as? String) ?? (item["device"] as? String) ?? (item["host"] as? String) ?? "")
        .trimmingCharacters(in: .whitespacesAndNewlines)
      let detail: String
      switch tool.lowercased() {
      case "desktop_shell":
        detail = String(((args?["command"] as? String) ?? "").prefix(120))
      case "desktop_file", "desktop_send_file":
        detail = String(((args?["path"] as? String) ?? "").prefix(120))
      case "desktop_open":
        detail = String(((args?["target"] as? String) ?? "").prefix(120))
      default:
        detail = ""
      }
      let head = target.isEmpty ? tool : "\(tool) @ \(target)"
      lines.append(detail.isEmpty ? "• \(head)" : "• \(head): \(detail)")
    }
    return (allReadOnly, lines.joined(separator: "\n"))
  }

  private func notifyDesktopActionRejected(requestId: String) {
    let reqData = (try? JSONSerialization.data(withJSONObject: [requestId])) ?? Data("[\"\"]".utf8)
    let reqArrStr = String(data: reqData, encoding: .utf8) ?? "[\"\"]"
    let payload: [String: Any] = [
      "ok": false,
      "hostName": AccountSessionLanguage.text("本机", "Local"),
      "summaryText": AccountSessionLanguage.text("用户已拒绝在远程电脑执行该操作", "User declined remote desktop action"),
    ]
    let payloadData = (try? JSONSerialization.data(withJSONObject: payload)) ?? Data("{}".utf8)
    let payloadStr = String(data: payloadData, encoding: .utf8) ?? "{}"
    let js = "window.__diehaoOnDesktopResult && window.__diehaoOnDesktopResult((\(reqArrStr))[0], \(payloadStr));"
    mainWebView?.evaluateJavaScript(js, completionHandler: nil)
  }

  func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
    guard message.name == "diehaoDesktop" else { return }
    guard let bodyStr = message.body as? String,
          let data = bodyStr.data(using: .utf8),
          let dict = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
          let requestId = dict["requestId"] as? String,
          let rawJson = dict["rawJson"] as? String else {
      return
    }
    guard let parsed = parseDesktopActionBatch(rawJson) else {
      DispatchQueue.main.async { [weak self] in
        self?.notifyDesktopActionRejected(requestId: requestId)
      }
      return
    }
    let spec = currentSpec
    if parsed.allReadOnly {
      AccountSessionCoordinator.shared.emitDesktopActionRequested(
        spec: spec,
        requestId: requestId,
        rawJson: rawJson,
        approvedByUser: false
      )
      return
    }
    DispatchQueue.main.async { [weak self] in
      guard let self = self, self.viewIfLoaded?.window != nil else {
        self?.notifyDesktopActionRejected(requestId: requestId)
        return
      }
      let alert = UIAlertController(
        title: AccountSessionLanguage.text("确认远程执行电脑操作", "Confirm Remote Desktop Action"),
        message: parsed.summary,
        preferredStyle: .alert
      )
      alert.addAction(UIAlertAction(
        title: AccountSessionLanguage.text("拒绝", "Deny"),
        style: .cancel
      ) { [weak self] _ in
        self?.notifyDesktopActionRejected(requestId: requestId)
      })
      alert.addAction(UIAlertAction(
        title: AccountSessionLanguage.text("允许执行", "Allow"),
        style: .destructive
      ) { _ in
        AccountSessionCoordinator.shared.emitDesktopActionRequested(
          spec: spec,
          requestId: requestId,
          rawJson: rawJson,
          approvedByUser: true
        )
      })
      self.present(alert, animated: true)
    }
  }

  @objc private func handleBackTapped() {
    if !popupContainer.isHidden {
      closePopupWebView()
      return
    }
    persistLegacyCookiesIfNeeded()
    probeTimer?.invalidate()
    probeTimer = nil
    cancelAllDownloads()
    let spec = currentSpec
    AccountSessionCoordinator.shared.emitActivityClosed(spec: spec)
    dismiss(animated: true)
  }

  @objc private func handleReloadTapped() {
    if let popup = popupWebView, !popupContainer.isHidden {
      popup.reload()
    } else {
      mainWebView?.reload()
    }
  }

  @objc private func handleClosePopupTapped() {
    closePopupWebView()
  }

  private func closePopupWebView() {
    popupWebView?.stopLoading()
    popupWebView?.removeFromSuperview()
    popupWebView = nil
    popupCommitted = false
    popupContainer.isHidden = true
  }

  private func safeFrameRequestUrl(_ frame: WKFrameInfo?) -> URL? {
    guard let frameObj = frame as NSObject? else { return nil }
    guard let rawReq = frameObj.value(forKey: "request") else { return nil }
    if let urlReq = rawReq as? URLRequest {
      return urlReq.url
    }
    if let nsReq = rawReq as? NSURLRequest {
      return nsReq.url
    }
    return nil
  }

  func webView(
    _ webView: WKWebView,
    decidePolicyFor navigationAction: WKNavigationAction,
    decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
  ) {
    guard let url = navigationAction.request.url else {
      decisionHandler(.allow)
      return
    }
    let scheme = url.scheme?.lowercased() ?? ""
    let targetIsAllowed = AccountSessionCoordinator.shared.hostMatchesAllowed(url, allowedHosts: currentSpec.allowedHosts)
    let resolveSourceIsAllowed: () -> Bool = { [weak self, weak webView] in
      guard let self else { return false }
      let sourceFrame = (navigationAction as NSObject).value(forKey: "sourceFrame") as? WKFrameInfo
      let sourceUrl = self.safeFrameRequestUrl(sourceFrame)
      let isPopupInitialFromAllowed = webView === self.popupWebView
        && !self.popupCommitted
        && (sourceUrl == nil || sourceUrl?.absoluteString == "about:blank")
        && AccountSessionCoordinator.shared.hostMatchesAllowed(self.mainWebView?.url, allowedHosts: self.currentSpec.allowedHosts)
      return isPopupInitialFromAllowed || AccountSessionCoordinator.shared.hostMatchesAllowed(
        sourceUrl, allowedHosts: self.currentSpec.allowedHosts
      )
    }
    if #available(iOS 14.5, *), navigationAction.shouldPerformDownload,
       (scheme == "https" || scheme == "blob" || scheme == "data"),
       targetIsAllowed || resolveSourceIsAllowed() {
      decisionHandler(.download)
      return
    }
    let abs = url.absoluteString
    if abs == "about:blank" || abs.hasPrefix("about:srcdoc") || abs.hasPrefix("blob:null/") || abs.hasPrefix("blob:https://") {
      decisionHandler(.allow)
      return
    }
    let isMainFrame = navigationAction.targetFrame?.isMainFrame ?? true
    if !isMainFrame {
      let policy: WKNavigationActionPolicy =
        (scheme == "https" || scheme == "http" || scheme == "about" || scheme == "blob" || scheme == "data") ? .allow : .cancel
      decisionHandler(policy)
      return
    }
    if scheme != "https" {
      if webView === popupWebView && !popupCommitted {
        closePopupWebView()
      }
      decisionHandler(.cancel)
      return
    }
    if AccountSessionCoordinator.shared.isGoogleOAuthHost(url) && !currentSpec.allowedHosts.contains("*") {
      if currentSpec.providerId != "muse" {
        if webView === popupWebView {
          closePopupWebView()
        }
        AccountSessionCoordinator.shared.emitExternalAuthUnavailable(
          spec: currentSpec,
          reason: AccountSessionLanguage.text(
            "iOS 内置窗口暂不支持 Google OAuth，请使用 Chrome 登录后导入 Cookie",
            "Google OAuth is unavailable in embedded iOS WebView. Sign in via Chrome and import cookies."
          ),
          url: url.absoluteString
        )
        decisionHandler(.cancel)
        return
      }
    }
    if targetIsAllowed
      || (currentSpec.providerId == "muse" && AccountSessionCoordinator.shared.isGoogleAuthSupportHost(url)) {
      if webView === popupWebView, let host = url.host {
        popupDomainLabel.text = "🔒 \(host)"
      }
      decisionHandler(.allow)
      return
    }
    if navigationAction.request.httpMethod == "GET",
       (navigationAction.navigationType == .linkActivated || navigationAction.navigationType == .other),
       resolveSourceIsAllowed() {
      decisionHandler(.allow)
      return
    }
    if webView === popupWebView && !popupCommitted {
      closePopupWebView()
    }
    decisionHandler(.cancel)
  }

  func webView(
    _ webView: WKWebView,
    decidePolicyFor navigationResponse: WKNavigationResponse,
    decisionHandler: @escaping (WKNavigationResponsePolicy) -> Void
  ) {
    let response = navigationResponse.response
    let http = response as? HTTPURLResponse
    let disposition = http?.value(forHTTPHeaderField: "Content-Disposition")?
      .split(separator: ";", maxSplits: 1).first?.trimmingCharacters(in: .whitespacesAndNewlines)
    let isAttachment = disposition?.caseInsensitiveCompare("attachment") == .orderedSame
    let targetIsAllowed = AccountSessionCoordinator.shared.hostMatchesAllowed(
      response.url, allowedHosts: currentSpec.allowedHosts
    )
    let pageIsAllowed = AccountSessionCoordinator.shared.hostMatchesAllowed(
      webView.url, allowedHosts: currentSpec.allowedHosts
    )
    let isGoogleAuthSupport =
      currentSpec.providerId == "muse" && AccountSessionCoordinator.shared.isGoogleAuthSupportHost(response.url)
    let mime = response.mimeType?.lowercased() ?? ""
    let isHtmlMime = mime == "text/html" || mime == "application/xhtml+xml"
    let externalNonHtml = navigationResponse.isForMainFrame && !targetIsAllowed && !isGoogleAuthSupport && !mime.isEmpty && !isHtmlMime
    let isDownload = navigationResponse.isForMainFrame
      ? (isAttachment || !navigationResponse.canShowMIMEType || externalNonHtml)
      : (isAttachment && (targetIsAllowed || pageIsAllowed))
    let scheme = response.url?.scheme?.lowercased() ?? ""
    if #available(iOS 14.5, *), isDownload, (200..<300).contains(http?.statusCode ?? 200),
       (scheme == "https" || scheme == "blob" || scheme == "data") {
      decisionHandler(.download)
    } else if navigationResponse.isForMainFrame, scheme == "https",
              !targetIsAllowed,
              !isGoogleAuthSupport {
      if webView === popupWebView && !popupCommitted {
        closePopupWebView()
      }
      decisionHandler(.cancel)
    } else {
      decisionHandler(.allow)
    }
  }

  func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) {
    if webView === popupWebView {
      popupCommitted = true
      popupContainer.isHidden = false
      return
    }
    guard webView === mainWebView else { return }
    guard let url = webView.url, url.absoluteString != "about:blank" else { return }
    if !committedSent && AccountSessionCoordinator.shared.hostMatchesAllowed(url, allowedHosts: currentSpec.allowedHosts) {
      committedSent = true
      AccountSessionCoordinator.shared.emitPageCommitVisible(spec: currentSpec, url: url.absoluteString)
    }
  }

  func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
    if webView === mainWebView {
      spinner.stopAnimating()
      persistLegacyCookiesIfNeeded()
      runProbeTick()
    }
    if currentSpec.providerId == "muse", AccountSessionCoordinator.shared.isGoogleOAuthHost(webView.url) {
      let checkJs = "(() => { const t = (document.body?.innerText || '').toLowerCase(); return t.includes('disallowed_useragent') || t.includes('403. that’s an error') || t.includes(\"403. that's an error\"); })()"
      webView.evaluateJavaScript(checkJs) { [weak self] result, _ in
        guard let self = self, (result as? Bool) == true else { return }
        DispatchQueue.main.async {
          if webView === self.popupWebView {
            self.closePopupWebView()
          }
          AccountSessionCoordinator.shared.emitExternalAuthUnavailable(
            spec: self.currentSpec,
            reason: AccountSessionLanguage.text(
              "Google 安全策略禁止内置页授权，请改用邮箱/验证码登录，或在电脑端登录后同步登录态",
              "Google blocks embedded WebView sign-in. Use email/code login or sync your session from desktop."
            ),
            url: nil
          )
        }
      }
    }
  }

  func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
    handleLoadError(webView, error: error)
  }

  func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
    handleLoadError(webView, error: error)
  }

  private func handleLoadError(_ webView: WKWebView, error: Error) {
    let nsErr = error as NSError
    if webView === popupWebView {
      if nsErr.domain == NSURLErrorDomain && nsErr.code == NSURLErrorCancelled {
        return
      }
      if nsErr.domain == "WebKitErrorDomain" && nsErr.code == 102 {
        return
      }
      if !popupCommitted {
        closePopupWebView()
      }
      return
    }
    guard webView === mainWebView else { return }
    spinner.stopAnimating()
    if nsErr.domain == NSURLErrorDomain && nsErr.code == NSURLErrorCancelled {
      return
    }
    if nsErr.domain == "WebKitErrorDomain" && nsErr.code == 102 {
      return
    }
    if !committedSent {
      AccountSessionCoordinator.shared.emitSessionFailed(
        spec: currentSpec,
        reason: AccountSessionLanguage.text(
          "页面加载失败: \(nsErr.localizedDescription)",
          "Page load failed: \(nsErr.localizedDescription)"
        )
      )
    }
  }

  private func showDownloadMessage(title: String, message: String) {
    guard viewIfLoaded?.window != nil, !isBeingDismissed, presentedViewController == nil else { return }
    let alert = UIAlertController(title: title, message: message, preferredStyle: .alert)
    alert.addAction(UIAlertAction(title: AccountSessionLanguage.text("确定", "OK"), style: .default))
    present(alert, animated: true)
  }

  private func showDownloadFailure(_ error: Error) {
    showDownloadMessage(
      title: AccountSessionLanguage.text("下载失败", "Download failed"),
      message: error.localizedDescription
    )
  }

  func webView(
    _ webView: WKWebView,
    createWebViewWith configuration: WKWebViewConfiguration,
    for navigationAction: WKNavigationAction,
    windowFeatures: WKWindowFeatures
  ) -> WKWebView? {
    if let target = navigationAction.request.url,
       AccountSessionCoordinator.shared.isGoogleOAuthHost(target),
       !currentSpec.allowedHosts.contains("*"),
       currentSpec.providerId != "muse" {
      AccountSessionCoordinator.shared.emitExternalAuthUnavailable(
        spec: currentSpec,
        reason: AccountSessionLanguage.text(
          "iOS 内置窗口暂不支持 Google OAuth，请使用 Chrome 登录后导入 Cookie",
          "Google OAuth is unavailable in embedded iOS WebView. Sign in via Chrome and import cookies."
        ),
        url: target.absoluteString
      )
      return nil
    }
    closePopupWebView()
    configuration.userContentController.addUserScript(
      WKUserScript(source: Self.hookInitScript, injectionTime: .atDocumentStart, forMainFrameOnly: true)
    )
    if let tzScript = currentSpec.timezoneInitScript, !tzScript.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
      configuration.userContentController.addUserScript(
        WKUserScript(source: tzScript, injectionTime: .atDocumentStart, forMainFrameOnly: false)
      )
    }
    let popup = WKWebView(frame: .zero, configuration: configuration)
    popup.navigationDelegate = self
    popup.uiDelegate = self
    popup.customUserAgent = Self.safariUserAgent
    popup.translatesAutoresizingMaskIntoConstraints = false
    popupWebSlot.addSubview(popup)
    NSLayoutConstraint.activate([
      popup.topAnchor.constraint(equalTo: popupWebSlot.topAnchor),
      popup.leadingAnchor.constraint(equalTo: popupWebSlot.leadingAnchor),
      popup.trailingAnchor.constraint(equalTo: popupWebSlot.trailingAnchor),
      popup.bottomAnchor.constraint(equalTo: popupWebSlot.bottomAnchor),
    ])
    popupWebView = popup
    popupCommitted = false
    popupDomainLabel.text = navigationAction.request.url?.host.map { "🔒 \($0)" }
      ?? AccountSessionLanguage.text("登录窗口", "Sign-in window")
    return popup
  }

  func webViewDidClose(_ webView: WKWebView) {
    if webView === popupWebView {
      closePopupWebView()
    }
  }

  @available(iOS 15.0, *)
  func webView(
    _ webView: WKWebView,
    requestMediaCapturePermissionFor origin: WKSecurityOrigin,
    initiatedByFrame frame: WKFrameInfo,
    type: WKMediaCaptureType,
    decisionHandler: @escaping (WKPermissionDecision) -> Void
  ) {
    let url = URL(string: "https://\(origin.host)")
    if AccountSessionCoordinator.shared.hostMatchesAllowed(url, allowedHosts: currentSpec.allowedHosts) {
      decisionHandler(.prompt)
    } else {
      decisionHandler(.deny)
    }
  }

  private func runProbeTick() {
    let spec = currentSpec
    guard AccountSessionCoordinator.shared.isCurrent(spec.switchSeq, spec.viewInstanceId) else {
      return
    }
    if let popup = popupWebView, !popupContainer.isHidden {
      popup.evaluateJavaScript(Self.identityProbeJs) { [weak self] result, _ in
        guard let self = self,
              let jsonStr = result as? String,
              let data = jsonStr.data(using: .utf8),
              let dict = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
          return
        }
        let email = (dict["email"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let typed = (dict["typed"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        if !email.isEmpty {
          self.capturedTypedIdentity = email
        } else if !typed.isEmpty {
          self.capturedTypedIdentity = typed
        }
      }
    }

    mainWebView?.evaluateJavaScript(Self.identityProbeJs) { [weak self] result, _ in
      guard let self = self else { return }
      guard AccountSessionCoordinator.shared.isCurrent(spec.switchSeq, spec.viewInstanceId),
            let jsonStr = result as? String,
            let data = jsonStr.data(using: .utf8),
            let dict = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
        return
      }
      let typed = (dict["typed"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
      if !typed.isEmpty {
        self.capturedTypedIdentity = typed
      }
      let isAuth = (dict["auth"] as? Bool) ?? false
      let loggedOut = (dict["loggedOut"] as? Bool) ?? false
      let stale = (dict["staleSession"] as? Bool) ?? false

      if isAuth {
        self.hasConfirmedAuth = true
        self.consecutiveLoggedOutCount = 0
        self.staleResetDone = false
        self.persistLegacyCookiesIfNeeded()
        let email = (dict["email"] as? String ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        let resolvedId = !email.isEmpty ? email : self.capturedTypedIdentity
        let avatar = dict["avatar"] as? String
        let quotaText = dict["quotaText"] as? String
        let quotaPct = (dict["quotaPct"] as? NSNumber)?.intValue
        var detailJson: String? = nil
        if let detailObj = dict["quotaDetail"], !(detailObj is NSNull),
           let detailData = try? JSONSerialization.data(withJSONObject: detailObj),
           let str = String(data: detailData, encoding: .utf8) {
          detailJson = str
        }
        AccountSessionCoordinator.shared.emitIdentityDetected(
          spec: spec,
          identity: resolvedId,
          avatarUrl: avatar,
          quotaText: quotaText,
          quotaPercent: quotaPct,
          quotaDetailJson: detailJson
        )
      } else if loggedOut {
        self.consecutiveLoggedOutCount += 1
        if self.consecutiveLoggedOutCount >= 2 {
          AccountSessionCoordinator.shared.emitSessionLoggedOut(spec: spec)
          if stale && !self.staleResetDone && self.hasConfirmedAuth && self.capturedTypedIdentity.isEmpty {
            self.staleResetDone = true
            if spec.providerId == "muse", let logoutUrl = URL(string: "https://muse.ai/api/logout") {
              self.mainWebView?.load(URLRequest(url: logoutUrl))
            } else if spec.providerId == "hark", let loginUrl = URL(string: "https://app.hark.com/login") {
              self.mainWebView?.load(URLRequest(url: loginUrl))
            } else if spec.providerId == "cue", let loginUrl = URL(string: "https://cue.im/login?from=desktop&type=signIn&desktopAgents=1&redirectUrl=https%3A%2F%2Fcue.im%2Flogin-success%3FdesktopAgents%3D1%26agentsScheme%3Dcue") {
              self.mainWebView?.load(URLRequest(url: loginUrl))
            }
          }
          self.hasConfirmedAuth = false
        }
      }
    }
  }

  @available(iOS 17.0, *)
  private static func buildHttpConnectProxyConfig(raw: String) -> ProxyConfiguration? {
    let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
    guard let url = URL(string: trimmed),
          url.scheme?.lowercased() == "http",
          let host = url.host,
          !host.isEmpty else {
      return nil
    }
    guard let portVal = UInt16(exactly: url.port ?? 80), portVal > 0,
          let nwPort = NWEndpoint.Port(rawValue: portVal) else {
      return nil
    }
    let endpoint = NWEndpoint.hostPort(host: NWEndpoint.Host(host), port: nwPort)
    var cfg = ProxyConfiguration(httpCONNECTProxy: endpoint)
    cfg.allowFailover = false
    return cfg
  }

  private static let hookInitScript = #"""
(() => {
  try {
    if (location.protocol !== 'https:') return;
    if (window !== window.top) return;
    if (window.__maamNetHooked) return;
    window.__maamNetHooked = true;
    const initHost = (location.hostname || '').toLowerCase();
    const isPrimaryHost = initHost === 'muse.ai' || initHost.endsWith('.muse.ai') || initHost === 'app.hark.com' || initHost.endsWith('.hark.com') || initHost === 'cue.im' || initHost.endsWith('.cue.im') || initHost === 'manus.im' || initHost.endsWith('.manus.im') || initHost === 'doubao.com' || initHost.endsWith('.doubao.com');
    const authCheck = window.__maamAuthCheck || { status: 'unknown', checkedAt: 0, inflight: false };
    window.__maamAuthCheck = authCheck;
    const markAuthInvalid = () => {
      authCheck.status = 'invalid';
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
      authCheck.checkedAt = Date.now();
    };
    const setQuota = (text, pct) => {
      if (!text) return;
      const cleanPct = typeof pct === 'number' && Number.isFinite(pct) ? Math.max(0, Math.min(100, Math.round(pct))) : null;
      const obj = { text: String(text).slice(0, 48), pct: cleanPct };
      window.__maamQuota = obj;
      try { localStorage.setItem('__maam_cached_quota__', JSON.stringify(obj)); } catch (_) {}
    };
    const saveDetail = (detail) => {
      if (!detail || !detail.planLabel) return;
      window.__maamQuotaDetail = detail;
      try { localStorage.setItem('__maam_cached_quota_detail_v2__', JSON.stringify(detail)); } catch (_) {}
      const rem = typeof detail.planUsedPercent === 'number' ? Math.max(0, Math.min(100, 100 - detail.planUsedPercent)) : null;
      setQuota(detail.planValue || detail.planLabel, rem);
    };
    const formatHarkReset = (iso) => {
      if (!iso || typeof iso !== 'string') return null;
      const d = new Date(iso);
      if (Number.isNaN(d.getTime())) return null;
      const pad = (n) => String(n).padStart(2, '0');
      const hhmm = pad(d.getHours()) + ':' + pad(d.getMinutes());
      const now = new Date();
      const diffDays = Math.round((new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime() - new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()) / 86400000);
      if (diffDays === 0) return '今天 ' + hhmm + ' 重置';
      if (diffDays === 1) return '明天 ' + hhmm + ' 重置';
      return (d.getMonth() + 1) + '月' + d.getDate() + '日 ' + hhmm + ' 重置';
    };
    const mapHarkSub = (node) => {
      if (!(location.hostname || '').toLowerCase().endsWith('hark.com')) return null;
      if (!node || typeof node !== 'object') return null;
      const meters = (node.meters && typeof node.meters === 'object' ? (node.meters.harkTokens || node.meters) : null)
        || (node.harkTokens && typeof node.harkTokens === 'object' ? node.harkTokens : null)
        || (('dailyLimit' in node || 'poolLimit' in node) ? node : null);
      if (meters && typeof meters === 'object' && (typeof meters.dailyLimit === 'number' || typeof meters.poolLimit === 'number')) {
        const rawPlan = (node.plan && node.plan.name) || node.planName || (typeof node.plan === 'string' ? node.plan : '') || '';
        const shortPlan = String(rawPlan).replace(/^hark\s+/i, '').trim();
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
            extraLabel: null, extraValue: null, extraSubtext: null, extraUsedPercent: null
          };
        }
      }
      return null;
    };
    const mapSub = (node) => {
      if (!node || typeof node !== 'object') return null;
      const harkRes = mapHarkSub(node);
      if (harkRes) return harkRes;
      const s = (node.subscription && typeof node.subscription === 'object' && node.subscription.usage) ? node.subscription : node;
      const u = s.usage;
      if (!u || typeof u !== 'object') return null;
      if (!('state' in u) && !('percentUsed' in u) && !('percent_used' in u) && !('quotaStatus' in u) && !('quota_status' in u)) return null;
      const subType = s.subscriptionType || s.subscription_type || '';
      const tierName = (s.tier && typeof s.tier.name === 'string' && s.tier.name.trim()) || '';
      const planLabel = (typeof s.usageRowLabel === 'string' && s.usageRowLabel.trim()) || (typeof s.usage_row_label === 'string' && s.usage_row_label.trim()) || tierName || (subType === 'PAID' ? '订阅版' : subType === 'FREE' ? '免费版' : '基础额度');
      const rawPct = typeof u.percentUsed === 'number' ? u.percentUsed : u.percent_used;
      const qStatus = u.quotaStatus || u.quota_status || '';
      let planUsedPercent = null;
      if (u.state !== 'UNLIMITED' && typeof rawPct === 'number' && Number.isFinite(rawPct)) {
        planUsedPercent = Math.max(0, Math.min(100, Math.round(rawPct)));
      } else if (qStatus === 'DEPLETED') {
        planUsedPercent = 100;
      }
      const rawVal = (typeof s.usageRowValueLabel === 'string' && s.usageRowValueLabel.trim()) || (typeof s.usage_row_value_label === 'string' && s.usage_row_value_label.trim()) || '';
      const planValue = rawVal || (u.state === 'UNLIMITED' ? '无限额度' : planUsedPercent !== null ? ('已使用 ' + planUsedPercent + '%') : qStatus === 'DEPLETED' ? '已用尽' : '额度充足');
      let planSubtext = (typeof s.statusSubtitle === 'string' && s.statusSubtitle.trim()) || (typeof s.status_subtitle === 'string' && s.status_subtitle.trim()) || null;
      const topupVal = (typeof s.topupRowValueLabel === 'string' && s.topupRowValueLabel.trim()) || (typeof s.topup_row_value_label === 'string' && s.topup_row_value_label.trim()) || '';
      const topupBal = typeof s.topupBalance === 'number' ? s.topupBalance : s.topup_balance;
      const topupTot = typeof s.topupTotal === 'number' ? s.topupTotal : s.topup_total;
      let extraLabel = null, extraValue = null, extraSubtext = null, extraUsedPercent = null;
      if (topupVal || (typeof topupTot === 'number' && topupTot > 0)) {
        extraLabel = (typeof s.topupRowLabel === 'string' && s.topupRowLabel.trim()) || '额外的使用额度';
        if (typeof topupTot === 'number' && topupTot > 0 && typeof topupBal === 'number') {
          extraUsedPercent = Math.max(0, Math.min(100, Math.round(((topupTot - topupBal) / topupTot) * 100)));
        }
        extraValue = topupVal || (extraUsedPercent !== null ? ('已使用 ' + extraUsedPercent + '%') : null);
        extraSubtext = '从不过期';
      }
      return { planLabel, planValue, planSubtext, planUsedPercent, extraLabel, extraValue, extraSubtext, extraUsedPercent };
    };
    const BAD_EMAIL_RE = /^(?:support|privacy|help|legal|press|noreply|no-reply|info|security|contact|abuse|feedback|sales|terms|hello|team|admin)@/i;
    const EMAIL_STRICT_RE = /^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$/;
    const recordEmail = (raw) => {
      if (typeof raw !== 'string') return;
      const clean = raw.trim().toLowerCase();
      if (EMAIL_STRICT_RE.test(clean) && !BAD_EMAIL_RE.test(clean) && !clean.endsWith('@example.com')) {
        window.__maamApiEmail = clean;
      }
    };
    const inspectNode = (node, depth, skipSub) => {
      if (!node || typeof node !== 'object' || depth > 8) return;
      if (Array.isArray(node)) {
        for (let i = 0; i < node.length && i < 20; i++) inspectNode(node[i], depth + 1, skipSub);
        return;
      }
      for (const ek of ['email', 'user_email', 'userEmail', 'contact_email', 'primary_email']) {
        if (typeof node[ek] === 'string' && node[ek].includes('@')) recordEmail(node[ek]);
      }
      let nextSkip = Boolean(skipSub);
      if (!nextSkip) {
        const mapped = mapSub(node);
        if (mapped) { saveDetail(mapped); nextSkip = true; }
      }
      const keys = Object.keys(node);
      for (let i = 0; i < keys.length && i < 32; i++) {
        const v = node[keys[i]];
        if (v && typeof v === 'object') inspectNode(v, depth + 1, nextSkip);
      }
    };
    const inspectText = (txt) => {
      if (typeof txt !== 'string' || txt.length < 2 || txt.length > 400000) return;
      if (!/percent_used|percentUsed|quota_status|quotaStatus|usage_row_value_label|usageRowValueLabel|email|credits|billing|subscription|harkTokens|dailyLimit|poolLimit|meters/i.test(txt)) return;
      try { inspectNode(JSON.parse(txt), 0, false); return; } catch (_) {}
      const lines = txt.split('\n');
      for (let i = 0; i < lines.length && i < 200; i++) {
        const idx = lines[i].indexOf(':');
        if (idx > 0 && idx < 12) {
          const rest = lines[i].slice(idx + 1).trim();
          if (rest.startsWith('{') || rest.startsWith('[')) {
            try { inspectNode(JSON.parse(rest), 0, false); } catch (_) {}
          }
        }
      }
    };
    const origFetch = window.fetch;
    if (isPrimaryHost && typeof origFetch === 'function') {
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
            const parsedUrl = new URL(reqUrl || '', location.origin);
            const path = (parsedUrl.origin === location.origin || parsedUrl.hostname === 'api.manus.im') ? parsedUrl.pathname : '';
            if (res.status === 401 && (path.startsWith('/api/') || parsedUrl.hostname === 'api.manus.im')) {
              if (initHost.endsWith('muse.ai') && path !== '/api/auth/check' && path !== '/api/client-version') {
                if (typeof window.__maamVerifySession === 'function') window.__maamVerifySession(true);
              } else {
                markAuthInvalid();
              }
            } else if (res.ok && (path === '/api/client-version' || path === '/api/auth/check' || path === '/api/profile' || path === '/api/billing/summary' || path === '/user.v1.UserService/UserInfo' || path.startsWith('/agents.v1.AgentsService/') || path.startsWith('/api/chat'))) markAuthOk();
            const ct = (res.headers && res.headers.get('content-type')) || '';
            const contentLen = parseInt((res.headers && res.headers.get('content-length')) || '0', 10) || 0;
            const skipBodyClone = !path || isUploadReq || res.bodyUsed || contentLen > 1048576 || UPLOAD_PATH_RE.test(path);
            if (!skipBodyClone && !ct.includes('event-stream') && !ct.includes('ndjson') && !ct.includes('stream') && (ct.includes('json') || ct.includes('text'))) {
              res.clone().text().then(inspectText).catch(() => {});
            }
          } catch (_) {}
        }).catch(() => {});
        return p;
      };
    }
    window.__maamVerifySession = async (force) => {
      if (authCheck.inflight || typeof origFetch !== 'function') return;
      const now = Date.now();
      if (!force && authCheck.checkedAt && now - authCheck.checkedAt < 12000) return;
      authCheck.inflight = true;
      try {
        if (initHost.endsWith('muse.ai')) {
          const r1 = await origFetch.call(window, '/api/client-version', { credentials: 'same-origin', cache: 'no-store' });
          if (r1 && r1.status === 401) { markAuthInvalid(); return; }
          if (r1 && r1.ok) {
            const r2 = await origFetch.call(window, '/api/auth/check', { method: 'POST', credentials: 'include', cache: 'no-store' });
            if (r2 && (r2.status === 401 || r2.status === 403)) { markAuthInvalid(); return; }
            if (r2 && r2.ok) { markAuthOk(); return; }
          }
        } else if (initHost.endsWith('hark.com')) {
          const r = await origFetch.call(window, '/api/profile', { credentials: 'include', cache: 'no-store' });
          if (r && r.status === 401) { markAuthInvalid(); return; }
          if (r && r.ok) { r.clone().text().then(inspectText).catch(() => {}); markAuthOk(); return; }
        } else if (initHost === 'cue.im' || initHost.endsWith('.cue.im') || initHost === 'manus.im' || initHost.endsWith('.manus.im')) {
          const mTok = (document.cookie || '').match(/(?:^|;\s*)(?:cue_session_id|session_id)=([^;]+)/);
          const tok = mTok ? decodeURIComponent(mTok[1]).trim() : '';
          if (!tok) { markAuthInvalid(); return; }
          const r = await origFetch.call(window, 'https://api.manus.im/user.v1.UserService/UserInfo', {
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
          if (r && (r.status === 401 || r.status === 403)) { markAuthInvalid(); return; }
          if (r && r.ok) {
            const j = await r.json().catch(() => null);
            if (j && j.userId) {
              if (typeof j.email === 'string' && j.email.includes('@')) window.__maamApiEmail = j.email.trim().toLowerCase();
              markAuthOk();
              return;
            }
            markAuthInvalid();
            return;
          }
        } else if (initHost === 'doubao.com' || initHost.endsWith('.doubao.com')) {
          const r = await origFetch.call(window, 'https://www.doubao.com/passport/account/info/v2/?aid=1068172', { credentials: 'include', cache: 'no-store' });
          if (r && (r.status === 401 || r.status === 403)) { markAuthInvalid(); return; }
          if (r && r.ok) {
            const j = await r.json().catch(() => null);
            const uid = j && j.data && j.data.user_id_str ? String(j.data.user_id_str).trim() : '';
            if (j && j.message === 'success' && uid) {
              const nm = String(j.data.screen_name || j.data.name || j.data.mobile || '').trim();
              if (nm) window.__maamApiEmail = nm;
              markAuthOk();
              return;
            }
            markAuthInvalid();
            return;
          }
        }
        authCheck.checkedAt = Date.now();
      } catch (_) { authCheck.checkedAt = Date.now(); } finally { authCheck.inflight = false; }
    };
    const capture = (el) => {
      if (!el || typeof el.value !== 'string') return;
      const v = el.value.trim();
      if (/^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$/.test(v)) {
        window.__maamTypedIdentity = v.toLowerCase();
        try { sessionStorage.setItem('__maam_typed_identity__', window.__maamTypedIdentity); } catch (_) {}
      }
    };
    document.addEventListener('input', (e) => capture(e.target), true);
    document.addEventListener('change', (e) => capture(e.target), true);
    document.addEventListener('submit', () => document.querySelectorAll('input').forEach(capture), true);
  } catch (_) {}
})();
"""#

  private static let identityProbeJs = #"""
(() => {
  try {
    document.querySelectorAll('input').forEach((el) => {
      const v = (el.value || '').trim();
      if (/^[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}$/.test(v)) {
        window.__maamTypedIdentity = v.toLowerCase();
      }
    });
    let typed = window.__maamTypedIdentity || '';
    try { typed = typed || sessionStorage.getItem('__maam_typed_identity__') || ''; } catch (_) {}
    const host = (location.hostname || '').toLowerCase();
    const path = (location.pathname || '').toLowerCase();
    const isMetaCenter = host === 'accountscenter.meta.com';
    const isPrimary = host === 'muse.ai' || host.endsWith('.muse.ai') || host === 'app.hark.com' || host.endsWith('.hark.com') || host === 'cue.im' || host.endsWith('.cue.im') || host === 'manus.im' || host.endsWith('.manus.im') || host === 'doubao.com' || host.endsWith('.doubao.com');
    const isExtLogin = host === 'meta.com' || host.endsWith('.meta.com') || host === 'facebook.com' || host.endsWith('.facebook.com') || host === 'appleid.apple.com';
    const loginInputs = document.querySelectorAll('input[type="email"], input[type="password"], input[type="tel"], input[autocomplete="one-time-code"], input[autocomplete*="email" i], input[inputmode="email"], input[inputmode="numeric"], input[name*="email" i], input[name*="phone" i], input[name*="code" i], input[name*="otp" i], input[id*="email" i], input[id*="code" i], input[id*="otp" i], input[maxlength="1"], input[maxlength="6"], input[placeholder*="邮箱"], input[placeholder*="手机"], input[placeholder*="验证码"], input[placeholder*="email" i], input[placeholder*="phone" i], input[placeholder*="code" i], input[aria-label*="邮箱"], input[aria-label*="验证码"], input[aria-label*="email" i], input[aria-label*="code" i]');
    const hasLoginInput = Array.from(loginInputs).some((i) => !i.disabled && !i.readOnly && i.getBoundingClientRect().width > 20);
    const activeEl = document.activeElement;
    const hasFocusedInput = Boolean(activeEl && activeEl.tagName === 'INPUT' && !activeEl.disabled && !activeEl.readOnly);
    const hasComposer = Array.from(document.querySelectorAll('textarea, [contenteditable="true"]')).some((el) => !el.disabled && !el.readOnly && el.getBoundingClientRect().width > 100);
    const bodyText = (document.body && document.body.innerText) || '';
    const bad = /^(support|privacy|help|legal|press|noreply|no-reply|info|security|contact|abuse|feedback|sales|terms|hello|team|admin)@/i;
    const providerMail = /@(?:[a-z0-9-]+\.)?(?:muse\.ai|hark\.com|cue\.im|manus\.im|meta\.com|facebook\.com)$/i;
    const re = /[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}/g;
    if (isExtLogin) {
      if (isMetaCenter && document.readyState !== 'loading') {
        const cands = (bodyText.match(re) || []).map((s) => s.toLowerCase()).filter((s) => !bad.test(s) && !s.endsWith('@example.com'));
        const metaEmail = cands.find((e) => !providerMail.test(e)) || cands[0] || '';
        return JSON.stringify({ auth: false, loggedOut: false, staleSession: false, typed, email: metaEmail, avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
      }
      return JSON.stringify({ auth: false, loggedOut: /^\/(login|signin|signup|auth)\b/.test(path) || hasLoginInput || hasFocusedInput, staleSession: false, typed, email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
    }
    if (!isPrimary || document.readyState !== 'complete') {
      return JSON.stringify({ auth: false, loggedOut: false, staleSession: false, typed, email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
    }
    if (host === 'doubao.com' || host.endsWith('.doubao.com')) {
      if (typeof window.__maamVerifySession === 'function') window.__maamVerifySession();
      if (!window.__maamAuthCheck || window.__maamAuthCheck.status === 'unknown') {
        return JSON.stringify({ auth: false, loggedOut: false, staleSession: false, typed, email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
      }
      if (window.__maamAuthCheck.status === 'invalid') {
        return JSON.stringify({ auth: false, loggedOut: true, staleSession: false, typed, email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
      }
    }
    if (host === 'cue.im' || host.endsWith('.cue.im')) {
      const hasCueTok = /(?:^|;\s*)(?:cue_session_id|session_id)=[^;]+/.test(document.cookie || '');
      if (path === '/' || path === '') {
        if (!hasCueTok) {
          location.replace('/login?from=desktop&type=signIn&desktopAgents=1&redirectUrl=' + encodeURIComponent('https://cue.im/login-success?desktopAgents=1&agentsScheme=cue'));
          return JSON.stringify({ auth: false, loggedOut: true, staleSession: false, typed, email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
        }
        location.replace('/login-success?desktopAgents=1&agentsScheme=cue');
        return JSON.stringify({ auth: false, loggedOut: false, staleSession: false, typed, email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
      }
    }
    if (/^\/(login|signin|signup|auth|sso|verify-phone)(?:\/|$)/.test(path)) {
      return JSON.stringify({ auth: false, loggedOut: true, staleSession: false, typed, email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
    }
    const isDomLoginSuspected = (!hasComposer && (hasLoginInput || hasFocusedInput)) || (!hasComposer && /登录或创建账户|登录\s*Muse|Log in to Muse|使用其他账户|Use another account|Log in or sign up|Sign in to|登录以继续|通过\s*Google\s*继续|Continue with Google|通过\s*Apple\s*继续|Continue with Apple|Continue with email|使用邮箱继续|输入验证码|验证码|verification code|enter the code|Enter code|check your email|检查你的邮箱|手机号或邮箱/i.test(bodyText));
    if (isDomLoginSuspected) {
      if (host.endsWith('muse.ai')) {
        const acMuse = window.__maamAuthCheck;
        if (acMuse && acMuse.status === 'ok') {
        } else if (acMuse && acMuse.status === 'invalid') {
          return JSON.stringify({ auth: false, loggedOut: true, staleSession: false, typed, email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
        } else {
          if (typeof window.__maamVerifySession === 'function') window.__maamVerifySession(true);
          return JSON.stringify({ auth: false, loggedOut: false, staleSession: false, typed, email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
        }
      } else {
        return JSON.stringify({ auth: false, loggedOut: true, staleSession: false, typed, email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
      }
    }
    if (!hasComposer && window.__maamAuthCheck && window.__maamAuthCheck.status === 'invalid') {
      const staleSession = !(hasLoginInput || hasFocusedInput || Boolean(typed));
      return JSON.stringify({ auth: false, loggedOut: true, staleSession, typed, email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
    }
    if (!hasComposer && typeof window.__maamVerifySession === 'function') {
      window.__maamVerifySession();
    }
    if (!hasComposer && (!window.__maamAuthCheck || window.__maamAuthCheck.status !== 'ok')) {
      return JSON.stringify({ auth: false, loggedOut: false, staleSession: false, typed, email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
    }
    let detail = window.__maamQuotaDetail || null;
    if (!detail) {
      try { detail = JSON.parse(localStorage.getItem('__maam_cached_quota_detail_v2__') || 'null'); } catch (_) {}
    }
    let quotaText = (detail && (detail.planValue || detail.planLabel)) || (window.__maamQuota && window.__maamQuota.text) || '';
    let quotaPct = detail && typeof detail.planUsedPercent === 'number' ? Math.max(0, 100 - detail.planUsedPercent) : (window.__maamQuota ? window.__maamQuota.pct : null);
    const cands = [];
    if (window.__maamApiEmail) cands.push(window.__maamApiEmail);
    const bm = bodyText.match(re);
    if (bm) cands.push(...bm);
    const clean = cands.map((x) => String(x).toLowerCase()).filter((x) => !bad.test(x) && !x.endsWith('@example.com'));
    const foundEmail = clean.find((e) => !providerMail.test(e)) || clean[0] || '';
    return JSON.stringify({ auth: true, loggedOut: false, staleSession: false, typed, email: foundEmail, avatar: '', quotaText, quotaPct, quotaDetail: detail });
  } catch (_) {
    return JSON.stringify({ auth: false, loggedOut: false, staleSession: false, typed: '', email: '', avatar: '', quotaText: '', quotaPct: null, quotaDetail: null });
  }
})();
"""#
}

@available(iOS 14.5, *)
extension AccountWebViewController: WKDownloadDelegate {
  func webView(_ webView: WKWebView, navigationAction: WKNavigationAction, didBecome download: WKDownload) {
    download.delegate = self
    activeDownloads[ObjectIdentifier(download)] = (download: download, file: nil)
    if webView === popupWebView && !popupCommitted {
      closePopupWebView()
    }
  }

  func webView(_ webView: WKWebView, navigationResponse: WKNavigationResponse, didBecome download: WKDownload) {
    download.delegate = self
    activeDownloads[ObjectIdentifier(download)] = (download: download, file: nil)
    if webView === popupWebView && !popupCommitted {
      closePopupWebView()
    }
  }

  func download(
    _ download: WKDownload,
    willPerformHTTPRedirection response: HTTPURLResponse,
    newRequest request: URLRequest,
    decisionHandler: @escaping (WKDownload.RedirectPolicy) -> Void
  ) {
    let scheme = request.url?.scheme?.lowercased() ?? ""
    decisionHandler(scheme == "https" ? .allow : .cancel)
  }

  func download(
    _ download: WKDownload,
    decideDestinationUsing response: URLResponse,
    suggestedFilename: String,
    completionHandler: @escaping (URL?) -> Void
  ) {
    let leaf = suggestedFilename.split(whereSeparator: { $0 == "/" || $0 == "\\" }).last.map(String.init) ?? ""
    let cleanName = leaf.components(separatedBy: .controlCharacters)
      .joined().trimmingCharacters(in: CharacterSet(charactersIn: " ."))
    let filename = cleanName.isEmpty ? "download" : cleanName
    let temporaryDirectory = FileManager.default.temporaryDirectory.appendingPathComponent(
      "maam-download-\(UUID().uuidString)", isDirectory: true
    )
    do {
      try FileManager.default.createDirectory(at: temporaryDirectory, withIntermediateDirectories: false)
      let file = temporaryDirectory.appendingPathComponent(filename, isDirectory: false)
      activeDownloads[ObjectIdentifier(download)] = (download: download, file: file)
      completionHandler(file)
    } catch {
      activeDownloads.removeValue(forKey: ObjectIdentifier(download))
      completionHandler(nil)
      showDownloadFailure(error)
    }
  }

  func downloadDidFinish(_ download: WKDownload) {
    guard let entry = activeDownloads.removeValue(forKey: ObjectIdentifier(download)),
          let file = entry.file else { return }
    let fileManager = FileManager.default
    defer { try? fileManager.removeItem(at: file.deletingLastPathComponent()) }
    do {
      let documents = try fileManager.url(for: .documentDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
      let directory = documents.appendingPathComponent("Downloads", isDirectory: true)
      try fileManager.createDirectory(at: directory, withIntermediateDirectories: true)
      let stem = file.deletingPathExtension().lastPathComponent
      let suffix = file.pathExtension.isEmpty ? "" : ".\(file.pathExtension)"
      var counter = 0
      while true {
        let name = counter == 0 ? file.lastPathComponent : "\(stem) (\(counter))\(suffix)"
        let destination = directory.appendingPathComponent(name, isDirectory: false)
        do {
          try fileManager.moveItem(at: file, to: destination)
          showDownloadMessage(
            title: AccountSessionLanguage.text("下载完成", "Download complete"),
            message: AccountSessionLanguage.text(
              "已保存到「文件」→「叠号」→ Downloads：\(name)",
              "Saved in Files → 叠号 → Downloads: \(name)"
            )
          )
          return
        } catch let error as CocoaError where error.code == .fileWriteFileExists {
          counter += 1
        }
      }
    } catch {
      showDownloadFailure(error)
    }
  }

  func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
    if let entry = activeDownloads.removeValue(forKey: ObjectIdentifier(download)),
       let file = entry.file {
      try? FileManager.default.removeItem(at: file.deletingLastPathComponent())
    }
    let nsErr = error as NSError
    if nsErr.domain == NSURLErrorDomain && nsErr.code == NSURLErrorCancelled {
      return
    }
    showDownloadFailure(error)
  }
}
