// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! Mixed Raster Content (MRC) for pages that are one scanned picture, the way a document scanner
//! writes them: three layers drawn through each other instead of one JPEG that has to hold both the
//! paper and the sharp edges of the print.
//!
//! - The text mask: 1 bit a pixel at up to 300 dpi, black where there is ink, as lossless JBIG2
//!   (or G4 when that is smaller). A clean mask costs about the outlines of the letters.
//! - The foreground: the ink's colours, a few dozen dpi, JPEG. Only the pixels the mask lets through
//!   are ever shown, so it can be as coarse as the colour of the text changes.
//! - The background: the page with the ink painted over from what is around it, at 100-150 dpi,
//!   JPEG. Without the sharp letters in it, a JPEG of paper is small at a low quality.
//!
//! Laid out as the scanner writes it (measured on a 78-page 4.9 MB report: no page above 140 KB):
//! the page's own image object becomes the background, so its `Do` and matrix are untouched, and
//! right after that `Do` the foreground is drawn, an image whose `/Mask` is the text mask (an
//! explicit mask, `/ImageMask true`; where a sample is 0, as JBIG2 and G4 deliver black, the
//! foreground shows). The mask and the foreground are other sizes than the background; that is what
//! `/Mask` allows. Any invisible OCR text on the page stays where it was.
//!
//! Used by `compress` for a page whose content is that one image (and at most invisible text):
//! anything else (vector art, live text, several images) keeps the plain path.

use super::content::{Operation, encode, parse_complete};
use super::{EditDoc, PageGeom};
use crate::pdf::{Data, Dict, Obj, Ref, StreamObj};
use reader_core::{Error, ErrorKind, Result};
use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(true);

/// Whether `compress` turns scanned pages into MRC pages (the default). Process-wide, like a
/// command-line switch: the CLI's `--no-mrc` clears it.
pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Pulp: the background's resolution at least on a page with small print.
const SMALL_PRINT_BG: f32 = 100.0;

/// Pulp: a drawn page's mask is doubled when the background is asked for at this or finer
/// (Balanced and the finer rungs of a size target).
const DOUBLE_FROM: f32 = 100.0;

/// The text mask's resolution at most, whatever the level.
pub const MASK_DPI: f32 = 300.0;

/// How one page's layers are made.
#[derive(Clone, Copy, Debug)]
pub struct Params {
    /// The mask's resolution at most, dots per inch (never above the picture's own).
    pub mask_dpi: f32,
    /// The background's resolution at most.
    pub bg_dpi: f32,
    /// The background's JPEG quality; the foreground's is 15 lower.
    pub quality: u8,
}

impl Params {
    /// The layers for a level that scales images to `dpi` at JPEG `quality`: the background there,
    /// the mask always at 300 dpi (or the picture's own, if lower): text stays sharp at every level,
    /// and a mask already at or under 300 dpi is kept as it is.
    pub fn for_level(dpi: f32, quality: u8) -> Params {
        Params::for_level_masked(dpi, quality, MASK_DPI)
    }

    /// [`Params::for_level`] with the mask at `mask_dpi` at most (never above 300): the last resort
    /// of a size target that can't be met with sharp text.
    pub fn for_level_masked(dpi: f32, quality: u8, mask_dpi: f32) -> Params {
        Params { mask_dpi: mask_dpi.min(MASK_DPI), bg_dpi: dpi.clamp(30.0, 300.0), quality }
    }
}

/// An image layer, encoded.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Layer {
    pub width: u32,
    pub height: u32,
    pub gray: bool,
    /// JPEG bytes.
    pub data: Data,
}

/// The text mask, encoded.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct MaskLayer {
    pub width: u32,
    pub height: u32,
    /// JBIG2 (a generic region, no globals) when true, else CCITT G4.
    pub jbig2: bool,
    pub data: Data,
}

/// A page's three layers, to put in place of its picture `image` (page 0-based).
///
/// A page that already is layers (a scanner's) has `fg_image`, the foreground object to replace:
/// nothing is added to its content, and `mask` is none when the mask it has stays as it is.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct MrcPage {
    pub page: usize,
    pub image: Ref,
    pub fg_image: Option<Ref>,
    pub bg: Layer,
    pub fg: Layer,
    pub mask: Option<MaskLayer>,
}

/// The layers as bytes, before they are placed.
pub struct Built {
    pub bg: (u32, u32, bool, Vec<u8>),
    pub fg: (u32, u32, bool, Vec<u8>),
    /// None when the page's own mask stays.
    pub mask: Option<(u32, u32, bool, Vec<u8>)>,
}

impl Built {
    /// What the layers cost, `kept` being what the page's own mask costs when it stays.
    pub fn bytes(&self, kept: usize) -> usize {
        self.bg.3.len() + self.fg.3.len() + self.mask.as_ref().map_or(kept, |m| m.3.len())
    }
}

// ---- the page: is it one picture? ----

/// Whether the page's content draws the images `names` (each once, nothing else but invisible text): the only
/// pages that become MRC pages. Painting a path, a shading, another image or text that shows makes
/// it a page with something more on it than a scan, and it is left alone.
pub(crate) fn only_pictures(ops: &[Operation], names: &[Vec<u8>]) -> bool {
    let (mut tr, mut draws) = (0.0, vec![0; names.len()]);
    for o in ops {
        match o.operator.as_str() {
            "q" | "Q" | "cm" | "gs" | "BT" | "ET" | "Tf" | "Tm" | "Td" | "TD" | "T*" | "Tc" | "Tw" | "Tz" | "TL" | "Ts" | "BMC" | "BDC" | "EMC" | "MP" | "DP" | "n" | "W" | "W*" | "re" | "m" | "l" | "c" | "v" | "y" | "h" | "g" | "G" | "rg" | "RG" | "k" | "K" | "cs"
            | "CS" | "sc" | "SC" | "scn" | "SCN" | "w" | "J" | "j" | "M" | "d" | "ri" | "i" => {}
            "Tr" => tr = o.operands.first().and_then(|v| v.as_f64()).unwrap_or(0.0),
            "Tj" | "TJ" | "'" | "\"" => {
                if tr != 3.0 {
                    return false;
                }
            }
            "Do" => {
                let Some(i) = names.iter().position(|n| o.operands.first().and_then(|v| v.as_name()) == Some(n.as_slice())) else { return false };
                draws[i] += 1;
            }
            _ => return false,
        }
    }
    draws.iter().all(|&n| n == 1)
}

