// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// A stand-in for the Rust side, for looking at the window in a browser. Never part of a build.
// Choose with ?scenario=… (see SCENARIOS); add &launch=service for the right-click item,
// and &platform=windows for the Windows window. &gaps=428 (or 100,430 for three) hands the files over in parts,
// that many ms apart; &later=open makes the parts after the first hand-opened. &reduced acts as reduced motion.
import type { Backend, DragState } from "./backend";
import type { Estimated, Fault, Figure, Info, JobEvent, JobResult, Mode, Opened, Phase, Progress } from "./api";

const MB = 1048576;
interface Scenario {
  seconds: number;
  stall?: number;
  ratio?: number;
  /** Set to end over the limit at this many bytes. */
  misses?: number;
  noGain?: boolean;
  password?: boolean;
  damaged?: boolean;
  signed?: boolean;
  textDpi?: number;
  files?: number;
  /** The second file is locked and the last damaged. */
  mixed?: boolean;
  /** Another size for the first sample. */
  bytes?: number;
}
export const SCENARIOS: Record<string, Scenario> = {
  empty: { seconds: 5 },
  fast: { seconds: 0.2 },
  normal: { seconds: 5 },
  slow: { seconds: 25, stall: 8 },
  met: { seconds: 2 },
  missed: { seconds: 3, misses: 3.1 * MB },
  nearmiss: { seconds: 1, misses: 2.03 * MB },
  nogain: { seconds: 1.5, noGain: true },
  password: { seconds: 3, password: true },
  damaged: { seconds: 1, damaged: true },
  signed: { seconds: 2, signed: true },
  textdpi: { seconds: 3, textDpi: 184 },
  huge: { seconds: 2, bytes: 45 * MB },
  tiny: { seconds: 1, bytes: 0.09 * MB },
  batch: { seconds: 2, files: 5 },
  mixed: { seconds: 2, files: 5, mixed: true },
};
const params = new URLSearchParams(location.search);
const chosen = params.get("scenario") ?? "empty";
const scenario = SCENARIOS[chosen] ?? SCENARIOS.normal;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const fault = (code: Fault["code"], message: string): Fault => ({ code, message });

interface Sample { name: string; bytes: number; pages: number; kind: "report" | "letter" | "slides" }
const samples: Sample[] = [
  { name: "Harbour survey (sample).pdf", bytes: 14.2 * MB, pages: 24, kind: "report" },
  { name: "Letter to the allotment society (sample).pdf", bytes: 6.4 * MB, pages: 3, kind: "letter" },
  { name: "Tide tables, slides (sample).pdf", bytes: 31.5 * MB, pages: 18, kind: "slides" },
  { name: "Receipt (sample).pdf", bytes: 1.3 * MB, pages: 1, kind: "letter" },
  { name: "Field notes, spring (sample).pdf", bytes: 9.8 * MB, pages: 40, kind: "report" },
];
if (scenario.bytes) samples[0].bytes = scenario.bytes;
const pathOf = (s: Sample) => `/Users/sample/Documents/${s.name}`;
const sampleAt = (path: string) => samples.find((s) => pathOf(s) === path) ?? samples[0];

