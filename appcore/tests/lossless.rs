// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! The two lossless repacks: JPEGs wrapped in Flate, and black-and-white soft masks at one bit.

use pulp_core::*;
use reader_ops::pdf::{Obj, Ref};
use std::io::Write;
use std::path::{Path, PathBuf};

const W: u32 = 600;
const H: u32 = 400;

fn flate(data: &[u8], level: u32) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(level));
    e.write_all(data).unwrap();
    e.finish().unwrap()
}

fn jpeg(px: &[u8]) -> Vec<u8> {
    reader_jpegli::Encoder::new(85).encode(px, W, H, reader_jpegli::ColorType::Gray).unwrap()
}

fn flat_jpeg() -> Vec<u8> {
    jpeg(&(0..W * H).map(|i| if i % W < 40 { 30 } else { 230 }).collect::<Vec<_>>())
}

fn noisy_jpeg() -> Vec<u8> {
    let mut seed = 0x2545_f491u32;
    jpeg(&(0..W * H).map(|_| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as u8
    })
    .collect::<Vec<_>>())
}

/// Eight-bit samples of black, `light` and nothing else.
fn marks(light: u8) -> Vec<u8> {
    (0..W * H).map(|i| if ((i % W) / 3 + (i / W) / 5) % 7 < 2 || (i % W * (i % W) + i / W * (i / W)) % 911 < 60 { light } else { 0 }).collect()
}

/// An image object: `entries` besides its size, and its stored bytes.
struct Image {
    entries: String,
    data: Vec<u8>,
}

fn grey(extra: &str, filter: &str, data: Vec<u8>) -> Image {
    Image { entries: format!("/ColorSpace /DeviceGray /BitsPerComponent 8 /Filter {filter} {extra}"), data }
}

/// A page for each of `pages`: (the image drawn, its soft mask), indices into `images`.
fn pdf(images: &[Image], pages: &[(usize, Option<usize>)]) -> Vec<u8> {
    let stream = |dict: &str, data: &[u8]| [format!("<< {dict} /Length {} >>\nstream\n", data.len()).as_bytes(), data, b"\nendstream"].concat();
    let mut objs: Vec<Vec<u8>> = vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(), Vec::new()];
    // The images are objects 3 and on; one drawn with a mask gets its own dictionary.
    let image = |i: &Image, mask: String| stream(&format!("/Type /XObject /Subtype /Image /Width {W} /Height {H} {} {mask}", i.entries), &i.data);
    objs.extend(images.iter().map(|i| image(i, String::new())));
    let mut kids = String::new();
    for &(i, mask) in pages {
        let at = match mask {
            Some(m) => {
                objs.push(image(&images[i], format!("/SMask {} 0 R", 3 + m)));
                objs.len()
            }
            None => 3 + i,
        };
        objs.push(stream("", b"0.6 0.7 1 rg 0 0 600 400 re f q 600 0 0 400 0 0 cm /Im Do Q"));
        let content = objs.len();
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 400] /Contents {content} 0 R /Resources << /XObject << /Im {at} 0 R >> >> >>").into_bytes());
        kids.push_str(&format!("{} 0 R ", objs.len()));
    }
    objs[1] = format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", pages.len()).into_bytes();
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

fn run(dir: &Path, name: &str, source: &Path, mode: Mode) -> JobResult {
    compress(name, source, mode, None, &dir.join(name), &CancelToken::new(), &|_| {}).unwrap()
}

/// `original` through Lossless: the copy (which must be smaller), every page drawing the same.
fn lossless(dir: &TempRoot, original: &[u8]) -> PathBuf {
    let source = dir.path().join("in.pdf");
    std::fs::write(&source, original).unwrap();
    let r = run(dir.path(), "lossless", &source, Mode::Lossless);
    let copy = r.output_path.expect("a smaller copy");
    for page in 0..r.pages {
        assert!(render_page(&source, None, page, W).unwrap() == render_page(&copy, None, page, W).unwrap(), "page {page} changed");
    }
    copy
}

/// A second run stores no picture larger, and draws the same.
fn no_growth(dir: &Path, copy: &Path) {
    let r = run(dir, "twice", copy, Mode::Lossless);
    let Some(twice) = r.output_path else { return };
    for page in 0..r.pages {
        let (a, b) = (drawn(copy, page), drawn(&twice, page));
        assert!(b.len <= a.len && b.mask.map(|m| m.2) <= a.mask.map(|m| m.2), "page {page} grew");
        assert!(render_page(copy, None, page, W).unwrap() == render_page(&twice, None, page, W).unwrap(), "page {page} changed");
    }
}

