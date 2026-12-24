// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
import type { Estimated, Fault, Figure, Info, JobResult, Mode, Opened, Progress } from "./api";
import type { Backend } from "./backend";
import { openCompare } from "./compare";
import { h, icon, icons } from "./dom";
import { MB, percentSaved, size, sizeOver, sizeRange } from "./format";
import { LimitControl, PRESETS, tidy } from "./limit";
import { baseName } from "./paths";
import { isPc, isWindows, shortcutLetter } from "./platform";
import { Stage, type Face, type Mark, type StackInfo } from "./stage/stage";
import { t } from "./strings";

type Kind = Mode["kind"];
type State = "loading" | "locked" | "damaged" | "ready" | "queued" | "working" | "done" | "missed" | "noGain" | "fits" | "cancelled" | "failed";

interface Item {
  id: string;
  path: string;
  name: string;
  state: State;
  info?: Info;
  password?: string;
  face: Face;
  faceReady?: Promise<void>;
  inspected?: Promise<void>;
  jobId?: string;
  progress?: Progress;
  result?: JobResult;
  /** What real runs at a size limit showed: the smallest copy there is, or the smallest one made. */
  ran?: { floor?: number; fit?: number };
  message?: "wrongPassword" | "saveFailed" | "saveOriginal";
  savedPath?: string;
  row?: HTMLElement;
  /** Starts by itself: came from the file manager's right-click item, or joined files that will. */
  auto?: boolean;
  /** An unsaved result from before the newest files came: waits in the list to be saved or discarded. */
  kept?: boolean;
  estimate?: Estimated;
}

const FACE_WIDTH = 520;
const DONE: State[] = ["done", "missed", "noGain", "fits", "cancelled", "failed", "damaged"];
const unsaved = (i: Item) => !!i.result?.outputPath && !i.savedPath;
const busy = (i: Item) => i.state === "queued" || i.state === "working";
const base = (path: string) => baseName(path, isWindows);
const beside = (path: string) => `${path.replace(/\.pdf$/i, "")} (${t.smallerWord}).pdf`;
const faultOf = (e: unknown): Fault => (e && typeof e === "object" && "code" in e ? (e as Fault) : { code: "engine", message: String(e) });

/** Settings kept between launches. */
const settings = {
  read(): { kind: Kind; bytes: number } {
    try {
      const s = JSON.parse(localStorage.getItem("pulp") ?? "{}");
      return { kind: s.kind in t.mode ? s.kind : "target", bytes: s.bytes > 0 ? s.bytes : 2 * MB };
    } catch {
      return { kind: "target", bytes: 2 * MB };
    }
  },
  write: (kind: Kind, bytes: number) => {
    try {
      localStorage.setItem("pulp", JSON.stringify({ kind, bytes }));
    } catch {
      // Not being able to remember is no reason to stop.
    }
  },
};

export class App {
  private items: Item[] = [];
  private kind: Kind;
  private bytes: number;
  private front: Item | null = null;
  private note = false;
  private jobs = 0;
  private ids = 0;
  /** Counts the hand-overs of files; only the latest carries on, for everything in the list. */
  private turn = 0;
  /** Hand-overs still on their way to starting their files. */
  private arriving = 0;
  private startedAt = 0;
  private ticks: number[] = [];
  private primary: (() => void) | null = null;
  private closeCompare: (() => void) | null = null;
  private dropAt: { x: number; y: number } | undefined;
  private savedNote: { saved: number; over: number } | null = null;
  private saving = false;
  private upNext: Item | null = null;

  private title = h("h1", { "data-tauri-drag-region": !isPc });
  private sub = h("p", { class: "sub", "data-tauri-drag-region": !isPc });
  private canvas = h("canvas", { "aria-hidden": "true" });
  /** The empty screen's box, laid over the one the stage draws: drop on it, or click it. */
  private drop = h("button", { class: "drop", type: "button", "aria-describedby": "private", onclick: () => void this.pick() },
    h("strong"), h("span", { class: "or" }), h("span", { class: "private", id: "private" }));
  private stand = h("div", { class: "stage" }, this.canvas, this.drop);
  private picking = false;
  private wasEmpty = false;
  private files = h("ul", { class: "files", hidden: true });
  private panel = h("section", { class: "panel", tabindex: "-1" });
  private live = h("div", { class: "sr", role: "status", "aria-live": "polite" });
  private openButton = h("button", { class: "tool open", onclick: () => void this.pick() }, icon(icons.plus));
  /** Windows and Linux have no menu bar, so the header has a button that opens the menu under itself. */
  private menuButton = isPc && h("button", { class: "tool menu", "aria-haspopup": "menu", onclick: () => this.openMenu() }, icon(icons.menu));
  private stage: Stage;
  private limit: LimitControl;

  constructor(private api: Backend, private root: HTMLElement) {
    ({ kind: this.kind, bytes: this.bytes } = settings.read());
    root.append(
      h("header", { class: "bar", "data-tauri-drag-region": !isPc },
        this.menuButton,
        h("div", { class: "names", "data-tauri-drag-region": !isPc }, this.title, this.sub),
        this.openButton),
      this.stand, this.files, this.panel, this.live);
    this.stage = new Stage(this.canvas);
    this.stand.append(this.stage.bar.tag);
    this.limit = new LimitControl(this.bytes, (b) => this.limitChanged(b), (on) => this.stage.lightBar(on), () => this.primary?.());
    this.stage.onBarDrag = (bytes) => {
      const b = tidy(bytes);
      if (b !== this.bytes) this.limit.set(b);
    };
    this.stage.bar.onStep = (bytes) => this.limit.set(bytes);
    this.stage.clear();
    this.words();
    this.aimBar();
    this.render();
    window.addEventListener("keydown", (e) => this.key(e));
    window.addEventListener("resize", () => this.fitRows());
  }

