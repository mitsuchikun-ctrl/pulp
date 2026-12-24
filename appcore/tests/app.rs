// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
use pulp_core::*;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};

/// Pages that are one noisy picture each, stored without compression, like a clumsy scan.
fn scan_pdf(pages: usize, w: u32, h: u32) -> Vec<u8> {
    let mut seed = 0x2545_f491u32;
    let mut objs: Vec<Vec<u8>> = vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(), Vec::new()];
    let mut kids = String::new();
    for _ in 0..pages {
        let px: Vec<u8> = (0..w * h)
            .map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let (x, y) = (i % w, i / w);
                let ink = y % 40 < 12 && x % 9 < 4 && x > 50 && x < w - 50;
                if ink { 20 } else { 215 + (seed % 32) as u8 }
            })
            .collect();
        let n = objs.len() + 1;
        let content = b"q 612 0 0 792 0 0 cm /Im Do Q";
        kids.push_str(&format!("{n} 0 R "));
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R /Resources << /XObject << /Im {} 0 R >> >> >>", n + 1, n + 2).into_bytes());
        objs.push([format!("<< /Length {} >>\nstream\n", content.len()).as_bytes(), content, b"\nendstream"].concat());
        let head = format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceGray /BitsPerComponent 8 /Length {} >>\nstream\n", px.len());
        objs.push([head.as_bytes(), &px, b"\nendstream"].concat());
    }
    objs[1] = format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>").into_bytes();
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let x = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f\r\n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n\r\n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

struct Case {
    dir: TempRoot,
    source: PathBuf,
    original: Vec<u8>,
}

fn case() -> Case {
    let dir = TempRoot::new().unwrap();
    let source = dir.path().join("report.pdf");
    let original = scan_pdf(6, 1275, 1650);
    std::fs::write(&source, &original).unwrap();
    Case { dir, source, original }
}

impl Case {
    fn run(&self, name: &str, mode: Mode) -> (JobResult, Vec<Progress>) {
        let seen = Mutex::new(Vec::new());
        let observer = |p| seen.lock().unwrap().push(p);
        let r = compress(name, &self.source, mode, None, &self.dir.path().join(name), &CancelToken::new(), &observer).unwrap();
        (r, seen.into_inner().unwrap())
    }
    fn unchanged(&self) {
        assert!(std::fs::read(&self.source).unwrap() == self.original, "the original changed");
    }
}

fn check_progress(seen: &[Progress]) {
    assert!(seen.len() > 3);
    for w in seen.windows(2) {
        assert!(w[0].fraction <= w[1].fraction, "fraction fell: {w:?}");
        assert!(w[0].attempt <= w[1].attempt);
        assert!(w[0].attempts_max >= w[1].attempts_max, "the bound grew: {w:?}");
        if w[0].phase == w[1].phase && w[0].attempt == w[1].attempt {
            assert!(w[0].done <= w[1].done);
        }
    }
    let last = seen.last().unwrap();
    assert_eq!(last.fraction, 1.0);
    assert!(last.attempt <= 9 && last.attempts_max == last.attempt);
    assert!(last.best_bytes.is_some());
}

#[test]
fn target_met_missed_and_progress_monotonic() {
    let c = case();
    let (lossless, seen) = c.run("lossless", Mode::Lossless);
    check_progress(&seen);
    assert!(lossless.smaller && lossless.dpi.is_none() && lossless.target_met.is_none());
    for level in [Mode::Balanced, Mode::Smallest] {
        let (r, seen) = c.run(if level == Mode::Balanced { "balanced" } else { "smallest" }, level);
        check_progress(&seen);
        assert!(r.smaller && r.dpi.is_some() && r.images == 6);
        assert!(seen.iter().any(|p| p.phase == Phase::Images && p.done == 6 && p.total == 6));
    }

    let target = lossless.output_bytes / 8;
    let (met, seen) = c.run("met", Mode::Target { bytes: target });
    check_progress(&seen);
    assert!(seen.iter().any(|p| p.phase == Phase::Searching));
    assert_eq!(met.target_met, Some(true), "{met:?}");
    assert!(met.output_bytes <= target);
    assert_eq!(std::fs::metadata(met.output_path.unwrap()).unwrap().len(), met.output_bytes);

    let (missed, seen) = c.run("missed", Mode::Target { bytes: 2000 });
    check_progress(&seen);
    assert_eq!(missed.target_met, Some(false));
    assert!(missed.output_bytes > 2000);
    assert!(missed.warnings.contains(&"targetNotMet"));
    c.unchanged();
}