/** An invented page. `worn` draws it as a heavily compressed copy. */
async function paint(kind: Sample["kind"], page: number, width: number, worn: boolean): Promise<Blob> {
  const [pw, ph] = kind === "slides" ? [960, 600] : [760, 1000];
  const c = document.createElement("canvas");
  const draw = (w: number) => {
    c.width = w;
    c.height = Math.round((w * ph) / pw);
    const g = c.getContext("2d")!;
    g.scale(w / pw, w / pw);
    g.fillStyle = "#fff";
    g.fillRect(0, 0, pw, ph);
    const words = "the tide was out by nine and the survey boat moved along the north wall counting mooring rings and loose stones while the harbour clock ran four minutes slow".split(" ");
    const text = (x: number, y: number, w2: number, lines: number, px: number) => {
      g.fillStyle = "#30343a";
      g.font = `${px}px Georgia, serif`;
      let k = page * 7;
      for (let i = 0; i < lines; i++) {
        let line = "";
        while (g.measureText(line + words[k % words.length]).width < w2 * (i === lines - 1 ? 0.6 : 1)) line += words[k++ % words.length] + " ";
        g.fillText(line, x, y + i * px * 1.55);
      }
    };
    const scene = (x: number, y: number, w2: number, h2: number) => {
      const sky = g.createLinearGradient(0, y, 0, y + h2);
      sky.addColorStop(0, "#9fc4d6");
      sky.addColorStop(0.55, "#f1d9b8");
      sky.addColorStop(0.56, "#4c7f8f");
      sky.addColorStop(1, "#1d4552");
      g.save();
      g.beginPath();
      g.rect(x, y, w2, h2);
      g.clip();
      g.fillStyle = sky;
      g.fillRect(x, y, w2, h2);
      g.fillStyle = "#3c4a4f";
      for (let i = 0; i < 9; i++) g.fillRect(x + ((i * 97 + page * 31) % w2), y + h2 * (0.42 - (i % 3) * 0.05), 46, h2 * 0.2);
      g.strokeStyle = "rgba(255,255,255,.35)";
      for (let i = 0; i < 60; i++) {
        g.beginPath();
        const ly = y + h2 * 0.6 + ((i * 37) % (h2 * 0.4));
        g.moveTo(x + ((i * 83) % w2), ly);
        g.lineTo(x + ((i * 83) % w2) + 34, ly);
        g.stroke();
      }
      g.restore();
    };
    g.fillStyle = "#1c2024";
    if (kind === "report") {
      g.font = "700 44px Georgia, serif";
      g.fillText(page ? `Section ${page + 1}` : "Harbour survey", 80, 120);
      scene(80, 160, 600, 330);
      text(80, 545, 600, 6, 20);
      text(80, 755, 285, 7, 17);
      text(395, 755, 285, 7, 17);
    } else if (kind === "letter") {
      g.font = "italic 34px Georgia, serif";
      g.fillText("The Allotment Society", 80, 130);
      text(80, 240, 600, 9, 21);
      text(80, 560, 600, 7, 21);
      g.font = "italic 42px Georgia, serif";
      g.fillStyle = "#24407c";
      g.fillText("A. Sample", 80, 880);
    } else {
      scene(0, 0, 960, 390);
      g.font = "700 54px Georgia, serif";
      g.fillText(page ? `High water, week ${page}` : "Tide tables", 60, 470);
      text(60, 515, 820, 2, 22);
    }
    return g;
  };
  if (!worn) draw(width);
  else {
    draw(Math.min(width, 430));
    const small = await new Promise<Blob>((r) => c.toBlob((b) => r(b!), "image/jpeg", 0.42));
    const bmp = await createImageBitmap(small);
    c.width = width;
    c.height = Math.round((width * ph) / pw);
    c.getContext("2d")!.drawImage(bmp, 0, 0, c.width, c.height);
  }
  return new Promise((r) => c.toBlob((b) => r(b!), "image/png"));
}

const listeners = new Set<(e: JobEvent) => void>();
const drops = new Set<(paths: string[]) => void>();
const drags = new Set<(d: DragState) => void>();
const tell = (e: JobEvent) => listeners.forEach((f) => f(e));
const jobs = new Map<string, { path: string; stop: boolean; worn: boolean }>();
let estimating = 0;
let jobsRunning = 0;
let queue: Promise<unknown> = Promise.resolve();

async function info(path: string, password?: string): Promise<Info> {
  await sleep(60);
  const s = sampleAt(path);
  if (scenario.damaged || (scenario.mixed && s === samples[4])) throw fault("invalid", "not a PDF");
  if ((scenario.password || scenario.mixed) && password !== undefined && password !== "sample") throw fault("wrongPassword", "wrong password");
  const protects = !!scenario.password || (!!scenario.mixed && s === samples[1]);
  const locked = protects && password === undefined;
  return { name: s.name, bytes: Math.round(s.bytes), pages: locked ? null : s.pages, encrypted: protects, needsPassword: locked, signed: !!scenario.signed, looksScanned: locked ? null : s.kind === "letter" };
}

