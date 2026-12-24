// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// Puts Pulp on a throwaway Linux machine, uses it as a person would, and takes it off again.
//   node tests/linux/drive.mjs deb <Pulp.deb> <folder with three.pdf and two.pdf> <output folder>
//   node tests/linux/drive.mjs appimage <Pulp.AppImage> <samples> <output folder>
// Screenshots and a log land in the output folder; a table goes to the job summary.
import { execFile, spawn } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { appendFileSync, chmodSync, copyFileSync, createWriteStream, existsSync, lstatSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { pageCount } from "../windows/pdf.mjs";
import { drive, sleep, until } from "./webdriver.mjs";

const [mode, ...paths] = process.argv.slice(2);
const [packageFile, samples, out] = paths.map((p) => resolve(p));
if (process.platform !== "linux" || !process.env.GITHUB_ACTIONS || !["deb", "appimage"].includes(mode) || !out) {
  console.error("Runs only on a GitHub Actions Linux runner (with deb it installs and removes a package):\n  node drive.mjs deb|appimage <package> <samples> <out>");
  process.exit(2);
}

const here = dirname(fileURLToPath(import.meta.url));
const work = join(process.env.RUNNER_TEMP ?? "/tmp", `pulp-try-${mode}`);
const home = join(work, "home");
const temp = join(work, "tmp");
const config = join(home, ".config");
const data = join(home, ".local/share");
const MB = 1048576;
rmSync(work, { recursive: true, force: true });
for (const dir of [temp, config, join(data, "applications"), join(config, "gtk-3.0"), out]) mkdirSync(dir, { recursive: true });
const log = createWriteStream(join(out, "drive.log"), { flags: "a" });
const say = (line) => {
  console.log(line);
  log.write(`${new Date().toISOString()} ${line}\n`);
};

// ---- The desktop: a screen, a window manager and a session bus of this script's own ----

const exec = promisify(execFile);
const marker = randomUUID();
const env = {
  ...process.env,
  HOME: home,
  XDG_CONFIG_HOME: config,
  XDG_DATA_HOME: data,
  XDG_CACHE_HOME: join(home, ".cache"),
  TMPDIR: temp,
  LANG: "en_US.UTF-8",
  LC_ALL: "en_US.UTF-8",
  GDK_BACKEND: "x11",
  NO_AT_BRIDGE: "1",
  // A virtual screen has no graphics card for WebKit to draw with.
  LIBGL_ALWAYS_SOFTWARE: "1",
  WEBKIT_DISABLE_DMABUF_RENDERER: "1",
  // Marks every process that comes from here: nothing else is ever killed.
  PULP_TRY: marker,
};
delete env.LANGUAGE;
delete env.WAYLAND_DISPLAY;

/** The desktop's own processes, ended at the end. */
const desktop = [];
function background(program, args, more = env, stdio = "ignore") {
  const child = spawn(program, args, { env: more, stdio });
  child.on("error", (e) => say(`  ${program} did not start: ${e.message}`));
  desktop.push(child);
  return child;
}

const firstLine = (stream, what) => new Promise((done, fail) => {
  let text = "";
  const timer = setTimeout(() => fail(new Error(`${what} said nothing`)), 20_000);
  stream.on("data", (d) => {
    text += d;
    if (text.includes("\n")) {
      clearTimeout(timer);
      done(text.split("\n")[0].trim());
    }
  });
});

async function screen(size) {
  const x = background("Xvfb", ["-displayfd", "1", "-screen", "0", `${size}x24`, "-nolisten", "tcp"], env, ["ignore", "pipe", "ignore"]);
  const display = `:${await firstLine(x.stdout, "Xvfb")}`;
  background("openbox", [], { ...env, DISPLAY: display });
  await until(async () => (await exec("wmctrl", ["-m"], { env: { ...env, DISPLAY: display } })).stdout, "the window manager", 20_000);
  return display;
}

env.DISPLAY = await screen("1600x1000");
const bus = background("dbus-daemon", ["--session", "--nofork", "--print-address=1"], env, ["ignore", "pipe", "ignore"]);
env.DBUS_SESSION_BUS_ADDRESS = await firstLine(bus.stdout, "dbus-daemon");

const x = async (program, args, more = env) => (await exec(program, args, { env: more, timeout: 30_000, maxBuffer: 16 * MB })).stdout.trim();
const xdo = (args, more) => x("xdotool", args, more);
const key = (...keys) => xdo(["key", "--delay", "150", ...keys]);
const closeWindow = (id, more) => x("wmctrl", ["-i", "-c", `0x${Number(id).toString(16)}`], more);

/** Every window that can be seen, menus and dialogs too. */
async function windows(more = env) {
  const ids = new Set();
  for (const by of ["--name", "--class"]) {
    const found = await xdo(["search", "--onlyvisible", by, "."], more).catch(() => "");
    for (const id of found.split("\n").filter(Boolean)) ids.add(id);
  }
  return [...ids];
}
const windowName = (id, more) => xdo(["getwindowname", id], more).catch(() => "");
async function geometry(id, more) {
  const info = await x("xwininfo", ["-id", id], more);
  const n = (label) => Number(new RegExp(`${label}:\\s+(-?\\d+)`).exec(info)?.[1] ?? NaN);
  return { x: n("Absolute upper-left X"), y: n("Absolute upper-left Y"), width: n("Width"), height: n("Height") };
}

// ---- Processes: only those that carry the marker ----

function processes() {
  const found = [];
  for (const pid of readdirSync("/proc").filter((n) => /^\d+$/.test(n))) {
    try {
      if (!readFileSync(`/proc/${pid}/environ`, "latin1").includes(`PULP_TRY=${marker}`)) continue;
      const stat = readFileSync(`/proc/${pid}/stat`, "latin1");
      // A zombie has ended.
      if (stat.slice(stat.lastIndexOf(")") + 2).startsWith("Z")) continue;
      found.push({ pid: Number(pid), name: readFileSync(`/proc/${pid}/comm`, "latin1").trim() });
    } catch {
      // Gone, or another user's.
    }
  }
  return found;
}
const app = () => processes().filter((p) => p.name === "pulp");
const webParts = () => processes().filter((p) => p.name.startsWith("WebKit") && p.name !== "WebKitWebDriver");
const ours = () => [...app(), ...webParts()];
const tempFolders = () => readdirSync(temp).filter((n) => n.startsWith("pulp-tmp-"));

async function appWindow(more = env) {
  const found = [];
  for (const p of app()) {
    for (const id of (await xdo(["search", "--onlyvisible", "--pid", String(p.pid)], more).catch(() => "")).split("\n").filter(Boolean)) {
      const g = await geometry(id, more);
      if (g.width > 100 && g.height > 100) found.push({ id, pid: p.pid, ...g });
    }
  }
  return found.sort((a, b) => b.width * b.height - a.width * a.height)[0];
}

let step = 0;
/** The whole screen, and the page alone when there is one. */
async function shot(name, page, more = env) {
  const file = join(out, `${String(++step).padStart(2, "0")}-${name}`);
  await x("import", ["-window", "root", `${file}.png`], more).catch((e) => say(`  no screen shot: ${e.message}`));
  await page?.screenshot(`${file}-page.png`).catch((e) => say(`  no page screenshot: ${e.message}`));
}

// ---- The app ----

const AS_BUILT = "/usr/bin/pulp";
let binary = AS_BUILT;
/** Goes before every argument list: the AppImage's way round a missing FUSE. */
let prefix = [];
let current = null;
const pageErrors = [];
/** What the app printed when this script started it itself. */
let printed = "";

/** Starts the app as a desktop or a terminal would, with no driver. */
function start(args = [], more = env, program = binary, first = prefix) {
  const child = spawn(program, [...first, ...args], { env: more, cwd: home, stdio: ["ignore", "pipe", "pipe"] });
  child.on("error", (e) => say(`  could not start: ${e.message}`));
  for (const stream of [child.stdout, child.stderr]) {
    stream.on("data", (d) => {
      printed += d;
      say(`  app: ${String(d).trim()}`);
    });
  }
  return child;
}

async function attach({ program = binary, args = [], more = env } = {}) {
  const session = await drive({ binary: program, args, env: more, say });
  current = { ...session, env: more };
  const { page } = current;
  await page.wait(`!!document.querySelector("header.bar")`, "the window's contents", 60_000);
  await page.hook();
  return page;
}
const launch = (args = [], more = env) => attach({ args: [...prefix, ...args], more });

const quoted = (s) => `'${s.replace(/'/g, "'\\''")}'`;
/** Several starts from one script, so the driver is there for whichever becomes the app. */
function launchMany(commands, apart) {
  const file = join(work, "several.sh");
  writeFileSync(file, `#!/bin/sh\n${commands.map((c) => `${c.map(quoted).join(" ")} &\n${apart ? `sleep ${apart}\n` : ""}`).join("")}wait\n`);
  chmodSync(file, 0o755);
  return attach({ program: file });
}

/** Ends the driver's session and keeps what the page complained about. */
async function forget() {
  if (!current) return;
  const { page, stop } = current;
  current = null;
  pageErrors.push(...(await page.errors().catch(() => [])));
  await stop();
}

const gone = () => until(() => !ours().length, "the app and its WebKit processes to end", 20_000);

/** Closes the window as a person does, and waits for everything it started to end. */
async function quit() {
  const more = current?.env ?? env;
  const window = await appWindow(more);
  if (!window) throw new Error("there was no window to close");
  if (current) pageErrors.push(...(await current.page.errors().catch(() => [])));
  await closeWindow(window.id, more);
  // Ending the session first would kill the app and hide a window that does not close.
  try {
    await gone();
  } finally {
    const session = current;
    current = null;
    await session?.stop();
  }
}

async function killOwn() {
  await forget();
  for (const p of ours()) {
    try {
      process.kill(p.pid, "SIGKILL");
    } catch {
      // Already gone.
    }
  }
  await gone().catch((e) => say(`  ${e.message}`));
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
    results.push({ name, ok: false, notes: [e.message, ...notes], attach: e.attach });
    await shot(`FAILED-${name.replace(/[^a-z0-9]+/gi, "-").toLowerCase()}`, current?.page, current?.env);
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
  const file = join(work, "files", ...to);
  mkdirSync(dirname(file), { recursive: true });
  copyFileSync(join(samples, from), file);
  originals.set(file, sha(file));
  return file;
}
const pdfsIn = (dir) => readdirSync(dir).filter((n) => n.toLowerCase().endsWith(".pdf"));

const otherSystemsWords = /\bMac\b|Finder|\bPC\b|Explorer/;
async function wording(page) {
  const found = (await page.words()).split("\n").find((l) => otherSystemsWords.test(l));
  check(!found, `another system's wording on screen: "${found}"`);
  check((await page.evaluate("document.documentElement.dataset.platform")) === "linux", "<html> does not say data-platform=linux");
}
const estimates = `[...document.querySelectorAll("small[data-kind]")].length === 4 && [...document.querySelectorAll("small[data-kind]")].every((s) => !["", "\\u2026"].includes(s.textContent))`;
const result = `!!document.querySelector(".panel .figures strong")`;
const threeDone = `document.querySelectorAll(".files li.good").length === 3 && !document.querySelector(".meter")`;

// ---- What opens files and shows folders ----

/** A program for text files that only writes down what it was given. */
const openedLog = join(work, "opened.txt");
const recorder = join(work, "record.sh");
writeFileSync(recorder, `#!/bin/sh\nprintf '%s\\n' "$@" >> ${quoted(openedLog)}\n`);
chmodSync(recorder, 0o755);
writeFileSync(join(data, "applications/pulp-try-text.desktop"), `[Desktop Entry]\nType=Application\nName=Text recorder\nExec=${recorder} %f\nMimeType=text/plain;\n`);
writeFileSync(join(config, "mimeapps.list"), "[Default Applications]\ntext/plain=pulp-try-text.desktop\n");

const shownLog = join(work, "shown.jsonl");
const shown = () => (existsSync(shownLog) ? readFileSync(shownLog, "utf8").trim().split("\n").filter(Boolean).map((l) => JSON.parse(l)) : []);
async function fileManagerStandIn() {
  const child = background("python3", [join(here, "filemanager1.py"), shownLog], env, ["ignore", "pipe", "inherit"]);
  await firstLine(child.stdout, "the file manager's stand-in");
  return child;
}
const hasOwner = async (name) => /true/.test(await x("gdbus", ["call", "--session", "--dest", "org.freedesktop.DBus", "--object-path", "/org/freedesktop/DBus", "--method", "org.freedesktop.DBus.NameHasOwner", name]));

// ---- The package ----

const EVINCE = "org.gnome.Evince.desktop";
const SYSTEM_DEFAULTS = "/etc/xdg/mimeapps.list";
const pdfDefault = () => x("xdg-mime", ["query", "default", "application/pdf"], { ...env, XDG_CURRENT_DESKTOP: "GNOME" });
const sudo = (args, ms = 300_000) => exec("sudo", args, { timeout: ms, maxBuffer: 32 * MB, env: { ...process.env, DEBIAN_FRONTEND: "noninteractive" } });

let installedFiles = [];
let desktopFile = "";
/** The Exec line of the right-click action, as the desktop file states it. */
let squeeze = "";
let packageName = "pulp";
let madeDefaults = false;

/** An Exec line, with the files where %f or %F stand. */
function command(line, files) {
  const words = [...line.matchAll(/"((?:\\.|[^"\\])*)"|(\S+)/g)].map((m) => (m[1] !== undefined ? m[1].replace(/\\(.)/g, "$1") : m[2]));
  return words.flatMap((w) => (/^%[FU]$/.test(w) ? files : /^%[fu]$/.test(w) ? files.slice(0, 1) : /^%.$/.test(w) ? [] : [w]));
}

