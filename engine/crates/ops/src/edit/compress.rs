//! Compression beyond the lossless rewrite (`options`): images drawn above a resolution, stored
//! without lossy compression, or saved as JPEG at a much finer quality, re-encoded as JPEG.
//! Shared by the CLI's `compress --images` and the app.
//! Reduce File Size (the desktop, the phones, the agent tools) is `reduce`: a level, a checked copy;
//! `reduce_to_target`, the finest copy that fits a size.

use super::progress::{LOSSLESS_WEIGHT, Observer, Phase, Reporter};
use super::{EditDoc, Op, ReplaceImage};
use crate::inspect::{ExtractMode, Inspector, PixelData};
use crate::pdf::{CompressOptions, Data, Obj, Ref, SaveMode, SaveOptions};
use crate::util::{Bytes, par_map};
use reader_core::{CancelToken, Document, Error, ErrorKind, Result};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// How a compressed copy is written: a rewrite with object streams, identical streams merged
/// and every Flate stream recompressed at level 9, JPEGs wrapped in Flate where that pays and
/// black-and-white soft masks stored at one bit (pdf/tighten.rs). Lossless.
pub fn options() -> SaveOptions {
    SaveOptions { mode: SaveMode::Rewrite, object_streams: Some(true), compress: Some(CompressOptions { dedupe: true, recompress: true, level: 9 }), ..Default::default() }
}

/// Reduce File Size's levels: the three the apps offer (`ALL`, in their order), and the CLI's own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Level {
    /// The lossless rewrite (`options`): every page looks exactly the same.
    #[default]
    Lossless,
    /// Also images finer than 150 dpi scaled down, and saved as JPEG at quality 75 (as are JPEGs
    /// saved finer than quality 80).
    Balanced,
    /// Also images finer than 72 dpi scaled down, and saved as JPEG at quality 60 (as are JPEGs
    /// saved finer than quality 65).
    Smallest,
    /// Also images finer than `max_dpi` scaled down, and saved as JPEG at `quality` (1-100), as
    /// are JPEGs saved finer than `quality` + `JPEG_MARGIN`: the CLI's `compress --images
    /// --max-dpi --quality`. Not offered in the apps.
    Custom { max_dpi: f32, quality: u8 },
    /// `Custom` with the scanned pages' text mask at `mask_dpi` at most (never above 300), not at
    /// the 300 dpi every other level keeps: only a size target that can't otherwise be met uses it.
    CustomText { max_dpi: f32, quality: u8, mask_dpi: f32 },
}

/// The (resolution, JPEG quality) points a search for a target size steps down, finest first,
/// from above Balanced (150 dpi, 75) to Smallest (72 dpi, 60). At each resolution the quality
/// drops to 65 before the resolution does, because the fine print depends on the resolution and
/// hardly on the quality: over the 25 of 53 corpus files the lossy levels change, the share of the
/// smallest text's words OCR reads back at 200% zoom is 0.935 at 150 dpi q75, 0.932 at q65 (2.3%
/// smaller, SSIM 0.9900 against 0.9910) and 0.934 at q60, but 0.92 at 120 dpi, 0.88 at 100 and
/// 0.84-0.85 at 72 whatever the quality. Spending bytes on resolution rather than quality looks
/// better too: 150 dpi at q60 is 0.632 of Lossless at SSIM 0.9896, 100 dpi at q95 0.659 at 0.9864.
/// Mean sizes against Lossless, in order: 0.709, 0.694, 0.647, 0.632, 0.563, 0.549, 0.529, 0.463,
/// 0.444, 0.437. Below 65 a step buys under 2% (0.8% at 150 dpi), so only the last one goes there.
///
/// The last two rungs, 60 dpi at 55 and 50 dpi at 50, are below what a photograph or a plain
/// scanned page can read at, and are reached only when a target needs them: a page that is a scan
/// (mrc.rs) keeps its text as a 300 dpi mask at those rungs (200 and 150 dpi only as a last resort, see `search`) and loses only the paper's detail, and
/// a copy that still doesn't fit is reported as not fitting (`Targeted::met`) rather than made
/// smaller yet. Before them the ladder stopped at 72 dpi, so a target under what that rung gave
/// was never met however far above 0 bytes it was.
pub const LADDER: &[(f32, u8)] = &[(200.0, 75), (200.0, 65), (150.0, 75), (150.0, 65), (120.0, 75), (120.0, 65), (100.0, 65), (72.0, 75), (72.0, 65), (72.0, 60), (60.0, 55), (50.0, 50)];

impl Level {
    /// The resolution a scanned page's text mask is kept at, at most: 300 dpi but in `CustomText`.
    pub fn mask_dpi(self) -> f32 {
        match self {
            Level::CustomText { mask_dpi, .. } => mask_dpi.min(super::mrc::MASK_DPI),
            _ => super::mrc::MASK_DPI,
        }
    }

    pub const ALL: [Level; 3] = [Level::Lossless, Level::Balanced, Level::Smallest];

    /// The resolution images are scaled down to and the JPEG quality they're saved at; none when
    /// images are left as they are.
    pub fn images(self) -> Option<(f32, u8)> {
        match self {
            Level::Lossless => None,
            Level::Balanced => Some((150.0, 75)),
            Level::Smallest => Some((72.0, 60)),
            Level::Custom { max_dpi, quality } | Level::CustomText { max_dpi, quality, .. } => Some((max_dpi, quality)),
        }
    }

    /// Its name in the agent tools' arguments.
    pub fn name(self) -> &'static str {
        match self {
            Level::Lossless => "lossless",
            Level::Balanced => "balanced",
            Level::Smallest => "smallest",
            Level::Custom { .. } | Level::CustomText { .. } => "custom",
        }
    }

    /// One of `ALL` by its name (not Custom).
    pub fn from_name(name: &str) -> Option<Level> {
        Level::ALL.into_iter().find(|l| l.name() == name)
    }
}

/// A reduced copy, written and checked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reduced {
    /// The file's size now, in bytes: the file the document was read from (opened, or last
    /// saved: a save starts the document again from the file), as Finder or Files shows it.
    /// Unsaved edits aren't in it; they are in `after`.
    pub before: u64,
    /// The copy's size, in bytes.
    pub after: u64,
    /// How many images were replaced.
    pub images: usize,
}

impl Reduced {
    /// Whether the copy is smaller than the file: when it isn't, there's nothing worth saving.
    pub fn smaller(&self) -> bool {
        self.after < self.before
    }

    /// How much smaller, in percent of `before` (negative when larger).
    pub fn percent_smaller(&self) -> f64 {
        100.0 - self.after as f64 * 100.0 / self.before.max(1) as f64
    }
}

/// Why there's no reduced copy.
#[derive(Debug)]
pub enum Failed {
    /// Compressing or writing it failed (an encrypted document's copy that wouldn't be
    /// encrypted is refused here).
    Write(Error),
    /// The copy was written but doesn't open.
    DoesntOpen(Error),
    /// The copy opens with `got` pages, not the document's `want`.
    PageCount { got: usize, want: usize },
    /// Cancelled (`reduce`'s `cancel`): nothing was left at `to`.
    Cancelled,
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Failed::Write(e) => write!(f, "{e}"),
            Failed::DoesntOpen(e) => write!(f, "the result doesn't open ({e})"),
            Failed::PageCount { got, want } => write!(f, "the result has {got} pages, not {want}"),
            Failed::Cancelled => write!(f, "cancelled"),
        }
    }
}

impl From<Failed> for Error {
    fn from(f: Failed) -> Error {
        match f {
            Failed::Write(e) => e,
            Failed::Cancelled => Error::new(ErrorKind::Cancelled, "cancelled"),
            f => Error::new(ErrorKind::InvalidPdf, f.to_string()),
        }
    }
}

/// `doc` (its unsaved edits with it; `doc` itself doesn't change) reduced at `level` and written
/// whole to `to`, kept encrypted as it is, then opened again and checked: every page there, and
/// still encrypted when it was. Images are read with the password `doc` was opened with.
///
/// `cancel` is checked before each batch of pages the image step reads (at most 256 pages for
/// where images are drawn, then at most 8 decoded at a time), before the write, and before the
/// check: `Failed::Cancelled`, nothing left at `to`. The write itself can't be interrupted
/// (`EditDoc::save` has no cancel; mostly I/O, seconds at most for a big file).
pub fn reduce(doc: &EditDoc, level: Level, to: &Path, cancel: &CancelToken) -> std::result::Result<Reduced, Failed> {
    reduce_with_options(doc, level, false, to, cancel)
}

/// `reduce` with optional Fast Web View linearization.
pub fn reduce_with_options(doc: &EditDoc, level: Level, linearize: bool, to: &Path, cancel: &CancelToken) -> std::result::Result<Reduced, Failed> {
    reduce_reported(doc, level, linearize, to, cancel, &Reporter::new(None))
}

/// Pulp addition: `reduce_with_options`, telling `observer` how far it is (`progress`).
pub fn reduce_observed(doc: &EditDoc, level: Level, linearize: bool, to: &Path, cancel: &CancelToken, observer: Observer) -> std::result::Result<Reduced, Failed> {
    let rep = Reporter::new(Some(observer));
    rep.attempt(1.0, 0);
    let r = reduce_reported(doc, level, linearize, to, cancel, &rep)?;
    rep.finish(r.after);
    Ok(r)
}

