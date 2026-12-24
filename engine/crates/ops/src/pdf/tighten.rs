// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! Lossless trims of images. Before anything, masks that hide nothing are dropped
//! (`drop_opaque_masks`): software that draws a page to a picture gives it a soft mask that is
//! opaque everywhere. Then two repacks a compressing save tries besides Flate's own: a JPEG wrapped in
//! Flate where that pays (scanners store mostly flat ones this way; macOS Preview unwraps them when
//! it rewrites a page), and an image of nothing but black and white stored at one bit a pixel
//! (`bilevel`), as scanners store their text masks and Preview, rewriting a page, does not.

use super::EditDoc;
use super::obj::{Dict, Obj, Ref, StreamObj};
use super::write::deflate;
use std::collections::{HashMap, HashSet};
use std::io::Read;

/// The names in /Filter, when they are given directly.
fn filters(d: &Dict) -> Option<Vec<&[u8]>> {
    match d.get(b"Filter") {
        None => Some(Vec::new()),
        Some(Obj::Name(n)) => Some(vec![n.as_slice()]),
        Some(Obj::Array(a)) => a.iter().map(|o| o.as_name()).collect(),
        _ => None,
    }
}

/// Whether a few samples of `data` shrink at all: a photograph's JPEG doesn't, and is left without
/// being deflated whole.
fn shrinks(data: &[u8], level: u32) -> bool {
    const PART: usize = 4 << 10;
    const PARTS: usize = 8;
    let sample: Vec<u8> = if data.len() <= PARTS * PART { data.to_vec() } else { (0..PARTS).flat_map(|i| data[i * (data.len() - PART) / (PARTS - 1)..][..PART].iter().copied()).collect() };
    deflate(&sample, level).len() * 100 < sample.len() * 99
}

/// `data`, a JPEG, in Flate, when that is at least 2% and 64 bytes smaller.
fn wrap(data: &[u8], level: u32) -> Option<Vec<u8>> {
    if !shrinks(data, level) {
        return None;
    }
    let packed = deflate(data, level);
    (packed.len() + (data.len() / 50).max(64) <= data.len()).then_some(packed)
}

/// What a JPEG of these bytes takes in a compressed copy.
pub(crate) fn jpeg_len(data: &[u8]) -> usize {
    wrap(data, 9).map_or(data.len(), |p| p.len())
}

/// A JPEG image's stream repacked, with `d`'s filters set to match: a lone DCTDecode wrapped in
/// Flate, or a wrapped one deflated again where that is smaller (never unwrapped).
pub(crate) fn jpeg(d: &mut Dict, data: &[u8], level: u32) -> Option<Vec<u8>> {
    if d.name(b"Subtype") != Some(b"Image") {
        return None;
    }
    match filters(d)?.as_slice() {
        [b"DCTDecode" | b"DCT"] => {
            let parms = match d.get(b"DecodeParms") {
                None | Some(Obj::Null) => None,
                Some(Obj::Array(a)) if a.len() == 1 => Some(a[0].clone()),
                Some(Obj::Array(_)) => return None,
                Some(p) => Some(p.clone()),
            };
            let packed = wrap(data, level)?;
            d.set("Filter", Obj::Array(vec![Obj::name(b"FlateDecode"), Obj::name(b"DCTDecode")]));
            match parms {
                Some(p) if !matches!(p, Obj::Null) => d.set("DecodeParms", Obj::Array(vec![Obj::Null, p])),
                _ => {
                    d.remove(b"DecodeParms");
                }
            }
            Some(packed)
        }
        [b"FlateDecode" | b"Fl", b"DCTDecode" | b"DCT"] => {
            // Parameters on the Flate step (a predictor) would have to be undone: leave those.
            match d.get(b"DecodeParms") {
                None | Some(Obj::Null) => {}
                Some(Obj::Array(a)) if matches!(a.first(), None | Some(Obj::Null)) => {}
                _ => return None,
            }
            let mut plain = Vec::new();
            flate2::read::ZlibDecoder::new(data).take(1 << 30).read_to_end(&mut plain).ok()?;
            if plain.len() >= 1 << 30 || !plain.ends_with(&[0xff, 0xd9]) {
                return None;
            }
            let packed = deflate(&plain, level);
            (packed.len() + 16 < data.len()).then_some(packed)
        }
        _ => None,
    }
}

