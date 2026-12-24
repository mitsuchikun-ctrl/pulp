// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// One file as a stack of paper: its first page on top, its size as the thickness.
import { LYING, Scale, project, viewAt, type Point, type View } from "../geometry";
import { Spring, feel } from "../spring";
import { clamp, mix, polygon, type Paint } from "./paint";

export type Face = ImageBitmap | null;

export interface StackInfo {
  id: string;
  face: Face;
  /** Null when the file could not be read: there is no size to show then. */
  bytes: number | null;
  locked?: boolean;
  /** What it came to, once squeezed. `over` is the limit it stayed above. */
  out?: { bytes: number; over: number | null };
}

/** The most room a page takes lying down, and standing in the empty box's place. */
const FLAT = { portrait: [142, 185], landscape: [178, 134] } as const;
const UPRIGHT = { portrait: [190, 250], landscape: [226, 178] } as const;
/** Sheets are drawn about this far apart. They stand for size; the page count is written in the title. */
const SHEET = 2.5;
const TEXTURE_W = 320;
const SHEET_PX = 8;

const noise = (n: number) => {
  const s = Math.sin(n * 127.1 + 11.7) * 43758.5453;
  return (s - Math.floor(s)) * 2 - 1;
};

export class Stack {
  scale: Scale;
  face: Face = null;
  /** Half the page's width and height, lying down. */
  w = 71;
  h = 92;
  private upright = 1.35;
  locked: boolean;

  // What moves. Position and size in the row, then the paper itself.
  x: Spring;
  s: Spring;
  seen = new Spring(1, feel.snappy, 0.004);
  /** 0 stands upright, 1 lies down. */
  lie = new Spring(1, feel.settle, 0.001);
  /** How much of its thickness has been counted up. */
  grow = new Spring(1, feel.settle, 0.001);
  thick: Spring;
  /** Air between the sheets, and how far the sides are pushed out. */
  loose = new Spring(1, feel.settle, 0.004);
  bulge = new Spring(0, feel.settle, 0.004);
  dx = new Spring(0, feel.catch);
  dy = new Spring(0, feel.catch);
  tilt = new Spring(0, feel.catch, 0.0005);
  readonly springs: Spring[];

  private flat: HTMLCanvasElement | null = null;
  private plain: { key: string; canvas: HTMLCanvasElement } | null = null;

  constructor(readonly id: string, public info: StackInfo, x: number, s: number) {
    this.scale = new Scale(info.bytes ?? 1);
    this.locked = !!info.locked;
    this.x = new Spring(x, feel.settle);
    this.s = new Spring(s, feel.settle, 0.001);
    this.thick = new Spring(this.settled(), feel.release);
    this.springs = [this.x, this.s, this.seen, this.lie, this.grow, this.thick, this.loose, this.bulge, this.dx, this.dy, this.tilt];
    this.setFace(info.face);
  }

  setFace(face: Face) {
    this.face = face;
    this.flat = null;
    const ratio = face ? face.width / face.height : 190 / 250;
    const kind = ratio > 1.05 ? "landscape" : "portrait";
    const fit = ([bw, bh]: readonly [number, number]) => Math.min(bw / ratio, bh);
    const h = fit(FLAT[kind]);
    this.w = (h * ratio) / 2;
    this.h = h / 2;
    this.upright = fit(UPRIGHT[kind]) / h;
  }

  /** The thickness it should rest at: its result if it has one, else its own size. */
  settled(): number {
    const { out } = this.info;
    if (!out) return this.scale.full;
    return out.over === null ? this.scale.thick(out.bytes) : this.scale.thickOver(out.bytes, out.over);
  }

  /** Thickness as drawn this moment. */
  get now() {
    return Math.max(0.8, this.thick.x * this.grow.x);
  }

