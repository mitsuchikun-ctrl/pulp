// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// Installs Pulp on a throwaway Windows machine, uses it as a person would, and uninstalls it.
//   node tests/windows/drive.mjs <setup.exe> <folder with three.pdf and two.pdf> <output folder>
// Screenshots and a log land in the output folder; a table goes to the job summary.
import { execFile, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, copyFileSync, createWriteStream, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { connect, sleep, until } from "./cdp.mjs";
import { pageCount } from "./pdf.mjs";

const [installer, samples, out] = process.argv.slice(2).map((p) => resolve(p));
if (process.platform !== "win32" || !process.env.GITHUB_ACTIONS || !out) {
  console.error("Runs only on a GitHub Actions Windows runner (it installs, uninstalls and edits the registry):\n  node drive.mjs <setup.exe> <samples> <out>");
  process.exit(2);
}

const here = dirname(fileURLToPath(import.meta.url));
const local = process.env.LOCALAPPDATA;
const home = join(local, "Pulp");
const exe = join(home, "pulp.exe");
const work = join(process.env.RUNNER_TEMP ?? tmpdir(), "pulp-try");
const MB = 1048576;
const SENTINEL = "PulpTest.Untouched";
rmSync(work, { recursive: true, force: true });
mkdirSync(work, { recursive: true });
mkdirSync(out, { recursive: true });
const log = createWriteStream(join(out, "drive.log"), { flags: "a" });
const say = (line) => {
  console.log(line);
  log.write(`${new Date().toISOString()} ${line}\n`);
};

// ---- Outside the page ----

const run = promisify(execFile);
async function ps(action, data = {}) {
  const { stdout } = await run("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", join(here, "screen.ps1"), action, Buffer.from(JSON.stringify(data)).toString("base64")], { timeout: 60_000, maxBuffer: 16 * MB });
  return JSON.parse(stdout.trim().split("\n").pop());
}
const processes = (name) => ps("processes", { name });
/** What the installer writes. PowerShell turns a missing value into an empty object; here it is null. */
const registry = async () => Object.fromEntries(Object.entries(await ps("registry")).map(([k, v]) => [k, v && typeof v === "object" ? null : v]));

let step = 0;
/** The whole desktop, and the page alone when there is one. */
async function shot(name, app) {
  const file = join(out, `${String(++step).padStart(2, "0")}-${name}`);
  await ps("shot", { path: `${file}.png` }).catch((e) => say(`  no desktop screenshot: ${e.message}`));
  await app?.page.screenshot(`${file}-page.png`).catch((e) => say(`  no page screenshot: ${e.message}`));
}

// ---- The app ----

/** Only what this script started is ever killed. */
const started = new Set();
let current = null;
let port = 0;
const pageErrors = [];

const freePort = () => new Promise((done) => {
  const s = createServer().listen(0, "127.0.0.1", () => {
    const { port } = s.address();
    s.close(() => done(port));
  });
});