#[test]
fn not_smaller_keeps_no_copy() {
    let c = case();
    let (first, _) = c.run("first", Mode::Lossless);
    let small = c.dir.path().join("small.pdf");
    std::fs::copy(first.output_path.unwrap(), &small).unwrap();
    let again = Case { dir: TempRoot::new().unwrap(), original: std::fs::read(&small).unwrap(), source: small };
    let (r, _) = again.run("again", Mode::Lossless);
    assert!(!r.smaller && r.output_path.is_none() && r.output_bytes == r.input_bytes, "{r:?}");
    again.unchanged();
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() { out.extend(files_under(&e.path())) } else { out.push(e.path()) }
    }
    out
}

#[test]
fn cancel_stops_and_leaves_nothing() {
    let c = case();
    for mode in [Mode::Smallest, Mode::Target { bytes: 100_000 }] {
        let cancel = CancelToken::new();
        let after = Mutex::new(0usize);
        let observer = |p: Progress| {
            if p.phase == Phase::Images {
                cancel.cancel();
                *after.lock().unwrap() += 1;
            }
        };
        let out = c.dir.path().join("cancelled");
        let e = compress("x", &c.source, mode, None, &out, &cancel, &observer).unwrap_err();
        assert_eq!(e.code, "cancelled");
        assert!(files_under(&out).is_empty(), "{:?}", files_under(&out));
    }
    c.unchanged();
}

#[test]
fn queue_runs_one_at_a_time_and_cancels_a_waiting_job() {
    let c = case();
    let events = Arc::new(Mutex::new(Vec::new()));
    let seen = events.clone();
    let temp = TempRoot::new().unwrap();
    let temp_path = temp.path().to_path_buf();
    let q = Queue::new(temp, move |e| seen.lock().unwrap().push(e));
    let (tx, rx) = mpsc::channel();
    for id in ["a", "b", "c"] {
        let tx = tx.clone();
        q.submit(id.into(), c.source.clone(), Mode::Smallest, None, move |r| tx.send((id, r)).unwrap());
    }
    q.cancel("b");
    let ended: std::collections::HashMap<_, _> = (0..3).map(|_| rx.recv().unwrap()).collect();
    assert!(ended["a"].is_ok() && ended["c"].is_ok());
    assert_eq!(ended["b"].as_ref().unwrap_err().code, "cancelled");
    let started: Vec<String> = events.lock().unwrap().iter().filter_map(|e| if let Event::Started { job_id } = e { Some(job_id.clone()) } else { None }).collect();
    assert_eq!(started, ["a", "c"]);
    // Every report of a comes before c starts: one at a time.
    let events = events.lock().unwrap();
    let c_start = events.iter().position(|e| matches!(e, Event::Started { job_id } if job_id == "c")).unwrap();
    assert!(!events[c_start..].iter().any(|e| matches!(e, Event::Progress { job_id, .. } if job_id == "a")));

    // Save beside and save as, through the queue.
    let beside = q.save_beside("a", "smaller").unwrap();
    assert_eq!(beside, c.source.with_file_name("report (smaller).pdf"));
    assert_eq!(q.save("a", &c.source).unwrap_err().code, "invalid");
    assert_eq!(q.save("b", &c.dir.path().join("b.pdf")).unwrap_err().code, "unknownJob");
    let chosen = q.save("a", &c.dir.path().join("chosen.pdf")).unwrap();
    assert_eq!(std::fs::read(chosen).unwrap(), std::fs::read(&beside).unwrap());
    let png = render_page(&q.document("a").unwrap().0, None, 0, 200).unwrap();
    assert_eq!(&png[1..4], b"PNG");
    q.shutdown();
    assert!(!temp_path.exists());
    c.unchanged();
}