  /** The words that are set once and stay. */
  private words() {
    const [title, or, hint] = this.drop.children;
    title.textContent = t.drop;
    or.textContent = t.dropOr;
    hint.textContent = t.dropHint;
    this.drop.setAttribute("aria-label", t.dropName);
    this.files.setAttribute("aria-label", t.batch.list);
    this.openButton.setAttribute("aria-label", t.addFiles);
    this.openButton.title = `${t.addFiles} (${isPc ? t.pc.openKey : "⌘O"})`;
    if (this.menuButton) {
      this.menuButton.setAttribute("aria-label", t.pc.menuButton);
      this.menuButton.title = t.pc.menuButton;
    }
    this.limit.words();
  }

  async start() {
    const { api } = this;
    await api.onJob((e) => {
      if (e.type === "estimate") return this.estimated(e.estimate);
      const item = this.items.find((i) => i.jobId === e.jobId);
      if (!item || !busy(item)) return;
      if (e.type === "started") this.jobStarted(item);
      else if (e.type === "progress") this.jobProgress(item, e.progress);
    });
    await api.onDrag((d) => this.dragged(d));
    await api.onDrop((paths) => void this.open(paths.map((path) => ({ path, source: "open" as const }))));
    await api.onOpened((files) => void this.open(files));
  }

  // ---- Files coming in ----

  private dragged(d: { type: string; x: number; y: number; paths: string[] }) {
    const over = d.type === "enter" || d.type === "over";
    const r = this.canvas.getBoundingClientRect();
    this.stage.dragOver(over, ((d.x - r.left) / r.width) * 2 - 1);
    this.root.classList.toggle("dragging-in", over);
    if (d.type === "enter") {
      const n = d.paths.filter((p) => /\.pdf$/i.test(p)).length;
      this.drop.querySelector("strong")?.replaceChildren(n || !d.paths.length ? t.letGo(n) : t.onlyPdf);
    } else if (d.type === "leave") this.drop.querySelector("strong")?.replaceChildren(t.drop);
    else if (d.type === "drop") {
      this.dropAt = { x: d.x - r.left - r.width / 2, y: d.y - r.top - r.height / 2 };
      if (d.paths.length && !d.paths.some((p) => /\.pdf$/i.test(p))) {
        this.drop.querySelector("strong")?.replaceChildren(t.onlyPdf);
        this.say(t.onlyPdf);
      }
      // The paths come through onDrop just after; forget the place if they do not.
      setTimeout(() => (this.dropAt = undefined), 300);
    }
  }

  private openMenu() {
    if (!this.menuButton) return;
    const { left, bottom } = this.menuButton.getBoundingClientRect();
    void this.api.showMenu(left, bottom).catch((e) => console.warn(e));
  }

  private async pick() {
    if (this.picking) return;
    this.picking = true;
    try {
      const paths = await this.api.pickFiles();
      if (paths.length) void this.open(paths.map((path) => ({ path, source: "open" as const })));
    } finally {
      this.picking = false;
    }
  }

  private async open(files: Opened[]) {
    if (!files.length) return;
    this.closeCompare?.();
    const service = files.some((f) => f.source === "service");
    const from = this.dropAt;
    this.dropAt = undefined;

    // New files join the list while something is being squeezed, or is about to start by itself. Explorer
    // and Finder may hand one right-click over in parts, so files from there that have not started are
    // still being gathered.
    const listed = this.items.filter((i) => !i.kept);
    const gathering = service && listed.some((i) => i.auto) && !listed.some((i) => i.jobId);
    const joining = this.items.some(busy) || this.arriving > 0 || gathering;
    const auto = service || joining;
    const fresh: Item[] = files.map(({ path }) => ({ id: `f${++this.ids}`, path, name: base(path), state: "loading", face: null, auto }));

    // A result nobody has saved yet keeps its row; everything else makes way.
    const kept = this.items.filter(unsaved);
    if (!joining) for (const i of kept) i.kept = true;
    this.items = [...(joining ? this.items : kept), ...fresh];
    if (!joining) this.front = fresh[0];
    this.note = false;
    this.savedNote = null;
    this.render();
    for (const i of fresh) i.inspected = this.inspect(i);

    const turn = ++this.turn;
    if (auto) this.arriving++;
    try {
      await this.startArrived(turn, service, from);
    } finally {
      if (auto) this.arriving--;
    }
  }

  /** Once every file in the list has been looked at: puts one in the press and starts those that start by themselves. */
  private async startArrived(turn: number, quick: boolean, from?: { x: number; y: number }) {
    await Promise.all(this.items.map((i) => i.inspected));
    if (turn !== this.turn) return; // A later hand-over carries on, or the files were replaced.
    this.sizeUp();
    const waiting = () => this.items.filter((i) => i.auto && !i.jobId && i.state === "ready");

    if (this.items.some(busy)) {
      this.render();
      return this.run(waiting());
    }
    const listed = this.items.filter((i) => !i.kept);
    const front = this.front?.state === "ready" && listed.includes(this.front) ? this.front : listed.find((i) => i.state === "ready") ?? listed[0];
    if (!front) return;
    this.front = front;
    if (front.faceReady) await Promise.race([front.faceReady, new Promise((r) => setTimeout(r, 160))]);
    if (turn !== this.turn || !this.items.includes(front)) return;
    this.place(front, { quick, from });
    this.render();
    const go = waiting();
    if (this.items.length === 1 && front.state === "ready") {
      if (go.length && !this.fitsAlready(front)) this.run(go);
      else this.say(`${t.sentences([`${front.name}, ${size(front.info!.bytes)}`])} ${this.aboutText()}`);
    } else if (go.length) this.run(go);
  }

  private async inspect(item: Item) {
    try {
      const info = await this.api.inspect(item.path, item.password);
      item.info = info;
      item.name = info.name;
      item.state = info.needsPassword ? "locked" : "ready";
      item.message = undefined;
      if (item.state === "ready") item.faceReady = this.loadFace(item);
    } catch (e) {
      const f = faultOf(e);
      if (f.code === "wrongPassword" || f.code === "passwordRequired") {
        item.state = "locked";
        item.message = f.code === "wrongPassword" ? "wrongPassword" : undefined;
      } else {
        item.state = "damaged";
        console.warn(f.message);
      }
      item.password = undefined;
    }
  }

