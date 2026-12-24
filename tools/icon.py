#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
# SPDX-License-Identifier: GPL-3.0-or-later
"""Draws Pulp's icon, "Loose to tight": loose sheets of paper drawn together into a thin stack.

    python3 tools/icon.py            # writes src-tauri/icons/art/icon.svg and icon-small.svg

icon-small.svg is the same idea with fewer, bolder sheets, for 16 and 32 px. The PNGs, icon.icns
and icon.ico beside art/ are renderings of these two.
"""
import math
from pathlib import Path

ART = Path(__file__).resolve().parent.parent / "src-tauri" / "icons" / "art"
C = 256
# The shape macOS expects (824 of 1024, corner 185.4). Another outline gets a grey frame on macOS 26 and later.
TILE = 'x="50" y="50" width="412" height="412" rx="92.7"'


def ease(t):
    t = min(1, t)
    return t * t * t * (t * (6 * t - 15) + 10)


def sheet(q, loose, tight, thick, thin, end):
    """One sheet, q places from the middle: from `loose` apart at the left edge to `tight` at `end`."""
    top, bottom = [], []
    for j in range(81):
        t = j / 80
        u = ease(t * 1.12)
        y = (C + q * loose) * (1 - u) + (C + 6 + q * tight) * u
        h = thick + (thin - thick) * u
        x = 40 + t * (end - 40)
        top.append((x, y - h / 2))
        bottom.append((x, y + h / 2))
    return " ".join(f"{x:.1f},{y:.1f}" for x, y in top + bottom[::-1])


def icon(small):
    n, shape, line = (5, (76, 27, 46, 18, 404), 1) if small else (8, (47, 13.5, 30, 10.5, 390), 3)
    sheets = "".join(
        f'<g filter="url(#shadow)"><polygon points="{sheet(i - (n - 1) / 2, *shape)}" fill="url(#paper)" '
        f'stroke="url(#paper)" stroke-width="{line}" stroke-linejoin="round"/></g>' for i in range(n))
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><defs>
<linearGradient id="tile" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#ffda5c"/><stop offset="1" stop-color="#efa90c"/></linearGradient>
<linearGradient id="rim" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#fff" stop-opacity=".75"/><stop offset=".4" stop-color="#fff" stop-opacity=".05"/><stop offset="1" stop-opacity=".18"/></linearGradient>
<linearGradient id="paper" gradientUnits="userSpaceOnUse" x1="40" y1="0" x2="390" y2="0"><stop stop-color="#fff7dc"/><stop offset=".5" stop-color="#fff"/></linearGradient>
<clipPath id="clip"><rect {TILE}/></clipPath>
<filter id="shadow" x="-10%" y="-30%" width="120%" height="180%"><feDropShadow dx="0" dy="7" stdDeviation="6" flood-color="#8a5a00" flood-opacity=".5"/></filter></defs>
<g clip-path="url(#clip)"><rect {TILE} fill="url(#tile)"/>{sheets}<rect {TILE} fill="none" stroke="url(#rim)" stroke-width="5"/></g></svg>
'''


if __name__ == "__main__":
    ART.mkdir(parents=True, exist_ok=True)
    (ART / "icon.svg").write_text(icon(False))
    (ART / "icon-small.svg").write_text(icon(True))
