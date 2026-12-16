export interface LiquidRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface LiquidLensOptions {
  axis: "x" | "y";
  goo?: boolean;
  stiffness?: number;
  damping?: number;
  itemSelector: string;
  activeSelector: string;
  iconSelector?: string;
  onSelect: (itemEl: HTMLElement, index: number) => void;
}

interface PersistedLensState {
  index: number;
  rect: LiquidRect;
}

const persistedLensMap = new Map<string, PersistedLensState>();
const activeLensCleanup = new Map<string, () => void>();
const activeMorphRafs = new WeakMap<HTMLElement, number>();

let cachedReducedMotionQuery: MediaQueryList | null = null;
function getReducedMotionQuery(): MediaQueryList | null {
  if (!cachedReducedMotionQuery && typeof window !== "undefined" && window.matchMedia) {
    cachedReducedMotionQuery = window.matchMedia("(prefers-reduced-motion: reduce)");
  }
  return cachedReducedMotionQuery;
}

export function isLiquidReducedMotion(): boolean {
  const mq = getReducedMotionQuery();
  return Boolean(mq?.matches) || document.documentElement.dataset.reduceMotion === "true";
}

export function isLiquidPerfMode(): boolean {
  return document.documentElement.dataset.perfMode === "true";
}

export function ensureGooFilter(): void {
  if (document.getElementById("lg-goo-filter")) return;
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("aria-hidden", "true");
  svg.style.cssText = "position:absolute;width:0;height:0;overflow:hidden;pointer-events:none;";
  svg.innerHTML = `
    <defs>
      <filter id="lg-goo-filter">
        <feGaussianBlur in="SourceGraphic" stdDeviation="5.5" result="blur" />
        <feColorMatrix in="blur" mode="matrix"
          values="1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 22 -9" result="goo" />
        <feComposite in="SourceGraphic" in2="goo" operator="atop" />
      </filter>
    </defs>`;
  document.body.appendChild(svg);
}