/// The page's content, read to its end.
fn page_ops(d: &EditDoc, pid: Ref) -> Option<Vec<Operation>> {
    let pd = d.get_dict(pid)?;
    let parts: Vec<Obj> = match pd.get(b"Contents").map(|c| d.resolve(c)) {
        Some(Obj::Array(a)) => a,
        Some(s @ Obj::Stream(_)) => vec![s],
        _ => vec![],
    };
    let mut content = Vec::new();
    for part in parts {
        let Obj::Stream(s) = d.resolve(&part) else { continue };
        content.extend(d.stream_decoded(&s)?);
        content.push(b'\n');
    }
    let (ops, complete) = parse_complete(&content);
    complete.then_some(ops)
}

/// The name page `pid`'s resources give to XObject `image`.
fn xobject_name(d: &EditDoc, pid: Ref, pd: &Dict, image: Ref) -> Option<Vec<u8>> {
    let res = match pd.get(b"Resources") {
        Some(r) => d.resolve(r),
        None => d.inherited(pid, b"Resources").map(|o| d.resolve(&o))?,
    };
    let xo = d.dget(res.as_dict()?, b"XObject")?;
    xo.as_dict()?.iter().find(|(_, v)| v.as_ref() == Some(image)).map(|(k, _)| k.to_vec())
}

/// Whether page `page` of `doc` is the pictures `images` (one, or a scanner's background and
/// foreground), each drawn over most of it: its share of the page's area at least 85%.
pub(crate) fn is_scan_page(doc: &EditDoc, page: usize, images: &[(Ref, [f32; 4])]) -> bool {
    let Ok(pid) = doc.page(page) else { return false };
    let Some(pd) = doc.get_dict(pid) else { return false };
    let (pw, ph) = PageGeom::of(doc, pid).size();
    let mut names = Vec::new();
    for (image, bbox) in images {
        let area = ((bbox[2] - bbox[0]).abs() as f64) * ((bbox[3] - bbox[1]).abs() as f64);
        if pw <= 0.0 || ph <= 0.0 || area < 0.85 * pw * ph {
            return false;
        }
        let Some(name) = xobject_name(doc, pid, &pd, *image) else { return false };
        names.push(name);
    }
    page_ops(doc, pid).is_some_and(|ops| only_pictures(&ops, &names))
}

/// Put the layers in place: the picture's object holds the background, the foreground is drawn
/// right after it with the mask.
pub(crate) fn apply(d: &mut EditDoc, list: &[MrcPage]) -> Result<()> {
    for m in list {
        let pid = d.page(m.page)?;
        let mut pd = d.get_dict(pid).ok_or_else(|| Error::new(ErrorKind::InvalidPdf, "page object missing"))?;
        // The mask, when there's a new one.
        let new_mask = m.mask.as_ref().map(|ml| {
            let mut md = Dict::new();
            md.set("Type", Obj::name(b"XObject"));
            md.set("Subtype", Obj::name(b"Image"));
            md.set("Width", Obj::Int(ml.width as i64));
            md.set("Height", Obj::Int(ml.height as i64));
            md.set("ImageMask", Obj::Bool(true));
            md.set("BitsPerComponent", Obj::Int(1));
            if ml.jbig2 {
                md.set("Filter", Obj::name(b"JBIG2Decode"));
            } else {
                md.set("Filter", Obj::name(b"CCITTFaxDecode"));
                let mut parms = Dict::new();
                parms.set("K", Obj::Int(-1));
                parms.set("Columns", Obj::Int(ml.width as i64));
                parms.set("Rows", Obj::Int(ml.height as i64));
                md.set("DecodeParms", Obj::Dict(parms));
            }
            md
        });
        let keep = |old: &Dict, nd: &mut Dict| {
            for k in [b"Interpolate".as_slice(), b"OC", b"Metadata", b"Intent", b"StructParent", b"Name"] {
                if let Some(v) = old.get(k) {
                    nd.set(k, v.clone());
                }
            }
        };
        // The picture's own object becomes the background; what it said about itself besides its
        // pixels (not a mask: a scan page has none) stays.
        let old_bg = d.get_dict(m.image).unwrap_or_default();
        let mut bd = jpeg_dict(&m.bg);
        keep(&old_bg, &mut bd);
        if let Some(fgr) = m.fg_image {
            // A page that already is layers: the foreground's object is replaced, drawn as before.
            let old_fg = d.get_dict(fgr).unwrap_or_default();
            let mut fd = jpeg_dict(&m.fg);
            keep(&old_fg, &mut fd);
            match (new_mask, &m.mask) {
                (Some(md), Some(ml)) => {
                    let mask = d.add(Obj::Stream(Box::new(StreamObj { dict: md, data: ml.data.clone() })));
                    fd.set("Mask", mask);
                }
                _ => {
                    if let Some(old) = old_fg.get(b"Mask") {
                        fd.set("Mask", old.clone());
                    }
                }
            }
            d.set(fgr, Obj::Stream(Box::new(StreamObj { dict: fd, data: m.fg.data.clone() })));
            d.set(m.image, Obj::Stream(Box::new(StreamObj { dict: bd, data: m.bg.data.clone() })));
            continue;
        }
        let (Some(md), Some(ml)) = (new_mask, &m.mask) else { return Err(Error::new(ErrorKind::InvalidPdf, "a scanned page needs a mask")) };
        let name = xobject_name(d, pid, &pd, m.image).ok_or_else(|| Error::new(ErrorKind::InvalidPdf, "the picture isn't in the page's resources"))?;
        let mut ops = page_ops(d, pid).ok_or_else(|| Error::new(ErrorKind::InvalidPdf, "the page's content can't be read"))?;
        let mask = d.add(Obj::Stream(Box::new(StreamObj { dict: md, data: ml.data.clone() })));
        let mut fd = jpeg_dict(&m.fg);
        fd.set("Mask", mask);
        let fg = d.add(Obj::Stream(Box::new(StreamObj { dict: fd, data: m.fg.data.clone() })));
        d.set(m.image, Obj::Stream(Box::new(StreamObj { dict: bd, data: m.bg.data.clone() })));
        let fg_name = super::stamp::add_resource(d, pid, &mut pd, b"XObject", "MrcFg", fg);
        let mut out = Vec::with_capacity(ops.len() + 1);
        for o in ops.drain(..) {
            let draws = o.operator == "Do" && o.operands.first().and_then(|v| v.as_name()) == Some(name.as_slice());
            out.push(o);
            if draws {
                out.push(Operation::new("Do", vec![Obj::name(fg_name.as_bytes())]));
            }
        }
        let contents = super::stamp::new_stream(d, &encode(&out));
        pd.set("Contents", Obj::Ref(contents));
        d.set(pid, Obj::Dict(pd));
    }
    Ok(())
}

