// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
import { lang, t } from "./strings";

export const KB = 1024;
export const MB = 1048576;
export type Unit = "KB" | "MB";

/** A number as the language writes it: its own decimal mark, no grouping, no trailing zeros unless asked. */
export const num = (n: number, digits = 2, fixed = 0) =>
  new Intl.NumberFormat(lang, { useGrouping: false, maximumFractionDigits: digits, minimumFractionDigits: fixed }).format(n);

export const unitName = (unit: Unit) => (unit === "KB" ? t.units.kb : t.units.mb);
/** The space between a number and its unit never breaks. */
const withUnit = (n: string, unit: Unit) => `${n}\u00a0${unitName(unit)}`;

/** A size as a figure and a unit, in the engine's binary units: 1 MB is 1,048,576 bytes. */
function parts(bytes: number, digits: number) {
  const unit: Unit = bytes < MB ? "KB" : "MB";
  const places = unit === "KB" || bytes >= 100 * MB ? 0 : digits;
  return { value: bytes / (unit === "KB" ? KB : MB), places, unit };
}

export function size(bytes: number, digits = 1): string {
  if (bytes < KB) return t.units.bytes(bytes);
  const p = parts(bytes, digits);
  return withUnit(num(p.value, p.places), p.unit);
}

/** A size on its way up: the same number of digits all the way, so it does not jitter. */
export function sizeCounting(bytes: number, part: number): string {
  if (bytes < KB) return t.units.bytes(Math.round(bytes * part));
  const p = parts(bytes, 1);
  const places = (p.value.toFixed(p.places).replace(/\.?0+$/, "").split(".")[1] ?? "").length;
  return withUnit(num(p.value * part, places, places), p.unit);
}

/** A range of sizes; the unit is said once when both ends share it. */
export function sizeRange(low: number, high: number): string {
  const a = parts(low, 1);
  const shared = low >= KB && a.unit === parts(high, 1).unit;
  return t.estimate.range(shared ? num(a.value, a.places) : size(low), size(high));
}

/** A size over a limit, with enough digits that it never reads the same as the limit. */
export function sizeOver(bytes: number, limit: number): string {
  if (size(bytes) !== size(limit)) return size(bytes);
  const [per, unit]: [number, Unit] = bytes < MB ? [KB, "KB"] : [MB, "MB"];
  return withUnit(num(Math.ceil((bytes / per) * 100) / 100, 2, 2), unit);
}

/** Whole percent saved, never claiming 100; 0 when it is less than one. */
export const percentSaved = (before: number, after: number) => {
  const saved = (1 - after / before) * 100;
  return saved < 1 ? 0 : Math.min(99, Math.round(saved));
};