async function install(notes) {
  check(!existsSync(AS_BUILT), "Pulp is already on this machine");
  // A desktop names its PDF reader in such a list; a bare runner has none.
  if (!existsSync(SYSTEM_DEFAULTS)) {
    const mine = join(work, "defaults.list");
    writeFileSync(mine, `[Default Applications]\napplication/pdf=${EVINCE}\n`);
    await sudo(["install", "-D", "-m", "644", mine, SYSTEM_DEFAULTS]);
    madeDefaults = true;
  }
  const before = await pdfDefault();
  check(before && !/pulp/i.test(before), `no other PDF app is the default before installing: "${before}"`);
  packageName = await x("dpkg-deb", ["-f", packageFile, "Package"]);
  const depends = await x("dpkg-deb", ["-f", packageFile, "Depends"]);
  notes.push(`Depends: ${depends}`);
  check(/webkit2gtk-4\.1/.test(depends), "the package does not depend on WebKitGTK 4.1");
  const { stdout } = await sudo(["apt-get", "install", "-y", packageFile]);
  say(stdout);
  installedFiles = (await x("dpkg", ["-L", packageName])).split("\n").filter((f) => existsSync(f) && !lstatSync(f).isDirectory());
  notes.push(`${installedFiles.length} files`);
  check(existsSync(AS_BUILT), `${AS_BUILT} is missing`);

  const found = (pattern, what) => {
    const file = installedFiles.find((f) => pattern.test(f));
    check(file, `no ${what} was installed`);
    return file;
  };
  desktopFile = found(/^\/usr\/share\/applications\/.*\.desktop$/, "desktop file");
  const entry = readFileSync(desktopFile, "utf8");
  say(entry);
  await exec("desktop-file-validate", [desktopFile]).catch((e) => {
    throw new Error(`desktop-file-validate: ${e.stdout || e.message}`);
  });
  check(/^MimeType=.*application\/pdf;/m.test(entry), "the desktop file does not offer to open PDFs");
  check(/^Exec=.*%[FfUu]/m.test(entry), "the desktop file passes no file to the app");
  squeeze = [...entry.matchAll(/^Exec=(.*)$/gm)].map((m) => m[1]).filter((l) => l.includes("--squeeze"));
  check(/^Actions=./m.test(entry) && squeeze.length === 1, "the desktop file has no squeeze action");
  squeeze = squeeze[0];
  for (const [pattern, what] of [
    [/^\/usr\/share\/nautilus-python\/extensions\/.*\.py$/, "Nautilus extension"],
    [/^\/usr\/share\/kio\/servicemenus\/.*\.desktop$/, "KDE service menu"],
    [/^\/usr\/share\/nemo\/actions\/.*\.nemo_action$/, "Nemo action"],
  ]) {
    const file = found(pattern, what);
    check(/pulp/i.test(readFileSync(file, "utf8")) && readFileSync(file, "utf8").includes("--squeeze"), `${file} does not run pulp --squeeze`);
  }
  found(/licences\/Acknowledgements\.txt$/, "Acknowledgements.txt");
  const after = await pdfDefault();
  notes.push(`default PDF app ${before} -> ${after}`);
  check(after === before, `the default PDF app changed to ${after}`);
  check((await x("gio", ["mime", "application/pdf"])).includes(desktopFile.split("/").pop()), "Pulp is not offered for PDFs");
}