fn jpeg_dict(l: &Layer) -> Dict {
    let mut nd = Dict::new();
    nd.set("Type", Obj::name(b"XObject"));
    nd.set("Subtype", Obj::name(b"Image"));
    nd.set("Width", Obj::Int(l.width as i64));
    nd.set("Height", Obj::Int(l.height as i64));
    nd.set("ColorSpace", Obj::name(if l.gray { b"DeviceGray" } else { b"DeviceRGB" }));
    nd.set("BitsPerComponent", Obj::Int(8));
    nd.set("Filter", Obj::name(b"DCTDecode"));
    nd
}

// ---- the layers ----

/// `px` (`w` x `h`, RGB or, when `color` is false, grey, one byte a sample) at `src_dpi` as three
/// layers. None when the picture is too small to be worth it.
pub fn build(px: &[u8], w: u32, h: u32, color: bool, src_dpi: f32, p: &Params) -> Option<Built> {
    build_with(px, w, h, color, src_dpi, p, None)
}

/// [`build`] for a page that is layers already: `ink` is its mask (a byte a pixel, 1 where the
/// foreground shows, `w` x `h` like `px`, the page as the layers draw it). Print the mask missed is
/// added to it (`readable::missed_ink`); when none was and its resolution needn't change, the
/// result has no mask of its own.
pub fn build_with(px: &[u8], w: u32, h: u32, color: bool, src_dpi: f32, p: &Params, ink: Option<Vec<u8>>) -> Option<Built> {
    if w < 64 || h < 64 || src_dpi < 50.0 {
        return None;
    }
    let cc = if color { 3 } else { 1 };
    // Pulp: text drawn for a screen has coloured edges; as black ink it costs next to nothing.
    let mut defringed = color.then(|| super::readable::without_fringes(px, w as usize, h as usize)).flatten();
    // Pulp: a page software drew is cut its own way (drawn.rs), its stamps and seals are kept whole
    // in the background (redink.rs) and its pale detail is held (pale.rs).
    let clean = ink.is_none() && super::drawn::is_drawing(defringed.as_deref().unwrap_or(px), cc);
    let soft = (clean && color).then(|| super::redink::find(px, &mut defringed, w, h, src_dpi)).flatten();
    let px = defringed.as_deref().unwrap_or(px);
    // Pulp: a scanner's mask can miss characters; left in the background they are lost when it is
    // scaled down.
    let mut grown = false;
    let ink = ink.map(|mut given| {
        if let Some(more) = super::readable::missed_ink(px, w as usize, h as usize, cc, src_dpi, &given) {
            given.iter_mut().zip(more).for_each(|(a, b)| *a |= b);
            grown = true;
        }
        given
    });
    // Pulp: a page with small print keeps a finer mask than the one asked for, and a finer
    // background, since some of its letters are likely still there.
    let coarse = (p.mask_dpi < MASK_DPI && p.mask_dpi < src_dpi) || p.bg_dpi < SMALL_PRINT_BG;
    // (The ink of a grey page, found once for both questions below.)
    let mut found = None;
    let small_print = if !coarse {
        0.0
    } else if let Some(given) = &ink {
        super::readable::mask_floor(given, w as usize, h as usize, src_dpi)
    } else {
        let grey: Vec<u8> = px.chunks_exact(cc).map(|c| c.iter().copied().min().unwrap_or(255)).collect();
        let own = ink_mask(&grey, w as usize, h as usize, src_dpi);
        let floor = super::readable::mask_floor(&own, w as usize, h as usize, src_dpi);
        // (On a grey page the darkest channel is the grey the mask is cut from.)
        found = (cc == 1).then_some(own);
        floor
    };
    // A page that already is layers and holds the smallest print is left exactly as it is: its
    // letters' colours don't survive being laid out coarser.
    if ink.is_some() && small_print >= MASK_DPI {
        return None;
    }
    let mask_dpi = p.mask_dpi.max(small_print);
    // The mask is made, and the layers read, at the mask's resolution.
    let ks = (mask_dpi / src_dpi).min(1.0);
    let (mw, mh) = if ks < 0.999 { (((w as f32 * ks).round() as u32).max(1), ((h as f32 * ks).round() as u32).max(1)) } else { (w, h) };
    let small;
    let rgb: &[u8] = if (mw, mh) != (w, h) {
        small = super::compress::downsample(px, w, h, cc, mw, mh);
        &small
    } else {
        px
    };
    let dpi_m = src_dpi * mw as f32 / w as f32;
    let (wu, hu) = (mw as usize, mh as usize);
    let grey: Vec<u8> = if color { rgb.as_chunks::<3>().0.iter().map(|c| ((c[0] as u32 * 77 + c[1] as u32 * 150 + c[2] as u32 * 29) >> 8) as u8).collect() } else { rgb.to_vec() };
    let kept_mask = ink.is_some() && !grown && (mw, mh) == (w, h);
    let layered = ink.is_some();
    let ink = match ink {
        Some(given) if (mw, mh) == (w, h) => given,
        // A given mask at a lower resolution: a pixel is ink where a third of what it covers is.
        Some(given) => shrink_ink(&given, w as usize, h as usize, wu, hu),
        None => found.filter(|_| (mw, mh) == (w, h)).unwrap_or_else(|| ink_mask(&grey, wu, hu, dpi_m)),
    };
    // A scanner's mask can also cut a letter short: the dark pixels within a few pixels of it that
    // belong to the letter would be painted over in a coarse background. Take them into the mask.
    let (mut ink, mut kept_mask) = (ink, kept_mask);
    if let (true, true) = (p.bg_dpi < 150.0, layered) {
        let own = ink_mask(&grey, wu, hu, dpi_m);
        let near = dilate(&ink, wu, hu, (dpi_m / 75.0).round() as usize);
        for ((a, o), n) in ink.iter_mut().zip(&own).zip(&near) {
            if *a == 0 && *o & *n != 0 {
                (*a, kept_mask) = (1, false);
            }
        }
    }
    // Pulp: what goes to the background leaves the mask before the drawn cut, which then neither
    // doubles it nor keeps it out of the background.
    if let Some(s) = &soft {
        s.clear(&mut ink, wu, hu);
    }
    // (A page with a stamp is the stamp rule's alone: its background is at full resolution.)
    let pale = clean && soft.is_none() && p.quality >= 60 && p.mask_dpi >= MASK_DPI;
    let mut recoloured = pale && super::pale::leave_fragments(rgb, &mut ink, wu, hu, cc, dpi_m);
    // Pulp: a drawn page's letters are cut half way between their ink and the paper, so they keep
    // their weight; its mask is doubled where the source is coarse and the level isn't after the
    // last byte.
    let double = src_dpi < 250.0 && (mw, mh) == (w, h) && p.mask_dpi >= MASK_DPI && p.bg_dpi >= DOUBLE_FROM;
    let drawn = clean.then(|| super::drawn::Drawn::cut(&grey, &mut ink, wu, hu, dpi_m, double));
    let doubled = drawn.as_ref().filter(|_| double).map(|d| d.doubled(&grey, wu, hu));
    drop(grey);
    // Ink that the background must not hold: a pixel or two more than the mask, so the soft edge of
    // a letter isn't painted into the paper.
    let full = drawn.as_ref().map_or(&ink, |d| &d.full);
    let dil = dilate(full, wu, hu, ((dpi_m / 150.0).round() as usize).max(1));

    // Background: the picture at its resolution, ink excluded, holes filled.
    let asked = p.bg_dpi.min(dpi_m).max(30.0);
    let at_least = if small_print > 0.0 { asked.max(SMALL_PRINT_BG.min(dpi_m)) } else { asked };
    // Pulp: print that stays in the background keeps it fine enough to be read.
    // (Around the ink, its soft edge is left out of the question: it is the mask's to show.)
    let around = dilate(full, wu, hu, ((dpi_m / 50.0).round() as usize).max(1));
    let bgd = super::readable::background_dpi(rgb, &around, wu, hu, cc, dpi_m, at_least);
    drop(around);
    let (bgd, quality) = soft.as_ref().map_or((bgd, p.quality), |s| (bgd.max(s.wanted().0.min(dpi_m)), p.quality.max(s.wanted().1)));
    let (bw, bh) = (((wu as f32 * bgd / dpi_m).round() as usize).max(1), ((hu as f32 * bgd / dpi_m).round() as usize).max(1));
    let (mut bg, filled) = block_means(rgb, Some(&dil), wu, hu, cc, bw, bh);
    fill_holes(&mut bg, &filled, bw, bh, cc, 96);
    drop(dil);
    // Pulp: a background that loses pale detail is stepped up.
    let asked_bw = bw;
    let (bg, bw, bh, bg_quality) = if pale { super::pale::hold(rgb, full, wu, hu, cc, dpi_m, bg, bw, bh, quality, p.bg_dpi) } else { (bg, bw, bh, quality) };
    recoloured |= bw != asked_bw || bg_quality != quality;
    // Foreground: the darkest half of the ink in each block, so the soft edge doesn't grey the ink.
    // (Small print needs its colour kept in its place: coarse, a pale rule beside it pales it too.)
    let fgd = if small_print > 0.0 { 75.0f32.min(dpi_m) } else { (asked / 2.0).clamp(37.5, 100.0).min(dpi_m) };
    let (fw, fh) = (((wu as f32 * fgd / dpi_m).round() as usize).max(1), ((hu as f32 * fgd / dpi_m).round() as usize).max(1));
    let (mut fg, ffilled) = ink_colours(rgb, &ink, wu, hu, cc, fw, fh);
    // Pulp: coloured print over black (a stamp over a line) needs its colours kept apart, or both
    // turn to mud.
    let (mut fw, mut fh, mut ffilled, finest) = (fw, fh, ffilled, 75.0f32.min(dpi_m));
    if color && fgd < finest && red_over_black(rgb, &ink, wu, hu, fw, fh) >= 12 {
        (fw, fh) = (((wu as f32 * finest / dpi_m).round() as usize).max(1), ((hu as f32 * finest / dpi_m).round() as usize).max(1));
        (fg, ffilled) = ink_colours(rgb, &ink, wu, hu, cc, fw, fh);
    }
    // Pulp: screen text's ink is one flat colour a region, not the mix of each block's soft edges.
    let rounds = if defringed.is_some() {
        flatten_ink(&mut fg, &ffilled, fw, fh, cc);
        96
    } else {
        2
    };
    fill_holes(&mut fg, &ffilled, fw, fh, cc, rounds);

    // A page with no colour in it is grey all through: a third the samples.
    // (the ink's colours too: a blue rule is ink, and so are a red heading's letters).
    let gray = !color || (chroma_share(&bg, None) < 0.002 && chroma_share(&fg, Some(&ffilled)) < 0.003 && !(recoloured && super::pale::coloured(rgb, cc)));
    let (bg, fg) = if gray && color { (to_grey(&bg), to_grey(&fg)) } else { (bg, fg) };
    let cc_out = if gray { 1 } else { 3 };
    let bgj = jpeg(&bg, bw as u32, bh as u32, cc_out == 1, bg_quality)?;
    let fgj = jpeg(&fg, fw as u32, fh as u32, cc_out == 1, if small_print > 0.0 { p.quality.max(50) } else { p.quality.saturating_sub(15).max(30) })?;
    let mask = if kept_mask {
        None
    } else {
        let (ink, mw, mh) = doubled.as_ref().map_or((&ink, mw, mh), |fine| (fine, mw * 2, mh * 2));
        let (jbig2, mdata) = crate::pdf::bilevel::encode_ink(ink, mw, mh);
        Some((mw, mh, jbig2, mdata))
    };
    Some(Built { bg: (bw as u32, bh as u32, gray, bgj), fg: (fw as u32, fh as u32, gray, fgj), mask })
}

