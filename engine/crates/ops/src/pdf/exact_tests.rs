// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
use super::super::jpeg_huffman::optimize;
use super::*;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::stream::ImageDecodeParams;
use hayro_interpret::hayro_syntax::object::{Object, ObjectIdentifier, Stream};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};

/// What the engine's own reader makes of a stream with these filter entries.
fn read(entries: &str, data: &[u8]) -> Vec<u8> {
    decode(entries, data, (0, 0))
}

fn decode(entries: &str, data: &[u8], size: (u16, u16)) -> Vec<u8> {
    try_decode(entries, data, size).unwrap()
}

fn try_decode(entries: &str, data: &[u8], (width, height): (u16, u16)) -> Option<Vec<u8>> {
    let mut pdf = b"%PDF-1.7\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[]/Count 0>>endobj\n3 0 obj<<".to_vec();
    pdf.extend_from_slice(format!("{entries}/Length {}>>stream\n", data.len()).as_bytes());
    pdf.extend_from_slice(data);
    pdf.extend_from_slice(b"\nendstream endobj\ntrailer<</Root 1 0 R/Size 4>>\n%%EOF");
    let pdf = Pdf::new(pdf).unwrap();
    let s: Stream<'_> = pdf.xref().get::<Object<'_>>(ObjectIdentifier::new(3, 0)).unwrap().into_stream().unwrap();
    let params = ImageDecodeParams { width: width as u32, height: height as u32, ..Default::default() };
    s.decoded_image(&params).ok().map(|r| r.data.into_owned())
}

/// The decoded samples, for a JPEG of `comps` components.
fn samples(j: &[u8], w: u16, h: u16, comps: u8) -> Option<Vec<u8>> {
    let cs = ["", "DeviceGray", "", "DeviceRGB", "DeviceCMYK"][comps as usize];
    try_decode(&format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}/ColorSpace/{cs}/BitsPerComponent 8/Filter/DCTDecode"), j, (w, h))
}

/// Gradients, edges and noise.
fn picture(w: usize, h: usize, c: usize) -> Vec<u8> {
    let mut seed = 7u32;
    (0..w * h * c)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let (x, y, k) = (i / c % w, i / c / w, i % c);
            (x * 3 + y * 2 + k * 70 + if (x / 9 + y / 7) % 2 == 0 { 90 } else { 0 } + (seed >> 27) as usize) as u8
        })
        .collect()
}

fn jpeg_of(w: u16, h: u16, color: ColorType, sampling: SamplingFactor, restart: u16, split: bool, progressive: bool) -> Vec<u8> {
    let c = match color {
        ColorType::Luma => 1,
        ColorType::Rgb => 3,
        _ => 4,
    };
    let mut out = Vec::new();
    let mut e = Encoder::new(&mut out, 85);
    e.set_sampling_factor(sampling);
    e.set_restart_interval(restart);
    // With optimised tables the encoder writes a scan per component.
    e.set_optimized_huffman_tables(split);
    e.set_progressive(progressive);
    e.encode(&picture(w as usize, h as usize, c), w, h, color).unwrap();
    out
}

#[test]
fn same_samples_for_every_sampling_and_restart() {
    use SamplingFactor as S;
    let mut smaller = 0;
    let sizes = [(1, 1), (8, 8), (17, 9), (100, 75), (257, 131)];
    let samplings = [S::F_1_1, S::F_2_1, S::F_1_2, S::F_2_2, S::F_4_1, S::F_4_2, S::F_1_4, S::F_2_4];
    for color in [ColorType::Luma, ColorType::Rgb, ColorType::Cmyk, ColorType::CmykAsYcck] {
        for sampling in samplings {
            for &(w, h) in &sizes {
                for restart in [0, 1, 7] {
                    for split in [false, true] {
                        // The encoder itself can't do 4:1 layouts beside a K channel.
                        let made = std::panic::catch_unwind(|| jpeg_of(w, h, color, sampling, restart, split, false));
                        let Ok(j) = made else { continue };
                        let comps = match color {
                            ColorType::Luma => 1,
                            ColorType::Rgb => 3,
                            _ => 4,
                        };
                        if let Some(out) = optimize(&j) {
                            assert!(out.len() < j.len());
                            assert!(samples(&j, w, h, comps) == samples(&out, w, h, comps), "{w}x{h} {color:?} {sampling:?} {restart} {split}");
                            smaller += 1;
                            // Optimal already.
                            assert!(optimize(&out).is_none());
                        }
                    }
                }
            }
        }
    }
    assert!(smaller > 200, "{smaller}");
}

