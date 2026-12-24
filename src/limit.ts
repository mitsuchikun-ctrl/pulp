// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// The number in "Make it under 2 MB": type it, drag it, or step it with the arrow keys.
import { h, icon, icons } from "./dom";
import { KB, MB, num, size, unitName, type Unit } from "./format";
import { t } from "./strings";

export const PRESETS = [1, 2, 5, 10, 20].map((n) => n * MB);
export const LIMIT_MIN = 20 * KB;
export const LIMIT_MAX = 2000 * MB;
const DETENTS = [100 * KB, 200 * KB, 500 * KB, ...PRESETS, 50 * MB, 100 * MB];

/** A number a person would choose, near `bytes`. */
export function tidy(bytes: number): number {
  bytes = Math.min(LIMIT_MAX, Math.max(LIMIT_MIN, bytes));
  if (bytes < 0.995 * MB) {
    const kb = bytes / KB;
    return Math.round(kb < 100 ? kb / 5 : kb / 10) * (kb < 100 ? 5 : 10) * KB;
  }
  const mb = bytes / MB;
  return Math.round((mb < 10 ? Math.round(mb * 10) / 10 : Math.round(mb)) * MB);
}

const snap = (bytes: number) => DETENTS.find((d) => Math.abs(Math.log(bytes / d)) < 0.045) ?? tidy(bytes);

/** One press of an arrow key; `big` doubles or halves. */
export function stepLimit(bytes: number, direction: 1 | -1, big: boolean): number {
  if (big) return snap(bytes * (direction > 0 ? 2 : 0.5));
  const below = direction < 0;
  const by = bytes < MB || (below && bytes === MB) ? (bytes <= 100 * KB && (below || bytes < 100 * KB) ? 5 * KB : 10 * KB)
    : bytes < 5 * MB || (below && bytes === 5 * MB) ? MB / 10
    : bytes < 20 * MB || (below && bytes === 20 * MB) ? MB / 2
    : MB;
  return tidy(bytes + direction * by);
}

export class LimitControl {
  readonly element: HTMLElement;
  readonly input: HTMLInputElement;
  private unitPicker: HTMLSelectElement;
  private unit: Unit;

  constructor(
    private bytes: number,
    private changed: (bytes: number) => void,
    private adjusting: (on: boolean) => void,
    private submit: () => void,
  ) {
    this.unit = bytes < MB ? "KB" : "MB";
    this.input = h("input", { type: "text", inputmode: "decimal", role: "spinbutton", autocomplete: "off", spellcheck: "false", class: "number" });
    const grip = h("span", { class: "grip", "aria-hidden": "true" }, icon(icons.grip, 14));
    const well = h("span", { class: "well" }, this.input, grip);
    this.unitPicker = h("select", { class: "unit" }, h("option", { value: "KB" }), h("option", { value: "MB" }));
    this.element = h("span", { class: "limit" }, well, h("span", { class: "unit-wrap" }, this.unitPicker, icon("M4.5 6.5L8 10l3.5-3.5", 14)));
    this.show();

    this.input.addEventListener("focus", () => {
      this.adjusting(true);
      this.input.select();
    });
    this.input.addEventListener("blur", () => {
      this.adjusting(false);
      this.show();
    });
    this.input.addEventListener("input", () => this.typed());
    this.input.addEventListener("keydown", (e) => {
      if (e.key === "ArrowUp" || e.key === "ArrowDown") {
        e.preventDefault();
        this.set(stepLimit(this.bytes, e.key === "ArrowUp" ? 1 : -1, e.shiftKey));
      } else if (e.key === "Enter") {
        e.preventDefault();
        e.stopPropagation();
        this.show();
        this.submit();
      }
    });
    this.unitPicker.addEventListener("change", () => {
      // Someone who picks KB has a KB number in mind: keep the limit, in the new unit, ready to be typed over.
      this.unit = this.unitPicker.value as Unit;
      this.show(true);
      this.input.focus();
    });
    this.drag(well);
  }

  /** Names and units in the language in use, and the number written its way. */
  words() {
    this.input.setAttribute("aria-label", t.limit);
    this.unitPicker.setAttribute("aria-label", t.unit);
    for (const option of this.unitPicker.options) option.textContent = unitName(option.value as Unit);
    this.show(true);
  }

  /** Moves the limit and tells the app; `quiet` when the app already knows. */
  set(bytes: number, quiet = false) {
    this.bytes = bytes;
    this.unit = bytes < MB ? "KB" : "MB";
    this.show();
    if (!quiet) this.changed(bytes);
  }

  private show(keepUnit = false) {
    if (!keepUnit && this.bytes < MB) this.unit = "KB";
    const n = this.bytes / (this.unit === "KB" ? KB : MB);
    this.input.value = num(n);
    this.unitPicker.value = this.unit;
    this.describe();
  }

  private describe() {
    this.input.setAttribute("aria-valuenow", String(this.bytes));
    this.input.setAttribute("aria-valuemin", String(LIMIT_MIN));
    this.input.setAttribute("aria-valuemax", String(LIMIT_MAX));
    this.input.setAttribute("aria-valuetext", size(this.bytes, 2));
    this.input.style.width = `${Math.max(1.4, this.input.value.length * 0.62 + 0.25)}em`;
  }

  private typed() {
    // A Japanese or Chinese keyboard may give full-width digits. Units may be typed as any language writes them.
    const m = /^\s*(\d+(?:[.,]\d*)?|[.,]\d+)\s*([kmgкмг])?[boб]?\s*$/i.exec(this.input.value.normalize("NFKC"));
    this.input.toggleAttribute("aria-invalid", !m && this.input.value.trim() !== "");
    if (!m) return this.describe();
    const letter = m[2]?.toLowerCase().replace("к", "k").replace("м", "m").replace("г", "g");
    if (letter === "k" || letter === "m") this.unit = letter === "k" ? "KB" : "MB";
    const factor = letter === "g" ? 1024 * MB : this.unit === "KB" ? KB : MB;
    const bytes = parseFloat(m[1].replace(",", ".")) * factor;
    if (!(bytes > 0)) return this.describe();
    this.bytes = Math.round(Math.min(LIMIT_MAX, Math.max(LIMIT_MIN, bytes)));
    this.unitPicker.value = this.unit;
    this.describe();
    this.changed(this.bytes);
  }

  private drag(well: HTMLElement) {
    let from: { y: number; bytes: number; moved: boolean } | null = null;
    well.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      from = { y: e.clientY, bytes: this.bytes, moved: false };
      // A press may become a drag, so hold the caret back until it proves to be a click.
      if (document.activeElement !== this.input) e.preventDefault();
      well.setPointerCapture(e.pointerId);
    });
    well.addEventListener("pointermove", (e) => {
      if (!from) return;
      const up = from.y - e.clientY;
      if (!from.moved && Math.abs(up) < 4) return;
      if (!from.moved) {
        from.moved = true;
        well.classList.add("dragging");
        this.adjusting(true);
      }
      const next = snap(from.bytes * Math.exp(up * 0.014));
      if (next !== this.bytes) this.set(next);
    });
    const end = () => {
      if (!from) return;
      if (from.moved) {
        well.classList.remove("dragging");
        this.adjusting(document.activeElement === this.input);
      } else this.input.focus();
      from = null;
    };
    well.addEventListener("pointerup", end);
    well.addEventListener("pointercancel", end);
  }
}
