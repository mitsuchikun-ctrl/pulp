// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! Pulp: soft coloured things on a page drawn by software (a red stamp, a seal, what is signed over
//! them). Cut into a 1-bit mask and a background, half of such a thing goes to each: ragged edges,
//! thin red characters broken, black strokes over red turned maroon. So each is kept whole in the
//! background, with the black print that touches it, and the background of its page is made at the
//! picture's own resolution and a good quality. Black print elsewhere stays in the mask.
//!
//! Only on pure white paper (never a scan's). A thing is coloured marks that hang together over
//! more than a letter, mostly on white (not a photograph), in uneven tones (not flat coloured text,
//! a rule or a filled box, which the mask and its colours show well).

/// How far apart a pixel's channels are when it is coloured.
const SATURATED: u8 = 30;

/// The background's JPEG quality at least on a page with such a thing.
const QUALITY: u8 = 78;

/// The page's soft coloured things: rectangles `[x0, y0, x1, y1]` in the picture's pixels.
pub(super) struct Soft {
    rects: Vec<[usize; 4]>,
    w: usize,
    dpi: f32,
}

/// Look for soft coloured things on the drawn page `px` (RGB, `w` x `h` at `dpi`). `defringed` is
/// the page with screen text's coloured edges taken out, when it had them: it is what is looked at,
/// and its pixels in the things found are put back as they were.
pub(super) fn find(px: &[u8], defringed: &mut Option<Vec<u8>>, w: u32, h: u32, dpi: f32) -> Option<Soft> {
    let (w, h) = (w as usize, h as usize);
    // Drawn pages only, never a scan's paper.
    if !super::drawn::is_drawing(defringed.as_deref().unwrap_or(px), 3) {
        return None;
    }
    let rects = objects(defringed.as_deref().unwrap_or(px), w, h, dpi);
    if rects.is_empty() {
        return None;
    }
    if let Some(out) = defringed {
        for &[x0, y0, x1, y1] in &rects {
            for y in y0..y1 {
                let r = (y * w + x0) * 3..(y * w + x1) * 3;
                out[r.clone()].copy_from_slice(&px[r]);
            }
        }
    }
    Some(Soft { rects, w, dpi })
}

fn saturated(p: &[u8; 3]) -> bool {
    p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]) >= SATURATED
}

fn objects(px: &[u8], w: usize, h: usize, dpi: f32) -> Vec<[usize; 4]> {
    let px = px.as_chunks::<3>().0;
    let c = ((dpi / 16.0).round() as usize).max(4);
    let (cw, ch) = (w.div_ceil(c), h.div_ceil(c));
    let mut count = vec![0u32; cw * ch];
    for y in 0..h {
        for x in 0..w {
            count[(y / c) * cw + x / c] += u32::from(saturated(&px[y * w + x]));
        }
    }
    let on: Vec<u8> = count.iter().map(|&n| u8::from(n >= 3)).collect();
    // Marks a cell apart hang together: the characters of a seal and its rim.
    let mut near = super::mrc::dilate(&on, cw, ch, 1);
    let mut out = Vec::new();
    for s in 0..cw * ch {
        if near[s] == 0 {
            continue;
        }
        near[s] = 0;
        let (mut group, mut i) = (vec![s], 0);
        while i < group.len() {
            let (x, y) = (group[i] % cw, group[i] / cw);
            for yy in y.saturating_sub(1)..(y + 2).min(ch) {
                for xx in x.saturating_sub(1)..(x + 2).min(cw) {
                    if std::mem::take(&mut near[yy * cw + xx]) != 0 {
                        group.push(yy * cw + xx);
                    }
                }
            }
            i += 1;
        }
        group.retain(|&g| on[g] != 0);
        let Some(x0) = group.iter().map(|&g| g % cw * c).min() else { continue };
        let x1 = group.iter().map(|&g| (g % cw + 1) * c).max().unwrap_or(0).min(w);
        let y0 = group.iter().map(|&g| g / cw * c).min().unwrap_or(0);
        let y1 = group.iter().map(|&g| (g / cw + 1) * c).max().unwrap_or(0).min(h);
        // More than a letter, a heading's included.
        if ((x1 - x0).min(y1 - y0) as f32) < dpi * 0.5 {
            continue;
        }
        // Mostly on white: a photograph has next to none.
        let white = (y0..y1).map(|y| px[y * w + x0..y * w + x1].iter().filter(|p| **p == [255; 3]).count()).sum::<usize>();
        if white * 4 < (x1 - x0) * (y1 - y0) {
            continue;
        }
        if uneven(px, w, h, &group, cw, c) {
            out.push([x0, y0, x1, y1]);
        }
    }
    out
}

