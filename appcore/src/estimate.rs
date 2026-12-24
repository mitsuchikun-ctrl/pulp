// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! What each mode would make of a file, worked out before anyone asks for it: one file at a time,
//! on few threads at low priority, and never while a real job is waiting or running.

use crate::job::{Fault, JobResult, Mode, compressed, load};
use reader_core::CancelToken;
use reader_ops::edit::compress::{self, Failed, LADDER, Level};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Instant, SystemTime};

/// Few enough to leave the window and a real job alone.
const THREADS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Lossless,
    Balanced,
    Smallest,
    /// The smallest a size target reaches with scanned text at its usual 300 dpi.
    ClearText,
    /// The smallest a size target reaches at all.
    Floor,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Figure {
    pub bytes: u64,
    /// Where the real size should lie; both `bytes` when exact.
    pub low: u64,
    pub high: u64,
    /// The copy was really made.
    pub exact: bool,
}

impl From<compress::Estimate> for Figure {
    fn from(e: compress::Estimate) -> Self {
        Figure { bytes: e.bytes, low: e.bytes.saturating_sub(e.spread), high: e.bytes + e.spread, exact: e.made.is_some() }
    }
}

/// `Kind`'s order of working: the quickest answers first.
const KINDS: [Kind; 5] = [Kind::Lossless, Kind::Smallest, Kind::Balanced, Kind::ClearText, Kind::Floor];

impl Kind {
    fn level(self) -> Level {
        let (max_dpi, quality) = LADDER[LADDER.len() - 1];
        match self {
            Kind::Lossless => Level::Lossless,
            Kind::Balanced => Level::Balanced,
            Kind::Smallest => Level::Smallest,
            Kind::ClearText | Kind::Floor => Level::Custom { max_dpi, quality },
        }
    }
    fn mode(self) -> Option<Mode> {
        match self {
            Kind::Lossless => Some(Mode::Lossless),
            Kind::Balanced => Some(Mode::Balanced),
            Kind::Smallest => Some(Mode::Smallest),
            _ => None,
        }
    }
}

/// Every kind's figure for `source`, each told to `found` as it comes. A mode that was really run
/// gives its result to `made`, with the copy in `dir`.
pub fn estimate(source: &Path, password: Option<&str>, dir: &Path, cancel: &CancelToken, made: &mut (dyn FnMut(JobResult) + Send), found: &mut (dyn FnMut(Kind, Figure) + Send)) -> Result<(), Fault> {
    estimate_kinds(&KINDS, &mut HashMap::new(), source, password, dir, cancel, made, found)
}

fn estimate_kinds(kinds: &[Kind], known: &mut HashMap<Kind, Figure>, source: &Path, password: Option<&str>, dir: &Path, cancel: &CancelToken, made: &mut (dyn FnMut(JobResult) + Send), found: &mut (dyn FnMut(Kind, Figure) + Send)) -> Result<(), Fault> {
    std::fs::create_dir_all(dir).map_err(|e| Fault::io(dir, e))?;
    reader_ops::in_background(THREADS, || {
        let (_, doc) = load(source, password)?;
        for &kind in kinds {
            let started = Instant::now();
            let out = dir.join(format!("{kind:?}.pdf"));
            let at = |level| {
                compress::estimate(&doc, level, &out, cancel).map_err(|f| match f {
                    Failed::Cancelled => Fault::new("cancelled", "cancelled"),
                    f => Fault::engine(f.into(), password.is_some()),
                })
            };
            let figure = if let Some(mode) = kind.mode() {
                let e = at(kind.level())?;
                if let Some(reduced) = e.made {
                    made(compressed("", &doc, mode, reduced, None, Some(out.clone()), started));
                }
                Figure::from(e)
            } else {
                // The steps the engine's own search takes when nothing finer fits (`search`): text
                // at 200 dpi, then 150, stopping at the first that gains nothing.
                let mut best = match known.get(&Kind::ClearText) {
                    Some(f) if kind == Kind::Floor => *f,
                    _ => at(Kind::ClearText.level())?.into(),
                };
                if kind == Kind::Floor {
                    let (max_dpi, quality) = LADDER[LADDER.len() - 1];
                    for mask_dpi in [200.0, 150.0] {
                        let f = Figure::from(at(Level::CustomText { max_dpi, quality, mask_dpi })?);
                        if f.bytes >= best.bytes {
                            break;
                        }
                        best = f;
                    }
                }
                let _ = std::fs::remove_file(&out);
                best
            };
            known.insert(kind, figure);
            found(kind, figure);
        }
        Ok(())
    })
}

#[derive(Clone, Debug, Deserialize)]
pub struct Wanted {
    /// The window's name for the file.
    pub id: String,
    pub path: PathBuf,
    pub password: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Estimated {
    pub id: String,
    pub figures: HashMap<Kind, Figure>,
    /// No more will come for this file.
    pub done: bool,
}

/// The file as it was when read: a changed one is a different file.
type Stamp = (u64, Option<SystemTime>);

fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.len(), m.modified().ok()))
}

struct Entry {
    wanted: Wanted,
    stamp: Option<Stamp>,
    figures: HashMap<Kind, Figure>,
    made: Vec<(Mode, JobResult)>,
    done: bool,
    dir: PathBuf,
}

#[derive(Default)]
struct State {
    files: Vec<Entry>,
    /// Real jobs waiting or running.
    held: bool,
    closed: bool,
    /// The folder of the file under way, and how to stop it.
    running: Option<(PathBuf, CancelToken)>,
    next_dir: u64,
}