  private async loadFace(item: Item) {
    try {
      const blob = await this.api.renderPage({ path: item.path, password: item.password }, 0, FACE_WIDTH);
      item.face = await createImageBitmap(blob);
      this.stage.setFace(item.id, item.face);
    } catch {
      // The plain stand-in page serves.
    }
  }

  /** A file as the stage needs to know it. */
  private stackOf(item: Item): StackInfo {
    const r = item.result;
    const shown = r?.smaller && (item.state === "done" || item.state === "missed");
    return {
      id: item.id,
      face: item.face,
      bytes: item.info?.bytes ?? null,
      locked: item.state === "locked",
      out: shown ? { bytes: r.outputBytes, over: item.state === "missed" ? r.targetBytes : null } : undefined,
    };
  }

  /** Every file that has a place on the stage: one alone always has, others need to be readable. */
  private stacks(): StackInfo[] {
    const shown = this.items.filter((i) => i === this.front || (i.info && i.state !== "damaged"));
    return shown.map((i) => this.stackOf(i));
  }

  private place(item: Item, how: { quick?: boolean; from?: { x: number; y: number }; reveal?: boolean } = {}) {
    this.stage.show(this.stacks(), item.id, how);
    this.aimBar();
    if (item.state === "damaged") this.stage.fault();
  }

  // ---- Settings ----

  private get mode(): Mode {
    return this.kind === "target" ? { kind: "target", bytes: this.bytes } : { kind: this.kind };
  }
  private get limitText() {
    return size(this.bytes, 2);
  }
  private fitsAlready(item: Item) {
    return this.kind === "target" && !!item.info && item.info.bytes <= this.bytes;
  }

  private aimBar() {
    const target = this.kind === "target";
    this.stage.setLimit(target ? this.bytes : null);
    const item = this.front;
    if (!item?.info) return this.stage.setEstimates(null, null);
    if (this.kind === "target") return this.stage.setEstimates(null, this.floorMark(item));
    const f = item.estimate?.figures[this.kind];
    const before = item.info.bytes;
    // Nothing to gain leaves nothing to outline; the words under the mode say so.
    this.stage.setEstimates(f && f.bytes <= before * 0.995 ? { bytes: f.bytes, label: this.markLabel(f, before) } : null, null);
  }

  private markLabel(f: Figure, before: number): Mark["label"] {
    const rough = !f.exact && f.bytes <= before * 0.995 && !this.wide(f);
    return rough ? { over: t.estimate.markAbout, text: size(f.bytes) } : { text: this.figureText(f, before) };
  }

  /** Too uncertain for one figure. */
  private wide(f: Figure) {
    return f.high - f.low > f.bytes * 0.2 && size(f.low) !== size(f.high);
  }

  /** The smallest readable copy, shown only when the limit asks for less. */
  private floorMark(item: Item): Mark | null {
    if (this.outlook(item) !== "small") return null;
    const known = item.ran?.floor;
    const f = item.estimate?.figures.floor;
    const bytes = known ?? f?.bytes;
    if (bytes === undefined || bytes >= item.info!.bytes) return null;
    const exact = known !== undefined || f?.exact;
    return { bytes, label: { over: t.estimate.markFloor, text: `${exact ? "" : "~"}${sizeOver(bytes, this.bytes)}` } };
  }

  // ---- Estimates ----

  /** Asks for figures for every file that can be read, the one in the press first. */
  private sizeUp() {
    const files = this.items.filter((i) => i.info && !i.kept && (!i.info.needsPassword || i.password));
    files.sort((a, b) => Number(b === this.front) - Number(a === this.front));
    void this.api.estimate(files.map(({ id, path, password }) => ({ id, path, password }))).catch(() => {});
  }

  private estimated(e: Estimated) {
    const item = this.items.find((i) => i.id === e.id);
    if (!item) return;
    item.estimate = e;
    if (item === this.front && item.state === "ready") this.aimBar();
    this.refresh();
  }

  private figureText(f: Figure, before: number): string {
    const { estimate: e } = t;
    if (f.bytes > before * 0.995) return e.none;
    if (f.exact) return size(f.bytes);
    if (this.wide(f)) return sizeRange(f.low, f.high);
    return e.about(size(f.bytes));
  }

  /** How a limit stands against the smallest copy we think there can be. */
  private outlook(item: Item): "fits" | "coarse" | "close" | "small" | null {
    if (this.fitsAlready(item)) return "fits";
    // A real run outranks every estimate.
    const { floor, fit } = item.ran ?? {};
    if (floor !== undefined) return this.bytes >= floor ? "fits" : "small";
    if (fit !== undefined && this.bytes >= fit) return "fits";
    const f = item.estimate?.figures;
    if (f?.lossless && f.lossless.bytes <= this.bytes * 0.99) return "fits";
    // Above the floor for clear text is enough to know; the last figure is only needed below it.
    if (f?.clearText && f.clearText.high <= this.bytes) return "fits";
    if (!f?.floor || !f.clearText) return null;
    if (f.floor.low > this.bytes) return "small";
    if (f.floor.high > this.bytes) return "close";
    return f.clearText.bytes > this.bytes && f.floor.bytes < f.clearText.bytes ? "coarse" : "fits";
  }

