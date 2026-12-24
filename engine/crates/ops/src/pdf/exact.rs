// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! Smaller forms of a stream that hold exactly the same data: an ASCII wrapper taken off, a
//! JPEG's Huffman tables rebuilt (jpeg_huffman.rs), and run lengths under Flate for 8-bit
//! images, whose flat runs otherwise use up Flate's 32 KB window.

use super::obj::{Dict, Obj, Ref};
use super::write::deflate;
use std::io::Read;

/// The largest data unpacked here.
const MAX_BYTES: usize = 256 << 20;

/// What a change of filters has to save to be worth it.
const MARGIN: usize = 16;

/// The names in /Filter, when they are given directly.
fn filters(d: &Dict) -> Option<Vec<&[u8]>> {
    match d.get(b"Filter") {
        None => Some(Vec::new()),
        Some(Obj::Name(n)) => Some(vec![n.as_slice()]),
        Some(Obj::Array(a)) => a.iter().map(|o| o.as_name()).collect(),
        _ => None,
    }
}

/// The entry point for a compressing save. `rest` is the save's own repacking, run on the stream
/// without its ASCII wrapper; the smallest of what it gives and the forms here is returned, with
/// `d` set to match, or None to keep the stream as it is. `decoded` gives the stream (as `d` and
/// `data` have it) with its filters applied, up to a size.
pub(crate) fn improve(
    d: &mut Dict,
    data: &[u8],
    level: u32,
    fetch: &dyn Fn(Ref) -> Option<Obj>,
    decoded: &dyn Fn(usize) -> Option<Vec<u8>>,
    rest: impl FnOnce(&mut Dict, &[u8]) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    let mut bare = d.clone();
    let unwrapped = unwrap(&mut bare, data);
    let input = unwrapped.as_deref().unwrap_or(data);
    let mut kept = bare.clone();
    let mut best = rest(&mut kept, input).map(|v| (kept, v));
    let size = best.as_ref().map_or(input.len(), |b| b.1.len());
    let other = jpeg(&bare, input, level).or_else(|| runs(&bare, input, level, fetch, decoded));
    if let Some(o) = other.filter(|o| o.1.len() + MARGIN < size) {
        best = Some(o);
    }
    let (dict, out) = match best {
        Some(b) => b,
        None => (bare, unwrapped?),
    };
    (out.len() < data.len()).then(|| {
        *d = dict;
        out
    })
}

/// The stream without the ASCII85 or ASCIIHex filters it is wrapped in, and `d` to match.
fn unwrap(d: &mut Dict, data: &[u8]) -> Option<Vec<u8>> {
    if d.has(b"F") {
        return None;
    }
    let chain: Vec<Vec<u8>> = filters(d)?.into_iter().map(<[u8]>::to_vec).collect();
    let mut out: Option<Vec<u8>> = None;
    let mut off = 0;
    for f in &chain {
        let inner = out.as_deref().unwrap_or(data);
        let next = match f.as_slice() {
            b"ASCII85Decode" | b"A85" => ascii85(inner),
            b"ASCIIHexDecode" | b"AHx" => ascii_hex(inner),
            _ => break,
        };
        match next {
            Some(n) => out = Some(n),
            None => break,
        }
        off += 1;
    }
    let out = out?;
    let parms: Option<Vec<Obj>> = match d.get(b"DecodeParms") {
        None | Some(Obj::Null) => None,
        Some(Obj::Array(a)) if a.len() == chain.len() => Some(a[off..].to_vec()),
        // One dictionary for one filter, which was the wrapper and takes none.
        Some(Obj::Dict(_)) if chain.len() == 1 => None,
        _ => return None,
    };
    match &chain[off..] {
        [] => {
            d.remove(b"Filter");
        }
        [one] => d.set("Filter", Obj::name(one)),
        more => d.set("Filter", Obj::Array(more.iter().map(|f| Obj::name(f)).collect())),
    }
    match parms.filter(|p| p.iter().any(|o| !matches!(o, Obj::Null))) {
        Some(mut p) if p.len() == 1 => d.set("DecodeParms", p.remove(0)),
        Some(p) => d.set("DecodeParms", Obj::Array(p)),
        None => {
            d.remove(b"DecodeParms");
        }
    }
    Some(out)
}

