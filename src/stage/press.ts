// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// The press: a base the paper lies on, and a soft round pad on a rod that comes down from above.
import { LYING, project } from "../geometry";
import { clamp, onGround, type Paint } from "./paint";

const R = 43;
const TALL = 23;

/** The base plate. `w` and `h` are half the page it carries. */
export function drawBase(p: Paint, w: number, h: number) {
  const bw = w + 27;
  const bh = h + 20;
  p.stamp(`base${w.toFixed(1)}x${h.toFixed(1)}`, { x: -190, y: -120, w: 380, h: 250 }, (g) => {
    const slab = (down: number, fill: string) => {
      g.save();
      g.translate(0, down);
      onGround(g);
      g.beginPath();
      g.roundRect(-bw, -bh, bw * 2, bh * 2, 13);
      g.restore();
      g.fillStyle = fill;
      g.fill();
    };
    p.shadow(g, 16, 0, 9, p.alpha("shade", 0.22));
    slab(6, p.colour.deck);
    g.shadowColor = "transparent";
    for (let i = 6; i > 0; i--) slab(i, p.colour.deck);
    slab(0.9, p.colour["deck-lip"]);
    slab(0, p.colour["deck-top"]);
  });
}

/** The pad's shade on the paper under it, darker as it nears. Origin: the middle of the top sheet. */
export function drawPadShade(p: Paint, gap: number) {
  const near = clamp(1 - gap / 110, 0, 1);
  if (near <= 0) return;
  const { ctx } = p;
  const grow = 1 + gap / 260;
  ctx.save();
  ctx.globalAlpha *= near;
  ctx.scale(grow, grow);
  p.stamp("padShade", { x: -70, y: -40, w: 140, h: 80 }, (g) => {
    g.scale(1, LYING.k);
    const s = g.createRadialGradient(3, 6, R * 0.7, 3, 6, R + 17);
    s.addColorStop(0, p.alpha("shade", 0.5));
    s.addColorStop(0.45, p.alpha("shade", 0.2));
    s.addColorStop(1, p.alpha("shade", 0));
    g.fillStyle = s;
    g.fillRect(-90, -90, 180, 180);
  });
  ctx.restore();
}

/** Origin: where the middle of the pad meets the paper. `press` 0 to 1 flattens it a little; `reach` is the way up to the top edge. */
export function drawPad(p: Paint, press: number, reach: number) {
  const { ctx, colour: c } = p;
  const flat = 1 - 0.16 * press;
  const top = -TALL * LYING.z * flat;

  ctx.save();
  ctx.scale(1 + 0.045 * press, flat);
  p.stamp("pad", { x: -R - 6, y: -TALL - 28, w: (R + 6) * 2, h: TALL + 54 }, (g) => {
    // Built up from thin discs, so the edge turns softly from the side into the top.
    const N = 90;
    const radius = (u: number) => R * (1 - 0.13 * Math.pow(Math.abs(2 * u - 1), 3.6));
    const disc = (u: number, r: number) => {
      g.beginPath();
      g.ellipse(0, -u * TALL * LYING.z, r, r * LYING.k, 0, 0, Math.PI * 2);
    };
    if (c["pad-rim"] !== "none") {
      g.fillStyle = p.alpha("pad-rim", 0.75);
      for (let i = 0; i <= N; i++) {
        disc(i / N, radius(i / N) + 0.7);
        g.fill();
      }
    }
    const across = g.createLinearGradient(-R, 0, R, 0);
    across.addColorStop(0, c.pad);
    across.addColorStop(0.28, c["pad-hi"]);
    across.addColorStop(0.62, c.pad);
    across.addColorStop(1, c["pad-lo"]);
    for (let i = 0; i <= N; i++) {
      const u = i / N;
      disc(u, radius(u));
      g.fillStyle = across;
      g.fill();
      g.fillStyle = `rgba(150,78,0,${(0.36 * Math.pow(1 - u, 1.5)).toFixed(3)})`;
      g.fill();
    }
    // The top: matte, lit from above left.
    const r = radius(1);
    const face = g.createLinearGradient(-r * 0.7, top - r * LYING.k, r * 0.6, top + r * LYING.k);
    face.addColorStop(0, c["pad-hi"]);
    face.addColorStop(1, c.pad);
    disc(1, r);
    g.fillStyle = face;
    g.fill();
    g.save();
    g.clip();
    for (let i = 0; i < 1500; i++) {
      g.fillStyle = Math.random() > 0.5 ? "rgba(255,255,255,.09)" : "rgba(120,60,0,.07)";
      g.fillRect((Math.random() * 2 - 1) * r, -TALL * LYING.z + (Math.random() * 2 - 1) * r * LYING.k, 0.8, 0.6);
    }
    g.restore();
  });
  ctx.restore();

  // The rod, on a small metal foot.
  ctx.save();
  ctx.translate(0, top);
  p.stamp("foot", { x: -24, y: -16, w: 48, h: 30 }, (g) => {
    const metal = g.createLinearGradient(-15, 0, 15, 0);
    metal.addColorStop(0, c["arm-lo"]);
    metal.addColorStop(0.35, c.arm);
    metal.addColorStop(1, c["arm-lo"]);
    p.shadow(g, 4, 1, 2, "rgba(110,60,0,.45)");
    for (let i = 0; i <= 5; i++) {
      g.beginPath();
      g.ellipse(0, -i, 15, 15 * LYING.k, 0, 0, Math.PI * 2);
      g.fillStyle = i === 5 ? c.arm : metal;
      g.fill();
      g.shadowColor = "transparent";
    }
  });
  if (reach + top > 0) {
    ctx.translate(0, -5);
    const long = 460;
    // Its lower end stands on the foot; what is above the window is simply cut off.
    p.stamp("rod", { x: -6, y: -long, w: 12, h: long + 4 }, (g) => {
      const metal = g.createLinearGradient(-5.5, 0, 5.5, 0);
      metal.addColorStop(0, c["arm-lo"]);
      metal.addColorStop(0.32, c.arm);
      metal.addColorStop(1, c["arm-lo"]);
      g.fillStyle = metal;
      g.beginPath();
      g.ellipse(0, 0, 5.5, 5.5 * LYING.k, 0, 0, Math.PI);
      g.lineTo(-5.5, -long);
      g.lineTo(5.5, -long);
      g.closePath();
      g.fill();
    });
  }
  ctx.restore();
}

/** One post of the stand that holds the limit bar. */
export function drawPost(p: Paint, x: number, y: number, tall: number) {
  const { ctx, colour: c } = p;
  const [px, py] = project(LYING, x, y);
  const h = tall * LYING.z;
  const metal = ctx.createLinearGradient(px - 2, 0, px + 2, 0);
  metal.addColorStop(0, c.arm);
  metal.addColorStop(1, c["arm-lo"]);
  ctx.fillStyle = p.alpha("shade", 0.28);
  ctx.beginPath();
  ctx.ellipse(px + 1, py + 0.6, 6.5, 3.2, 0, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = c["arm-lo"];
  ctx.beginPath();
  ctx.ellipse(px, py - 0.4, 5, 2.4, 0, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = metal;
  ctx.beginPath();
  ctx.roundRect(px - 1.9, py - h, 3.8, h, [1.9, 1.9, 0, 0]);
  ctx.fill();
}