async function run(jobId: string, path: string, mode: Mode): Promise<JobResult> {
  const job = jobs.get(jobId)!;
  const s = sampleAt(path);
  const began = performance.now();
  if (job.stop) throw fault("cancelled", "cancelled");
  tell({ type: "started", jobId });
  // Uneven steps, as real pages are.
  const steps: [number, number, Phase][] = [];
  let at = 0;
  for (let i = 0; i < 26; i++) {
    at += 0.3 + ((i * 7919) % 13) / 6;
    steps.push([at, (i + 1) / 27, i < 3 ? "reading" : i < 5 ? "lossless" : i < 19 ? "images" : i < 24 ? "searching" : i < 25 ? "writing" : "checking"]);
  }
  const busy = scenario.seconds - (scenario.stall ?? 0);
  let best: number | null = null;
  for (const [i, [time, fraction, phase]] of steps.entries()) {
    const due = began + (time / at) * busy * 1000 + (i > 11 ? (scenario.stall ?? 0) * 1000 : 0);
    while (performance.now() < due) {
      await sleep(Math.min(40, Math.max(0, due - performance.now())));
      if (job.stop) throw fault("cancelled", "cancelled");
    }
    const paged = phase === "reading" || phase === "images";
    if (i > 18) best = Math.round(s.bytes * 0.2);
    const progress: Progress = { phase, done: paged ? Math.min(s.pages - 1, Math.floor(((i - (i < 3 ? 0 : 5)) / 14) * s.pages)) : 0, total: paged ? s.pages : 0, attempt: phase === "searching" ? i - 18 : 1, attemptsMax: 6, bestBytes: best, fraction };
    tell({ type: "progress", jobId, progress });
  }
  const target = mode.kind === "target" ? mode.bytes : null;
  const natural = { target: 0, balanced: 0.34, smallest: 0.14, lossless: 0.86 }[mode.kind] * s.bytes;
  let out = target === null ? natural : Math.min(target * 0.955, s.bytes * 0.8);
  if (scenario.misses) out = scenario.misses;
  // In a batch, one file cannot reach the limit.
  if (scenario.files && s.kind === "slides" && target !== null) out = Math.max(out, s.bytes * 0.12);
  const smaller = !scenario.noGain;
  out = Math.round(smaller ? out : s.bytes);
  job.worn = mode.kind !== "lossless" && smaller;
  return {
    jobId, inputBytes: Math.round(s.bytes), outputBytes: out, smaller, targetBytes: target, targetMet: target === null ? null : out <= target,
    dpi: 144, quality: 60, textDpi: scenario.textDpi ?? null, images: s.pages, pages: s.pages,
    warnings: scenario.signed ? ["signed"] : [],
    outputPath: smaller ? `/tmp/pulp/${jobId}.pdf` : null, elapsedMs: performance.now() - began,
  };
}

/** The scenario's files, at once or in parts as &gaps says. */
function handOver(f: (files: Opened[]) => void) {
  const gaps = params.get("gaps")?.split(",").map(Number) ?? [];
  const source = params.get("launch") === "service" ? "service" : "open";
  const all = samples.slice(0, Math.max(scenario.files ?? 1, gaps.length + 1)).map((s): Opened => ({ path: pathOf(s), source }));
  // The first part takes what is left after one for each later one.
  f(all.slice(0, all.length - gaps.length));
  let at = 0;
  gaps.forEach((gap, i) => {
    const file = all[all.length - gaps.length + i];
    setTimeout(() => f([params.get("later") === "open" ? { ...file, source: "open" } : file]), (at += gap));
  });
}

// The app asks before it is built, so this answers in time.
if (params.has("reduced")) {
  const ask = window.matchMedia.bind(window);
  window.matchMedia = (query) => (query.includes("reduced-motion: reduce") ? ask("all") : ask(query));
}

