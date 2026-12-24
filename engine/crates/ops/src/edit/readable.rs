// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! Pulp addition: keeping scanned print readable (not in the upstream engine).
//!
//! Two things, both for `mrc`. A scanner's own text mask can miss characters, which then sit in the
//! background layer and are lost when that is scaled down: [`missed_ink`] finds the strokes left
//! there so they join the mask. Whatever print stays in a background (in a shaded box, pale, in a
//! picture), [`background_dpi`] keeps that page's background fine enough to carry it.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

/// Answers already worked out, by what they were asked of. Dropped wholesale when they grow many.
struct Kept<T>(Mutex<Option<HashMap<(u64, u64), T>>>);

impl<T: Clone> Kept<T> {
    const fn new() -> Self {
        Kept(Mutex::new(None))
    }
    fn get_or(&self, key: (u64, u64), make: impl FnOnce() -> T) -> T {
        let lock = || self.0.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(v) = lock().get_or_insert_default().get(&key) {
            return v.clone();
        }
        let v = make();
        let mut all = lock();
        let all = all.get_or_insert_default();
        if all.len() >= 2000 {
            all.clear();
        }
        all.insert(key, v.clone());
        v
    }
}

/// Two hashes of the pixels asked about and their shape.
fn key(parts: &[&[u8]], size: (usize, usize), dpi: f32) -> (u64, u64) {
    let hash = |seed: u64| {
        let mut h = rustc_hash::FxHasher::default();
        h.write_u64(seed);
        parts.iter().for_each(|p| h.write(p));
        (size, dpi.to_bits()).hash(&mut h);
        h.finish()
    };
    (hash(1), hash(0x9e37_79b9_7f4a_7c15))
}

/// The darkest channel, so that red and blue print stand out from paper as black does.
fn darkest(px: &[u8], cc: usize) -> Vec<u8> {
    px.chunks_exact(cc).map(|p| p.iter().copied().min().unwrap_or(255)).collect()
}

/// Each pixel the mean of itself and its neighbours, across and then down.
fn blur3(g: &[u8], w: usize, h: usize) -> Vec<u8> {
    let pass = |src: &[u8], out: &mut [u8], len: usize, step: usize, jump: usize, lines: usize| {
        for l in 0..lines {
            let at = |i: usize| l * jump + i * step;
            for i in 0..len {
                let (a, b, c) = (src[at(i.saturating_sub(1))] as u16, src[at(i)] as u16, src[at((i + 1).min(len - 1))] as u16);
                out[at(i)] = ((a + b + c) / 3) as u8;
            }
        }
    };
    let (mut across, mut down) = (vec![0u8; w * h], vec![0u8; w * h]);
    pass(g, &mut across, w, 1, w, h);
    pass(&across, &mut down, h, w, 1, w);
    down
}

/// The paper's brightness in cells of `cell` pixels: the 80th percentile of each, then the
/// brightest of it and its neighbours, so a cell full of print still knows its paper.
fn paper(g: &[u8], w: usize, h: usize, cell: usize) -> (Vec<u8>, usize) {
    let (cw, ch) = (w.div_ceil(cell), h.div_ceil(cell));
    let mut p = vec![0u8; cw * ch];
    for cy in 0..ch {
        for cx in 0..cw {
            let mut hist = [0u32; 256];
            let mut n = 0;
            for y in cy * cell..((cy + 1) * cell).min(h) {
                for &v in &g[y * w + cx * cell..y * w + ((cx + 1) * cell).min(w)] {
                    hist[v as usize] += 1;
                    n += 1;
                }
            }
            p[cy * cw + cx] = percentile(&hist, n, 80);
        }
    }
    let mut out = vec![0u8; cw * ch];
    for cy in 0..ch {
        for cx in 0..cw {
            out[cy * cw + cx] = (cy.saturating_sub(1)..(cy + 2).min(ch)).flat_map(|y| (cx.saturating_sub(1)..(cx + 2).min(cw)).map(move |x| (x, y))).map(|(x, y)| p[y * cw + x]).max().unwrap_or(255);
        }
    }
    (out, cw)
}

fn percentile(hist: &[u32; 256], n: u32, pc: u32) -> u8 {
    let mut seen = 0;
    for (v, &c) in hist.iter().enumerate() {
        seen += c;
        if seen * 100 >= n * pc {
            return v as u8;
        }
    }
    255
}