fn reduce_reported(doc: &EditDoc, level: Level, linearize: bool, to: &Path, cancel: &CancelToken, rep: &Reporter) -> std::result::Result<Reduced, Failed> {
    let lossless = level.images().is_none();
    if lossless {
        rep.at(Phase::Lossless, 0.0, 0, 0);
    }
    let (copy, images, mut o) = prepare(doc, level, cancel, rep)?;
    o.linearize = linearize;
    rep.at(if lossless { Phase::Lossless } else { Phase::Writing }, if lossless { 0.05 } else { 0.88 }, 0, 0);
    let r = copy.save(to, false, &o).map_err(Failed::Write)?;
    rep.at(Phase::Checking, if lossless { 0.85 } else { 0.95 }, 0, 0);
    let checked = cancelled(cancel).and_then(|_| check(doc, Document::open_with_password(to, doc.source(0).password())));
    if checked.is_err() {
        let _ = std::fs::remove_file(to);
    }
    checked.map(|_| Reduced { before: before(doc), after: r.bytes, images })
}

/// `reduce` into memory, for a build with no files (the browser's); `cancel` as there.
pub fn reduce_to_bytes(doc: &EditDoc, level: Level, cancel: &CancelToken) -> std::result::Result<(Vec<u8>, Reduced), Failed> {
    reduce_to_bytes_with_options(doc, level, false, cancel)
}

/// `reduce_to_bytes` with optional Fast Web View linearization.
pub fn reduce_to_bytes_with_options(doc: &EditDoc, level: Level, linearize: bool, cancel: &CancelToken) -> std::result::Result<(Vec<u8>, Reduced), Failed> {
    let (copy, images, mut o) = prepare(doc, level, cancel, &Reporter::new(None))?;
    o.linearize = linearize;
    let mut out = Vec::new();
    copy.save_to(&mut out, &o).map_err(Failed::Write)?;
    cancelled(cancel)?;
    check(doc, Document::from_bytes(out.clone(), doc.source(0).password()))?;
    let after = out.len() as u64;
    Ok((out, Reduced { before: before(doc), after, images }))
}

/// Pulp addition: what `level` would make of a document, without necessarily making it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    /// The copy's expected size.
    pub bytes: u64,
    /// Two standard errors either way, from the sample's own scatter. 0 when `made`.
    pub spread: u64,
    /// Set when every image was encoded, so this is the real copy and it is at `to`.
    pub made: Option<Reduced>,
}

/// Pulp addition: the size `reduce` would reach. When the images to re-encode cost at most
/// `SAMPLE_ALL` to decode, this is `reduce`, and the copy is left at `to`. Otherwise only some
/// pages' images are encoded (`sample`), and nothing is written to disk but the spill file: the
/// copy goes to a counter, holding the sampled images as they came out and a stub for each of the
/// others, so fonts, page contents, shared streams and the file's own structure are measured, not
/// guessed. The stubs' real sizes are then predicted from the sampled pages of the same kind.
pub fn estimate(doc: &EditDoc, level: Level, to: &Path, cancel: &CancelToken) -> std::result::Result<Estimate, Failed> {
    let mut sample = Sample::default();
    let rep = Reporter::new(None);
    let (copy, images, o) = prepare_sampled(doc, level, cancel, &rep, Some(&mut sample))?;
    if sample.partial {
        let mut out = Counter(0);
        copy.save_to(&mut out, &o).map_err(Failed::Write)?;
        cancelled(cancel)?;
        return Ok(Estimate { bytes: out.0 + sample.rest.round().max(0.0) as u64, spread: sample.spread.max(out.0 as f64 * 0.02 + sample.rest.max(0.0) * 0.02).round() as u64, made: None });
    }
    let r = copy.save(to, false, &o).map_err(Failed::Write)?;
    let checked = cancelled(cancel).and_then(|_| check(doc, Document::open_with_password(to, doc.source(0).password())));
    if checked.is_err() {
        let _ = std::fs::remove_file(to);
    }
    checked?;
    Ok(Estimate { bytes: r.bytes, spread: 0, made: Some(Reduced { before: before(doc), after: r.bytes, images }) })
}

/// Counts what is written to it.
struct Counter(u64);

impl std::io::Write for Counter {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0 += b.len() as u64;
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What `recompress_reported` found when it encoded only some of the images.
#[derive(Default)]
struct Sample {
    /// Whether any image was left out.
    partial: bool,
    /// The predicted size of those left out, together.
    rest: f64,
    spread: f64,
}

/// Decoding cost (`decode_cost`) up to which an estimate encodes everything: about a dozen
/// 300 dpi letter pages.
const SAMPLE_ALL: u64 = 700 << 20;
/// How long an estimate goes on adding pages to narrow its spread.
const SAMPLE_TIME: std::time::Duration = std::time::Duration::from_millis(2500);

/// The pages of one kind (the same treatment of the same sort of picture), in page order, and
/// what encoding some of them gave.
struct Stratum {
    /// (page, bytes its images hold now)
    pages: Vec<(usize, f64)>,
    /// Which of `pages` to take next: an order that stays evenly spread however far it goes.
    order: Vec<usize>,
    taken: usize,
    /// The pages taken: bytes before, bytes after, and each new stream (what it holds, its length).
    seen: Vec<(f64, f64, Vec<(u64, usize)>)>,
}

impl Stratum {
    fn new(pages: Vec<(usize, f64)>) -> Self {
        // Bit-reversed counting (van der Corput): halves, then quarters, and so on. Offset by half
        // a step so a cover page doesn't stand for the rest.
        let n = pages.len();
        let mut order = Vec::with_capacity(n);
        let mut used = vec![false; n];
        let mut i = 1u32;
        while order.len() < n {
            let at = (i.reverse_bits() as u64 * n as u64) >> 32;
            i += 1;
            if !std::mem::replace(&mut used[at as usize], true) {
                order.push(at as usize);
            }
        }
        Stratum { pages, order, taken: 0, seen: Vec::new() }
    }
    fn next(&mut self, n: usize) -> Vec<usize> {
        let end = (self.taken + n).min(self.order.len());
        let out = self.order[self.taken..end].iter().map(|&i| self.pages[i].0).collect();
        self.taken = end;
        out
    }
    /// (bytes the pages not taken will come to, variance of that)
    /// `times` counts each new stream over every page taken: one made more than once is written once
    /// (`dedupe`: blank backs, a repeated form), and is in the copy already, so it costs the other
    /// pages nothing.
    fn predict(&self, times: &HashMap<u64, usize>) -> (f64, f64) {
        let after = |s: &(f64, f64, Vec<(u64, usize)>)| s.1 - s.2.iter().filter(|(h, _)| times.get(h).is_some_and(|&n| n > 1)).map(|m| m.1 as f64).sum::<f64>();
        let (all, n) = (self.pages.len() as f64, self.seen.len() as f64);
        let left = self.pages.iter().map(|p| p.1).sum::<f64>() - self.seen.iter().map(|s| s.0).sum::<f64>();
        if self.seen.len() == self.pages.len() {
            return (0.0, 0.0);
        }
        let (x, y) = self.seen.iter().fold((0.0, 0.0), |a, s| (a.0 + s.0, a.1 + after(s)));
        let ratio = if x > 0.0 { y / x } else { 1.0 };
        let var = if n < 2.0 { (left * 0.5).powi(2) } else { self.seen.iter().map(|s| (after(s) - ratio * s.0).powi(2)).sum::<f64>() / (n - 1.0) * all * all * (1.0 - n / all) / n };
        (left * ratio, var)
    }
}

fn before(doc: &EditDoc) -> u64 {
    doc.source(0).data().len() as u64
}

/// A copy reduced to fit a size (`reduce_to_target`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Targeted {
    pub reduced: Reduced,
    /// The size asked for, in bytes.
    pub target_bytes: u64,
    /// Whether the copy is no larger than `target_bytes`. When it isn't, the copy is the smallest
    /// readable one: `LADDER`'s last rung, or Lossless when that rung was no smaller.
    pub met: bool,
    /// The `(max_dpi, quality)` rung that produced this copy, or `None` for Lossless.
    pub rung: Option<(f32, u8)>,
    /// The scanned pages' text resolution when it had to be lowered (200 or 150 dpi) to get as
    /// near the target as possible; `None` when text kept the usual 300 dpi (or the scan's own).
    pub mask_dpi: Option<f32>,
}

/// `doc` reduced as finely as fits in `max_bytes`, written whole to `to` as `reduce` writes it
/// (kept encrypted, opened again and checked): Lossless when it fits, else the finest rung of
/// `LADDER` that does, else the smallest readable copy, with `met` false. Never below `LADDER`'s
/// last rung, whose fine print is still legible. Each copy tried is a `reduce` beside `to`, at
/// most two on disk at once; the one kept is renamed to `to`, the others removed.
///
/// `cancel` as `reduce`'s, and between copies: `Failed::Cancelled`, nothing left at `to` or beside it.
pub fn reduce_to_target(doc: &EditDoc, max_bytes: u64, to: &Path, cancel: &CancelToken) -> std::result::Result<Targeted, Failed> {
    reduce_to_target_with_options(doc, max_bytes, false, to, cancel)
}

/// `reduce_to_target` with optional Fast Web View linearization.
pub fn reduce_to_target_with_options(doc: &EditDoc, max_bytes: u64, linearize: bool, to: &Path, cancel: &CancelToken) -> std::result::Result<Targeted, Failed> {
    reduce_to_target_reported(doc, max_bytes, linearize, to, cancel, &Reporter::new(None))
}

/// Pulp addition: `reduce_to_target_with_options`, telling `observer` how far it is.
pub fn reduce_to_target_observed(doc: &EditDoc, max_bytes: u64, linearize: bool, to: &Path, cancel: &CancelToken, observer: Observer) -> std::result::Result<Targeted, Failed> {
    let rep = Reporter::new(Some(observer));
    let t = reduce_to_target_reported(doc, max_bytes, linearize, to, cancel, &rep)?;
    rep.finish(t.reduced.after);
    Ok(t)
}

