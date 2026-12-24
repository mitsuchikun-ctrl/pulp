#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
# SPDX-License-Identifier: GPL-3.0-or-later
"""Stands in for the file manager on the session bus and writes down what it is asked to show.
    python3 filemanager1.py <file to append JSON lines to>
"""
import json
import sys

from gi.repository import Gio, GLib

XML = """<node><interface name="org.freedesktop.FileManager1">
<method name="ShowFolders"><arg type="as" direction="in"/><arg type="s" direction="in"/></method>
<method name="ShowItems"><arg type="as" direction="in"/><arg type="s" direction="in"/></method>
<method name="ShowItemProperties"><arg type="as" direction="in"/><arg type="s" direction="in"/></method>
</interface></node>"""


def called(_connection, _sender, _path, _interface, method, parameters, invocation):
    uris, _startup = parameters.unpack()
    with open(sys.argv[1], "a", encoding="utf-8") as f:
        f.write(json.dumps({"method": method, "uris": uris}) + "\n")
    invocation.return_value(None)


bus = Gio.bus_get_sync(Gio.BusType.SESSION)
node = Gio.DBusNodeInfo.new_for_xml(XML)
bus.register_object("/org/freedesktop/FileManager1", node.interfaces[0], called, None, None)
loop = GLib.MainLoop()
Gio.bus_own_name_on_connection(bus, "org.freedesktop.FileManager1", Gio.BusNameOwnerFlags.REPLACE,
                               lambda *_: print("ready", flush=True), lambda *_: loop.quit())
loop.run()