  /** The line under a mode's name. */
  private promise(kind: Kind): string {
    const { estimate: e } = t;
    const files = this.items.filter((i) => i.info && !i.kept && i.state !== "locked" && i.state !== "damaged");
    if (!files.length) return "";
    if (kind === "target") {
      const looks = files.map((i) => this.outlook(i));
      if (looks.includes(null)) return looks.some((l) => l) && files.length > 1 ? e.counting(looks.filter((l) => l).length, files.length) : e.pending;
      const fit = looks.filter((l) => l === "fits" || l === "coarse").length;
      if (fit === files.length) return e.fits;
      return files.length > 1 ? e.someFit(fit, files.length) : looks[0] === "close" ? e.close : e.small;
    }
    const known = files.flatMap((i) => (i.estimate?.figures[kind] ? [{ f: i.estimate.figures[kind]!, before: i.info!.bytes }] : []));
    if (known.length < files.length) {
      // A file that gave no figure will never give one.
      if (files.every((i) => i.estimate?.figures[kind] || i.estimate?.done)) return "";
      return known.length && files.length > 1 ? e.counting(known.length, files.length) : e.pending;
    }
    const sum = (get: (k: { f: Figure; before: number }) => number) => known.reduce((n, k) => n + get(k), 0);
    const capped = (n: number, k: { before: number }) => Math.min(n, k.before);
    return this.figureText({ bytes: sum((k) => capped(k.f.bytes, k)), low: sum((k) => capped(k.f.low, k)), high: sum((k) => capped(k.f.high, k)), exact: known.every((k) => k.f.exact) }, sum((k) => k.before));
  }

  private limitOutlook(): string | null {
    const files = this.items.filter((i) => i.info && !i.kept && i.state === "ready");
    if (files.length > 1) {
      const over = files.filter((i) => this.outlook(i) === "small").length;
      return over ? t.someTooSmall(over) : null;
    }
    const item = files[0];
    const look = item && this.outlook(item);
    const ran = item?.ran;
    if (ran?.floor !== undefined && look === "small") return t.knownTooSmall(sizeOver(ran.floor, this.bytes));
    const made = ran?.floor ?? ran?.fit;
    if (made !== undefined && look === "fits" && this.bytes >= made) return t.knownFit(size(made, 2));
    const floor = item?.estimate?.figures.floor;
    if (look === "fits") return t.shouldFit;
    if (look === "coarse") return t.coarseText;
    if (!floor || !look) return null;
    const text = floor.exact ? size(floor.bytes, 2) : t.estimate.about(size(floor.bytes, 2));
    return look === "close" ? t.closeCall(text) : t.tooSmall(text);
  }

  private limitChanged(bytes: number) {
    this.bytes = bytes;
    this.note = false;
    settings.write(this.kind, bytes);
    this.aimBar();
    this.refresh();
  }

  private modeChanged(kind: Kind) {
    this.kind = kind;
    this.note = false;
    settings.write(kind, this.bytes);
    this.aimBar();
    const focused = document.activeElement instanceof HTMLInputElement && document.activeElement.type === "radio";
    this.render();
    if (focused) this.panel.querySelector<HTMLInputElement>("input[type=radio]:checked")?.focus();
  }

  // ---- Squeezing ----

  private run(items: Item[]) {
    const batch = this.items.length > 1;
    const todo = items.filter((i) => i.state === "ready" || i.state === "cancelled" || i.state === "failed");
    if (batch) for (const i of todo) if (this.fitsAlready(i)) i.state = "fits";
    const go = todo.filter((i) => i.state !== "fits");
    if (!go.length) return this.render();
    this.note = false;
    this.savedNote = null;
    if (!this.items.some(busy)) this.startedAt = performance.now();
    for (const item of go) {
      const jobId = `job-${Date.now().toString(36)}-${++this.jobs}`;
      Object.assign(item, { jobId, state: "queued", progress: undefined, result: undefined, savedPath: undefined, message: undefined });
      this.api.compress(jobId, item.path, this.mode, item.password).then(
        (r) => item.jobId === jobId && busy(item) && this.jobDone(item, r),
        (e) => item.jobId === jobId && busy(item) && this.jobFailed(item, faultOf(e)),
      );
    }
    if (!batch) this.stage.press();
    this.render();
    this.say(batch ? t.squeezingFiles(go.length) : this.workingTitle());
    this.ticks.forEach(clearTimeout);
    this.ticks = [1000, 4000].map((ms) => window.setTimeout(() => this.refresh(), ms + 20));
  }

  private jobStarted(item: Item) {
    item.state = "working";
    if (this.front && this.front !== item && this.front.state === "working") {
      // The one before has ended, but its result is still on the way: let it leave the press first.
      this.upNext = item;
      return this.refresh();
    }
    if (this.items.length > 1) {
      if (this.front !== item) {
        this.front = item;
        this.place(item);
      }
      this.stage.press();
    }
    this.refresh();
  }

  private pressNext() {
    const item = this.upNext;
    this.upNext = null;
    if (item?.state === "working") {
      this.jobStarted(item);
      if (item.progress) this.stage.progress(item.progress.fraction);
    }
  }

  private jobProgress(item: Item, p: Progress) {
    item.progress = p;
    if (item === this.front) this.stage.progress(p.fraction);
    this.refresh();
  }

  private jobDone(item: Item, r: JobResult) {
    item.result = r;
    item.state = !r.smaller ? "noGain" : r.targetMet === false ? "missed" : "done";
    if (r.targetBytes !== null) {
      item.ran ??= {};
      if (r.targetMet === false) item.ran.floor = r.outputBytes;
      else item.ran.fit = Math.min(item.ran.fit ?? Infinity, r.outputBytes);
    }
    const single = this.items.length === 1;
    if (item === this.front) {
      const over = item.state === "missed";
      if (r.smaller) this.stage.finish(this.stackOf(item), over ? sizeOver(r.outputBytes, r.targetBytes!) : size(r.outputBytes));
      else this.stage.noGain(r.targetMet === false);
    }
    this.render(true);
    if (single) this.say(this.resultText(item));
    else if (!this.items.some(busy)) this.say(this.totals().text);
    this.pressNext();
  }

  private jobFailed(item: Item, f: Fault) {
    const single = this.items.length === 1;
    if (f.code === "cancelled") item.state = "cancelled";
    else if (f.code === "passwordRequired" || f.code === "wrongPassword") {
      item.state = "locked";
      item.message = f.code === "wrongPassword" ? "wrongPassword" : undefined;
      item.password = undefined;
    } else {
      item.state = "failed";
      console.warn(f.message);
    }
    if (item === this.front) {
      if (item.state === "failed") this.stage.fault();
      else this.stage.letGo();
    }
    this.render(true);
    this.pressNext();
    if (single) this.say(item.state === "failed" ? t.sentences([t.failed, t.failedAbout]) : t.cancelled);
  }