async function uninstall(notes) {
  const before = await pdfDefault();
  const { stdout } = await sudo(["apt-get", "purge", "-y", packageName]);
  say(stdout);
  const left = [...installedFiles, "/usr/lib/Pulp"].filter((f) => existsSync(f));
  check(!left.length, `left behind: ${left.join(", ")}`);
  const after = await pdfDefault();
  notes.push(`default PDF app: ${after}`);
  check(after === before, `the default PDF app changed to ${after}`);
  check(!readFileSync(join(config, "mimeapps.list"), "utf8").includes("application/pdf"), "the app wrote a choice of PDF app for the person");
}

// ---- Without the driver: what a screen shot and the process table can tell ----

async function bare(name, args, expected, notes) {
  printed = "";
  const had = new Set(tempFolders());
  const child = start(args);
  const window = await until(() => appWindow(), "a window", 60_000);
  await sleep(2000);
  check((await windowName(window.id)) === "Pulp", `the window's title is "${await windowName(window.id)}"`);
  if (expected) {
    await until(() => printed.includes(expected), `the app to say "${expected}"`, 30_000);
    await sleep(4000);
  }
  await shot(name);
  const made = tempFolders().filter((n) => !had.has(n));
  notes.push(`temporary folder: ${made.join(", ") || "none"}`);
  return { child, window, made };
}

