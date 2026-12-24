# Third-party code

## The compression engine (`engine/`)

Based on [Darkline](https://github.com/anomalyco/darkline) 1.2.0 (commit `9709f6dc`) by Anomaly,
licensed MIT OR Apache-2.0 (`engine/LICENSE-MIT`, `engine/LICENSE-APACHE`). Only `core`, `ops` and
`pdf3d` and the patched crates below were taken. Pulp as a whole is GPL-3.0-or-later (`LICENSE`,
`NOTICE`).

Pulp's own files, GPL-3.0-or-later:

- `ops/src/edit/`: `mrc.rs`, `readable.rs`, `drawn.rs`, `pale.rs`, `redink.rs`, `progress.rs`.
- `ops/src/pdf/`: `exact.rs`, `exact_tests.rs`, `jpeg_huffman.rs`, `tighten.rs`.
- The `jpegli` crate (see below).

Darkline's files that Pulp changed. Darkline's part stays MIT OR Apache-2.0; Pulp's changes to
them are GPL-3.0-or-later:

- `ops/src/edit/`: `compress.rs`, `greyscale.rs`, `mod.rs`, `ops.rs`.
- `ops/src/pdf/`: `bilevel.rs`, `doc.rs`, `mod.rs`, `predict.rs`.
- `ops/src/`: `lib.rs`, `util.rs`, `action/mod.rs`.
- The `Cargo.toml` of `core` and of `ops`.

Also: `ops/src/action/submit.rs` and the `ureq` dependency removed (the app is offline); `core` no
longer refers to the OCR crate; dev-dependencies and upstream tests left out.

## Inside the engine

| What | Where | Licence |
|---|---|---|
| jpegli, a Rust port of part of Google's jpegli | `engine/crates/jpegli` (`NOTICE`) | BSD-3-Clause (the original), GPL-3.0-or-later (the Rust port) |
| hayro-cmap, -font, -interpret, -jbig2, -jpeg2000, -syntax, patched (`engine/vendor/*.patch`) | `engine/vendor/` | MIT OR Apache-2.0 (in each folder) |
| zune-jpeg, patched | `engine/vendor/zune-jpeg` | MIT OR Apache-2.0 OR Zlib |
| Foxit standard fonts | `engine/vendor/hayro-font/assets` (`LICENSE_FOXIT`) | BSD-3-Clause style |
| ICC profiles | `engine/vendor/hayro-interpret/assets` (`CGATS_LICENSE.txt`) | see that folder |
| Liberation, Carlito and Caladea fonts | `engine/crates/ops/fonts` (`LICENSE-*.txt`) | SIL OFL 1.1 |

## In the Windows app and its installer

- Microsoft WebView2 loader, linked into `pulp.exe`: Microsoft Corporation, BSD-style licence.
- `nsis_tauri_utils`, a plugin in the installer: MIT OR Apache-2.0, used under MIT.
- NSIS, the installer's own code: zlib/libpng licence, with its bzip2 and LZMA modules under theirs.

## Packages

Other Rust crates (crates.io, versions in `Cargo.lock`) include Tauri (MIT OR Apache-2.0) and
objc2 (MIT). npm: `@tauri-apps/api`, `@tauri-apps/plugin-dialog`, `@tauri-apps/cli` (MIT OR
Apache-2.0), Vite (MIT), TypeScript (Apache-2.0).

`tools/licences.py` gathers these notices and the licence of every crate in the Mac and Windows
apps into `src-tauri/licences/`, which both carry with them (Acknowledgements in the menu).
Run it again after changing a dependency.
