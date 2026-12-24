// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// The scene: files as stacks of paper, the press, and the limit bar, on one 2D canvas.
// Lengths are "world" units, which are CSS pixels at the design size. The loop stops whenever nothing moves.
import { LYING, THINNEST } from "../geometry";
import { size, sizeCounting } from "../format";
import { isPc } from "../platform";
import { Spring, feel, type Feel } from "../spring";
import { LimitBar } from "./bar";
import { drawCut, drawGhost, drawMeasure, type Label } from "./marks";
import { Paint, clamp, mix, type Colour } from "./paint";
import { drawBase, drawPad, drawPadShade } from "./press";
import { Stack, type Face, type StackInfo } from "./stack";

export type { Face, StackInfo } from "./stack";

/** One file has the stage to itself; several share a lower one. `ground` is where the middle of the paper lies. */
const ONE = { w: 452, h: 380, x: -12, ground: 264, size: 1, most: 1.12 };
const MANY = { w: 470, h: 240, x: 4, ground: 154, size: 0.82, most: 1 };
/** Stacks waiting or finished stand small on either side of the press. */
const SMALL = 0.33;
const ASIDE = [0, 174, 232];
/** The middle of the empty box, and of the page that takes its place. */
export const BOX_Y = 190;
const BOX = { w: 190, h: 250, r: 9 };
/** How far the pad waits above the paper. */
const AWAY = 330;
/** Closer than this the pad is pressing. */
const TOUCH = 3;

type Pose = "empty" | "ready" | "working" | "done" | "error";
export interface Mark { bytes: number; label: Label }

export class Stage {
  /** The bar was dragged to stand for this many bytes. */
  onBarDrag: (bytes: number) => void = () => {};
  readonly bar = new LimitBar();

  private paint: Paint;
  private vw = 0;
  private vh = 0;
  private dpr = 1;

  private pose: Pose = "empty";
  private stacks: Stack[] = [];
  private front: Stack | null = null;
  private limit: number | null = null;
  /** The size a mode without a limit should come to, and the smallest a limit can ask for. Both are estimates. */
  private preview: Mark | null = null;
  private floor: Mark | null = null;
  private now: { text: string; colour: Colour } | null = null;
  private adjustable = false;
  private gripped = false;
  private held = false;

  /** Air between the pad and the paper. */
  private gap = new Spring(AWAY, feel.catch);
  /** How far the paper is squeezed, which only the pad's own softness shows. */
  private squash = new Spring(0, feel.follow, 0.002);
  private box = new Spring(1, feel.snappy, 0.004);
  private boxSize = new Spring(1, feel.snappy, 0.0005);
  private lean = new Spring(0, feel.snappy);
  private size = new Spring(0, feel.snappy, 0.004);
  private was = new Spring(0, feel.snappy, 0.004);
  private guess = new Spring(0, feel.snappy, 0.004);
  private guessZ = new Spring(20, feel.snappy);
  private springs = [this.gap, this.squash, this.box, this.boxSize, this.lean, this.size, this.was, this.guess, this.guessZ, ...this.bar.springs];

  private touching = false;
  private fraction = 0;
  private lastStep = 0;
  private timers: number[] = [];
  private raf = 0;
  private last = 0;
  private motion = matchMedia("(prefers-reduced-motion: reduce)");