/// Progressive scans for the JPEGs this module and compress.rs write (reader-jpegli): 3 to 12%
/// smaller than sequential, and every decoder in the app and the PDF viewers tried reads them.
pub(super) const PROGRESSIVE: bool = true;

pub(super) fn jpeg(data: &[u8], w: u32, h: u32, gray: bool, quality: u8) -> Option<Vec<u8>> {
    let mut enc = reader_jpegli::Encoder::new(quality.clamp(1, 100));
    // Chroma at half resolution each way: print's colour changes slowly.
    enc.set_subsampling(reader_jpegli::Subsampling::S420).set_progressive(PROGRESSIVE);
    let ct = if gray { reader_jpegli::ColorType::Gray } else { reader_jpegli::ColorType::Rgb };
    enc.encode(data, w, h, ct).ok()
}

/// The ink: each pixel against the paper around it (the mean over about a third of an inch):
/// darker than it by 8% and by 28 levels. Photographs and shaded boxes stay in the background
/// (`clear_pictures`). Lone specks go.
/// One byte a pixel, 1 for ink.
fn ink_mask(g: &[u8], w: usize, h: usize, dpi: f32) -> Vec<u8> {
    // The local mean from a quarter-size copy: it varies slowly, and the integral image of the full
    // page would be 4 bytes a pixel more.
    let s = ((dpi / 75.0).round() as usize).max(1);
    let (cw, ch) = (w.div_ceil(s), h.div_ceil(s));
    let mut sum = vec![0u32; cw * ch];
    let mut cnt = vec![0u32; cw * ch];
    for y in 0..h {
        let r = (y / s) * cw;
        for x in 0..w {
            sum[r + x / s] += g[y * w + x] as u32;
            cnt[r + x / s] += 1;
        }
    }
    let mean: Vec<u32> = sum.iter().zip(&cnt).map(|(s, c)| s / (*c).max(1)).collect();
    let iw = cw + 1;
    let mut integral = vec![0u32; iw * (ch + 1)];
    for y in 0..ch {
        let mut row = 0u32;
        for x in 0..cw {
            row += mean[y * cw + x];
            integral[(y + 1) * iw + x + 1] = integral[y * iw + x + 1] + row;
        }
    }
    let r = ((dpi / 6.0) as usize / s).max(2);
    let mut local = vec![0u8; cw * ch];
    for y in 0..ch {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(ch));
        for x in 0..cw {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(cw));
            let a = integral[y1 * iw + x1] + integral[y0 * iw + x0] - integral[y0 * iw + x1] - integral[y1 * iw + x0];
            local[y * cw + x] = (a / ((y1 - y0) * (x1 - x0)) as u32) as u8;
        }
    }
    let mut ink = vec![0u8; w * h];
    for y in 0..h {
        let lr = (y / s) * cw;
        for x in 0..w {
            let m = local[lr + x / s] as i32;
            let v = g[y * w + x] as i32;
            ink[y * w + x] = (v * 100 < m * 92 && m - v > 28) as u8;
        }
    }
    clear_pictures(g, &mut ink, w, h, ((dpi / 4.0).round() as usize).max(16));
    // A black pixel with no black neighbour is a speck.
    for y in 0..h {
        for x in 0..w {
            if ink[y * w + x] == 0 {
                continue;
            }
            let lonely = (y.saturating_sub(1)..(y + 2).min(h)).all(|yy| (x.saturating_sub(1)..(x + 2).min(w)).all(|xx| (xx == x && yy == y) || ink[yy * w + xx] == 0));
            if lonely {
                ink[y * w + x] = 0;
            }
        }
    }
    ink
}

