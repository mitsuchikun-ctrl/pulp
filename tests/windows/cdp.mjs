// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// Just enough of the DevTools protocol, with Node's own fetch and WebSocket (Node 22+).
import { writeFileSync } from "node:fs";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Calls `probe` until it gives something truthy. */
export async function until(probe, what, ms = 30_000) {
  const end = Date.now() + ms;
  let last;
  for (;;) {
    try {
      const value = await probe();
      if (value) return value;
    } catch (e) {
      if (e.fatal) throw e;
      last = e;
    }
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}${last ? ` (${last.message})` : ""}`);
    await sleep(200);
  }
}

const fatal = (message) => Object.assign(new Error(message), { fatal: true });

/** Attaches to the first page at `port` whose address passes `match`. */
export async function connect(port, match = () => true, ms = 40_000) {
  const target = await until(async () => {
    const list = await (await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(2000) })).json();
    return list.find((t) => t.type === "page" && match(t.url));
  }, `a page on the debugging port ${port}`, ms);
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = () => reject(new Error("the debugging socket did not open"));
  });
  const waiting = new Map();
  const errors = [];
  let id = 0;
  let closed = false;
  socket.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.id) {
      const w = waiting.get(m.id);
      waiting.delete(m.id);
      if (m.error) w?.reject(new Error(m.error.message));
      else w?.resolve(m.result);
    } else if (m.method === "Runtime.exceptionThrown") {
      const d = m.params.exceptionDetails;
      errors.push(d.exception?.description ?? d.text);
    } else if (m.method === "Runtime.consoleAPICalled" && m.params.type === "error") {
      errors.push(m.params.args.map((a) => a.value ?? a.description).join(" "));
    }
  };
  socket.onclose = () => {
    closed = true;
    for (const w of waiting.values()) w.reject(fatal("the app's page closed"));
    waiting.clear();
  };

  const send = (method, params = {}, limit = 20_000) => {
    if (closed) return Promise.reject(fatal("the app's page closed"));
    return new Promise((resolve, reject) => {
      const n = ++id;
      const timer = setTimeout(() => {
        waiting.delete(n);
        reject(new Error(`${method} did not answer`));
      }, limit);
      waiting.set(n, {
        resolve: (v) => (clearTimeout(timer), resolve(v)),
        reject: (e) => (clearTimeout(timer), reject(e)),
      });
      socket.send(JSON.stringify({ id: n, method, params }));
    });
  };

  const evaluate = async (expression) => {
    const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };
  const q = JSON.stringify;

  const page = {
    send,
    evaluate,
    errors,
    close: () => socket.close(),
    text: (selector) => evaluate(`document.querySelector(${q(selector)})?.textContent ?? null`),
    count: (selector) => evaluate(`document.querySelectorAll(${q(selector)}).length`),
    wait: (expression, what, limit) => until(() => evaluate(expression), what, limit),
    /** A real mouse click in the middle of the element, once it holds still and nothing covers it. */
    async click(selector, limit = 15_000) {
      const at = () => evaluate(`(() => {
        const e = document.querySelector(${q(selector)});
        if (!e || e.disabled) return null;
        e.scrollIntoView({ block: "nearest" });
        const r = e.getBoundingClientRect();
        const x = r.left + r.width / 2, y = r.top + r.height / 2;
        const hit = document.elementFromPoint(x, y);
        return r.width && hit && (e === hit || e.contains(hit)) ? { x, y } : null;
      })()`);
      const spot = await until(async () => {
        const a = await at();
        await sleep(120);
        const b = await at();
        return a && b && Math.abs(a.x - b.x) < 1 && Math.abs(a.y - b.y) < 1 && b;
      }, `${selector} to be clickable`, limit);
      const mouse = (type, more) => send("Input.dispatchMouseEvent", { type, ...spot, ...more }, 5000);
      await mouse("mouseMoved");
      await mouse("mousePressed", { button: "left", clickCount: 1 });
      await mouse("mouseReleased", { button: "left", clickCount: 1 });
    },
    async key(key, code, vk) {
      for (const type of ["keyDown", "keyUp"]) await send("Input.dispatchKeyEvent", { type, key, code, windowsVirtualKeyCode: vk });
    },
    /** Every word a person could see or hear. */
    words: () => evaluate(`[document.body.innerText, ...[...document.querySelectorAll("[aria-label],[title],[placeholder]")]
      .flatMap((e) => ["aria-label", "title", "placeholder"].map((a) => e.getAttribute(a)))].filter(Boolean).join("\\n")`),
    async screenshot(file) {
      const { data } = await send("Page.captureScreenshot", { format: "png" });
      writeFileSync(file, Buffer.from(data, "base64"));
    },
  };
  await send("Runtime.enable");
  await send("Page.enable");
  return page;
}
