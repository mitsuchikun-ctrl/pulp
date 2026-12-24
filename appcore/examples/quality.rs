// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! Readability checks on compressed scans.
//!
//! - `make <in> <outdir> <mode>...`: compress (`target:BYTES`, `balanced`, `smallest`) into outdir.
//! - `score <orig> <copy> <outdir> [worst]`: score every character block of every page at 200 dpi
//!   against the original, list the worst, and write before/after crops of them.
//! - `page <file> <page> <dpi> <out.png> [x y w h zoom]`: render a page or a part of it.
//! - `layers <file> <page> <outdir>`: the page's images as stored (mask as the fourth channel).

use pulp_core::{CancelToken, Mode, TempRoot, compress, render_page};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const DPI: f32 = 200.0;

struct Img {
    w: usize,
    h: usize,
    cc: usize,
    px: Vec<u8>,
}

fn decode(bytes: &[u8]) -> Img {
    let mut r = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().expect("png");
    let mut px = vec![0; r.output_buffer_size().expect("size")];
    let i = r.next_frame(&mut px).expect("frame");
    Img { w: i.width as usize, h: i.height as usize, cc: i.color_type.samples(), px }
}

fn save(path: &Path, w: usize, h: usize, cc: usize, px: &[u8]) {
    let mut e = png::Encoder::new(std::fs::File::create(path).expect("create"), w as u32, h as u32);
    e.set_color(match cc {
        1 => png::ColorType::Grayscale,
        2 => png::ColorType::GrayscaleAlpha,
        3 => png::ColorType::Rgb,
        _ => png::ColorType::Rgba,
    });
    e.set_depth(png::BitDepth::Eight);
    e.write_header().expect("header").write_image_data(px).expect("data");
}

fn render(path: &Path, page: usize, dpi: f32) -> Img {
    let doc = reader_core::Document::open(path).expect("open");
    let width = (doc.page_size(page).expect("page").w * dpi / 72.0).round() as u32;
    decode(&render_page(path, None, page, width).expect("render"))
}

/// The darkest channel: black and red print both stand out from paper.
fn dark(i: &Img) -> Vec<u8> {
    i.px.chunks(i.cc).map(|p| p[0].min(p[1]).min(p[2])).collect()
}

#[derive(Clone, Copy)]
struct Block {
    score: f32,
    ncc: f32,
    contrast: f32,
    page: usize,
    r: [usize; 4],
}