#[test]
fn names_never_clash_and_the_original_is_never_written() {
    let c = case();
    let made = c.dir.path().join("made.pdf");
    std::fs::write(&made, b"made").unwrap();
    let taken = c.source.with_file_name("report (smaller).pdf");
    std::fs::write(&taken, b"someone else's").unwrap();
    let second = save_beside(&made, &c.source, "smaller").unwrap();
    let third = save_beside(&made, &c.source, "smaller").unwrap();
    assert_eq!(second, c.source.with_file_name("report (smaller 2).pdf"));
    assert_eq!(third, c.source.with_file_name("report (smaller 3).pdf"));
    assert_eq!(std::fs::read(&taken).unwrap(), b"someone else's");

    // By its own name, a hard link, a symlink (which needs a privilege on Windows) and another
    // case of the name.
    let hard = c.dir.path().join("hard.pdf");
    std::fs::hard_link(&c.source, &hard).unwrap();
    let mut names = vec![c.source.clone(), hard];
    #[cfg(unix)]
    {
        let soft = c.dir.path().join("soft.pdf");
        std::os::unix::fs::symlink(&c.source, &soft).unwrap();
        names.push(soft);
    }
    let upper = c.source.with_file_name("REPORT.PDF");
    if upper.exists() {
        names.push(upper);
    }
    for to in names {
        assert_eq!(save_as(&made, &to, std::slice::from_ref(&c.source)).unwrap_err().code, "invalid", "{to:?}");
    }
    c.unchanged();
}

#[test]
fn encrypted_needs_a_password_and_stays_encrypted() {
    use reader_ops::edit::{self, EncryptOptions, SaveMode, SaveOptions};
    let c = case();
    let locked = c.dir.path().join("locked.pdf");
    let doc = edit::open(Arc::new(reader_ops::Bytes::open(&c.source).unwrap()), None, None).unwrap();
    let encrypt = EncryptOptions { user_password: "test-pw".into(), owner_password: "test-pw".into(), print: true, print_high_quality: true, modify: true, copy: true, annotate: true, fill_forms: true, accessibility: true, assemble: true, encrypt_metadata: true };
    doc.save(&locked, false, &SaveOptions { mode: SaveMode::Rewrite, encrypt: Some(encrypt), ..Default::default() }).unwrap();

    let i = inspect(&locked, None).unwrap();
    assert!(i.needs_password && i.encrypted && i.pages.is_none());
    let run = |pw: Option<&str>, to: &str| compress(to, &locked, Mode::Smallest, pw, &c.dir.path().join(to), &CancelToken::new(), &|_| {});
    assert_eq!(run(None, "none").unwrap_err().code, "passwordRequired");
    assert_eq!(run(Some("nope"), "wrong").unwrap_err().code, "wrongPassword");
    let out = run(Some("test-pw"), "right").unwrap().output_path.unwrap();
    assert!(inspect(&out, None).unwrap().needs_password);
    assert!(!inspect(&out, Some("test-pw")).unwrap().needs_password);
    assert_eq!(&render_page(&out, Some("test-pw"), 0, 100).unwrap()[1..4], b"PNG");
}

#[test]
fn inspect_reports_a_scan() {
    let c = case();
    let i = inspect(&c.source, None).unwrap();
    assert_eq!((i.pages, i.encrypted, i.signed, i.looks_scanned), (Some(6), false, false, Some(true)));
    assert_eq!(i.bytes, c.original.len() as u64);
}

fn wanted(id: &str, path: &Path) -> Wanted {
    Wanted { id: id.into(), path: path.to_path_buf(), password: None }
}

/// A queue whose estimates are sent on; its temporary folder.
fn estimating() -> (Queue, mpsc::Receiver<Estimated>, PathBuf) {
    let temp = TempRoot::new().unwrap();
    let path = temp.path().to_path_buf();
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let q = Queue::new(temp, move |e| {
        if let Event::Estimate { estimate } = e {
            let _ = tx.lock().unwrap().send(estimate);
        }
    });
    (q, rx, path)
}

const LONG: std::time::Duration = std::time::Duration::from_secs(60);

fn finished(rx: &mpsc::Receiver<Estimated>, id: &str) -> Estimated {
    loop {
        let e = rx.recv_timeout(LONG).expect("the estimate ends");
        if e.done && e.id == id {
            return e;
        }
    }
}