export function attachLiquidLens(
  container: HTMLElement | null,
  key: string,
  opts: LiquidLensOptions
): void {
  activeLensCleanup.get(key)?.();
  activeLensCleanup.delete(key);
  if (!container) return;

  const items = Array.from(container.querySelectorAll<HTMLElement>(opts.itemSelector));
  if (items.length === 0) return;

  if (opts.goo && !isLiquidPerfMode()) {
    ensureGooFilter();
    container.dataset.lgGoo = "true";
  } else {
    delete container.dataset.lgGoo;
  }
  container.dataset.lgLensAxis = opts.axis;

  const layer = document.createElement("div");
  layer.className = "lg-lens-layer";
  const tailEl = document.createElement("div");
  tailEl.className = "lg-lens-tail";
  const lensEl = document.createElement("div");
  lensEl.className = "lg-lens";
  layer.append(tailEl, lensEl);
  container.prepend(layer);

  const icons = items.map((el) =>
    opts.iconSelector ? el.querySelector<HTMLElement>(opts.iconSelector) ?? el : el
  );

  let rects: LiquidRect[] = [];
  const measure = (): void => {
    const base = container.getBoundingClientRect();
    rects = items.map((el) => {
      const r = el.getBoundingClientRect();
      return { x: r.left - base.left, y: r.top - base.top, w: r.width, h: r.height };
    });
  };
  measure();

  const activeIdxRaw = items.findIndex((el) => el.matches(opts.activeSelector));
  const targetIndex = activeIdxRaw >= 0 ? activeIdxRaw : 0;
  const targetRect = rects[targetIndex];
  if (!targetRect || targetRect.w <= 0 || targetRect.h <= 0) {
    layer.remove();
    return;
  }

  const baseW = Math.max(1, targetRect.w);
  const baseH = Math.max(1, targetRect.h);
  lensEl.style.width = `${baseW}px`;
  lensEl.style.height = `${baseH}px`;
  tailEl.style.width = `${baseW}px`;
  tailEl.style.height = `${baseH}px`;

  const prev = persistedLensMap.get(key);
  let cur: LiquidRect =
    prev && prev.rect.w > 0 && prev.rect.h > 0 && !isLiquidReducedMotion()
      ? { ...prev.rect }
      : { ...targetRect };
  const origin: LiquidRect = { ...cur };
  const vel: LiquidRect = { x: 0, y: 0, w: 0, h: 0 };
  let target: LiquidRect = { ...targetRect };
  let activeIndex = targetIndex;
  let squash = 0;
  let rafId = 0;
  let lastTime = 0;

  let dragging = false;
  let dragMoved = false;
  let dragStartClient = 0;
  let dragStartPos = 0;
  let suppressNextClick = false;
  let wheelAccum = 0;
  let destroyed = false;

  const paint = (sx: number, sy: number, gooStrength: number): void => {
    const scaleW = (cur.w / baseW) * sx;
    const scaleH = (cur.h / baseH) * sy;
    const cx = cur.x + (cur.w - baseW) / 2;
    const cy = cur.y + (cur.h - baseH) / 2;
    lensEl.style.transform = `translate3d(${cx}px, ${cy}px, 0) scale(${scaleW}, ${scaleH})`;

    if (gooStrength > 0.02) {
      const tx = origin.x + (cur.x - origin.x) * 0.22 + (origin.w - baseW) / 2;
      const ty = origin.y + (cur.y - origin.y) * 0.22 + (origin.h - baseH) / 2;
      const tScale = 0.35 + gooStrength * 0.55;
      tailEl.style.opacity = String(Math.min(1, gooStrength * 1.1));
      tailEl.style.transform = `translate3d(${tx}px, ${ty}px, 0) scale(${(origin.w / baseW) * tScale}, ${(origin.h / baseH) * tScale})`;
    } else {
      tailEl.style.opacity = "0";
    }
    persistedLensMap.set(key, { index: activeIndex, rect: { ...cur } });
  };

  const updateIconMagnify = (): void => {
    if (isLiquidReducedMotion()) return;
    const lensCenter = opts.axis === "x" ? cur.x + cur.w / 2 : cur.y + cur.h / 2;
    for (let i = 0; i < icons.length; i++) {
      const r = rects[i];
      if (!r) continue;
      const itemCenter = opts.axis === "x" ? r.x + r.w / 2 : r.y + r.h / 2;
      const span = Math.max(24, opts.axis === "x" ? r.w : r.h);
      const ratio = Math.max(0, 1 - Math.abs(lensCenter - itemCenter) / span);
      const scale = 1 + ratio * 0.1;
      icons[i].style.transform = scale > 1.002 ? `scale(${scale.toFixed(3)})` : "";
    }
  };

  const stopLoop = (): void => {
    if (rafId) {
      cancelAnimationFrame(rafId);
      rafId = 0;
    }
  };

  const tick = (now: number): void => {
    if (destroyed) return;
    const dt = Math.min(0.032, Math.max(0.001, (now - lastTime) / 1000));
    lastTime = now;

    const kBase = opts.stiffness ?? 440;
    const cBase = opts.damping ?? 26;
    const k = isLiquidPerfMode() ? kBase * 1.9 : kBase;
    const c = isLiquidPerfMode() ? cBase * 1.55 : cBase;

    const step = (prop: keyof LiquidRect): void => {
      const disp = cur[prop] - target[prop];
      const acc = -k * disp - c * vel[prop];
      vel[prop] += acc * dt;
      cur[prop] += vel[prop] * dt;
    };
    step("x");
    step("y");
    step("w");
    step("h");

    const speed = opts.axis === "x" ? Math.abs(vel.x) : Math.abs(vel.y);
    const stretch = Math.min(0.24, speed / 2200);
    const dist =
      opts.axis === "x" ? Math.abs(cur.x - target.x) : Math.abs(cur.y - target.y);

    if (dist < 4 && speed > 40) {
      squash = Math.min(0.08, speed / 3200);
    }
    squash *= Math.pow(0.04, dt);

    const along = 1 + stretch - squash;
    const cross = 1 - stretch * 0.45 + squash * 0.65;
    const sx = opts.axis === "x" ? along : cross;
    const sy = opts.axis === "x" ? cross : along;

    const totalDist = Math.max(1, Math.hypot(target.x - origin.x, target.y - origin.y));
    const travel = Math.hypot(cur.x - origin.x, cur.y - origin.y);
    const gooStrength =
      opts.goo && !isLiquidPerfMode() && !dragging
        ? Math.max(0, 1 - travel / Math.min(totalDist, 140)) * Math.min(1, speed / 180)
        : 0;

    paint(sx, sy, gooStrength);
    updateIconMagnify();

    const settled =
      !dragging &&
      dist < 0.25 &&
      Math.abs(cur.w - target.w) < 0.25 &&
      Math.abs(cur.h - target.h) < 0.25 &&
      speed < 2 &&
      squash < 0.002;

    if (settled) {
      cur = { ...target };
      vel.x = 0;
      vel.y = 0;
      vel.w = 0;
      vel.h = 0;
      paint(1, 1, 0);
      updateIconMagnify();
      stopLoop();
      return;
    }

    rafId = requestAnimationFrame(tick);
  };

  const startLoop = (): void => {
    if (rafId || destroyed) return;
    lastTime = performance.now();
    rafId = requestAnimationFrame(tick);
  };

  const nearestIndex = (): number => {
    const center = opts.axis === "x" ? cur.x + cur.w / 2 : cur.y + cur.h / 2;
    let best = 0;
    let bestDist = Infinity;
    for (let i = 0; i < rects.length; i++) {
      const r = rects[i];
      const c = opts.axis === "x" ? r.x + r.w / 2 : r.y + r.h / 2;
      const d = Math.abs(c - center);
      if (d < bestDist) {
        bestDist = d;
        best = i;
      }
    }
    return best;
  };

  const movedFromPrev =
    Math.hypot(cur.x - target.x, cur.y - target.y) > 0.5 ||
    Math.abs(cur.w - target.w) > 0.5 ||
    Math.abs(cur.h - target.h) > 0.5;

  if (isLiquidReducedMotion() || !movedFromPrev) {
    cur = { ...target };
    paint(1, 1, 0);
    updateIconMagnify();
  } else {
    paint(1, 1, 0);
    updateIconMagnify();
    startLoop();
  }

  const onClickCapture = (e: MouseEvent): void => {
    if (suppressNextClick) {
      suppressNextClick = false;
      e.preventDefault();
      e.stopPropagation();
    }
  };

  const onPointerDown = (e: PointerEvent): void => {
    if (e.button !== 0 || isLiquidReducedMotion()) return;
    dragging = true;
    dragMoved = false;
    dragStartClient = opts.axis === "x" ? e.clientX : e.clientY;
    dragStartPos = opts.axis === "x" ? cur.x : cur.y;
  };

  const onPointerMove = (e: PointerEvent): void => {
    if (!dragging) return;
    const delta = (opts.axis === "x" ? e.clientX : e.clientY) - dragStartClient;
    if (!dragMoved && Math.abs(delta) > 6) {
      dragMoved = true;
      measure();
      stopLoop();
      container.setPointerCapture?.(e.pointerId);
    }
    if (!dragMoved) return;

    const first = rects[0];
    const last = rects[rects.length - 1];
    if (opts.axis === "x") {
      const clamped = Math.max(first.x, Math.min(last.x, dragStartPos + delta));
      vel.x = (clamped - cur.x) * 35;
      cur.x = clamped;
    } else {
      const clamped = Math.max(first.y, Math.min(last.y, dragStartPos + delta));
      vel.y = (clamped - cur.y) * 35;
      cur.y = clamped;
    }
    target = { ...cur };
    paint(1, 1, 0);
    updateIconMagnify();
  };

  const endDrag = (e: PointerEvent): void => {
    if (!dragging) return;
    dragging = false;
    try {
      if (container.hasPointerCapture?.(e.pointerId)) {
        container.releasePointerCapture(e.pointerId);
      }
    } catch {}
    if (dragMoved) {
      suppressNextClick = true;
      window.setTimeout(() => {
        suppressNextClick = false;
      }, 120);
      const nextIdx = nearestIndex();
      activeIndex = nextIdx;
      persistedLensMap.set(key, { index: nextIdx, rect: { ...cur } });
      if (nextIdx !== targetIndex) {
        opts.onSelect(items[nextIdx], nextIdx);
      } else {
        target = { ...rects[nextIdx] };
        startLoop();
      }
    }
  };

  const onWheel = (e: WheelEvent): void => {
    const delta = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
    if (!delta) return;
    e.preventDefault();
    wheelAccum += delta;
    if (Math.abs(wheelAccum) >= 34) {
      const dir = wheelAccum > 0 ? 1 : -1;
      wheelAccum = 0;
      const nextIdx = Math.max(0, Math.min(items.length - 1, activeIndex + dir));
      if (nextIdx !== activeIndex) {
        persistedLensMap.set(key, { index: activeIndex, rect: { ...cur } });
        opts.onSelect(items[nextIdx], nextIdx);
      }
    }
  };

  container.addEventListener("click", onClickCapture, true);
  container.addEventListener("pointerdown", onPointerDown);
  container.addEventListener("pointermove", onPointerMove);
  container.addEventListener("pointerup", endDrag);
  container.addEventListener("pointercancel", endDrag);
  container.addEventListener("wheel", onWheel, { passive: false });

  activeLensCleanup.set(key, () => {
    destroyed = true;
    stopLoop();
    container.removeEventListener("click", onClickCapture, true);
    container.removeEventListener("pointerdown", onPointerDown);
    container.removeEventListener("pointermove", onPointerMove);
    container.removeEventListener("pointerup", endDrag);
    container.removeEventListener("pointercancel", endDrag);
    container.removeEventListener("wheel", onWheel);
  });
}

