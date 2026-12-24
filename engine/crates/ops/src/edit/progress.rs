// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! Pulp addition: progress reporting for `compress` (not in the upstream engine).
//!
//! # How [`Progress::fraction`] is computed
//!
//! A run is a series of *attempts* (one copy made and checked). A single level is one attempt; a
//! size target is up to nine (`compress::search`). Each attempt has a weight: an attempt that
//! re-encodes images weighs 1, the lossless rewrite 0.15. Then
//!
//! `fraction = (weight of finished attempts + current weight * part of it done)
//!             / (weight of finished + current + the most that can still follow)`
//!
//! The last term is an upper bound from the search's structure (the halving's remaining steps,
//! the three refinements), and it only ever shrinks, so the fraction never goes back. When a
//! search ends early it jumps forward to 1. Inside an attempt the parts are fixed shares: reading
//! the pages 0 to 8%, re-encoding images 8 to 88% (by the decoded size of the images done),
//! writing 88 to 95%, checking 95 to 100%. The write is one uninterruptible call, so the bar
//! holds still during it. It is a measure of work, not of time.

use std::sync::Mutex;

/// What the compressor is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    /// Opening the document and finding where its images are drawn.
    Reading,
    /// The lossless rewrite (all of an attempt that leaves images alone).
    Lossless,
    /// Re-encoding images, page by page.
    Images,
    /// Between attempts at a size target: choosing the next one.
    Searching,
    /// Writing a copy to disk.
    Writing,
    /// Opening the copy again to check it.
    Checking,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: Phase,
    /// Pages done in this phase (`Reading` and `Images`; else 0 of 0).
    pub done: usize,
    pub total: usize,
    /// The attempt under way, from 1.
    pub attempt: u32,
    /// The most attempts this run can still come to. It only falls.
    pub attempts_max: u32,
    /// The size of the best copy so far: the largest within the target, else the smallest made.
    pub best_bytes: Option<u64>,
    /// 0 to 1, never decreasing within a run.
    pub fraction: f32,
}

/// Called from the compressing threads, one call at a time.
pub type Observer<'a> = &'a (dyn Fn(Progress) + Sync);

pub(super) const LOSSLESS_WEIGHT: f64 = 0.15;

struct State {
    finished: f64,
    weight: f64,
    after: f64,
    within: f64,
    attempt: u32,
    attempts_after: u32,
    best: Option<u64>,
    last: f32,
    phase: Phase,
    done: usize,
    total: usize,
}

pub(super) struct Reporter<'a> {
    observer: Option<Observer<'a>>,
    state: Mutex<State>,
}

impl<'a> Reporter<'a> {
    pub(super) fn new(observer: Option<Observer<'a>>) -> Self {
        Reporter { observer, state: Mutex::new(State { finished: 0.0, weight: 0.0, after: 0.0, within: 0.0, attempt: 0, attempts_after: 0, best: None, last: 0.0, phase: Phase::Reading, done: 0, total: 0 }) }
    }

    fn update(&self, f: impl FnOnce(&mut State)) {
        let Some(observer) = self.observer else { return };
        // Held through the call, so reports arrive in order.
        let mut s = self.state.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut s);
        let all = s.finished + s.weight + s.after;
        let now = if all > 0.0 { ((s.finished + s.weight * s.within) / all) as f32 } else { 0.0 };
        s.last = now.clamp(s.last, 1.0);
        observer(Progress { phase: s.phase, done: s.done, total: s.total, attempt: s.attempt, attempts_max: s.attempt + s.attempts_after, best_bytes: s.best, fraction: s.last });
    }

    /// A new attempt of `weight`, with at most `attempts_after` more (image ones) after it.
    pub(super) fn attempt(&self, weight: f64, attempts_after: u32) {
        self.update(|s| {
            s.finished += s.weight;
            (s.weight, s.after, s.within) = (weight, attempts_after as f64, 0.0);
            (s.attempt, s.attempts_after) = (s.attempt + 1, attempts_after);
            (s.phase, s.done, s.total) = (Phase::Reading, 0, 0);
        });
    }

    /// `phase` at `within` (0 to 1) of the current attempt.
    pub(super) fn at(&self, phase: Phase, within: f64, done: usize, total: usize) {
        self.update(|s| {
            s.within = within.clamp(s.within, 1.0);
            (s.phase, s.done, s.total) = (phase, done, total);
        });
    }

    pub(super) fn searching(&self, best: u64) {
        self.update(|s| {
            s.within = 1.0;
            s.best = Some(best);
            (s.phase, s.done, s.total) = (Phase::Searching, 0, 0);
        });
    }

    pub(super) fn finish(&self, best: u64) {
        self.update(|s| {
            s.finished += s.weight;
            (s.weight, s.after, s.within, s.attempts_after) = (0.0, 0.0, 0.0, 0);
            s.best = Some(best);
            (s.phase, s.done, s.total) = (Phase::Checking, 0, 0);
        });
    }
}
