// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// Just enough of W3C WebDriver, with Node's own fetch, for WebKitWebDriver.
import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { createServer } from "node:net";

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

const freePort = () => new Promise((done) => {
  const s = createServer().listen(0, "127.0.0.1", () => {
    const { port } = s.address();
    s.close(() => done(port));
  });
});

/** Keeps what the page complains about, from the moment of attaching. */
const HOOK = `if (!window.__pulpErrors) {
  const kept = (window.__pulpErrors = []);
  addEventListener("error", (e) => kept.push(String(e.error?.stack ?? e.message)));
  addEventListener("unhandledrejection", (e) => kept.push("unhandled: " + String(e.reason?.stack ?? e.reason?.message ?? e.reason)));
  const said = console.error.bind(console);
  console.error = (...a) => (kept.push(a.map(String).join(" ")), said(...a));
}`;

/**
 * One driver for one start of the app: it launches `binary` with `args`, and hands `env` on to it.
 * wry lets itself be driven only with TAURI_WEBVIEW_AUTOMATION=true.
 */
export async function drive({ binary, args, env, say, ms = 60_000 }) {
  const port = await freePort();
  const driver = spawn("WebKitWebDriver", [`--port=${port}`], { env: { ...env, TAURI_AUTOMATION: "true", TAURI_WEBVIEW_AUTOMATION: "true" }, stdio: ["ignore", "pipe", "pipe"] });
  driver.on("error", (e) => say(`  WebKitWebDriver did not start: ${e.message}`));
  for (const out of [driver.stdout, driver.stderr]) out.on("data", (d) => say(`  driver/app: ${String(d).trim()}`));
  const base = `http://127.0.0.1:${port}`;
  let session = "";

  const call = async (method, path, body, limit = 20_000) => {
    let reply;
    try {
      reply = await fetch(base + path, { method, body: body && JSON.stringify(body), headers: { "content-type": "application/json" }, signal: AbortSignal.timeout(limit) });
    } catch (e) {
      throw new Error(`${method} ${path.replace(session, "…")}: ${e.cause?.code ?? e.message}`);
    }
    const { value } = await reply.json();
    if (!reply.ok) {
      const e = new Error(value?.message || value?.error || `HTTP ${reply.status}`);
      // Nothing to wait for once the window or the session is gone.
      e.fatal = /no such window|invalid session id/.test(value?.error ?? "");
      throw e;
    }
    return value;
  };

  const stop = async () => {
    // Ending a session kills an app that is still there.
    if (session) await call("DELETE", `/session/${session}`, undefined, 5000).catch(() => {});
    session = "";
    driver.kill("SIGKILL");
  };

  try {
    await until(async () => (await call("GET", "/status", undefined, 2000)) !== undefined, "WebKitWebDriver to listen", 15_000);
    const made = await call("POST", "/session", { capabilities: { alwaysMatch: { "webkitgtk:browserOptions": { binary, args } } } }, ms);
    session = made.sessionId;
  } catch (e) {
    await stop();
    throw Object.assign(new Error(`WebDriver could not attach: ${e.message}`), { attach: true });
  }

  const at = `/session/${session}`;
  const evaluate = (expression) => call("POST", `${at}/execute/sync`, { script: `return (${expression});`, args: [] });
  const run = (script) => call("POST", `${at}/execute/sync`, { script, args: [] });
  const act = (actions) => call("POST", `${at}/actions`, { actions: [actions] }, 8000);
  const q = JSON.stringify;

  const page = {
    evaluate,
    hook: () => run(HOOK),
    errors: async () => (await evaluate("window.__pulpErrors ?? []")) ?? [],
    text: (selector) => evaluate(`document.querySelector(${q(selector)})?.textContent ?? null`),
    count: (selector) => evaluate(`document.querySelectorAll(${q(selector)}).length`),
    wait: (expression, what, limit) => until(() => evaluate(expression), what, limit),
    /** A real mouse click in the middle of the element, once it holds still and nothing covers it. */
    async click(selector, limit = 15_000) {
      const spotNow = () => evaluate(`(() => {
        const e = document.querySelector(${q(selector)});
        if (!e || e.disabled) return null;
        e.scrollIntoView({ block: "nearest" });
        const r = e.getBoundingClientRect();
        const x = r.left + r.width / 2, y = r.top + r.height / 2;
        const hit = document.elementFromPoint(x, y);
        return r.width && hit && (e === hit || e.contains(hit)) ? { x, y } : null;
      })()`);
      const spot = await until(async () => {
        const a = await spotNow();
        await sleep(120);
        const b = await spotNow();
        return a && b && Math.abs(a.x - b.x) < 1 && Math.abs(a.y - b.y) < 1 && b;
      }, `${selector} to be clickable`, limit);
      await act({ type: "pointer", id: "mouse", parameters: { pointerType: "mouse" }, actions: [
        { type: "pointerMove", duration: 0, origin: "viewport", x: Math.round(spot.x), y: Math.round(spot.y) },
        { type: "pointerDown", button: 0 },
        { type: "pointerUp", button: 0 },
      ] });
    },
    key: (value) => act({ type: "key", id: "keys", actions: [{ type: "keyDown", value }, { type: "keyUp", value }] }),
    /** Every word a person could see or hear. */
    words: () => evaluate(`[document.body.innerText, ...[...document.querySelectorAll("[aria-label],[title],[placeholder]")]
      .flatMap((e) => ["aria-label", "title", "placeholder"].map((a) => e.getAttribute(a)))].filter(Boolean).join("\\n")`),
    async screenshot(file) {
      writeFileSync(file, Buffer.from(await call("GET", `${at}/screenshot`), "base64"));
    },
  };
  return { page, stop };
}