  /** The pad lets go at once; the engine hears about it in the same breath. */
  private cancel(items = this.items) {
    const stopping = items.filter(busy);
    if (!stopping.length) return;
    // Cancelling everything also holds back files still being looked at.
    if (items === this.items) for (const i of items) if (!i.jobId) i.auto = false;
    for (const i of stopping) {
      i.state = this.items.length === 1 ? "ready" : "cancelled";
      if (i === this.front) this.stage.letGo();
      void this.api.cancel(i.jobId!).catch(() => {});
    }
    if (this.items.length === 1) this.note = true;
    this.render(true);
    this.pressNext();
    this.say(t.cancelled);
  }

  private change() {
    for (const i of this.items) if (!i.kept && ["done", "missed", "noGain", "fits", "cancelled", "failed"].includes(i.state)) i.state = "ready";
    this.note = false;
    this.savedNote = null;
    const front = this.items.find((i) => i.state === "ready");
    if (front && front !== this.front) {
      this.front = front;
      this.place(front);
    } else this.stage.back();
    this.aimBar();
    this.render();
    if (this.kind === "target") this.limit.input.focus();
    else this.panel.querySelector<HTMLInputElement>("input[type=radio]:checked")?.focus();
  }

  // ---- Results ----

  private resultText(item: Item): string {
    const r = item.result!;
    if (item.state === "noGain") return `${t.sentences([t.noGain])} ${this.noGainText(r)}`;
    if (item.state === "missed") return `${t.sentences([t.missedTitle(sizeOver(r.outputBytes, r.targetBytes!))])} ${t.missed(size(r.targetBytes!, 2))}`;
    return t.sentences([`${size(r.outputBytes)}, ${t.from(size(r.inputBytes))}`, t.smallerBy(percentSaved(r.inputBytes, r.outputBytes))]);
  }
  private noGainText(r: JobResult) {
    return r.targetMet === false ? t.noGainMissed(size(r.inputBytes), size(r.targetBytes!, 2)) : t.noGainAbout(size(r.inputBytes));
  }

  /** Saves one at a time, so a double click cannot write two copies. */
  private async save(item: Item, as: boolean): Promise<void> {
    if (this.saving) return;
    this.saving = true;
    await this.write(item, as);
    this.saving = false;
    this.render(true);
  }

  private async write(item: Item, as: boolean): Promise<void> {
    try {
      let path: string;
      if (as) {
        const to = await this.api.pickDestination(item.savedPath ?? beside(item.path));
        if (!to) return;
        path = await this.api.save(item.jobId!, to);
      } else path = await this.api.saveBeside(item.jobId!, t.smallerWord);
      item.savedPath = path;
      item.message = undefined;
      this.say(t.saved(base(path)));
    } catch (e) {
      const f = faultOf(e);
      console.warn(f.message);
      item.message = f.code === "invalid" ? "saveOriginal" : "saveFailed";
      this.say(this.messageText(item)!);
    }
  }

  private messageText(item: Item): string | undefined {
    if (item.message === "saveOriginal") return `${t.saveFailed} ${t.saveOriginal}`;
    return item.message && t[item.message];
  }

  private async saveAll() {
    const ready = this.items.filter((i) => i.state === "done" && !i.savedPath);
    if (this.saving) return;
    this.saving = true;
    let saved = 0;
    for (const i of ready) {
      await this.write(i, false);
      if (i.savedPath) saved++;
    }
    this.saving = false;
    this.savedNote = { saved, over: this.items.filter((i) => i.state === "missed" && !i.savedPath).length };
    this.render(true);
    this.say(t.batch.savedAll(saved, this.savedNote.over));
  }

  private compare(item: Item) {
    if (this.closeCompare || !item.jobId) return;
    const back = document.activeElement as HTMLElement | null;
    this.closeCompare = openCompare(this.api, {
      name: item.name,
      before: { path: item.path, password: item.password },
      after: { jobId: item.jobId },
      pages: item.result!.pages,
      closed: () => {
        this.closeCompare = null;
        back?.focus();
      },
    });
  }

  private totals() {
    const won = this.items.filter((i) => i.state === "done" || i.state === "missed");
    const saved = won.reduce((n, i) => n + i.result!.inputBytes - i.result!.outputBytes, 0);
    return { won, saved, text: saved ? t.batch.saved(size(saved)) : t.batch.nothing };
  }

  // ---- Words ----

  private say(text: string) {
    // Clearing first makes a repeated message count as news.
    this.live.textContent = "";
    setTimeout(() => (this.live.textContent = text), 40);
  }

  private aboutText(): string {
    const single = this.items.length === 1 ? this.items[0] : null;
    if (this.note) return t.cancelled;
    if (single && this.fitsAlready(single)) return t.alreadyFits(size(single.info!.bytes), this.limitText);
    if (this.items.some((i) => i.info?.signed)) return t.signed;
    return (this.kind === "target" && this.limitOutlook()) || t.mode[this.kind].about;
  }

  private workingTitle() {
    return this.kind === "target" ? t.makingItUnder(this.limitText) : t.squeezing;
  }

  // ---- Panels ----

