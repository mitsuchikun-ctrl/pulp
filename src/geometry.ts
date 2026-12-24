// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// The one honest rule: bytes become thickness through the same function for the paper, the limit bar, the
// previews and the results, so a finished stack is under the bar exactly when the real result meets the limit.
import { MB } from "./format";

/** The thinnest anything is drawn; it holds for paper, bar and outlines alike. */
export const THINNEST = 3;
/** Above the paper the bar slows down, so any limit still has a place in the window. */
const ROOM = 62;
/** Air between a limit's own thickness and the underside of its bar, so a copy that just meets it is still under it. */
export const AIR = 1.5;
export const BAR = 5;
/** The least a copy over the limit stands above the top of the bar. */
const OVER = 6;

/** Only this is squeezed together between files: 45 MB looks thicker than 1 MB, not 45 times as thick. */
const startThickness = (bytes: number) => Math.min(118, 26 + 44 * Math.log10(1 + bytes / MB));

/** Bytes to thickness for one file: straight proportion from nothing to its own size. */
export class Scale {
  readonly full: number;
  constructor(readonly input: number) {
    this.full = startThickness(input);
  }

  thick(bytes: number): number {
    const { full, input } = this;
    if (bytes <= input) return Math.max(THINNEST, (full * bytes) / input);
    const above = full * (bytes / input - 1);
    return full + (ROOM * above) / (ROOM + above);
  }

  /** A copy over its limit: to scale, but never so close that it could pass for a fit. */
  thickOver(bytes: number, limit: number): number {
    return Math.max(this.thick(bytes), this.thick(limit) + AIR + BAR + OVER);
  }

  /** The inverse, for dragging the bar. Goes on below the thinnest, where the bar itself rests. */
  bytesAt(z: number): number {
    const { full, input } = this;
    if (z <= full) return Math.max(0, (input * z) / full);
    const x = Math.min(0.985, (z - full) / ROOM);
    return input * (1 + ((ROOM / full) * x) / (1 - x));
  }
}

/** How the paper is looked at: flat on the ground plane, turned a little, seen from above. */
const TURN = -0.44;
const LEAN = 1.09;
export type Point = [number, number];
export interface View {
  c: number;
  s: number;
  /** How much of a length away from us, and of a height, is left to see. */
  k: number;
  z: number;
}
/** `lie` 0 stands upright facing us, 1 lies down. */
export const viewAt = (lie: number): View => ({
  c: Math.cos(TURN * lie), s: Math.sin(TURN * lie), k: Math.cos(LEAN * lie), z: Math.sin(LEAN * lie),
});
export const LYING = viewAt(1);
export const project = (v: View, x: number, y: number, z = 0): Point => [x * v.c - y * v.s, (x * v.s + y * v.c) * v.k - z * v.z];
