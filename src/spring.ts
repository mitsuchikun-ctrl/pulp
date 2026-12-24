// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
/** A spring given as Apple does: duration in seconds and bounce from 0 to 1. Mass is 1. */
export interface Feel {
  duration: number;
  bounce: number;
}

export const feel = {
  snappy: { duration: 0.25, bounce: 0 },
  follow: { duration: 0.35, bounce: 0 },
  catch: { duration: 0.4, bounce: 0.2 },
  settle: { duration: 0.5, bounce: 0.15 },
  release: { duration: 0.45, bounce: 0.3 },
  letGo: { duration: 0.6, bounce: 0.4 },
} satisfies Record<string, Feel>;

const STEP = 1 / 240;

export class Spring {
  v = 0;
  target: number;
  private k = 0;
  private c = 0;

  /** `rest` is how close counts as arrived, in the value's own unit. */
  constructor(public x: number, how: Feel = feel.settle, private rest = 0.05) {
    this.target = x;
    this.use(how);
  }

  private use({ duration, bounce }: Feel) {
    this.k = (2 * Math.PI / duration) ** 2;
    this.c = ((1 - bounce) * 4 * Math.PI) / duration;
  }

  /** Aim elsewhere; position and speed carry over, so it can be redirected in flight. */
  to(target: number, how?: Feel) {
    this.target = target;
    if (how) this.use(how);
  }

  jump(x: number) {
    this.x = this.target = x;
    this.v = 0;
  }

  /** Advances by `dt` seconds; true while still moving. */
  step(dt: number): boolean {
    for (let left = dt; left > 1e-6; left -= STEP) {
      const h = Math.min(left, STEP);
      this.v += (this.k * (this.target - this.x) - this.c * this.v) * h;
      this.x += this.v * h;
    }
    if (Math.abs(this.target - this.x) < this.rest && Math.abs(this.v) < this.rest * 12) {
      this.x = this.target;
      this.v = 0;
      return false;
    }
    return true;
  }
}