  /** Rebuilds what is under the stage. With `keep`, focus stays in the panel, on its main button. */
  private render(keep = false) {
    const hadFocus = [this.panel, this.files, this.drop].some((el) => el.contains(document.activeElement));
    const many = this.items.length > 1;
    const one = this.items[0];
    this.primary = null;
    this.stage.setAdjustable(false);

    this.title.textContent = many ? t.batch.title(this.items.length) : one?.name ?? t.app;
    this.title.title = many ? "" : one?.name ?? "";
    const pages = one?.info?.pages;
    this.sub.textContent = many ? size(this.items.reduce((n, i) => n + (i.info?.bytes ?? 0), 0)) : pages ? t.pages(pages) : "";
    // The size is drawn on the stage; say it for those who cannot see that.
    if (!many && one?.info) this.sub.append(h("span", { class: "sr" }, ` ${size(one.info.bytes)}`));
    this.root.classList.toggle("many", many);
    this.root.classList.toggle("empty", !one);
    this.drop.hidden = !!one;

    this.files.hidden = !many;
    this.files.replaceChildren(...(many ? this.items.map((i) => (i.row = this.row(i))) : []));

    if (this.front?.info && !this.items.some((i) => i.state === "loading")) this.stage.sync(this.stacks());
    this.panel.replaceChildren(...(many ? this.batchPanel() : this.singlePanel(one)));
    this.refresh();
    this.fitRows();
    if (!one) this.wasEmpty = true;
    else if (!this.items.some((i) => i.state === "loading")) {
      if (this.wasEmpty) this.makeRoom();
      this.wasEmpty = false;
    }
    // Focus never falls out of the panel. While working it rests on the panel, so a second Return cannot cancel.
    if (hadFocus && (document.activeElement === this.panel || !this.panel.contains(document.activeElement))) {
      ((keep && this.panel.querySelector<HTMLElement>("button.primary")) || this.panel).focus({ preventScroll: true });
    }
  }

  /** A row of controls too wide for the window, as in longer languages, takes two lines. */
  private fitRows() {
    for (const row of this.panel.querySelectorAll<HTMLElement>(".row")) {
      row.classList.remove("stack");
      row.classList.toggle("stack", row.scrollWidth > row.clientWidth + 1);
    }
    // The sentence around the number stays on one line; a long one is set smaller.
    const sentence = this.panel.querySelector<HTMLElement>(".sentence");
    if (!sentence) return;
    sentence.style.fontSize = "";
    const room = sentence.parentElement!.clientWidth;
    for (let px = 26; px >= 18 && sentence.scrollWidth > room; px--) sentence.style.fontSize = `${px}px`;
  }

