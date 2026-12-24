// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! Pulp addition: the text of a page software drew (pure white paper, soft-edged letters), for
//! `mrc`. Cut where a scan is cut, every soft edge would turn black and the letters come out far
//! too heavy; here each is cut half way between its own ink and the paper, and where the source is
//! coarse the mask is made at twice its resolution, from between the pixels.

/// Whether the picture was drawn by software, not scanned: most of it pure white, and most of
/// what is nearly white exactly so (a scan's paper has grain).
pub(super) fn is_drawing(px: &[u8], cc: usize) -> bool {
    let (mut white, mut near, mut n) = (0usize, 0usize, 0usize);
    for p in px.chunks_exact(cc) {
        let low = p.iter().copied().min().unwrap_or(0);
        n += 1;
        white += usize::from(low == 255);
        near += usize::from(low >= 248);
    }
    white * 2 >= n && white * 4 >= near * 3
}

/// The cut inside a code's modules.
const CODE: u8 = 170;

/// A drawn page's ink, cut anew.
pub(super) struct Drawn {
    /// All the ink found, soft edges too: what the background must not hold.
    pub full: Vec<u8>,
    /// The darkest each pixel may be and still not be ink.
    cut: Vec<u8>,
}

impl Drawn {
    /// Takes the pixels of `ink` (found in the brightness `g`) that are paper's side of half way
    /// out of it. For a mask that will be `doubled` the cut is a touch to the ink's side of half
    /// way: filled in between the pixels, the letters otherwise come out heavier than drawn.
    pub fn cut(g: &[u8], ink: &mut [u8], w: usize, h: usize, dpi: f32, doubled: bool) -> Drawn {
        let full = ink.to_vec();
        let mut cut = cuts(g, w, h, dpi, if doubled { 48 } else { 50 });
        keep_codes(&full, &mut cut, w, h, dpi);
        ink.iter_mut().zip(g.iter().zip(&cut)).for_each(|(a, (&v, &t))| *a &= u8::from(v <= t));
        Drawn { full, cut }
    }

    /// The mask at twice the resolution: each quarter of a pixel that `full` has ink in (in a code,
    /// or beside one) is ink when the brightness there, between the pixel and its neighbours, is within the pixel's cut.
    pub fn doubled(&self, g: &[u8], w: usize, h: usize) -> Vec<u8> {
        let near = super::mrc::dilate(&self.full, w, h, 1);
        let mut out = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                // (Beside a code's modules, the pixels between them are looked into too.)
                if self.full[i] == 0 && (self.cut[i] != CODE || near[i] == 0) {
                    continue;
                }
                for (dy, ny) in [(0, y.saturating_sub(1)), (1, (y + 1).min(h - 1))] {
                    for (dx, nx) in [(0, x.saturating_sub(1)), (1, (x + 1).min(w - 1))] {
                        // A quarter of a pixel aside each way: 9, 3, 3 and 1 sixteenths.
                        let v = (g[i] as u32 * 9 + g[y * w + nx] as u32 * 3 + g[ny * w + x] as u32 * 3 + g[ny * w + nx] as u32 + 8) / 16;
                        out[(y * 2 + dy) * w * 2 + x * 2 + dx] = u8::from(v <= self.cut[i] as u32);
                    }
                }
            }
        }
        out
    }
}

/// A code's modules (QR, bar) were cut between their two tones already, and a reader's scanner
/// wants them as they are: where ink fills most of a sixth of an inch, and next to there, no cut.
fn keep_codes(ink: &[u8], cut: &mut [u8], w: usize, h: usize, dpi: f32) {
    let b = ((dpi / 6.0).round() as usize).max(8);
    for by in (0..h).step_by(b) {
        for bx in (0..w).step_by(b) {
            let (ye, xe) = ((by + b).min(h), (bx + b).min(w));
            let inked: usize = (by..ye).map(|y| ink[y * w + bx..y * w + xe].iter().map(|&v| v as usize).sum::<usize>()).sum();
            if inked * 100 > (ye - by) * (xe - bx) * 40 {
                for y in by.saturating_sub(b)..(ye + b).min(h) {
                    cut[y * w + bx.saturating_sub(b)..y * w + (xe + b).min(w)].fill(CODE);
                }
            }
        }
    }
}

/// Each pixel the most (`max`) or least of those up to `r` pixels around it.
fn extreme(g: &[u8], w: usize, h: usize, r: usize, max: bool) -> Vec<u8> {
    let pick = |a: u8, b: u8| if max { a.max(b) } else { a.min(b) };
    let mut across = vec![0u8; w * h];
    for (row, out) in g.chunks_exact(w).zip(across.chunks_exact_mut(w)) {
        for (x, o) in out.iter_mut().enumerate() {
            *o = row[x.saturating_sub(r)..(x + r + 1).min(w)].iter().copied().fold(row[x], pick);
        }
    }
    let mut out = across.clone();
    for y in 0..h {
        for yy in y.saturating_sub(r)..(y + r + 1).min(h) {
            for (o, &a) in out[y * w..(y + 1) * w].iter_mut().zip(&across[yy * w..(yy + 1) * w]) {
                *o = pick(*o, a);
            }
        }
    }
    out
}