/// ASCII85 decoded, up to its `~>`; none when it is damaged or has no end.
fn ascii85(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len() / 5 * 4);
    let (mut group, mut n) = (0u64, 0);
    let white = |b: u8| matches!(b, 0 | 9 | 10 | 12 | 13 | 32);
    for (i, &b) in data.iter().enumerate() {
        match b {
            b if white(b) => {}
            b'!'..=b'u' => {
                group = group * 85 + (b - b'!') as u64;
                n += 1;
                if n == 5 {
                    out.extend_from_slice(&u32::try_from(group).ok()?.to_be_bytes());
                    (group, n) = (0, 0);
                }
            }
            b'z' if n == 0 => out.extend_from_slice(&[0; 4]),
            b'~' => {
                if data.get(i + 1) != Some(&b'>') || n == 1 {
                    return None;
                }
                if n > 1 {
                    for _ in n..5 {
                        group = group * 85 + 84;
                    }
                    out.extend_from_slice(&u32::try_from(group).ok()?.to_be_bytes()[..n - 1]);
                }
                return Some(out);
            }
            _ => return None,
        }
        if out.len() > MAX_BYTES {
            return None;
        }
    }
    None
}

/// ASCIIHex decoded, up to its `>`; none when it is damaged or has no end.
fn ascii_hex(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len() / 2);
    let mut high = None;
    for &b in data {
        let v = match b {
            0 | 9 | 10 | 12 | 13 | 32 => continue,
            b'>' => {
                out.extend(high.map(|h| h << 4));
                return Some(out);
            }
            b => (b as char).to_digit(16)? as u8,
        };
        match high.take() {
            Some(h) => out.push(h << 4 | v),
            None => high = Some(v),
        }
    }
    None
}

/// The smallest of a JPEG image as it is, with optimal tables, and either of them in Flate.
fn jpeg(d: &Dict, data: &[u8], level: u32) -> Option<(Dict, Vec<u8>)> {
    if d.name(b"Subtype") != Some(b"Image") {
        return None;
    }
    let chain = filters(d)?;
    let parms = d.get(b"DecodeParms");
    let (plain, parms) = match chain.as_slice() {
        [b"DCTDecode" | b"DCT"] => (std::borrow::Cow::Borrowed(data), match parms {
            Some(Obj::Array(a)) if a.len() == 1 => Some(a[0].clone()),
            Some(Obj::Array(_)) => return None,
            p => p.cloned(),
        }),
        [b"FlateDecode" | b"Fl", b"DCTDecode" | b"DCT"] => {
            let parms = match parms {
                None | Some(Obj::Null) => None,
                Some(Obj::Array(a)) if a.len() == 2 && matches!(a[0], Obj::Null) => Some(a[1].clone()),
                _ => return None,
            };
            let mut plain = Vec::new();
            flate2::read::ZlibDecoder::new(data).take(MAX_BYTES as u64 + 1).read_to_end(&mut plain).ok()?;
            if plain.len() > MAX_BYTES {
                return None;
            }
            (std::borrow::Cow::Owned(plain), parms)
        }
        _ => return None,
    };
    let parms = parms.filter(|p| !matches!(p, Obj::Null));
    let better = super::jpeg_huffman::optimize(&plain);
    let bare = better.as_deref().unwrap_or(&plain);
    // Flate over the smaller of the two, and over the original too: optimal codes can leave
    // Flate less to find.
    let mut packed = deflate(bare, level);
    if better.is_some() {
        let other = deflate(&plain, level);
        if other.len() < packed.len() {
            packed = other;
        }
    }
    let wrapped = packed.len() + 64 < bare.len();
    let out = if wrapped { packed } else { bare.to_vec() };
    let mut d = d.clone();
    if wrapped {
        d.set("Filter", Obj::Array(vec![Obj::name(b"FlateDecode"), Obj::name(b"DCTDecode")]));
    } else {
        d.set("Filter", Obj::name(b"DCTDecode"));
    }
    match parms {
        Some(p) if wrapped => d.set("DecodeParms", Obj::Array(vec![Obj::Null, p])),
        Some(p) => d.set("DecodeParms", p),
        None => {
            d.remove(b"DecodeParms");
        }
    }
    Some((d, out))
}