  /** The first file brings Squeeze: the modes slide over from the middle, then the button fades in. */
  private makeRoom() {
    const modes = this.panel.querySelector<HTMLElement>(".modes");
    const main = this.panel.querySelector<HTMLElement>("#main");
    if (!modes || !main || this.stage.still) return;
    const row = modes.parentElement!.getBoundingClientRect();
    const m = modes.getBoundingClientRect();
    const from = row.left + row.width / 2 - (m.left + m.width / 2);
    const easing = getComputedStyle(this.root).getPropertyValue("--out").trim();
    modes.animate([{ transform: `translateX(${from}px)` }, { transform: "none" }], { duration: 240, easing });
    main.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 160, delay: 140, easing, fill: "backwards" });
  }

  private button(label: string, run: () => void, primary = false, off = false) {
    if (primary && !off) this.primary = run;
    return h("button", { class: primary ? "primary" : "plain", onclick: run, disabled: off }, label);
  }

  private singlePanel(item: Item | undefined): HTMLElement[] {
    if (!item) return this.controls();
    switch (item.state) {
      case "loading":
        return [h("p", { class: "lead quiet" }, t.opening)];
      case "locked":
        return this.lockedPanel(item);
      case "damaged":
        return [h("p", { class: "lead" }, t.damaged), h("p", { class: "about" }, t.damagedAbout), this.actions(this.button(t.chooseFiles, () => void this.pick(), true))];
      case "failed":
        return [h("p", { class: "lead" }, t.failed), h("p", { class: "about" }, t.failedAbout),
          this.actions(this.button(t.changeMode, () => this.change()), this.button(t.tryAgain, () => this.run([item]), true))];
      case "queued":
      case "working":
        return this.workingPanel(this.workingTitle(), t.cancel);
      case "done":
      case "missed":
      case "noGain":
        return this.resultPanel(item);
      default:
        return this.controls(this.button(t.squeeze, () => this.run([item]), true));
    }
  }

  private controls(main?: HTMLElement): HTMLElement[] {
    const target = this.kind === "target";
    this.stage.setAdjustable(target);
    const many = this.items.length > 1;
    const words = many ? t.eachSentence : t.limitSentence;
    const lead = target
      ? h("div", { class: "lead sentence" }, words.before && h("span", {}, words.before), this.limit.element, words.after && h("span", {}, words.after))
      : h("p", { class: "lead sentence" }, t.mode[this.kind].line);
    const chips = target && h("div", { class: "chips", role: "group", "aria-label": t.presets },
      ...PRESETS.map((b) => h("button", { class: "chip", "data-bytes": b, onclick: () => this.limit.set(b) }, size(b))));
    const modes = h("fieldset", { class: "modes" }, h("legend", { class: "sr" }, t.modes),
      ...(Object.keys(t.mode) as Kind[]).map((k) =>
        h("label", {}, h("input", { type: "radio", name: "mode", value: k, checked: k === this.kind, onchange: () => this.modeChanged(k) }), h("span", {}, t.mode[k].name, h("small", { "data-kind": k })))));
    if (main) main.id = "main";
    return [h("div", { class: "top" }, lead, chips, h("p", { class: "about" })), h("div", { class: "row" }, modes, main)];
  }

  private lockedPanel(item: Item): HTMLElement[] {
    const input = h("input", { type: "password", class: "field", "aria-label": t.password, placeholder: t.password, autocomplete: "off", "aria-invalid": !!item.message, "aria-describedby": "why" });
    const unlock = async () => {
      if (!input.value) return input.focus();
      item.password = input.value;
      await this.inspect(item);
      if (this.items[0] !== item) return;
      if (item.state !== "locked") {
        this.sizeUp();
        await item.faceReady;
        this.place(item, { reveal: false });
      }
      this.render(true);
      if (item.state === "locked") this.say(t.wrongPassword);
      else if (item.state === "ready" && item.auto && !this.fitsAlready(item)) this.run([item]);
    };
    input.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.stopPropagation();
      void unlock();
    });
    requestAnimationFrame(() => input.focus());
    return [
      h("p", { class: "lead" }, t.locked),
      h("p", { class: `about${item.message ? " bad" : ""}`, id: "why" }, this.messageText(item) ?? t.lockedAbout),
      h("div", { class: "row centre" }, input, this.button(t.unlock, () => void unlock(), true)),
    ];
  }

  private workingPanel(title: string, stop: string): HTMLElement[] {
    return [
      h("p", { class: "lead" }, title),
      h("p", { class: "about status" }, h("span", { class: "phase" }), h("span", { class: "percent" })),
      h("div", { class: "meter", role: "progressbar", "aria-label": t.squeezing, "aria-valuemin": "0", "aria-valuemax": "100" }, h("i")),
      this.actions(h("button", { class: "plain", onclick: () => this.cancel() }, stop)),
    ];
  }

  private resultPanel(item: Item): HTMLElement[] {
    const r = item.result!;
    const again = this.button(this.kind === "target" ? t.changeLimit : t.changeMode, () => this.change());
    if (item.state === "noGain") return [h("p", { class: "lead" }, t.noGain), h("p", { class: "about" }, this.noGainText(r)), this.actions(again)];

    const missed = item.state === "missed";
    const lead = missed
      ? h("p", { class: "lead" }, t.missedTitle(sizeOver(r.outputBytes, r.targetBytes!)))
      : h("p", { class: "lead figures" },
          h("s", { "aria-label": t.from(size(r.inputBytes)) }, size(r.inputBytes)),
          h("span", { class: "arrow", "aria-hidden": "true" }, "→"),
          h("strong", {}, size(r.outputBytes)));
    const facts = missed ? t.missed(size(r.targetBytes!, 2))
      : t.sentences([t.smallerBy(percentSaved(r.inputBytes, r.outputBytes)), ...(r.targetBytes !== null ? [t.fits(size(r.targetBytes, 2))] : [])]);
    // The other warnings are about things the window already says.
    const notes = [r.textDpi !== null && r.textDpi < 300 && t.textDpi(r.textDpi), r.warnings.includes("signed") && t.signedCopy].filter((n): n is string => !!n);
    const saved = item.savedPath;
    return [
      lead,
      h("p", { class: `about${missed ? " bad" : ""}` }, facts),
      ...notes.map((n) => h("p", { class: "about warn" }, n)),
      ...(item.message ? [h("p", { class: "about bad" }, this.messageText(item))] : saved ? [h("p", { class: "about saved" }, t.saved(base(saved)))] : []),
      this.actions(
        again,
        h("span", { class: "spacer" }),
        this.button(t.compare, () => this.compare(item)),
        this.button(t.saveAs, () => void this.save(item, true)),
        saved ? this.button(t.show, () => void this.api.reveal(saved), true) : this.button(missed ? t.keepCopy : t.saveCopy, () => void this.save(item, false), true)),
    ];
  }

  private actions(...buttons: HTMLElement[]) {
    return h("div", { class: `row${buttons.length === 1 ? " centre" : ""}` }, ...buttons);
  }

  private batchPanel(): HTMLElement[] {
    const { items } = this;
    if (items.some((i) => i.state === "loading") && !items.some(busy)) return [h("p", { class: "lead quiet" }, t.opening)];
    if (items.some(busy)) return this.workingPanel(this.workingTitle(), t.cancelAll);
    const waiting = items.filter((i) => i.state === "ready");
    if (waiting.length || !items.some((i) => i.state !== "locked" && i.state !== "damaged")) {
      return this.controls(this.button("", () => this.run(items), true, !waiting.length));
    }
    const { won, text } = this.totals();
    const toSave = items.filter((i) => i.state === "done" && !i.savedPath);
    const over = items.filter((i) => i.state === "missed" && !i.savedPath).length;
    const before = won.reduce((n, i) => n + i.result!.inputBytes, 0);
    const after = won.reduce((n, i) => n + i.result!.outputBytes, 0);
    const lead = won.length
      ? h("p", { class: "lead figures" }, h("s", { "aria-label": t.from(size(before)) }, size(before)), h("span", { class: "arrow", "aria-hidden": "true" }, "→"), h("strong", {}, size(after)))
      : h("p", { class: "lead" }, text);
    return [
      lead,
      h("p", { class: "about" }, this.savedNote ? t.batch.savedAll(this.savedNote.saved, this.savedNote.over) : won.length ? `${t.sentences([text])}${over ? ` ${t.batch.overLeft(over)}` : ""}` : ""),
      this.actions(this.button(t.batch.change, () => this.change()), h("span", { class: "spacer" }),
        ...(toSave.length ? [this.button(t.batch.saveAll, () => void this.saveAll(), true)] : [])),
    ];
  }

  private waitingText(item: Item) {
    const { bytes } = item.info!;
    if (this.fitsAlready(item)) return t.batch.fitsAlready(size(bytes));
    return this.kind === "target" ? sizeOver(bytes, this.bytes) : size(bytes);
  }

  private row(item: Item): HTMLElement {
    const { batch: b } = t;
    const r = item.result;
    const before = item.info ? size(item.info.bytes) : "";
    let state: string | HTMLElement = before;
    let tone = "";
    const tools: HTMLElement[] = [];
    const tool = (label: string, run: () => void) => h("button", { class: "link", "aria-label": `${label}: ${item.name}`, onclick: run }, label);
    const cross = (label: string, run: () => void) => h("button", { class: "tool tiny", "aria-label": label, title: label, onclick: run }, icon(icons.close, 12));
    switch (item.state) {
      case "ready":
        state = this.waitingText(item);
        tools.push(cross(b.remove(item.name), () => this.remove(item)));
        break;
      case "locked": {
        const input = h("input", { type: "password", class: "field tiny", placeholder: item.message ? b.wrong : t.password, "aria-label": `${t.password}: ${item.name}`, "aria-invalid": !!item.message, autocomplete: "off" });
        input.addEventListener("keydown", async (e) => {
          if (e.key !== "Enter" || !input.value) return;
          e.stopPropagation();
          item.password = input.value;
          await this.inspect(item);
          if (!this.items.includes(item)) return;
          this.sizeUp();
          const others = this.items.filter((i) => i !== item && !i.kept);
          const settled = others.some((i) => i.jobId) && others.every((i) => DONE.includes(i.state) || i.state === "locked");
          if (item.state === "ready" && (item.auto || settled || this.items.some(busy))) this.run([item]);
          else this.render();
        });
        state = input;
        tools.push(cross(b.remove(item.name), () => this.remove(item)));
        break;
      }
      case "queued":
      case "working":
        state = item.state === "queued" ? b.waiting : b.working;
        tone = item.state;
        tools.push(cross(b.cancel(item.name), () => this.cancel([item])));
        break;
      case "done":
        state = `${before} → ${size(r!.outputBytes)}`;
        tone = "good";
        break;
      case "missed":
        state = b.over(sizeOver(r!.outputBytes, r!.targetBytes!), size(r!.targetBytes!));
        tone = "bad";
        break;
      case "noGain":
        state = b.noGain;
        break;
      case "fits":
        state = b.fits;
        break;
      case "cancelled":
        state = b.cancelled;
        break;
      case "damaged":
        state = b.damaged;
        tone = "bad";
        tools.push(cross(b.remove(item.name), () => this.remove(item)));
        break;
      case "failed":
        state = b.failed;
        tone = "bad";
        break;
    }
    if (item.state === "done" || item.state === "missed") {
      tools.push(tool(t.compare, () => this.compare(item)),
        item.savedPath ? tool(b.show, () => void this.api.reveal(item.savedPath!)) : tool(b.save, () => void this.save(item, false)));
      if (item.kept && !item.savedPath) tools.push(cross(b.discard(item.name), () => this.remove(item)));
    }
    return h("li", { class: `file ${tone}`, title: this.messageText(item) }, h("span", { class: "name" }, item.name), h("span", { class: "size" }, state), h("span", { class: "tools" }, ...tools), h("i", { class: "fill", "aria-hidden": "true" }));
  }

  private remove(item: Item) {
    this.items = this.items.filter((i) => i !== item);
    this.sizeUp();
    if (item === this.front) {
      this.front = this.items.find((i) => i.state === "ready") ?? this.items[0] ?? null;
      if (this.front) this.place(this.front);
    }
    this.render();
  }

  /** Updates words and numbers in place, without rebuilding anything that may hold focus. */
  private refresh() {
    const { panel } = this;
    const about = panel.querySelector(".top .about");
    if (about) {
      about.textContent = this.aboutText();
      panel.querySelectorAll<HTMLElement>(".chip").forEach((c) => c.setAttribute("aria-pressed", String(Number(c.dataset.bytes) === this.bytes)));
      panel.querySelectorAll<HTMLElement>("small[data-kind]").forEach((s) => (s.textContent = this.promise(s.dataset.kind as Kind)));
      const main = panel.querySelector("#main");
      const single = this.items.length === 1 ? this.items[0] : null;
      if (main && single) main.textContent = t.squeeze;
      else if (main && this.items.length) {
        const waiting = this.items.filter((i) => i.state === "ready");
        const todo = waiting.filter((i) => !this.fitsAlready(i)).length;
        main.textContent = todo || !waiting.length ? t.squeezeAll(todo) : t.batch.allFit;
        (main as HTMLButtonElement).disabled = !todo;
      }
      this.fitRows();
    }
    const phase = panel.querySelector(".phase");
    if (phase) {
      const waited = performance.now() - this.startedAt;
      const many = this.items.length > 1;
      const p = this.front?.progress;
      const shares = this.items.filter((i) => i.jobId && i.state !== "damaged" && i.state !== "locked");
      const weight = shares.reduce((n, i) => n + (i.info?.bytes ?? 0), 0) || 1;
      const all = many
        ? shares.reduce((n, i) => n + (i.info?.bytes ?? 0) * (DONE.includes(i.state) ? 1 : i.progress?.fraction ?? 0), 0) / weight
        : p?.fraction ?? 0;
      const step = waited > 1000 && p ? t.phase(p) : "";
      phase.textContent = many ? t.batch.step(Math.min(shares.filter((i) => DONE.includes(i.state)).length + 1, shares.length), shares.length, step) : step;
      panel.querySelector(".percent")!.textContent = waited > 4000 ? t.percent(Math.floor(all * 100)) : "";
      const meter = panel.querySelector<HTMLElement>(".meter")!;
      meter.setAttribute("aria-valuenow", String(Math.floor(all * 100)));
      meter.style.setProperty("--done", String(all));
    }
    if (this.items.length > 1) {
      for (const i of this.items) {
        if (i.state === "ready" && i.info) i.row?.querySelector(".size")?.replaceChildren(this.waitingText(i));
        i.row?.style.setProperty("--done", String(i.state === "working" ? i.progress?.fraction ?? 0 : 0));
        if (i.state === "working" && !i.row?.classList.contains("working")) {
          const row = this.row(i);
          i.row?.replaceWith(row);
          i.row = row;
          row.scrollIntoView({ block: "nearest" });
        }
      }
    }
  }

  private key(e: KeyboardEvent) {
    if (this.closeCompare || e.defaultPrevented) return;
    const cmd = e.metaKey || e.ctrlKey;
    const only = this.items.length === 1 ? this.items[0] : null;
    const finished = only && (only.state === "done" || only.state === "missed");
    const letter = shortcutLetter(e);
    if (cmd && letter === "o") void this.pick();
    // Off the Mac Ctrl+S is always taken, or the web view might offer to save the page.
    else if (cmd && letter === "s" && (finished || isPc)) {
      if (finished) void this.save(only, e.shiftKey);
    }
    else if (e.key === "Escape" && this.items.some(busy)) this.cancel();
    else if (e.key === "Enter" && !e.repeat && !cmd && this.primary && !(e.target as Element).closest("button, select, .file")) this.primary();
    else return;
    e.preventDefault();
  }
}