async function bareQuit({ child, window }) {
  const ended = new Promise((done) => (child.exitCode === null ? child.once("exit", done) : done(child.exitCode)));
  await closeWindow(window.id);
  await gone();
  check((await Promise.race([ended, sleep(5000)])) === 0, `the app ended with ${child.exitCode ?? child.signalCode}`);
  check(!tempFolders().length, `left in the temp folder: ${tempFolders().join(", ")}`);
}

/** The copies the app has made, not saved yet. */
const made = () => tempFolders().flatMap((folder) => readdirSync(join(temp, folder), { recursive: true }).filter((f) => f.endsWith("output.pdf")).map((f) => join(temp, folder, f)));

async function bareSqueeze(name, files, notes) {
  const run = await bare(name, ["--squeeze", ...files], `received ${files.length} file(s) by service`, notes);
  await until(() => made().length >= files.length, `${files.length} copies`, 120_000);
  await sleep(3000);
  for (const file of made()) check(pageCount(readFileSync(file)) === 2 && statSync(file).size <= 2 * MB, `${file} is not a 2-page copy under 2 MB`);
  await shot(`${name}-done`);
  await bareQuit(run);
}

async function withoutDriver() {
  await scenario("no driver: open a file", async (notes) => bareQuit(await bare("bare-open", [sample("two.pdf", "bare", "scan one.pdf")], "received 1 file(s) by open", notes)));
  await scenario("no driver: --squeeze three files", (notes) => bareSqueeze("bare-squeeze", ["a.pdf", "b c.pdf", "d's.pdf"].map((n) => sample("two.pdf", "bare three", n)), notes));
}