fn reduce_to_target_reported(doc: &EditDoc, max_bytes: u64, linearize: bool, to: &Path, cancel: &CancelToken, rep: &Reporter) -> std::result::Result<Targeted, Failed> {
    let (kept, t) = search(max_bytes, cancel, rep, |level| {
        let trial = Trial(Some(crate::pdf::durable::temp_beside(to, "target")));
        let r = reduce_reported(doc, level, linearize, trial.path(), cancel, rep)?;
        Ok((trial, r))
    })?;
    cancelled(cancel)?;
    kept.persist(to)?;
    Ok(t)
}

/// `reduce_to_target` into memory, for a build with no files (the browser's); `cancel` as there.
pub fn reduce_to_target_bytes(doc: &EditDoc, max_bytes: u64, cancel: &CancelToken) -> std::result::Result<(Vec<u8>, Targeted), Failed> {
    reduce_to_target_bytes_with_options(doc, max_bytes, false, cancel)
}

/// `reduce_to_target_bytes` with optional Fast Web View linearization.
pub fn reduce_to_target_bytes_with_options(doc: &EditDoc, max_bytes: u64, linearize: bool, cancel: &CancelToken) -> std::result::Result<(Vec<u8>, Targeted), Failed> {
    search(max_bytes, cancel, &Reporter::new(None), |level| reduce_to_bytes_with_options(doc, level, linearize, cancel))
}

/// The search behind `reduce_to_target`: `make` makes a copy at a level, and a copy that loses is
/// dropped as soon as it does (a file removed, memory freed), so at most two are held.
///
/// It aims 1% under `max_bytes`, so that a copy made to fit a 2 MiB upload limit isn't a few bytes
/// off it however the limit is counted (2 MiB aims at 2,076,181 bytes), and `met` is against
/// `max_bytes` itself. Lossless first: kept when it fits, a single copy. Then the last rung: when
/// it's no smaller than Lossless (no image it would change, a page of text), Lossless is kept;
/// when it doesn't fit even `max_bytes`, it's the answer. Otherwise the finest rung that fits, by
/// halving `LADDER` (sizes fall down it): four copies more at most, not nine; then three between that rung
/// and the one above it. When only
/// `max_bytes` fits, not the aim, the finest rung under `max_bytes`, Lossless too.
fn search<T>(max_bytes: u64, cancel: &CancelToken, rep: &Reporter, mut make: impl FnMut(Level) -> std::result::Result<(T, Reduced), Failed>) -> std::result::Result<(T, Targeted), Failed> {
    let aim = max_bytes - max_bytes / 100;
    // Pulp: `after` is the most attempts that can follow this one (for progress).
    let mut run = |rung: Option<(f32, u8)>, after: u32| {
        cancelled(cancel)?;
        rep.attempt(if rung.is_some() { 1.0 } else { LOSSLESS_WEIGHT }, after);
        make(rung.map_or(Level::Lossless, |(max_dpi, quality)| Level::Custom { max_dpi, quality }))
    };
    let done = |(copy, reduced): (T, Reduced), rung| Ok((copy, Targeted { reduced, target_bytes: max_bytes, met: reduced.after <= max_bytes, rung, mask_dpi: None }));
    let last = LADDER.len() - 1;
    // The halving's steps over `n` candidates, at most.
    let steps = |n: usize| usize::BITS - (n.max(1) - 1).leading_zeros();
    let lossless = run(None, 1 + steps(LADDER.len()) + 3)?;
    if lossless.1.after <= aim {
        return done(lossless, None);
    }
    rep.searching(lossless.1.after);
    let smallest = run(Some(LADDER[last]), steps(LADDER.len()) + 3)?;
    rep.searching(smallest.1.after);
    if smallest.1.after >= lossless.1.after {
        return done(lossless, None);
    }
    let goal = if smallest.1.after <= aim { aim } else { max_bytes };
    if lossless.1.after <= goal {
        return done(lossless, None);
    }
    if smallest.1.after > goal {
        // Last resort: the text mask of a scanned page below 300 dpi, at the lowest rung, 200 and
        // then 150 dpi, never lower. A step that changes nothing (no scan, or one under that
        // resolution) ends it, and what doesn't fit is the smallest copy made.
        let (mut best, mut mask) = (smallest, None);
        for m in [200.0f32, 150.0] {
            let (max_dpi, quality) = LADDER[last];
            cancelled(cancel)?;
            rep.attempt(1.0, u32::from(m > 150.0));
            let trial = make(Level::CustomText { max_dpi, quality, mask_dpi: m })?;
            if trial.1.after >= best.1.after {
                break;
            }
            (best, mask) = (trial, Some(m));
            rep.searching(best.1.after);
            if best.1.after <= max_bytes {
                break;
            }
        }
        let (copy, mut t) = done(best, Some(LADDER[last]))?;
        t.mask_dpi = mask;
        return Ok((copy, t));
    }
    drop(lossless);
    // `at`: the finest rung known to fit; every rung above `lo` is known not to.
    let (mut best, mut at, mut lo) = (smallest, last, 0);
    while lo < at {
        let mid = (lo + at) / 2;
        let trial = run(Some(LADDER[mid]), steps(at - lo + 1) - 1 + 3)?;
        if trial.1.after <= goal {
            (best, at) = (trial, mid);
        } else {
            lo = mid + 1;
        }
        rep.searching(best.1.after);
    }
    // The rungs are coarse (a step is up to a fifth of the size): between the finest rung that fits
    // and the one above it, which doesn't, three more copies halve the gap, each a resolution and
    // a quality between the two. The finest copy that measured under the goal is kept, so what
    // is written is always one that was measured to fit.
    let mut rung = LADDER[at];
    if at > 0 {
        let (fits, fails) = (LADDER[at], LADDER[at - 1]);
        let (mut good, mut bad) = (0.0f32, 1.0f32);
        for i in 0..3u32 {
            let t = (good + bad) / 2.0;
            let r = (fits.0 + (fails.0 - fits.0) * t, (fits.1 as f32 + (fails.1 as f32 - fits.1 as f32) * t).round() as u8);
            let trial = run(Some(r), 2 - i)?;
            if trial.1.after <= goal {
                (best, rung, good) = (trial, r, t);
            } else {
                bad = t;
            }
            rep.searching(best.1.after);
        }
    }
    done(best, Some(rung))
}

/// A copy `reduce_to_target` is trying, beside where it goes: removed when dropped, unless put
/// in place.
struct Trial(Option<std::path::PathBuf>);

impl Trial {
    fn path(&self) -> &Path {
        self.0.as_deref().expect("a trial not yet put in place")
    }

    fn persist(mut self, to: &Path) -> std::result::Result<(), Failed> {
        let from = self.0.take().expect("a trial put in place once");
        crate::pdf::durable::replace(&from, to).map_err(|e| {
            let _ = std::fs::remove_file(&from);
            Failed::Write(Error::new(ErrorKind::Io, format!("{}: {e}", to.display())))
        })
    }
}