/// Whether the colour inside the marks of `group`'s cells (away from their edges, where any drawing
/// is soft) changes: by more than 40 levels in a fifth of the cells that have an inside (four such
/// cells at least: thin lines with none say nothing).
fn uneven(px: &[[u8; 3]], w: usize, h: usize, group: &[usize], cw: usize, c: usize) -> bool {
    let (mut cells, mut rough) = (0usize, 0usize);
    let mut tones = Vec::with_capacity(c * c);
    for &g in group {
        tones.clear();
        for y in (g / cw * c).max(1)..(g / cw * c + c).min(h - 1) {
            for x in (g % cw * c).max(1)..(g % cw * c + c).min(w - 1) {
                let i = y * w + x;
                if !saturated(&px[i]) {
                    continue;
                }
                if [i - 1, i + 1, i - w, i + w].iter().all(|&j| saturated(&px[j])) {
                    tones.push(px[i][0].min(px[i][1]).min(px[i][2]));
                }
            }
        }
        if tones.len() >= 8 {
            tones.sort_unstable();
            cells += 1;
            rough += usize::from(tones[tones.len() * 9 / 10] - tones[tones.len() / 10] > 40);
        }
    }
    cells >= 4 && rough * 5 >= cells
}

impl Soft {
    /// The resolution and JPEG quality the background wants for these things.
    pub(super) fn wanted(&self) -> (f32, u8) {
        (self.dpi, QUALITY)
    }