/// For each pixel of `g`, `percent` of the way from the ink beside it to the paper. A pixel no neighbour across
/// a line is darker than is the middle of a thin stroke, and is cut by its own darkness, however
/// black the print next to it.
fn cuts(g: &[u8], w: usize, h: usize, dpi: f32, percent: u16) -> Vec<u8> {
    let reach = ((dpi / 100.0).round() as usize).max(1);
    let ink = extreme(g, w, h, reach, false);
    let paper = extreme(g, w, h, reach * 4, true);
    let mut cut = vec![255u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (v, lo, hi) = (g[i], ink[i], paper[i]);
            // Flat all round: inside something solid, left as it was found.
            if hi - lo < 28 {
                continue;
            }
            let mid = (lo as u16 + (hi - lo) as u16 * percent / 100) as u8;
            let ridge = |a: u8, b: u8| v <= a && v <= b && a.max(b) - v >= 24;
            let thin = hi.saturating_sub(v) >= 80 && (ridge(g[i - usize::from(x > 0)], g[i + usize::from(x + 1 < w)]) || ridge(g[if y > 0 { i - w } else { i }], g[if y + 1 < h { i + w } else { i }]));
            cut[i] = if thin { mid.max(((v as u16 + hi as u16) / 2) as u8) } else { mid };
        }
    }
    cut
}

#[cfg(test)]
mod tests {
    use super::{Drawn, is_drawing};
    use crate::edit::mrc::{Params, build_with};

    const W: usize = 400;
    const H: usize = 120;

    /// An upright stroke `wide` pixels across from `x`, rows 20 to 100, in grey `ink`, its edges
    /// as soft as a screen draws them.
    fn stroke(px: &mut [u8], x: f32, wide: f32, ink: u8) {
        for y in 20..100 {
            for i in x as usize..(x + wide) as usize + 1 {
                let cover = ((i as f32 + 1.0).min(x + wide) - (i as f32).max(x)).clamp(0.0, 1.0);
                let v = &mut px[y * W + i];
                *v = (*v as f32 - cover * (*v as f32 - ink as f32)).round() as u8;
            }
        }
    }

    /// The ink as `mrc` finds it on white paper: anything clearly darker than the paper.
    fn found(g: &[u8]) -> Vec<u8> {
        g.iter().map(|&v| u8::from(v < 227)).collect()
    }

    #[test]
    fn soft_edged_print_keeps_its_weight() {
        let mut g = vec![255u8; W * H];
        for n in 0..20 {
            stroke(&mut g, 10.0 + n as f32 * 17.0 + (n % 5) as f32 * 0.2, 2.2, 0);
        }
        let want: f32 = g.iter().map(|&v| (255 - v) as f32 / 255.0).sum();
        let mut ink = found(&g);
        let all = ink.iter().map(|&v| v as f32).sum::<f32>();
        assert!(all / want > 1.3, "the fixture is heavy when cut low: {}", all / want);
        let drawn = Drawn::cut(&g, &mut ink, W, H, 200.0, true);
        let fine = drawn.doubled(&g, W, H).iter().map(|&v| v as f32).sum::<f32>() / 4.0;
        let mut ink = found(&g);
        Drawn::cut(&g, &mut ink, W, H, 200.0, false);
        let coarse = ink.iter().map(|&v| v as f32).sum::<f32>();
        for got in [fine, coarse] {
            assert!((0.85..1.2).contains(&(got / want)), "{}", got / want);
        }
    }

    #[test]
    fn a_thin_grey_stroke_survives_even_beside_black() {
        let mut g = vec![255u8; W * H];
        stroke(&mut g, 100.0, 1.0, 140);
        stroke(&mut g, 200.0, 3.0, 0);
        stroke(&mut g, 204.0, 1.0, 140);
        for double in [false, true] {
            let mut ink = found(&g);
            let drawn = Drawn::cut(&g, &mut ink, W, H, 200.0, double);
            let fine = drawn.doubled(&g, W, H);
            for y in 20..100 {
                for x in [100, 204] {
                    assert_eq!(ink[y * W + x], 1, "{x},{y}");
                    assert_eq!(fine[y * 2 * W * 2 + x * 2] | fine[y * 2 * W * 2 + x * 2 + 1], 1, "{x},{y} doubled");
                }
                assert_eq!(ink[y * W + 203], 0, "the gap stays open");
            }
        }
    }

    #[test]
    fn a_drawn_page_gets_a_mask_twice_as_fine_and_a_scan_does_not() {
        let mut g = vec![255u8; W * H];
        for n in 0..40 {
            stroke(&mut g, 10.0 + n as f32 * 9.0, 2.2, 0);
        }
        // The same print on paper with a scanner's grain.
        let scan: Vec<u8> = g.iter().enumerate().map(|(i, &v)| v.saturating_sub(3 + (i * 7919 % 17) as u8)).collect();
        assert!(is_drawing(&g, 1) && !is_drawing(&scan, 1));
        let size = |px: &[u8], level: Params| build_with(px, W as u32, H as u32, false, 192.0, &level, None).unwrap().mask.map(|m| (m.0, m.1)).unwrap();
        assert_eq!(size(&g, Params::for_level(150.0, 75)), (W as u32 * 2, H as u32 * 2));
        assert_eq!(size(&g, Params::for_level(72.0, 60)), (W as u32, H as u32));
        assert_eq!(size(&scan, Params::for_level(150.0, 75)), (W as u32, H as u32));
    }
}
