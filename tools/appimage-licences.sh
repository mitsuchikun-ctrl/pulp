#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
# SPDX-License-Identifier: GPL-3.0-or-later
# Puts the licences of the libraries an AppImage carries inside it, on the Ubuntu it was built on,
# and packs it again with the runtime and compression it had. Needs squashfs-tools.
#   tools/appimage-licences.sh <Pulp.AppImage>
#   tools/appimage-licences.sh --gather <AppDir>    # only the collecting, into an unpacked folder
set -euo pipefail

gather() {
  python3 -I - "$1" <<'PY'
import os, shutil, subprocess, sys
from collections import defaultdict
from pathlib import Path

app = Path(sys.argv[1])
# Another root than "/" is for trying this on a made-up system.
root = Path(os.environ.get("PULP_DPKG_ROOT", "/"))
# The app itself and its own files, and the AppImage's start scripts, come from no package.
OURS = ("usr/bin/pulp", "usr/lib/Pulp/", "usr/share/", "apprun-hooks/", "AppRun")


def plain(path):
    """/usr/lib/x and /lib/x are one file on Ubuntu, listed under either."""
    return path[4:] if path.startswith(("/usr/lib", "/usr/bin/", "/usr/sbin/")) else path


by_path, by_name = defaultdict(set), defaultdict(set)
for listing in (root / "var/lib/dpkg/info").glob("*.list"):
    package, _, arch = listing.stem.partition(":")
    if arch == "i386" or package.endswith(("-dbg", "-dbgsym", "-dev")):
        continue
    for line in listing.read_text(errors="replace").splitlines():
        path = plain(line)
        if path.startswith(("/lib", "/bin/", "/sbin/")) and "/debug/" not in path:
            by_path[path].add(package)
            by_name[os.path.basename(path)].add(path)


def common_tail(a, b):
    n = 0
    for x, y in zip(reversed(a.split("/")), reversed(b.split("/"))):
        if x != y:
            break
        n += 1
    return n


def owners(rel):
    exact = by_path.get(plain("/" + rel))
    if exact:
        return exact
    # Packing moves libraries up into usr/lib: the file name decides, then the folders that agree.
    name = os.path.basename(rel)
    paths = by_name.get(name)
    if not paths and ".so" in name:
        paths = {p for n, found in by_name.items() if n.startswith(name + ".") for p in found}
    if not paths:
        return set()
    rank = lambda p: (common_tail(p, rel), "x86_64-linux-gnu" in p)
    best = max(map(rank, paths))
    return {package for p in paths if rank(p) == best for package in by_path[p]}


def bundled():
    for file in sorted(app.rglob("*")):
        rel = file.relative_to(app).as_posix()
        if file.is_symlink() or not file.is_file() or rel.startswith(OURS):
            continue
        with file.open("rb") as f:
            elf = f.read(4) == b"\x7fELF"
        # Programs that are scripts (xdg-open) have a licence too.
        if elf or ".so" in file.name or rel.startswith("usr/bin/"):
            yield rel


used, unknown, files = set(), [], 0
for rel in bundled():
    files += 1
    found = owners(rel)
    used |= found
    if not found:
        unknown.append(rel)
if not files:
    sys.exit(f"no library found under {app}: is it an AppDir?")

doc = app / "usr/share/doc/pulp/third-party"
shutil.rmtree(doc, ignore_errors=True)
doc.mkdir(parents=True)
rows, missing, common = [], [], set()
for package in sorted(used):
    text = root / "usr/share/doc" / package / "copyright"
    if not text.is_file():
        missing.append(package)
        continue
    shutil.copyfile(text, doc / f"{package}.copyright")
    # A copyright file often names a licence's text instead of holding it.
    words = text.read_text(encoding="utf-8", errors="replace")
    for licence in (root / "usr/share/common-licenses").glob("*"):
        if f"common-licenses/{licence.name}" in words:
            common.add(licence)
    version, source, source_version = subprocess.check_output(
        ["dpkg-query", "-W", "-f", "${Version}\t${source:Package}\t${source:Version}\n", package], text=True).splitlines()[0].split("\t")
    rows.append(f"{package} {version}\n    source: apt source {source}={source_version}")

if unknown or missing:
    sys.exit("no licence text for:\n" + "\n".join(
        [f"  {f} (no package has it)" for f in unknown] + [f"  package {p} (no copyright file)" for p in missing]))
if common:
    (doc / "common-licenses").mkdir()
    for licence in common:
        shutil.copyfile(licence, doc / "common-licenses" / licence.name)

(doc / "README").write_text(f"""Libraries in this AppImage

Besides Pulp itself, this AppImage carries the libraries of the {len(rows)} Ubuntu packages below.
They are Ubuntu's builds, not changed by Pulp; packing may strip debugging symbols and set where
they look for each other. Each is a separate file, so you can replace it: unpack with
--appimage-extract, put your own build in place, and run squashfs-root/AppRun.

Each package's copyright and licence is in <package>.copyright here; the licence texts they refer
to as /usr/share/common-licenses/ are in common-licenses/.

Sources: with Ubuntu's deb-src entries enabled, the "apt source" line under each package, or
https://packages.ubuntu.com/ (search for the source package's name).

The start program AppRun and the AppImage runtime come from the AppImage project, under the MIT
licence (AppImageKit.copyright and type2-runtime.copyright): https://github.com/AppImage

""" + "\n".join(rows) + "\n", encoding="utf-8")
print(f"{files} bundled files from {len(rows)} packages")
PY
}

if [ "${1:-}" = --gather ]; then
  gather "${2:?the AppDir}"
  exit
fi

image=$(realpath "${1:?usage: appimage-licences.sh <AppImage>}")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Set for the build's own tools, it would have the runtime start the app instead of answering.
unset APPIMAGE_EXTRACT_AND_RUN

offset=$("$image" --appimage-offset)
packed=$(unsquashfs -s -o "$offset" "$image")
compression=$(awk '$1 == "Compression" { print $2 }' <<<"$packed")
block=$(awk '$1 == "Block" && $2 == "size" { print $3 }' <<<"$packed")
unsquashfs -no-progress -o "$offset" -d "$work/AppDir" "$image" >/dev/null

gather "$work/AppDir"
# The start program and the runtime come from no package.
for from in AppImageKit/master type2-runtime/main; do
  curl -fsSL --retry 3 "https://raw.githubusercontent.com/AppImage/$from/LICENSE" -o "$work/licence"
  grep -q "Permission is hereby granted" "$work/licence"
  mv "$work/licence" "$work/AppDir/usr/share/doc/pulp/third-party/${from%%/*}.copyright"
done

mksquashfs "$work/AppDir" "$work/fs" -comp "$compression" -b "$block" -root-owned -noappend -no-progress >/dev/null
# The same runtime, byte for byte: everything before the file system.
head -c "$offset" "$image" >"$work/new"
cat "$work/fs" >>"$work/new"
chmod 755 "$work/new"

(cd "$work" && ./new --appimage-extract >/dev/null)
test -s "$work/squashfs-root/usr/share/doc/pulp/third-party/README"
test -x "$work/squashfs-root/AppRun"
mv "$work/new" "$image"
echo "$image: licences added ($compression, $(stat -c %s "$image") bytes)"
