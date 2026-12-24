// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! `cargo run --release -p pulp-core --example pulp-bench -- file.pdf target:2097152 ...`
//! Prints each mode's result and time; checks the source is unchanged and progress never falls.

use pulp_core::{CancelToken, Mode, Progress, TempRoot, compress};
use std::path::PathBuf;
use std::sync::Mutex;

fn main() {
    let mut args = std::env::args().skip(1);
    let source = PathBuf::from(args.next().expect("a PDF"));
    let original = std::fs::read(&source).expect("read the source");
    let temp = TempRoot::new().expect("temp folder");
    for (i, arg) in args.enumerate() {
        let mode = match arg.split_once(':') {
            Some(("target", n)) => Mode::Target { bytes: n.parse().expect("bytes") },
            _ => match arg.as_str() {
                "balanced" => Mode::Balanced,
                "smallest" => Mode::Smallest,
                _ => Mode::Lossless,
            },
        };
        let seen: Mutex<Vec<Progress>> = Mutex::default();
        // CANCEL_AT=0.5 cancels there and prints how long stopping took.
        let cancel_at: Option<f32> = std::env::var("CANCEL_AT").ok().and_then(|v| v.parse().ok());
        let cancel = CancelToken::new();
        let cancelled = Mutex::new(None);
        let observer = |p: Progress| {
            seen.lock().unwrap().push(p);
            if cancel_at.is_some_and(|at| p.fraction >= at) && !cancel.is_cancelled() {
                cancel.cancel();
                *cancelled.lock().unwrap() = Some(std::time::Instant::now());
            }
        };
        // CANCEL_MS=1500 cancels from another thread after that long, mid-work.
        if let Some(ms) = std::env::var("CANCEL_MS").ok().and_then(|v| v.parse().ok()) {
            let (c, start) = (cancel.clone(), std::time::Instant::now());
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                c.cancel();
                println!("cancel sent at {} ms", start.elapsed().as_millis());
            });
        }
        let started = std::time::Instant::now();
        let done = compress("bench", &source, mode, None, &temp.path().join(i.to_string()), &cancel, &observer);
        if let Some(at) = *cancelled.lock().unwrap() {
            println!("{arg}: stopped {} ms after cancel", at.elapsed().as_millis());
        }
        if std::env::var_os("CANCEL_MS").is_some() {
            println!("{arg}: returned at {} ms", started.elapsed().as_millis());
        }
        match done {
            Ok(mut r) => {
                r.output_path = None;
                let seen = seen.lock().unwrap();
                let monotonic = seen.windows(2).all(|w| w[0].fraction <= w[1].fraction);
                let attempts = seen.last().map_or(0, |p| p.attempt);
                println!("{arg}: in {} out {} dpi {:?} q {:?} text {:?} met {:?} images {} pages {} {} ms; {attempts} attempts, {} reports, monotonic {monotonic}", r.input_bytes, r.output_bytes, r.dpi, r.quality, r.text_dpi, r.target_met, r.images, r.pages, r.elapsed_ms, seen.len());
            }
            Err(e) => println!("{arg}: {e:?}"),
        }
    }
    assert!(std::fs::read(&source).expect("read again") == original, "the source changed");
    println!("source unchanged");
}