  draw(p: Paint) {
    const { ctx } = p;
    const lie = clamp(this.lie.x, 0, 1.05);
    const view = viewAt(lie);
    const T = this.now;
    const up = mix(this.upright, 1, lie);
    const w = this.w * up;
    const h = this.h * up;
    ctx.save();
    ctx.rotate(this.tilt.x);
    this.drawShadow(p, lie, T, up);
    if (this.info.bytes !== null && lie > 0.02) this.drawSides(p, view, w, h, T);
    // The top sheet.
    const [ox, oy] = project(view, -w, -h, T);
    ctx.save();
    ctx.transform(view.c, view.s * view.k, -view.s, view.c * view.k, ox, oy);
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(this.page(p, lie), 0, 0, w * 2, h * 2);
    // A little light from the top left.
    const g = ctx.createLinearGradient(0, 0, w * 2, h * 2);
    g.addColorStop(0, "rgba(255,255,255,0)");
    g.addColorStop(1, p.alpha("shade", 0.07 * lie));
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, w * 2, h * 2);
    ctx.restore();
    polygon(ctx, this.outline(T, view, w, h));
    ctx.lineWidth = 0.7;
    ctx.strokeStyle = p.alpha("shade", 0.2);
    ctx.stroke();
    ctx.restore();
  }

  /** The page's four corners at a height. */
  outline(z: number, view = LYING, w = this.w, h = this.h): Point[] {
    return [project(view, -w, -h, z), project(view, w, -h, z), project(view, w, h, z), project(view, -w, h, z)];
  }

  /** The two sides we see, between two heights. */
  sides(from: number, to: number, out = 0.6): Point[] {
    const w = this.w + out;
    const h = this.h + out;
    const at = (z: number) => [project(LYING, -w, -h, z), project(LYING, -w, h, z), project(LYING, w, h, z)];
    return [...at(to), ...at(from).reverse()];
  }

  private drawShadow(p: Paint, lie: number, T: number, up: number) {
    const { ctx } = p;
    const { w, h } = this;
    const key = `${w.toFixed(1)}x${h.toFixed(1)}`;
    if (lie < 0.98) {
      const m = 34;
      ctx.save();
      ctx.globalAlpha *= clamp(1 - lie * 1.4, 0, 1);
      ctx.scale(up, up);
      p.stamp(`stand${key}`, { x: -w - m, y: -h - m, w: (w + m) * 2, h: (h + m) * 2 }, (g) => {
        p.shadow(g, 13, 1000, 6, p.alpha("shade", 0.3));
        g.fillStyle = "#000";
        g.fillRect(-w - 1000, -h, w * 2, h * 2);
      });
      ctx.restore();
    }
    if (lie < 0.3 || this.info.bytes === null) return;
    const box = { x: -170, y: -110, w: 340, h: 220 };
    // Drawn far outside the picture, so only its shadow falls in.
    const cast = (g: CanvasRenderingContext2D, blur: number, a: number) => {
      p.shadow(g, blur, 1000, 0, p.alpha("shade", a));
      polygon(g, this.outline(0).map(([x, y]): Point => [x - 1000, y]));
      g.fillStyle = "#000";
      g.fill();
    };
    ctx.save();
    ctx.globalAlpha *= clamp((lie - 0.3) * 1.5, 0, 1);
    p.stamp(`contact${key}`, box, (g) => cast(g, 5, 0.42));
    ctx.save();
    ctx.globalAlpha *= clamp(0.35 + T / 90, 0, 1);
    ctx.translate(4 + T * 0.14, 4 + T * 0.05);
    p.stamp(`cast${key}`, box, (g) => cast(g, 24, 0.3));
    ctx.restore();
    ctx.restore();
  }

  /** Paper edges: a kept picture of many sheets, laid on in bands so the sides can bulge and sit unevenly. */
  private drawSides(p: Paint, view: View, w: number, h: number, T: number) {
    const { ctx } = p;
    const n = clamp(Math.round(T / 2.6), 2, 34);
    const loose = clamp(this.loose.x, 0, 1.6) * Math.min(1, T / 14);
    const push = this.bulge.x * 6 * Math.min(1, T / 26);
    const out = (i: number, seed: number) => push * Math.sin((Math.PI * (i + 0.5)) / n) + loose * 1.15 * noise(i + seed);

    // Several sheets melt into one line once they are too close to tell apart.
    const sheets = Math.max(4, Math.round(this.scale.full / SHEET));
    const merge = Math.max(0, Math.log2((1.25 * sheets) / T));
    const level = Math.floor(merge);
    const layers: [HTMLCanvasElement, number][] = [[edges(p, sheets, level), 1]];
    if (merge - level > 0.02) layers.push([edges(p, sheets, level + 1), merge - level]);

    const left: Point[] = [];
    const corner: Point[] = [];
    const right: Point[] = [];
    const smooth = ctx.imageSmoothingQuality;
    ctx.imageSmoothingQuality = "medium";
    for (let i = 0; i < n; i++) {
      const z0 = (T * i) / n;
      const z1 = (T * (i + 1)) / n;
      const ox = out(i, 0);
      const oy = out(i, 40);
      const or = out(i, 80);
      const a = project(view, -w - ox, -h, z1);
      const b = project(view, -w - ox, h + oy, z1);
      const c = project(view, w + or, h + oy, z1);
      const tall = (z1 - z0) * view.z;
      for (const [pts, [x, y]] of [[left, a], [corner, b], [right, c]] as const) pts.push([x, y + tall], [x, y]);
      for (const [tex, alpha] of layers) {
        const sh = tex.height / n;
        const sy = tex.height - sh * (i + 1);
        ctx.save();
        ctx.globalAlpha *= alpha;
        for (const [from, to, sx] of [[a, b, 0], [b, c, TEXTURE_W * 0.3]] as const) {
          ctx.save();
          ctx.transform((to[0] - from[0]) / 100, (to[1] - from[1]) / 100, 0, 1, from[0], from[1]);
          ctx.drawImage(tex, sx, sy, TEXTURE_W * 0.7, sh, 0, 0, 100.4, tall + 0.5);
          ctx.restore();
        }
        ctx.restore();
      }
    }
    ctx.imageSmoothingQuality = smooth;

    // The long side is turned from the light, and both sink into shade at the foot.
    const foot = project(view, 0, h, 0)[1];
    const shade = (dark: number) => {
      const g = ctx.createLinearGradient(0, foot - T * view.z - 20, 0, foot + 20);
      g.addColorStop(0, p.alpha("shade", dark));
      g.addColorStop(1, p.alpha("shade", dark + 0.12));
      return g;
    };
    polygon(ctx, [...left, ...[...corner].reverse()]);
    ctx.fillStyle = shade(0.15);
    ctx.fill();
    polygon(ctx, [...corner, ...[...right].reverse()]);
    ctx.fillStyle = shade(0.02);
    ctx.fill();
  }

  /** The first page as one picture; lying down it is drawn from a smaller copy that suits its size. */
  private page(p: Paint, lie: number): CanvasImageSource {
    const full = this.face ?? this.standIn(p);
    if (lie < 0.97) return full;
    if (!this.flat) {
      const c = document.createElement("canvas");
      c.width = Math.round(this.w * 2 * 2.3);
      c.height = Math.round(this.h * 2 * 1.5);
      const g = c.getContext("2d")!;
      g.imageSmoothingQuality = "high";
      g.drawImage(full, 0, 0, c.width, c.height);
      this.flat = c;
    }
    return this.flat;
  }

  forgetColours() {
    if (!this.face) this.flat = null;
  }

  /** A page to show before, or instead of, the real one. */
  private standIn(p: Paint) {
    const key = `${this.locked}${p.colour.paper}`;
    if (this.plain?.key === key) return this.plain.canvas;
    this.flat = null;
    const canvas = document.createElement("canvas");
    canvas.width = 380;
    canvas.height = 500;
    const g = canvas.getContext("2d")!;
    g.scale(2, 2);
    g.fillStyle = p.colour.paper;
    g.fillRect(0, 0, 190, 250);
    g.fillStyle = g.strokeStyle = p.colour["paper-line"];
    if (this.locked) {
      g.lineWidth = 7;
      g.beginPath();
      g.arc(95, 108, 18, Math.PI, 0);
      g.lineTo(113, 126);
      g.moveTo(77, 108);
      g.lineTo(77, 126);
      g.stroke();
      g.fillRect(66, 120, 58, 45);
    } else {
      const widths = [0.55, 0, 1, 0.96, 1, 0.62, 0, 1, 0.93, 0.98, 1, 0.4, 0, 1, 0.97, 0.7];
      widths.forEach((f, i) => f && g.fillRect(22, 26 + i * 12.5, 146 * f, i ? 4 : 8));
    }
    this.plain = { key, canvas };
    return canvas;
  }
}

