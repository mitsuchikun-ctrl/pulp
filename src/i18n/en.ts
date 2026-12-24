// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// English, the source. Every other language has this shape: `tsc` fails on a missing or extra key.
import type { Phase, Progress } from "../api";
import { counter } from "./locale";

const n_ = counter("en");
const files = (n: number) => n_(n, { one: "{n} file", other: "{n} files" });

export const en = {
  app: "Pulp",
  addFiles: "Open other files",
  drop: "Drop a PDF here",
  dropOr: "or click to choose",
  dropName: "Drop a PDF here, or click to choose",
  dropHint: "It never leaves this Mac",
  letGo: (n: number) => (n > 1 ? n_(n, { other: "Let go to add {n} PDFs" }) : "Let go"),
  chooseFiles: "Choose Files…",
  onlyPdf: "Pulp only takes PDF files.",
  pages: (n: number) => n_(n, { one: "{n} page", other: "{n} pages" }),
  opening: "Opening…",

  /** The words before and after the number and its unit. */
  limitSentence: { before: "Make it under", after: "" },
  eachSentence: { before: "Make each under", after: "" },
  makingItUnder: (limit: string) => `Making it under ${limit}`,
  limit: "Size limit",
  unit: "Unit",
  presets: "Common limits",
  bar: "Limit bar",
  /** On the bar itself, as on a car park's height bar. */
  barLabel: (limit: string) => `Max ${limit}`,
  modes: "How to squeeze",
  mode: {
    target: { name: "Target size", line: "", about: "The best quality that fits your limit." },
    balanced: { name: "Balanced", line: "Smaller, still sharp", about: "Good on screen and in print. Text stays as text." },
    smallest: { name: "Smallest", line: "As small as it reads", about: "Photos get softer. Text stays readable." },
    lossless: { name: "Lossless", line: "Smaller, nothing changed", about: "Every page looks exactly the same. Saves the least." },
  },
  squeeze: "Squeeze",
  squeezeAll: (n: number) => n_(n, { other: "Squeeze {n}" }),
  alreadyFits: (now: string, limit: string) => `It already fits: ${now} is under ${limit}.`,
  estimate: {
    /** Nothing yet: holds the line's place. */
    pending: "…",
    about: (size: string) => `about ${size}`,
    range: (low: string, high: string) => `${low} to ${high}`,
    none: "no smaller",
    counting: (n: number, of: number) => n_(of, { one: `${n} of {n} file`, other: `${n} of {n} files` }),
    fits: "Should fit",
    close: "Close call",
    small: "Too small",
    /** Over the figure beside the dashed line. */
    markAbout: "about",
    markFloor: "smallest",
    someFit: (n: number, of: number) => `${n} of ${of} fit`,
  },
  shouldFit: "This should fit.",
  knownFit: (got: string) => `This fits: it came to ${got}.`,
  knownTooSmall: (floor: string) => `Too small: the smallest readable copy is ${floor}.`,
  coarseText: "This should fit, but scanned text will probably drop below 300 dpi.",
  closeCall: (floor: string) => `A close call: the smallest readable copy is ${floor}.`,
  tooSmall: (floor: string) => `Probably too small: the smallest readable copy is ${floor}.`,
  someTooSmall: (n: number) => n_(n, { one: "{n} file will probably stay over this limit.", other: "{n} files will probably stay over this limit." }),
  signed: "This file is signed. A smaller copy loses the signature.",
  signedCopy: "The copy has no signature: compressing rewrites the file.",

  squeezing: "Squeezing",
  squeezingFiles: (n: number) => `Squeezing ${files(n)}`,
  cancel: "Cancel",
  cancelAll: "Cancel all",
  cancelled: "Cancelled. Original unchanged.",
  phase: (p: Progress): string => {
    const page = p.total > 1 ? `, page ${Math.min(p.done + 1, p.total)} of ${p.total}` : "";
    const text: Record<Phase, string> = {
      reading: `Reading${page}`,
      lossless: "Packing it tighter",
      images: `Pressing the pictures${page}`,
      searching: p.attempt > 1 ? `Finding the best fit, try ${p.attempt}` : "Finding the best fit",
      writing: "Writing the copy",
      checking: "Checking the copy",
    };
    return text[p.phase];
  },

  from: (size: string) => `from ${size}`,
  smallerBy: (n: number) => (n ? `${n}% smaller` : "Less than 1% smaller"),
  percent: (n: number) => `${n}%`,
  fits: (limit: string) => `Fits under ${limit}`,
  missedTitle: (got: string) => `Smallest readable copy: ${got}`,
  missed: (limit: string) => `Your limit was ${limit}.`,
  noGain: "Already as small as it gets",
  noGainAbout: (now: string) => `It stays at ${now}. Nothing to save.`,
  noGainMissed: (now: string, limit: string) => `It stays at ${now}, over your ${limit} limit. Nothing to save.`,
  textDpi: (dpi: number) => `Scanned text is now ${Math.round(dpi)}\u00a0dpi. Compare it before you send it.`,
  saveCopy: "Save copy",
  keepCopy: "Keep this copy",
  saveAs: "Save as…",
  compare: "Compare",
  changeLimit: "Change limit",
  changeMode: "Change mode",
  saved: (name: string) => `Saved as “${name}”`,
  /** Goes into the copy's file name: "report (smaller).pdf". */
  smallerWord: "smaller",
  show: "Show in Finder",
  saveFailed: "The copy could not be saved.",
  saveOriginal: "That is the original file. Choose another name.",

  locked: "This PDF needs a password",
  lockedAbout: "Pulp uses it only to open the file.",
  password: "Password",
  unlock: "Unlock",
  wrongPassword: "That password didn’t open it. Try again.",
  damaged: "Pulp can’t read this file",
  damagedAbout: "It may be damaged or not really a PDF. Try opening it in Preview and exporting a fresh copy.",
  failed: "The squeeze didn’t finish",
  failedAbout: "Your original is unchanged.",
  tryAgain: "Try again",

  batch: {
    title: files,
    list: "Files",
    waiting: "Waiting",
    working: "Squeezing…",
    fits: "Already fits",
    fitsAlready: (size: string) => `${size}, already fits`,
    allFit: "All fit",
    noGain: "Can’t get smaller",
    over: (got: string, limit: string) => `${got}, over ${limit}`,
    cancelled: "Cancelled",
    damaged: "Can’t be read",
    failed: "Didn’t finish",
    wrong: "Wrong password",
    step: (n: number, of: number, phase: string) => `${n} of ${of}. ${phase}`,
    saved: (size: string) => `${size} smaller in all`,
    nothing: "Nothing got smaller",
    saveAll: "Save copies",
    savedAll: (n: number, over: number) =>
      n_(n, { one: "Saved {n} beside the original.", other: "Saved {n} beside the originals." }) +
      (over ? n_(over, { one: " {n} is over the limit.", other: " {n} are over the limit." }) : ""),
    overLeft: (over: number) =>
      n_(over, {
        one: "{n} file over the limit: save it from the list if you still want it.",
        other: "{n} files over the limit: save them from the list if you still want them.",
      }),
    save: "Save",
    show: "Show",
    discard: (name: string) => `Discard the copy of ${name}`,
    remove: (name: string) => `Remove ${name}`,
    cancel: (name: string) => `Cancel ${name}`,
    change: "Change",
  },

  cmp: {
    original: "Original",
    smaller: "Smaller copy",
    done: "Done",
    most: "Most changed area we found",
    same: "No visible change in the pages we checked",
    looking: "Looking for the biggest change…",
    failed: "These pages could not be shown.",
    divider: "Divider between original and smaller copy",
    page: (n: number, of: number) => `${n} of ${of}`,
    previous: "Previous page",
    next: "Next page",
    zoomIn: "Zoom in",
    zoomOut: "Zoom out",
  },

  /** Puts short statements after one another, each ending as a sentence does. */
  sentences: (parts: string[]) => `${parts.join(". ")}.`,
  units: { kb: "KB", mb: "MB", bytes: (n: number) => n_(n, { one: "{n} byte", other: "{n} bytes" }) },

  /** Check for Updates: the titles and lines of its dialogs, and their buttons. */
  update: {
    available: (v: string) => `Pulp ${v} is available.`,
    have: (v: string) => `You have ${v}.`,
    download: "Download",
    later: "Later",
    latest: "You have the latest version",
    failed: "Couldn’t check for updates",
    offline: "The Mac may be offline, or GitHub can’t be reached.",
    timeout: "GitHub didn’t answer in time.",
    limited: "GitHub is limiting requests. Try again later.",
    odd: "GitHub sent an unexpected reply.",
    openPage: "Open Releases Page",
    ok: "OK",
  },

  /** The menu bar, in the system's own words where macOS has them. */
  menu: {
    about: "About Pulp",
    checkUpdates: "Check for Updates…",
    acknowledgements: "Acknowledgements",
    services: "Services",
    hide: "Hide Pulp",
    hideOthers: "Hide Others",
    showAll: "Show All",
    quit: "Quit Pulp",
    file: "File",
    close: "Close Window",
    edit: "Edit",
    undo: "Undo",
    redo: "Redo",
    cut: "Cut",
    copy: "Copy",
    paste: "Paste",
    selectAll: "Select All",
    view: "View",
    fullScreen: "Enter Full Screen",
    window: "Window",
    minimize: "Minimize",
    zoom: "Zoom",
    help: "Help",
  },

  /** Windows and Linux have no menu bar and are not Macs: these are laid over the words above (strings.ts),
   *  `pc` for both and then each one's own. */
  pc: {
    menuButton: "Menu",
    openKey: "Ctrl+O",
    chooseFiles: "Choose files…",
    openPage: "Open releases page",
    menu: { about: "About Pulp", checkUpdates: "Check for updates…", acknowledgements: "Acknowledgements" },
  },
  windows: {
    dropHint: "It never leaves this PC",
    show: "Show in File Explorer",
    damagedAbout: "It may be damaged or not really a PDF. Try opening it in Microsoft Edge and printing a fresh copy to PDF.",
    offline: "The PC may be offline, or GitHub can’t be reached.",
  },
  linux: {
    dropHint: "It never leaves this computer",
    show: "Show in file manager",
    damagedAbout: "It may be damaged or not really a PDF. Try opening it in a web browser and printing a fresh copy to PDF.",
    offline: "This computer may be offline, or GitHub can’t be reached.",
  },
};

export type Strings = typeof en;