/// Character-sized blocks of print in `g`: pixels well below the paper around them, joined over
/// small gaps, long runs cut into pieces.
fn blocks(g: &[u8], w: usize, h: usize) -> (Vec<bool>, Vec<[usize; 4]>) {
    let iw = w + 1;
    let mut sum = vec![0u64; iw * (h + 1)];
    for y in 0..h {
        let mut row = 0;
        for x in 0..w {
            row += g[y * w + x] as u64;
            sum[(y + 1) * iw + x + 1] = sum[y * iw + x + 1] + row;
        }
    }
    let r = 24;
    let mut ink = vec![false; w * h];
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
            let m = (sum[y1 * iw + x1] + sum[y0 * iw + x0] - sum[y0 * iw + x1] - sum[y1 * iw + x0]) / ((y1 - y0) * (x1 - x0)) as u64;
            ink[y * w + x] = m as i32 - g[y * w + x] as i32 > 45;
        }
    }
    let mut grown = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            if ink[y * w + x] {
                for yy in y.saturating_sub(2)..(y + 3).min(h) {
                    grown[yy * w + x.saturating_sub(2)..yy * w + (x + 3).min(w)].fill(true);
                }
            }
        }
    }
    let mut seen = vec![false; w * h];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for s in 0..w * h {
        if !grown[s] || seen[s] {
            continue;
        }
        seen[s] = true;
        stack.push(s);
        let mut px = Vec::new();
        while let Some(i) = stack.pop() {
            px.push(i);
            let (x, y) = (i % w, i / w);
            for (ok, j) in [(x > 0, i.wrapping_sub(1)), (x + 1 < w, i + 1), (y > 0, i.wrapping_sub(w)), (y + 1 < h, i + w)] {
                if ok && grown[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        // Cut into cells of at most 40 pixels, about a character of body text.
        let mut cells: std::collections::HashMap<(usize, usize), ([usize; 4], usize)> = Default::default();
        let (x0, y0) = (px.iter().map(|i| i % w).min().unwrap(), px.iter().map(|i| i / w).min().unwrap());
        for &i in px.iter().filter(|&&i| ink[i]) {
            let (x, y) = (i % w, i / w);
            let c = cells.entry(((x - x0) / 40, (y - y0) / 40)).or_insert(([x, y, x, y], 0));
            c.0 = [c.0[0].min(x), c.0[1].min(y), c.0[2].max(x), c.0[3].max(y)];
            c.1 += 1;
        }
        // Specks and hairline slivers say nothing about reading.
        out.extend(cells.values().filter(|(b, n)| *n >= 30 && b[2] - b[0] >= 4 && b[3] - b[1] >= 4).map(|(b, _)| *b));
    }
    out.sort();
    (ink, out)
}

/// How well a block reads in `b` against `a`: the lower of the correlation of the two and the
/// share of the original's ink-to-paper contrast that is left.
fn judge(a: &[u8], b: &[u8], ink: &[bool], w: usize, h: usize, r: [usize; 4]) -> (f32, f32) {
    let r = [r[0].saturating_sub(3), r[1].saturating_sub(3), (r[2] + 4).min(w), (r[3] + 4).min(h)];
    let (mut n, mut sa, mut sb, mut saa, mut sbb, mut sab) = (0.0f64, 0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut ia, mut ib, mut pa, mut pb, mut ni, mut np) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for y in r[1]..r[3] {
        for x in r[0]..r[2] {
            let i = y * w + x;
            let (p, q) = (a[i] as f64, b[i] as f64);
            n += 1.0;
            sa += p;
            sb += q;
            saa += p * p;
            sbb += q * q;
            sab += p * q;
            if ink[i] {
                (ia, ib, ni) = (ia + p, ib + q, ni + 1.0);
            } else {
                (pa, pb, np) = (pa + p, pb + q, np + 1.0);
            }
        }
    }
    let va = saa / n - (sa / n) * (sa / n);
    let vb = sbb / n - (sb / n) * (sb / n);
    let ncc = if va > 1.0 && vb > 1.0 { (sab / n - sa / n * sb / n) / (va * vb).sqrt() } else { 0.0 };
    let before = pa / np.max(1.0) - ia / ni.max(1.0);
    let after = pb / np.max(1.0) - ib / ni.max(1.0);
    // A block that is nearly all ink has no paper to set it against: correlation alone then.
    let contrast = if before > 30.0 && np >= 0.1 * n { (after / before).clamp(0.0, 1.5) } else { 1.0 };
    (ncc as f32, contrast as f32)
}

/// `img`'s rectangle, `zoom` times, into `out` at (ox, oy) of an image `ow` wide.
fn paste(out: &mut [u8], ow: usize, ox: usize, oy: usize, img: &Img, r: [usize; 4], zoom: usize) {
    for y in 0..(r[3] - r[1]) * zoom {
        for x in 0..(r[2] - r[0]) * zoom {
            let (sx, sy) = (r[0] + x / zoom, r[1] + y / zoom);
            if sx < img.w && sy < img.h {
                let s = (sy * img.w + sx) * img.cc;
                let d = ((oy + y) * ow + ox + x) * 3;
                out[d..d + 3].copy_from_slice(&img.px[s..s + 3]);
            }
        }
    }
}

fn score(orig: &Path, copy: &Path, out: &Path, worst: usize) {
    std::fs::create_dir_all(out).expect("out");
    let pages = reader_core::Document::open(orig).expect("open").page_count();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let all = Mutex::new(Vec::<Block>::new());
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| {
                loop {
                    let page = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if page >= pages {
                        break;
                    }
                    let (a, b) = (render(orig, page, DPI), render(copy, page, DPI));
                    let (ga, gb) = (dark(&a), dark(&b));
                    let (ink, found) = blocks(&ga, a.w, a.h);
                    let scored = found.into_iter().map(|r| {
                        let (ncc, contrast) = judge(&ga, &gb, &ink, a.w, a.h, r);
                        Block { score: ncc.min(contrast), ncc, contrast, page, r }
                    });
                    all.lock().unwrap().extend(scored);
                }
            });
        }
    });
    let mut all = all.into_inner().unwrap();
    all.sort_by(|a, b| a.score.total_cmp(&b.score).then(a.page.cmp(&b.page)).then(a.r.cmp(&b.r)));
    let n = all.len();
    let below = |t: f32| all.iter().filter(|b| b.score < t).count();
    let at = |q: f64| all.get((n as f64 * q) as usize).map_or(1.0, |b| b.score);
    println!("blocks {n} | worst {:.3} | 12th {:.3} | 0.1% {:.3} | 1% {:.3} | median {:.3} | below 0.5: {} | below 0.65: {}", at(0.0), all.get(11).map_or(1.0, |b| b.score), at(0.001), at(0.01), at(0.5), below(0.5), below(0.65));
    // The worst blocks with their surroundings, original left, copy right, one per row.
    const Z: usize = 4;
    const CW: usize = 120;
    const CH: usize = 56;
    let shown: Vec<&Block> = all.iter().take(worst).collect();
    let (ow, oh) = (CW * Z * 2 + 12, (CH * Z + 6) * shown.len());
    let mut sheet = vec![255u8; ow * oh * 3];
    for (row, b) in shown.iter().enumerate() {
        let (a, c) = (render(orig, b.page, DPI), render(copy, b.page, DPI));
        let (cx, cy) = ((b.r[0] + b.r[2]) / 2, (b.r[1] + b.r[3]) / 2);
        let (x, y) = (cx.saturating_sub(CW / 2), cy.saturating_sub(CH / 2));
        let r = [x, y, x + CW, y + CH];
        paste(&mut sheet, ow, 0, row * (CH * Z + 6), &a, r, Z);
        paste(&mut sheet, ow, CW * Z + 12, row * (CH * Z + 6), &c, r, Z);
        // The judged block's centre, marked under the right side.
        println!("  {row:2}: page {:2} at {:?} score {:.3} (ncc {:.3}, contrast {:.3})", b.page + 1, b.r, b.score, b.ncc, b.contrast);
    }
    if !shown.is_empty() {
        save(&out.join("worst.png"), ow, oh, 3, &sheet);
    }
}