/// Photographs and shaded boxes out of the ink: `b` x `b` blocks more than 40% ink, unless they are
/// black on white all the same (`two_level`: a QR or bar code, big bold characters, a black table
/// head). Dense blocks that touch are one object and are judged together, so no seam crosses it.
fn clear_pictures(g: &[u8], ink: &mut [u8], w: usize, h: usize, b: usize) {
    let (bw, bh) = (w.div_ceil(b), h.div_ceil(b));
    let rows = |c: usize| (c / bw * b..(c / bw * b + b).min(h)).map(move |y| y * w + c % bw * b..y * w + (c % bw * b + b).min(w));
    let mut dense: Vec<bool> = (0..bw * bh).map(|c| rows(c).map(|r| ink[r].iter().map(|&v| v as usize).sum::<usize>()).sum::<usize>() * 100 > rows(c).map(|r| r.len()).sum::<usize>() * 40).collect();
    for s in 0..bw * bh {
        if !dense[s] {
            continue;
        }
        dense[s] = false;
        let (mut group, mut i) = (vec![s], 0);
        while i < group.len() {
            let (x, y) = (group[i] % bw, group[i] / bw);
            for yy in y.saturating_sub(1)..(y + 2).min(bh) {
                for xx in x.saturating_sub(1)..(x + 2).min(bw) {
                    if std::mem::take(&mut dense[yy * bw + xx]) {
                        group.push(yy * bw + xx);
                    }
                }
            }
            i += 1;
        }
        match two_level(g, group.iter().flat_map(|&c| rows(c))) {
            None => group.iter().flat_map(|&c| rows(c)).for_each(|r| ink[r].fill(0)),
            Some(None) => {}
            // Print: cut between its tones (a little to the light, so a lone blurred module stays), so a
            // code's modules aren't run together by their soft edges. The blocks around it too.
            Some(Some(mid)) => {
                let around = |c: usize| (c / bw).saturating_sub(1)..(c / bw + 2).min(bh);
                let mut inside = vec![false; bw * bh];
                group.iter().for_each(|&c| inside[c] = true);
                let near: std::collections::HashSet<usize> = group.iter().flat_map(|&c| around(c).flat_map(move |y| ((c % bw).saturating_sub(1)..(c % bw + 2).min(bw)).map(move |x| y * bw + x))).filter(|c| !inside[*c]).collect();
                let near: Vec<usize> = near.into_iter().filter(|&c| two_level(g, rows(c)).is_some()).collect();
                for r in group.iter().chain(&near).flat_map(|&c| rows(c)) {
                    for i in r {
                        ink[i] = (g[i] < mid) as u8;
                    }
                }
            }
        }
    }
}