/// The image a page draws: its dictionary's entry `key`, and the image and soft mask objects.
struct Drawn {
    dict: reader_ops::pdf::Dict,
    len: usize,
    mask: Option<(Ref, reader_ops::pdf::Dict, usize)>,
}

fn drawn(path: &Path, page: usize) -> Drawn {
    let bytes = std::sync::Arc::new(reader_ops::Bytes::open(path).unwrap());
    let doc = reader_ops::edit::open(bytes, None, None).unwrap();
    let dict = |o: &Obj| o.as_dict().cloned().unwrap();
    let p = doc.get_dict(doc.page(page).unwrap()).unwrap();
    let res = dict(&doc.resolve(p.get(b"Resources").unwrap()));
    let x = dict(&doc.resolve(res.get(b"XObject").unwrap()));
    let stream = |r: &Obj| {
        let Obj::Ref(r) = r else { panic!("a reference") };
        let Some(Obj::Stream(s)) = doc.get(*r) else { panic!("a stream") };
        (*r, s.dict.clone(), doc.stream_raw(&s.data).unwrap().len())
    };
    let (_, dict, len) = stream(x.get(b"Im").unwrap());
    let mask = dict.get(b"SMask").map(stream);
    Drawn { dict, len, mask }
}

fn filters(d: &reader_ops::pdf::Dict) -> Vec<String> {
    let name = |o: &Obj| String::from_utf8_lossy(o.as_name().unwrap()).into_owned();
    match d.get(b"Filter") {
        Some(Obj::Array(a)) => a.iter().map(name).collect(),
        Some(o) => vec![name(o)],
        None => Vec::new(),
    }
}

#[test]
fn a_flat_jpeg_is_wrapped_in_flate_and_a_photograph_is_left_alone() {
    let dir = TempRoot::new().unwrap();
    let (flat, noisy) = (flat_jpeg(), noisy_jpeg());
    let parms = "/DecodeParms << /ColorTransform 0 >>";
    let images = [grey("", "/DCTDecode", flat.clone()), grey("", "/DCTDecode", noisy.clone()), grey(parms, "/DCTDecode", flat.clone()), grey("", "[/FlateDecode /DCTDecode]", flate(&flat, 0))];
    let copy = lossless(&dir, &pdf(&images, &[(0, None), (1, None), (2, None), (3, None)]));
    let plain = drawn(&copy, 0);
    assert_eq!(filters(&plain.dict), ["FlateDecode", "DCTDecode"]);
    assert!(plain.len < flat.len() / 2 && !plain.dict.has(b"DecodeParms"));
    let photo = drawn(&copy, 1);
    assert_eq!((filters(&photo.dict), photo.len), (vec!["DCTDecode".to_string()], noisy.len()));
    let parms = drawn(&copy, 2);
    assert!(matches!(parms.dict.get(b"DecodeParms"), Some(Obj::Array(a)) if a.len() == 2 && matches!(a[0], Obj::Null) && matches!(a[1], Obj::Dict(_))));
    // Wrapped already, but poorly: deflated again, not unwrapped.
    let again = drawn(&copy, 3);
    assert_eq!(filters(&again.dict), ["FlateDecode", "DCTDecode"]);
    assert!(again.len < flat.len() / 2);
    // Nothing left to gain the second time.
    no_growth(dir.path(), &copy);
}

#[test]
fn a_black_and_white_soft_mask_goes_to_one_bit_and_stays_a_soft_mask() {
    let dir = TempRoot::new().unwrap();
    let ink = || Image { entries: "/ColorSpace /DeviceGray /BitsPerComponent 8".into(), data: vec![40; (W * H) as usize] };
    let mask = |extra: &str, light| grey(extra, "/FlateDecode", flate(&marks(light), 1));
    let images = [ink(), mask("", 255), mask("/Decode [1 0]", 255), mask("/Matte [0]", 255), mask("/Decode [0 0.5]", 255), mask("", 128), mask("/Interpolate true", 255)];
    let pages = [(0, Some(1)), (0, Some(2)), (0, Some(3)), (0, Some(4)), (0, Some(5)), (0, Some(6)), (0, Some(1))];
    let copy = lossless(&dir, &pdf(&images, &pages));
    for page in [0, 1, 5] {
        let (_, d, _) = drawn(&copy, page).mask.unwrap();
        assert_eq!(filters(&d), ["JBIG2Decode"], "page {page}");
        assert_eq!(d.get(b"BitsPerComponent").and_then(|v| v.as_f64()), Some(1.0));
        assert_eq!(d.name(b"ColorSpace"), Some(&b"DeviceGray"[..]));
        assert!(!d.has(b"ImageMask"));
        assert_eq!(d.has(b"Decode"), page == 1);
        assert_eq!(d.has(b"Interpolate"), page == 5);
    }
    // /Matte, another /Decode and real greys keep their eight bits.
    for page in [2, 3, 4] {
        assert_eq!(drawn(&copy, page).mask.unwrap().1.get(b"BitsPerComponent").and_then(|v| v.as_f64()), Some(8.0), "page {page}");
    }
    // Two pictures with one mask still share it.
    assert_eq!(drawn(&copy, 0).mask.unwrap().0, drawn(&copy, 6).mask.unwrap().0);
    no_growth(dir.path(), &copy);
}

