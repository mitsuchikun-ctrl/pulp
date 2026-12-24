// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// Original and copy, one over the other, with a divider to drag. Opens where the two differ most.
import type { Backend } from "./backend";
import { h, icon, icons } from "./dom";
import { isPc } from "./platform";
import { t } from "./strings";

type Source = Parameters<Backend["renderPage"]>[0];
const SAMPLES = 5;
const PROBE = 260;
const ZOOMS = [1, 1.5, 2, 3, 4, 6];

interface Spot { page: number; x: number; y: number; score: number }

const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n));

/** Compares small renders of a few pages, tile by tile, and returns the tile that changed most. */
async function findSpot(api: Backend, before: Source, after: Source, pages: number): Promise<Spot | null> {
  const picks = [...new Set(Array.from({ length: Math.min(SAMPLES, pages) }, (_, i, all = Math.min(SAMPLES, pages)) =>
    all === 1 ? 0 : Math.round((i * (pages - 1)) / (all - 1))))];
  let best: Spot | null = null;
  for (const page of picks) {
    const [a, b] = await Promise.all([before, after].map(async (s) => createImageBitmap(await api.renderPage(s, page, PROBE))));
    const w = a.width;
    const hgt = a.height;
    const read = (bmp: ImageBitmap) => {
      const c = document.createElement("canvas");
      c.width = w;
      c.height = hgt;
      const g = c.getContext("2d", { willReadFrequently: true })!;
      g.drawImage(bmp, 0, 0, w, hgt);
      bmp.close();
      return g.getImageData(0, 0, w, hgt).data;
    };
    const [da, db] = [read(a), read(b)];
    const tile = 32;
    for (let ty = 0; ty + tile <= hgt; ty += tile / 2) {
      for (let tx = 0; tx + tile <= w; tx += tile / 2) {
        let sum = 0;
        for (let y = ty; y < ty + tile; y += 2) {
          for (let x = tx; x < tx + tile; x += 2) {
            const i = (y * w + x) * 4;
            sum += Math.abs(da[i] - db[i]) + Math.abs(da[i + 1] - db[i + 1]) + Math.abs(da[i + 2] - db[i + 2]);
          }
        }
        const score = sum / ((tile * tile) / 4) / 3;
        if (!best || score > best.score) best = { page, x: (tx + tile / 2) / w, y: (ty + tile / 2) / hgt, score };
      }
    }
  }
  return best;
}