/** Starts the installed app; `command` is a registry command line, else `args` are plain arguments. */
function start(args = [], { command } = {}, extra = "") {
  const env = { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} ${extra}`.trim() };
  let child;
  if (command) {
    const [, program, rest] = /^"([^"]+)"\s*(.*)$/.exec(command);
    child = spawn(program, [rest.replace("%1", () => args[0])], { env, argv0: `"${program}"`, windowsVerbatimArguments: true, stdio: ["ignore", "pipe", "pipe"] });
  } else child = spawn(exe, args, { env, stdio: ["ignore", "pipe", "pipe"] });
  child.on("error", (e) => say(`  could not start: ${e.message}`));
  child.stdout?.on("data", (d) => say(`  app: ${String(d).trim()}`));
  child.stderr?.on("data", (d) => say(`  app: ${String(d).trim()}`));
  started.add(child);
  child.on("exit", () => started.delete(child));
  return child;
}

/** WebView2 ignores the environment variable in an elevated app, as everything is on a runner; a policy it obeys. */
async function openPort(extra = "") {
  port = await freePort();
  await ps("browserArgs", { args: `--remote-debugging-port=${port} ${extra}`.trim() });
}

async function attach() {
  const page = await connect(port, (url) => /tauri\.localhost|^tauri:/.test(url)).catch(async (e) => {
    for (const p of (await webviews()).filter((p) => !p.line.includes("--type="))) say(`  browser: ${p.line}`);
    throw e;
  });
  await page.wait(`!!document.querySelector("header.bar")`, "the window's contents");
  current = { page };
  return current;
}

async function launch(args = [], how = {}, extra = "") {
  await openPort(extra);
  start(args, how, extra);
  return attach();
}

async function mainWindow() {
  const mine = new Set((await processes("pulp.exe")).map((p) => p.pid));
  return (await ps("windows")).find((w) => mine.has(w.pid) && !["#32768", "#32770"].includes(w.cls));
}

async function front() {
  const w = await mainWindow();
  if (w) await ps("focus", { hwnd: w.hwnd });
  return w;
}

const webviews = async () => (await processes("msedgewebview2.exe")).filter((p) => p.line?.includes("app.pulp.desktop"));

/** Ends the page session and keeps what it complained about. */
function forget() {
  if (!current) return;
  pageErrors.push(...current.page.errors);
  current.page.close();
  current = null;
}

/** Closes the window as a person does, and waits for everything it started to end. */
async function quit() {
  const w = await mainWindow();
  forget();
  if (!w) throw new Error("there was no window to close");
  await ps("close", { hwnd: w.hwnd });
  await until(async () => !(await processes("pulp.exe")).length, "pulp.exe to exit", 20_000);
  // A WebView left running would refuse the next launch's other settings.
  await until(async () => !(await webviews()).length, "the WebView processes to exit", 20_000);
}

async function killOwn() {
  forget();
  for (const child of started) await run("taskkill", ["/PID", String(child.pid), "/T", "/F"]).catch(() => {});
  await until(async () => !(await processes("pulp.exe")).length && !(await webviews()).length, "the app to be gone", 15_000).catch((e) => say(`  ${e.message}`));
}

// ---- Scenarios ----

const results = [];
function check(condition, message) {
  if (!condition) throw new Error(message);
}

const skip = (name, why) => results.push({ name, ok: false, notes: [`not run: ${why}`] });
/** Runs one scenario; a failure or a hang is recorded with a screenshot and the next one starts clean. */
async function scenario(name, body, ms = 180_000) {
  say(`== ${name}`);
  const notes = [];
  let timer;
  try {
    await Promise.race([body(notes), new Promise((_, reject) => (timer = setTimeout(() => reject(new Error(`still running after ${ms / 1000} s`)), ms)))]);
    results.push({ name, ok: true, notes });
  } catch (e) {
    say(`  FAILED: ${e.message}`);
    results.push({ name, ok: false, notes: [e.message, ...notes] });
    await shot(`FAILED-${name.replace(/[^a-z0-9]+/gi, "-").toLowerCase()}`, current);
    await killOwn();
    return false;
  } finally {
    clearTimeout(timer);
  }
  return true;
}

const originals = new Map();
const sha = (file) => createHash("sha256").update(readFileSync(file)).digest("hex");
function sample(from, ...to) {
  const file = join(work, ...to);
  mkdirSync(dirname(file), { recursive: true });
  copyFileSync(join(samples, from), file);
  originals.set(file, sha(file));
  return file;
}
const pdfsIn = (dir) => readdirSync(dir).filter((n) => n.toLowerCase().endsWith(".pdf"));

const macWords = /\bMac\b|Finder/;
async function noMacWords(page) {
  const found = (await page.words()).split("\n").find((l) => macWords.test(l));
  check(!found, `Mac wording on screen: "${found}"`);
}

async function noConsole() {
  const bytes = readFileSync(exe);
  // The PE header's subsystem: 2 is a windowed program, 3 a console one.
  check(bytes.readUInt16LE(bytes.readUInt32LE(0x3c) + 92) === 2, "pulp.exe is built as a console program");
  const mine = new Set((await processes("pulp.exe")).map((p) => p.pid));
  check(!(await processes("conhost.exe")).some((p) => mine.has(p.parent)), "a console window came with the app");
}

const gone = (dir) => !existsSync(dir) || !readdirSync(dir).length;
const tempFolders = () => readdirSync(tmpdir()).filter((n) => n.startsWith("pulp-tmp-"));

// ---- Install ----

const before = await registry();
check(!before.verb && !existsSync(exe), "Pulp is already on this machine");
if (!before.default) await ps("setDefault", { value: SENTINEL });
const pdfDefault = before.default || SENTINEL;
await ps("minimizeAll");

const installed = await scenario("k. install and registry", async () => {
  await run(installer, ["/S"], { timeout: 120_000 });
  await until(() => existsSync(exe), `${exe} to appear`, 60_000);
  const r = await registry();
  say(`  ${JSON.stringify(r)}`);
  check(r.verb && r.label && r.icon && r.multi, "the right-click entry is missing or incomplete");
  check(/pulp\.exe"? --squeeze "%1"$/i.test(r.command ?? ""), `unexpected right-click command: ${r.command}`);
  check(r.progid && /pulp\.exe/i.test(r.open ?? "") && r.openWith, "Pulp.pdf is not offered under Open with");
  check(r.default === pdfDefault, `the default for .pdf changed to "${r.default}"`);
});

if (installed) {
  const main = sample("three.pdf", "main", "harbour survey.pdf");
  const folder = dirname(main);
  let saved = "";

  await scenario("a. start empty", async () => {
    const app = await launch();
    const { page } = app;
    await page.wait(`!document.querySelector(".drop").hidden`, "the drop box");
    await sleep(1500);
    const w = await front();
    await shot("a-empty", app);
    check(w, "no window is shown");
    check(w.title === "Pulp", `the window's title is "${w.title}"`);
    await noMacWords(page);
    await noConsole();
    check(!page.errors.length, `errors in the page: ${page.errors.join(" | ")}`);
    await quit();
  });

  await scenario("a2. Alt or F10 alone does not freeze the window", async () => {
    const { page } = await launch();
    await page.wait(`!document.querySelector(".drop").hidden`, "the drop box");
    await front();
    await sleep(500);
    check(await page.evaluate("1 + 1") === 2, "the page did not answer before the key");
    for (const [name, press] of [["Alt", () => ps("alt")], ["F10", () => ps("keys", { keys: "{F10}" })]]) {
      await press();
      await sleep(500);
      const answer = await Promise.race([page.evaluate("1 + 1"), sleep(5000)]);
      check(answer === 2, `the page stopped answering after a tap of ${name}`);
    }
    await quit();
  });

  const opened = await scenario("b. open a file by argument", async (notes) => {
    const app = await launch([main]);
    const { page } = app;
    await page.wait(`document.querySelector("h1").textContent === "harbour survey.pdf"`, "the file's name");
    await page.wait(`[...document.querySelectorAll("small[data-kind]")].length === 4 && [...document.querySelectorAll("small[data-kind]")].every((s) => !["", "\\u2026"].includes(s.textContent))`, "the estimates for every option", 90_000);
    const sub = await page.text("header .sub");
    check(/3 pages/.test(sub) && /\d\s*[KM]B/.test(sub), `pages and size read "${sub}"`);
    notes.push(await page.evaluate(`[...document.querySelectorAll("small[data-kind]")].map((s) => s.dataset.kind + ": " + s.textContent).join(", ")`));
    await front();
    await shot("b-opened", app);
  });

  const compressed = opened && await scenario("c. compress and save a copy", async (notes) => {
    const { page } = current;
    check(await page.evaluate(`document.querySelector("input[name=mode]:checked").value === "target"`), "the default option is not Target size");
    await page.click("#main");
    await page.wait(`!!document.querySelector(".panel .figures strong")`, "the result", 120_000);
    await sleep(1200);
    await front();
    await shot("c-result", current);
    const had = new Set(pdfsIn(folder));
    await page.click(".panel button.primary");
    await page.wait(`!!document.querySelector(".panel .about.saved")`, "the saved note");
    const made = pdfsIn(folder).filter((n) => !had.has(n));
    check(made.length === 1, `saving made ${made.length} files`);
    saved = join(folder, made[0]);
    const size = statSync(saved).size;
    notes.push(`${made[0]}: ${statSync(main).size} -> ${size} bytes`);
    check(size < statSync(main).size, "the copy is not smaller");
    check(size <= 2 * MB, "the copy is over the 2 MB limit");
    check(pageCount(readFileSync(saved)) === 3, "the copy does not have 3 pages");
    await shot("c-saved", current);
  });

  if (!compressed) for (const name of ["f. compare view", "h. show in File Explorer"]) skip(name, "there was no saved copy");
  else {
    await scenario("f. compare view", async (notes) => {
      const { page } = current;
      await page.click(".panel .row .spacer + button");
      await page.wait(`(() => { const i = document.querySelectorAll("dialog.compare[open] .view img"); return i.length === 2 && [...i].every((x) => x.naturalWidth > 0); })()`, "both pages in the compare view", 60_000);
      await sleep(2000);
      notes.push(await page.text("dialog.compare .note"));
      await front();
      await shot("f-compare", current);
      await page.key("Escape", "Escape", 27);
      await page.wait(`!document.querySelector("dialog.compare")`, "the compare view to close");
    });

    if (!current) skip("h. show in File Explorer", "the app was closed by the failure before it");
    else await scenario("h. show in File Explorer", async (notes) => {
      const { page } = current;
      await page.click(".panel button.primary");
      const selected = async () => {
        const found = await ps("explorer", { folder });
        return found.some((w) => w.selected.some((p) => p.toLowerCase() === saved.toLowerCase())) && found;
      };
      const windows = await until(selected, "an Explorer window with the copy selected", 40_000).catch(async (e) => {
        // For the log: does it work with Explorer already running?
        await page.click(".panel button.primary");
        say(`  second try: ${await until(selected, "the selection", 10_000).then(() => "selected", () => "still not selected")}`);
        await ps("explorerClose", { folder });
        throw e;
      });
      await sleep(3000);
      await shot("h-explorer");
      const count = (await ps("explorer", { folder })).length;
      check(count === 1, `${count} Explorer windows were opened`);
      // Extra: the right-click menu on the file, for a person to look at.
      await ps("focus", { hwnd: windows[0].hwnd });
      await ps("keys", { keys: "+{F10}" });
      await sleep(2000);
      await shot("h-explorer-right-click");
      await ps("keys", { keys: "{ESC}" });
      notes.push("see the right-click screenshot for the Squeeze entry");
      await ps("explorerClose", { folder });
    });
  }

  if (!current) await scenario("open the app again", async () => void (await launch()));
  if (current) await scenario("g. menu button and update check", async (notes) => {
    const { page } = current;
    const { pid } = await front();
    const popup = async () => (await ps("windows")).some((w) => w.cls === "#32768" && w.pid === pid);
    // The page may not answer while the native menu holds the app's thread.
    const openMenu = async () => {
      await front();
      await page.click("header .tool.menu").catch((e) => say(`  click: ${e.message}`));
      await until(popup, "the native menu", 10_000);
      await sleep(600);
    };
    await openMenu();
    await shot("g-menu");
    await ps("keys", { keys: "{ESC}" });
    await until(async () => !(await popup()), "Escape to close the menu", 10_000);
    await openMenu();
    // UI Automation sees nothing in this popup, so the first item, the update check, is chosen by keys.
    await ps("keys", { keys: "{DOWN}{ENTER}" });
    const dialog = await until(async () => (await ps("windows")).find((w) => w.cls === "#32770" && w.pid === pid), "the update dialog", 30_000);
    await sleep(800);
    await shot("g-update-dialog");
    const text = [dialog.title, ...(await ps("text", { hwnd: dialog.hwnd }))].join(" | ");
    notes.push(`dialog: ${text}`);
    await ps("focus", { hwnd: dialog.hwnd });
    await ps("keys", { keys: "{ESC}" });
    const open = async () => (await ps("windows")).some((w) => w.hwnd === dialog.hwnd);
    await sleep(800);
    if (await open()) await ps("close", { hwnd: dialog.hwnd });
    await until(async () => !(await open()), "the dialog to close", 10_000);
    check(/latest version|check for updates|is available/i.test(text), "not one of the known update dialogs");
    check(!macWords.test(text), "Mac wording in the dialog");
  });

  if (current) await scenario("j. quit cleans up", async (notes) => {
    await quit();
    const left = tempFolders();
    notes.push(left.length ? `left: ${left.join(", ")}` : "no pulp-tmp folders, no pulp.exe");
    check(!left.length, "temporary folders remain after quitting");
  });

  // ---- The right-click command ----

  const { command } = await registry();
  const names = ["first scan.pdf", "\u626b\u63cf\u4ef6 \u4e8c.pdf", "owner's scan.pdf"];

  await scenario("e1. --squeeze one file", async () => {
    check(command, "no right-click command in the registry");
    const file = sample("two.pdf", "squeeze one", names[2]);
    const app = await launch([file], { command });
    const { page } = app;
    await page.wait(`!!document.querySelector(".panel .figures strong")`, "the result, with no click", 120_000);
    check(await page.evaluate(`document.querySelector("h1").textContent === ${JSON.stringify(names[2])}`), "another file's name is shown");
    await sleep(1200);
    await front();
    await shot("e-squeeze-one", app);
    await quit();
  });

  await scenario("e2. --squeeze three at the same moment", async (notes) => {
    check(command, "no right-click command in the registry");
    const files = names.map((n) => sample("two.pdf", "My scans (batch of 3)", n));
    await openPort();
    for (const file of files) start([file], { command });
    const app = await attach();
    const { page } = app;
    await page.wait(`document.querySelectorAll(".files li.good").length === 3 && !document.querySelector(".meter")`, "three finished files", 150_000);
    await sleep(3000);
    check(await page.count(".files li") === 3, "not a batch of three");
    const instances = (await processes("pulp.exe")).length;
    check(instances === 1, `${instances} instances are running`);
    notes.push(await page.evaluate(`[...document.querySelectorAll(".files li")].map((li) => li.querySelector(".name").textContent + " " + li.querySelector(".size").textContent).join("; ")`));
    await front();
    await shot("e-squeeze-three", app);
    await page.click(".panel button.primary");
    const dir = dirname(files[0]);
    await until(() => pdfsIn(dir).length === 6, "three saved copies", 30_000);
    for (const n of pdfsIn(dir)) check(pageCount(readFileSync(join(dir, n))) === 2, `${n} does not have 2 pages`);
    await shot("e-squeeze-three-saved", app);
    await quit();
  });

  await scenario("e3. --squeeze three, 0.6 s apart", async () => {
    const files = names.map((n) => sample("two.pdf", "My scans (one by one)", n));
    await openPort();
    for (const file of files) {
      start([file], { command });
      await sleep(600);
    }
    const app = await attach();
    await app.page.wait(`document.querySelectorAll(".files li.good").length === 3 && !document.querySelector(".meter")`, "three finished files in one list", 150_000);
    await front();
    await shot("e-squeeze-one-by-one", app);
    await quit();
  });

  // ---- Languages, dark mode, scaling ----

  for (const [asked, expected] of [["zh-CN", "zh-Hans"], ["de-DE", "de"]]) {
    await scenario(`i. language ${asked}`, async (notes) => {
      const app = await launch();
      const { page } = app;
      // WebView2 takes its language from Windows, so the page is told here and loaded again.
      const userAgent = await page.evaluate("navigator.userAgent");
      await page.send("Emulation.setUserAgentOverride", { userAgent, acceptLanguage: asked });
      await page.send("Page.reload");
      await sleep(1500);
      await page.wait(`document.documentElement.lang === ${JSON.stringify(expected)} && !!document.querySelector(".drop strong")`, `the window in ${expected}`);
      await front();
      await shot(`i-${expected}-empty`, app);
      await noMacWords(page);
      start([sample("two.pdf", `language ${asked}`, "scan.pdf")]);
      await page.wait(`[...document.querySelectorAll("small[data-kind]")].length === 4 && [...document.querySelectorAll("small[data-kind]")].every((s) => !["", "\\u2026"].includes(s.textContent))`, "the estimates", 90_000);
      await front();
      await shot(`i-${expected}-file`, app);
      await noMacWords(page);
      notes.push("language set through DevTools, not by changing Windows; check the screenshots for clipped text");
      await quit();
    });
  }

  await scenario("i. dark mode", async () => {
    await ps("theme", { light: 0 });
    try {
      const app = await launch([sample("two.pdf", "dark", "scan.pdf")]);
      await app.page.wait(`matchMedia("(prefers-color-scheme: dark)").matches && !!document.querySelector("#main")`, "a dark window with the file");
      await sleep(2500);
      await front();
      await shot("i-dark", app);
      await quit();
    } finally {
      await ps("theme", { light: 1 });
    }
  });

  await scenario("i. 150% scaling", async (notes) => {
    const app = await launch([sample("two.pdf", "scaled", "scan.pdf")], {}, "--force-device-scale-factor=1.5");
    await app.page.wait(`!!document.querySelector("#main")`, "the file");
    await sleep(2500);
    await front();
    await shot("i-150-percent", app);
    const seen = await app.page.evaluate("({ ratio: devicePixelRatio, width: innerWidth, wide: document.documentElement.scrollWidth })");
    notes.push(`ratio ${seen.ratio}, ${seen.width} CSS px wide`);
    check(seen.ratio >= 1.49, "the scale factor did not take effect");
    check(seen.wide <= seen.width + 1, "the page is wider than the window");
    await quit();
  });
  await killOwn();

  await scenario("d. originals unchanged", async (notes) => {
    for (const [file, hash] of originals) check(sha(file) === hash, `${file} changed`);
    notes.push(`${originals.size} files, SHA-256 the same`);
  });
  await scenario("j. nothing left running or in the temp folder", async () => {
    check(!(await processes("pulp.exe")).length, "pulp.exe is still running");
    check(!tempFolders().length, `left in the temp folder: ${tempFolders().join(", ")}`);
  });
  await scenario("no uncaught errors in any window", async () => {
    check(!pageErrors.length, pageErrors.join(" | "));
  });
}

