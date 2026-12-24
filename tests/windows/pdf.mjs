// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// A check of a written PDF that owes nothing to the app's own engine.
import { inflateSync } from "node:zlib";

/** The page count the page tree states, also when it sits in an object stream. Throws on a broken file. */
export function pageCount(bytes) {
  const text = bytes.toString("latin1");
  if (!text.startsWith("%PDF-") || !text.slice(-1024).includes("%%EOF")) throw new Error("not a whole PDF");
  const parts = [text];
  for (const m of text.matchAll(/\/Type\s*\/ObjStm[\s\S]*?stream\r?\n/g)) {
    const from = m.index + m[0].length;
    parts.push(inflateSync(bytes.subarray(from, text.indexOf("endstream", from))).toString("latin1"));
  }
  let pages = 0;
  for (const part of parts) {
    for (const m of part.matchAll(/\/Type\s*\/Pages\b/g)) {
      // The dictionary around it: page tree nodes have no nested ones.
      const dict = part.slice(part.lastIndexOf("<<", m.index), part.indexOf(">>", m.index));
      pages = Math.max(pages, Number(/\/Count\s+(\d+)/.exec(dict)?.[1] ?? 0));
    }
  }
  if (!pages) throw new Error("no page tree");
  return pages;
}
