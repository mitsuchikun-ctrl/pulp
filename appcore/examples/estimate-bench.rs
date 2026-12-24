// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! `cargo run --release -p pulp-core --example estimate-bench -- file.pdf ...`
//! Each mode's estimate against the real result: size, error, range and time.

use pulp_core::{CancelToken, Mode, TempRoot, compress, estimate};
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    println!("| file | mode | estimate | range | actual | error | estimate ms | first figure ms |");
    println!("|---|---|---:|---:|---:|---:|---:|---:|");
    for file in std::env::args().skip(1).map(PathBuf::from) {
        let temp = TempRoot::new().expect("temp folder");
        let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let began = Instant::now();
        let mut first = None;
        let mut rows = Vec::new();
        let mut last = Instant::now();
        let e = estimate(&file, None, &temp.path().join("e"), &CancelToken::new(), &mut |_| {}, &mut |kind, f| {
            first.get_or_insert(began.elapsed().as_millis());
            rows.push((kind, f, last.elapsed().as_millis()));
            last = Instant::now();
        });
        if let Err(e) = e {
            println!("| {name} | {e:?} |");
            continue;
        }
        for (kind, f, ms) in rows {
            let mode = match kind {
                pulp_core::Kind::Lossless => Mode::Lossless,
                pulp_core::Kind::Balanced => Mode::Balanced,
                pulp_core::Kind::Smallest => Mode::Smallest,
                pulp_core::Kind::Floor => Mode::Target { bytes: 1 },
                pulp_core::Kind::ClearText => continue,
            };
            let r = compress("x", &file, mode, None, &temp.path().join("r"), &CancelToken::new(), &|_| {}).expect("a real run");
            let (e, a) = (f.bytes as f64, r.output_bytes as f64);
            let shown = if f.exact { "exact".to_string() } else { format!("{}-{}", f.low, f.high) };
            println!("| {name} | {kind:?} | {} | {shown} | {} | {:+.1}% | {ms} | {} |", f.bytes, r.output_bytes, (e / a - 1.0) * 100.0, first.unwrap_or(0));
        }
    }
}