/// Whether the pixels of `g` in `rows` are print: all dark, or nearly all near one of two tones far
/// apart (a scan's noise and blur widen both), in marks wider than a halftone's dots. None when
/// they aren't; else where to cut between the tones, when there are two.
fn two_level(g: &[u8], rows: impl Iterator<Item = std::ops::Range<usize>> + Clone) -> Option<Option<u8>> {
    let mut hist = [0usize; 256];
    rows.clone().for_each(|r| g[r].iter().for_each(|&v| hist[v as usize] += 1));
    let n: usize = hist.iter().sum();
    let at = |pc: usize| {
        let mut seen = 0;
        hist.iter().position(|&c| {
            seen += c;
            seen * 100 >= n * pc
        })
    };
    let (lo, hi) = (at(5).unwrap_or(0), at(95).unwrap_or(255));
    if hi < 80 {
        return Some(None);
    }
    let range = hi - lo;
    let (dark, light) = (lo + range * 3 / 10, hi - range * 3 / 10);
    if range < 100 || hist[dark + 1..light].iter().sum::<usize>() * 4 > n {
        return None;
    }
    // Changes from one tone to the other along the rows: a fine screen has one every few pixels.
    let mut changes = 0;
    for r in rows {
        let mut was = None;
        for &v in &g[r] {
            let now = if (v as usize) <= dark { Some(false) } else if v as usize >= light { Some(true) } else { was };
            changes += usize::from(was.is_some() && now != was);
            was = now;
        }
    }
    (changes * 100 <= n * 28).then_some(Some((lo + range * 3 / 5) as u8))
}

/// `m` (`w` x `h`) at `nw` x `nh`: a pixel is ink where a third of the pixels it covers are.
fn shrink_ink(m: &[u8], w: usize, h: usize, nw: usize, nh: usize) -> Vec<u8> {
    let mut out = vec![0u8; nw * nh];
    for y in 0..nh {
        let (sy0, sy1) = (y * h / nh, ((y + 1) * h).div_ceil(nh).min(h).max(y * h / nh + 1));
        for x in 0..nw {
            let (sx0, sx1) = (x * w / nw, ((x + 1) * w).div_ceil(nw).min(w).max(x * w / nw + 1));
            let (mut n, mut t) = (0usize, 0usize);
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    t += m[sy * w + sx] as usize;
                    n += 1;
                }
            }
            out[y * nw + x] = (t * 3 >= n) as u8;
        }
    }
    out
}

/// `m` grown by `r` pixels each way (a square).
pub(super) fn dilate(m: &[u8], w: usize, h: usize, r: usize) -> Vec<u8> {
    let mut tmp = vec![0u8; w * h];
    for y in 0..h {
        let row = &m[y * w..(y + 1) * w];
        let mut count: usize = row[..(r + 1).min(w)].iter().map(|&v| v as usize).sum();
        for x in 0..w {
            tmp[y * w + x] = (count > 0) as u8;
            if x + r + 1 < w {
                count += row[x + r + 1] as usize;
            }
            if x >= r {
                count -= row[x - r] as usize;
            }
        }
    }
    let mut out = vec![0u8; w * h];
    let mut cnt = vec![0u16; w];
    for y in 0..(r + 1).min(h) {
        for x in 0..w {
            cnt[x] += tmp[y * w + x] as u16;
        }
    }
    for y in 0..h {
        for x in 0..w {
            out[y * w + x] = (cnt[x] > 0) as u8;
        }
        if y + r + 1 < h {
            for x in 0..w {
                cnt[x] += tmp[(y + r + 1) * w + x] as u16;
            }
        }
        if y >= r {
            for x in 0..w {
                cnt[x] -= tmp[(y - r) * w + x] as u16;
            }
        }
    }
    out
}

