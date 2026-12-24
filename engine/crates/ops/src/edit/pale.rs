// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! Pale and small coloured detail on a page drawn by software (pure white paper): pale lettering,
//! a pale ring of a logo. Too light for the text mask, it stays in the background, which is made
//! coarse and smears it. Two measured rules, for plain pictures only (never a scan's paper):
//!
//! - [`leave_fragments`]: a pale mark the mask holds only bits of goes wholly to the background.
//! - [`hold`]: the background as built is decoded, scaled back up and compared with the page
//!   outside the mask, block by block; where fine detail is lost it is made finer until it holds.

/// Darkness (255 less the darkest channel) from which a pixel is a mark on white paper.
const MARK: u8 = 32;
/// A mark whose darkest pixels stay under this darkness is pale.
const PALE: u8 = 200;
/// A block's detail is lost when this share of it is left over after the background: stricter at a
/// level that keeps 150 dpi (pale lettering is to be read) than at one that asks for less.
const LOSS_KEPT: f32 = 0.25;
const LOSS_SMALL: f32 = 0.35;
/// Blocks of lost detail a page may have before its background is stepped up.
const LOST: usize = 4;

fn darkness(rgb: &[u8], cc: usize) -> Vec<u8> {
    rgb.chunks_exact(cc).map(|p| 255 - p.iter().copied().min().unwrap_or(255)).collect()
}

/// Each connected run of the pixels `is` picks, with how many of them `ink` holds.
fn marks(ink: &[u8], w: usize, h: usize, is: impl Fn(usize) -> bool, mut each: impl FnMut(&[usize], usize, &mut Vec<u8>), out: &mut Vec<u8>) {
    let mut seen = vec![false; w * h];
    let mut mark = Vec::new();
    for s in 0..w * h {
        if seen[s] || !is(s) {
            continue;
        }
        seen[s] = true;
        mark.clear();
        mark.push(s);
        let (mut i, mut held) = (0, 0usize);
        while i < mark.len() {
            let p = mark[i];
            i += 1;
            held += usize::from(ink[p] != 0);
            for q in around(p, w, h) {
                if !seen[q] && is(q) {
                    seen[q] = true;
                    mark.push(q);
                }
            }
        }
        each(&mark, held, out);
    }
}

/// The pixel `p` and its eight neighbours.
fn around(p: usize, w: usize, h: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (p % w, p / w);
    (y.saturating_sub(1)..(y + 2).min(h)).flat_map(move |yy| (x.saturating_sub(1)..(x + 2).min(w)).map(move |xx| yy * w + xx))
}

/// Take out of `ink` what lies in a pale mark (a connected run of pale pixels) of which the mask
/// holds less than two thirds, a mark at least a quarter inch long: dashes and specks of a ring or a line would be drawn hard and dark
/// over its smooth rest. The soft edge of anything dark stays as it is, and so do the smaller marks
/// (a letter's hairline is one). True when some was taken.
pub(super) fn leave_fragments(rgb: &[u8], ink: &mut [u8], w: usize, h: usize, cc: usize, dpi: f32) -> bool {
    let long = (dpi / 4.0).round() as usize;
    let d = darkness(rgb, cc);
    let held_by = ink.to_vec();
    let mut taken = false;
    let mut out = ink.to_vec();
    marks(&held_by, w, h, |p| d[p] > MARK && d[p] < PALE, |mark, held, out| {
        let span = |of: fn(usize, usize) -> usize| {
            let (lo, hi) = mark.iter().map(|&p| of(p, w)).fold((usize::MAX, 0), |(lo, hi), v| (lo.min(v), hi.max(v)));
            hi.saturating_sub(lo)
        };
        if held > 0 && held * 3 < mark.len() * 2 && (span(|p, w| p % w) >= long || span(|p, w| p / w) >= long) {
            for &p in mark {
                if out[p] != 0 && around(p, w, h).all(|q| d[q] < PALE) {
                    (out[p], taken) = (0, true);
                }
            }
        }
    }, &mut out);
    ink.copy_from_slice(&out);
    taken
}

/// Whether there is colour enough to be seen (a small logo's): such a page isn't made grey once
/// its pale colour has left the ink, though it covers too little of the page to be counted there.
pub(super) fn coloured(rgb: &[u8], cc: usize) -> bool {
    cc == 3 && rgb.as_chunks::<3>().0.iter().filter(|p| p.iter().max().unwrap_or(&0) - p.iter().min().unwrap_or(&0) > 48).nth(400).is_some()
}

fn decode(jpg: &[u8], gray: bool) -> Option<Vec<u8>> {
    use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    let out = if gray { ColorSpace::Luma } else { ColorSpace::RGB };
    zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(jpg), DecoderOptions::default().jpeg_set_out_colorspace(out)).decode().ok()
}

