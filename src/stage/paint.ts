// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// What every part of the stage draws with: the context, the colours, and pictures kept from frame to frame.
import { LYING } from "../geometry";

export interface Box { x: number; y: number; w: number; h: number }

const COLOURS = ["deck", "deck-top", "deck-lip", "text", "text-2", "ink", "on-ink", "pad", "pad-hi", "pad-lo", "pad-rim", "arm", "arm-lo",
  "over", "over-line", "paper", "paper-line", "edge", "bg", "shade", "line"] as const;
export type Colour = (typeof COLOURS)[number];

export const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n));
export const mix = (a: number, b: number, t: number) => a + (b - a) * t;

export class Paint {
  colour = {} as Record<Colour, string>;
  /** Device pixels to one world unit. */
  k = 1;
  /** CSS pixels to one world unit. */
  scale = 1;
  private kept = new Map<string, HTMLCanvasElement>();
  private face = "system-ui, sans-serif";

  constructor(readonly ctx: CanvasRenderingContext2D) {
    this.readColours();
  }

  /** Kept as #rrggbb; the built style sheet shortens some to #rgb. */
  readColours() {
    const css = getComputedStyle(document.documentElement);
    this.face = css.getPropertyValue("--rounded").trim();
    for (const name of COLOURS) this.colour[name] = css.getPropertyValue(`--${name}`).trim().replace(/^#(.)(.)(.)$/, "#$1$1$2$2$3$3");
    this.kept.clear();
  }

  setScale(scale: number, dpr: number) {
    if (scale * dpr !== this.k) this.kept.clear();
    this.scale = scale;
    this.k = scale * dpr;
  }

  /** Paints once, at the size it is shown, and stamps the picture from then on. Blurs are only ever drawn this way. */
  stamp(key: string, box: Box, draw: (g: CanvasRenderingContext2D) => void) {
    let c = this.kept.get(key);
    if (!c) {
      c = document.createElement("canvas");
      c.width = Math.ceil(box.w * this.k);
      c.height = Math.ceil(box.h * this.k);
      const g = c.getContext("2d")!;
      g.setTransform(c.width / box.w, 0, 0, c.height / box.h, (-box.x * c.width) / box.w, (-box.y * c.height) / box.h);
      draw(g);
      this.kept.set(key, c);
    }
    this.ctx.drawImage(c, box.x, box.y, box.w, box.h);
  }

  /** A colour token with an opacity. */
  alpha(name: Colour, a: number) {
    const n = parseInt(this.colour[name].slice(1), 16);
    return `rgba(${n >> 16},${(n >> 8) & 255},${n & 255},${a})`;
  }

  /** Words keep a readable size on screen however small the stage is drawn. */
  font(px: number, weight = 600) {
    return `${weight} ${Math.max(px, 11.5 / this.scale)}px ${this.face}`;
  }

  /** Canvas shadows ignore the transform, so they are scaled here. */
  shadow(g: CanvasRenderingContext2D, blur: number, x: number, y: number, colour: string) {
    g.shadowColor = colour;
    g.shadowBlur = blur * this.k;
    g.shadowOffsetX = x * this.k;
    g.shadowOffsetY = y * this.k;
  }
}

/** Lays the context's own axes on the ground plane, so flat shapes can be drawn as if from above. */
export const onGround = (g: CanvasRenderingContext2D) => g.transform(LYING.c, LYING.s * LYING.k, -LYING.s, LYING.c * LYING.k, 0, 0);

export function polygon(g: CanvasRenderingContext2D, points: readonly (readonly [number, number])[]) {
  g.beginPath();
  for (const [x, y] of points) g.lineTo(x, y);
  g.closePath();
}