impl Drop for Trial {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// A size as people write an upload limit, in bytes: a number, whole or not, and a unit, in
/// binary multiples as file managers count them (`2M`, `2 MB` and `2MiB` are 2,097,152 bytes):
/// B (or none), K, M or G, with or without B or iB after, in any case. Not zero, and at least a byte.
pub fn parse_target_size(s: &str) -> std::result::Result<u64, String> {
    let bad = |why: &str| format!("`{s}` isn't a size{why}: a number and a unit, B, K, M or G (2M, 500K, 1.5MB)");
    let t = s.trim();
    let (num, unit) = t.split_at(t.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(t.len()));
    let k: u64 = match unit.trim().to_ascii_lowercase().as_str() {
        "" | "b" => 1,
        "k" | "kb" | "kib" => 1 << 10,
        "m" | "mb" | "mib" => 1 << 20,
        "g" | "gb" | "gib" => 1 << 30,
        _ => return Err(bad("")),
    };
    let bytes = if num.contains('.') {
        let n: f64 = num.parse().map_err(|_| bad(""))?;
        let b = (n * k as f64).round();
        // 2^64: the first whole number of bytes a u64 doesn't hold.
        if b >= 18_446_744_073_709_551_616.0 {
            return Err(bad(" (too big)"));
        }
        b as u64
    } else {
        num.parse::<u64>().map_err(|e| if *e.kind() == std::num::IntErrorKind::PosOverflow { bad(" (too big)") } else { bad("") })?.checked_mul(k).ok_or_else(|| bad(" (too big)"))?
    };
    if bytes == 0 {
        return Err(bad(" (it's nothing)"));
    }
    Ok(bytes)
}
/// A copy of `doc` with its images recompressed for `level`, how many were, and how to save it.
fn prepare(doc: &EditDoc, level: Level, cancel: &CancelToken, rep: &Reporter) -> std::result::Result<(EditDoc, usize, SaveOptions), Failed> {
    prepare_sampled(doc, level, cancel, rep, None)
}

fn prepare_sampled(doc: &EditDoc, level: Level, cancel: &CancelToken, rep: &Reporter, sample: Option<&mut Sample>) -> std::result::Result<(EditDoc, usize, SaveOptions), Failed> {
    let mut copy = doc.clone();
    // First, so an image a page's resources no longer draw is gone before any re-encoding and
    // collected by the rewrite: every level writes the copy whole.
    super::page_images::prune_all_pages_xobjects(&mut copy);
    // Page thumbnails: pictures of pages a reader draws itself, in every page's dictionary.
    for i in 0..copy.page_count() {
        if let Ok(pid) = copy.page(i)
            && let Some(mut pd) = copy.get_dict(pid)
            && pd.has(b"Thumb")
        {
            pd.remove(b"Thumb");
            copy.set(pid, Obj::Dict(pd));
        }
    }
    // Masks that hide nothing go at every level, and their pictures count as unmasked.
    let opaque: HashSet<String> = crate::pdf::tighten::drop_opaque_masks(&mut copy).into_iter().filter(|r| r.src == 0).map(|r| format!("{} {}", r.num, r.gn)).collect();
    let mut images = 0;
    if let Some((dpi, quality)) = level.images() {
        let bytes = copy.source(0).bytes.clone();
        let insp = Inspector::open(bytes.clone(), doc.source(0).password()).map_err(Failed::Write)?;
        images = recompress_reported(&insp, &bytes, &mut copy, dpi, quality, level.mask_dpi(), 0, &opaque, cancel, rep, sample).map_err(|e| if e.kind == ErrorKind::Cancelled { Failed::Cancelled } else { Failed::Write(e) })?.0;
    }
    cancelled(cancel)?;
    let mut o = options();
    o.encrypt = crate::pdf::crypt::kept(copy.source(0)).map_err(Failed::Write)?;
    Ok((copy, images, o))
}

fn cancelled(cancel: &CancelToken) -> std::result::Result<(), Failed> {
    if cancel.is_cancelled() { Err(Failed::Cancelled) } else { Ok(()) }
}

fn check(doc: &EditDoc, written: Result<Document>) -> std::result::Result<(), Failed> {
    let d = written.map_err(Failed::DoesntOpen)?;
    if d.page_count() != doc.page_count() {
        return Err(Failed::PageCount { got: d.page_count(), want: doc.page_count() });
    }
    if doc.source(0).trailer.encrypted && !d.is_encrypted() {
        return Err(Failed::Write(Error::new(ErrorKind::Unsupported, "the copy wouldn't be encrypted as the document is")));
    }
    // A video or a sound is an annotation and its stream: a copy that lost one, or changed its
    // clip, is refused rather than handed to a person who would see a page missing its player.
    // One /Annots walk each side; nothing is decoded.
    if let Some(pdf) = d.engine_pdf() {
        let after = Inspector::from_engine(pdf).media_digest();
        let before = before_media_digest(doc).map_err(Failed::Write)?;
        if before != after {
            return Err(Failed::Write(Error::new(ErrorKind::Unsupported, "the copy's media annotations differ from the document's")));
        }
    }
    Ok(())
}

/// Media digest of `doc` as currently edited (including unsaved page or annotation changes),
/// avoiding a false mismatch against the unmodified source file.
fn before_media_digest(doc: &EditDoc) -> Result<u64> {
    if !doc.has_overlay() && doc.source_count() > 0 {
        return Ok(Inspector::from_engine(doc.source(0).pdf.clone()).media_digest());
    }
    if doc.source_count() > 0
        && let Ok(overlay) = doc.overlay()
        && let Ok(view) = doc.engine_document(0).and_then(|base| base.with_overlay(overlay))
        && let Some(pdf) = view.engine_pdf()
    {
        return Ok(Inspector::from_engine(pdf).media_digest());
    }
    let bytes = Arc::new(Bytes::Owned(doc.to_bytes(&SaveOptions { new_file: true, ..Default::default() })?));
    let pw = (doc.source_count() > 0).then(|| doc.source(0).password()).flatten();
    Ok(Inspector::open(bytes, pw)?.media_digest())
}

/// Downsample `channels`-sample pixels by a box filter to `nw` x `nh`.
///
/// A box filter is an average over the source pixels a destination pixel covers, which is the
/// right filter for scaling down by the factors a level asks for (300 dpi to 150 or 72 is two to
/// four times). Sharper kernels were measured against it over eight scanned and photographed
/// files at both lossy levels: Catmull-Rom and Lanczos-2 cost 1.3% more bytes and 2.8 times the
/// time for 0.0009 of SSIM, and for 0.4% more of the smallest text read back by OCR, a difference
/// whose sign changes from file to file. A triangle filter, done separably in integers, costs the
/// same processor time and memory over the whole 53-file corpus, but takes only 0.7% off what
/// Balanced writes and nothing off Smallest, for SSIM 0.0004 lower: blurring a little more is
/// another point on the size-against-likeness curve the quality already sets, not a better one.
pub(super) fn downsample(data: &[u8], w: u32, h: u32, ch: usize, nw: u32, nh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (nw * nh) as usize * ch];
    for y in 0..nh {
        let (sy0, sy1) = ((y as u64 * h as u64 / nh as u64) as u32, (((y + 1) as u64 * h as u64).div_ceil(nh as u64) as u32).min(h).max(1));
        for x in 0..nw {
            let (sx0, sx1) = ((x as u64 * w as u64 / nw as u64) as u32, (((x + 1) as u64 * w as u64).div_ceil(nw as u64) as u32).min(w).max(1));
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            for sy in sy0..sy1.max(sy0 + 1) {
                for sx in sx0..sx1.max(sx0 + 1) {
                    let i = ((sy.min(h - 1) * w + sx.min(w - 1)) as usize) * ch;
                    for c in 0..ch {
                        acc[c] += data[i + c] as u32;
                    }
                    n += 1;
                }
            }
            let o = ((y * nw + x) as usize) * ch;
            for c in 0..ch {
                out[o + c] = (acc[c] / n.max(1)) as u8;
            }
        }
    }
    out
}

/// Re-encode images drawn above `max_dpi`, stored without lossy compression, or saved as JPEG
/// finer than `quality` by more than `JPEG_MARGIN` (at their size), as an operation.
/// Pixels are decoded one batch of pages at a time and the JPEGs go to a spill file, so memory
/// stays bounded however many images the document has. Returns (images replaced, bytes saved).
/// `cancel` is checked before each batch of pages: an `ErrorKind::Cancelled` error, `doc` unchanged.
pub fn recompress_images(insp: &Inspector, bytes: &Bytes, doc: &mut EditDoc, max_dpi: f32, quality: u8, threads: usize, cancel: &CancelToken) -> Result<(usize, i64)> {
    recompress_images_with_mask(insp, bytes, doc, max_dpi, quality, super::mrc::MASK_DPI, threads, cancel)
}

/// [`recompress_images`] with the text mask of a scanned page at `mask_dpi` at most (300 at most).
#[allow(clippy::too_many_arguments)]
pub fn recompress_images_with_mask(insp: &Inspector, bytes: &Bytes, doc: &mut EditDoc, max_dpi: f32, quality: u8, mask_dpi: f32, threads: usize, cancel: &CancelToken) -> Result<(usize, i64)> {
    recompress_reported(insp, bytes, doc, max_dpi, quality, mask_dpi, threads, &HashSet::new(), cancel, &Reporter::new(None), None)
}