const textures = new Map<string, HTMLCanvasElement>();
/** Sheet edges seen from the side: each a slightly different white, with a thin uneven gap under it. */
function edges(p: Paint, sheets: number, level: number) {
  const n = Math.max(2, Math.round(sheets / 2 ** level));
  const key = `${n}${p.colour.edge}`;
  let c = textures.get(key);
  if (c) return c;
  c = document.createElement("canvas");
  c.width = TEXTURE_W;
  c.height = n * SHEET_PX;
  const g = c.getContext("2d")!;
  g.fillStyle = p.colour.edge;
  g.fillRect(0, 0, c.width, c.height);
  for (let i = 0; i < n; i++) {
    const y = i * SHEET_PX;
    const tone = noise(i * 3.1);
    g.fillStyle = tone > 0 ? `rgba(255,255,255,${tone * 0.5})` : `rgba(40,50,60,${-tone * 0.06})`;
    g.fillRect(0, y, c.width, SHEET_PX);
    // The gap runs in stretches, darker where the sheets stand apart.
    for (let x = 0; x < c.width; x += 16) {
      const dark = 0.24 + 0.12 * noise(i * 7.7) + 0.09 * noise(i * 5.3 + Math.floor(x / 48) * 1.9);
      g.fillStyle = `rgba(38,48,58,${Math.max(0.06, dark).toFixed(3)})`;
      g.fillRect(x, y + SHEET_PX - 2.4, 16, 2.4);
    }
  }
  if (textures.size > 60) textures.clear();
  textures.set(key, c);
  return c;
}