/// The blocks (about 2 mm) of `rgb` whose fine detail on white `bg` (`bw` x `bh`, encoded at
/// `quality`, drawn back at `w` x `h`) no longer carries: what is left over is more than a share
/// of what was there (`loss` of it). Pixels in `masked` are the mask's to show. None when `bg` can't be encoded.
#[allow(clippy::too_many_arguments)]
fn lost(rgb: &[u8], masked: &[u8], w: usize, h: usize, cc: usize, dpi: f32, bg: &[u8], bw: usize, bh: usize, quality: u8, loss: f32) -> Option<usize> {
    let jpg = super::mrc::jpeg(bg, bw as u32, bh as u32, cc == 1, quality)?;
    let small = decode(&jpg, cc == 1)?;
    if small.len() != bw * bh * cc {
        return None;
    }
    // Where each column falls between the samples, as a viewer draws it.
    let place = |i: usize, n: usize, sn: usize| {
        let f = ((i as f32 + 0.5) * sn as f32 / n as f32 - 0.5).clamp(0.0, (sn - 1) as f32);
        (f as usize, (f as usize + 1).min(sn - 1), f - f.floor())
    };
    let xs: Vec<_> = (0..w).map(|x| place(x, w, bw)).collect();
    let t = ((dpi / 12.0).round() as usize).max(8);
    let mut count = 0;
    for ty in (0..h / t).map(|i| i * t) {
        for tx in (0..w / t).map(|i| i * t) {
            let (mut n, mut white) = (0usize, 0usize);
            let (mut s, mut ss, mut ee) = ([0.0f32; 3], 0.0f32, 0.0f32);
            // Steps between mark and paper along the rows and down the columns.
            let (mut across, mut down) = (0usize, 0usize);
            let marked = |x: usize, y: usize| rgb[(y * w + x) * cc..][..cc].iter().any(|&v| v < 255 - MARK);
            for y in ty..ty + t {
                let (y0, y1, ay) = place(y, h, bh);
                for x in tx..tx + t {
                    let i = y * w + x;
                    across += usize::from(x > tx && marked(x, y) != marked(x - 1, y));
                    down += usize::from(y > ty && marked(x, y) != marked(x, y - 1));
                    if masked[i] != 0 {
                        continue;
                    }
                    let (x0, x1, ax) = xs[x];
                    let px = &rgb[i * cc..][..cc];
                    white += usize::from(px.iter().all(|&v| v >= 232));
                    n += 1;
                    for c in 0..cc {
                        let at = |x: usize, y: usize| small[(y * bw + x) * cc + c] as f32;
                        let now = (at(x0, y0) * (1.0 - ax) + at(x1, y0) * ax) * (1.0 - ay) + (at(x0, y1) * (1.0 - ax) + at(x1, y1) * ax) * ay;
                        let was = px[c] as f32;
                        s[c] += was;
                        ss += was * was;
                        ee += (was - now) * (was - now);
                    }
                }
            }
            // On white paper only (a photograph's or a shade's grain is not detail), with marks
            // that turn both ways (a straight rule, or a corner of two, stays readable coarse).
            if n < t * t / 2 || white * 5 < n || across.min(down) < t || across + down < t * 3 {
                continue;
            }
            let n = n as f32;
            let was = (ss - s[..cc].iter().map(|v| v * v).sum::<f32>() / n) / (n * cc as f32);
            let left = ee / (n * cc as f32);
            count += usize::from(was > 100.0 && left > was * loss);
        }
    }
    Some(count)
}