#[allow(clippy::too_many_arguments)]
fn recompress_reported(insp: &Inspector, bytes: &Bytes, doc: &mut EditDoc, max_dpi: f32, quality: u8, mask_dpi: f32, threads: usize, opaque: &HashSet<String>, cancel: &CancelToken, rep: &Reporter, sample: Option<&mut Sample>) -> Result<(usize, i64)> {
    let stop = || if cancel.is_cancelled() { Err(Error::new(ErrorKind::Cancelled, "cancelled")) } else { Ok(()) };
    let pages: Vec<usize> = (0..insp.page_count()).collect();
    // Pass 1: placements, for the resolution each image is drawn at.
    let none = Mutex::new(HashSet::new());
    let mut dpi: HashMap<String, f32> = HashMap::new();
    let mut infos = HashMap::new();
    // The page each image is first drawn on: pass 2 decodes it there and skips it after, so that
    // is the page whose batch has to make room for it.
    let mut first: HashMap<String, usize> = HashMap::new();
    // What each page draws (image, where, resolution), for the pages that are one scanned picture.
    let mut drawn: HashMap<usize, Vec<(String, [f32; 4])>> = HashMap::new();
    let mut on_pages: HashMap<String, HashSet<usize>> = HashMap::new();
    // Held while reporting, so the page count never goes back.
    let read = Mutex::new(0usize);
    let total = pages.len();
    rep.at(Phase::Reading, 0.0, 0, total);
    let place = |p: usize| {
        stop()?;
        let r = insp.page_images(p, None, &none);
        let mut n = read.lock().unwrap();
        *n += 1;
        rep.at(Phase::Reading, 0.08 * *n as f64 / total.max(1) as f64, *n, total);
        r
    };
    for chunk in pages.chunks(256) {
        stop()?;
        for (&page, r) in chunk.iter().zip(par_map(chunk, threads, |&p| place(p))) {
            let r = r?;
            for pl in r.placements {
                drawn.entry(page).or_default().push((pl.image.clone(), pl.bbox));
                on_pages.entry(pl.image.clone()).or_default().insert(page);
                let d = dpi.entry(pl.image.clone()).or_insert(0.0);
                *d = d.max(pl.dpi[0].max(pl.dpi[1]));
                first.entry(pl.image).or_insert(page);
            }
            for i in r.images {
                infos.insert(i.id.clone(), i);
            }
        }
        bytes.release_all();
    }
    let as_ref = |id: &str| id.split_once(' ').and_then(|(n, g)| Some(Ref { src: 0, num: n.parse().ok()?, gn: g.parse().ok()? }));
    // Pages that are one scanned picture and nothing else: made into text mask, ink colours and
    // paper (mrc.rs), whatever the picture's resolution. image id -> page.
    let mut mrc: HashMap<String, usize> = HashMap::new();
    // Pages that already are layers, as a scanner writes them: a picture, then a picture cut by
    // a mask over it. bg image id -> (fg image id, page, the mask's object).
    let mut layered_pages: HashMap<String, (String, usize, Ref)> = HashMap::new();
    if super::mrc::enabled() {
        let plain_image = |id: &String| {
            let Some(i) = infos.get(id) else { return false };
            let pixels_ok = i.color_space.as_deref().is_none_or(|c| c.starts_with("Device") || c.starts_with("ICCBased") || c.starts_with("Cal"));
            !(i.inline || i.stencil || i.masked && !opaque.contains(id)) && i.bits_per_component.is_none_or(|b| b == 8) && i.width.min(i.height) >= 256 && pixels_ok && on_pages.get(id).is_some_and(|p| p.len() == 1) && dpi.get(id).is_some_and(|&d| d >= 100.0)
        };
        for (&page, list) in &drawn {
            match list.as_slice() {
                [(id, bbox)] => {
                    if plain_image(id) && as_ref(id).is_some_and(|r| super::mrc::is_scan_page(doc, page, &[(r, *bbox)])) {
                        mrc.insert(id.clone(), page);
                    }
                }
                [(bg, bbox_bg), (fg, bbox_fg)] => {
                    let Some(fi) = infos.get(fg) else { continue };
                    let (Some(bgr), Some(fgr)) = (as_ref(bg), as_ref(fg)) else { continue };
                    // The foreground's mask: an explicit stencil mask object (and no soft mask).
                    let fd = doc.get_dict(fgr);
                    let mask = fd.as_ref().filter(|d| d.get(b"SMask").is_none()).and_then(|d| match d.get(b"Mask") {
                        Some(Obj::Ref(m)) => Some(*m),
                        _ => None,
                    });
                    let mask_ok = mask.and_then(|m| doc.get_dict(m)).is_some_and(|m| matches!(m.get(b"ImageMask"), Some(Obj::Bool(true))));
                    let fg_ok = fi.masked && !(fi.inline || fi.stencil) && fi.bits_per_component.is_none_or(|b| b == 8) && on_pages.get(fg).is_some_and(|p| p.len() == 1) && dpi.get(fg).is_some_and(|&d| d >= 100.0);
                    if let (true, true, Some(m)) = (plain_image(bg) && fg_ok, mask_ok, mask)
                        && super::mrc::is_scan_page(doc, page, &[(bgr, *bbox_bg), (fgr, *bbox_fg)])
                    {
                        layered_pages.insert(bg.clone(), (fg.clone(), page, m));
                    }
                }
                _ => {}
            }
        }
    }
    let layered_fg: HashSet<String> = layered_pages.values().map(|(f, _, _)| f.clone()).collect();
    // Pulp: scans too coarse to be made into layers (under 100 dpi), where scaling down can cost
    // the print.
    let coarse_scans: HashSet<String> = drawn
        .iter()
        .filter(|_| max_dpi < 100.0)
        .filter_map(|(&page, list)| match list.as_slice() {
            [(id, bbox)] if !mrc.contains_key(id) && as_ref(id).is_some_and(|r| super::mrc::is_scan_page(doc, page, &[(r, *bbox)])) => Some(id.clone()),
            _ => None,
        })
        .collect();
    // JPEGs coarse enough already but saved finer than `quality`: saved again at their size.
    let finer: HashSet<&str> = infos
        .iter()
        .filter(|(id, i)| (i.filters == ["DCTDecode"] || i.filters == ["FlateDecode", "DCTDecode"]) && dpi.get(*id).is_some_and(|&d| d <= max_dpi * 1.1))
        .filter(|(id, i)| {
            let raw = as_ref(id).and_then(|r| match doc.get(r) {
                Some(Obj::Stream(s)) => doc.stream_raw(&s.data).and_then(|d| {
                    if i.filters.len() == 1 {
                        return jpeg_quality(&d);
                    }
                    // The header, out of its Flate wrapping.
                    let mut head = Vec::new();
                    std::io::Read::read_to_end(&mut std::io::Read::take(flate2::read::ZlibDecoder::new(&d[..]), 1 << 20), &mut head).ok()?;
                    jpeg_quality(&head)
                }),
                _ => None,
            });
            raw.is_some_and(|q| q as u32 > quality as u32 + JPEG_MARGIN)
        })
        .map(|(id, _)| id.as_str())
        .collect();
    let target = |id: &str| -> Option<f32> {
        let i = infos.get(id)?;
        if i.inline || i.stencil || i.width.max(i.height) < 64 || i.bits_per_component.is_some_and(|b| b != 8) && !i.filters.iter().any(|f| f == "JPXDecode") {
            return None;
        }
        let d = *dpi.get(id)?;
        if mrc.contains_key(id) || layered_pages.contains_key(id) || layered_fg.contains(id) {
            return Some(d);
        }
        let lossy = i.filters.iter().any(|f| f == "DCTDecode" || f == "JPXDecode");
        if d > max_dpi * 1.1 || !lossy || finer.contains(id) { Some(d) } else { None }
    };
    // A colour key (/Mask as an array: pixels of those colours aren't drawn) doesn't survive JPEG's
    // loss, and dropped, what it hid is drawn: such an image stays as it is.
    let keyed = |id: &str| {
        as_ref(id).and_then(|r| doc.get_dict(r)).and_then(|d| d.get(b"Mask").map(|m| doc.resolve(m).as_array().is_some())).unwrap_or(false)
    };
    let wanted: HashSet<String> = infos.keys().filter(|id| target(id).is_some() && !keyed(id)).cloned().collect();
    if wanted.is_empty() {
        return Ok((0, 0));
    }
    // Pass 2: decode only those, a batch of pages at a time; JPEGs go to the spill file.
    let skip = Mutex::new(infos.keys().filter(|id| !wanted.contains(*id)).cloned().collect::<HashSet<_>>());
    let mut spill = Spill::new()?;
    let mut placed: Vec<(Ref, u32, u32, bool, u64, usize, i64)> = Vec::new();
    let mut off = 0u64;
    let mut saved_layers = 0i64;
    // (page, picture, foreground object, background size and spill slice, foreground's, mask's)
    type Slices = (usize, Ref, Option<Ref>, u32, u32, bool, usize, usize, u32, u32, bool, usize, usize, Option<(u32, u32, bool, usize, usize)>);
    let mut layer_offsets: Vec<Slices> = Vec::new();
    // (image, width, height, gray, JPEG bytes)
    type Jpeg = (Ref, u32, u32, bool, Vec<u8>);
    // A picture: one JPEG, or, for a page that is nothing else, its layers (mrc.rs).
    enum Done {
        Jpeg(Jpeg, Sizes),
        // The picture, its page, the layers, and for a page that already was layers, its foreground.
        Layers(Ref, usize, Option<Ref>, super::mrc::Built, Sizes),
    }
    // What a picture holds now, and what it and its replacement take in the copy (both repacked,
    // so a lossy copy is only kept when it beats the lossless one); the same of a mask that stays.
    #[derive(Clone, Copy, Default)]
    struct Sizes {
        raw: i64,
        old: i64,
        new: i64,
        mask: (i64, i64),
    }
    // An estimate that samples counts what an image not replaced takes too.
    let sampling = AtomicBool::new(false);
    let sizes = |image: Ref, fg_image: Option<Ref>, new: &[&[u8]], new_mask: Option<usize>| -> Option<Sizes> {
        let level = 9;
        let new: usize = new.iter().map(|v| crate::pdf::tighten::jpeg_len(v)).sum::<usize>() + new_mask.unwrap_or(0);
        let mut ids = vec![image];
        let mut mask = None;
        if let Some(fg) = fg_image {
            mask = match doc.get_dict(fg).as_ref().and_then(|d| d.get(b"Mask")) {
                Some(Obj::Ref(m)) => Some(*m),
                _ => return None,
            };
            ids.push(fg);
        }
        let mut s = Sizes { new: new as i64, ..Default::default() };
        for &id in &ids {
            s.raw += match doc.get(id) {
                Some(Obj::Stream(x)) => doc.stream_raw(&x.data)?.len() as i64,
                _ => return None,
            };
        }
        if let Some(m) = mask {
            let (raw, packed) = doc.packed_len(m, level)?;
            s.mask = (raw as i64, packed as i64);
            s.raw += raw as i64;
        }
        // Repacking the old streams costs a deflate each: not when the new ones can't win anyway.
        let kept = if new_mask.is_none() { s.mask.1 } else { 0 };
        s.old = s.raw;
        if sampling.load(Ordering::Relaxed) || (s.new + kept) * 10 < s.raw * 9 {
            s.old = s.mask.1;
            for &id in &ids {
                s.old += doc.packed_len(id, level)?.1 as i64;
            }
        }
        s.new += kept;
        Some(s)
    };
    // One page's images decoded, then re-encoded and dropped before the next page is read, so the
    // peak holds only the pages in flight. The pixels an image costs while it is decoded are far
    // more than it weighs stored: a JPEG 2000 image is wavelet coefficients at 32 bits a sample
    // before it is pixels at 8 (an archive scan's 1823 x 2944 foreground, 17 KB stored, measured
    // at ~125 MB a page), so what a batch may hold is counted in decoded bytes, not pages.
    let one = |p: &usize| -> Result<Vec<Done>> {
        let p = *p;
        stop()?;
        let px = insp.page_images(p, Some(ExtractMode::Decoded), &skip)?.pixels;
        let mut pixels: HashMap<String, (u32, u32, usize, Vec<u8>, f32)> = HashMap::new();
        let mut out = Vec::new();
        for (id, px) in px {
            let PixelData::Raw { width, height, channels, data } = px else { continue };
            let Some(d) = target(&id) else { continue };
            if layered_fg.contains(&id) || layered_pages.contains_key(&id) {
                pixels.insert(id, (width, height, channels as usize, data, d));
                continue;
            }
            let ch = channels as usize;
            let gray = ch <= 2;
            // Three channels are already what the encoder takes: the pixels move, not a copy.
            let color: Vec<u8> = match ch {
                2 => data.as_chunks::<2>().0.iter().map(|c| c[0]).collect(),
                4 => data.as_chunks::<4>().0.iter().flat_map(|c| [c[0], c[1], c[2]]).collect(),
                _ => data,
            };
            let Some((n, gn)) = id.split_once(' ') else { continue };
            let (Ok(num), Ok(gn)) = (n.parse(), gn.parse()) else { continue };
            let image = Ref { src: 0, num, gn };
            if let Some(&page) = mrc.get(&id) {
                if let Some(built) = super::mrc::build(&color, width, height, !gray, d, &super::mrc::Params::for_level_masked(max_dpi, quality, mask_dpi))
                    && let Some(s) = sizes(image, None, &[&built.bg.3, &built.fg.3], built.mask.as_ref().map(|m| m.3.len()))
                {
                    out.push(Done::Layers(image, page, None, built, s));
                }
                continue;
            }
            // Pulp: a low-resolution scan isn't made so coarse that its print is lost.
            let fine = if d > max_dpi && coarse_scans.contains(&id) {
                super::readable::background_dpi(&color, &vec![0; (width * height) as usize], width as usize, height as usize, if gray { 1 } else { 3 }, d, max_dpi)
            } else {
                max_dpi
            };
            let k = if d > fine { fine / d } else { 1.0 };
            let (nw, nh) = (((width as f32 * k).round() as u32).max(1), ((height as f32 * k).round() as u32).max(1));
            let cc = if gray { 1 } else { 3 };
            let small = if (nw, nh) != (width, height) { downsample(&color, width, height, cc, nw, nh) } else { color };
            // jpegli's encoder (reader-jpegli): its perceptual tables and per-block adaptive
            // quantisation, per-image Huffman tables, and progressive scans. At the same quality
            // number it writes about 20% less than jpeg-encoder with optimised tables on pages
            // and photos and scores higher; 32% less (colour, progressive) at equal ssimulacra2.
            let mut enc = reader_jpegli::Encoder::new(quality.clamp(1, 100));
            enc.set_subsampling(reader_jpegli::Subsampling::S444).set_progressive(super::mrc::PROGRESSIVE);
            let ct = if gray { reader_jpegli::ColorType::Gray } else { reader_jpegli::ColorType::Rgb };
            if let Ok(jpeg) = enc.encode(&small, nw, nh, ct)
                && let Some(s) = sizes(image, None, &[&jpeg], None)
            {
                out.push(Done::Jpeg((image, nw, nh, gray, jpeg), s));
            }
        }
        // A scanner's page: the foreground (its pixels and, as the fourth sample, its mask)
        // drawn over the background, put together at the mask's resolution and cut again.
        for (bg_id, (fg_id, page, _)) in &layered_pages {
            if *page != p {
                continue;
            }
            let (Some((bw, bh, bch, bdata, _)), Some((fw, fh, fch, fdata, d))) = (pixels.get(bg_id), pixels.get(fg_id)) else { continue };
            if !(*fch == 4 || *fch == 2) {
                continue;
            }
            let (fw, fh) = (*fw as usize, *fh as usize);
            let (bw, bh) = (*bw as usize, *bh as usize);
            let mut rgb = vec![0u8; fw * fh * 3];
            let mut ink = vec![0u8; fw * fh];
            for y in 0..fh {
                let by = y * bh / fh;
                for x in 0..fw {
                    let bx = x * bw / fw;
                    let i = y * fw + x;
                    let (c, a) = if *fch == 4 { ([fdata[i * 4], fdata[i * 4 + 1], fdata[i * 4 + 2]], fdata[i * 4 + 3]) } else { ([fdata[i * 2]; 3], fdata[i * 2 + 1]) };
                    let c = if a >= 128 {
                        ink[i] = 1;
                        c
                    } else {
                        let j = by * bw + bx;
                        if *bch >= 3 { [bdata[j * bch], bdata[j * bch + 1], bdata[j * bch + 2]] } else { [bdata[j * bch]; 3] }
                    };
                    rgb[i * 3..i * 3 + 3].copy_from_slice(&c);
                }
            }
            let (Some((n, gn)), Some((fnum, fgn))) = (bg_id.split_once(' '), fg_id.split_once(' ')) else { continue };
            let (Ok(num), Ok(gn), Ok(fnum), Ok(fgn)) = (n.parse(), gn.parse(), fnum.parse(), fgn.parse()) else { continue };
            let params = super::mrc::Params::for_level_masked(max_dpi, quality, mask_dpi);
            let (image, fg) = (Ref { src: 0, num, gn }, Some(Ref { src: 0, num: fnum, gn: fgn }));
            if let Some(built) = super::mrc::build_with(&rgb, fw as u32, fh as u32, true, *d, &params, Some(ink))
                && let Some(s) = sizes(image, fg, &[&built.bg.3, &built.fg.3], built.mask.as_ref().map(|m| m.3.len()))
            {
                out.push(Done::Layers(image, *page, fg, built, s));
            }
        }
        Ok(out)
    };
    let at_once = crate::util::threads_or_default(threads).min(8);
    let mut layered: Vec<super::mrc::MrcPage> = Vec::new();
    // Each page's share of the work: the decoded size of the images first drawn on it.
    let mut cost: Vec<u64> = vec![1; total];
    for id in &wanted {
        if let (Some(&p), Some(i)) = (first.get(id), infos.get(id))
            && let Some(c) = cost.get_mut(p)
        {
            *c += decode_cost(i);
        }
    }
    let all_cost = cost.iter().sum::<u64>().max(1) as f64;
    let done_pages = Mutex::new((0usize, 0u64));
    rep.at(Phase::Images, 0.08, 0, total);
    let counted = |p: &usize| {
        let r = one(p);
        // Held while reporting, so the page count never goes back.
        let mut d = done_pages.lock().unwrap();
        d.0 += 1;
        d.1 += cost.get(*p).copied().unwrap_or(0);
        rep.at(Phase::Images, 0.08 + 0.8 * d.1 as f64 / all_cost, d.0, total);
        r
    };
    let old_len = |r: Ref| match doc.get(r) {
        Some(Obj::Stream(s)) => doc.stream_raw(&s.data).map(|d| d.len() as i64),
        _ => None,
    };
    // Raw and repacked bytes of the masks that stay, over the pages encoded.
    let mut masks = (0i64, 0i64);
    // Keeps what came out when it is a tenth smaller, both as the copy stores them: the bytes
    // saved against what is held now, and the new streams.
    let mut keep = |done: Done| -> Result<(i64, Vec<(u64, usize)>)> {
        match done {
            Done::Jpeg((r, w, h, gray, jpeg), s) => {
                if s.new * 10 < s.old * 9 {
                    spill.write(&jpeg)?;
                    placed.push((r, w, h, gray, off, jpeg.len(), s.raw - jpeg.len() as i64));
                    off += jpeg.len() as u64;
                    return Ok((s.raw - s.new, vec![(fingerprint(&jpeg).1, s.new as usize)]));
                }
                Ok((s.raw - s.old, Vec::new()))
            }
            Done::Layers(r, page, fg_image, b, s) => {
                masks = (masks.0 + s.mask.0, masks.1 + s.mask.1);
                if s.new * 10 < s.old * 9 {
                    let mut at = |v: &[u8]| -> Result<(usize, usize)> {
                        spill.write(v)?;
                        off += v.len() as u64;
                        Ok(((off - v.len() as u64) as usize, v.len()))
                    };
                    let (bo, bl) = at(&b.bg.3)?;
                    let (fo, fl) = at(&b.fg.3)?;
                    let mask = match &b.mask {
                        Some(m) => {
                            let (mo, ml) = at(&m.3)?;
                            Some((m.0, m.1, m.2, mo, ml))
                        }
                        None => None,
                    };
                    saved_layers += s.raw - s.new;
                    layer_offsets.push((page, r, fg_image, b.bg.0, b.bg.1, b.bg.2, bo, bl, b.fg.0, b.fg.1, b.fg.2, fo, fl, mask));
                    let mut made: Vec<_> = [&b.bg.3, &b.fg.3].map(|v| (fingerprint(v).1, crate::pdf::tighten::jpeg_len(v))).to_vec();
                    made.extend(b.mask.as_ref().map(|m| (fingerprint(&m.3).1, m.3.len())));
                    return Ok((s.raw - s.new, made));
                }
                Ok((s.raw - s.old, Vec::new()))
            }
        }
    };
    let mut stubs: Vec<String> = Vec::new();
    // What the masks of the layered pages not taken hold: counted with their pages.
    let mut masks_left = 0.0;
    let mut sample = sample;
    match sample.as_deref_mut().filter(|_| all_cost > SAMPLE_ALL as f64) {
        None => {
            for chunk in decode_batches(&pages, &first, &wanted, &infos, at_once) {
                stop()?;
                let encoded: Vec<Vec<Done>> = par_map(&chunk, at_once, |p| counted(p)).into_iter().collect::<Result<Vec<_>>>()?;
                // The image data just decoded was read through the map: give those pages back.
                bytes.release_all();
                for done in encoded.into_iter().flatten() {
                    keep(done)?;
                }
            }
        }
        Some(s) => {
            sampling.store(true, Ordering::Relaxed);
            let started = std::time::Instant::now();
            // Each picture counts on the page that decodes it. A picture stored twice is written
            // once (`dedupe`), so its second copy is a stub that weighs nothing.
            let mut held: HashMap<usize, f64> = HashMap::new();
            let mut kinds: HashMap<usize, (i64, (u8, bool, bool))> = HashMap::new();
            let mut stored = HashSet::new();
            let mut twice: Vec<String> = Vec::new();
            let mut ids: Vec<(usize, &String)> = wanted.iter().filter_map(|id| Some((*first.get(id)?, id))).collect();
            ids.sort();
            for (page, id) in ids {
                let (Some(r), Some(i)) = (as_ref(id), infos.get(id)) else { continue };
                let Some(Obj::Stream(stream)) = doc.get(r) else { continue };
                let Some(raw) = doc.stream_raw(&stream.data) else { continue };
                if !stored.insert(fingerprint(&raw)) && !layered_fg.contains(id) {
                    twice.push(id.clone());
                    continue;
                }
                let mask = layered_pages.get(id).and_then(|l| old_len(l.2)).unwrap_or(0);
                let len = raw.len() as i64 + mask;
                *held.entry(page).or_default() += len as f64;
                let lossy = i.filters.iter().any(|f| f == "DCTDecode" || f == "JPXDecode");
                let treatment = if mrc.contains_key(id) { 2 } else if layered_pages.contains_key(id) || layered_fg.contains(id) { 1 } else { 0 };
                let kind = (treatment, lossy, dpi.get(id).is_some_and(|&d| d > max_dpi * 1.1));
                let k = kinds.entry(page).or_insert((len, kind));
                if len > k.0 {
                    *k = (len, kind);
                }
            }
            let total_held: f64 = held.values().sum();
            // A page heavy enough to swing the total is always encoded; the rest are sampled by kind.
            let mut by_kind: std::collections::BTreeMap<(bool, (u8, bool, bool)), Vec<(usize, f64)>> = Default::default();
            for (&page, &b) in &held {
                by_kind.entry((b > total_held * 0.06, kinds[&page].1)).or_default().push((page, b));
            }
            let mut strata: Vec<(bool, Stratum)> = by_kind
                .into_iter()
                .map(|((heavy, _), mut v)| {
                    v.sort_by_key(|p| p.0);
                    (heavy, Stratum::new(v))
                })
                .collect();
            let mut go = |strata: &mut Vec<(bool, Stratum)>, picks: Vec<(usize, usize)>| -> Result<()> {
                let chosen: HashSet<usize> = picks.iter().map(|p| p.1).collect();
                {
                    // A picture is decoded with the page it counts on, not with another that draws it.
                    let mut sk = skip.lock().unwrap();
                    for id in &wanted {
                        if first.get(id).is_some_and(|p| chosen.contains(p)) && !twice.contains(id) { sk.remove(id) } else { sk.insert(id.clone()) };
                    }
                }
                let list: Vec<usize> = picks.iter().map(|p| p.1).collect();
                for batch in decode_batches(&list, &first, &wanted, &infos, at_once) {
                    stop()?;
                    let encoded = par_map(&batch, at_once, &one).into_iter().collect::<Result<Vec<_>>>()?;
                    bytes.release_all();
                    for (page, dones) in batch.into_iter().zip(encoded) {
                        let (mut saved, mut made) = (0, Vec::new());
                        for d in dones {
                            let (bytes, streams) = keep(d)?;
                            saved += bytes;
                            made.extend(streams);
                        }
                        let x = held.get(&page).copied().unwrap_or(0.0);
                        let at = picks.iter().find(|p| p.1 == page).map_or(0, |p| p.0);
                        strata[at].1.seen.push((x, x - saved as f64, made));
                    }
                }
                Ok(())
            };
            let picks: Vec<(usize, usize)> = strata.iter_mut().enumerate().flat_map(|(k, (heavy, st))| st.next(if *heavy { usize::MAX / 2 } else { 4 }).into_iter().map(move |p| (k, p))).collect();
            go(&mut strata, picks)?;
            loop {
                let mut times: HashMap<u64, usize> = HashMap::new();
                for m in strata.iter().flat_map(|s| &s.1.seen).flat_map(|p| &p.2) {
                    *times.entry(m.0).or_default() += 1;
                }
                let (rest, var) = strata.iter().map(|s| s.1.predict(&times)).fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
                (s.rest, s.spread) = (rest, 2.0 * var.sqrt());
                let done: f64 = strata.iter().flat_map(|s| &s.1.seen).map(|p| p.1).sum();
                let enough = s.spread <= 0.05 * (rest + done);
                // The kind that leaves the most in doubt goes on.
                let widest = (0..strata.len()).filter(|&k| strata[k].1.taken < strata[k].1.pages.len()).max_by(|&a, &b| strata[a].1.predict(&times).1.total_cmp(&strata[b].1.predict(&times).1));
                let Some(k) = widest.filter(|_| !enough && started.elapsed() < SAMPLE_TIME) else { break };
                let picks = strata[k].1.next(4).into_iter().map(|p| (k, p)).collect();
                go(&mut strata, picks)?;
            }
            let taken: HashSet<usize> = strata.iter().flat_map(|(_, st)| st.order[..st.taken].iter().map(|&i| st.pages[i].0)).collect();
            stubs = wanted.iter().filter(|id| twice.contains(id) || first.get(*id).is_some_and(|p| !taken.contains(p))).cloned().collect();
            s.partial = !stubs.is_empty();
            masks_left = layered_pages.values().filter(|l| !taken.contains(&l.1)).filter_map(|l| old_len(l.2)).sum::<i64>() as f64;
        }
    }
    // Stand-ins for what wasn't encoded: each its own few bytes, so they aren't merged, and laid out
    // as the sampled pages of its kind came out.
    let like = layer_offsets.first().copied();
    // A mask that stays is in the copy itself, so it isn't predicted too.
    if let Some(s) = sample
        && like.is_none_or(|l| l.13.is_none())
    {
        s.rest -= masks_left * if masks.0 > 0 { masks.1 as f64 / masks.0 as f64 } else { 1.0 };
    }
    stubs.sort();
    for (n, id) in stubs.iter().enumerate() {
        let Some(image) = as_ref(id) else { continue };
        let at = off as usize;
        spill.write(&(n as u64).to_le_bytes())?;
        off += 8;
        let layers = mrc.get(id).map(|&p| (p, None)).or_else(|| layered_pages.get(id).map(|(fg, p, _)| (*p, as_ref(fg))));
        match (layers, like) {
            (Some((page, fg)), Some(l)) => layer_offsets.push((page, image, fg, l.3, l.4, l.5, at, 8, l.8, l.9, l.10, at, 7, l.13.map(|m| (m.0, m.1, m.2, at, 6)))),
            _ if layered_fg.contains(id) && like.is_some() => {}
            _ => placed.push((image, 1, 1, false, at as u64, 8, 0)),
        }
    }
    let bytes = Arc::new(spill.bytes()?);
    let saved = placed.iter().map(|p| p.6).sum::<i64>() + saved_layers;
    let shared = |off: usize, len: usize| Data::Shared { bytes: bytes.clone(), off, len };
    for &(page, image, fg_image, bw, bh, bgray, bo, bl, fw, fh, fgray, fo, fl, mask) in &layer_offsets {
        layered.push(super::mrc::MrcPage {
            page,
            image,
            fg_image,
            bg: super::mrc::Layer { width: bw, height: bh, gray: bgray, data: shared(bo, bl) },
            fg: super::mrc::Layer { width: fw, height: fh, gray: fgray, data: shared(fo, fl) },
            mask: mask.map(|(mw, mh, jbig2, mo, ml)| super::mrc::MaskLayer { width: mw, height: mh, jbig2, data: shared(mo, ml) }),
        });
    }
    let list: Vec<ReplaceImage> = placed.iter().map(|&(image, width, height, gray, off, len, _)| ReplaceImage { image, width, height, gray, data: Data::Shared { bytes: bytes.clone(), off: off as usize, len } }).collect();
    let n = list.len() + layered.len();
    if !list.is_empty() {
        doc.apply(Op::ReplaceImages(list))?;
    }
    if !layered.is_empty() {
        doc.apply(Op::Mrc(layered))?;
    }
    Ok((n, saved))
}