#[test]
fn a_small_file_is_really_run_and_the_copy_is_reused() {
    let c = case();
    let (q, rx, temp) = estimating();
    q.estimate(vec![wanted("f", &c.source)]);
    let e = finished(&rx, "f");
    let run = |mode: Mode, id: &str| {
        let (tx, done) = mpsc::channel();
        q.submit(id.into(), c.source.clone(), mode, None, move |r| tx.send(r).unwrap());
        done.recv_timeout(LONG).unwrap().unwrap()
    };
    for (kind, mode) in [(Kind::Lossless, Mode::Lossless), (Kind::Balanced, Mode::Balanced), (Kind::Smallest, Mode::Smallest)] {
        let f = e.figures[&kind];
        assert!(f.exact && f.low == f.bytes && f.high == f.bytes, "{kind:?} {f:?}");
        let reused = run(mode, &format!("{kind:?}"));
        let (fresh, _) = c.run(&format!("fresh-{kind:?}"), mode);
        assert_eq!((f.bytes, reused.output_bytes), (fresh.output_bytes, fresh.output_bytes));
        assert_eq!((&reused.job_id, reused.dpi, reused.quality, reused.images, reused.pages), (&format!("{kind:?}"), fresh.dpi, fresh.quality, fresh.images, fresh.pages));
        let copy = reused.output_path.unwrap();
        let page = |p: &Path| render_page(p, None, 5, 300).unwrap();
        assert!(page(&copy) == page(&fresh.output_path.unwrap()), "{kind:?}: not the same copy");
        assert!(!copy.to_string_lossy().contains("estimate-"), "a job's copy is its own");
    }
    // The floor is what an unreachable target ends at.
    let (floor, _) = c.run("floor", Mode::Target { bytes: 2000 });
    assert_eq!(e.figures[&Kind::Floor].bytes, floor.output_bytes);

    // A file no longer shown leaves nothing; a finished job's copies stay.
    q.estimate(Vec::new());
    assert!(!files_under(&temp).iter().any(|f| f.to_string_lossy().contains("estimate-")));
    assert!(q.document("Lossless").unwrap().0.exists());
    q.shutdown();
    assert!(!temp.exists());
    c.unchanged();
}

#[test]
fn a_changed_file_is_never_answered_with_an_old_copy() {
    let c = case();
    let (q, rx, _) = estimating();
    q.estimate(vec![wanted("f", &c.source)]);
    finished(&rx, "f");
    std::fs::write(&c.source, scan_pdf(2, 1275, 1650)).unwrap();
    let (tx, done) = mpsc::channel();
    q.submit("j".into(), c.source.clone(), Mode::Smallest, None, move |r| tx.send(r).unwrap());
    assert_eq!(done.recv_timeout(LONG).unwrap().unwrap().pages, 2);
    q.shutdown();
}

/// Big enough that estimating takes seconds on the estimate's few threads.
fn big_case() -> Case {
    let dir = TempRoot::new().unwrap();
    let source = dir.path().join("big.pdf");
    let original = scan_pdf(40, 1700, 2200);
    std::fs::write(&source, &original).unwrap();
    Case { dir, source, original }
}

#[test]
fn a_big_file_is_sampled_and_the_estimate_is_close() {
    let c = big_case();
    let mut figures = std::collections::HashMap::new();
    let dir = c.dir.path().join("e");
    estimate(&c.source, None, &dir, &CancelToken::new(), &mut |_| {}, &mut |k, f| {
        figures.insert(k, f);
    })
    .unwrap();
    for (kind, mode) in [(Kind::Balanced, Mode::Balanced), (Kind::Smallest, Mode::Smallest), (Kind::Floor, Mode::Target { bytes: 2000 })] {
        let f: Figure = figures[&kind];
        let (r, _) = c.run(&format!("{kind:?}"), mode);
        let off = f.bytes as f64 / r.output_bytes as f64 - 1.0;
        assert!(!f.exact && f.low < f.bytes && f.bytes < f.high, "{kind:?} {f:?}");
        assert!(off.abs() < 0.1, "{kind:?}: {f:?} against {}", r.output_bytes);
    }
    assert!(files_under(&dir).iter().all(|f| f.ends_with("Lossless.pdf")), "{:?}", files_under(&dir));
    c.unchanged();
}