function cubicBezierY(t: number, p1x: number, p1y: number, p2x: number, p2y: number): number {
  const cx = 3 * p1x;
  const bx = 3 * (p2x - p1x) - cx;
  const ax = 1 - cx - bx;
  const cy = 3 * p1y;
  const by = 3 * (p2y - p1y) - cy;
  const ay = 1 - cy - by;
  let u = t;
  for (let i = 0; i < 5; i++) {
    const x = ((ax * u + bx) * u + cx) * u - t;
    const dx = (3 * ax * u + 2 * bx) * u + cx;
    if (Math.abs(dx) < 1e-5) break;
    u -= x / dx;
  }
  u = Math.max(0, Math.min(1, u));
  return ((ay * u + by) * u + cy) * u;
}

function cancelMorph(el: HTMLElement): void {
  const id = activeMorphRafs.get(el);
  if (id) {
    cancelAnimationFrame(id);
    activeMorphRafs.delete(el);
  }
}

export function animateModalMorphOpen(
  cardEl: HTMLElement | null,
  triggerRect: DOMRect | null
): void {
  if (!cardEl) return;
  cancelMorph(cardEl);
  cardEl.classList.add("lg-morph-card");

  if (isLiquidReducedMotion()) {
    cardEl.style.transform = "";
    cardEl.style.opacity = "";
    cardEl.classList.add("lg-morph-ready");
    return;
  }

  cardEl.classList.remove("lg-morph-ready");
  cardEl.style.transformOrigin = "top left";
  cardEl.style.transform = "none";

  const targetRect = cardEl.getBoundingClientRect();
  const fromRect =
    triggerRect && triggerRect.width > 0 && triggerRect.height > 0
      ? triggerRect
      : new DOMRect(
          targetRect.left + targetRect.width * 0.25,
          targetRect.top + targetRect.height * 0.25,
          targetRect.width * 0.5,
          targetRect.height * 0.5
        );

  const dx = fromRect.left - targetRect.left;
  const dy = fromRect.top - targetRect.top;
  const sx = Math.max(0.08, Math.min(1, fromRect.width / Math.max(1, targetRect.width)));
  const sy = Math.max(0.08, Math.min(1, fromRect.height / Math.max(1, targetRect.height)));

  const duration = isLiquidPerfMode() ? 150 : 280;
  const contentDelay = isLiquidPerfMode() ? 35 : 90;
  const start = performance.now();
  let contentReady = false;

  const frame = (now: number): void => {
    const elapsed = now - start;
    const t = Math.min(1, elapsed / duration);
    const p = cubicBezierY(t, 0.2, 0.8, 0.2, 1);

    const x = dx * (1 - p);
    const y = dy * (1 - p);
    const curSx = sx + (1 - sx) * p;
    const curSy = sy + (1 - sy) * p;
    cardEl.style.transform = `translate3d(${x}px, ${y}px, 0) scale(${curSx}, ${curSy})`;
    cardEl.style.opacity = String(Math.min(1, p * 1.35));

    if (!contentReady && elapsed >= contentDelay) {
      contentReady = true;
      cardEl.classList.add("lg-morph-ready");
    }

    if (t < 1) {
      activeMorphRafs.set(cardEl, requestAnimationFrame(frame));
    } else {
      cardEl.style.transform = "";
      cardEl.style.opacity = "";
      cardEl.style.transformOrigin = "";
      cardEl.classList.add("lg-morph-ready");
      activeMorphRafs.delete(cardEl);
    }
  };

  activeMorphRafs.set(cardEl, requestAnimationFrame(frame));
}

