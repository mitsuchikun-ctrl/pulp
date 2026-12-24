// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// Everything the window asks of the app, typed. The Rust side is src-tauri/src/commands.rs.
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ask as askDialog, message, open, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { LATEST_RELEASE_API } from "./update-check";

export type Mode =
  | { kind: "target"; bytes: number }
  | { kind: "balanced" }
  | { kind: "smallest" }
  | { kind: "lossless" };

/** What a rejected call carries. */
export interface Fault {
  code:
    | "passwordRequired"
    | "wrongPassword"
    | "cancelled"
    | "invalid"
    | "io"
    | "noOutput"
    | "unknownJob"
    | "engine";
  message: string;
}

export interface Info {
  name: string;
  bytes: number;
  /** null while a password is needed. */
  pages: number | null;
  encrypted: boolean;
  needsPassword: boolean;
  signed: boolean;
  looksScanned: boolean | null;
}

export type Phase = "reading" | "lossless" | "images" | "searching" | "writing" | "checking";

export interface Progress {
  phase: Phase;
  /** Pages done in this phase (reading and images only; else 0 of 0). */
  done: number;
  total: number;
  /** From 1. A size target takes several. */
  attempt: number;
  /** The most attempts there can still be in all; it only falls. */
  attemptsMax: number;
  bestBytes: number | null;
  /** 0 to 1, never decreasing. A measure of work, not of time. */
  fraction: number;
}

export type JobEvent =
  | { type: "queued"; jobId: string }
  | { type: "started"; jobId: string }
  | { type: "progress"; jobId: string; progress: Progress }
  | { type: "estimate"; estimate: Estimated };

/** A size worked out before anyone asks for it. */
export interface Figure {
  bytes: number;
  /** Where the real size should lie; both `bytes` when exact. */
  low: number;
  high: number;
  /** The copy was really made, and asking for that mode returns it at once. */
  exact: boolean;
}

/** `floor` is the smallest a size target can reach, `clearText` the smallest with scanned text still at 300 dpi. */
export type FigureKind = "lossless" | "balanced" | "smallest" | "clearText" | "floor";

export interface Estimated {
  /** The id given to `estimate`. */
  id: string;
  figures: Partial<Record<FigureKind, Figure>>;
  /** No more will come for this file. */
  done: boolean;
}

export interface JobResult {
  jobId: string;
  inputBytes: number;
  /** The input's size when there is no smaller copy. */
  outputBytes: number;
  smaller: boolean;
  targetBytes: number | null;
  targetMet: boolean | null;
  dpi: number | null;
  quality: number | null;
  /** Set only when scanned text had to go below 300 dpi. */
  textDpi: number | null;
  images: number;
  pages: number;
  /** Codes, for the window to word: "signed", "noGain", "textDpi", "targetNotMet". */
  warnings: string[];
  /** A temporary copy, removed on quit; null when not smaller. */
  outputPath: string | null;
  elapsedMs: number;
}

export interface Opened {
  path: string;
  /** "service" is the file manager's right-click item. */
  source: "open" | "service";
}

export const inspect = (path: string, password?: string) => invoke<Info>("inspect", { path, password });

/** Queues the job and resolves when it ends. `jobId` must be new (a failed one may be reused). */
export const compress = (jobId: string, path: string, mode: Mode, password?: string) =>
  invoke<JobResult>("compress", { jobId, path, mode, password });

/**
 * Sizes up the files the window shows, in this order, whenever no job is waiting or running.
 * Figures come through `onJob` as they are found. Files from an earlier call that aren't in this
 * one are forgotten.
 */
export const estimate = (files: { id: string; path: string; password?: string }[]) => invoke<void>("estimate", { files });

export const cancel = (jobId: string) => invoke<void>("cancel", { jobId });

/** Replaces `destination` if it exists, but refuses any original. Resolves to the path written. */
export const save = (jobId: string, destination: string) => invoke<string>("save", { jobId, destination });

/** "name (smaller).pdf" beside the original, numbered if taken. `word` is "smaller" in the window's language. */
export const saveBeside = (jobId: string, word: string) => invoke<string>("save_beside", { jobId, word });

/** Builds the menu bar in the window's language. */
export const setMenu = (labels: Record<string, string>) => invoke<void>("set_menu", { labels });

/** Windows and Linux: opens the menu at this point of the page, in logical pixels. */
export const showMenu = (x: number, y: number) => invoke<void>("show_menu", { x, y });

/** A page (from 0) as PNG bytes; a job id means its compressed copy. */
export const renderPage = async (
  from: { path: string; password?: string } | { jobId: string },
  page: number,
  width: number,
) => new Blob([await invoke<ArrayBuffer>("render_page", { ...from, page, width })], { type: "image/png" });

export const reveal = (path: string) => invoke<void>("reveal", { path });

export const onJob = (handler: (event: JobEvent) => void): Promise<UnlistenFn> =>
  listen<JobEvent>("pulp://job", (e) => handler(e.payload));

/** Calls `handler` with the files the system hands over, those from before this call too. */
export async function onOpened(handler: (files: Opened[]) => void): Promise<UnlistenFn> {
  const take = async () => {
    const files = await invoke<Opened[]>("take_opened");
    if (files.length) handler(files);
  };
  const unlisten = await listen("pulp://opened", () => void take());
  await take();
  return unlisten;
}

/** Files dropped on the window; PDFs only. */
export const onDrop = (handler: (paths: string[]) => void): Promise<UnlistenFn> =>
  getCurrentWebview().onDragDropEvent((e) => {
    if (e.payload.type !== "drop") return;
    const pdfs = e.payload.paths.filter((p) => p.toLowerCase().endsWith(".pdf"));
    if (pdfs.length) handler(pdfs);
  });

export async function pickFiles(): Promise<string[]> {
  const picked = await open({ multiple: true, filters: [{ name: "PDF", extensions: ["pdf"] }] });
  return picked ?? [];
}

export const pickDestination = (defaultPath: string) =>
  saveDialog({ defaultPath, filters: [{ name: "PDF", extensions: ["pdf"] }] });

// Check for Updates (src/updates.ts).

export const onCheckUpdates = (handler: () => void): Promise<UnlistenFn> => listen("pulp://check-updates", handler);

export const appVersion = getVersion;

/**
 * The app's only network request: a plain GET to a fixed address. No cookies, no referrer, and a fixed
 * language in place of the computer's own list.
 */
export const latestRelease = (signal: AbortSignal) =>
  fetch(LATEST_RELEASE_API, {
    signal,
    cache: "no-store",
    credentials: "omit",
    referrerPolicy: "no-referrer",
    redirect: "error",
    headers: { "Accept-Language": "en" },
  });

/** A native dialog with two buttons; true for the first. */
export const ask = (title: string, text: string, yes: string, no: string) =>
  askDialog(text, { title, okLabel: yes, cancelLabel: no });

export const tell = async (title: string, text: string): Promise<void> => void (await message(text, { title }));

/** Opens the releases page, whose address is fixed on the Rust side. */
export const openReleases = () => invoke<void>("open_releases");