/// Below the paper by this much, a pixel may be print.
const SEED: i32 = 45;

/// The strokes of print (text, rules, stamp lettering) that `known` (one byte a pixel, 1 where the
/// mask already shows ink) leaves in the page `px`. Solid and shaded areas, photographs and specks
/// stay out. `None` when there's too little to matter, so the mask can stay byte for byte.
pub(super) fn missed_ink(px: &[u8], w: usize, h: usize, cc: usize, dpi: f32, known: &[u8]) -> Option<Vec<u8>> {
    // A size target encodes each page up to nine times, and an estimate before that: the answer for
    // the same page is kept (only where the strokes are, a few thousand pixels a page).
    static KEPT: Kept<Option<Arc<Vec<u32>>>> = Kept::new();
    let found = KEPT.get_or(key(&[px, known], (w, h), dpi), || {
        find_missed(px, w, h, cc, dpi, known).map(|m| Arc::new((0..m.len() as u32).filter(|&i| m[i as usize] != 0).collect()))
    })?;
    let mut added = vec![0u8; w * h];
    found.iter().for_each(|&i| added[i as usize] = 1);
    Some(added)
}

fn find_missed(px: &[u8], w: usize, h: usize, cc: usize, dpi: f32, known: &[u8]) -> Option<Vec<u8>> {
    // Smoothed: a background coarser than the mask arrives in square steps.
    let g = blur3(&darkest(px, cc), w, h);
    let cell = ((dpi / 12.0) as usize).max(8);
    let (paper, cw) = paper(&g, w, h, cell);
    let near = super::mrc::dilate(known, w, h, ((dpi / 150.0).round() as usize).max(1));
    let diff: Vec<u8> = (0..w * h).map(|i| paper[(i / w / cell) * cw + (i % w) / cell].saturating_sub(g[i])).collect();
    let seed: Vec<bool> = (0..w * h).map(|i| diff[i] as i32 > SEED && near[i] == 0).collect();

    let min_area = ((dpi * dpi / 8000.0) as usize).max(4);
    let thick = ((dpi / 33.0) as usize).max(2);
    let mut label = vec![0u32; w * h];
    let mut added = vec![0u8; w * h];
    let (mut stack, mut comp) = (Vec::new(), Vec::new());
    let mut next = 0u32;
    for s in 0..w * h {
        if !seed[s] || label[s] != 0 {
            continue;
        }
        next += 1;
        label[s] = next;
        stack.push(s);
        comp.clear();
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        while let Some(i) = stack.pop() {
            comp.push(i);
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            for yy in y.saturating_sub(1)..(y + 2).min(h) {
                for xx in x.saturating_sub(1)..(x + 2).min(w) {
                    let j = yy * w + xx;
                    if seed[j] && label[j] == 0 {
                        label[j] = next;
                        stack.push(j);
                    }
                }
            }
        }
        if comp.len() < min_area {
            continue;
        }
        // How dark this shape gets; print is well below its paper.
        let mut hist = [0u32; 256];
        comp.iter().for_each(|&i| hist[diff[i] as usize] += 1);
        let peak = percentile(&hist, comp.len() as u32, 90);
        if peak < 60 {
            continue;
        }
        // A big shape that is also broad is a picture, not a rule or a letter.
        let long = (x1 - x0).max(y1 - y0) + 1;
        if long as f32 > dpi * 0.8 && comp.len() / long > (dpi / 30.0) as usize {
            continue;
        }
        // Not the inside of pale print on a dark ground: a little further out, too, it is light.
        let m2 = ((dpi / 4.0) as usize).max(32);
        let (mut around, mut dim) = (0usize, 0usize);
        for y in (y0.saturating_sub(m2)..(y1 + m2 + 1).min(h)).step_by(2) {
            for x in (x0.saturating_sub(m2)..(x1 + m2 + 1).min(w)).step_by(2) {
                around += 1;
                dim += usize::from(g[y * w + x] < 128);
            }
        }
        if dim * 3 > around {
            continue;
        }
        // Cut half way down to the darkest, so strokes keep their weight.
        let cut = (peak as u32 * 45 / 100).max(30) as u8;
        // Solid areas: much of the shape is far inside it, further than any stroke is wide.
        let body = |j: usize| label[j] == next && diff[j] > cut;
        let inside = comp
            .iter()
            .filter(|&&i| {
                let (x, y) = (i % w, i / w);
                x >= thick && y >= thick && x + thick < w && y + thick < h && [i, i - thick, i + thick, i - thick * w, i + thick * w, i - thick * w - thick, i + thick * w + thick, i - thick * w + thick, i + thick * w - thick].iter().all(|&j| body(j))
            })
            .count();
        if inside * 5 > comp.len() {
            continue;
        }
        // Print sits on paper: around it, most of what isn't print is paper.
        let m = ((dpi / 30.0) as usize).max(4);
        let (mut all, mut plain) = (0usize, 0usize);
        for y in y0.saturating_sub(m)..(y1 + m + 1).min(h) {
            for x in x0.saturating_sub(m)..(x1 + m + 1).min(w) {
                let i = y * w + x;
                if !seed[i] && near[i] == 0 {
                    all += 1;
                    plain += usize::from(diff[i] < 25);
                }
            }
        }
        let bright = paper[(y0 / cell) * cw + x0 / cell] > 150;
        if !bright || plain * 20 < all * 9 {
            continue;
        }
        comp.iter().filter(|&&i| diff[i] > cut).for_each(|&i| added[i] = 1);
    }
    // Where print would cover much of a quarter inch, it is a picture after all.
    let b = ((dpi / 4.0).round() as usize).max(16);
    for by in (0..h).step_by(b) {
        for bx in (0..w).step_by(b) {
            let (ye, xe) = ((by + b).min(h), (bx + b).min(w));
            let count = |m: &[u8]| (by..ye).map(|y| m[y * w + bx..y * w + xe].iter().map(|&v| v as usize).sum::<usize>()).sum::<usize>();
            if count(&added) * 100 > (ye - by) * (xe - bx) * 60 {
                (by..ye).for_each(|y| added[y * w + bx..y * w + xe].fill(0));
            }
        }
    }
    let total: usize = added.iter().map(|&v| v as usize).sum();
    (total >= (dpi * dpi / 2000.0) as usize).then_some(added)
}