/// `nw` x `nh` pixels, each the mean of the source pixels it covers that `skip` leaves out (all of
/// them when there's none); and which of them had any.
pub(super) fn block_means(src: &[u8], skip: Option<&[u8]>, w: usize, h: usize, cc: usize, nw: usize, nh: usize) -> (Vec<u8>, Vec<bool>) {
    let mut out = vec![0u8; nw * nh * cc];
    let mut filled = vec![false; nw * nh];
    for y in 0..nh {
        let (sy0, sy1) = (y * h / nh, ((y + 1) * h).div_ceil(nh).min(h).max(y * h / nh + 1));
        for x in 0..nw {
            let (sx0, sx1) = (x * w / nw, ((x + 1) * w).div_ceil(nw).min(w).max(x * w / nw + 1));
            let mut acc = [0u32; 3];
            let mut n = 0u32;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let i = sy * w + sx;
                    if skip.is_some_and(|s| s[i] != 0) {
                        continue;
                    }
                    for c in 0..cc {
                        acc[c] += src[i * cc + c] as u32;
                    }
                    n += 1;
                }
            }
            if n > 0 {
                for c in 0..cc {
                    out[(y * nw + x) * cc + c] = acc[c].checked_div(n).unwrap_or(0) as u8;
                }
                filled[y * nw + x] = true;
            }
        }
    }
    (out, filled)
}

/// The ink's colour for each `nw` x `nh` block: the mean of the darker half of the ink pixels in it
/// (those at or under their mean brightness); and which blocks had ink.
fn ink_colours(src: &[u8], ink: &[u8], w: usize, h: usize, cc: usize, nw: usize, nh: usize) -> (Vec<u8>, Vec<bool>) {
    let luma = |i: usize| if cc == 3 { (src[i * 3] as u32 * 77 + src[i * 3 + 1] as u32 * 150 + src[i * 3 + 2] as u32 * 29) >> 8 } else { src[i] as u32 };
    let mut out = vec![0u8; nw * nh * cc];
    let mut filled = vec![false; nw * nh];
    for y in 0..nh {
        let (sy0, sy1) = (y * h / nh, ((y + 1) * h).div_ceil(nh).min(h).max(y * h / nh + 1));
        for x in 0..nw {
            let (sx0, sx1) = (x * w / nw, ((x + 1) * w).div_ceil(nw).min(w).max(x * w / nw + 1));
            let (mut n, mut sl) = (0u32, 0u32);
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let i = sy * w + sx;
                    if ink[i] != 0 {
                        n += 1;
                        sl += luma(i);
                    }
                }
            }
            if n == 0 {
                continue;
            }
            let ml = sl / n;
            let (mut acc, mut k) = ([0u32; 3], 0u32);
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let i = sy * w + sx;
                    if ink[i] != 0 && luma(i) <= ml {
                        for c in 0..cc {
                            acc[c] += src[i * cc + c] as u32;
                        }
                        k += 1;
                    }
                }
            }
            let k = k.max(1);
            for c in 0..cc {
                out[(y * nw + x) * cc + c] = (acc[c] / k) as u8;
            }
            filled[y * nw + x] = true;
        }
    }
    (out, filled)
}

