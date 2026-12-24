// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! One compression, as the engine's command line does it (darkline `apps/cli`, `compress_run`):
//! a copy in a durable temporary file, kept only when it is smaller.

use reader_core::{CancelToken, Error, ErrorKind};
use reader_ops::Bytes;
use reader_ops::edit::compress::{self, Failed, Level, Reduced, Targeted};
use reader_ops::edit::progress::Observer;
use reader_ops::edit::{self, EditDoc};
use reader_ops::inspect::Inspector;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// An error the window can act on. `code` is one of `passwordRequired`, `wrongPassword`,
/// `cancelled`, `invalid`, `io`, `noOutput`, `unknownJob`, `engine`.
#[derive(Clone, Debug, Serialize)]
pub struct Fault {
    pub code: &'static str,
    pub message: String,
}

impl Fault {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Fault { code, message: message.into() }
    }
    pub(crate) fn io(path: &Path, e: std::io::Error) -> Self {
        Fault::new("io", format!("{}: {e}", path.display()))
    }
    pub(crate) fn engine(e: Error, password_given: bool) -> Self {
        let code = match e.kind {
            ErrorKind::Encrypted if password_given => "wrongPassword",
            ErrorKind::Encrypted => "passwordRequired",
            ErrorKind::Cancelled => "cancelled",
            ErrorKind::Io => "io",
            ErrorKind::InvalidPdf => "invalid",
            _ => "engine",
        };
        Fault::new(code, e.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Mode {
    Target { bytes: u64 },
    Balanced,
    Smallest,
    Lossless,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub name: String,
    pub bytes: u64,
    /// None when a password is needed first.
    pub pages: Option<usize>,
    pub encrypted: bool,
    pub needs_password: bool,
    pub signed: bool,
    /// Whether most of the first pages are one picture each. None when not looked.
    pub looks_scanned: Option<bool>,
}

pub(crate) fn load(path: &Path, password: Option<&str>) -> Result<(Arc<Bytes>, EditDoc), Fault> {
    let bytes = Arc::new(Bytes::open(path).map_err(|e| Fault::engine(e, false))?);
    let doc = edit::open(bytes.clone(), password, Some(path)).map_err(|e| Fault::engine(e, password.is_some()))?;
    Ok((bytes, doc))
}

pub fn inspect(path: &Path, password: Option<&str>) -> Result<Info, Fault> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let size = std::fs::metadata(path).map_err(|e| Fault::io(path, e))?.len();
    let (bytes, doc) = match load(path, password) {
        Ok(v) => v,
        Err(f) if f.code == "passwordRequired" => return Ok(Info { name, bytes: size, pages: None, encrypted: true, needs_password: true, signed: false, looks_scanned: None }),
        Err(f) => return Err(f),
    };
    let pages = doc.page_count();
    Ok(Info { name, bytes: size, pages: Some(pages), encrypted: doc.source(0).trailer.encrypted, needs_password: false, signed: doc.signatures() > 0, looks_scanned: looks_scanned(path, bytes, password, pages) })
}

/// Up to five pages spread through the document: a scan has, on most, one or two pictures that
/// cover the page.
fn looks_scanned(path: &Path, bytes: Arc<Bytes>, password: Option<&str>, pages: usize) -> Option<bool> {
    let insp = Inspector::open(bytes, password).ok()?;
    let doc = reader_core::Document::open_with_password(path, password).ok()?;
    let n = pages.min(5);
    let none = Mutex::new(HashSet::new());
    let mut scans = 0;
    for i in 0..n {
        let page = i * pages / n;
        let found = insp.page_images(page, None, &none).ok()?;
        let size = doc.page_size(page).ok()?;
        let size = size.w as f64 * size.h as f64;
        let covering = found.placements.iter().any(|p| ((p.bbox[2] - p.bbox[0]).abs() * (p.bbox[3] - p.bbox[1]).abs()) as f64 >= 0.85 * size);
        scans += usize::from(covering && found.placements.len() <= 2);
    }
    Some(n > 0 && scans * 2 > n)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobResult {
    pub job_id: String,
    pub input_bytes: u64,
    /// The input's size when no smaller copy was kept.
    pub output_bytes: u64,
    pub smaller: bool,
    pub target_bytes: Option<u64>,
    pub target_met: Option<bool>,
    /// The resolution and JPEG quality images were saved at; none for lossless.
    pub dpi: Option<f32>,
    pub quality: Option<u8>,
    /// Set only when scanned text had to go below 300 dpi.
    pub text_dpi: Option<f32>,
    pub images: usize,
    pub pages: usize,
    /// Codes the window words in its own language: `signed`, `noGain`, `textDpi`, `targetNotMet`.
    pub warnings: Vec<&'static str>,
    /// The copy in the app's temporary folder; none when it wasn't smaller.
    pub output_path: Option<PathBuf>,
    pub elapsed_ms: u64,
}

/// Compress `source` into `dir` (which the job owns).
pub fn compress(job_id: &str, source: &Path, mode: Mode, password: Option<&str>, dir: &Path, cancel: &CancelToken, observer: Observer) -> Result<JobResult, Fault> {
    let started = std::time::Instant::now();
    if mode == (Mode::Target { bytes: 0 }) {
        return Err(Fault::new("invalid", "the target size is zero"));
    }
    let (_, doc) = load(source, password)?;
    std::fs::create_dir_all(dir).map_err(|e| Fault::io(dir, e))?;
    let out = dir.join("output.pdf");
    let tmp = reader_ops::pdf::durable::temp_beside(&out, "compress");
    let failed = |f: Failed| {
        let _ = std::fs::remove_file(&tmp);
        match f {
            Failed::Cancelled => Fault::new("cancelled", "cancelled"),
            f => Fault::engine(f.into(), password.is_some()),
        }
    };
    let (made, targeted) = match mode {
        Mode::Target { bytes } => {
            let t = compress::reduce_to_target_observed(&doc, bytes, false, &tmp, cancel, observer).map_err(failed)?;
            (t.reduced, Some(t))
        }
        mode => (compress::reduce_observed(&doc, level(mode), false, &tmp, cancel, observer).map_err(failed)?, None),
    };
    // A cancel during the last write still counts.
    if cancel.is_cancelled() {
        return Err(failed(Failed::Cancelled));
    }
    if made.smaller() {
        reader_ops::pdf::durable::replace(&tmp, &out).map_err(|e| Fault::io(&out, e))?;
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(compressed(job_id, &doc, mode, made, targeted, Some(out), started))
}

fn level(mode: Mode) -> Level {
    match mode {
        Mode::Balanced => Level::Balanced,
        Mode::Smallest => Level::Smallest,
        _ => Level::Lossless,
    }
}

/// What a finished run says about itself. `out` holds the copy; one that isn't smaller is no copy.
pub(crate) fn compressed(job_id: &str, doc: &EditDoc, mode: Mode, made: Reduced, targeted: Option<Targeted>, out: Option<PathBuf>, started: std::time::Instant) -> JobResult {
    let mut warnings = Vec::new();
    if doc.signatures() > 0 {
        warnings.push("signed");
    }
    let smaller = made.smaller();
    let dpi_quality = targeted.map_or(level(mode).images(), |t| t.rung).filter(|_| smaller);
    if !smaller {
        warnings.push("noGain");
    }
    let output = if smaller { made.after } else { made.before };
    let mut text_dpi = None;
    if let Some(t) = targeted {
        if let Some(m) = t.mask_dpi.filter(|_| smaller) {
            text_dpi = Some(m);
            warnings.push("textDpi");
        }
        if output > t.target_bytes {
            warnings.push("targetNotMet");
        }
    }
    JobResult {
        job_id: job_id.to_string(),
        input_bytes: made.before,
        output_bytes: output,
        smaller,
        target_bytes: targeted.map(|t| t.target_bytes),
        target_met: targeted.map(|t| output <= t.target_bytes),
        dpi: dpi_quality.map(|d| d.0),
        quality: dpi_quality.map(|d| d.1),
        text_dpi,
        images: if smaller { made.images } else { 0 },
        pages: doc.page_count(),
        warnings,
        output_path: out.filter(|_| smaller),
        elapsed_ms: started.elapsed().as_millis() as u64,
    }
}
