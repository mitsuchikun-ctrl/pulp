// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// Lines and words around a stack: how thick it is, how thick it was, and how thick it may become.
import { LYING, project, type Point } from "../geometry";
import { polygon, type Colour, type Paint } from "./paint";
import type { Stack } from "./stack";

/** Two lines at most: a quiet one and the figure. */
export interface Label { text: string; over?: string }

/** Where measures stand: just outside the base plate. */
export const measureAt = (s: Stack) => (s.w + 27) * LYING.c - (s.h + 20) * LYING.s + 6;

/** A measure beside the stack, from the ground to a height. */
export function drawMeasure(p: Paint, s: Stack, side: 1 | -1, z: number, label: Label, look: { big?: boolean; colour?: Colour; dashed?: boolean } = {}) {
  const { ctx } = p;
  const x = measureAt(s) * side;
  // It starts level with the corner it measures.
  const foot = project(LYING, side * s.w, side * s.h)[1];
  const top = foot - z * LYING.z;
  ctx.save();
  ctx.strokeStyle = ctx.fillStyle = p.colour[look.colour ?? "text"];
  ctx.lineWidth = look.big ? 1.6 : 1.3;
  if (look.dashed) ctx.setLineDash([3, 3]);
  ctx.beginPath();
  ctx.moveTo(x, foot);
  ctx.lineTo(x, top);
  ctx.stroke();
  ctx.setLineDash([]);
  ctx.beginPath();
  for (const y of [foot, top]) {
    ctx.moveTo(x - 4.5, y);
    ctx.lineTo(x + 4.5, y);
  }
  ctx.stroke();
  ctx.textAlign = side > 0 ? "left" : "right";
  ctx.textBaseline = "middle";
  const tx = x + side * 9;
  const mid = (foot + top) / 2;
  ctx.font = p.font(look.big ? 21 : 15, look.big ? 700 : 600);
  ctx.fillText(label.text, tx, mid + (label.over ? 7 : 0));
  if (label.over) {
    ctx.font = p.font(12, 500);
    ctx.fillText(label.over, tx, mid - 9);
  }
  ctx.restore();
}

/** The thickness it had, drawn as an empty box above what is left. */
export function drawGhost(p: Paint, s: Stack, from: number, to: number) {
  if (to - from < 1.5) return;
  const { ctx } = p;
  const top = s.outline(to);
  ctx.save();
  polygon(ctx, top);
  ctx.fillStyle = p.alpha("text-2", 0.05);
  ctx.fill();
  ctx.setLineDash([4, 4]);
  ctx.lineWidth = 1.2;
  ctx.strokeStyle = p.alpha("text-2", 0.85);
  ctx.stroke();
  // The far edge would run through the page, so only the three near ones come down.
  ctx.beginPath();
  for (const [x, y] of [[-s.w, -s.h], [-s.w, s.h], [s.w, s.h]]) {
    ctx.moveTo(...project(LYING, x, y, to));
    ctx.lineTo(...project(LYING, x, y, from));
  }
  ctx.stroke();
  ctx.restore();
}

/** A height marked around the stack's sides; `barred` when the limit bar already marks the front. What is above it fades when it is to go, or turns red when it stayed. */
export function drawCut(p: Paint, s: Stack, z: number, top: number, look: "goes" | "stayed" | "line", barred = false) {
  if (z >= top - 0.5) return;
  const { ctx } = p;
  ctx.save();
  if (look !== "line") {
    polygon(ctx, s.sides(z, top));
    ctx.fillStyle = look === "goes" ? p.alpha("bg", 0.34) : p.alpha("over-line", 0.42);
    ctx.fill();
  }
  if (look === "stayed") {
    polygon(ctx, s.outline(top));
    ctx.fillStyle = p.alpha("over-line", 0.1);
    ctx.fill();
  }
  const w = s.w + 0.6;
  const h = s.h + 0.6;
  const line: Point[] = [project(LYING, -w, -h, z), project(LYING, -w, h, z)];
  if (!barred) line.push(project(LYING, w, h, z));
  ctx.beginPath();
  for (const [x, y] of line) ctx.lineTo(x, y);
  // Light under dark, so it shows on paper in both themes.
  ctx.lineWidth = 3;
  ctx.strokeStyle = "rgba(255,255,255,.7)";
  ctx.stroke();
  ctx.setLineDash([4.5, 3.5]);
  ctx.lineWidth = 1.4;
  ctx.strokeStyle = look === "stayed" ? p.colour["over-line"] : "#16181a";
  ctx.stroke();
  ctx.restore();
}