#[test]
fn a_picture_drawn_itself_keeps_its_depth_and_runlength_goes_to_jbig2() {
    let dir = TempRoot::new().unwrap();
    let bits: Vec<u8> = marks(255).chunks(W as usize).flat_map(|row| row.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |b, (i, &v)| b | (v & 0x80) >> i))).collect();
    // Runs of one byte each: a literal per byte.
    let rle: Vec<u8> = bits.iter().flat_map(|&b| [0, b]).chain([128]).collect();
    let one = Image { entries: "/ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /RunLengthDecode".into(), data: rle };
    let eight = grey("", "/FlateDecode", flate(&marks(255), 1));
    let copy = lossless(&dir, &pdf(&[one, eight], &[(0, None), (1, None)]));
    assert_eq!(filters(&drawn(&copy, 0).dict), ["JBIG2Decode"]);
    assert_eq!(drawn(&copy, 1).dict.get(b"BitsPerComponent").and_then(|v| v.as_f64()), Some(8.0));
}

/// The lossy levels never take a re-encode over a smaller lossless copy, a target that lossless
/// meets recompresses nothing, and the estimate is what the run gives.
#[test]
fn the_other_modes_and_the_estimate_see_the_savings() {
    let dir = TempRoot::new().unwrap();
    let images = [grey("", "/DCTDecode", flat_jpeg())];
    let source = dir.path().join("in.pdf");
    std::fs::write(&source, pdf(&images, &[(0, None)])).unwrap();
    let exact = run(dir.path(), "lossless", &source, Mode::Lossless).output_bytes;
    for (name, mode) in [("balanced", Mode::Balanced), ("smallest", Mode::Smallest)] {
        assert!(run(dir.path(), name, &source, mode).output_bytes <= exact, "{name}");
    }
    let target = run(dir.path(), "target", &source, Mode::Target { bytes: exact + exact / 20 });
    assert_eq!((target.output_bytes, target.dpi, target.images), (exact, None, 0));
    let mut figure = None;
    estimate(&source, None, &dir.path().join("estimate"), &CancelToken::new(), &mut |_| {}, &mut |kind, f| {
        if kind == Kind::Lossless {
            figure = Some(f.bytes);
        }
    })
    .unwrap();
    assert_eq!(figure, Some(exact));
}

#[test]
fn a_mask_that_hides_nothing_is_dropped_at_every_level() {
    let dir = TempRoot::new().unwrap();
    let ink = || Image { entries: "/ColorSpace /DeviceGray /BitsPerComponent 8".into(), data: marks(200) };
    let mask = |extra: &str, data: Vec<u8>| grey(extra, "/FlateDecode", flate(&data, 1));
    let full = || vec![255u8; (W * H) as usize];
    let mut nearly = full();
    *nearly.last_mut().unwrap() = 254;
    // A stencil that paints everything: samples 0.
    let stencil = Image { entries: "/ImageMask true /BitsPerComponent 1 /Filter /FlateDecode".into(), data: flate(&vec![0; (W as usize).div_ceil(8) * H as usize], 9) };
    let keyed = Image { entries: "/ColorSpace /DeviceGray /BitsPerComponent 8 /Mask [0 10]".into(), data: marks(200) };
    let images = [ink(), mask("", full()), mask("/Matte [0]", full()), mask("/Decode [1 0]", vec![0; (W * H) as usize]), mask("", nearly), stencil, keyed];
    // The opaque mask is shared by the first and the last page.
    let pages = [(0, Some(1)), (0, Some(2)), (0, Some(3)), (0, Some(4)), (6, Some(1)), (0, Some(1))];
    let mut original = pdf(&images, &pages);
    // And one picture with the stencil as its explicit mask.
    let at = original.windows(9).position(|w| w == b"/SMask 4 ").unwrap();
    original[at..at + 9].copy_from_slice(b"/Mask  8 ");
    let copy = lossless(&dir, &original);
    for page in [0, 1, 2, 4, 5] {
        let d = drawn(&copy, page);
        assert!(!d.dict.has(b"SMask") && !d.dict.has(b"Mask"), "page {page}: {:?}", d.dict);
    }
    assert!(drawn(&copy, 3).mask.is_some(), "one sample short of full is a mask");
}