/// Enough of a stream to tell it from another: its length, its ends and its middle.
fn fingerprint(raw: &[u8]) -> (usize, u64) {
    use std::hash::{Hash, Hasher};
    const PART: usize = 16 << 10;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    if raw.len() <= 3 * PART {
        raw.hash(&mut h);
    } else {
        let mid = raw.len() / 2;
        (&raw[..PART], &raw[mid..mid + PART], &raw[raw.len() - PART..]).hash(&mut h);
    }
    (raw.len(), h.finish())
}

/// How much finer than a level's quality a JPEG drawn at or under its resolution must have been
/// saved for the level to save it again, at its size (still only kept when a tenth smaller). Over
/// the 53-file corpus, any margin from 0 to 8 makes the same copies at both levels: at
/// Balanced, a Wikipedia print's 93 photos at quality 87 (15% off the file, SSIM 0.9967 to 0.9914,
/// the fine print OCR reads back unchanged) and a few at 84-95 in slides and magazines (1-3%); at
/// Smallest, a magazine's quality 75 photos already under 72 dpi (2-5%). The one JPEG within 5 of
/// a level's quality (80, under Balanced's 75) came out less than a tenth smaller and was kept,
/// so a margin of 5 doesn't decode such JPEGs for nothing. The other 411 at or under Balanced's
/// resolution, saved at quality 57-75 (an art book, a white paper, magazines), are left as they were.
const JPEG_MARGIN: u32 = 5;