/// PackBits as /RunLengthDecode reads it: a length byte n below 128 is followed by n + 1 bytes,
/// one above 128 by a byte that stands 257 - n times; 128 ends the data.
fn run_length(samples: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() / 4 + 16);
    let mut from = 0;
    let literal = |out: &mut Vec<u8>, part: &[u8]| {
        for c in part.chunks(128) {
            out.push((c.len() - 1) as u8);
            out.extend_from_slice(c);
        }
    };
    let mut i = 0;
    while i < samples.len() {
        let b = samples[i];
        let n = samples[i..].iter().take(128).take_while(|&&x| x == b).count();
        // Two of a kind save nothing inside a literal.
        if n >= 3 {
            literal(&mut out, &samples[from..i]);
            out.extend_from_slice(&[(257 - n) as u8, b]);
            from = i + n;
        }
        i += n;
    }
    literal(&mut out, &samples[from..]);
    out.push(128);
    out
}

/// Parts of this size, this many, spread over the data, tell whether run lengths will pay.
const PROBE: usize = 64 << 10;
const PROBES: usize = 6;

fn worth_it(samples: &[u8], level: u32) -> bool {
    let sample: Vec<u8> = if samples.len() <= PROBE * PROBES { samples.to_vec() } else { (0..PROBES).flat_map(|i| samples[i * (samples.len() - PROBE) / (PROBES - 1)..][..PROBE].iter().copied()).collect() };
    // A photograph hardly has a run: no need to deflate it to know.
    let runs = run_length(&sample);
    runs.len() * 10 < sample.len() * 9 && deflate(&runs, level).len() * 100 < deflate(&sample, level).len() * 99
}

/// An 8-bit image's samples as run lengths under Flate.
fn runs(d: &Dict, data: &[u8], level: u32, fetch: &dyn Fn(Ref) -> Option<Obj>, decoded: &dyn Fn(usize) -> Option<Vec<u8>>) -> Option<(Dict, Vec<u8>)> {
    let num = |k: &[u8]| d.get(k).and_then(|v| v.as_f64()).map(|v| v as i64);
    if d.name(b"Subtype") != Some(b"Image") || matches!(d.get(b"ImageMask"), Some(Obj::Bool(true))) || num(b"BitsPerComponent") != Some(8) || d.has(b"F") {
        return None;
    }
    let chain = filters(d)?;
    if !chain.iter().all(|f| matches!(*f, b"FlateDecode" | b"Fl" | b"LZWDecode" | b"LZW" | b"RunLengthDecode" | b"RL")) {
        return None;
    }
    let comps = super::predict::components(d.get(b"ColorSpace")?, fetch, 0)?;
    let (w, h) = (usize::try_from(num(b"Width")?).ok()?, usize::try_from(num(b"Height")?).ok()?);
    let len = w.checked_mul(h)?.checked_mul(comps).filter(|n| (1..=MAX_BYTES).contains(n))?;
    let samples = if chain.is_empty() { data.to_vec() } else { decoded(len + 1)? };
    // A short stream is padded as each reader pleases, a long one is left as it is.
    if samples.len() != len || !worth_it(&samples, level) {
        return None;
    }
    let out = deflate(&run_length(&samples), level);
    let mut d = d.clone();
    d.set("Filter", Obj::Array(vec![Obj::name(b"FlateDecode"), Obj::name(b"RunLengthDecode")]));
    d.remove(b"DecodeParms");
    Some((d, out))
}

#[cfg(test)]
#[path = "exact_tests.rs"]
mod tests;