  constructor(private canvas: HTMLCanvasElement) {
    this.paint = new Paint(canvas.getContext("2d")!);
    matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
      this.paint.readColours();
      this.stacks.forEach((s) => s.forgetColours());
      this.wake();
    });
    this.motion.addEventListener("change", () => this.go());
    // Windows and Linux screens are often at 125 or 150%: watching device pixels keeps the canvas sharp, also on
    // the way to another screen. Not every WebKitGTK can.
    const device = isPc && typeof ResizeObserverEntry === "function" && "devicePixelContentBoxSize" in ResizeObserverEntry.prototype;
    new ResizeObserver(([e]) => this.resize(device ? e.devicePixelContentBoxSize?.[0] : undefined)).observe(canvas, device ? { box: "device-pixel-content-box" } : {});
    this.listen();
    this.resize();
  }

  get still() {
    return this.motion.matches;
  }
  /** For checking that nothing runs at rest. */
  get running() {
    return this.raf !== 0;
  }
  private get many() {
    return this.stacks.length > 1;
  }
  private get plan() {
    return this.many ? MANY : ONE;
  }

  // ---- What the app tells it ----

  clear() {
    this.settle();
    this.pose = "empty";
    this.stacks = [];
    this.front = null;
    this.box.to(1);
    this.aim();
    this.go();
  }

  /** Puts a file in the press. `quick` is for a job that has already begun; `from` is where it was dropped, in CSS pixels from the canvas centre. */
  show(list: StackInfo[], id: string, how: { quick?: boolean; from?: { x: number; y: number }; reveal?: boolean } = {}) {
    this.settle();
    this.pose = "ready";
    const known = this.stacks.some((s) => s.id === id);
    this.arrange(list, id);
    const s = this.front!;
    this.box.to(0);
    if (this.many) s.thick.to(s.scale.full, feel.settle);
    else if (!known && how.reveal !== false) this.reveal(s, how);
    this.fit();
    this.aim();
    if (this.still && !known) this.fade();
    this.go();
  }

  /** The row changed: files joined, left, waited or came out. */
  sync(list: StackInfo[]) {
    if (!this.front || !list.length) return;
    const many = this.many;
    this.arrange(list, list.some((i) => i.id === this.front!.id) ? this.front.id : list[0].id);
    if (many !== this.many) {
      this.fit();
      this.aim();
    }
    this.go();
  }

  /** The picture arrived after the page did. */
  setFace(id: string, face: Face) {
    this.stacks.find((s) => s.id === id)?.setFace(face);
    this.go();
  }

  setLimit(bytes: number | null) {
    this.limit = bytes;
    this.bar.setLimit(bytes);
    this.aim();
    this.go();
  }

  setEstimates(preview: Mark | null, floor: Mark | null) {
    this.preview = preview;
    this.floor = floor;
    this.aim();
    this.go();
  }

  setAdjustable(on: boolean) {
    this.adjustable = on;
    this.bar.setUsable(on && this.pose === "ready");
  }

  /** The bar stands out while the limit is being set. */
  lightBar(on: boolean) {
    this.bar.lit.to(on ? 1 : 0);
    this.go();
  }

  /** Files held over the window; `lean` is from -1 to 1. */
  dragOver(on: boolean, lean = 0) {
    this.boxSize.to(on ? 1.035 : 1);
    this.lean.to(on ? lean * 4 : 0);
    this.go();
  }

  press() {
    const s = this.front;
    if (!s) return;
    this.settle();
    this.hurry(s);
    this.pose = "working";
    this.fraction = 0;
    this.lastStep = performance.now();
    this.now = null;
    s.thick.to(s.scale.full, feel.settle);
    if (!this.still) this.gap.to(0, { duration: 0.42, bounce: 0 });
    this.aim();
    this.go();
  }

  /** Real work done, 0 to 1. Depth follows it and nothing else. */
  progress(fraction: number) {
    if (this.pose !== "working" || fraction <= this.fraction) return;
    const s = this.front!;
    // Each real step is felt as a small push.
    if (fraction - this.fraction > 0.012 && this.touching) s.thick.v -= s.scale.full * 0.22;
    this.fraction = fraction;
    this.lastStep = performance.now();
    if (this.still) return; // The plain bar shows it instead.
    if (this.touching) this.aimDepth();
    this.go();
  }

  /** The result. `over` is the limit it stayed above, or null when it met it or there was none. */
  finish(info: StackInfo, label: string) {
    this.release(info, label, info.out!.over !== null);
  }

  /** No smaller copy: back to what it was, with its size said again. */
  noGain(over: boolean) {
    const s = this.front;
    if (s) this.release({ ...s.info, out: undefined }, size(s.info.bytes ?? 0), over);
  }

  /** Cancel: let go at once from wherever it is. */
  letGo() {
    this.settle();
    this.pose = "ready";
    const s = this.front;
    if (s) {
      s.info = { ...s.info, out: undefined };
      s.thick.to(s.scale.full, feel.letGo);
      this.relax(s, feel.letGo);
    }
    this.liftPad(0.36);
    this.aim();
    this.go();
  }

  /** From a result back to its first thickness, to try other settings. */
  back() {
    this.settle();
    this.pose = "ready";
    const s = this.front;
    if (s) {
      s.info = { ...s.info, out: undefined };
      s.thick.to(s.scale.full, feel.settle);
      this.relax(s, feel.settle);
    }
    this.aim();
    if (this.still) this.fade();
    this.go();
  }

  fault() {
    this.settle();
    this.pose = "error";
    const s = this.front;
    if (s) {
      if (s.info.bytes === null) {
        s.lie.jump(0);
        s.tilt.to(-0.052, feel.catch);
      }
      s.thick.to(s.scale.full, feel.settle);
      this.relax(s, feel.settle);
    }
    this.liftPad(0.36);
    this.aim();
    this.go();
  }

  // ---- Inside ----

  /** Ends whatever was going on: timers, a hold, the pad's touch. */
  private settle() {
    this.timers.forEach(clearTimeout);
    this.timers = [];
    this.held = false;
    this.touching = false;
    this.bar.over = false;
    this.now = null;
  }

  private arrange(list: StackInfo[], id: string) {
    const at = list.findIndex((i) => i.id === id);
    const old = new Map(this.stacks.map((s) => [s.id, s]));
    const many = list.length > 1;
    this.stacks = list.map((info, i) => {
      const off = i - at;
      const step = Math.min(Math.abs(off), ASIDE.length - 1);
      const x = off === 0 ? 0 : Math.sign(off) * (ASIDE[step] + (Math.abs(off) > step ? 40 : 0));
      const s = off === 0 ? (many ? MANY.size : 1) : SMALL;
      let stack = old.get(info.id);
      if (!stack || stack.info.bytes !== info.bytes || stack.locked !== !!info.locked) {
        stack = new Stack(info.id, info, x + (many && old.size ? 60 : 0), s);
        if (many) {
          stack.seen.jump(0);
          stack.grow.jump(0.4);
          stack.grow.to(1, feel.settle);
        }
      }
      const changed = stack.info.out !== info.out;
      stack.info = info;
      if (stack.face !== info.face) stack.setFace(info.face);
      stack.x.to(x);
      stack.s.to(s);
      stack.seen.to(Math.abs(off) > step ? 0 : 1);
      if (off !== 0) {
        if (changed || stack === this.front) stack.thick.to(stack.settled(), feel.settle);
        stack.bulge.to(0);
        this.stand(stack);
      }
      return stack;
    });
    this.front = this.stacks[at];
  }

  /** The page stands where the box was, lies back, and gains its thickness as the size counts up. */
  private reveal(s: Stack, how: { quick?: boolean; from?: { x: number; y: number } }) {
    this.size.jump(0);
    s.seen.jump(0);
    s.seen.to(1, { duration: 0.18, bounce: 0 });
    s.lie.jump(0);
    s.grow.jump(0);
    if (how.quick) {
      s.lie.to(1, { duration: 0.3, bounce: 0 });
      s.grow.to(1, { duration: 0.34, bounce: 0 });
      return;
    }
    if (how.from) {
      const k = this.paint.scale;
      s.dx.jump(how.from.x / k);
      s.dy.jump((how.from.y + this.vh / 2) / k - this.top - BOX_Y);
      s.dx.to(0);
      s.dy.to(0);
    }
    if (s.info.bytes === null) return;
    this.after(250, () => s.lie.to(1, { duration: 0.52, bounce: 0 }));
    this.after(520, () => s.grow.to(1, { duration: 0.56, bounce: 0.14 }));
  }

  /** Cuts the reveal short from wherever it is. */
  private hurry(s: Stack) {
    if (s.lie.target !== 1 || s.lie.x < 0.9) s.lie.to(1, { duration: 0.3, bounce: 0 });
    if (s.grow.target !== 1 || s.grow.x < 0.9) s.grow.to(1, { duration: 0.34, bounce: 0 });
  }

  private stand(s: Stack) {
    if (s.info.bytes === null) return;
    s.lie.to(1);
    s.grow.to(1);
    s.tilt.to(0);
    s.dx.to(0);
    s.dy.to(0);
  }

  private relax(s: Stack, how: Feel) {
    s.loose.to(1, how);
    s.bulge.to(0, how);
    this.squash.to(0, feel.release);
  }

  private liftPad(duration: number) {
    this.touching = false;
    this.gap.to(AWAY, { duration, bounce: 0 });
  }

  /** The last bit of depth belongs to the result, so it is never reached early. */
  private aimDepth() {
    const s = this.front!;
    const p = Math.pow(Math.min(this.fraction, 1), 1.1);
    s.thick.to(Math.max(THINNEST, s.scale.full * (1 - 0.07 - 0.45 * p)), feel.follow);
    s.bulge.to(0.35 + 0.65 * p, feel.follow);
    s.loose.to(0.75 - 0.6 * p, feel.follow);
    this.squash.to(0.45 + 0.55 * p, feel.follow);
  }

  /** The held beat at the bottom, then the pad lifts and the paper takes its real thickness. */
  private release(info: StackInfo, label: string, over: boolean) {
    const s = this.front;
    if (!s) return;
    const quick = !this.touching;
    this.settle();
    this.hurry(s);
    s.info = info;
    const rest = s.settled();
    const show = () => {
      this.pose = "done";
      this.now = { text: label, colour: over ? "over" : "text" };
      this.bar.over = over;
      s.thick.to(rest, feel.release);
      s.loose.to(info.out ? 0.45 : 1, feel.release);
      s.bulge.to(0, feel.release);
      this.squash.to(0, feel.release);
      this.liftPad(0.44);
      this.aim();
    };
    if (this.still) {
      show();
      this.fade();
      return this.go();
    }
    // A job too quick to have been watched gets one short stamp; others get a held beat.
    this.gap.to(0, { duration: quick ? 0.2 : 0.12, bounce: 0 });
    this.after(quick ? 170 : 0, () => {
      this.touching = true;
      s.thick.to(Math.max(THINNEST - 1, Math.min(rest - Math.min(6, rest * 0.12), quick ? rest : s.thick.x)), { duration: 0.2, bounce: 0 });
      s.bulge.to(quick ? 0.5 : 1, { duration: 0.16, bounce: 0 });
      this.squash.to(1, { duration: 0.16, bounce: 0 });
      this.go();
    });
    this.after(quick ? 330 : 210, () => {
      show();
      this.go();
    });
    this.go();
  }

  /** Points the marks, the bar and the measures at what the pose calls for. */
  private aim() {
    const s = this.front;
    const known = !!s && s.info.bytes !== null && !s.locked;
    const { pose } = this;
    const rest = pose === "ready" || pose === "done";
    const quick: Feel = this.gripped ? { duration: 0.1, bounce: 0 } : feel.snappy;
    if (s && this.limit !== null) {
      const z = s.scale.thick(this.limit);
      if (this.bar.shown.x < 0.02) this.bar.z.jump(z);
      else this.bar.z.to(z, quick);
    }
    this.bar.shown.to(known && this.limit !== null && (rest || (this.still && pose === "working")) ? 1 : 0, feel.snappy);
    this.bar.setUsable(this.adjustable && pose === "ready" && known);

    const mark = this.mark();
    if (mark && s) {
      const z = s.scale.thick(mark.bytes);
      if (this.guess.x < 0.02) this.guessZ.jump(z);
      else this.guessZ.to(z);
    }
    this.guess.to(mark ? 1 : 0);
    this.size.to(s && s.info.bytes !== null && rest && !this.many ? 1 : 0);
    this.was.to(s && !!s.info.out && pose === "done" ? 1 : pose === "working" && !this.still ? 0.8 : 0);
  }

  private mark(): Mark | null {
    if (this.pose !== "ready" || !this.front || this.front.locked) return null;
    return this.limit === null ? this.preview : this.floor;
  }

  private after(ms: number, run: () => void) {
    if (!ms) return run();
    this.timers.push(window.setTimeout(() => {
      run();
      this.go();
    }, ms));
  }

  private everySpring() {
    return [...this.springs, ...this.stacks.flatMap((s) => s.springs)];
  }

  private fade() {
    this.canvas.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 180, easing: "ease-out" });
  }

  private go() {
    if (this.still) {
      for (const s of this.stacks) {
        if (s.info.bytes !== null) {
          s.lie.to(1);
          s.grow.to(1);
        }
        s.tilt.to(0);
      }
      for (const s of this.everySpring()) s.jump(s.target);
    }
    this.wake();
  }

  private wake() {
    if (this.raf) return;
    this.last = performance.now();
    this.raf = requestAnimationFrame(this.frame);
  }

  private frame = (now: number) => {
    const dt = clamp((now - this.last) / 1000, 0, 0.05);
    this.last = now;
    let moving = false;
    for (const s of this.springs) moving = s.step(dt) || moving;
    for (const stack of this.stacks) for (const s of stack.springs) moving = s.step(dt) || moving;
    if (this.pose === "working" && !this.still && !this.touching && this.gap.x < TOUCH) {
      this.touching = true;
      this.aimDepth();
      moving = true;
    }
    this.draw(now);
    // While a job runs the pad may have to breathe through a stall.
    const breathing = this.pose === "working" && !this.still;
    this.raf = moving || breathing ? requestAnimationFrame(this.frame) : 0;
  };

  // ---- Touch ----

  private toWorld(e: PointerEvent) {
    const r = this.canvas.getBoundingClientRect();
    const { x, ground } = this.plan;
    return { x: (e.clientX - r.left - r.width / 2) / this.paint.scale - x, y: (e.clientY - r.top) / this.paint.scale - this.top - ground };
  }

  private onStack(p: { x: number; y: number }) {
    const s = this.front;
    if (!s || s.locked || s.info.bytes === null || this.many || (this.pose !== "ready" && this.pose !== "done")) return false;
    const [l, , r, front] = s.outline(0);
    return p.x > l[0] && p.x < r[0] && p.y < front[1] + 4 && p.y > -front[1] - s.thick.target * LYING.z;
  }

  private listen() {
    let from = { y: 0, z: 0 };
    const grip = (e: PointerEvent, el: HTMLElement) => {
      const s = this.front!;
      this.gripped = true;
      this.hurry(s);
      // Below the thinnest the bar rests, but the number still goes on; start from the number.
      from = { y: e.clientY, z: Math.min(s.scale.thick(this.limit!), (s.scale.full * this.limit!) / s.scale.input) };
      if (this.limit! > s.scale.input) from.z = s.scale.thick(this.limit!);
      this.lightBar(true);
      el.setPointerCapture(e.pointerId);
      this.bar.tag.classList.add("dragging");
    };
    const move = (e: PointerEvent) => {
      const s = this.front;
      if (!this.gripped || !s) return false;
      this.onBarDrag(s.scale.bytesAt(from.z + (from.y - e.clientY) / (this.paint.scale * this.plan.size * LYING.z)));
      return true;
    };
    const drop = () => {
      if (this.gripped) {
        this.gripped = false;
        this.bar.tag.classList.remove("dragging");
        this.lightBar(document.activeElement === this.bar.tag);
      }
      if (this.held) this.hold(false);
    };
    const { tag } = this.bar;
    const c = this.canvas;
    tag.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || !this.front || this.limit === null || !tag.classList.contains("usable")) return;
      grip(e, tag);
    });
    tag.addEventListener("pointermove", move);
    tag.addEventListener("focus", () => this.lightBar(true));
    tag.addEventListener("blur", () => this.lightBar(this.gripped));
    c.addEventListener("pointermove", (e) => {
      if (move(e)) return;
      const p = this.toWorld(e);
      c.style.cursor = this.onBar(p) ? "ns-resize" : this.onStack(p) ? "grab" : "";
    });
    c.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      const p = this.toWorld(e);
      if (this.onBar(p)) grip(e, c);
      else if (this.onStack(p) && !this.still) {
        c.setPointerCapture(e.pointerId);
        this.hold(true);
      }
    });
    for (const el of [c, tag]) for (const type of ["pointerup", "pointercancel"] as const) el.addEventListener(type, drop);
  }

  private onBar(p: { x: number; y: number }) {
    const k = this.plan.size;
    return !!this.front && this.limit !== null && this.bar.hit(this.front, p.x / k, p.y / k);
  }

  /** Hold the waiting stack to feel it give; hold the finished one to see its old thickness again. */
  private hold(on: boolean) {
    const s = this.front!;
    this.held = on;
    if (this.pose === "done") s.thick.to(on ? s.scale.full : s.settled(), feel.release);
    else {
      this.hurry(s);
      s.thick.to(s.scale.full * (on ? 0.88 : 1), on ? feel.follow : feel.letGo);
      s.bulge.to(on ? 0.5 : 0, on ? feel.follow : feel.letGo);
    }
    this.go();
  }

  // ---- Drawing ----

  private resize(device?: ResizeObserverSize) {
    const { clientWidth: w, clientHeight: h } = this.canvas;
    if (!w || !h) return;
    this.dpr = Math.min(devicePixelRatio || 1, 2);
    this.vw = w;
    this.vh = h;
    const exact = devicePixelRatio <= 2 ? device : undefined;
    this.canvas.width = exact?.inlineSize ?? Math.round(w * this.dpr);
    this.canvas.height = exact?.blockSize ?? Math.round(h * this.dpr);
    this.fit();
    this.draw(performance.now());
    this.go();
  }

  private fit() {
    const { w, h, most } = this.plan;
    this.paint.setScale(Math.min(this.vw / w, this.vh / h, most), this.dpr);
  }

  /** Spare height in world units. The empty box is tied to the foot in the style sheet, so it goes above. */
  private get top() {
    return this.vh / this.paint.scale - this.plan.h;
  }

  private draw(now: number) {
    const { paint: p } = this;
    const { ctx } = p;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
    ctx.setTransform(p.k, 0, 0, p.k, this.canvas.width / 2, this.top * p.k);
    if (this.box.x > 0.01) this.drawBox(clamp(this.box.x, 0, 1));
    const s = this.front;
    if (!s) return this.bar.place(0, 0, 0);
    const { x, ground, size: big } = this.plan;

    // The base belongs to the press: it stays while stacks come and go.
    const base = this.many ? 1 : clamp(s.lie.x * 1.6 - 0.6, 0, 1);
    ctx.save();
    ctx.translate(x, ground);
    ctx.scale(big, big);
    ctx.globalAlpha = base;
    if (base > 0.01) drawBase(p, this.many ? 71 : s.w, this.many ? 92 : s.h);
    ctx.restore();

    for (const other of this.stacks) if (other !== s) this.drawOther(other);

    if (this.pose === "working" && this.touching) {
      const quiet = now - this.lastStep - 2000;
      if (quiet > 0) s.thick.x += (s.scale.full * 0.0011) * Math.cos((quiet / 1600) * 2 * Math.PI) * Math.min(1, quiet / 800);
    }
    const lie = clamp(s.lie.x, 0, 1);
    ctx.save();
    ctx.translate(mix(0, x, lie) + s.x.x + s.dx.x, mix(BOX_Y, ground, lie) + s.dy.x);
    ctx.scale(s.s.x, s.s.x);
    ctx.globalAlpha = clamp(s.seen.x, 0, 1);
    s.draw(p);
    ctx.restore();

    ctx.save();
    ctx.translate(x, ground);
    ctx.scale(big, big);
    this.drawMarks(s, lie);
    this.drawPress(s, ground + this.top);
    ctx.save();
    ctx.globalAlpha = this.risen(s);
    this.bar.draw(p, s);
    ctx.restore();
    ctx.restore();
    if (this.many) this.drawCaption(s, x, ground, big);
    const [ax, ay] = this.bar.ends(s).a;
    this.bar.place(this.vw / 2 + (x + ax * big) * p.scale + 2, (this.top + ground + ay * big) * p.scale, this.risen(s));
  }

  /** The bar and the marks wait until the stack is nearly up. */
  private risen(s: Stack) {
    return clamp(s.grow.x * 3 - 2, 0, 1);
  }

  private drawMarks(s: Stack, lie: number) {
    const { paint: p } = this;
    const { ctx } = p;
    if (s.info.bytes === null || lie < 0.4) return;
    const T = s.now;
    const { full } = s.scale;
    const guess = clamp(this.guess.x, 0, 1) * this.risen(s) * (1 - clamp(this.was.x * 3, 0, 1));
    const shown = clamp(this.bar.shown.x, 0, 1) * this.risen(s);

    if (shown > 0.01 && this.limit !== null) {
      ctx.save();
      ctx.globalAlpha = shown;
      if (this.bar.over) drawCut(p, s, this.bar.z.x, T, "stayed", true);
      else if (this.pose === "ready") drawCut(p, s, this.bar.z.x, T, "goes", true);
      ctx.restore();
    }
    const mark = this.mark();
    if (guess > 0.01 && mark) {
      ctx.save();
      ctx.globalAlpha = guess;
      drawCut(p, s, this.guessZ.x, T, this.limit === null ? "goes" : "line");
      if (!this.many) drawMeasure(p, s, -1, this.guessZ.x, mark.label, { dashed: true, colour: "text-2" });
      ctx.restore();
    }
    const was = clamp(this.was.x, 0, 1);
    if (was > 0.01) {
      ctx.save();
      ctx.globalAlpha = was;
      drawGhost(p, s, T, full);
      if (!this.many) drawMeasure(p, s, -1, full, { text: size(s.info.bytes) }, { colour: "text-2" });
      ctx.restore();
    }
    const now = clamp(this.size.x, 0, 1);
    if (now > 0.01) {
      ctx.save();
      ctx.globalAlpha = now * clamp(s.grow.x * 3, 0, 1);
      const counting = s.grow.x < 0.985 && s.grow.target === 1;
      const text = this.held && this.pose === "done" ? size(s.info.bytes)
        : counting ? sizeCounting(s.info.bytes, clamp(s.grow.x, 0, 1))
        : this.now?.text ?? size(s.info.bytes);
      drawMeasure(p, s, 1, T, { text }, { big: true, colour: this.held ? "text" : this.now?.colour });
      ctx.restore();
    }
  }

  private drawPress(s: Stack, above: number) {
    if (this.still || this.gap.x > AWAY - 4) return;
    const { ctx } = this.paint;
    const gap = Math.max(0, this.gap.x);
    ctx.save();
    ctx.translate(0, -s.now * LYING.z);
    drawPadShade(this.paint, gap);
    ctx.translate(0, -gap * LYING.z);
    ctx.globalAlpha = clamp((AWAY - gap) / 60, 0, 1);
    drawPad(this.paint, clamp(this.squash.x, 0, 1.1), above / this.plan.size);
    ctx.restore();
  }

  private drawOther(s: Stack) {
    if (s.seen.x < 0.01) return;
    const { ctx } = this.paint;
    const { x, ground } = this.plan;
    const y = ground + 14;
    ctx.save();
    ctx.globalAlpha = clamp(s.seen.x, 0, 1);
    ctx.save();
    ctx.translate(x + s.x.x, y);
    ctx.scale(s.s.x, s.s.x);
    s.draw(this.paint);
    if (s.info.out) {
      if (s.info.out.over !== null) drawCut(this.paint, s, s.scale.thick(s.info.out.over), s.now, "stayed");
      drawGhost(this.paint, s, s.now, s.scale.full);
    }
    ctx.restore();
    // The outer of two neighbours is written a line lower: the figures are wider than the gap between stacks.
    this.caption(s, x + s.x.x, y + 37 + (Math.abs(s.x.target) > ASIDE[1] ? 14 : 0));
    ctx.restore();
  }

  private drawCaption(s: Stack, x: number, ground: number, big: number) {
    this.caption(s, x + s.x.x, ground + 76 * big + 8, this.pose === "done" ? this.now?.colour : undefined);
  }

  /** The size under a stack, when there is no room for a measure. */
  private caption(s: Stack, x: number, y: number, colour?: Colour) {
    if (s.info.bytes === null) return;
    const { ctx } = this.paint;
    ctx.save();
    ctx.font = this.paint.font(12);
    ctx.textAlign = "center";
    ctx.fillStyle = this.paint.colour[colour ?? (s.info.out && s.info.out.over !== null ? "over" : s === this.front ? "text" : "text-2")];
    ctx.fillText(size(s.info.out?.bytes ?? s.info.bytes), x, y);
    ctx.restore();
  }

  /** The empty screen's box; the button that fills it is laid over it. */
  private drawBox(a: number) {
    const { paint: p } = this;
    const { ctx } = p;
    const k = this.boxSize.x;
    const t = clamp((k - 1) / 0.03, 0, 1);
    const hot = t * t * (3 - 2 * t);
    const w = BOX.w * k;
    const h = BOX.h * k;
    const outline = () => {
      ctx.beginPath();
      ctx.roundRect(-w / 2, -h / 2, w, h, BOX.r);
    };
    ctx.save();
    ctx.globalAlpha = a;
    ctx.translate(this.lean.x, BOX_Y);
    outline();
    ctx.fillStyle = p.alpha("shade", 0.05 + 0.03 * hot);
    ctx.fill();
    // Recessed: dark along the top inner edge, light along the bottom.
    ctx.save();
    ctx.clip();
    for (const [lw, o] of [[12, 0.035], [7, 0.05], [3, 0.08]] as const) {
      ctx.beginPath();
      ctx.roundRect(-w / 2 - 1, -h / 2 + lw / 2 - 1, w + 2, h + 14, BOX.r);
      ctx.lineWidth = lw;
      ctx.strokeStyle = p.alpha("shade", o);
      ctx.stroke();
    }
    ctx.restore();
    outline();
    ctx.lineWidth = 1 + hot;
    ctx.strokeStyle = hot > 0.5 ? p.colour.text : p.colour.line;
    ctx.stroke();
    ctx.restore();
  }
}
