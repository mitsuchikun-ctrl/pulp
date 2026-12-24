// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// The size limit as a bar on a stand, like the height bar at a car park: the paper has to fit under it.
import { AIR, BAR, LYING, project } from "../geometry";
import { h } from "../dom";
import { LIMIT_MAX, LIMIT_MIN, stepLimit } from "../limit";
import { Spring, feel } from "../spring";
import { t } from "../strings";
import { size } from "../format";
import { clamp, type Paint } from "./paint";
import { drawPost } from "./press";
import type { Stack } from "./stack";

export class LimitBar {
  /** The label on the bar's end is a real control, so it can be focused, read out and grabbed. */
  readonly tag = h("div", { class: "tag" });
  /** Height of the limit itself, without the air above it. */
  z = new Spring(40, feel.snappy);
  /** 0 out of the way, 1 in place. */
  shown = new Spring(0, feel.snappy, 0.004);
  /** Lit while it is being set. */
  lit = new Spring(0, feel.snappy, 0.004);
  readonly springs = [this.z, this.shown, this.lit];
  limit: number | null = null;
  over = false;
  onStep: (bytes: number) => void = () => {};
  private usable = false;

  constructor() {
    this.tag.addEventListener("keydown", (e) => {
      if (!this.usable || this.limit === null) return;
      const up = e.key === "ArrowUp" || e.key === "ArrowRight" || e.key === "PageUp";
      const down = e.key === "ArrowDown" || e.key === "ArrowLeft" || e.key === "PageDown";
      if (e.key === "Home") this.onStep(LIMIT_MIN);
      else if (up || down) this.onStep(stepLimit(this.limit, up ? 1 : -1, e.shiftKey || e.key.startsWith("Page")));
      else return;
      e.preventDefault();
    });
    this.setUsable(false);
  }

  setLimit(bytes: number | null) {
    this.limit = bytes;
    if (bytes === null) return;
    this.tag.textContent = t.barLabel(size(bytes, 2));
    this.tag.setAttribute("aria-valuenow", String(bytes));
    this.tag.setAttribute("aria-valuetext", size(bytes, 2));
  }

  /** A slider while it can be moved; a plain sign, silent to VoiceOver, otherwise. */
  setUsable(on: boolean) {
    this.usable = on;
    const set = { role: "slider", tabindex: "0", "aria-label": t.bar, "aria-orientation": "vertical", "aria-valuemin": String(LIMIT_MIN), "aria-valuemax": String(LIMIT_MAX) };
    for (const [name, value] of Object.entries(set)) on ? this.tag.setAttribute(name, value) : this.tag.removeAttribute(name);
    this.tag.toggleAttribute("aria-hidden", false);
    if (!on) this.tag.setAttribute("aria-hidden", "true");
    this.tag.classList.toggle("usable", on);
  }

  /** Both ends of the bar's middle line, from the middle of the ground. */
  ends(s: Stack, z = this.z.x) {
    const mid = z + AIR + BAR / 2;
    return { a: project(LYING, -s.w - 27, s.h, mid), b: project(LYING, s.w + 20, s.h, mid) };
  }

  hit(s: Stack, x: number, y: number) {
    if (!this.usable || this.shown.x < 0.5) return false;
    const { a, b } = this.ends(s);
    if (x < a[0] - 4 || x > b[0] + 8) return false;
    return Math.abs(y - (a[1] + ((b[1] - a[1]) * (x - a[0])) / (b[0] - a[0]))) < 11;
  }

  /** Origin: the middle of the ground under the paper. */
  draw(p: Paint, s: Stack) {
    const show = clamp(this.shown.x, 0, 1);
    if (show < 0.01) return;
    const { ctx } = p;
    const { a, b } = this.ends(s);
    ctx.save();
    ctx.globalAlpha *= show;
    const tall = Math.max(s.scale.full, this.z.x) + AIR + BAR + 9;
    drawPost(p, -s.w - 20, s.h, tall);
    drawPost(p, s.w + 20, s.h, tall);
    // Stepping aside, it parts in the middle and slides out past its posts.
    const part = (1 - show) * 34;
    const slope = (b[1] - a[1]) / (b[0] - a[0]);
    const m = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
    const lines = part > 0.5
      ? [[a[0] - part, a[1] - part * slope, m[0] - part, m[1] - part * slope], [m[0] + part, m[1] + part * slope, b[0] + part, b[1] + part * slope]]
      : [[a[0], a[1], b[0], b[1]]];
    const stroke = (width: number, colour: string, down = 0) => {
      ctx.lineWidth = width;
      ctx.strokeStyle = colour;
      ctx.beginPath();
      for (const [x0, y0, x1, y1] of lines) {
        ctx.moveTo(x0, y0 + down);
        ctx.lineTo(x1, y1 + down);
      }
      ctx.stroke();
    };
    ctx.lineCap = "round";
    const thick = BAR * LYING.z;
    const main = this.over ? p.colour.over : p.colour.ink;
    stroke(thick + 2 + this.lit.x * 2.5, p.alpha("on-ink", 0.85));
    stroke(thick, main);
    stroke(1, p.alpha("on-ink", 0.28), -1.2);
    ctx.restore();
  }

  /** Puts the label on the bar's left end. `x`, `y` in CSS pixels. */
  place(x: number, y: number, seen: number) {
    const show = clamp(this.shown.x, 0, 1) * seen;
    this.tag.hidden = show < 0.02 || this.limit === null;
    this.tag.style.opacity = String(show);
    this.tag.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) translate(-100%, -50%)`;
    this.tag.classList.toggle("over", this.over);
  }
}