/// The coarsest a text mask `ink` (at `dpi`) may be made without its smallest print running
/// together: words are found by closing the gaps between their letters, and the small ones decide.
/// Returns 300 or 200 (dots per inch), or 0 when there's no small print to protect.
pub(super) fn mask_floor(ink: &[u8], w: usize, h: usize, dpi: f32) -> f32 {
    static KEPT: Kept<f32> = Kept::new();
    KEPT.get_or(key(&[ink], (w, h), dpi), || find_floor(ink, w, h, dpi))
}

fn find_floor(ink: &[u8], w: usize, h: usize, dpi: f32) -> f32 {
    // Table rules and underlines taken out first: they tie words into one big shape.
    let ink = &without_rules(ink, w, h, (dpi / 8.0) as usize);
    let r = ((dpi / 60.0).round() as usize).max(2);
    let joined = super::mrc::dilate(ink, w, h, r);
    let mut seen = vec![false; w * h];
    let (mut stack, mut comp) = (Vec::new(), Vec::new());
    // The length of the small words, in inches, by how small (pixels high at 300 dpi).
    let (mut tiny, mut small) = (0.0f32, 0.0f32);
    for s in 0..w * h {
        if joined[s] == 0 || seen[s] {
            continue;
        }
        seen[s] = true;
        stack.push(s);
        comp.clear();
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            if ink[i] != 0 {
                comp.push((x, y));
            }
            for (ok, j) in [(x > 0, i.wrapping_sub(1)), (x + 1 < w, i + 1), (y > 0, i.wrapping_sub(w)), (y + 1 < h, i + w)] {
                if ok && joined[j] != 0 && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        // A word or a line, on a page either way up: much longer than it is high.
        let (bw, bh) = (x1.saturating_sub(x0) + 1, y1.saturating_sub(y0) + 1);
        let (long, short) = (bw.max(bh), bw.min(bh));
        if comp.is_empty() || long * 2 < short * 5 {
            continue;
        }
        // How high it is place by place along its length: a slanting rule's box is high, the
        // rule itself is not.
        let mut span = vec![(usize::MAX, 0); long];
        for &(x, y) in &comp {
            let (along, across) = if bw >= bh { (x - x0, y) } else { (y - y0, x) };
            span[along] = (span[along].0.min(across), span[along].1.max(across));
        }
        let mut high: Vec<usize> = span.iter().filter(|s| s.0 != usize::MAX).map(|s| s.1 - s.0 + 1).collect();
        high.sort_unstable();
        let print = high[high.len() * 4 / 5] as f32;
        // (Lower than this is a row of dots, as in a table of contents, not letters.)
        if print < dpi / 22.0 {
            continue;
        }
        let height = print * 300.0 / dpi;
        let length = long as f32 / dpi;
        if height < 22.0 {
            tiny += length;
        }
        if height < 28.0 {
            small += length;
        }
    }
    // A few inches of it: less is a page number or broken strokes.
    if tiny >= 4.0 {
        300.0
    } else if small >= 4.0 {
        200.0
    } else {
        0.0
    }
}

/// `ink` without its straight runs of `run` pixels or more, across or down.
fn without_rules(ink: &[u8], w: usize, h: usize, run: usize) -> Vec<u8> {
    let mut out = ink.to_vec();
    for (lines, len, step, jump) in [(h, w, 1, w), (w, h, w, 1)] {
        for l in 0..lines {
            let mut from = 0;
            for i in 0..=len {
                if i == len || ink[l * jump + i * step] == 0 {
                    if i - from >= run {
                        (from..i).for_each(|k| out[l * jump + k * step] = 0);
                    }
                    from = i + 1;
                }
            }
        }
    }
    out
}

/// A tile of the background that holds print: dark strokes on something lighter, little between.
struct Tile {
    x: usize,
    y: usize,
    mid: u8,
}

/// The resolutions tried above the one asked for.
const STEPS: [f32; 4] = [72.0, 100.0, 125.0, 150.0];

/// The resolution the background of `px` needs, at least `asked` and never above 150: the lowest at
/// which what looks like print in it (outside `masked`, where the mask shows the ink) still has its
/// shape and contrast.
pub(super) fn background_dpi(px: &[u8], masked: &[u8], w: usize, h: usize, cc: usize, dpi: f32, asked: f32) -> f32 {
    let top = dpi.min(150.0);
    if asked >= top {
        return asked;
    }
    let g = darkest(px, cc);
    let t = ((dpi / 10.0).round() as usize).max(8);
    let mut tiles = Vec::new();
    // Two grids, half a tile apart, so a character on a line between tiles is still seen whole.
    for off in [0, t / 2] {
        for y in (off..h.saturating_sub(t - 1)).step_by(t) {
            for x in (off..w.saturating_sub(t - 1)).step_by(t) {
                let mut hist = [0u32; 256];
                let mut n = 0;
                for yy in y..y + t {
                    for xx in x..x + t {
                        if masked[yy * w + xx] == 0 {
                            hist[g[yy * w + xx] as usize] += 1;
                            n += 1;
                        }
                    }
                }
                if (n as usize) < t * t / 2 {
                    continue;
                }
                let (lo, hi) = (percentile(&hist, n, 4), percentile(&hist, n, 96));
                if hi.saturating_sub(lo) < 60 {
                    continue;
                }
                let sum = |a: u8, b: u8| hist[a as usize..b as usize].iter().sum::<u32>();
                let range = (hi - lo) as u32;
                let (a, b) = (lo + (range * 35 / 100) as u8, lo + (range * 65 / 100) as u8);
                let (dark, between) = (sum(0, a), sum(a, b));
                // Photographs run through every tone; print and paper are two.
                if between * 100 < n * 22 && dark >= 20 && dark * 100 < n * 65 {
                    tiles.push(Tile { x, y, mid: lo + (range / 2) as u8 });
                }
            }
        }
    }
    if tiles.len() < 2 {
        return asked;
    }
    let lost_at = |d: f32| {
        let (bw, bh) = (((w as f32 * d / dpi).round() as usize).max(1), ((h as f32 * d / dpi).round() as usize).max(1));
        let (mut small, filled) = super::mrc::block_means(px, Some(masked), w, h, cc, bw, bh);
        super::mrc::fill_holes(&mut small, &filled, bw, bh, cc, 96);
        let small = darkest(&small, cc);
        // As a viewer draws it: scaled back up, between the samples.
        let at = |x: usize, y: usize| {
            let fx = ((x as f32 + 0.5) * bw as f32 / w as f32 - 0.5).clamp(0.0, (bw - 1) as f32);
            let fy = ((y as f32 + 0.5) * bh as f32 / h as f32 - 0.5).clamp(0.0, (bh - 1) as f32);
            let (x0, y0) = (fx as usize, fy as usize);
            let (x1, y1) = ((x0 + 1).min(bw - 1), (y0 + 1).min(bh - 1));
            let (ax, ay) = (fx - x0 as f32, fy - y0 as f32);
            let row = |y: usize| small[y * bw + x0] as f32 * (1.0 - ax) + small[y * bw + x1] as f32 * ax;
            row(y0) * (1.0 - ay) + row(y1) * ay
        };
        tiles.iter().filter(|tile| {
            // [dark, light]: what they were and what they become.
            let (mut n, mut was, mut now) = ([0.0f32; 2], [0.0f32; 2], [0.0f32; 2]);
            let (mut sb, mut sbb, mut sab, mut sa, mut saa, mut all) = (0.0f32, 0.0, 0.0, 0.0, 0.0, 0.0);
            for y in tile.y..tile.y + t {
                for x in tile.x..tile.x + t {
                    if masked[y * w + x] != 0 {
                        continue;
                    }
                    let (a, b) = (g[y * w + x] as f32, at(x, y));
                    let k = usize::from(g[y * w + x] >= tile.mid);
                    n[k] += 1.0;
                    was[k] += a;
                    now[k] += b;
                    (sa, sb, saa, sbb, sab, all) = (sa + a, sb + b, saa + a * a, sbb + b * b, sab + a * b, all + 1.0);
                }
            }
            if n[0] < 1.0 || n[1] < 1.0 {
                return false;
            }
            let contrast = (now[1] / n[1] - now[0] / n[0]) / (was[1] / n[1] - was[0] / n[0]).max(1.0);
            let (va, vb) = (saa / all - (sa / all).powi(2), sbb / all - (sb / all).powi(2));
            let like = if va > 1.0 && vb > 1.0 { (sab / all - sa / all * sb / all) / (va * vb).sqrt() } else { 0.0 };
            contrast < 0.55 || like < 0.72
        })
        .nth(1)
        .is_some()
    };
    let mut at = asked;
    for d in STEPS.into_iter().map(|d| d.min(top)).filter(|&d| d > asked) {
        if !lost_at(at) {
            break;
        }
        at = d;
    }
    at
}

/// Sub-pixel fringes taken out of black and grey print drawn for a screen (ClearType): each channel
/// is the letter's shape a third of a pixel to the side, so a stroke's left edge comes out orange
/// and its right edge blue, while across the stroke the three channels add up the same. A run of
/// marks along a row that does so, warm where it darkens and cool where it lightens (or the reverse,
/// for BGR screens), becomes grey. Coloured print's channels don't add up the same, and a pixel
/// whose green is far from between its red and blue is colour of its own: both stay. Only a
/// drawing on pure white is looked at, never a scan's grey paper. None unless a third of the runs
/// of marks are such: screen text, and something was changed.
pub(super) fn without_fringes(px: &[u8], w: usize, h: usize) -> Option<Vec<u8>> {
    let white = px.as_chunks::<3>().0.iter().filter(|p| **p == [255; 3]).count();
    if white * 2 < w * h {
        return None;
    }
    let mut out: Option<Vec<u8>> = None;
    let (mut runs, mut hit) = (0usize, 0usize);
    let mark = |p: &[u8; 3]| p.iter().any(|&c| c < 248);
    let dark = |p: &[u8; 3]| p.iter().map(|&c| c as i32).sum::<i32>();
    for (y, row) in px.chunks_exact(w * 3).take(h).enumerate() {
        let row = row.as_chunks::<3>().0;
        let mut x = 0;
        while x < w {
            if !mark(&row[x]) {
                x += 1;
                continue;
            }
            let from = x;
            while x < w && mark(&row[x]) {
                x += 1;
            }
            let (mut sum, mut fringe, mut ordered) = ([0i32; 3], 0i32, 0i32);
            for i in from..x {
                let p = &row[i];
                (0..3).for_each(|c| sum[c] += 255 - p[c] as i32);
                let tint = p[0] as i32 - p[2] as i32;
                if tint.abs() > 24 {
                    fringe += tint.abs();
                    // Darker to the right: the sum of the channels falls.
                    let fall = dark(&row[i.saturating_sub(1)]) - dark(&row[(i + 1).min(w - 1)]);
                    ordered += tint * fall.signum();
                }
            }
            let (lo, hi) = (sum.iter().min().copied().unwrap_or(0), sum.iter().max().copied().unwrap_or(0));
            runs += 1;
            if fringe == 0 || (hi - lo) * 100 > hi * 18 || ordered.abs() * 100 < fringe * 60 {
                continue;
            }
            hit += 1;
            let out = out.get_or_insert_with(|| px.to_vec());
            for i in from..x {
                let [r, g, b] = row[i].map(|c| c as i32);
                if (2 * g - r - b).abs() <= 96 {
                    out[(y * w + i) * 3..][..3].fill(((r + g + b) / 3) as u8);
                }
            }
        }
    }
    // A few runs that happen to look so aren't screen text.
    out.filter(|_| hit >= 200 && hit * 3 >= runs)
}

#[cfg(test)]
mod tests {
    use super::without_fringes;

    const W: usize = 400;
    const H: usize = 60;

    /// A stroke 1.6 px wide at `x`, rows `y`, in `ink`, drawn as ClearType draws it: each channel
    /// covers the pixel a third of a pixel aside.
    fn stroke(px: &mut [u8], x: f32, y: std::ops::Range<usize>, ink: [u8; 3]) {
        for y in y {
            for i in x as usize - 1..x as usize + 4 {
                for c in 0..3 {
                    let from = i as f32 + (c as f32 - 1.0) / 3.0;
                    let cover = ((from + 1.0).min(x + 1.6) - from.max(x)).clamp(0.0, 1.0);
                    let v = &mut px[(y * W + i) * 3 + c];
                    *v = (*v as f32 - cover * (*v as f32 - ink[c] as f32)).round() as u8;
                }
            }
        }
    }

    fn at(px: &[u8], x: usize, y: usize) -> [u8; 3] {
        px[(y * W + x) * 3..][..3].try_into().unwrap()
    }

    fn spread(p: [u8; 3]) -> u8 {
        p.iter().max().unwrap() - p.iter().min().unwrap()
    }

    #[test]
    fn black_screen_text_goes_neutral_and_colour_stays() {
        let mut px = vec![255u8; W * H * 3];
        for n in 0..30 {
            stroke(&mut px, 10.3 + n as f32 * 7.0 + (n % 3) as f32 * 0.33, 0..20, [0, 0, 0]);
        }
        // Red and blue text drawn the same way, a thin green line and a red stamp over black.
        for n in 0..5 {
            stroke(&mut px, 250.4 + n as f32 * 7.0, 0..20, [210, 0, 0]);
            stroke(&mut px, 300.6 + n as f32 * 7.0, 0..20, [0, 40, 180]);
        }
        for y in 0..H {
            px[(y * W + 370) * 3..][..3].copy_from_slice(&[20, 150, 60]);
        }
        for y in 8..12 {
            for x in 60..120 {
                px[(y * W + x) * 3..][..3].copy_from_slice(&[225, 30, 40]);
            }
        }
        let out = without_fringes(&px, W, H).expect("screen text");
        // Black strokes: grey everywhere, still as dark.
        for y in [0, 15] {
            for x in 8..55 {
                assert_eq!(spread(at(&out, x, y)), 0, "{x},{y}: {:?}", at(&out, x, y));
            }
            assert!(at(&out, 11, y)[0] < 60);
        }
        assert!(spread(at(&px, 10, 0)) > 60, "the fixture has fringes");
        // Colour is as it was, byte for byte.
        for y in 0..H {
            for x in 248..W {
                assert_eq!(at(&out, x, y), at(&px, x, y), "{x},{y}");
            }
        }
        for y in 8..12 {
            for x in 60..120 {
                assert_eq!(at(&out, x, y), [225, 30, 40], "stamp {x},{y}");
            }
        }
    }

    #[test]
    fn a_scan_or_a_coloured_drawing_is_left_alone() {
        let mut grey = vec![240u8; W * H * 3];
        let mut red = vec![255u8; W * H * 3];
        for n in 0..50 {
            stroke(&mut grey, 10.3 + n as f32 * 7.0, 0..20, [0, 0, 0]);
            stroke(&mut red, 10.3 + n as f32 * 7.0, 0..20, [210, 0, 0]);
        }
        assert!(without_fringes(&grey, W, H).is_none());
        assert!(without_fringes(&red, W, H).is_none());
    }
}
