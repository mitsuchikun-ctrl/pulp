// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! One heavy job at a time, in the order asked; the others wait.

use crate::estimate::{Estimated, Estimator, Wanted};
use crate::files::{TempRoot, save_as, save_beside};
use crate::job::{Fault, JobResult, Mode, compress};
use reader_core::CancelToken;
use reader_ops::edit::progress::{Phase, Progress};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum Event {
    Queued { job_id: String },
    Started { job_id: String },
    Progress { job_id: String, progress: Progress },
    Estimate { estimate: Estimated },
}

type Done = Box<dyn FnOnce(Result<JobResult, Fault>) + Send>;

struct Request {
    id: String,
    source: PathBuf,
    mode: Mode,
    password: Option<String>,
    dir: PathBuf,
    cancel: CancelToken,
    done: Done,
}

#[derive(Clone)]
struct Record {
    source: PathBuf,
    password: Option<String>,
    cancel: CancelToken,
    result: Option<JobResult>,
}

#[derive(Default)]
struct State {
    waiting: VecDeque<Request>,
    jobs: HashMap<String, Record>,
    running: bool,
    closed: bool,
    next_dir: u64,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    temp: TempRoot,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    estimator: Arc<Estimator>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }
}

#[derive(Clone)]
pub struct Queue(Arc<Shared>);

impl Queue {
    pub fn new(temp: TempRoot, events: impl Fn(Event) + Send + Sync + 'static) -> Self {
        let events: Arc<dyn Fn(Event) + Send + Sync> = Arc::new(events);
        let tell = events.clone();
        let estimator = Estimator::start(temp.path().to_path_buf(), move |estimate| tell(Event::Estimate { estimate }));
        let shared = Arc::new(Shared { state: Mutex::default(), changed: Condvar::new(), temp, events, estimator });
        let worker = shared.clone();
        std::thread::spawn(move || work(&worker));
        Queue(shared)
    }

    /// Ask for a job. `done` is called once, on whichever thread ends it.
    pub fn submit(&self, id: String, source: PathBuf, mode: Mode, password: Option<String>, done: impl FnOnce(Result<JobResult, Fault>) + Send + 'static) {
        let mut s = self.0.state();
        if s.closed || s.jobs.contains_key(&id) {
            drop(s);
            return done(Err(Fault::new("invalid", "that job id is taken, or the app is quitting")));
        }
        // Before the job can start: estimates never share the machine with it.
        self.0.estimator.hold(true);
        s.next_dir += 1;
        let dir = self.0.temp.path().join(s.next_dir.to_string());
        let cancel = CancelToken::new();
        s.jobs.insert(id.clone(), Record { source: source.clone(), password: password.clone(), cancel: cancel.clone(), result: None });
        // Before the worker can see it, so "queued" comes first.
        (self.0.events)(Event::Queued { job_id: id.clone() });
        s.waiting.push_back(Request { id, source, mode, password, dir, cancel, done: Box::new(done) });
        self.0.changed.notify_all();
    }

    /// Stop a job: a waiting one ends at once, the running one at its next check.
    pub fn cancel(&self, id: &str) {
        let removed = {
            let mut s = self.0.state();
            if let Some(job) = s.jobs.get(id).filter(|j| j.result.is_none()) {
                job.cancel.cancel();
            }
            let waiting = s.waiting.iter().position(|r| r.id == id).and_then(|i| s.waiting.remove(i));
            if waiting.is_some() {
                s.jobs.remove(id);
                if s.waiting.is_empty() && !s.running {
                    self.0.estimator.hold(false);
                }
            }
            waiting
        };
        if let Some(r) = removed {
            (r.done)(Err(Fault::new("cancelled", "cancelled")));
        }
    }

    /// Estimate every mode for `files`, in this order, while no job is waiting or running. Files
    /// from an earlier call that aren't here are forgotten.
    pub fn estimate(&self, files: Vec<Wanted>) {
        self.0.estimator.want(files);
    }

    fn record(&self, id: &str) -> Result<Record, Fault> {
        self.0.state().jobs.get(id).cloned().ok_or_else(|| Fault::new("unknownJob", format!("no job {id}")))
    }

    fn made(&self, id: &str) -> Result<(PathBuf, PathBuf), Fault> {
        let job = self.record(id)?;
        let made = job.result.and_then(|r| r.output_path).ok_or_else(|| Fault::new("noOutput", "this job has no smaller copy to save"))?;
        Ok((made, job.source))
    }

