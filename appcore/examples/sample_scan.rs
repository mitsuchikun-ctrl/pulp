// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! `cargo run --release -p pulp-core --example sample_scan -- out.pdf 3`
//! A made-up scan for tests: each page is one 300 dpi A4 JPEG with printed lines, tinted noisy
//! paper and a red stamp. Nothing in it is anyone's.

use pulp_core::{CancelToken, render_page};
use reader_ops::edit::compress::{self, Level};
use std::sync::Arc;

const W: usize = 2480;
const H: usize = 3508;
const WORDS: &str = "the tide was out by nine and the survey boat moved along north wall counting mooring rings loose stones while harbour clock ran four minutes slow";

fn pdf(objs: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut at = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        at.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(o);
        out.extend_from_slice(b"\nendobj\n");
    }
    let x = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f\r\n", objs.len() + 1).as_bytes());
    at.iter().for_each(|o| out.extend_from_slice(format!("{o:010} 00000 n\r\n").as_bytes()));
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    [format!("<< {dict} /Length {} >>\nstream\n", data.len()).as_bytes(), data, b"\nendstream"].concat()
}

/// The words of one page, as ordinary PDF text.
fn text(page: usize) -> Vec<u8> {
    let words: Vec<&str> = WORDS.split(' ').collect();
    let mut k = page * 7;
    let mut s = format!("BT /F 26 Tf 60 770 Td (Harbour survey, sheet {}) Tj ET\n", page + 1);
    for line in 0..42 {
        let mut t = String::new();
        while t.len() < if line % 9 == 8 { 40 } else { 82 } {
            t.push_str(words[k % words.len()]);
            t.push(' ');
            k += 1;
        }
        let size = if line >= 36 { 8 } else { 11 };
        s.push_str(&format!("BT /F {size} Tf 60 {} Td ({t}) Tj ET\n", 735 - line * 15));
    }
    s.into_bytes()
}

/// The page as a scanner sees it: RGB.
fn scanned(page: usize, temp: &std::path::Path) -> Vec<u8> {
    let plain = pdf(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595.2 841.92] /Contents 4 0 R /Resources << /Font << /F 5 0 R >> >> >>".to_vec(),
        stream("", &text(page)),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>".to_vec(),
    ]);
    std::fs::write(temp, plain).expect("write");
    let png = render_page(temp, None, 0, W as u32).expect("render");
    let mut r = png::Decoder::new(std::io::Cursor::new(png)).read_info().expect("png");
    let mut rgba = vec![0; r.output_buffer_size().expect("size")];
    let info = r.next_frame(&mut rgba).expect("frame");
    let (w, h) = (info.width as usize, info.height as usize);
    let mut seed = 0x2545_f491u32 ^ page as u32;
    let mut out = vec![0; W * H * 3];
    for y in 0..H {
        for x in 0..W {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let grain = (seed % 17) as i32 - 8;
            // Black ink on what the render left clear or white.
            let ink = if x < w && y < h {
                let p = &rgba[(y * w + x) * 4..][..4];
                (255 - p[0] as i32) * p[3] as i32 / 255
            } else {
                0
            };
            let shade = (x * 10 / W) as i32;
            // A round stamp: two rings and three bars.
            let (dx, dy) = (x as f32 - 1750.0, y as f32 - 2650.0);
            let d = dx.hypot(dy);
            let stamp = (262.0..290.0).contains(&d) || (225.0..235.0).contains(&d) || (dx.abs() < 160.0 && (dy + dx * 0.2).abs() % 70.0 < 16.0 && d < 150.0);
            let paper = if stamp && seed % 11 != 0 { [178, 42, 38] } else { [240, 235, 220] };
            for c in 0..3 {
                out[(y * W + x) * 3 + c] = (paper[c] * (255 - ink) / 255 + 30 * ink / 255 - shade + grain).clamp(0, 255) as u8;
            }
        }
    }
    out
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let out = std::path::PathBuf::from(args.next().expect("the PDF to write"));
    let pages: usize = args.next().and_then(|n| n.to_str()?.parse().ok()).unwrap_or(3);
    let temp = out.with_extension("tmp");
    // The pictures go in unpacked; the engine then saves them as JPEG.
    let mut objs = vec![b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(), Vec::new()];
    let mut kids = String::new();
    for page in 0..pages {
        let n = objs.len() + 1;
        kids.push_str(&format!("{n} 0 R "));
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595.2 841.92] /Contents {} 0 R /Resources << /XObject << /Im {} 0 R >> >> >>", n + 1, n + 2).into_bytes());
        objs.push(stream("", b"q 595.2 0 0 841.92 0 0 cm /Im Do Q"));
        objs.push(stream(&format!("/Type /XObject /Subtype /Image /Width {W} /Height {H} /ColorSpace /DeviceRGB /BitsPerComponent 8"), &scanned(page, &temp)));
    }
    objs[1] = format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>").into_bytes();
    std::fs::write(&temp, pdf(&objs)).expect("write");
    let bytes = Arc::new(reader_ops::Bytes::open(&temp).expect("read"));
    let doc = reader_ops::edit::open(bytes, None, Some(&temp)).expect("open");
    reader_ops::edit::mrc::set_enabled(false);
    let made = compress::reduce(&doc, Level::Custom { max_dpi: 305.0, quality: 92 }, &out, &CancelToken::new());
    assert!(made.is_ok_and(|m| m.smaller()), "could not pack the pictures");
    drop(doc);
    std::fs::remove_file(&temp).expect("tidy");
    println!("{}: {pages} pages, {} bytes", out.display(), std::fs::metadata(&out).expect("made").len());
}
