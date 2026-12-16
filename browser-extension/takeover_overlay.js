(() => {
  if (window.__diehaoOverlay) return;

  const HOST_ID = "__diehao_takeover_host";
  let shadowRoot = null;
  let hostEl = null;

  function ensureMounted() {
    if (hostEl && document.documentElement.contains(hostEl) && shadowRoot) {
      return shadowRoot;
    }
    const existing = document.getElementById(HOST_ID);
    if (existing) existing.remove();

    hostEl = document.createElement("div");
    hostEl.id = HOST_ID;
    Object.assign(hostEl.style, {
      position: "fixed",
      inset: "0",
      pointerEvents: "none",
      zIndex: "2147483647",
    });

    shadowRoot = hostEl.attachShadow({ mode: "closed" });
    shadowRoot.innerHTML = `
      <style>
        .frame {
          position: fixed;
          inset: 0;
          pointer-events: none;
          border: 3px solid rgba(37, 99, 235, 0.72);
          box-shadow: inset 0 0 24px rgba(37, 99, 235, 0.2);
          transition: border-color 160ms ease, box-shadow 160ms ease;
        }
        .frame.is-takeover {
          border-color: rgba(217, 119, 6, 0.85);
          box-shadow: inset 0 0 24px rgba(217, 119, 6, 0.22);
        }
        .bar {
          position: fixed;
          left: 50%;
          bottom: 16px;
          transform: translateX(-50%);
          pointer-events: auto;
          display: flex;
          align-items: center;
          gap: 10px;
          padding: 8px 12px;
          border-radius: 999px;
          background: rgba(17, 24, 39, 0.92);
          color: #f8fafc;
          border: 1px solid rgba(255, 255, 255, 0.16);
          box-shadow: 0 10px 30px rgba(0, 0, 0, 0.35);
          backdrop-filter: blur(10px);
          font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "PingFang SC", sans-serif;
          font-size: 12.5px;
          line-height: 1.3;
          max-width: min(92vw, 620px);
        }
        .dot {
          width: 8px;
          height: 8px;
          border-radius: 50%;
          flex-shrink: 0;
          background: #3b82f6;
          box-shadow: 0 0 0 3px rgba(59, 130, 246, 0.28);
        }
        .bar.is-takeover .dot {
          background: #f59e0b;
          box-shadow: 0 0 0 3px rgba(245, 158, 11, 0.28);
        }
        .label {
          white-space: nowrap;
          overflow: hidden;
          text-overflow: ellipsis;
          max-width: 340px;
        }
        .btn {
          border: 1px solid rgba(255, 255, 255, 0.22);
          border-radius: 999px;
          padding: 4px 10px;
          font-size: 12px;
          font-weight: 600;
          cursor: pointer;
          color: #f8fafc;
          background: rgba(255, 255, 255, 0.1);
          white-space: nowrap;
        }
        .btn:hover {
          background: rgba(255, 255, 255, 0.18);
        }
        .btn.primary {
          background: #2563eb;
          border-color: #3b82f6;
        }
        .btn.primary:hover {
          background: #1d4ed8;
        }
        .btn.warn {
          background: rgba(217, 119, 6, 0.28);
          border-color: rgba(245, 158, 11, 0.55);
          color: #fde68a;
        }
        .btn.danger {
          background: rgba(220, 38, 38, 0.28);
          border-color: rgba(239, 68, 68, 0.55);
          color: #fecaca;
        }
      </style>
      <div class="frame" id="dh-frame"></div>
      <div class="bar" id="dh-bar">
        <span class="dot"></span>
        <span class="label" id="dh-label">叠号 AI 正在运行…</span>
        <button class="btn warn" id="dh-takeover-btn" type="button">人工接管</button>
        <button class="btn primary" id="dh-resume-btn" type="button" style="display:none;">交还 AI 继续</button>
        <button class="btn danger" id="dh-stop-btn" type="button">停止</button>
      </div>
    `;

    shadowRoot.getElementById("dh-takeover-btn").addEventListener("click", () => {
      chrome.runtime.sendMessage({ type: "overlay_takeover" }).catch(() => {});
    });
    shadowRoot.getElementById("dh-resume-btn").addEventListener("click", () => {
      chrome.runtime.sendMessage({ type: "overlay_resume" }).catch(() => {});
    });
    shadowRoot.getElementById("dh-stop-btn").addEventListener("click", () => {
      chrome.runtime.sendMessage({ type: "overlay_stop" }).catch(() => {});
    });

    (document.documentElement || document.body).appendChild(hostEl);
    return shadowRoot;
  }

  function show(state = {}) {
    const root = ensureMounted();
    const takeover = state.mode === "takeover";
    const isEn = state.lang
      ? state.lang === "en"
      : !(navigator.language || "").toLowerCase().startsWith("zh");
    const frame = root.getElementById("dh-frame");
    const bar = root.getElementById("dh-bar");
    const label = root.getElementById("dh-label");
    const takeBtn = root.getElementById("dh-takeover-btn");
    const resBtn = root.getElementById("dh-resume-btn");
    const stopBtn = root.getElementById("dh-stop-btn");

    frame.classList.toggle("is-takeover", takeover);
    bar.classList.toggle("is-takeover", takeover);
    label.textContent =
      state.label ||
      (takeover
        ? isEn
          ? "AI paused — take over directly in the page"
          : "已暂停 AI，你可直接操作页面"
        : isEn
        ? "Diehao AI controlling page…"
        : "叠号 AI 正在操控…");
    takeBtn.textContent = isEn ? "Take Over" : "人工接管";
    resBtn.textContent = isEn ? "Hand Back to AI" : "交还 AI 继续";
    stopBtn.textContent = isEn ? "Stop" : "停止";
    takeBtn.style.display = takeover ? "none" : "inline-block";
    resBtn.style.display = takeover ? "inline-block" : "none";
  }

  function hide() {
    if (hostEl) {
      hostEl.remove();
      hostEl = null;
      shadowRoot = null;
    } else {
      const existing = document.getElementById(HOST_ID);
      if (existing) existing.remove();
    }
  }

  window.__diehaoOverlay = { show, hide };
})();