#[test]
fn an_estimate_stops_at_once_for_a_job_a_new_file_and_quitting() {
    let c = big_case();
    let small = case();
    let (q, rx, temp) = estimating();
    // Under way: the first figure is in, the slow ones are not.
    q.estimate(vec![wanted("big", &c.source)]);
    assert!(!rx.recv_timeout(LONG).unwrap().done);

    // A job starts without waiting, and no figure comes while it is waiting or running.
    let start = std::time::Instant::now();
    let (tx, done) = mpsc::channel();
    q.submit("j".into(), small.source.clone(), Mode::Lossless, None, move |r| tx.send(r).unwrap());
    done.recv_timeout(LONG).unwrap().unwrap();
    let took = start.elapsed();
    assert!(took < std::time::Duration::from_secs(2), "the job took {took:?}");

    // It goes on after the job, keeping what it had.
    let next = rx.recv_timeout(LONG).unwrap();
    assert!(next.figures.contains_key(&Kind::Lossless));

    // Another file: nothing more is said of the first.
    q.estimate(vec![wanted("small", &small.source)]);
    let e = finished(&rx, "small");
    assert_eq!(e.figures.len(), 5);
    assert!(rx.try_iter().all(|e| e.id == "small"));

    q.estimate(vec![wanted("big", &c.source)]);
    let _ = rx.recv_timeout(LONG).unwrap();
    let start = std::time::Instant::now();
    q.shutdown();
    assert!(start.elapsed() < std::time::Duration::from_secs(2), "quitting took {:?}", start.elapsed());
    assert!(!temp.exists());
    c.unchanged();
}

#[test]
fn a_locked_file_gives_no_figures_until_its_password_comes() {
    let (q, rx, _) = estimating();
    let c = case();
    let bad = c.dir.path().join("bad.pdf");
    std::fs::write(&bad, b"%PDF-1.7 nothing here").unwrap();
    q.estimate(vec![wanted("bad", &bad), wanted("good", &c.source)]);
    assert!(finished(&rx, "bad").figures.is_empty());
    assert_eq!(finished(&rx, "good").figures.len(), 5);
    q.shutdown();
}

#[test]
fn a_copy_takes_the_windows_word_and_a_long_name_still_fits() {
    let dir = std::env::temp_dir().join(format!("pulp-words-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let made = dir.join("made.pdf");
    std::fs::write(&made, b"copy").unwrap();
    let report = dir.join("report.pdf");
    let first = save_beside(&made, &report, "уменьшенный").unwrap();
    let second = save_beside(&made, &report, "уменьшенный").unwrap();
    assert_eq!(first, dir.join("report (уменьшенный).pdf"));
    assert_eq!(second, dir.join("report (уменьшенный 2).pdf"));
    // 83 three-byte letters: with the word there is room for fewer.
    let long = dir.join(format!("{}.pdf", "ก".repeat(83)));
    let saved = save_beside(&made, &long, "уменьшенный").unwrap();
    assert!(saved.file_name().unwrap().len() <= 255 && saved.exists());
    // Never a path, and nothing Windows refuses in a name.
    assert_eq!(save_beside(&made, &report, "../x").unwrap(), dir.join("report (smaller).pdf"));
    assert_eq!(save_beside(&made, &report, "a?b").unwrap(), dir.join("report (smaller 2).pdf"));
    assert_eq!(save_beside(&made, &report, "a\\b").unwrap(), dir.join("report (smaller 3).pdf"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_folders_of_processes_that_are_gone_are_removed() {
    let base = TempRoot::new().unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap()).arg("--list").stdout(std::process::Stdio::null()).spawn().unwrap();
    child.wait().unwrap();
    let dead = base.path().join(format!("pulp-tmp-{}-0", child.id()));
    let live = base.path().join(format!("pulp-tmp-{}-999", std::process::id()));
    std::fs::create_dir(&dead).unwrap();
    std::fs::create_dir(&live).unwrap();
    let _new = TempRoot::within(base.path()).unwrap();
    assert!(!dead.exists() && live.exists());
}