/// IJG's luminance quantization table (ITU T.81 Annex K), which libjpeg and most writers scale by
/// the quality asked for: its sum, since the estimate compares sums.
const LUMA_SUM: u32 = 16 + 11 + 10 + 16 + 24 + 40 + 51 + 61 + 12 + 12 + 14 + 19 + 26 + 58 + 60 + 55 + 14 + 13 + 16 + 24 + 40 + 57 + 69 + 56 + 14 + 17 + 22 + 29 + 51 + 87 + 80 + 62 + 18 + 22 + 37 + 56 + 68 + 109 + 103 + 77 + 24 + 35 + 55 + 64 + 81 + 104 + 113 + 92 + 49 + 64 + 78 + 87 + 103 + 121 + 120 + 101 + 72 + 92 + 95 + 98 + 112 + 100 + 103 + 99;

/// The quality (1-100, IJG's scale) a JPEG was saved at, from its luminance quantization table
/// (table 0, or the first when there's none): IJG scales the standard table by 5000/q below
/// quality 50 and by 200-2q above, so the table's sum against the standard's gives q back, and a
/// writer with tables of its own gets the IJG quality its tables are as coarse as. Read from the
/// header alone, up to the first scan and at most its first 1 MB (a header is ICC profiles and
/// Exif at most): none when it isn't a JPEG, the header is cut short or malformed, or there's no
/// table.
fn jpeg_quality(data: &[u8]) -> Option<u8> {
    let data = &data[..data.len().min(1 << 20)];
    if data.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let (mut i, mut sum) = (2, None);
    loop {
        if *data.get(i)? != 0xFF {
            return None;
        }
        match *data.get(i + 1)? {
            // Fill bytes before a marker, and markers that stand alone.
            0xFF => i += 1,
            0x01 | 0xD0..=0xD8 => i += 2,
            0xDA | 0xD9 => break,
            m => {
                let len = u16::from_be_bytes([*data.get(i + 2)?, *data.get(i + 3)?]) as usize;
                if len < 2 {
                    return None;
                }
                let mut seg = data.get(i + 4..i + 2 + len)?;
                // DQT: tables, each a byte of precision (0: 8-bit entries, 1: 16-bit) and id,
                // then 64 entries.
                while m == 0xDB && !seg.is_empty() {
                    let (wide, id) = (seg[0] >> 4, seg[0] & 15);
                    let n = match wide {
                        0 => 64,
                        1 => 128,
                        _ => return None,
                    };
                    let t = seg.get(1..1 + n)?;
                    let s: u32 = if wide == 1 { t.as_chunks::<2>().0.iter().map(|&c| u16::from_be_bytes(c) as u32).sum() } else { t.iter().map(|&v| v as u32).sum() };
                    if id == 0 || sum.is_none() {
                        sum = Some(s);
                    }
                    seg = &seg[1 + n..];
                }
                i += 2 + len;
            }
        }
    }
    let s = sum.filter(|&s| s > 0)? as f64 * 100.0 / LUMA_SUM as f64;
    Some((if s <= 100.0 { (200.0 - s) / 2.0 } else { 5000.0 / s }).round().clamp(1.0, 100.0) as u8)
}