/// A layered page's mask: width, height, and where the foreground shows.
fn mask_of(file: &Path, page: usize) -> (usize, usize, Vec<bool>) {
    use reader_ops::inspect::{ExtractMode, Inspector, PixelData};
    let bytes = std::sync::Arc::new(reader_ops::Bytes::open(file).expect("open"));
    let insp = Inspector::open(bytes, None).expect("inspect");
    let found = insp.page_images(page - 1, Some(ExtractMode::Decoded), &Mutex::new(HashSet::new())).expect("images");
    found.pixels.into_iter().find_map(|(_, px)| match px {
        PixelData::Raw { width, height, channels: 4, data } => Some((width as usize, height as usize, data.chunks(4).map(|p| p[3] >= 128).collect())),
        _ => None,
    }).expect("a masked image")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = |i: usize| PathBuf::from(&args[i]);
    let num = |i: usize| args[i].parse::<usize>().expect("a number");
    match args[0].as_str() {
        "make" => {
            let out = path(2);
            std::fs::create_dir_all(&out).expect("out");
            let temp = TempRoot::new().expect("temp");
            for arg in &args[3..] {
                let mode = match arg.split_once(':') {
                    Some(("target", n)) => Mode::Target { bytes: n.parse().expect("bytes") },
                    _ if arg == "balanced" => Mode::Balanced,
                    _ if arg == "smallest" => Mode::Smallest,
                    _ => Mode::Lossless,
                };
                let name = arg.replace(':', "-");
                let r = compress("q", &path(1), mode, None, &temp.path().join(&name), &CancelToken::new(), &|_| {}).expect("compress");
                if let Some(p) = &r.output_path {
                    std::fs::copy(p, out.join(format!("{name}.pdf"))).expect("copy");
                }
                println!("{arg}: {} bytes, {} ms, met {:?}, dpi {:?} q {:?} text {:?}{}", r.output_bytes, r.elapsed_ms, r.target_met, r.dpi, r.quality, r.text_dpi, if r.output_path.is_none() { " (not smaller)" } else { "" });
            }
        }
        "score" => score(&path(1), &path(2), &path(3), args.get(4).map_or(12, |_| num(4))),
        "page" => {
            let img = render(&path(1), num(2) - 1, args[3].parse().expect("dpi"));
            if args.len() > 5 {
                let (x, y, w, h, z) = (num(5), num(6), num(7), num(8), num(9));
                let mut out = vec![255u8; w * z * h * z * 3];
                paste(&mut out, w * z, 0, 0, &img, [x, y, x + w, y + h], z);
                save(&path(4), w * z, h * z, 3, &out);
            } else {
                save(&path(4), img.w, img.h, img.cc, &img.px);
            }
        }
        "layers" => {
            use reader_ops::inspect::{ExtractMode, Inspector, PixelData};
            let bytes = std::sync::Arc::new(reader_ops::Bytes::open(path(1)).expect("open"));
            let insp = Inspector::open(bytes, None).expect("inspect");
            let found = insp.page_images(num(2) - 1, Some(ExtractMode::Decoded), &Mutex::new(HashSet::new())).expect("images");
            for i in &found.images {
                println!("{} {}x{} {:?} masked {} stencil {}", i.id, i.width, i.height, i.filters, i.masked, i.stencil);
            }
            std::fs::create_dir_all(path(3)).expect("out");
            for (id, px) in found.pixels {
                if let PixelData::Raw { width, height, channels, data } = px {
                    println!("pixels {id}: {width}x{height}x{channels}");
                    save(&path(3).join(format!("{}.png", id.replace(' ', "-"))), width as usize, height as usize, channels as usize, &data);
                }
            }
        }
        // `masks <orig> <copy> <page> <out.png>`: the mask's pixels in black, those added in red.
        "masks" => {
            let (a, b) = (mask_of(&path(1), num(3)), mask_of(&path(2), num(3)));
            assert_eq!((a.0, a.1), (b.0, b.1), "the masks differ in size");
            let px: Vec<u8> = a.2.iter().zip(&b.2).flat_map(|(&was, &is)| match (was, is) {
                (true, _) => [0, 0, 0],
                (false, true) => [230, 0, 0],
                _ => [255, 255, 255],
            }).collect();
            println!("mask pixels {} -> {}", a.2.iter().filter(|&&v| v).count(), b.2.iter().filter(|&&v| v).count());
            save(&path(4), a.0, a.1, 3, &px);
        }
        // `one <in> <page> <out.pdf>`: that page alone.
        "one" => {
            use reader_ops::edit::{self, AssembleOptions, Op, Pick, SaveMode, SaveOptions};
            let bytes = std::sync::Arc::new(reader_ops::Bytes::open(path(1)).expect("open"));
            let mut doc = edit::open(bytes, None, None).expect("open");
            doc.apply(Op::SetPages { picks: vec![Pick { source: 0, page: num(2) - 1, rotate: 0 }], options: AssembleOptions::default() }).expect("pick");
            doc.save(&path(3), false, &SaveOptions { mode: SaveMode::Rewrite, ..Default::default() }).expect("save");
        }
        other => panic!("unknown {other}"),
    }
}
