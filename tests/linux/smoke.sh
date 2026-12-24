#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
# SPDX-License-Identifier: GPL-3.0-or-later
# Inside a container of another system: does a window appear, and does --squeeze make a smaller file?
#   smoke.sh <Pulp.AppImage> <two.pdf> <output folder>
set -u
app=$1 sample=$2 out=$3
mkdir -p "$out"
exec > >(tee "$out/smoke.log") 2>&1

if command -v apt-get >/dev/null; then
  apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq xvfb xdotool imagemagick dbus libgl1 libegl1 fontconfig fonts-dejavu-core procps >/dev/null
elif command -v dnf >/dev/null; then
  dnf install -y -q xorg-x11-server-Xvfb xdotool ImageMagick dbus-daemon mesa-libGL mesa-libEGL fontconfig dejavu-sans-fonts procps-ng >/dev/null
elif command -v pacman >/dev/null; then
  pacman -Syu --noconfirm --noprogressbar xorg-server-xvfb xdotool imagemagick dbus mesa libglvnd fontconfig ttf-dejavu procps-ng >/dev/null
fi || { echo "FAIL: could not install the test tools"; exit 1; }
head -n 2 /etc/os-release

export HOME=/tmp/pulp-home TMPDIR=/tmp/pulp-tmp DISPLAY=:99 LANG=C.UTF-8 LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1
mkdir -p "$HOME" "$TMPDIR"
cp "$app" /tmp/Pulp.AppImage && chmod +x /tmp/Pulp.AppImage
cp "$sample" "/tmp/scan.pdf"
Xvfb :99 -screen 0 1600x1000x24 -nolisten tcp >/dev/null 2>&1 &
xvfb=$!
sleep 3

# One session bus for both starts.
dbus-run-session -- bash -c '
  out=$1
  window() { for _ in $(seq 90); do xdotool search --onlyvisible --name "^Pulp$" >/dev/null 2>&1 && return 0; sleep 1; done; return 1; }
  /tmp/Pulp.AppImage --appimage-extract-and-run >"$out/app.log" 2>&1 &
  first=$!
  if window; then echo "PASS: a window appeared"; else echo "FAIL: no window"; cat "$out/app.log"; fi
  sleep 3
  import -window root "$out/empty.png"
  /tmp/Pulp.AppImage --appimage-extract-and-run --squeeze /tmp/scan.pdf >>"$out/app.log" 2>&1 &
  second=$!
  copy=""
  for _ in $(seq 120); do copy=$(find "$TMPDIR" -path "*pulp-tmp-*" -name output.pdf 2>/dev/null | head -n 1); [ -n "$copy" ] && break; sleep 1; done
  sleep 5
  import -window root "$out/squeezed.png"
  if [ -n "$copy" ]; then cp "$copy" "$out/output.pdf"; echo "PASS: --squeeze made a copy of $(stat -c %s "$copy") bytes from $(stat -c %s /tmp/scan.pdf)"; else echo "FAIL: --squeeze made no copy"; tail -n 30 "$out/app.log"; fi
  kill "$second" "$first" 2>/dev/null
' smoke "$out"
kill "$xvfb"
# The log is written by another process: give it a moment.
sleep 1
! grep -q "^FAIL" "$out/smoke.log"