    /// The copy of job `id` if it has one, else its source, with the password to open either.
    pub fn document(&self, id: &str) -> Result<(PathBuf, Option<String>), Fault> {
        let job = self.record(id)?;
        Ok((job.result.and_then(|r| r.output_path).unwrap_or(job.source), job.password))
    }

    pub fn save(&self, id: &str, destination: &Path) -> Result<PathBuf, Fault> {
        let (made, _) = self.made(id)?;
        let sources: Vec<PathBuf> = self.0.state().jobs.values().map(|j| j.source.clone()).collect();
        save_as(&made, destination, &sources)
    }

    pub fn save_beside(&self, id: &str, word: &str) -> Result<PathBuf, Fault> {
        let (made, source) = self.made(id)?;
        save_beside(&made, &source, word)
    }

    /// Cancel everything, give the running job a moment to stop, and remove the temporary files.
    pub fn shutdown(&self) {
        let waiting: Vec<Request> = {
            let mut s = self.0.state();
            s.closed = true;
            s.jobs.values().for_each(|j| j.cancel.cancel());
            s.waiting.drain(..).collect()
        };
        for r in waiting {
            (r.done)(Err(Fault::new("cancelled", "cancelled")));
        }
        self.0.changed.notify_all();
        self.0.estimator.close();
        let s = self.0.state();
        drop(self.0.changed.wait_timeout_while(s, Duration::from_secs(3), |s| s.running));
        self.0.temp.remove();
    }
}

fn work(q: &Shared) {
    loop {
        let r = {
            let mut s = q.state();
            loop {
                if s.closed {
                    return;
                }
                if let Some(r) = s.waiting.pop_front() {
                    s.running = true;
                    break r;
                }
                s = q.changed.wait(s).unwrap_or_else(|p| p.into_inner());
            }
        };
        let result = if r.cancel.is_cancelled() { Err(Fault::new("cancelled", "cancelled")) } else { run(q, &r) };
        if result.is_err() {
            let _ = std::fs::remove_dir_all(&r.dir);
        }
        {
            let mut s = q.state();
            s.running = false;
            if s.waiting.is_empty() {
                q.estimator.hold(false);
            }
            match (&result, s.jobs.get_mut(&r.id)) {
                (Ok(ok), Some(job)) => job.result = Some(ok.clone()),
                // A failed job's id is free to try again (with a password, say).
                _ => {
                    s.jobs.remove(&r.id);
                }
            }
        }
        q.changed.notify_all();
        (r.done)(result);
    }
}

fn run(q: &Shared, r: &Request) -> Result<JobResult, Fault> {
    (q.events)(Event::Started { job_id: r.id.clone() });
    // The estimate may have made this very copy already.
    if let Some(done) = reuse(q, r) {
        return Ok(done);
    }
    let (id, events) = (&r.id, &q.events);
    // At most 30 reports a second, plus every change of phase or attempt and the last.
    let last: Mutex<Option<(Instant, Phase, u32)>> = Mutex::new(None);
    let observer = |p: Progress| {
        let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
        let skip = p.fraction < 1.0 && last.is_some_and(|(at, phase, attempt)| phase == p.phase && attempt == p.attempt && at.elapsed() < Duration::from_millis(33));
        if !skip {
            *last = Some((Instant::now(), p.phase, p.attempt));
            events(Event::Progress { job_id: id.clone(), progress: p });
        }
    };
    // The renderer and decoders stop a runaway page by panicking.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| compress(&r.id, &r.source, r.mode, r.password.as_deref(), &r.dir, &r.cancel, &observer)))
        .unwrap_or_else(|_| Err(Fault::new("engine", "the compressor failed on this file")))
}

fn reuse(q: &Shared, r: &Request) -> Option<JobResult> {
    let started = Instant::now();
    let mut done = q.estimator.made(&r.source, r.password.as_deref(), r.mode)?;
    if let Some(made) = &done.output_path {
        std::fs::create_dir_all(&r.dir).ok()?;
        let out = r.dir.join("output.pdf");
        // On APFS a copy shares the bytes, so it is instant.
        if std::fs::copy(made, &out).ok()? != done.output_bytes {
            return None;
        }
        done.output_path = Some(out);
    }
    (done.job_id, done.elapsed_ms) = (r.id.clone(), started.elapsed().as_millis() as u64);
    Some(done)
}