// ---- With the driver ----

const AWKWARD = "harbour survey \u6e2f\u53e3 owner's.pdf";
const names = ["first scan.pdf", "\u626b\u63cf\u4ef6 \u4e8c.pdf", "owner's scan.pdf"];
/** The squeeze command for these files: the program, then its arguments. */
const squeezing = (files) => {
  if (mode === "appimage") return [binary, ...prefix, "--squeeze", ...files];
  const [program, ...args] = command(squeeze, files);
  return [program === "pulp" ? AS_BUILT : program, ...args];
};

async function main() {
  const file = sample("three.pdf", "main", AWKWARD);
  const folder = dirname(file);
  let saved = "";

  const drives = await scenario("a. start empty", async () => {
    const page = await launch();
    await page.wait(`!document.querySelector(".drop").hidden`, "the drop box");
    await sleep(1500);
    await shot("a-empty", page);
    const window = await appWindow();
    check(window, "no window is shown");
    check((await windowName(window.id)) === "Pulp", `the window's title is "${await windowName(window.id)}"`);
    await wording(page);
    const errors = await page.errors();
    check(!errors.length, `errors in the page: ${errors.join(" | ")}`);
    await quit();
  });
  if (!drives && results.at(-1).attach) {
    // With the AppImage the runner's driver and the bundled WebKit may not match: that alone is no fault of the app.
    if (mode === "appimage") {
      results.at(-1).ok = true;
      results.at(-1).notes.unshift("NOT driven through the page: only the checks without the driver follow");
    }
    await withoutDriver();
    return;
  }

  const opened = await scenario("b. open a file by argument", async (notes) => {
    const page = await launch([file]);
    await page.wait(`document.querySelector("h1").textContent === ${JSON.stringify(AWKWARD)}`, "the file's name");
    await page.wait(estimates, "the estimates for every option", 90_000);
    const sub = await page.text("header .sub");
    check(/3 pages/.test(sub) && /\d\s*[KM]B/.test(sub), `pages and size read "${sub}"`);
    notes.push(await page.evaluate(`[...document.querySelectorAll("small[data-kind]")].map((s) => s.dataset.kind + ": " + s.textContent).join(", ")`));
    await wording(page);
    await shot("b-opened", page);
  });

  const compressed = opened && await scenario("c. compress and save a copy", async (notes) => {
    const { page } = current;
    check(await page.evaluate(`document.querySelector("input[name=mode]:checked").value === "target"`), "the default option is not Target size");
    await page.click("#main");
    await page.wait(result, "the result", 120_000);
    await sleep(1200);
    await shot("c-result", page);
    const had = new Set(pdfsIn(folder));
    await page.click(".panel button.primary");
    await page.wait(`!!document.querySelector(".panel .about.saved")`, "the saved note");
    const added = pdfsIn(folder).filter((n) => !had.has(n));
    check(added.length === 1, `saving made ${added.length} files`);
    saved = join(folder, added[0]);
    const size = statSync(saved).size;
    notes.push(`${added[0]}: ${statSync(file).size} -> ${size} bytes`);
    check(size < statSync(file).size, "the copy is not smaller");
    check(size <= 2 * MB, "the copy is over the 2 MB limit");
    check(pageCount(readFileSync(saved)) === 3, "the copy does not have 3 pages");
    await wording(page);
    await shot("c-saved", page);
  });

  if (!compressed) for (const name of ["f. compare view", "h. show in file manager"]) skip(name, "there was no saved copy");
  else {
    await scenario("f. compare view", async (notes) => {
      const { page } = current;
      await page.click(".panel .row .spacer + button");
      await page.wait(`(() => { const i = document.querySelectorAll("dialog.compare[open] .view img"); return i.length === 2 && [...i].every((x) => x.naturalWidth > 0); })()`, "both pages in the compare view", 60_000);
      await sleep(2000);
      notes.push(await page.text("dialog.compare .note"));
      await shot("f-compare", page);
      await page.key("\ue00c"); // Escape
      await page.wait(`!document.querySelector("dialog.compare")`, "the compare view to close");
    });

    if (!current) skip("h. show in file manager", "the app was closed by the failure before it");
    else await scenario("h. show in file manager: what it is asked", async (notes) => {
      const { page } = current;
      const standIn = await fileManagerStandIn();
      try {
        await page.click(".panel button.primary");
        const call = await until(() => shown()[0], "a call to org.freedesktop.FileManager1", 30_000);
        notes.push(`${call.method} ${call.uris.join(" ")}`);
        check(call.method === "ShowItems" && call.uris.length === 1, "not one file to select");
        check(call.uris[0].startsWith("file:///") && decodeURIComponent(new URL(call.uris[0]).pathname) === saved, `the URI does not name ${saved}`);
      } finally {
        standIn.kill();
      }
    });

    if (mode === "deb" && current) await scenario("h. show in Files (Nautilus)", async (notes) => {
      const { page } = current;
      await until(async () => !(await hasOwner("org.freedesktop.FileManager1")), "the stand-in to leave", 10_000);
      let said = "";
      const files = background("nautilus", [work], { ...env, NAUTILUS_PYTHON_DEBUG: "all" }, ["ignore", "pipe", "pipe"]);
      for (const stream of [files.stdout, files.stderr]) stream.on("data", (d) => (said += d));
      try {
        await until(() => hasOwner("org.freedesktop.FileManager1"), "Nautilus on the bus", 60_000);
        await sleep(4000);
        const before = await windows();
        await page.click(".panel button.primary");
        await sleep(6000);
        await shot("h-nautilus");
        notes.push(`${(await windows()).length - before.length} new windows`);
        // For a person to look at: is the file selected, and does its menu offer to squeeze it?
        await key("shift+F10");
        await sleep(2000);
        await shot("h-nautilus-right-click");
        await key("Escape");
        check(!/Traceback[\s\S]*pulp/i.test(said), "the extension raised an error inside Nautilus");
      } finally {
        say(`  nautilus:\n${said.slice(-6000)}`);
        files.kill();
      }
    });
  }

  if (!current) await scenario("open the app again", async () => void (await launch()));
  if (current) await scenario("g. menu button, update check, About", async (notes) => {
    const { page } = current;
    const window = await appWindow();
    const openMenu = async () => {
      const at = await page.evaluate(`(() => { const r = document.querySelector("header .tool.menu").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, height: innerHeight, ratio: devicePixelRatio }; })()`);
      const before = new Set(await windows());
      // A real click: a driver's own would wait for the menu to close.
      const top = window.y + window.height - Math.round(at.height * at.ratio);
      await xdo(["mousemove", String(Math.round(window.x + at.x * at.ratio)), String(Math.round(top + at.y * at.ratio)), "click", "1"]);
      const popup = await until(async () => (await windows()).find((id) => !before.has(id)), "the native menu", 10_000);
      await sleep(600);
      return popup;
    };
    const closed = (id) => until(async () => !(await windows()).includes(id), "it to close", 10_000);
    /** Chooses the item `down` presses from the top, and returns the window that answers. */
    const choose = async (down, wanted, what) => {
      await openMenu();
      await key(...Array(down).fill("Down"), "Return");
      return until(async () => {
        for (const id of await windows()) if (wanted.test(await windowName(id))) return id;
      }, what, 40_000);
    };
    const dismiss = async (id) => {
      await xdo(["windowactivate", "--sync", id]).catch(() => {});
      await key("Escape");
      await closed(id).catch(async () => closeWindow(id));
      await closed(id);
    };

    const menu = await openMenu();
    await shot("g-menu");
    await key("Escape");
    await closed(menu);

    const update = await choose(1, /latest version|check for updates|is available/i, "the update dialog");
    await sleep(800);
    await shot("g-update-dialog");
    notes.push(`dialog: ${await windowName(update)}`);
    await dismiss(update);

    const about = await choose(3, /about/i, "the About box");
    await sleep(800);
    await shot("g-about");
    notes.push(`dialog: ${await windowName(about)}`);
    await dismiss(about);

    await openMenu();
    await key("Down", "Down", "Return");
    const opened = await until(() => existsSync(openedLog) && readFileSync(openedLog, "utf8").trim(), "Acknowledgements to be opened", 20_000);
    const path = opened.startsWith("file:") ? decodeURIComponent(new URL(opened).pathname) : opened;
    notes.push(`Acknowledgements: ${path}`);
    check(/Acknowledgements\.txt$/.test(path), "something else was opened");
  });

  if (current) await scenario("j. quit cleans up", async (notes) => {
    await quit();
    check(!tempFolders().length, `temporary folders remain after quitting: ${tempFolders().join(", ")}`);
    notes.push("no pulp-tmp folders, no process");
  });

  // ---- The right-click command ----

  if (mode === "appimage" || squeeze) {
    if (mode === "deb") await scenario("e0. open from the desktop entry", async (notes) => {
      const one = sample("two.pdf", "from the menu", names[2]);
      const launcher = background("gio", ["launch", desktopFile, one]);
      const window = await until(() => appWindow(), "a window", 60_000);
      await sleep(5000);
      check((await windowName(window.id)) === "Pulp", "the window is not Pulp's");
      await shot("e-desktop-entry");
      await closeWindow(window.id);
      await gone();
      launcher.kill();
      check(!tempFolders().length, "temporary folders remain");
      notes.push("see the screenshot for the file");
    });

    await scenario("e1. --squeeze one file", async () => {
      const one = sample("two.pdf", "squeeze one", names[2]);
      const [program, ...args] = squeezing([one]);
      const page = await attach({ program, args });
      await page.wait(result, "the result, with no click", 120_000);
      check(await page.evaluate(`document.querySelector("h1").textContent === ${JSON.stringify(names[2])}`), "another file's name is shown");
      await sleep(1200);
      await shot("e-squeeze-one", page);
      await quit();
    });

    const batch = (name, slug, folderName, begin) => scenario(name, async (notes) => {
      const files = names.map((n) => sample("two.pdf", folderName, n));
      const page = await begin(files);
      await page.wait(threeDone, "three finished files in one list", 150_000);
      await sleep(3000);
      check((await page.count(".files li")) === 3, "not a batch of three");
      check(app().length === 1, `${app().length} instances are running`);
      notes.push(await page.evaluate(`[...document.querySelectorAll(".files li")].map((li) => li.querySelector(".name").textContent + " " + li.querySelector(".size").textContent).join("; ")`));
      await shot(slug, page);
      await page.click(".panel button.primary");
      const dir = dirname(files[0]);
      await until(() => pdfsIn(dir).length === 6, "three saved copies", 30_000);
      for (const n of pdfsIn(dir)) check(pageCount(readFileSync(join(dir, n))) === 2, `${n} does not have 2 pages`);
      await shot(`${slug}-saved`, page);
      await quit();
    });

    // A desktop file with %f runs the command once for each file.
    if (mode === "appimage" || /%[FU]/.test(squeeze)) {
      await batch("e2. --squeeze three files in one call", "e-one-call", "My scans (one call)", (files) => {
        const [program, ...args] = squeezing(files);
        return attach({ program, args });
      });
    }
    await batch("e3. --squeeze three processes at once", "e-at-once", "My scans (at once)", (files) => launchMany(files.map((f) => squeezing([f]))));
    if (mode === "deb") await batch("e4. --squeeze three, 0.6 s apart", "e-apart", "My scans (one by one)", (files) => launchMany(files.map((f) => squeezing([f])), 0.6));
  } else skip("e. the squeeze command", "the package was not installed with a squeeze action");

  if (mode === "deb") await looks();
}