#[test]
fn other_markers_stay_and_other_kinds_are_refused() {
    let j = jpeg_of(64, 48, ColorType::Cmyk, SamplingFactor::F_1_1, 0, false, false);
    let out = optimize(&j).unwrap();
    let adobe = b"\xff\xee\x00\x0eAdobe";
    assert!(j.windows(9).any(|w| w == adobe) && out.windows(9).any(|w| w == adobe));
    assert!(optimize(&jpeg_of(64, 48, ColorType::Rgb, SamplingFactor::F_2_2, 0, false, true)).is_none(), "progressive");
    let mut trailing = j.clone();
    trailing.push(b'\n');
    assert!(optimize(&trailing).is_none());
    for cut in (0..j.len()).step_by(7).chain([j.len() - 1, j.len() - 2]) {
        assert!(optimize(&j[..cut]).is_none(), "cut at {cut}");
    }
    for marker in [0xc2, 0xc3, 0xc9] {
        let mut other = j.clone();
        let at = other.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
        other[at + 1] = marker;
        assert!(optimize(&other).is_none());
    }
}

#[test]
fn random_damage_does_not_panic() {
    let bases = [
        jpeg_of(40, 33, ColorType::Rgb, SamplingFactor::F_2_2, 3, false, false),
        jpeg_of(40, 33, ColorType::Cmyk, SamplingFactor::F_1_1, 0, true, false),
        jpeg_of(24, 16, ColorType::Luma, SamplingFactor::F_1_1, 1, false, false),
    ];
    let mut seed = 0x9e37_79b9u64;
    let mut next = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for i in 0..12_000 {
        let mut j = bases[i % bases.len()].clone();
        for _ in 0..1 + next(4) {
            // Half the damage in the headers.
            let at = if next(2) == 0 { next(j.len().min(700)) } else { next(j.len()) };
            match next(5) {
                0 => j[at] ^= 1 << next(8),
                1 => j[at] = [0, 0xff, 0xd0, 0xd9, 0xc4, 0xda, 1, 4][next(8)],
                2 => {
                    j.remove(at);
                }
                3 => j.insert(at, next(256) as u8),
                _ => j.truncate(at.max(1)),
            }
        }
        if let Some(out) = optimize(&j) {
            assert!(out.len() < j.len());
        }
    }
    // A header claiming a vast picture ends when the data does.
    let mut vast = bases[0].clone();
    let at = vast.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
    vast[at + 5..at + 9].fill(0xff);
    assert!(optimize(&vast).is_none());
}

#[test]
fn run_lengths_come_back() {
    let back = |s: &[u8]| {
        let r = run_length(s);
        assert_eq!(read("/Filter/RunLengthDecode", &r), s, "{} bytes", s.len());
        assert_eq!(r.last(), Some(&128));
        r
    };
    assert_eq!(back(&[]), [128]);
    for n in [1, 2, 3, 127, 128, 129, 130, 255, 256, 257, 1000] {
        back(&vec![9; n]);
        back(&(0..n).map(|i| i as u8).collect::<Vec<_>>());
        let mut mixed = vec![5; n];
        mixed.extend((0..n).map(|i| (i % 251) as u8));
        mixed.extend([1, 1, 2, 2, 2, 3]);
        back(&mixed);
    }
    let pairs: Vec<u8> = (0..600).map(|i| (i / 2) as u8).collect();
    back(&pairs);
    let noise = picture(300, 40, 1);
    back(&noise);
}

fn dict(filter: Obj, extra: &[(&str, Obj)]) -> Dict {
    let mut d = Dict::new();
    d.set("Subtype", Obj::name(b"Image"));
    d.set("Filter", filter);
    for (k, v) in extra {
        d.set(k, v.clone());
    }
    d
}

fn hex(data: &[u8]) -> Vec<u8> {
    let mut s: String = data.iter().map(|b| format!("{b:02x}")).collect();
    s.push('>');
    s.into_bytes()
}

