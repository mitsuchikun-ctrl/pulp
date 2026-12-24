// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
// Paths as the system writes them. No imports, so it can be tested as it is.

/** The file's own name. A backslash divides folders on Windows only; on the Mac a name may hold one. */
export const baseName = (path: string, windows: boolean) =>
  path.slice(Math.max(path.lastIndexOf("/"), windows ? path.lastIndexOf("\\") : -1) + 1);