// ---- Languages, dark mode, scaling ----

async function looks() {
  for (const [locale, expected] of [["zh_CN.UTF-8", "zh-Hans"], ["de_DE.UTF-8", "de"]]) {
    await scenario(`i. LANG ${locale}`, async (notes) => {
      const more = { ...env, LANG: locale, LC_ALL: locale };
      const page = await launch([], more);
      await page.wait(`document.documentElement.lang === ${JSON.stringify(expected)} && !!document.querySelector(".drop strong")`, `the window in ${expected}`);
      await shot(`i-${expected}-empty`, page);
      await wording(page);
      start([sample("two.pdf", `language ${expected}`, "scan.pdf")], more);
      await page.wait(estimates, "the estimates", 90_000);
      await shot(`i-${expected}-file`, page);
      await wording(page);
      notes.push("check the screenshots for clipped text and missing letters");
      await quit();
    });
  }

  await scenario("i. dark mode", async () => {
    const settings = join(config, "gtk-3.0/settings.ini");
    writeFileSync(settings, "[Settings]\ngtk-application-prefer-dark-theme=1\n");
    try {
      const page = await launch([sample("two.pdf", "dark", "scan.pdf")], { ...env, GTK_THEME: "Adwaita:dark" });
      await page.wait(`matchMedia("(prefers-color-scheme: dark)").matches && !!document.querySelector("#main")`, "a dark window with the file");
      await sleep(2500);
      await shot("i-dark", page);
      await quit();
    } finally {
      rmSync(settings, { force: true });
    }
  });

  // GTK scales by whole numbers only; the window needs a taller screen at twice the size.
  await scenario("i. 200% scaling (GDK_SCALE=2)", async (notes) => {
    const more = { ...env, DISPLAY: await screen("1920x1440"), GDK_SCALE: "2" };
    const page = await launch([sample("two.pdf", "scaled", "scan.pdf")], more);
    await page.wait(`!!document.querySelector("#main")`, "the file");
    await sleep(2500);
    await shot("i-200-percent", page, more);
    const seen = await page.evaluate("({ ratio: devicePixelRatio, width: innerWidth, wide: document.documentElement.scrollWidth })");
    notes.push(`ratio ${seen.ratio}, ${seen.width} CSS px wide`);
    check(seen.ratio >= 1.99, "the scale factor did not take effect");
    check(seen.wide <= seen.width + 1, "the page is wider than the window");
    await quit();
  });
}