export function openCompare(api: Backend, opts: { name: string; before: Source; after: Source; pages: number; closed: () => void }) {
  let page = 0;
  let zoom = 1;
  let split = 0.5;
  // The point of the page at the middle of the view, 0 to 1 each way.
  let cx = 0.5;
  let cy = 0.5;
  let ratio = 1.3;
  let load = 0;
  let live = true;
  const urls: string[] = [];

  const under = h("img", { alt: "", draggable: "false" });
  const over = h("img", { alt: "", draggable: "false" });
  const curtain = h("div", { class: "curtain" }, over);
  const handle = h("div", { class: "divider", role: "slider", tabindex: "0", "aria-label": t.cmp.divider, "aria-valuemin": "0", "aria-valuemax": "100" }, h("span", { class: "knob" }, icon(icons.left, 12), icon(icons.right, 12)));
  const view = h("div", { class: "view" }, under, curtain, h("span", { class: "side left" }, t.cmp.original), h("span", { class: "side right" }, t.cmp.smaller), handle);
  const note = h("p", { class: "note", role: "status" }, t.cmp.looking);
  const count = h("span", { class: "count" });
  const button = (d: string, label: string, run: () => void) => h("button", { class: "tool", "aria-label": label, title: label, onclick: run }, icon(d));
  const previous = button(icons.left, t.cmp.previous, () => go(page - 1));
  const next = button(icons.right, t.cmp.next, () => go(page + 1));
  const out = button(icons.minus, t.cmp.zoomOut, () => step(-1));
  const into = button(icons.plus, t.cmp.zoomIn, () => step(1));
  const level = h("span", { class: "count" });
  const close = h("button", { class: "primary small", onclick: () => shut() }, t.cmp.done);
  const sheet = h("dialog", { class: "compare", "aria-label": `${t.compare}: ${opts.name}` },
    h("header", { "data-tauri-drag-region": !isPc }, h("strong", { "data-tauri-drag-region": !isPc }, opts.name)),
    view,
    h("footer", {}, note, h("div", { class: "tools" }, opts.pages > 1 && h("div", { class: "group" }, previous, count, next), h("div", { class: "group" }, out, level, into), h("span", { class: "spacer" }), close)));

  const layout = () => {
    const vw = view.clientWidth;
    const vh = view.clientHeight;
    const base = Math.min(vw, vh / ratio);
    const w = base * zoom;
    const hgt = w * ratio;
    const place = (centre: number, length: number, room: number) =>
      length <= room ? (room - length) / 2 : clamp(room / 2 - centre * length, room - length, 0);
    const x = place(cx, w, vw);
    const y = place(cy, hgt, vh);
    if (w > vw) cx = (vw / 2 - x) / w;
    if (hgt > vh) cy = (vh / 2 - y) / hgt;
    for (const img of [under, over]) {
      img.style.width = `${w}px`;
      img.style.height = `${hgt}px`;
      img.style.transform = `translate(${x}px, ${y}px)`;
    }
    curtain.style.width = `${split * vw}px`;
    handle.style.transform = `translateX(${split * vw}px)`;
    handle.setAttribute("aria-valuenow", String(Math.round(split * 100)));
    count.textContent = t.cmp.page(page + 1, opts.pages);
    level.textContent = t.percent(Math.round(zoom * 100));
    // aria-disabled keeps focus where it is when the last page is reached.
    previous.setAttribute("aria-disabled", String(page === 0));
    next.setAttribute("aria-disabled", String(page >= opts.pages - 1));
    out.setAttribute("aria-disabled", String(zoom <= ZOOMS[0]));
    into.setAttribute("aria-disabled", String(zoom >= ZOOMS[ZOOMS.length - 1]));
  };

  const show = async () => {
    const mine = ++load;
    try {
      const width = Math.round(Math.min(2400, 520 * Math.min(devicePixelRatio, 2) * Math.max(zoom, 2)));
      const blobs = await Promise.all([opts.before, opts.after].map((s) => api.renderPage(s, page, width)));
      const pair = blobs.map((b) => URL.createObjectURL(b));
      const images = pair.map((src) => Object.assign(new Image(), { src }));
      await Promise.all(images.map((i) => i.decode()));
      if (mine !== load || !live) return pair.forEach((u) => URL.revokeObjectURL(u));
      urls.splice(0).forEach((u) => URL.revokeObjectURL(u));
      urls.push(...pair);
      ratio = images[0].naturalHeight / images[0].naturalWidth;
      over.src = pair[0];
      under.src = pair[1];
      layout();
    } catch {
      if (mine === load && live) note.textContent = t.cmp.failed;
    }
  };

  const go = (to: number) => {
    if (to < 0 || to >= opts.pages || to === page) return;
    page = to;
    note.textContent = "";
    layout();
    void show();
  };
  let sharpen = 0;
  const zoomTo = (to: number) => {
    zoom = clamp(to, ZOOMS[0], ZOOMS[ZOOMS.length - 1]);
    layout();
    clearTimeout(sharpen);
    sharpen = window.setTimeout(() => void show(), 220);
  };
  const step = (by: 1 | -1) => {
    const to = by > 0 ? ZOOMS.find((z) => z > zoom + 0.01) : [...ZOOMS].reverse().find((z) => z < zoom - 0.01);
    if (to) zoomTo(to);
  };
  const pan = (dx: number, dy: number) => {
    const w = under.offsetWidth || 1;
    const hgt = under.offsetHeight || 1;
    cx = clamp(cx - dx / w, 0, 1);
    cy = clamp(cy - dy / hgt, 0, 1);
    layout();
  };

  let drag: { x: number; y: number; divider: boolean } | null = null;
  view.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    drag = { x: e.clientX, y: e.clientY, divider: handle.contains(e.target as Node) };
    view.setPointerCapture(e.pointerId);
    view.classList.toggle("panning", !drag.divider);
  });
  view.addEventListener("pointermove", (e) => {
    if (!drag) return;
    if (drag.divider) {
      const r = view.getBoundingClientRect();
      split = clamp((e.clientX - r.left) / r.width, 0, 1);
      layout();
    } else pan(e.clientX - drag.x, e.clientY - drag.y);
    drag.x = e.clientX;
    drag.y = e.clientY;
  });
  const drop = () => {
    drag = null;
    view.classList.remove("panning");
  };
  view.addEventListener("pointerup", drop);
  view.addEventListener("pointercancel", drop);
  view.addEventListener("wheel", (e) => {
    e.preventDefault();
    // One notch of a Windows mouse wheel is 100 or more, against a few from a pinch.
    const turn = isPc ? clamp(e.deltaY, -25, 25) : e.deltaY;
    if (e.ctrlKey || e.metaKey) zoomTo(zoom * Math.exp(-turn * 0.01));
    else pan(-e.deltaX, -e.deltaY);
  }, { passive: false });
  // Trackpad pinches arrive as gesture events in WebKit.
  let pinch = 1;
  view.addEventListener("gesturestart", (e) => {
    e.preventDefault();
    pinch = zoom;
  });
  view.addEventListener("gesturechange", (e) => {
    e.preventDefault();
    zoomTo(pinch * (e as Event & { scale: number }).scale);
  });

  sheet.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      return shut();
    }
    // On Windows Ctrl with plus, minus or 0 zooms the pages, not the window.
    const zooming = isPc && e.ctrlKey && /^[-+=0]$/.test(e.key);
    if (e.metaKey || e.altKey || (e.ctrlKey && !zooming)) return;
    if (e.target === handle && (e.key === "ArrowLeft" || e.key === "ArrowRight" || e.key === "Home" || e.key === "End")) {
      split = e.key === "Home" ? 0 : e.key === "End" ? 1 : clamp(split + (e.key === "ArrowLeft" ? -1 : 1) * (e.shiftKey ? 0.1 : 0.02), 0, 1);
      layout();
    } else if (e.key.startsWith("Arrow")) {
      pan(e.key === "ArrowLeft" ? 40 : e.key === "ArrowRight" ? -40 : 0, e.key === "ArrowUp" ? 40 : e.key === "ArrowDown" ? -40 : 0);
    } else if (e.key === "PageDown" || e.key === "PageUp") go(page + (e.key === "PageDown" ? 1 : -1));
    else if (e.key === "+" || e.key === "=") step(1);
    else if (e.key === "-") step(-1);
    else if (e.key === "0" && zooming) zoomTo(1);
    else return;
    e.preventDefault();
  });

  const watch = new ResizeObserver(layout);
  const shut = () => {
    if (!live) return;
    live = false;
    watch.disconnect();
    clearTimeout(sharpen);
    urls.forEach((u) => URL.revokeObjectURL(u));
    sheet.close();
    sheet.remove();
    opts.closed();
  };

  sheet.addEventListener("cancel", (e) => {
    e.preventDefault();
    shut();
  });
  document.body.append(sheet);
  sheet.showModal();
  handle.focus();
  watch.observe(view);
  void show();
  void findSpot(api, opts.before, opts.after, opts.pages).then(
    (spot) => {
      if (!live) return;
      if (!spot || spot.score < 0.6) {
        note.textContent = t.cmp.same;
        return;
      }
      note.textContent = t.cmp.most;
      // Leave the view alone if the person has already moved it.
      if (page !== 0 || zoom !== 1) return;
      page = spot.page;
      zoom = 3;
      cx = spot.x;
      cy = spot.y;
      layout();
      void show();
    },
    () => live && (note.textContent = t.cmp.failed),
  );
  return shut;
}