pub(crate) struct Estimator {
    state: Mutex<State>,
    changed: Condvar,
    dir: PathBuf,
    tell: Box<dyn Fn(Estimated) + Send + Sync>,
}

impl Estimator {
    pub fn start(dir: PathBuf, tell: impl Fn(Estimated) + Send + Sync + 'static) -> Arc<Self> {
        let e = Arc::new(Estimator { state: Mutex::default(), changed: Condvar::new(), dir, tell: Box::new(tell) });
        let worker = e.clone();
        std::thread::spawn(move || worker.work());
        e
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The files the window shows now, in the order to look at them. One already looked at is
    /// kept; one no longer shown is dropped, stopped if it was under way, and its copies removed.
    pub fn want(&self, files: Vec<Wanted>) {
        let mut s = self.state();
        if s.closed {
            return;
        }
        let mut old = std::mem::take(&mut s.files);
        let mut known = Vec::new();
        for wanted in files {
            let now = stamp(&wanted.path);
            let same = old.iter().position(|e| e.wanted.path == wanted.path && e.wanted.password == wanted.password && e.stamp == now);
            let entry = match same {
                Some(i) => Entry { wanted, ..old.remove(i) },
                None => {
                    s.next_dir += 1;
                    let dir = self.dir.join(format!("estimate-{}", s.next_dir));
                    Entry { wanted, stamp: now, figures: HashMap::new(), made: Vec::new(), done: false, dir }
                }
            };
            if !entry.figures.is_empty() {
                known.push(entry.told());
            }
            s.files.push(entry);
        }
        // Go on with what is under way only if it is still the first to look at.
        if let Some((dir, c)) = &s.running
            && s.files.iter().find(|e| !e.done).is_none_or(|e| e.dir != *dir)
        {
            c.cancel();
        }
        for e in &old {
            let _ = std::fs::remove_dir_all(&e.dir);
        }
        drop(s);
        self.changed.notify_all();
        known.into_iter().for_each(&self.tell);
    }

    /// Stop at once, and stay stopped while `held`.
    pub fn hold(&self, held: bool) {
        let mut s = self.state();
        s.held = held;
        if held && let Some((_, c)) = &s.running {
            c.cancel();
        }
        self.changed.notify_all();
    }

    /// A copy already made of `source` at `mode`, if the file hasn't changed since.
    pub fn made(&self, source: &Path, password: Option<&str>, mode: Mode) -> Option<JobResult> {
        let s = self.state();
        let e = s.files.iter().find(|e| e.wanted.path == source && e.wanted.password.as_deref() == password && e.stamp.is_some() && e.stamp == stamp(source))?;
        e.made.iter().find(|m| m.0 == mode).map(|m| m.1.clone())
    }

    pub fn close(&self) {
        let mut s = self.state();
        s.closed = true;
        if let Some((_, c)) = &s.running {
            c.cancel();
        }
        self.changed.notify_all();
        drop(self.changed.wait_timeout_while(s, std::time::Duration::from_secs(3), |s| s.running.is_some()));
    }

    fn work(&self) {
        loop {
            let (wanted, dir, kinds, mut known, cancel) = {
                let mut s = self.state();
                loop {
                    if s.closed {
                        return;
                    }
                    if !s.held && let Some(e) = s.files.iter().find(|e| !e.done) {
                        let left: Vec<Kind> = KINDS.into_iter().filter(|k| !e.figures.contains_key(k)).collect();
                        let cancel = CancelToken::new();
                        let task = (e.wanted.clone(), e.dir.clone(), left, e.figures.clone(), cancel.clone());
                        s.running = Some((task.1.clone(), cancel));
                        break task;
                    }
                    s = self.changed.wait(s).unwrap_or_else(|p| p.into_inner());
                }
            };
            // Copies are recorded with their figure, under one lock, by the folder that is this
            // file's alone; a file dropped meanwhile has no entry and gets nothing.
            let latest: Mutex<Option<JobResult>> = Mutex::new(None);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                estimate_kinds(&kinds, &mut known, &wanted.path, wanted.password.as_deref(), &dir, &cancel, &mut |r| *latest.lock().unwrap_or_else(|p| p.into_inner()) = Some(r), &mut |kind, figure| {
                    let made = latest.lock().unwrap_or_else(|p| p.into_inner()).take();
                    self.update(&dir, |e| {
                        e.figures.insert(kind, figure);
                        if let (Some(mode), Some(r)) = (kind.mode(), made) {
                            e.made.push((mode, r));
                        }
                        e.done = e.figures.len() == KINDS.len();
                    });
                })
            }));
            let stopped = matches!(&result, Ok(Err(f)) if f.code == "cancelled");
            if !stopped && !matches!(result, Ok(Ok(()))) {
                // No figure is better than a wrong one: the window simply shows none.
                self.update(&dir, |e| e.done = true);
            }
            let mut s = self.state();
            s.running = None;
            if s.closed || !s.files.iter().any(|e| e.dir == dir) {
                let _ = std::fs::remove_dir_all(&dir);
            }
            drop(s);
            self.changed.notify_all();
        }
    }

    fn update(&self, dir: &Path, change: impl FnOnce(&mut Entry)) {
        let told = {
            let mut s = self.state();
            let Some(e) = s.files.iter_mut().find(|e| e.dir == dir) else { return };
            change(e);
            e.told()
        };
        (self.tell)(told);
    }
}

impl Entry {
    fn told(&self) -> Estimated {
        Estimated { id: self.wanted.id.clone(), figures: self.figures.clone(), done: self.done }
    }
}