fn a85(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for c in data.chunks(4) {
        let mut g = [0; 4];
        g[..c.len()].copy_from_slice(c);
        let mut v = u32::from_be_bytes(g);
        let mut d = [0u8; 5];
        for x in d.iter_mut().rev() {
            *x = b'!' + (v % 85) as u8;
            v /= 85;
        }
        out.extend_from_slice(&d[..c.len() + 1]);
        out.push(b'\n');
    }
    out.extend_from_slice(b"~>");
    out
}

#[test]
fn wrappers_come_off() {
    let plain = picture(31, 7, 1);
    for (name, wrapped) in [(b"ASCII85Decode".as_slice(), a85(&plain)), (b"ASCIIHexDecode", hex(&plain))] {
        let mut d = dict(Obj::name(name), &[]);
        assert_eq!(unwrap(&mut d, &wrapped).unwrap(), plain);
        assert!(!d.has(b"Filter"));
        // Both, and a filter under them with its parameters.
        let chain = Obj::Array(vec![Obj::name(b"ASCII85Decode"), Obj::name(name), Obj::name(b"FlateDecode")]);
        let mut d = dict(chain, &[]);
        let twice = a85(&wrapped);
        if name == b"ASCII85Decode" {
            assert_eq!(unwrap(&mut d, &twice).unwrap(), plain);
            assert_eq!(d.name(b"Filter"), Some(b"FlateDecode".as_slice()));
        }
    }
    for bad in [b"abc".as_slice(), b"!!!!!!~>x{", b"v~>", b"!~>", b"uuuuu~>", b"zz", b"0g>"] {
        assert!(ascii85(bad).is_none() || bad == b"!!!!!!~>x{", "{bad:?}");
    }
    assert!(ascii_hex(b"0g>").is_none() && ascii_hex(b"00").is_none());
    assert_eq!(ascii_hex(b"4 1\n4>").unwrap(), [0x41, 0x40]);
    assert_eq!(ascii85(b"z~>").unwrap(), [0; 4]);
}

#[test]
fn the_smallest_form_wins() {
    let none = |_: Ref| None;
    // A wrapped JPEG: the wrapper comes off and the tables are rebuilt.
    let j = jpeg_of(200, 150, ColorType::Rgb, SamplingFactor::F_2_2, 0, false, false);
    let wrapped = a85(&j);
    let mut d = dict(Obj::Array(vec![Obj::name(b"ASCII85Decode"), Obj::name(b"DCTDecode")]), &[]);
    let out = improve(&mut d, &wrapped, 9, &none, &|_| None, |_, _| None).unwrap();
    assert!(out.len() < j.len());
    let filter = if d.name(b"Filter").is_some() { "/Filter/DCTDecode" } else { "/Filter[/FlateDecode/DCTDecode]" };
    assert!(decode(&format!("/Subtype/Image/Width 200/Height 150/ColorSpace/DeviceRGB/BitsPerComponent 8{filter}"), &out, (200, 150)) == samples(&j, 200, 150, 3).unwrap());
    // A flat picture: run lengths under Flate.
    let (w, h) = (900usize, 700usize);
    let mut flat = vec![255u8; w * h * 3];
    let noise = picture(w, h, 3);
    for y in (10..h).step_by(30) {
        flat[y * w * 3..(y + 12) * w * 3].iter_mut().zip(&noise).enumerate().filter(|(i, _)| i / 90 % 4 == 0).for_each(|(_, (a, &b))| *a = b);
    }
    let stored = deflate(&flat, 9);
    let mut d = dict(Obj::name(b"FlateDecode"), &[("Width", Obj::Int(w as i64)), ("Height", Obj::Int(h as i64)), ("BitsPerComponent", Obj::Int(8)), ("ColorSpace", Obj::name(b"DeviceRGB"))]);
    let out = improve(&mut d, &stored, 9, &none, &|_| Some(flat.clone()), |_, _| None).unwrap();
    assert!(out.len() < stored.len());
    assert!(read("/Filter[/FlateDecode/RunLengthDecode]", &out) == flat);
    // Noise is not tried, and nothing to gain keeps the stream.
    assert!(!worth_it(&noise, 9));
    let mut d = dict(Obj::name(b"FlateDecode"), &[]);
    let before = d.clone();
    assert!(improve(&mut d, &stored, 9, &none, &|_| None, |_, _| None).is_none());
    assert!(d == before);
}
