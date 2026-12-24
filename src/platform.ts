// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// Which desktop the window is on, and what only Windows and Linux need. Imported first, so <html> says it before anything is drawn.

/** In a dev build, ?platform=windows or linux previews that window, and ?platform=mac the Mac's. */
const asked = import.meta.env.DEV ? new URLSearchParams(location.search).get("platform") : null;
const agent = navigator.userAgent;
export const platform: "mac" | "windows" | "linux" = asked
  ? asked === "windows" || asked === "linux" ? asked : "mac"
  : agent.includes("Windows") ? "windows" : agent.includes("Linux") && !agent.includes("Android") ? "linux" : "mac";
export const isWindows = platform === "windows";
/** Windows and Linux: no menu bar and no traffic lights, and Ctrl for shortcuts. */
export const isPc = platform !== "mac";
document.documentElement.dataset.platform = platform;

/** The letter of a shortcut. Off the Mac the key's place stands in when the layout types no Latin letters. */
export const shortcutLetter = (e: KeyboardEvent) =>
  isPc && !/^[a-z]$/i.test(e.key) && /^Key[A-Z]$/.test(e.code) ? e.code[3].toLowerCase() : e.key.toLowerCase();

/** WebView2 and WebKitGTK keep a browser's shortcuts, zoom and right-click menu; in the app they only do harm. */
export function tameWebView() {
  window.addEventListener("keydown", (e) => {
    const zoom = /^[-+=_0]$/.test(e.key) || /^(Minus|Equal|Digit0|Numpad0|NumpadAdd|NumpadSubtract)$/.test(e.code);
    // In Compare, open and save have no handler of their own to stop the browser's.
    const inCompare = !!(e.target as Element).closest?.(".compare");
    // AltGr arrives as Ctrl+Alt and types characters, so Alt is left alone.
    const ours = e.ctrlKey && !e.altKey && (zoom || (inCompare ? /^[pfrgjuos]$/ : /^[pfrgju]$/).test(shortcutLetter(e)));
    if (ours || /^F[357]$/.test(e.key)) e.preventDefault();
  }, true);
  window.addEventListener("wheel", (e) => e.ctrlKey && e.preventDefault(), { passive: false });
  // Text boxes keep their menu, for cut and paste.
  window.addEventListener("contextmenu", (e) => {
    if (!(e.target as Element).closest?.("input:not([type=radio]), textarea")) e.preventDefault();
  });
}
