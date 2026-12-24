**English** · [简体中文](docs/readme/README.zh-Hans.md) · [繁體中文](docs/readme/README.zh-Hant.md) · [日本語](docs/readme/README.ja.md) · [한국어](docs/readme/README.ko.md) · [Español](docs/readme/README.es.md) · [Français](docs/readme/README.fr.md) · [Deutsch](docs/readme/README.de.md) · [Português (Brasil)](docs/readme/README.pt-BR.md) · [Русский](docs/readme/README.ru.md) · [ไทย](docs/readme/README.th.md)

<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="128" alt="Pulp">
</p>

# Pulp

Make a PDF fit a size limit, on your Mac, Windows or Linux computer, offline.

<p align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/screens/04-ready-dark-460x600.png"><img src="docs/screens/04-ready-light-520x640.png" width="360" alt="Ready to squeeze"></picture>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/screens/13-done-dark-460x600.png"><img src="docs/screens/13-done-light-520x640.png" width="360" alt="Finished copy"></picture>
</p>

<p align="center">
  <img src="docs/screens/windows.png" width="360" alt="Pulp on Windows, showing a finished copy">
</p>

## What it does

- **Size limit:** name a size and Pulp looks for the best quality that fits under it.
- **Balanced**, **Smallest** and **Lossless** when you have no limit to meet.
- An estimate of the result before you start.
- **Compare** the original and the copy, page by page.
- Several files at once.
- A right-click item in Finder, File Explorer and, with the .deb, Linux file managers.
- Works offline. It never changes your original.
- The only network request is **Check for Updates**, made when you choose it (in the Pulp menu on Mac, behind the menu button on Windows and Linux); it sends nothing about you, your files or your computer.

## Results

Pulp measures what each page holds and packs it accordingly. Scanned pages and pages that are only pictures shrink most, because sharp text, ink colours and background are stored separately, each in the form that suits it. Lossless only packs the same pixels better.

| Document | Original | Balanced | Smallest | Lossless |
|---|---:|---:|---:|---:|
| Report from a website, every page a picture, 71 pages | 46.4 MB | 3.5 MB | 1.8 MB | 41.8 MB |
| Colour scan stored as plain pictures, 78 pages | 44.7 MB | 5.5 MB | 3.2 MB | 35.3 MB |
| Colour scan already compressed by the scanner, 78 pages | 4.7 MB | 4.1 MB | 2.8 MB | 4.2 MB |
| Contract scan already compressed by the scanner, 12 pages | 508 KB | 431 KB | 292 KB | 455 KB |

Measured with Pulp 0.3 on four real documents. Yours will differ: a PDF made of real text has little to save, and with Balanced and Smallest it is worth opening **Compare** before you send.

## Install

### Mac

1. Download `Pulp-0.3.1.dmg` from [the latest release](https://github.com/mitsuchikun-ctrl/pulp/releases/latest).
2. Open it and drag Pulp to Applications.
3. Pulp is not notarized by Apple, so macOS blocks the first launch. Open **System Settings > Privacy & Security** and choose **Open Anyway**.

Needs macOS 12 or later, on Apple silicon or Intel.

### Windows

1. Download `Pulp_0.3.1_x64-setup.exe` from [the latest release](https://github.com/mitsuchikun-ctrl/pulp/releases/latest) and run it.
2. Pulp has no paid signing certificate, so Windows says **Windows protected your PC**. Choose **More info**, then **Run anyway**.
3. Pulp installs for you only and needs no admin rights.

Needs 64-bit Windows 10 or 11. Pulp uses Microsoft Edge WebView2: Windows 11 has it, and if it is missing the installer adds it (this needs the internet once).

The menu button at the top left holds **Check for updates…**, **Acknowledgements** and **About Pulp**.

### Linux

Download one of two files from [the latest release](https://github.com/mitsuchikun-ctrl/pulp/releases/latest):

- `Pulp_0.3.1_amd64.deb` for Ubuntu 22.04 or later and Debian 12 or later. Open it with the software installer, or run `sudo apt install ./Pulp_0.3.1_amd64.deb`.
- `Pulp_0.3.1_amd64.AppImage` for other systems. Allow it to run (in the file’s properties, or with `chmod +x`), then open it. If it says FUSE is missing, install `libfuse2`, or start it with `--appimage-extract-and-run`.

Needs a 64-bit PC (x86-64).

As on Windows, there is a menu button at the top left.

Pulp follows your system’s language on Mac, Windows and Linux. On a Mac, to give Pulp alone another one: **System Settings > General > Language & Region > Applications**.

## Right-click

On a Mac, right-click a PDF in Finder and choose **Services > Squeeze with Pulp**.

On Windows, right-click a PDF in File Explorer and choose **Squeeze with Pulp** (on Windows 11 it is under **Show more options**). You can select several files at once. Installing never changes your default PDF app.

On Linux, the .deb adds **Squeeze with Pulp** to the right-click menu in Files (GNOME), Dolphin and Nemo. Files needs `python3-nautilus`, which apt installs along by default. If the item does not show yet, log out and in, or restart the file manager. The AppImage adds nothing to the file manager. Installing never changes your default PDF app.

## How it works

**Lossless** keeps every page exactly as it looks and saves space by packing the file better. **Balanced**, **Smallest** and **Target size** rebuild scanned and picture-only pages in layers: sharp text, its ink colours and a soft background. Text keeps the sharpness of the original, up to 300 dpi; it drops to 200 or 150 dpi only when a limit cannot be met otherwise, and Pulp tells you.

## Limits

- At small limits, text under stamps, white text on dark and thin coloured lines can go soft. Compare before you send.
- The smallest readable copy may still be over your limit.
- Tested mostly on a few scans.
- The other languages were machine-translated. Corrections are welcome.
- The Windows version has been tested on GitHub’s Windows Server 2022 and 2025 machines, not yet on a home PC.
- The Linux .deb and AppImage were tested on GitHub’s Ubuntu machines (22.04 and 24.04 for the .deb, 24.04 for the AppImage). On Fedora, Debian 12 and Arch the AppImage was only checked to open and to squeeze one file. None of this was on a home PC yet.

## Build from source

You need Rust (the version in `rust-toolchain.toml`) and Node.

### Mac

You also need the Xcode command line tools.

```sh
npm install         # install dependencies
npm run dev         # run the app
npm run build       # build the .app
npm test            # run the tests
bash tools/dmg.sh   # universal DMG (needs both Rust macOS targets)
```

### Windows

You also need the Visual Studio build tools.

```sh
npm ci
npx tauri build --bundles nsis
```

### Linux

On Ubuntu, you also need these packages.

```sh
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev patchelf xdg-utils file libfuse2
npm ci
npx tauri build --bundles deb,appimage
```

## Credits and licence

- The engine is based on [Darkline](https://github.com/anomalyco/darkline) by Anomaly (MIT OR Apache-2.0).
- It includes jpegli by Google (BSD-3-Clause).
- Other third-party code is listed in [THIRD_PARTY.md](THIRD_PARTY.md).
- The AppImage carries system libraries (WebKitGTK, GTK and others) under their own licences, which are inside it.

Pulp is licensed under the GPL-3.0-or-later: see [LICENSE](LICENSE). You may use, change, share and sell it; whoever passes it on must give the source under the same licence.

Versions up to 0.3.0 were published under the MIT licence.