/// The background for a page: `bg` as built (`bw` x `bh`, to be written at `quality`), or, when
/// it loses fine detail, the coarsest of the finer ones that doesn't, up to the picture's own
/// resolution at quality 80; `bg_dpi` is what the level asked for. Gives the background and the quality to write it at.
#[allow(clippy::too_many_arguments)]
pub(super) fn hold(rgb: &[u8], masked: &[u8], w: usize, h: usize, cc: usize, dpi: f32, bg: Vec<u8>, bw: usize, bh: usize, quality: u8, bg_dpi: f32) -> (Vec<u8>, usize, usize, u8) {
    let loss = if bg_dpi >= 150.0 { LOSS_KEPT } else { LOSS_SMALL };
    let asked = (bg, bw, bh, quality);
    // (Away from the ink: the soft edges and hairlines of letters beside it are the mask's matter.)
    let near = super::mrc::dilate(masked, w, h, ((dpi / 40.0).round() as usize).max(1));
    let count = |b: &(Vec<u8>, usize, usize, u8)| lost(rgb, &near, w, h, cc, dpi, &b.0, b.1, b.2, b.3, loss);
    let Some(first) = count(&asked).filter(|&n| n > LOST) else { return asked };
    let good = quality.max(75);
    let steps = [(100.0, good), (125.0, good), (150.0, good), (dpi, good), (dpi, quality.max(80))];
    let mut last = None;
    for (d, q) in steps {
        let d = f32::min(d, dpi);
        let (nw, nh) = (((w as f32 * d / dpi).round() as usize).max(1), ((h as f32 * d / dpi).round() as usize).max(1));
        if nw < bw || (nw == bw && q <= quality) {
            continue;
        }
        let (mut b, filled) = super::mrc::block_means(rgb, Some(masked), w, h, cc, nw, nh);
        super::mrc::fill_holes(&mut b, &filled, nw, nh, cc, 96);
        let step = (b, nw, nh, q);
        let n = count(&step);
        let held = n.is_some_and(|n| n <= LOST.max(first / 8));
        last = Some(step);
        if held {
            break;
        }
    }
    last.unwrap_or(asked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::mrc::{Built, Params, build};

    const W: usize = 640;
    const PALE_BLUE: [u8; 3] = [215, 228, 240];

    fn dot(px: &mut [u8], x: usize, y: usize, c: [u8; 3]) {
        px[(y * W + x) * 3..][..3].copy_from_slice(&c);
    }

    /// A white page at 192 dpi with small pale "lettering": 2 px strokes in 12 px cells.
    fn lettering() -> Vec<u8> {
        let mut px = vec![255; W * W * 3];
        for (cy, cx) in (0..5).flat_map(|y| (0..16).map(move |x| (200 + y * 16, 200 + x * 14))) {
            for i in 0..10 {
                for j in 0..2 {
                    dot(&mut px, cx + i, cy + j, PALE_BLUE);
                    dot(&mut px, cx + i, cy + 5 + j, PALE_BLUE);
                    dot(&mut px, cx + i, cy + 10 + j, PALE_BLUE);
                    dot(&mut px, cx + 2 + j + (cx / 14 + cy / 16) % 5, cy + i, PALE_BLUE);
                }
            }
        }
        px
    }

    fn ring() -> Vec<u8> {
        let mut px = vec![255; W * W * 3];
        for y in 0..W {
            for x in 0..W {
                let r = ((x as f32 - 320.0).powi(2) + (y as f32 - 320.0).powi(2)).sqrt();
                // Three thin rings close together, as round a logo.
                if [60.0, 68.0, 76.0].iter().any(|&at| (r - at).abs() < 1.0) {
                    dot(&mut px, x, y, PALE_BLUE);
                }
            }
        }
        px
    }

    /// What `built`'s background loses of `px`, in blocks.
    fn left(px: &[u8], built: &Built) -> usize {
        let (bw, bh, gray, ref jpg) = built.bg;
        let mut bg = decode(jpg, gray).unwrap();
        if gray {
            bg = bg.iter().flat_map(|&v| [v; 3]).collect();
        }
        lost(px, &vec![0; W * W], W, W, 3, 192.0, &bg, bw as usize, bh as usize, 100, LOSS_SMALL).unwrap()
    }

    fn built(px: &[u8], dpi: f32, quality: u8) -> Built {
        build(px, W as u32, W as u32, true, 192.0, &Params::for_level(dpi, quality)).unwrap()
    }

    fn width_at(dpi: f32) -> u32 {
        (W as f32 * dpi / 192.0).round() as u32
    }

    #[test]
    fn pale_lettering_and_rings_survive_both_levels() {
        for px in [lettering(), ring()] {
            for (dpi, quality) in [(72.0, 60), (150.0, 75)] {
                let b = built(&px, dpi, quality);
                assert!(left(&px, &b) <= LOST, "{dpi} dpi: {} blocks lost at {} px", left(&px, &b), b.bg.0);
            }
            assert!(built(&px, 72.0, 60).bg.0 > width_at(72.0));
        }
    }

    #[test]
    fn a_grey_picture_is_held_too() {
        let px: Vec<u8> = lettering().chunks_exact(3).map(|p| if p[0] < 255 { 215 } else { 255 }).collect();
        let b = build(&px, W as u32, W as u32, false, 192.0, &Params::for_level(72.0, 60)).unwrap();
        assert!(b.bg.0 > width_at(72.0));
    }

    #[test]
    fn a_blank_page_or_a_scan_is_not_stepped_up() {
        let blank = vec![255; W * W * 3];
        assert_eq!(built(&blank, 72.0, 60).bg.0, width_at(72.0));
        // Grain: paper that is never quite white, speckled as finely as lettering.
        let mut seed = 1u32;
        let grain: Vec<u8> = (0..W * W)
            .flat_map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                [225 + (seed >> 16) as u8 % 25; 3]
            })
            .collect();
        assert!(!crate::edit::drawn::is_drawing(&grain, 3));
        assert_eq!(built(&grain, 72.0, 60).bg.0, width_at(72.0));
    }

    #[test]
    fn bits_of_a_pale_mark_leave_the_mask_and_letters_stay() {
        let mut px = ring();
        let mut ink = vec![0; W * W];
        // Dashes of the middle ring, and a black stroke with a soft edge, all in the mask.
        for x in 318..323 {
            ink[252 * W + x] = 1;
        }
        for y in 500..540 {
            for (x, v) in [(100, 120), (101, 0), (102, 0), (103, 120)] {
                dot(&mut px, x, y, [v; 3]);
                ink[y * W + x] = u8::from(x < 103);
            }
        }
        let letters: Vec<u8> = ink[500 * W..].to_vec();
        assert!(leave_fragments(&px, &mut ink, W, W, 3, 192.0));
        assert!(ink[..500 * W].iter().all(|&v| v == 0));
        assert_eq!(ink[500 * W..], letters[..]);
    }
}
