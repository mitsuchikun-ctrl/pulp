#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
# SPDX-License-Identifier: GPL-3.0-or-later
"""Gathers every licence the app must carry into src-tauri/licences/ (bundled as Resources).

    python3 tools/licences.py            # needs cargo on PATH; works offline
    python3 tools/licences.py --linux    # for the Linux packages: all three systems

Acknowledgements.txt: Pulp's own notice, where the source is and the GPL; then THIRD_PARTY.md, the engine's own notices, then every crate and npm package
that ends up in the Mac or the Windows app, with its licence text (each distinct text once). One
file goes on both systems; the package list marks what only one of them carries. With --linux the
Linux app's crates are added (`cargo fetch --locked` first) and the list marks all three. The
libraries an AppImage carries are not crates: tools/appimage-licences.sh adds theirs.
"""
import json, re, shutil, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "src-tauri" / "licences"
TARGETS = {"Mac": "aarch64-apple-darwin", "Windows": "x86_64-pc-windows-msvc"}
LINUX = {"Linux": "x86_64-unknown-linux-gnu"}
# What only the Windows build adds, outside cargo and npm: name, what it is, licence, its text.
WINDOWS_EXTRAS = (
    ("Microsoft WebView2 loader", "Linked into pulp.exe. Microsoft Corporation.", "BSD-style", "webview2-LICENSE.txt"),
    ("nsis_tauri_utils", "A plugin in the installer.", "MIT OR Apache-2.0, used under MIT", "tauri-utils-MIT.txt"),
    ("NSIS", "The installer's own code, with its bzip2 and LZMA modules.",
     "zlib/libpng; bzip2 licence; Common Public License 1.0 for LZMA", "nsis-COPYING.txt"),
)
NAMES = re.compile(r"^(licen[cs]e|copying|notice|copyright|unlicense)", re.I)


def texts(folder: Path):
    return sorted(f for f in folder.iterdir() if f.is_file() and NAMES.match(f.name)) if folder.is_dir() else []


def linked(target):
    """The crates, by id, that are linked into the app built for `target`."""
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--offline", "--locked", "--format-version", "1", "--filter-platform", target], cwd=ROOT))
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo = [i for i, p in packages.items() if p["name"] == "pulp"]
    seen = set()
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        # What is linked in: not build scripts' or tests' own dependencies.
        todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    ours = {"pulp", "pulp-core"}
    return {i: packages[i] for i in seen if packages[i]["name"] not in ours}


def crates(targets):
    """Every crate of the apps, each with a mark when not all of them have it."""
    apps = {system: linked(target) for system, target in targets.items()}
    found = {i: p for app in apps.values() for i, p in app.items()}
    marked = []
    for i, p in found.items():
        systems = [s for s, app in apps.items() if i in app]
        marked.append((p, f" ({' and '.join(systems)} only)" if len(systems) < len(apps) else ""))
    return sorted(marked, key=lambda m: (m[0]["name"], m[0]["version"]))


def main():
    options = sys.argv[1:]
    if options not in ([], ["--linux"]):
        sys.exit("usage: licences.py [--linux]")
    targets = {**TARGETS, **LINUX} if options else TARGETS
    shutil.rmtree(OUT, ignore_errors=True)
    OUT.mkdir(parents=True)
    version = json.loads((ROOT / "src-tauri" / "tauri.conf.json").read_text(encoding="utf-8"))["version"]
    doc = [(ROOT / "NOTICE").read_text(encoding="utf-8").strip(),
           f"Source code of this version: https://github.com/mitsuchikun-ctrl/pulp, tag v{version}",
           (ROOT / "LICENSE").read_text(encoding="utf-8").rstrip(),
           (ROOT / "THIRD_PARTY.md").read_text(encoding="utf-8").strip()]
    engine = []
    for f in sorted((ROOT / "engine").rglob("*")):
        if f.is_file() and NAMES.match(f.name) or f.name.startswith("CGATS_LICENSE"):
            name = "-".join(f.relative_to(ROOT).parts)
            name = name if name.lower().endswith((".txt", ".md")) else name + ".txt"
            shutil.copyfile(f, OUT / name)
            engine.append((str(f.relative_to(ROOT)), f.read_text(encoding="utf-8-sig", errors="replace").strip()))
    shutil.copyfile(ROOT / "THIRD_PARTY.md", OUT / "THIRD_PARTY.md")

    # text -> who uses it
    shared: dict[str, list[str]] = {}
    for where, text in engine:
        shared.setdefault(text, []).append(where)
    rows, missing = [], []
    for p, only in crates(targets):
        who = f"{p['name']} {p['version']}"
        folder = Path(p["manifest_path"]).parent
        rows.append(f"{who}{only}: {p['license'] or 'see its licence file'}{'  ' + p['repository'] if p['repository'] else ''}")
        found = texts(folder)
        if p["license_file"]:
            found = sorted({*found, (folder / p["license_file"]).resolve()})
        if not found and "engine" not in folder.parts:
            missing.append(f"{who} ({p['license']}; {', '.join(p['authors']) or 'its authors'})")
        for f in found:
            shared.setdefault(f.read_text(encoding="utf-8-sig", errors="replace").strip(), []).append(who)
    for name in ("@tauri-apps/api", "@tauri-apps/plugin-dialog"):
        folder = ROOT / "node_modules" / name
        info = json.loads((folder / "package.json").read_text(encoding="utf-8"))
        rows.append(f"npm {name} {info['version']}: {info['license']}")
        for f in texts(folder):
            shared.setdefault(f.read_text(encoding="utf-8-sig", errors="replace").strip(), []).append(f"npm {name}")

    line = "=" * 78
    doc.append(f"{line}\nPACKAGES IN THE APP ({len(rows)})\n{line}\n\n" + "\n".join(rows))
    if missing:
        doc.append("These packages name a licence but ship no copy of it; the standard text of each is below, "
                   "under the packages that do:\n\n" + "\n".join(missing))
    doc.append(f"{line}\nLICENCE TEXTS\n{line}")
    for text, who in shared.items():
        doc.append("\n".join(f"* {w}" for w in dict.fromkeys(who)) + f"\n\n{text}\n\n{'-' * 78}")
    doc.append(f"{line}\nIn the Windows app and its installer\n{line}")
    for name, what, licence, file in WINDOWS_EXTRAS:
        text = (ROOT / "tools" / "licence-texts" / file).read_text(encoding="utf-8").strip()
        doc.append(f"{name}\n{what}\nLicence: {licence}\n\n{text}\n\n{'-' * 78}")
    (OUT / "Acknowledgements.txt").write_text("\n\n".join(doc) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(rows)} packages, {len(shared)} texts, {len(missing)} without a file: {'; '.join(missing)}")


if __name__ == "__main__":
    main()