export const mock: Backend = {
  inspect: info,
  compress: (jobId, path, mode, password) => {
    void password;
    ((window as { pulpJobs?: string[] }).pulpJobs ??= []).push(path);
    jobs.set(jobId, { path, stop: false, worn: false });
    tell({ type: "queued", jobId });
    jobsRunning++;
    const done = queue.then(() => run(jobId, path, mode)).finally(() => jobsRunning--);
    queue = done.catch(() => {});
    return done;
  },
  estimate: async (files) => {
    const mine = ++estimating;
    for (const { id, path } of files) {
      const s = sampleAt(path);
      const at = (bytes: number, exact: boolean): Figure => ({ bytes: Math.round(bytes), low: Math.round(exact ? bytes : bytes * 0.96), high: Math.round(exact ? bytes : bytes * 1.04), exact });
      const figures: Estimated["figures"] = {};
      const steps: [keyof Estimated["figures"], Figure][] = [
        ["lossless", at(s.bytes * (scenario.noGain ? 1 : 0.86), true)],
        ["smallest", at(s.bytes * (scenario.noGain ? 1 : 0.14), false)],
        ["balanced", at(s.bytes * (scenario.noGain ? 1 : 0.34), false)],
        ["clearText", at(scenario.misses ?? s.bytes * 0.115, false)],
        ["floor", at(scenario.misses ?? (s.kind === "slides" ? s.bytes * 0.12 : s.bytes * 0.08), false)],
      ];
      for (const [i, [kind, figure]] of steps.entries()) {
        await sleep(i ? 350 : 60);
        while (jobsRunning) await sleep(50);
        if (mine !== estimating) return;
        figures[kind] = figure;
        tell({ type: "estimate", estimate: { id, figures: { ...figures }, done: i === steps.length - 1 } });
      }
    }
  },
  cancel: async (jobId) => {
    const job = jobs.get(jobId);
    if (job) job.stop = true;
  },
  save: async (_, destination) => destination,
  saveBeside: async (jobId, word) => {
    await sleep(120);
    return jobs.get(jobId)!.path.replace(/\.pdf$/, ` (${word}).pdf`);
  },
  setMenu: async () => {},
  showMenu: async (x, y) => console.info("menu at", x, y),
  renderPage: async (from, page, width) => {
    await sleep(30);
    if ("path" in from) return paint(sampleAt(from.path).kind, page, width, false);
    const job = jobs.get(from.jobId)!;
    return paint(sampleAt(job.path).kind, page, width, job.worn);
  },
  reveal: async () => {},
  onJob: async (f) => (listeners.add(f), () => listeners.delete(f)),
  onOpened: async (f: (files: Opened[]) => void) => {
    if (chosen !== "empty") handOver(f);
    return () => {};
  },
  onDrop: async (f) => (drops.add(f), () => drops.delete(f)),
  onDrag: async (f) => (drags.add(f), () => drags.delete(f)),
  pickFiles: async () => [pathOf(samples[0])],
  pickDestination: async (path) => path,
  // ?update=newer|same|older|offline|timeout|limited|odd runs one check at once; &answer=yes presses
  // the first button. What the dialog would say is in window.pulpUpdate.
  onCheckUpdates: async (f) => {
    if (params.has("update")) setTimeout(f, 300);
    return () => {};
  },
  appVersion: async () => "0.1.1",
  latestRelease: async (signal) => {
    const how = params.get("update");
    if (how === "offline") throw new TypeError("Load failed");
    if (how === "timeout") await new Promise((_, reject) => signal.addEventListener("abort", () => reject(signal.reason)));
    const tag = how === "newer" ? "v0.1.10" : how === "older" ? "v0.1.0" : "v0.1.1";
    return new Response(how === "odd" ? "<html>" : JSON.stringify({ tag_name: tag, assets: [{ name: `Pulp_${tag.slice(1)}_x64-setup.exe` }, { name: `Pulp_${tag.slice(1)}_amd64.AppImage` }] }), { status: how === "limited" ? 403 : 200 });
  },
  ask: async (title, text, yes, no) => {
    shown({ title, text, buttons: [yes, no] });
    return params.get("answer") === "yes";
  },
  tell: async (title, text) => shown({ title, text, buttons: ["OK"] }),
  openReleases: async () => shown({ opened: "releases page" }),
};

function shown(what: object) {
  const log = ((window as { pulpUpdate?: object[] }).pulpUpdate ??= []);
  log.push(what);
  console.info("update check:", JSON.stringify(what));
}

// Drags from the desktop give no paths in a browser, so any dropped file stands for the samples.
for (const type of ["dragenter", "dragover", "dragleave", "drop"] as const) {
  window.addEventListener(type, (e) => {
    e.preventDefault();
    if (type === "dragleave" && e.relatedTarget) return;
    const paths = samples.slice(0, Math.max(1, e.dataTransfer?.items.length ?? 1)).map(pathOf);
    drags.forEach((f) => f({ type: type === "drop" ? "drop" : (type.slice(4) as "enter" | "over" | "leave"), x: e.clientX, y: e.clientY, paths }));
    if (type === "drop") drops.forEach((f) => f(paths));
  });
}