    /// Take the things out of the mask `ink` (`w` x `h`, the picture's size or smaller): all of it
    /// inside them, and the whole of each letter or stroke that reaches in, so none is cut in two.
    /// What is bigger than that (a table's rules) is cut at the edge.
    pub(super) fn clear(&self, ink: &mut [u8], w: usize, h: usize) {
        let k = w as f32 / self.w as f32;
        let glyph = (self.dpi * k * 0.6) as usize;
        for r in &self.rects {
            let [x0, y0, x1, y1] = r.map(|v| (v as f32 * k).round() as usize);
            let (x1, y1) = (x1.min(w), y1.min(h));
            for y in y0..y1 {
                for x in x0..x1 {
                    if ink[y * w + x] == 0 {
                        continue;
                    }
                    ink[y * w + x] = 2;
                    let (mut group, mut i) = (vec![y * w + x], 0);
                    let (mut lo, mut hi) = ((x, y), (x, y));
                    while i < group.len() && hi.0 - lo.0 <= glyph && hi.1 - lo.1 <= glyph {
                        let (px, py) = (group[i] % w, group[i] / w);
                        (lo, hi) = ((lo.0.min(px), lo.1.min(py)), (hi.0.max(px), hi.1.max(py)));
                        for yy in py.saturating_sub(1)..(py + 2).min(h) {
                            for xx in px.saturating_sub(1)..(px + 2).min(w) {
                                if ink[yy * w + xx] == 1 {
                                    ink[yy * w + xx] = 2;
                                    group.push(yy * w + xx);
                                }
                            }
                        }
                        i += 1;
                    }
                    let whole = i == group.len() && hi.0 - lo.0 <= glyph && hi.1 - lo.1 <= glyph;
                    for g in group {
                        ink[g] = if whole || (x0..x1).contains(&(g % w)) && (y0..y1).contains(&(g / w)) { 0 } else { 1 };
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::mrc::{Params, build};
    use super::find;

    const W: usize = 800;
    const H: usize = 600;
    const DPI: f32 = 192.0;

    fn page(paint: impl Fn(usize, usize) -> Option<[u8; 3]>) -> Vec<u8> {
        (0..W * H).flat_map(|i| paint(i % W, i / W).unwrap_or([255; 3])).collect()
    }

    /// A number for the 3 px patch at `x`, `y`: the same every run.
    fn patch(x: usize, y: usize) -> usize {
        let v = ((x / 3) as u32).wrapping_mul(2_654_435_761) ^ ((y / 3) as u32).wrapping_mul(40_503);
        (v.wrapping_mul(2_246_822_519) >> 16) as usize
    }

    /// Red ink as a stamp leaves it: pale here, full there.
    fn red(x: usize, y: usize) -> [u8; 3] {
        let v = 60 + (patch(x, y) % 150) as u8;
        [235, v, v]
    }

    /// A round stamp's rim, a blot in the middle and a row of small characters, a black stroke over
    /// them that goes on beyond the stamp, and a line of black print far below.
    fn stamped(x: usize, y: usize) -> Option<[u8; 3]> {
        let (dx, dy) = (x as i64 - 300, y as i64 - 220);
        let r2 = dx * dx + dy * dy;
        if (216..221).contains(&y) && (150..460).contains(&x) {
            return Some([10; 3]);
        }
        let rim = (110 * 110..124 * 124).contains(&r2);
        let small = (250..264).contains(&y) && (250..350).contains(&x) && x % 16 < 10 && (x % 5 < 3 || y % 5 < 3);
        if rim || r2 < 35 * 35 || small {
            return Some(red(x, y));
        }
        (480..500).contains(&y).then(|| (100..600).contains(&x) && x % 20 < 8).filter(|&v| v).map(|_| [0; 3])
    }

    #[test]
    fn a_stamp_and_the_stroke_over_it_are_kept_whole_at_full_resolution() {
        let px = page(stamped);
        let soft = find(&px, &mut None, W as u32, H as u32, DPI).expect("the stamp is found");
        // Everything marked, as a mask would have it.
        let mut ink: Vec<u8> = px.chunks_exact(3).map(|p| u8::from(p != [255; 3])).collect();
        soft.clear(&mut ink, W, H);
        let at = |x: usize, y: usize| ink[y * W + x];
        // The rim, the blot, the small characters and the stroke over them: none left to the mask.
        for (x, y) in [(300, 103), (183, 220), (300, 235), (252, 251), (300, 218), (170, 218), (450, 218)] {
            assert_eq!(at(x, y), 0, "{x},{y}");
        }
        assert_eq!(at(103, 490), 1, "black print elsewhere stays in the mask");
        let b = build(&px, W as u32, H as u32, true, DPI, &Params::for_level(72.0, 60)).unwrap();
        assert_eq!((b.bg.0, b.bg.1, b.bg.2), (W as u32, H as u32, false));
    }

    #[test]
    fn a_stamp_is_left_out_of_a_doubled_mask_and_held_in_the_background() {
        let px = page(|x, y| stamped(x, y).or_else(|| ((500..540).contains(&y) && (100..700).contains(&x) && x % 20 < 3).then_some([0; 3])));
        let b = build(&px, W as u32, H as u32, true, DPI, &Params::for_level(150.0, 75)).unwrap();
        let m = b.mask.unwrap();
        assert_eq!((m.0, m.1), (W as u32 * 2, H as u32 * 2));
        assert_eq!((b.bg.0, b.bg.1), (W as u32, H as u32));
        // A mask at any size is cleared in the same place, the glyph limit with it.
        let soft = find(&px, &mut None, W as u32, H as u32, DPI).unwrap();
        let mut ink = vec![0u8; W * H * 4];
        ink[204 * W * 2 + 600] = 1;
        ink[980 * W * 2 + 206] = 1;
        soft.clear(&mut ink, W * 2, H * 2);
        assert_eq!((ink[204 * W * 2 + 600], ink[980 * W * 2 + 206]), (0, 1));
    }

    #[test]
    fn a_mask_at_half_the_size_is_cleared_in_the_same_place() {
        let soft = find(&page(stamped), &mut None, W as u32, H as u32, DPI).unwrap();
        let mut ink = vec![0u8; W / 2 * H / 2];
        ink[51 * W / 2 + 150] = 1;
        ink[245 * W / 2 + 51] = 1;
        soft.clear(&mut ink, W / 2, H / 2);
        assert_eq!((ink[51 * W / 2 + 150], ink[245 * W / 2 + 51]), (0, 1));
    }

    /// Big flat red letters, their edges soft.
    fn heading(x: usize, y: usize) -> Option<[u8; 3]> {
        if !(100..220).contains(&y) || !(100..700).contains(&x) {
            return None;
        }
        match x % 60 {
            0 | 27 => Some([230, 140, 140]),
            1..27 => Some([200, 20, 20]),
            _ => None,
        }
    }

    #[test]
    fn flat_red_print_is_left_to_the_mask() {
        let px = page(heading);
        assert!(find(&px, &mut None, W as u32, H as u32, DPI).is_none());
        let b = build(&px, W as u32, H as u32, true, DPI, &Params::for_level(72.0, 60)).unwrap();
        assert!(!b.fg.2 && b.bg.0 < W as u32, "red ink, a coarse background");
    }

    #[test]
    fn a_black_page_and_a_scan_are_left_alone() {
        let black = page(|x, y| ((100..300).contains(&y) && x % 20 < 8).then_some([0; 3]));
        assert!(find(&black, &mut None, W as u32, H as u32, DPI).is_none());
        // The same stamp on paper that isn't pure white.
        let scan = page(|x, y| stamped(x, y).or_else(|| Some([(244 + patch(x, y) % 8) as u8; 3])));
        assert!(find(&scan, &mut None, W as u32, H as u32, DPI).is_none());
    }
}