/// What decoding an image is expected to cost in memory, in bytes: its pixels as the interpreter
/// hands them over (at most four channels), and what the decoder holds while it works. JPEG 2000
/// is the dear one, keeping a 32-bit coefficient per sample, so five times the pixels; the others
/// hold about one copy besides the result.
fn decode_cost(i: &crate::inspect::ImageInfo) -> u64 {
    let px = i.width as u64 * i.height as u64 * 4;
    px * if i.filters.iter().any(|f| f == "JPXDecode") { 5 } else { 2 }
}

/// How much a batch of pages may be expected to decode at once. 256 MB holds eight ordinary pages
/// and two of an archive scan whose foreground is a 5.4-megapixel JPEG 2000 image a page; the old
/// eight of those peaked at 1,018 MB of resident memory for a 2.1 MB file.
const DECODE_BUDGET: u64 = 256 << 20;

/// `pages` split into batches of at most `at_once`, each expected to decode at most
/// `DECODE_BUDGET`: an image counts on the page it is first drawn on, since that is where it is
/// decoded, and a page that costs more than the budget on its own is a batch by itself.
fn decode_batches(pages: &[usize], first: &HashMap<String, usize>, wanted: &HashSet<String>, infos: &HashMap<String, crate::inspect::ImageInfo>, at_once: usize) -> Vec<Vec<usize>> {
    let mut cost = HashMap::new();
    for id in wanted {
        if let (Some(&p), Some(i)) = (first.get(id), infos.get(id)) {
            *cost.entry(p).or_insert(0u64) += decode_cost(i);
        }
    }
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut batch: Vec<usize> = Vec::new();
    let mut held = 0u64;
    for &p in pages {
        let c = cost.get(&p).copied().unwrap_or(0);
        if !batch.is_empty() && (batch.len() >= at_once || held + c > DECODE_BUDGET) {
            out.push(std::mem::take(&mut batch));
            held = 0;
        }
        batch.push(p);
        held += c;
    }
    if !batch.is_empty() {
        out.push(batch);
    }
    out
}

/// Where the re-encoded JPEGs wait for the copy. Images decoded from what may be an encrypted
/// document: a new 0600 file under a random name, mapped back once written, so memory holds only
/// the pages in flight, and removed when dropped (after the copy is made from the map).
#[cfg(not(target_arch = "wasm32"))]
struct Spill {
    out: Option<std::io::BufWriter<std::fs::File>>,
    path: std::path::PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
impl Spill {
    fn new() -> Result<Self> {
        let (path, f) = reader_core::private::create_in(&std::env::temp_dir(), "reader-images-", ".bin").map_err(io)?;
        #[cfg(test)]
        tests::spilled(&f);
        Ok(Spill { out: Some(std::io::BufWriter::new(f)), path })
    }
    fn write(&mut self, jpeg: &[u8]) -> Result<()> {
        self.out.as_mut().map_or(Ok(()), |o| std::io::Write::write_all(o, jpeg)).map_err(io)
    }
    fn bytes(&mut self) -> Result<Bytes> {
        if let Some(mut o) = self.out.take() {
            std::io::Write::flush(&mut o).map_err(io)?;
        }
        Bytes::open(&self.path)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn io(e: std::io::Error) -> Error {
    Error::new(ErrorKind::Io, e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Spill {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The browser has no files (std's temp folder panics there): the JPEGs wait in memory, a small
/// part of the peak decoding their pixels takes.
#[cfg(target_arch = "wasm32")]
struct Spill(Vec<u8>);

#[cfg(target_arch = "wasm32")]
impl Spill {
    fn new() -> Result<Self> {
        Ok(Spill(Vec::new()))
    }
    fn write(&mut self, jpeg: &[u8]) -> Result<()> {
        self.0.extend_from_slice(jpeg);
        Ok(())
    }
    fn bytes(&mut self) -> Result<Bytes> {
        Ok(Bytes::Owned(std::mem::take(&mut self.0)))
    }
}

#[cfg(test)]
mod tests {
    // The spill file's test checks Unix permissions; elsewhere only `spilled` is used.
    #[cfg(unix)]
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        /// The permissions of each spill file made on this thread, read from its handle as it's made.
        static SPILLED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    }

    pub(super) fn spilled(f: &std::fs::File) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = f.metadata().map(|m| m.permissions().mode() & 0o777).unwrap_or(0o777);
            SPILLED.with(|s| s.borrow_mut().push(mode));
        }
        #[cfg(not(unix))]
        let _ = f;
    }

    /// One page with a `side` x `side` RGB image, unfiltered, drawn 100 pt wide (so far above 72 dpi).
    #[cfg(unix)]
    fn image_pdf(side: u32) -> Vec<u8> {
        let px: Vec<u8> = (0..side * side * 3).map(|i| (i % 251) as u8).collect();
        let mut image = format!("<< /Type /XObject /Subtype /Image /Width {side} /Height {side} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>\nstream\n", px.len()).into_bytes();
        image.extend_from_slice(&px);
        image.extend_from_slice(b"\nendstream");
        let content = b"q 100 0 0 100 50 50 cm /Im1 Do Q";
        let objs: [Vec<u8>; 5] = [
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 300] >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /XObject << /Im1 5 0 R >> >> >>".to_vec(),
            [format!("<< /Length {} >>\nstream\n", content.len()).as_bytes(), content, b"\nendstream"].concat(),
            image,
        ];
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offs = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(o);
            out.extend_from_slice(b"\nendobj\n");
        }
        let x = out.len();
        out.extend_from_slice(b"xref\n0 6\n0000000000 65535 f\r\n");
        for o in offs {
            out.extend_from_slice(format!("{o:010} 00000 n\r\n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n").as_bytes());
        out
    }

    /// H-6 (security audit): recompressing images spills the encoded images (decoded from what
    /// may be an encrypted document) to a temporary file that is this user's only from the moment
    /// it's made. Read from the file's handle as it's made, not by watching the temporary folder:
    /// a watcher misses a short-lived file in a crowded folder.
    #[cfg(unix)]
    #[test]
    fn the_image_spill_file_is_never_readable_by_others() {
        let bytes = Arc::new(Bytes::Owned(image_pdf(1600)));
        let insp = Inspector::open(bytes.clone(), None).unwrap();
        let mut doc = crate::edit::open(bytes.clone(), None, None).unwrap();
        SPILLED.with(|s| s.borrow_mut().clear());
        let (n, _) = recompress_images(&insp, &bytes, &mut doc, 72.0, 70, 1, &reader_core::CancelToken::new()).unwrap();
        assert_eq!(n, 1, "the image was recompressed");
        let modes = SPILLED.with(|s| s.borrow().clone());
        assert_eq!(modes.len(), 1, "one spill file");
        assert_eq!(modes[0], 0o600, "the spill file was readable by others: mode {:o}", modes[0]);
    }
}