/// An image that holds only black and white, stored at one bit a pixel (JBIG2 or G4, whichever is
/// smaller) when that is smaller than `data`: a soft mask (`soft`) of 2 to 16 bits whose samples are
/// all 0 or full (it stays a soft mask), or a one-bit image packed by a filter `bilevel::size`
/// doesn't read (LZW, RunLength, a predictor). /Decode and /Interpolate stay. A picture drawn
/// itself keeps its depth: Quartz resamples a one-bit image differently. A mask with /Matte, a
/// colour key or another /Decode is left alone. `decoded` gives the stream with its filters
/// applied, up to a size.
pub(crate) fn two_level(d: &mut Dict, data: &[u8], level: u32, soft: bool, fetch: &dyn Fn(Ref) -> Option<Obj>, decoded: &dyn Fn(usize) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    if d.name(b"Subtype") != Some(b"Image") {
        return None;
    }
    let chain = filters(d)?;
    if !chain.iter().all(lossless) {
        return None;
    }
    let num = |k: &[u8]| d.get(k).and_then(|v| v.as_f64()).map(|v| v as i64);
    let stencil = matches!(d.get(b"ImageMask"), Some(Obj::Bool(true)));
    let bits = if stencil { 1 } else { num(b"BitsPerComponent")? };
    if !matches!(bits, 1 | 2 | 4 | 8 | 16) {
        return None;
    }
    let resolved = |o: &Obj| match o {
        Obj::Ref(r) => fetch(*r),
        o => Some(o.clone()),
    };
    if bits == 1 {
        // `bilevel` reads these itself.
        if matches!(chain.as_slice(), [] | [b"FlateDecode" | b"Fl"]) && super::bilevel::size(d).is_some() {
            return None;
        }
        // The samples stay as they are, so only their number a pixel matters.
        if !stencil && super::predict::components(d.get(b"ColorSpace")?, fetch, 0) != Some(1) {
            return None;
        }
    } else {
        if !soft || d.has(b"Matte") || d.has(b"SMaskInData") || d.has(b"Mask") || d.get(b"ColorSpace").and_then(resolved)?.as_name() != Some(b"DeviceGray") {
            return None;
        }
        if let Some(v) = d.get(b"Decode") {
            let v: Vec<f64> = resolved(v)?.as_array()?.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
            if v != [0.0, 1.0] && v != [1.0, 0.0] {
                return None;
            }
        }
    }
    let (w, h) = super::bilevel::dims(d)?;
    if w as u64 * h as u64 > super::bilevel::JBIG2_MAX_PIXELS {
        return None;
    }
    let (w, h, bits) = (w as usize, h as usize, bits as usize);
    let (row, packed_row) = ((w * bits).div_ceil(8), w.div_ceil(8));
    let samples = if chain.is_empty() { data.to_vec() } else { decoded(row * h + 1024)? };
    // A short stream is padded as each reader pleases: leave it.
    let samples = samples.get(..row * h)?;
    let packed: Vec<u8> = if bits == 1 {
        samples.to_vec()
    } else {
        let full = |b: u8| b == 0 || b == 255;
        let fine = match bits {
            8 => samples.iter().all(|&b| full(b)),
            16 => samples.as_chunks::<2>().0.iter().all(|s| s[0] == s[1] && full(s[0])),
            // Bytes whose 2- or 4-bit groups are each all ones or all zeros; a row's padding too.
            4 => samples.iter().all(|&b| matches!(b, 0x00 | 0x0f | 0xf0 | 0xff)),
            _ => samples.iter().all(|&b| (b ^ (b >> 1)) & 0x55 == 0),
        };
        if !fine {
            return None;
        }
        let mut out = vec![0u8; packed_row * h];
        for y in 0..h {
            for x in 0..w {
                // A sample's first bit says which of the two it is.
                if samples[y * row + x * bits / 8] << (x * bits % 8) & 0x80 != 0 {
                    out[y * packed_row + x / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        out
    };
    let (filter, parms, out) = match super::bilevel::reencode(&packed, false, w as u32, h as u32) {
        Some(re) => (re.filter, re.parms, re.data),
        None => (b"FlateDecode".as_slice(), None, deflate(&packed, level)),
    };
    if out.len() + 16 >= data.len() {
        return None;
    }
    d.set("Filter", Obj::name(filter));
    match parms {
        Some(p) => d.set("DecodeParms", Obj::Dict(p)),
        None => {
            d.remove(b"DecodeParms");
        }
    }
    if !stencil {
        d.set("BitsPerComponent", Obj::Int(bits.min(1) as i64));
    }
    Some(out)
}

/// The filters that give a stream's samples back exactly.
fn lossless(f: &&[u8]) -> bool {
    matches!(*f, b"FlateDecode" | b"Fl" | b"LZWDecode" | b"LZW" | b"RunLengthDecode" | b"RL" | b"ASCII85Decode" | b"A85" | b"ASCIIHexDecode" | b"AHx")
}

/// Whether `m`, a soft mask (or a `stencil` one), hides nothing: every sample full as /Decode maps
/// it (a stencil's: painted). Read once and no further than the first sample that hides.
fn hides_nothing(d: &EditDoc, m: &StreamObj, stencil: bool) -> bool {
    let md = &m.dict;
    let num = |k: &[u8]| d.dget(md, k).and_then(|v| v.as_f64()).map(|v| v as i64);
    if md.name(b"Subtype") != Some(b"Image") || md.has(b"SMask") || md.has(b"Mask") || matches!(d.dget(md, b"ImageMask"), Some(Obj::Bool(true))) != stencil {
        return false;
    }
    if !stencil && d.dget(md, b"ColorSpace").as_ref().and_then(|c| c.as_name()) != Some(b"DeviceGray") {
        return false;
    }
    let bits = if stencil { Some(1) } else { num(b"BitsPerComponent") };
    let (Some(w), Some(h), Some(bits @ (1 | 2 | 4 | 8 | 16))) = (num(b"Width"), num(b"Height"), bits) else { return false };
    let inverted = match d.dget(md, b"Decode") {
        None => false,
        Some(v) => match v.as_array().map(|a| a.iter().map(|x| x.as_f64()).collect::<Vec<_>>()).as_deref() {
            Some([Some(a), Some(b)]) if *a == 0.0 && *b == 1.0 => false,
            Some([Some(a), Some(b)]) if *a == 1.0 && *b == 0.0 => true,
            _ => return false,
        },
    };
    // A soft mask's full sample is all ones; a stencil paints where the sample is 0.
    let want: u8 = if inverted != stencil { 0 } else { 0xff };
    if w <= 0 || h <= 0 || w.saturating_mul(h) > 1 << 27 {
        return false;
    }
    let (row_bits, h) = (w as usize * bits as usize, h as usize);
    let row = row_bits.div_ceil(8);
    // The bits of a row's last byte that are samples.
    let tail: u8 = 0xff << (row * 8 - row_bits);
    let full = |at: usize, part: &[u8]| {
        part.iter().enumerate().all(|(i, &b)| {
            let used = if (at + i + 1) % row == 0 { tail } else { 0xff };
            (b ^ want) & used == 0
        })
    };
    let Some(chain) = filters(md).filter(|c| c.iter().all(lossless)) else { return false };
    let plain_flate = matches!(chain.as_slice(), [b"FlateDecode" | b"Fl"]) && matches!(md.get(b"DecodeParms"), None | Some(Obj::Null));
    if !plain_flate {
        return d.stream_decoded_bounded(m, row * h + 1024).is_some_and(|v| v.get(..row * h).is_some_and(|v| full(0, v)));
    }
    let Some(data) = d.stream_raw(&m.data) else { return false };
    let mut z = flate2::read::ZlibDecoder::new(&data[..]);
    let mut buf = [0u8; 16 << 10];
    let mut at = 0;
    while at < row * h {
        let n = match z.read(&mut buf) {
            Ok(0) | Err(_) => return false,
            Ok(n) => n.min(row * h - at),
        };
        if !full(at, &buf[..n]) {
            return false;
        }
        at += n;
    }
    true
}

/// Whether `o` holds, at any depth, a graphics state's soft mask (/SMask as a dictionary).
fn state_mask(d: &EditDoc, o: &Obj, depth: u8) -> bool {
    let dict = match o {
        Obj::Dict(x) => x,
        Obj::Stream(s) => &s.dict,
        Obj::Array(a) => return depth < 32 && a.iter().any(|x| state_mask(d, x, depth + 1)),
        _ => return false,
    };
    dict.0.iter().any(|(k, v)| k.as_slice() == b"SMask" && matches!(d.resolve(v), Obj::Dict(_)) || depth < 32 && state_mask(d, v, depth + 1))
}

/// Takes out of `d` the masks that hide nothing: an image's /SMask that is opaque everywhere (and
/// any /Mask it was overriding, which would otherwise come to life), or a /Mask that paints
/// everything. /Matte changes nothing at full alpha: colour = matte + (stored - matte) / 1. Returns
/// the images changed. A document with a graphics state's soft mask keeps every mask: an image's
/// own overrides it.
pub(crate) fn drop_opaque_masks(d: &mut EditDoc) -> HashSet<Ref> {
    let mut seen = HashSet::new();
    let mut queue: Vec<Ref> = d.root().into_iter().collect();
    let mut masked = Vec::new();
    while let Some(r) = queue.pop() {
        if !seen.insert(r) {
            continue;
        }
        let Some(o) = d.get(r) else { continue };
        if state_mask(d, &o, 0) {
            return HashSet::new();
        }
        if let Obj::Stream(s) = &o
            && s.dict.name(b"Subtype") == Some(b"Image")
            && !s.dict.has(b"SMaskInData")
            && (matches!(s.dict.get(b"SMask"), Some(Obj::Ref(_))) || matches!(s.dict.get(b"Mask"), Some(Obj::Ref(_))))
        {
            masked.push(r);
        }
        let mut refs = Vec::new();
        o.refs(&mut refs);
        queue.extend(refs.into_iter().filter(|x| !seen.contains(x)));
    }
    // A mask several images share is read once.
    let mut known: HashMap<(Ref, bool), bool> = HashMap::new();
    let mut out = HashSet::new();
    for r in masked {
        let Some(Obj::Stream(mut s)) = d.get(r) else { continue };
        let (mask, stencil) = match (s.dict.get(b"SMask"), s.dict.get(b"Mask")) {
            (Some(Obj::Ref(m)), _) => (*m, false),
            (None, Some(Obj::Ref(m))) => (*m, true),
            _ => continue,
        };
        let nothing = *known.entry((mask, stencil)).or_insert_with(|| matches!(d.get(mask), Some(Obj::Stream(m)) if hides_nothing(d, &m, stencil)));
        if nothing {
            s.dict.remove(b"SMask");
            s.dict.remove(b"Mask");
            d.set(r, Obj::Stream(s));
            out.insert(r);
        }
    }
    out
}
