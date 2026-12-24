// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! A scanner's page in layers whose mask missed some characters: they sit in the background, and
//! must still read after the strongest compression.

use pulp_core::*;
use reader_ops::edit::mrc::{Params, build_with};

/// Letter paper at 300 dpi.
const W: usize = 2550;
const H: usize = 3300;

/// A made-up character 44 pixels square, strokes 5 wide.
fn glyph(x: usize, y: usize) -> bool {
    let bar = |a: usize| (a..a + 5).contains(&y);
    bar(2) || bar(19) || bar(37) || (20..25).contains(&x) || (y > 19 && (x.abs_diff(y - 17) < 4))
}

/// Where the characters stand: rows of them, every third one left out of the mask.
fn places() -> Vec<(usize, usize, bool)> {
    let mut out = Vec::new();
    for row in 0..30 {
        for col in 0..32 {
            out.push((200 + col * 66, 250 + row * 90, (row * 7 + col) % 3 == 0));
        }
    }
    out
}

/// One byte a pixel: 1 where a character of the wanted kind has ink.
fn strokes(missed: bool) -> Vec<u8> {
    let mut m = vec![0u8; W * H];
    for (x0, y0, left_out) in places() {
        if left_out == missed {
            for y in 0..44 {
                for x in 0..44 {
                    if glyph(x, y) {
                        m[(y0 + y) * W + x0 + x] = 1;
                    }
                }
            }
        }
    }
    m
}

fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    [format!("<< {dict} /Length {} >>\nstream\n", data.len()).as_bytes(), data, b"\nendstream"].concat()
}

/// Background at 150 dpi holding the missed characters; a black foreground cut by the mask.
fn layered_pdf() -> Vec<u8> {
    let left = strokes(true);
    let bg: Vec<u8> = (0..W / 2 * H / 2)
        .map(|i| {
            let (x, y) = (i % (W / 2) * 2, i / (W / 2) * 2);
            let ink = left[y * W + x] + left[y * W + x + 1] + left[(y + 1) * W + x] + left[(y + 1) * W + x + 1];
            250 - ink * 55
        })
        .collect();
    let fg = vec![20u8; W * H];
    let shown = strokes(false);
    let stride = W.div_ceil(8);
    let mut mask = vec![0xffu8; stride * H];
    for (i, _) in shown.iter().enumerate().filter(|p| *p.1 == 1) {
        mask[i / W * stride + i % W / 8] &= !(0x80 >> (i % W % 8));
    }
    let image = |w: usize, h: usize| format!("/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceGray /BitsPerComponent 8");
    let objs: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /XObject << /Bg 5 0 R /Fg 6 0 R >> >> >>".to_vec(),
        stream("", b"q 612 0 0 792 0 0 cm /Bg Do /Fg Do Q"),
        stream(&image(W / 2, H / 2), &bg),
        stream(&format!("{} /Mask 7 0 R", image(W, H)), &fg),
        stream(&format!("/Type /XObject /Subtype /Image /Width {W} /Height {H} /ImageMask true /BitsPerComponent 1"), &mask),
    ];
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

/// The page's darkness at 200 dpi.
fn drawn(path: &std::path::Path) -> (usize, Vec<u8>) {
    let png = render_page(path, None, 0, 1700).unwrap();
    let mut r = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
    let mut px = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut px).unwrap();
    (info.width as usize, px.chunks(4).map(|p| p[0]).collect())
}

/// How alike the two drawings are in the worst character box.
fn worst(a: &(usize, Vec<u8>), b: &(usize, Vec<u8>)) -> f64 {
    let w = a.0;
    places()
        .into_iter()
        .map(|(x0, y0, _)| {
            let (x0, y0) = (x0 * 2 / 3, y0 * 2 / 3);
            let v: Vec<(f64, f64)> = (y0..y0 + 30).flat_map(|y| (x0..x0 + 30).map(move |x| y * w + x)).map(|i| (a.1[i] as f64, b.1[i] as f64)).collect();
            let n = v.len() as f64;
            let (ma, mb) = (v.iter().map(|p| p.0).sum::<f64>() / n, v.iter().map(|p| p.1).sum::<f64>() / n);
            let dot: f64 = v.iter().map(|p| (p.0 - ma) * (p.1 - mb)).sum();
            let (va, vb): (f64, f64) = (v.iter().map(|p| (p.0 - ma).powi(2)).sum(), v.iter().map(|p| (p.1 - mb).powi(2)).sum());
            dot / (va * vb).sqrt().max(1.0)
        })
        .fold(1.0, f64::min)
}

#[test]
fn characters_the_mask_missed_survive_the_strongest_compression() {
    let dir = TempRoot::new().unwrap();
    let source = dir.path().join("layers.pdf");
    std::fs::write(&source, layered_pdf()).unwrap();
    let original = drawn(&source);
    for (name, mode) in [("smallest", Mode::Smallest), ("floor", Mode::Target { bytes: 1000 })] {
        let r = compress(name, &source, mode, None, &dir.path().join(name), &CancelToken::new(), &|_| {}).unwrap();
        let made = r.output_path.expect("a smaller copy");
        let score = worst(&original, &drawn(&made));
        // Left in a background at 50 to 72 dpi, strokes this thin come out near 0.5.
        assert!(score > 0.8, "{name}: the worst character reads {score:.2}");
    }
}

#[test]
fn a_mask_with_nothing_missing_is_left_alone() {
    let shown = strokes(false);
    let page: Vec<u8> = shown.iter().map(|&v| if v == 1 { 20 } else { 250 }).collect();
    let params = Params::for_level(50.0, 50);
    let built = build_with(&page, W as u32, H as u32, false, 300.0, &params, Some(shown.clone())).unwrap();
    assert!(built.mask.is_none(), "the mask was rewritten");
    let both: Vec<u8> = strokes(true).iter().zip(&page).map(|(&m, &p)| if m == 1 { 30 } else { p }).collect();
    let built = build_with(&both, W as u32, H as u32, false, 300.0, &params, Some(shown)).unwrap();
    assert!(built.mask.is_some(), "the missed characters didn't join the mask");
}
