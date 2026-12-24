// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// "Check for Updates…": asked for by hand, never by itself. No imports, so it can be tested as it is.

export const LATEST_RELEASE_API = "https://api.github.com/repos/mitsuchikun-ctrl/pulp/releases/latest";
export const TIMEOUT_MS = 10_000;

export type Version = [number, number, number];
export type Reason = "offline" | "timeout" | "limited" | "odd";
export type Outcome =
  | { kind: "newer"; latest: string; current: string }
  | { kind: "latest"; current: string }
  | { kind: "failed"; reason: Reason };

/** "v0.1.10" or "0.1.10"; anything else is null. */
export function parseVersion(text: unknown): Version | null {
  if (typeof text !== "string" || text.length > 32) return null;
  const m = /^v?(\d{1,9})\.(\d{1,9})\.(\d{1,9})$/.exec(text);
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : null;
}

/** Above zero when `a` is newer than `b`. Parts are compared as numbers. */
export const compareVersions = (a: Version, b: Version) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2];

/** What a release must carry to count as newer: a Windows installer, or something Linux can run. */
const INSTALLERS = { windows: /-setup\.exe$/i, linux: /\.(appimage|deb)$/i };
export type Installer = keyof typeof INSTALLERS;

const has = (assets: unknown, installer: RegExp) =>
  Array.isArray(assets) && assets.some((a: { name?: unknown } | null) => typeof a?.name === "string" && installer.test(a.name));

/**
 * The reply is untrusted: only a version made of numbers ever comes out of it. With `needs` (Windows and
 * Linux), a newer release without that system's installer does not count.
 */
export function readReply(status: number, body: string, current: string, needs?: Installer): Outcome {
  const failed = (reason: Reason): Outcome => ({ kind: "failed", reason });
  if (status === 403 || status === 429) return failed("limited");
  if (status !== 200 || body.length > 1_000_000) return failed("odd");
  let reply: { tag_name?: unknown; draft?: unknown; prerelease?: unknown; assets?: unknown } | null;
  try {
    reply = JSON.parse(body);
  } catch {
    return failed("odd");
  }
  const latest = parseVersion(reply?.tag_name);
  const mine = parseVersion(current);
  if (!latest || !mine || reply?.draft === true || reply?.prerelease === true) return failed("odd");
  return compareVersions(latest, mine) > 0 && (!needs || has(reply?.assets, INSTALLERS[needs])) ? { kind: "newer", latest: latest.join("."), current } : { kind: "latest", current };
}

export async function check(
  get: (signal: AbortSignal) => Promise<{ status: number; text(): Promise<string> }>,
  current: string,
  timeout = TIMEOUT_MS,
  needs?: Installer,
): Promise<Outcome> {
  const stop = new AbortController();
  const timer = setTimeout(() => stop.abort(), timeout);
  try {
    const reply = await get(stop.signal);
    return readReply(reply.status, await reply.text(), current, needs);
  } catch {
    return { kind: "failed", reason: stop.signal.aborted ? "timeout" : "offline" };
  } finally {
    clearTimeout(timer);
  }
}