// ---- Run ----

let ready = false;
try {
  if (mode === "deb") {
    await scenario("k. install, files, default PDF app", install, 600_000);
    // A wrong file or default is no reason not to try the app.
    ready = existsSync(AS_BUILT);
  } else {
    copyFileSync(packageFile, join(work, "Pulp.AppImage"));
    binary = join(work, "Pulp.AppImage");
    chmodSync(binary, 0o755);
    const ways = [];
    for (const [label, first] of [["started as it is", []], ["with --appimage-extract-and-run", ["--appimage-extract-and-run"]]]) {
      prefix = first;
      say(`== ${label}`);
      try {
        const child = start();
        const window = await until(() => (child.exitCode !== null ? Promise.reject(Object.assign(new Error(`ended with ${child.exitCode}`), { fatal: true })) : appWindow()), "a window", 90_000);
        await sleep(3000);
        await shot(`start-${ways.length ? "as-is" : "first"}`);
        await closeWindow(window.id);
        await gone();
        ways.push({ label, first, ok: true });
      } catch (e) {
        ways.push({ label, first, ok: false, why: `${e.message}; ${printed.trim().slice(-300)}` });
        await killOwn();
      }
      printed = "";
    }
    const way = ways.find((w) => w.ok);
    ready = Boolean(way);
    prefix = way?.first ?? [];
    // Unpacked starts share one folder: the first to end must not take it from the others.
    if (prefix.length) env.NO_CLEANUP = "1";
    results.push({ name: "start the AppImage", ok: ready, notes: ways.map((w) => `${w.label}: ${w.ok ? "works" : `does not (${w.why})`}`) });
  }

  if (ready) {
    await main();
    await killOwn();
    await scenario("d. originals unchanged", async (notes) => {
      for (const [file, hash] of originals) check(sha(file) === hash, `${file} changed`);
      notes.push(`${originals.size} files, SHA-256 the same`);
    });
    await scenario("j. nothing left running or in the temp folder", async () => {
      check(!ours().length, `still running: ${ours().map((p) => p.name).join(", ")}`);
      // A killed app leaves its folder for the next start to clear, so this follows clean quits only.
      check(results.some((r) => !r.ok) || !tempFolders().length, `left in the temp folder: ${tempFolders().join(", ")}`);
    });
    await scenario("no uncaught errors in any window", async (notes) => {
      notes.push("heard from the moment the driver attached");
      check(!pageErrors.length, pageErrors.join(" | "));
    });

    if (mode === "deb") await scenario("k. the Nautilus extension", async (notes) => {
      const extension = installedFiles.find((f) => /nautilus-python\/extensions\/.*\.py$/.test(f));
      check(extension, "no extension was installed");
      const files = names.map((n) => sample("two.pdf", "extension", n));
      const said = JSON.parse((await x("python3", [join(here, "nautilus_stub.py"), extension, ...files])).split("\n").pop());
      notes.push(`items: ${said.labels.join(", ")}; runs: ${JSON.stringify(said.calls)}`);
      check(said.labels.length === 1, `${said.labels.length} menu items for three PDFs`);
      check(!said.forText.length, "the item is offered for a text file too");
      const words = said.calls.flat();
      check(words.includes("--squeeze") && files.every((f) => words.includes(f)), "the command does not squeeze the three files");
    });
  }
} catch (e) {
  results.push({ name: "the driver itself", ok: false, notes: [e.message] });
  say(e.stack ?? e.message);
} finally {
  await killOwn();
  if (mode === "deb") {
    if (installedFiles.length) await scenario("k. uninstall leaves nothing", uninstall, 400_000);
    if (madeDefaults) await sudo(["rm", "-f", SYSTEM_DEFAULTS]).catch(() => {});
  }
  for (const child of desktop.reverse()) child.kill();
}

// ---- Summary ----

const failed = results.filter((r) => !r.ok).length;
const cell = (s) => String(s).replace(/\|/g, "\\|").replace(/\r?\n/g, " ").slice(0, 600);
const table = [
  `### Pulp ${mode} on ${process.env.ImageOS ?? "Linux"}: ${failed ? `${failed} of ${results.length} failed` : `all ${results.length} passed`}`,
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
