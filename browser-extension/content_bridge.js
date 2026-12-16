(() => {
  if (window.__diehaoBridge) return;

  const SENSITIVE_AUTOCOMPLETE_RE =
    /\b(current-password|new-password|one-time-code|cc-number|cc-csc|cc-exp)\b/i;

  function isElementVisible(el) {
    if (!el || el.nodeType !== 1) return false;
    const style = window.getComputedStyle(el);
    if (
      style.display === "none" ||
      style.visibility === "hidden" ||
      Number(style.opacity || "1") <= 0.02
    ) {
      return false;
    }
    const rect = el.getBoundingClientRect();
    if (rect.width < 4 || rect.height < 4) return false;
    return true;
  }

  function trimText(raw, limit) {
    const clean = String(raw || "")
      .replace(/\s+/g, " ")
      .trim();
    if (!limit || clean.length <= limit) return clean;
    return clean.slice(0, limit);
  }

  function isSensitiveField(el) {
    const tag = (el.tagName || "").toLowerCase();
    const type = (el.getAttribute("type") || "").toLowerCase();
    const ac = (el.getAttribute("autocomplete") || "").toLowerCase();
    if (tag === "input" && type === "password") {
      return { isPassword: true, isSensitive: true };
    }
    if (SENSITIVE_AUTOCOMPLETE_RE.test(ac)) {
      return { isPassword: false, isSensitive: true };
    }
    return { isPassword: false, isSensitive: false };
  }

  function highlightElement(el) {
    if (!el || typeof el.getBoundingClientRect !== "function") return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;

    const existing = document.getElementById("__diehao_action_highlight");
    if (existing) existing.remove();

    const box = document.createElement("div");
    box.id = "__diehao_action_highlight";
    Object.assign(box.style, {
      position: "fixed",
      left: `${Math.max(0, rect.left - 3)}px`,
      top: `${Math.max(0, rect.top - 3)}px`,
      width: `${Math.min(window.innerWidth, rect.width + 6)}px`,
      height: `${Math.min(window.innerHeight, rect.height + 6)}px`,
      border: "2px solid #2563eb",
      borderRadius: "6px",
      background: "rgba(37, 99, 235, 0.12)",
      boxShadow: "0 0 0 4px rgba(37, 99, 235, 0.18)",
      pointerEvents: "none",
      zIndex: "2147483647",
      transition: "opacity 240ms ease",
      opacity: "1",
    });
    document.documentElement.appendChild(box);
    setTimeout(() => {
      box.style.opacity = "0";
      setTimeout(() => box.remove(), 260);
    }, 1000);
  }

  function extractPageText(maxTextChars) {
    const candidates = [
      document.querySelector("main"),
      document.querySelector("article"),
      document.querySelector('[role="main"]'),
      document.body,
    ].filter(Boolean);

    let chosen = document.body;
    for (const c of candidates) {
      const len = (c.innerText || "").trim().length;
      if (c !== document.body && len >= 200) {
        chosen = c;
        break;
      }
    }

    const raw = chosen ? chosen.innerText || "" : "";
    const normalized = raw
      .replace(/[ \t]+\n/g, "\n")
      .replace(/\n{3,}/g, "\n\n")
      .trim();
    if (normalized.length <= maxTextChars) return normalized;
    return normalized.slice(0, maxTextChars) + "\n...[truncated]";
  }

  function collectSnapshot(opts = {}) {
    const maxTextChars = Math.max(500, Math.min(20000, Number(opts.maxTextChars || 6000)));
    const maxElements = Math.max(10, Math.min(160, Number(opts.maxElements || 80)));

    document.querySelectorAll("[data-dh-id]").forEach((node) => {
      node.removeAttribute("data-dh-id");
    });

    const selector = [
      "a[href]",
      "button",
      "input:not([type='hidden'])",
      "textarea",
      "select",
      '[role="button"]',
      '[role="link"]',
      '[role="textbox"]',
      '[role="combobox"]',
      '[role="checkbox"]',
      '[role="radio"]',
      '[role="tab"]',
      '[role="menuitem"]',
      '[contenteditable="true"]',
    ].join(",");

    const rawNodes = Array.from(document.querySelectorAll(selector));
    const vh = window.innerHeight || 800;
    const vw = window.innerWidth || 1280;
    const inView = [];
    const offView = [];

    for (const el of rawNodes) {
      if (!isElementVisible(el)) continue;
      if (el.disabled || el.getAttribute("aria-disabled") === "true") continue;
      const rect = el.getBoundingClientRect();
      const visibleNow =
        rect.bottom >= 0 && rect.top <= vh && rect.right >= 0 && rect.left <= vw;
      if (visibleNow) {
        inView.push(el);
      } else {
        offView.push(el);
      }
    }

    const ordered = inView.concat(offView).slice(0, maxElements);
    const elements = [];
    ordered.forEach((el, idx) => {
      const id = `e${idx + 1}`;
      el.setAttribute("data-dh-id", id);

      const tag = (el.tagName || "").toLowerCase();
      const type = (el.getAttribute("type") || "").toLowerCase();
      const role = (el.getAttribute("role") || "").toLowerCase();
      const sens = isSensitiveField(el);

      let labelText = "";
      if (tag === "input" || tag === "textarea" || tag === "select") {
        const idAttr = el.getAttribute("id");
        if (idAttr) {
          const lbl = document.querySelector(`label[for="${CSS.escape(idAttr)}"]`);
          if (lbl) labelText = trimText(lbl.innerText, 60);
        }
        if (!labelText) {
          labelText = trimText(el.innerText || el.value || "", 60);
        }
      } else {
        labelText = trimText(el.innerText || el.textContent || "", 80);
      }

      let safeValue = "";
      if (sens.isPassword) {
        safeValue = "";
      } else if (tag === "input" || tag === "textarea") {
        safeValue = trimText(el.value || "", 80);
      } else if (tag === "select" && el.selectedOptions && el.selectedOptions[0]) {
        safeValue = trimText(el.selectedOptions[0].textContent || el.value || "", 80);
      } else if (el.isContentEditable) {
        safeValue = trimText(el.innerText || "", 80);
      }

      const rect = el.getBoundingClientRect();
      const item = {
        id,
        tag,
        type,
        role,
        text: labelText,
        placeholder: trimText(el.getAttribute("placeholder") || "", 60),
        ariaLabel: trimText(el.getAttribute("aria-label") || "", 60),
        href: tag === "a" ? trimText(el.getAttribute("href") || "", 160) : "",
        value: safeValue,
        checked:
          tag === "input" && (type === "checkbox" || type === "radio")
            ? Boolean(el.checked)
            : null,
        isPassword: sens.isPassword,
        isSensitive: sens.isSensitive,
        rect: [
          Math.round(rect.left),
          Math.round(rect.top),
          Math.round(rect.width),
          Math.round(rect.height),
        ],
      };
      elements.push(item);
    });

    const selection = trimText(
      window.getSelection ? window.getSelection().toString() : "",
      1200
    );

    return {
      engine: "dom",
      url: location.href,
      title: document.title || "",
      selection,
      text: extractPageText(maxTextChars),
      scrollY: Math.round(window.scrollY || 0),
      scrollHeight: Math.round(
        document.documentElement ? document.documentElement.scrollHeight : 0
      ),
      viewportHeight: Math.round(vh),
      elements,
    };
  }

  function findTargetElement(elementId) {
    if (!elementId) return null;
    return document.querySelector(`[data-dh-id="${CSS.escape(String(elementId))}"]`);
  }

  function setNativeInputValue(el, text) {
    const tag = (el.tagName || "").toLowerCase();
    if (el.isContentEditable) {
      el.textContent = text;
      el.dispatchEvent(new InputEvent("input", { bubbles: true, data: text }));
      return;
    }
    const proto =
      tag === "textarea"
        ? window.HTMLTextAreaElement.prototype
        : window.HTMLInputElement.prototype;
    const descriptor = Object.getOwnPropertyDescriptor(proto, "value");
    if (descriptor && typeof descriptor.set === "function") {
      descriptor.set.call(el, text);
    } else {
      el.value = text;
    }
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  }

  async function performAction(action) {
    const kind = String(action?.type || "");
    if (kind === "scroll") {
      const direction = String(action?.direction || "down").toLowerCase();
      const amount = Number(action?.amount || Math.round((window.innerHeight || 700) * 0.78));
      if (direction === "top") {
        window.scrollTo({ top: 0, behavior: "instant" });
      } else if (direction === "bottom") {
        window.scrollTo({
          top: document.documentElement ? document.documentElement.scrollHeight : 99999,
          behavior: "instant",
        });
      } else if (direction === "up") {
        window.scrollBy({ top: -Math.abs(amount), behavior: "instant" });
      } else {
        window.scrollBy({ top: Math.abs(amount), behavior: "instant" });
      }
      return { ok: true, detail: `scrolled ${direction}` };
    }

    if (kind === "press_key") {
      const key = String(action?.key || "").trim();
      if (!key) {
        return { ok: false, error: "按键名称不能为空" };
      }
      const target = document.activeElement || document.body;
      const mods = new Set(
        (Array.isArray(action?.modifiers) ? action.modifiers : []).map((m) =>
          String(m).toLowerCase()
        )
      );
      const evInit = {
        key,
        code: key,
        bubbles: true,
        cancelable: true,
        ctrlKey: mods.has("control") || mods.has("ctrl"),
        metaKey: mods.has("meta") || mods.has("cmd") || mods.has("command"),
        altKey: mods.has("alt") || mods.has("option"),
        shiftKey: mods.has("shift"),
      };
      target?.dispatchEvent(new KeyboardEvent("keydown", evInit));
      target?.dispatchEvent(new KeyboardEvent("keyup", evInit));
      return { ok: true, detail: `pressed ${key}` };
    }

    const el = findTargetElement(action?.elementId || action?.element_id);
    if (!el) {
      return {
        ok: false,
        error: `未找到目标元素 (${action?.elementId || action?.element_id || "?"})，请先 observe 刷新快照。`,
      };
    }

    el.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" });
    highlightElement(el);

    if (kind === "click") {
      el.focus?.({ preventScroll: true });
      el.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
      el.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, cancelable: true }));
      el.click();
      return { ok: true, detail: `clicked ${el.tagName.toLowerCase()}` };
    }

    if (kind === "type") {
      const text = String(action?.text ?? "");
      const clear = action?.clear !== false;
      el.focus?.({ preventScroll: true });
      const curVal = el.isContentEditable ? el.textContent || "" : el.value || "";
      const nextVal = clear ? text : `${curVal}${text}`;
      setNativeInputValue(el, nextVal);
      if (action?.pressEnter || action?.press_enter) {
        const keyInit = { key: "Enter", code: "Enter", keyCode: 13, which: 13, bubbles: true };
        el.dispatchEvent(new KeyboardEvent("keydown", keyInit));
        el.dispatchEvent(new KeyboardEvent("keypress", keyInit));
        el.dispatchEvent(new KeyboardEvent("keyup", keyInit));
        if (el.form && typeof el.form.requestSubmit === "function") {
          try {
            el.form.requestSubmit();
          } catch {
            // ignore form constraint errors
          }
        }
      }
      return { ok: true, detail: "typed" };
    }

    if (kind === "select") {
      const targetVal = String(action?.value ?? "").trim();
      if ((el.tagName || "").toLowerCase() !== "select") {
        el.click();
        return { ok: true, detail: "clicked non-select dropdown" };
      }
      const options = Array.from(el.options || []);
      const matched =
        options.find((o) => o.value === targetVal) ||
        options.find((o) => trimText(o.textContent, 120) === targetVal) ||
        options.find((o) => trimText(o.textContent, 120).includes(targetVal));
      if (!matched) {
        return { ok: false, error: `下拉框中未找到选项: ${targetVal}` };
      }
      el.value = matched.value;
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return { ok: true, detail: `selected ${matched.value}` };
    }

    return { ok: false, error: `不支持的页面动作类型: ${kind}` };
  }

  function setRedaction(enabled) {
    document.querySelectorAll('[data-dh-redact="1"]').forEach((n) => n.remove());
    if (!enabled) return;
    const nodes = document.querySelectorAll(
      'input[type="password"], input[autocomplete], textarea[autocomplete]'
    );
    for (const el of nodes) {
      if (!isSensitiveField(el).isSensitive) continue;
      const r = el.getBoundingClientRect();
      if (r.width < 4 || r.height < 4) continue;
      const mask = document.createElement("div");
      mask.setAttribute("data-dh-redact", "1");
      Object.assign(mask.style, {
        position: "fixed",
        left: `${Math.max(0, r.left)}px`,
        top: `${Math.max(0, r.top)}px`,
        width: `${r.width}px`,
        height: `${r.height}px`,
        background: "#0f172a",
        borderRadius: "4px",
        zIndex: "2147483646",
        pointerEvents: "none",
      });
      document.documentElement.appendChild(mask);
    }
  }

  window.__diehaoBridge = {
    collectSnapshot,
    performAction,
    setRedaction,
  };
})();