await scenario("k. uninstall and registry", async (notes) => {
  const uninstaller = join(home, "uninstall.exe");
  check(existsSync(uninstaller), "there is no uninstaller");
  await run(uninstaller, ["/S"], { timeout: 120_000 });
  // It works on from a copy of itself, so wait for the results.
  await until(async () => !existsSync(exe) && !(await registry()).verb, "the app and its menu entry to go", 90_000);
  await sleep(3000);
  const r = await registry();
  say(`  ${JSON.stringify(r)}`);
  check(!r.verb && !r.progid && !r.openWith, "registry entries remain");
  check(r.default === pdfDefault, `the default for .pdf is now "${r.default}"`);
  if (!gone(home)) notes.push(`left in the install folder: ${readdirSync(home).join(", ")}`);
});
if (!before.default) await ps("setDefault", { value: null }).catch(() => {});

// ---- Summary ----

const failed = results.filter((r) => !r.ok).length;
const cell = (s) => String(s).replace(/\|/g, "\\|").replace(/\r?\n/g, " ").slice(0, 600);
const table = [
  `### Pulp on ${process.env.ImageOS ?? "Windows"}: ${failed ? `${failed} of ${results.length} failed` : `all ${results.length} passed`}`,
  "",
  "| Scenario | Result | Notes |",
  "|---|---|---|",
  ...results.map((r) => `| ${cell(r.name)} | ${r.ok ? "pass" : "**FAIL**"} | ${cell(r.notes.join("; "))} |`),
  "",
].join("\n");
writeFileSync(join(out, "summary.md"), table);
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, table);
say(table);
log.end(() => process.exit(failed ? 1 : 0));
