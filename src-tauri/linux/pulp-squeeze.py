# SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
# SPDX-License-Identifier: GPL-3.0-or-later
# Pulp's right-click item in Files (GNOME's Nautilus), for python3-nautilus: API 3.0, 4.0 and 4.1.
import shutil
import subprocess

from gi.repository import GLib, GObject, Nautilus

# The words of src-tauri/lproj/*/ServicesMenu.strings.
WORDS = {
    "en": "Squeeze with Pulp",
    "de": "Mit Pulp komprimieren",
    "es": "Comprimir con Pulp",
    "fr": "Compresser avec Pulp",
    "ja": "Pulpで圧縮",
    "ko": "Pulp로 압축",
    "pt-BR": "Comprimir com o Pulp",
    "ru": "Сжать в Pulp",
    "th": "บีบอัดด้วย Pulp",
    "zh-Hans": "用 Pulp 压缩",
    "zh-Hant": "用 Pulp 壓縮",
}


def words(names):
    """The words for the first of the person's languages that the app speaks."""
    for name in names:
        base, *rest = name.split(".")[0].split("@")[0].replace("_", "-").split("-")
        if base == "zh":
            return WORDS["zh-Hant" if set(rest) & {"Hant", "TW", "HK", "MO"} else "zh-Hans"]
        if base == "pt":
            return WORDS["pt-BR"]
        if base in WORDS:
            return WORDS[base]
    return WORDS["en"]


def local_pdfs(files):
    """Their paths, or none unless every one of them is a PDF on this computer."""
    paths = []
    for f in files:
        if f.get_uri_scheme() != "file" or f.is_directory() or not f.is_mime_type("application/pdf"):
            return []
        path = f.get_location().get_path()
        if not path:
            return []
        paths.append(path)
    return paths


def squeeze(_item, paths):
    try:
        child = subprocess.Popen(["pulp", "--squeeze", *paths], start_new_session=True)
    except OSError:
        return
    # Collected when it ends, so no dead process is left under the file manager.
    GLib.child_watch_add(GLib.PRIORITY_DEFAULT, child.pid, lambda *_: None)


class PulpSqueeze(GObject.GObject, Nautilus.MenuProvider):
    # API 3.0 passes the window before the files; 4.0 and later the files alone.
    def get_file_items(self, *args):
        paths = local_pdfs(args[-1])
        if not paths or not shutil.which("pulp"):
            return []
        item = Nautilus.MenuItem(name="PulpSqueeze::squeeze", label=words(GLib.get_language_names()), icon="pulp")
        item.connect("activate", squeeze, paths)
        return [item]
