#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
# SPDX-License-Identifier: GPL-3.0-or-later
"""Imports the installed Nautilus extension with a stand-in for Nautilus, asks it for its menu items
for some files, chooses them, and prints as JSON what it would have run. Nothing is run.
    python3 nautilus_stub.py <extension.py> <file>...
"""
import importlib.util
import inspect
import json
import os
import subprocess
import sys
import types

import gi
from gi.repository import Gio, GLib

calls = []


def record(argv):
    calls.append([os.fsdecode(a) for a in argv])


class Process:
    pid = 1
    returncode = 0
    stdout = stderr = stdin = None

    def __init__(self, argv, *_a, **kw):
        argv = argv if isinstance(argv, (list, tuple)) else [argv]
        record(kw.get("args", argv))

    def __enter__(self):
        return self

    def __exit__(self, *_):
        pass

    def wait(self, *_a, **_kw):
        return 0

    poll = wait

    def communicate(self, *_a, **_kw):
        return b"", b""


class AppInfo:
    def __init__(self, name):
        self.name = name

    def launch(self, files, *_):
        record(["desktop", self.name, *[f.get_path() for f in files or []]])
        return True

    def launch_uris(self, uris, *_):
        record(["desktop", self.name, *(uris or [])])
        return True

    def launch_action(self, action, *_):
        record(["desktop", self.name, "action", action])


subprocess.Popen = Process
subprocess.run = Process
subprocess.call = subprocess.check_call = lambda argv, *a, **kw: Process(argv, *a, **kw).returncode
os.posix_spawn = os.posix_spawnp = lambda _path, argv, *a, **kw: record(argv)
os.spawnv = os.spawnvp = lambda _mode, _path, argv: record(argv)
GLib.spawn_async = lambda *a, **kw: record(kw.get("argv") or a[0])
GLib.spawn_command_line_async = lambda line: record(GLib.shell_parse_argv(line)[1])
Gio.Subprocess.new = lambda argv, *_: record(argv)
Gio.DesktopAppInfo.new = lambda name: AppInfo(name)
Gio.AppInfo.create_from_commandline = lambda line, *_: AppInfo(line)


class MenuItem:
    def __init__(self, **kw):
        self.label = kw.get("label", "")
        self.handlers = []
        self.submenu = None

    def connect(self, _signal, handler, *data):
        self.handlers.append((handler, data))

    def set_submenu(self, menu):
        self.submenu = menu


class Menu:
    def __init__(self):
        self.items = []

    def append_item(self, item):
        self.items.append(item)


class FileInfo:
    def __init__(self, path):
        self.file = Gio.File.new_for_path(path)
        self.mime = "application/pdf" if path.lower().endswith(".pdf") else "text/plain"

    def get_uri(self):
        return self.file.get_uri()

    def get_location(self):
        return self.file

    def get_name(self):
        return self.file.get_basename()

    def get_mime_type(self):
        return self.mime

    def is_mime_type(self, mime):
        return mime == self.mime

    def get_uri_scheme(self):
        return "file"

    def get_file_type(self):
        return Gio.FileType.REGULAR

    def is_directory(self):
        return False


nautilus = types.ModuleType("gi.repository.Nautilus")
nautilus.MenuItem = MenuItem
nautilus.Menu = Menu
nautilus.MenuProvider = type("MenuProvider", (), {})
nautilus.FileInfo = FileInfo
require = gi.require_version
gi.require_version = lambda name, version: None if name in ("Nautilus", "Gtk") else require(name, version)
sys.modules["gi.repository.Nautilus"] = nautilus
gi.repository.Nautilus = nautilus

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("extension", sys.argv[1])
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


def items_for(paths):
    found = []
    files = [FileInfo(p) for p in paths]
    for kind in vars(module).values():
        if not (inspect.isclass(kind) and kind.__module__ == "extension" and hasattr(kind, "get_file_items")):
            continue
        ask = kind().get_file_items
        # Nautilus 3 passes the window first, Nautilus 4 only the files.
        needs = [p for p in inspect.signature(ask).parameters.values() if p.default is p.empty and p.kind != p.VAR_POSITIONAL]
        found += list((ask(None, files) if len(needs) > 1 else ask(files)) or [])
    return found


def choose(item):
    for handler, data in item.handlers:
        handler(item, *data)
    for child in item.submenu.items if item.submenu else []:
        choose(child)


items = items_for(sys.argv[2:])
for item in items:
    choose(item)
other = items_for([os.path.join(os.path.dirname(sys.argv[2]), "notes.txt")])
print(json.dumps({"labels": [i.label for i in items], "calls": calls, "forText": [i.label for i in other]}))
