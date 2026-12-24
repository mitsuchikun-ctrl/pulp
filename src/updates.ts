// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// Runs one check and shows its one dialog. It touches nothing else in the window.
import type { Backend } from "./backend";
import { platform } from "./platform";
import { t } from "./strings";
import { check, TIMEOUT_MS } from "./update-check";

let checking = false;

export async function checkForUpdates(backend: Backend) {
  // Choosing the item again while a check or its dialog is up does nothing.
  if (checking) return;
  checking = true;
  try {
    const u = t.update;
    const found = await check(backend.latestRelease, await backend.appVersion(), TIMEOUT_MS, platform === "mac" ? undefined : platform);
    if (found.kind === "newer") {
      if (await backend.ask(u.available(found.latest), u.have(found.current), u.download, u.later)) await backend.openReleases();
    } else if (found.kind === "latest") {
      await backend.tell(u.latest, `Pulp ${found.current}`);
    } else if (await backend.ask(u.failed, u[found.reason], u.openPage, u.ok)) {
      await backend.openReleases();
    }
  } finally {
    checking = false;
  }
}