export function animateModalMorphClose(
  cardEl: HTMLElement | null,
  triggerRect: DOMRect | null
): Promise<void> {
  if (!cardEl || isLiquidReducedMotion()) {
    return Promise.resolve();
  }
  cancelMorph(cardEl);
  cardEl.classList.remove("lg-morph-ready");
  cardEl.style.transformOrigin = "top left";
  cardEl.style.transform = "none";

  const targetRect = cardEl.getBoundingClientRect();
  const toRect =
    triggerRect && triggerRect.width > 0 && triggerRect.height > 0
      ? triggerRect
      : new DOMRect(
          targetRect.left + targetRect.width * 0.35,
          targetRect.top + targetRect.height * 0.35,
          targetRect.width * 0.3,
          targetRect.height * 0.3
        );

  const dx = toRect.left - targetRect.left;
  const dy = toRect.top - targetRect.top;
  const sx = Math.max(0.08, Math.min(1, toRect.width / Math.max(1, targetRect.width)));
  const sy = Math.max(0.08, Math.min(1, toRect.height / Math.max(1, targetRect.height)));
  const duration = isLiquidPerfMode() ? 110 : 210;
  const start = performance.now();

  return new Promise<void>((resolve) => {
    const frame = (now: number): void => {
      const t = Math.min(1, (now - start) / duration);
      const p = cubicBezierY(t, 0.2, 0.8, 0.2, 1);

      const x = dx * p;
      const y = dy * p;
      const curSx = 1 + (sx - 1) * p;
      const curSy = 1 + (sy - 1) * p;
      cardEl.style.transform = `translate3d(${x}px, ${y}px, 0) scale(${curSx}, ${curSy})`;
      cardEl.style.opacity = String(Math.max(0, 1 - p * 1.15));

      if (t < 1) {
        activeMorphRafs.set(cardEl, requestAnimationFrame(frame));
      } else {
        activeMorphRafs.delete(cardEl);
        resolve();
      }
    };
    activeMorphRafs.set(cardEl, requestAnimationFrame(frame));
  });
}