/// Pixels with nothing known (`filled` false) take the mean of their known neighbours, ring after
/// ring up to `rounds`; what's left takes the mean of everything known.
pub(super) fn fill_holes(buf: &mut [u8], filled: &[bool], w: usize, h: usize, cc: usize, rounds: usize) {
    let mut known = filled.to_vec();
    if known.iter().all(|&k| k) {
        return;
    }
    for _ in 0..rounds {
        let mut next = known.clone();
        let mut any = false;
        let snapshot = buf.to_vec();
        for y in 0..h {
            for x in 0..w {
                if known[y * w + x] {
                    continue;
                }
                let (mut acc, mut n) = ([0u32; 3], 0u32);
                for yy in y.saturating_sub(1)..(y + 2).min(h) {
                    for xx in x.saturating_sub(1)..(x + 2).min(w) {
                        if known[yy * w + xx] {
                            for c in 0..cc {
                                acc[c] += snapshot[(yy * w + xx) * cc + c] as u32;
                            }
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    for c in 0..cc {
                        buf[(y * w + x) * cc + c] = acc[c].checked_div(n).unwrap_or(0) as u8;
                    }
                    next[y * w + x] = true;
                    any = true;
                }
            }
        }
        known = next;
        if !any || known.iter().all(|&k| k) {
            break;
        }
    }
    if known.iter().all(|&k| k) {
        return;
    }
    let (mut acc, mut n) = ([0u64; 3], 0u64);
    for (i, _) in known.iter().enumerate().filter(|(_, k)| **k) {
        for c in 0..cc {
            acc[c] += buf[i * cc + c] as u64;
        }
        n += 1;
    }
    // Nothing known at all (no ink, for the foreground): black ink on white paper.
    let mean: Vec<u8> = (0..cc).map(|c| acc[c].checked_div(n).unwrap_or(0) as u8).collect();
    for (i, _) in known.iter().enumerate().filter(|(_, k)| !**k) {
        buf[i * cc..(i + 1) * cc].copy_from_slice(&mean);
    }
}

/// Pulp: each black or grey block of ink takes the darkest such colour near it, the ink's own, and a
/// colour near black is black. Coloured blocks keep theirs.
fn flatten_ink(fg: &mut [u8], filled: &[bool], w: usize, h: usize, cc: usize) {
    const R: usize = 4;
    let grey = |p: &[u8]| p.iter().max().unwrap_or(&0) - p.iter().min().unwrap_or(&0) <= 24;
    let mine: Vec<u8> = fg.chunks_exact(cc).zip(filled).map(|(p, &f)| if f && grey(p) { p[cc / 2] } else { 255 }).collect();
    let (mut across, mut near) = (vec![255u8; w * h], vec![255u8; w * h]);
    for y in 0..h {
        for x in 0..w {
            across[y * w + x] = mine[y * w + x.saturating_sub(R)..y * w + (x + R + 1).min(w)].iter().copied().min().unwrap_or(255);
        }
    }
    for y in 0..h {
        for x in 0..w {
            near[y * w + x] = (y.saturating_sub(R)..(y + R + 1).min(h)).map(|yy| across[yy * w + x]).min().unwrap_or(255);
        }
    }
    for (i, p) in fg.chunks_exact_mut(cc).enumerate() {
        if filled[i] && grey(p) {
            p.fill(if near[i] < 48 { 0 } else { near[i] });
        }
    }
}

/// Pulp: how many of the `nw` x `nh` blocks hold both red ink and black.
fn red_over_black(rgb: &[u8], ink: &[u8], w: usize, h: usize, nw: usize, nh: usize) -> usize {
    let mut seen = vec![[0u16; 2]; nw * nh];
    for y in 0..h {
        for x in 0..w {
            if ink[y * w + x] == 0 {
                continue;
            }
            let [r, g, b] = [rgb[(y * w + x) * 3], rgb[(y * w + x) * 3 + 1], rgb[(y * w + x) * 3 + 2]];
            let cell = &mut seen[y * nh / h * nw + x * nw / w];
            if r > 120 && r.saturating_sub(g.max(b)) > 70 {
                cell[0] = cell[0].saturating_add(1);
            } else if r.max(g).max(b) < 90 {
                cell[1] = cell[1].saturating_add(1);
            }
        }
    }
    seen.iter().filter(|c| c[0] >= 3 && c[1] >= 3).count()
}

/// The share of RGB pixels (only those `only` marks, when given) with a spread over 30 between
/// their channels.
fn chroma_share(rgb: &[u8], only: Option<&[bool]>) -> f32 {
    let mut n = 0usize;
    let mut coloured = 0usize;
    for (i, c) in rgb.as_chunks::<3>().0.iter().enumerate() {
        if only.is_some_and(|o| !o[i]) {
            continue;
        }
        n += 1;
        coloured += (c.iter().max().unwrap() - c.iter().min().unwrap() > 30) as usize;
    }
    coloured as f32 / n.max(1) as f32
}

fn to_grey(rgb: &[u8]) -> Vec<u8> {
    rgb.as_chunks::<3>().0.iter().map(|c| ((c[0] as u32 * 77 + c[1] as u32 * 150 + c[2] as u32 * 29) >> 8) as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::{Params, build_with, ink_mask};

    const N: usize = 200;

    fn noise(seed: &mut u32) -> u32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        *seed
    }

    /// The share of a square's pixels that are ink, the square `at` in a white page.
    fn inked(at: impl Fn(usize, usize) -> u8) -> (Vec<u8>, usize) {
        let w = N + 100;
        let g: Vec<u8> = (0..w * w).map(|i| if (50..50 + N).contains(&(i % w)) && (50..50 + N).contains(&(i / w)) { at(i % w - 50, i / w - 50) } else { 255 }).collect();
        let ink = ink_mask(&g, w, w, 200.0);
        let n = ink.iter().map(|&v| v as usize).sum();
        (ink, n)
    }

    /// A code's modules, 6 px, a little over half of them black.
    fn module(x: usize, y: usize) -> bool {
        let mut s = (x / 6 * 7919 + y / 6 * 104_729 + 1) as u32;
        noise(&mut s) % 100 < 55
    }

    #[test]
    fn a_code_stays_in_the_mask_clean_and_scanned() {
        let black = (0..N * N).filter(|i| module(i % N, i / N)).count();
        let (_, n) = inked(|x, y| if module(x, y) { 0 } else { 255 });
        assert!(n * 100 > black * 85, "{n} of {black}");
        // Blurred and speckled, on grey paper.
        let (_, n) = inked(|x, y| {
            let dark = (0..9).filter(|k| module((x + k % 3).saturating_sub(1), (y + k / 3).saturating_sub(1))).count();
            let mut s = (y * N + x + 7) as u32;
            (225 - dark * 195 / 9) as u8 + (noise(&mut s) % 25) as u8 - 12
        });
        assert!(n * 100 > black * 75, "{n} of {black}");
    }

    /// The most ink in a quarter-inch block, percent.
    fn densest(ink: &[u8]) -> usize {
        let w = N + 100;
        (0..w * w / 2500).map(|c| (0..2500).filter(|i| ink[(c / 6 * 50 + i / 50) * w + c % 6 * 50 + i % 50] != 0).count() / 25).max().unwrap()
    }

    #[test]
    fn a_scanner_mask_that_cuts_a_letter_short_gets_the_rest_back() {
        let w = 300;
        // Two upright strokes on grey paper; the mask given holds the upper half of the first.
        let stroke = |x: usize, y: usize| (100..112).contains(&x) && (80..200).contains(&y);
        let mut s = 9;
        let px: Vec<u8> = (0..w * w).map(|i| if stroke(i % w, i / w) || (200..212).contains(&(i % w)) && (80..200).contains(&(i / w)) { 30 } else { 225 + (noise(&mut s) % 17) as u8 - 8 }).collect();
        let given: Vec<u8> = (0..w * w).map(|i| u8::from(stroke(i % w, i / w) && i / w < 140)).collect();
        let p = Params::for_level(72.0, 60);
        let coarse = build_with(&px, w as u32, w as u32, false, 200.0, &p, Some(given.clone())).unwrap();
        assert!(coarse.mask.is_some(), "the mask was encoded again");
        // Nothing cut short: the page's own mask stays.
        let whole: Vec<u8> = (0..w * w).map(|i| u8::from(px[i] < 100)).collect();
        assert!(build_with(&px, w as u32, w as u32, false, 200.0, &p, Some(whole)).is_none_or(|b| b.mask.is_none()));
    }

    #[test]
    fn a_photograph_and_a_gradient_stay_in_the_background() {
        // Smooth tones with grain, mostly darker than the paper around.
        let (ink, _) = inked(|x, y| {
            let mut s = (y * N + x + 3) as u32;
            (20 + (x + y) / 3 + ((x / 23 + y / 17) % 3) * 30 + (noise(&mut s) % 20) as usize) as u8
        });
        assert!(densest(&ink) <= 40, "photograph {}", densest(&ink));
        let (ink, _) = inked(|x, _| (x * 200 / N) as u8);
        assert!(densest(&ink) <= 40, "gradient {}", densest(&ink));
    }
}
