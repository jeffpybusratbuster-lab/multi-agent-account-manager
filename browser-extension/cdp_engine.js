(() => {
  if (self.DiehaoCdpEngine) return;

  const INTERACTIVE_ROLES = new Set([
    "button",
    "link",
    "textbox",
    "searchbox",
    "combobox",
    "listbox",
    "option",
    "checkbox",
    "radio",
    "switch",
    "tab",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "slider",
    "spinbutton",
    "treeitem",
  ]);

  const SKIP_TAGS = new Set(["html", "body", "head", "script", "style", "meta", "link"]);
  const SENSITIVE_AUTOCOMPLETE_RE =
    /\b(current-password|new-password|one-time-code|cc-number|cc-csc|cc-exp)\b/i;

  const KEY_DEFS = {
    enter: { key: "Enter", code: "Enter", keyCode: 13, text: "\r" },
    escape: { key: "Escape", code: "Escape", keyCode: 27 },
    esc: { key: "Escape", code: "Escape", keyCode: 27 },
    tab: { key: "Tab", code: "Tab", keyCode: 9 },
    backspace: { key: "Backspace", code: "Backspace", keyCode: 8 },
    delete: { key: "Delete", code: "Delete", keyCode: 46 },
    space: { key: " ", code: "Space", keyCode: 32, text: " " },
    " ": { key: " ", code: "Space", keyCode: 32, text: " " },
    arrowup: { key: "ArrowUp", code: "ArrowUp", keyCode: 38 },
    arrowdown: { key: "ArrowDown", code: "ArrowDown", keyCode: 40 },
    arrowleft: { key: "ArrowLeft", code: "ArrowLeft", keyCode: 37 },
    arrowright: { key: "ArrowRight", code: "ArrowRight", keyCode: 39 },
    pageup: { key: "PageUp", code: "PageUp", keyCode: 33 },
    pagedown: { key: "PageDown", code: "PageDown", keyCode: 34 },
    home: { key: "Home", code: "Home", keyCode: 36 },
    end: { key: "End", code: "End", keyCode: 35 },
  };

  const sessions = new Map(); // tabId -> { attached: true, elementMap: Map }

  function delay(ms) {
    return new Promise((resolve) => setTimeout(resolve, ms));
  }

  function trimText(raw, limit) {
    const clean = String(raw || "")
      .replace(/\s+/g, " ")
      .trim();
    if (!limit || clean.length <= limit) return clean;
    return clean.slice(0, limit);
  }

  async function sendCmd(tabId, method, params = {}) {
    return await chrome.debugger.sendCommand({ tabId }, method, params);
  }

  chrome.debugger?.onDetach?.addListener((source) => {
    if (typeof source?.tabId === "number") {
      sessions.delete(source.tabId);
    }
  });

  chrome.debugger?.onEvent?.addListener((source, method) => {
    if (typeof source?.tabId !== "number") return;
    if (method === "Page.javascriptDialogOpening") {
      void sendCmd(source.tabId, "Page.handleJavaScriptDialog", { accept: false }).catch(
        () => {}
      );
    }
  });

  chrome.tabs?.onRemoved?.addListener((tabId) => {
    sessions.delete(tabId);
  });

  function isAttached(tabId) {
    return sessions.has(tabId);
  }

  async function attach(tabId) {
    if (!chrome.debugger) {
      throw new Error("当前浏览器不支持 debugger API");
    }
    const existing = sessions.get(tabId);
    if (existing) {
      try {
        await sendCmd(tabId, "Runtime.evaluate", { expression: "1", returnByValue: true });
        return existing;
      } catch {
        sessions.delete(tabId);
      }
    }

    await chrome.debugger.attach({ tabId }, "1.3");
    const state = { attached: true, elementMap: new Map() };
    sessions.set(tabId, state);
    try {
      await Promise.all([
        sendCmd(tabId, "Page.enable"),
        sendCmd(tabId, "DOM.enable"),
        sendCmd(tabId, "Accessibility.enable"),
        sendCmd(tabId, "Emulation.setFocusEmulationEnabled", { enabled: true }).catch(() => {}),
        sendCmd(tabId, "Input.setIgnoreInputEvents", { ignore: false }).catch(() => {}),
      ]);
    } catch (err) {
      await detach(tabId);
      throw err;
    }
    return state;
  }

  async function detach(tabId) {
    if (typeof tabId !== "number") return;
    sessions.delete(tabId);
    try {
      await sendCmd(tabId, "Emulation.setFocusEmulationEnabled", { enabled: false }).catch(
        () => {}
      );
      await sendCmd(tabId, "Input.setIgnoreInputEvents", { ignore: false }).catch(() => {});
      await chrome.debugger.detach({ tabId });
    } catch {}
  }

  async function detachAll() {
    const ids = Array.from(sessions.keys());
    sessions.clear();
    await Promise.allSettled(
      ids.map(async (id) => {
        await sendCmd(id, "Emulation.setFocusEmulationEnabled", { enabled: false }).catch(() => {});
        await chrome.debugger.detach({ tabId: id }).catch(() => {});
      })
    );
  }

  function axPropMap(node) {
    const out = {};
    if (Array.isArray(node?.properties)) {
      for (const p of node.properties) {
        if (p?.name) {
          out[p.name] = p.value?.value;
        }
      }
    }
    return out;
  }

  function attrsToObj(flatAttrs) {
    const out = {};
    if (!Array.isArray(flatAttrs)) return out;
    for (let i = 0; i + 1 < flatAttrs.length; i += 2) {
      out[String(flatAttrs[i]).toLowerCase()] = String(flatAttrs[i + 1] ?? "");
    }
    return out;
  }

  function quadToRect(quad) {
    if (!Array.isArray(quad) || quad.length < 8) return null;
    const xs = [quad[0], quad[2], quad[4], quad[6]];
    const ys = [quad[1], quad[3], quad[5], quad[7]];
    const left = Math.min(...xs);
    const right = Math.max(...xs);
    const top = Math.min(...ys);
    const bottom = Math.max(...ys);
    const width = right - left;
    const height = bottom - top;
    if (!Number.isFinite(width) || !Number.isFinite(height) || width < 4 || height < 4) {
      return null;
    }
    return [Math.round(left), Math.round(top), Math.round(width), Math.round(height)];
  }

  async function readPageContextCdp(tabId, maxTextChars) {
    const res = await sendCmd(tabId, "Runtime.evaluate", {
      returnByValue: true,
      expression: `(() => {
        const maxChars = ${Math.max(500, Math.min(20000, Number(maxTextChars || 6000)))};
        const cands = [
          document.querySelector("main"),
          document.querySelector("article"),
          document.querySelector('[role="main"]'),
          document.body
        ].filter(Boolean);
        let chosen = document.body;
        for (const c of cands) {
          if (c !== document.body && ((c.innerText || "").trim().length >= 200)) {
            chosen = c;
            break;
          }
        }
        let raw = chosen ? (chosen.innerText || "") : "";
        raw = raw.replace(/[ \\t]+\\n/g, "\\n").replace(/\\n{3,}/g, "\\n\\n").trim();
        const text = raw.length > maxChars ? raw.slice(0, maxChars) + "\\n...[truncated]" : raw;
        let sel = "";
        try { sel = String(window.getSelection ? window.getSelection().toString() : "").replace(/\\s+/g, " ").trim().slice(0, 1200); } catch {}
        return {
          url: location.href,
          title: document.title || "",
          selection: sel,
          text,
          scrollY: Math.round(window.scrollY || 0),
          scrollHeight: Math.round(document.documentElement ? document.documentElement.scrollHeight : 0),
          viewportHeight: Math.round(window.innerHeight || 800),
          viewportWidth: Math.round(window.innerWidth || 1280)
        };
      })()`,
    });
    return res?.result?.value || {
      url: "",
      title: "",
      selection: "",
      text: "",
      scrollY: 0,
      scrollHeight: 0,
      viewportHeight: 800,
      viewportWidth: 1280,
    };
  }

  async function setRedactionMasksCdp(tabId, enabled) {
    await sendCmd(tabId, "Runtime.evaluate", {
      returnByValue: true,
      expression: enabled
        ? `(() => {
            document.querySelectorAll('[data-dh-redact="1"]').forEach((n) => n.remove());
            const re = /\\b(current-password|new-password|one-time-code|cc-number|cc-csc|cc-exp)\\b/i;
            const els = Array.from(document.querySelectorAll('input[type="password"], input[autocomplete], textarea[autocomplete]'));
            for (const el of els) {
              const type = (el.getAttribute("type") || "").toLowerCase();
              const ac = (el.getAttribute("autocomplete") || "").toLowerCase();
              if (type !== "password" && !re.test(ac)) continue;
              const r = el.getBoundingClientRect();
              if (r.width < 4 || r.height < 4) continue;
              const mask = document.createElement("div");
              mask.setAttribute("data-dh-redact", "1");
              Object.assign(mask.style, {
                position: "fixed",
                left: Math.max(0, r.left) + "px",
                top: Math.max(0, r.top) + "px",
                width: r.width + "px",
                height: r.height + "px",
                background: "#0f172a",
                borderRadius: "4px",
                zIndex: "2147483646",
                pointerEvents: "none",
              });
              document.documentElement.appendChild(mask);
            }
          })()`
        : `document.querySelectorAll('[data-dh-redact="1"]').forEach((n) => n.remove())`,
    }).catch(() => {});
  }

  async function captureRedactedScreenshotCdp(tabId) {
    await setRedactionMasksCdp(tabId, true);
    await delay(40);
    try {
      const shot = await sendCmd(tabId, "Page.captureScreenshot", {
        format: "jpeg",
        quality: 70,
        fromSurface: true,
      });
      if (shot?.data) {
        return { screenshotBase64: shot.data, screenshotMime: "image/jpeg" };
      }
    } finally {
      await setRedactionMasksCdp(tabId, false);
    }
    return { screenshotBase64: null, screenshotMime: null };
  }

  async function collectSnapshotCdp(tabId, opts = {}) {
    const state = await attach(tabId);
    const maxTextChars = Math.max(500, Math.min(20000, Number(opts.maxTextChars || 6000)));
    const maxElements = Math.max(10, Math.min(160, Number(opts.maxElements || 80)));

    const [pageCtx, axRes] = await Promise.all([
      readPageContextCdp(tabId, maxTextChars),
      sendCmd(tabId, "Accessibility.getFullAXTree", {}),
    ]);

    const nodes = Array.isArray(axRes?.nodes) ? axRes.nodes : [];
    const candidates = [];
    const seenBackendIds = new Set();

    for (const node of nodes) {
      if (node?.ignored) continue;
      const role = String(node?.role?.value || "").toLowerCase();
      const props = axPropMap(node);
      if (props.disabled === true || props.hidden === true) continue;
      const isInteractiveRole = INTERACTIVE_ROLES.has(role);
      const isFocusableNamed =
        props.focusable === true &&
        !["rootwebarea", "webarea", "generic", "statictext", "inlinetextbox", "none"].includes(role) &&
        trimText(node?.name?.value || "", 60).length > 0;
      if (!isInteractiveRole && !isFocusableNamed) continue;

      const backendNodeId = node?.backendDOMNodeId;
      if (!Number.isInteger(backendNodeId) || seenBackendIds.has(backendNodeId)) continue;
      seenBackendIds.add(backendNodeId);
      candidates.push({ node, role, props, backendNodeId });
      if (candidates.length >= 160) break;
    }

    const hydrated = await Promise.all(
      candidates.map(async ({ node, role, props, backendNodeId }) => {
        try {
          const [quadRes, descRes] = await Promise.all([
            sendCmd(tabId, "DOM.getContentQuads", { backendNodeId }).catch(() => null),
            sendCmd(tabId, "DOM.describeNode", { backendNodeId }).catch(() => null),
          ]);
          const rect = quadToRect(quadRes?.quads?.[0]);
          if (!rect) return null;
          const domNode = descRes?.node;
          const tag = String(domNode?.localName || domNode?.nodeName || "").toLowerCase();
          if (!tag || SKIP_TAGS.has(tag)) return null;
          const attrs = attrsToObj(domNode?.attributes);
          const type = (attrs.type || "").toLowerCase();
          const ac = (attrs.autocomplete || "").toLowerCase();
          const isPassword = tag === "input" && type === "password";
          const isSensitive = isPassword || SENSITIVE_AUTOCOMPLETE_RE.test(ac);

          const axName = trimText(node?.name?.value || "", 80);
          const rawVal = isPassword ? "" : trimText(node?.value?.value ?? attrs.value ?? "", 80);
          const checked =
            role === "checkbox" || role === "radio" || role === "switch" || type === "checkbox" || type === "radio"
              ? props.checked === true || props.checked === "true"
              : null;

          return {
            backendNodeId,
            rect,
            tag,
            type,
            role,
            text: axName,
            placeholder: trimText(attrs.placeholder || "", 60),
            ariaLabel: trimText(attrs["aria-label"] || "", 60),
            href: tag === "a" ? trimText(attrs.href || "", 160) : "",
            value: rawVal,
            checked,
            isPassword,
            isSensitive,
          };
        } catch {
          return null;
        }
      })
    );

    const vh = pageCtx.viewportHeight || 800;
    const vw = pageCtx.viewportWidth || 1280;
    const inView = [];
    const offView = [];

    for (const item of hydrated) {
      if (!item) continue;
      const [x, y, w, h] = item.rect;
      if (y + h >= 0 && y <= vh && x + w >= 0 && x <= vw) {
        inView.push(item);
      } else {
        offView.push(item);
      }
    }

    const ordered = inView.concat(offView).slice(0, maxElements);
    state.elementMap.clear();
    const elements = ordered.map((item, idx) => {
      const id = `e${idx + 1}`;
      state.elementMap.set(id, {
        backendDOMNodeId: item.backendNodeId,
        rect: item.rect,
        tag: item.tag,
        type: item.type,
        role: item.role,
        isPassword: item.isPassword,
        isSensitive: item.isSensitive,
      });
      return {
        id,
        tag: item.tag,
        type: item.type,
        role: item.role,
        text: item.text,
        placeholder: item.placeholder,
        ariaLabel: item.ariaLabel,
        href: item.href,
        value: item.value,
        checked: item.checked,
        isPassword: item.isPassword,
        isSensitive: item.isSensitive,
        rect: item.rect,
      };
    });

    let screenshotBase64 = null;
    let screenshotMime = null;
    if (opts.includeScreenshot) {
      try {
        const shot = await captureRedactedScreenshotCdp(tabId);
        screenshotBase64 = shot.screenshotBase64;
        screenshotMime = shot.screenshotMime;
      } catch {}
    }

    return {
      engine: "cdp",
      url: pageCtx.url,
      title: pageCtx.title,
      selection: pageCtx.selection,
      text: pageCtx.text,
      scrollY: pageCtx.scrollY,
      scrollHeight: pageCtx.scrollHeight,
      viewportHeight: pageCtx.viewportHeight,
      elements,
      screenshotBase64,
      screenshotMime,
    };
  }

  async function flashHighlightRectCdp(tabId, rect) {
    if (!rect) return;
    const [x, y, w, h] = rect;
    await sendCmd(tabId, "Runtime.evaluate", {
      returnByValue: true,
      expression: `(() => {
        const old = document.getElementById("__diehao_action_highlight");
        if (old) old.remove();
        const box = document.createElement("div");
        box.id = "__diehao_action_highlight";
        Object.assign(box.style, {
          position: "fixed",
          left: "${Math.max(0, x - 3)}px",
          top: "${Math.max(0, y - 3)}px",
          width: "${Math.max(12, w + 6)}px",
          height: "${Math.max(12, h + 6)}px",
          border: "2px solid #2563eb",
          borderRadius: "6px",
          background: "rgba(37, 99, 235, 0.14)",
          boxShadow: "0 0 0 4px rgba(37, 99, 235, 0.2)",
          pointerEvents: "none",
          zIndex: "2147483645",
          transition: "opacity 240ms ease",
          opacity: "1"
        });
        document.documentElement.appendChild(box);
        setTimeout(() => {
          box.style.opacity = "0";
          setTimeout(() => box.remove(), 260);
        }, 900);
      })()`,
    }).catch(() => {});
  }

  async function resolveClickCenter(tabId, meta) {
    const resolved = await sendCmd(tabId, "DOM.resolveNode", {
      backendNodeId: meta.backendDOMNodeId,
    }).catch(() => null);
    const objectId = resolved?.object?.objectId;
    if (objectId) {
      await sendCmd(tabId, "Runtime.callFunctionOn", {
        objectId,
        functionDeclaration: `function() {
          try { this.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" }); } catch {}
        }`,
      }).catch(() => {});
    }
    await sendCmd(tabId, "DOM.scrollIntoViewIfNeeded", {
      backendNodeId: meta.backendDOMNodeId,
    }).catch(() => {});
    await delay(60);
    let domInfo = null;
    if (objectId) {
      const evalRes = await sendCmd(tabId, "Runtime.callFunctionOn", {
        objectId,
        returnByValue: true,
        functionDeclaration: `function() {
          const clickable = this.closest?.('button,a,[role="button"],[role="tab"],[role="menuitem"],input,select,textarea,label') || this;
          const selfRect = this.getBoundingClientRect();
          const el = (selfRect.width > 0 && selfRect.height > 0) ? this : clickable;
          const r = el.getBoundingClientRect();
          if (!r || r.width <= 0 || r.height <= 0) return null;
          const cx = Math.round(r.left + r.width / 2);
          const cy = Math.round(r.top + r.height / 2);
          const hit = document.elementFromPoint(cx, cy);
          const sameOrChild = Boolean(
            hit && (hit === el || el.contains(hit) || hit === clickable || clickable.contains(hit) || hit.contains(el))
          );
          return {
            isTopFrame: window === window.top,
            rect: [Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)],
            cx,
            cy,
            sameOrChild,
          };
        }`,
      }).catch(() => null);
      domInfo = evalRes?.result?.value || null;
    }
    if (domInfo && domInfo.isTopFrame === true) {
      return {
        rect: domInfo.rect,
        cx: domInfo.cx,
        cy: domInfo.cy,
        objectId,
        sameOrChild: domInfo.sameOrChild,
      };
    }
    const quadRes = await sendCmd(tabId, "DOM.getContentQuads", {
      backendNodeId: meta.backendDOMNodeId,
    }).catch(() => null);
    const rect = quadToRect(quadRes?.quads?.[0]) || domInfo?.rect || meta.rect;
    if (!rect) return null;
    const cx = Math.round(rect[0] + rect[2] / 2);
    const cy = Math.round(rect[1] + rect[3] / 2);
    return { rect, cx, cy, objectId, sameOrChild: true };
  }

  async function triggerDomClickFallback(tabId, objectId) {
    await sendCmd(tabId, "Runtime.callFunctionOn", {
      objectId,
      functionDeclaration: `function() {
        const t = this.closest?.('button,a,[role="button"],[role="tab"],[role="menuitem"],input,label') || this;
        t.focus?.({ preventScroll: true });
        const opts = { bubbles: true, cancelable: true, view: window, button: 0, buttons: 1 };
        t.dispatchEvent(new PointerEvent("pointerdown", opts));
        t.dispatchEvent(new MouseEvent("mousedown", opts));
        t.dispatchEvent(new PointerEvent("pointerup", { ...opts, buttons: 0 }));
        t.dispatchEvent(new MouseEvent("mouseup", { ...opts, buttons: 0 }));
        if (typeof t.click === "function") {
          t.click();
        } else {
          t.dispatchEvent(new MouseEvent("click", { ...opts, buttons: 0 }));
        }
      }`,
    });
  }

  async function dispatchMouseClickCdp(tabId, cx, cy) {
    await sendCmd(tabId, "Input.dispatchMouseEvent", {
      type: "mouseMoved",
      x: cx,
      y: cy,
      button: "none",
      buttons: 0,
    });
    await sendCmd(tabId, "Input.dispatchMouseEvent", {
      type: "mousePressed",
      x: cx,
      y: cy,
      button: "left",
      buttons: 1,
      clickCount: 1,
    });
    await delay(40);
    await sendCmd(tabId, "Input.dispatchMouseEvent", {
      type: "mouseReleased",
      x: cx,
      y: cy,
      button: "left",
      buttons: 0,
      clickCount: 1,
    });
  }

  function modifierMask(mods) {
    let mask = 0;
    if (!Array.isArray(mods)) return mask;
    for (const raw of mods) {
      const m = String(raw || "").trim().toLowerCase();
      if (m === "alt" || m === "option") mask |= 1;
      else if (m === "control" || m === "ctrl") mask |= 2;
      else if (m === "meta" || m === "cmd" || m === "command") mask |= 4;
      else if (m === "shift") mask |= 8;
    }
    return mask;
  }

  async function dispatchKeyPressCdp(tabId, rawKey, modifiers = []) {
    const k = String(rawKey || "").trim();
    if (!k) throw new Error("按键名称不能为空");
    const def = KEY_DEFS[k.toLowerCase()] || {
      key: k,
      code: k.length === 1 ? `Key${k.toUpperCase()}` : k,
      keyCode: k.length === 1 ? k.toUpperCase().charCodeAt(0) : 0,
      text: k.length === 1 ? k : undefined,
    };
    const modMask = modifierMask(modifiers);
    const downParams = {
      type: def.text && modMask === 0 ? "keyDown" : "rawKeyDown",
      modifiers: modMask,
      key: def.key,
      code: def.code,
      windowsVirtualKeyCode: def.keyCode,
      nativeVirtualKeyCode: def.keyCode,
    };
    if (def.text && modMask === 0) {
      downParams.text = def.text;
      downParams.unmodifiedText = def.text;
    }
    await sendCmd(tabId, "Input.dispatchKeyEvent", downParams);
    await delay(25);
    await sendCmd(tabId, "Input.dispatchKeyEvent", {
      type: "keyUp",
      modifiers: modMask,
      key: def.key,
      code: def.code,
      windowsVirtualKeyCode: def.keyCode,
      nativeVirtualKeyCode: def.keyCode,
    });
  }

  async function withInputLock(_tabId, fn) {
    // Chromium drops CDP-dispatched Input events when Input.setIgnoreInputEvents(true) is active.
    return await fn();
  }

  async function performActionCdp(tabId, action) {
    const state = await attach(tabId);
    const kind = String(action?.type || "");

    if (kind === "scroll") {
      const direction = String(action?.direction || "down").toLowerCase();
      const amount = Math.abs(Number(action?.amount || 560));
      if (direction === "top" || direction === "bottom") {
        await sendCmd(tabId, "Runtime.evaluate", {
          returnByValue: true,
          expression:
            direction === "top"
              ? "window.scrollTo({ top: 0, behavior: 'instant' })"
              : "window.scrollTo({ top: document.documentElement ? document.documentElement.scrollHeight : 999999, behavior: 'instant' })",
        });
      } else {
        const deltaY = direction === "up" ? -amount : amount;
        await withInputLock(tabId, async () => {
          await sendCmd(tabId, "Input.dispatchMouseEvent", {
            type: "mouseWheel",
            x: 320,
            y: 320,
            deltaX: 0,
            deltaY,
          });
        });
      }
      return { ok: true, detail: `scrolled ${direction} (CDP)` };
    }

    if (kind === "press_key") {
      await withInputLock(tabId, async () => {
        await dispatchKeyPressCdp(tabId, action?.key, action?.modifiers);
      });
      return { ok: true, detail: `pressed ${action?.key || ""} (CDP)` };
    }

    const elementId = action?.elementId || action?.element_id;
    const meta = elementId ? state.elementMap.get(String(elementId)) : null;
    if (!meta) {
      return {
        ok: false,
        error: `CDP 未找到目标元素 (${elementId || "?"})，请先 observe 刷新。`,
      };
    }

    const pos = await resolveClickCenter(tabId, meta);
    if (!pos) {
      return { ok: false, error: `目标元素 [${elementId}] 当前不可见，请先滚动或 observe。` };
    }
    await flashHighlightRectCdp(tabId, pos.rect);

    if (kind === "click") {
      const label = meta.tag || meta.role;
      if (pos.objectId && pos.sameOrChild !== false) {
        await sendCmd(tabId, "Runtime.callFunctionOn", {
          objectId: pos.objectId,
          functionDeclaration: `function() {
            const t = this.closest?.('button,a,[role="button"],[role="tab"],[role="menuitem"],input,label') || this;
            window.__dhClickDelivered = false;
            const onHit = (ev) => {
              const target = ev.target;
              if (target === t || target === this || t.contains(target) || this.contains(target)) {
                window.__dhClickDelivered = true;
              }
            };
            window.__dhClickCleanup?.();
            document.addEventListener("click", onHit, true);
            window.__dhClickCleanup = () => {
              document.removeEventListener("click", onHit, true);
              window.__dhClickCleanup = null;
            };
          }`,
        }).catch(() => {});
        let cdpError = false;
        try {
          await dispatchMouseClickCdp(tabId, pos.cx, pos.cy);
        } catch {
          cdpError = true;
        }
        await delay(40);
        const probeRes = await sendCmd(tabId, "Runtime.callFunctionOn", {
          objectId: pos.objectId,
          returnByValue: true,
          functionDeclaration: `function() {
            window.__dhClickCleanup?.();
            return Boolean(window.__dhClickDelivered);
          }`,
        }).catch(() => null);
        if (!cdpError && (probeRes?.result?.value === true || probeRes === null)) {
          return {
            ok: true,
            detail: probeRes === null ? `clicked ${label} (CDP-nav)` : `clicked ${label} (CDP)`,
          };
        }
        await triggerDomClickFallback(tabId, pos.objectId);
        return { ok: true, detail: `clicked ${label} (CDP->DOM)` };
      }
      if (pos.objectId) {
        await triggerDomClickFallback(tabId, pos.objectId);
        return { ok: true, detail: `clicked ${label} (DOM-fallback)` };
      }
      await dispatchMouseClickCdp(tabId, pos.cx, pos.cy);
      return { ok: true, detail: `clicked ${label} (CDP)` };
    }

    if (kind === "type") {
      const text = String(action?.text ?? "");
      const clear = action?.clear !== false;
      return await withInputLock(tabId, async () => {
        await dispatchMouseClickCdp(tabId, pos.cx, pos.cy);
        await sendCmd(tabId, "DOM.focus", { backendNodeId: meta.backendDOMNodeId }).catch(
          () => {}
        );
        const objectId =
          pos.objectId ||
          (
            await sendCmd(tabId, "DOM.resolveNode", {
              backendNodeId: meta.backendDOMNodeId,
            }).catch(() => null)
          )?.object?.objectId;
        if (clear) {
          if (objectId) {
            await sendCmd(tabId, "Runtime.callFunctionOn", {
              objectId,
              functionDeclaration: `function() {
                this.focus?.();
                if (this.isContentEditable) {
                  const sel = window.getSelection();
                  if (sel) {
                    const range = document.createRange();
                    range.selectNodeContents(this);
                    sel.removeAllRanges();
                    sel.addRange(range);
                  }
                  return true;
                }
                if (typeof this.select === "function") {
                  try { this.select(); return true; } catch {}
                }
                const proto = this.tagName === "TEXTAREA"
                  ? window.HTMLTextAreaElement.prototype
                  : window.HTMLInputElement.prototype;
                const d = Object.getOwnPropertyDescriptor(proto, "value");
                if (d && typeof d.set === "function") d.set.call(this, "");
                else this.value = "";
                this.dispatchEvent(new Event("input", { bubbles: true }));
                return false;
              }`,
            }).catch(() => {});
            await dispatchKeyPressCdp(tabId, "Backspace").catch(() => {});
          }
        }
        if (text.length > 0) {
          await sendCmd(tabId, "Input.insertText", { text });
          if (objectId) {
            await sendCmd(tabId, "Runtime.callFunctionOn", {
              objectId,
              arguments: [{ value: text }, { value: clear }],
              functionDeclaration: `function(targetText, shouldClear) {
                if (this.tagName !== "INPUT" && this.tagName !== "TEXTAREA") return;
                const cur = String(this.value || "");
                if (cur.includes(targetText)) return;
                const next = shouldClear ? targetText : cur + targetText;
                const proto = this.tagName === "TEXTAREA"
                  ? window.HTMLTextAreaElement.prototype
                  : window.HTMLInputElement.prototype;
                const d = Object.getOwnPropertyDescriptor(proto, "value");
                if (d && typeof d.set === "function") d.set.call(this, next);
                else this.value = next;
                this.dispatchEvent(new Event("input", { bubbles: true }));
                this.dispatchEvent(new Event("change", { bubbles: true }));
              }`,
            }).catch(() => {});
          }
        }
        if (action?.pressEnter || action?.press_enter) {
          await delay(40);
          await dispatchKeyPressCdp(tabId, "Enter");
        }
        return { ok: true, detail: "typed (CDP)" };
      });
    }

    if (kind === "select") {
      const targetVal = String(action?.value ?? "").trim();
      if (meta.tag !== "select") {
        await withInputLock(tabId, async () => {
          await dispatchMouseClickCdp(tabId, pos.cx, pos.cy);
        });
        return { ok: true, detail: "clicked non-select dropdown (CDP)" };
      }
      const resolved = await sendCmd(tabId, "DOM.resolveNode", {
        backendNodeId: meta.backendDOMNodeId,
      }).catch(() => null);
      const objectId = resolved?.object?.objectId;
      if (!objectId) {
        return { ok: false, error: "无法定位原生下拉框节点" };
      }
      const res = await sendCmd(tabId, "Runtime.callFunctionOn", {
        objectId,
        returnByValue: true,
        arguments: [{ value: targetVal }],
        functionDeclaration: `function(targetVal) {
          const trim = (s) => String(s || "").replace(/\\s+/g, " ").trim();
          const opts = Array.from(this.options || []);
          const matched =
            opts.find((o) => o.value === targetVal) ||
            opts.find((o) => trim(o.textContent) === targetVal) ||
            opts.find((o) => trim(o.textContent).includes(targetVal));
          if (!matched) return { ok: false, error: "下拉框中未找到选项: " + targetVal };
          this.value = matched.value;
          this.dispatchEvent(new Event("input", { bubbles: true }));
          this.dispatchEvent(new Event("change", { bubbles: true }));
          return { ok: true, detail: "selected " + matched.value + " (CDP)" };
        }`,
      });
      return res?.result?.value || { ok: false, error: "下拉选择执行失败" };
    }

    return { ok: false, error: `CDP 不支持的动作类型: ${kind}` };
  }

  self.DiehaoCdpEngine = {
    attach,
    detach,
    detachAll,
    isAttached,
    collectSnapshotCdp,
    performActionCdp,
  };
})();
