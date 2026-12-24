// SPDX-FileCopyrightText: the JPEG XL Project Authors
// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
//
// Copyright (c) the JPEG XL Project Authors. All rights reserved.
//
// Rust port of lib/jpegli/adaptive_quantization.cc from https://github.com/google/jpegli
// (BSD-3-Clause; the licence text is in crates/jpegli/NOTICE).

//! The adaptive quantisation field: one strength per 8x8 luma block, large where the block
//! hides error (busy, bright texture) and zero where it would show (flat or dark areas).

/// A luma plane with a one pixel border on every side, edge-replicated by the caller.
pub struct Plane {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
}

impl Plane {
    #[inline(always)]
    pub fn stride(&self) -> usize {
        self.width + 2
    }
    /// Index of pixel (x, y); x and y may be -1 or width / height (the border).
    #[inline(always)]
    pub fn idx(&self, x: isize, y: isize) -> usize {
        ((y + 1) as usize) * self.stride() + (x + 1) as usize
    }
}

const INPUT_SCALING: f32 = 1.0 / 255.0;
const INV_LOG2E: f64 = std::f64::consts::LN_2; // jpegli's (misleading) name for ln 2

const SG_MUL: f64 = 226.048_044_670_588_3;
const SG_MUL2: f64 = 1.0 / 73.377_132_366_608_82;
const SG_RET_MUL: f64 = SG_MUL2 * 18.658_093_213_5 * INV_LOG2E;
const SG_V_OFFSET: f64 = 7.146_724_700_03;

/// `RatioOfDerivativesOfCubicRootToSimpleGamma`, with `invert` as a const flag.
struct GammaRatio {
    num_mul: f32,
    num_offset: f32,
    den_mul: f32,
    den_offset: f32,
}

impl GammaRatio {
    fn new() -> Self {
        const EPSILON: f64 = 1e-2;
        let s = f64::from(INPUT_SCALING);
        Self {
            num_offset: (EPSILON / s / s) as f32,
            num_mul: (SG_RET_MUL * 3.0 * SG_MUL) as f32,
            den_offset: ((SG_V_OFFSET * INV_LOG2E + EPSILON) / s) as f32,
            den_mul: (INV_LOG2E * SG_MUL * s * s) as f32,
        }
    }
    #[inline(always)]
    fn ratio<const INVERT: bool>(&self, v: f32) -> f32 {
        let v = v.max(0.0);
        let v2 = v * v;
        let num = self.num_mul * v2 + self.num_offset;
        let den = self.den_mul * v * v2 + self.den_offset;
        if INVERT { num / den } else { den / num }
    }
}

/// `ComputeMask`: modulate the exponent by the local erosion value.
fn compute_mask(out_val: f32) -> f32 {
    const BASE: f32 = -0.741_749_93;
    const MUL4: f32 = 3.235_325_7;
    const MUL2: f32 = 12.906_028;
    const OFFSET2: f32 = 305.040_35;
    const MUL3: f32 = 5.022_031_3;
    const OFFSET3: f32 = 2.192_573_9;
    const OFFSET4: f32 = 0.25 * OFFSET3;
    const MUL0: f32 = 0.747_604_2;
    let v1 = (out_val * MUL0).max(1e-3);
    let v2 = 1.0 / (v1 + OFFSET2);
    let v3 = 1.0 / (v1 * v1 + OFFSET3);
    let v4 = 1.0 / (v1 * v1 + OFFSET4);
    BASE + (MUL4 * v4 + (MUL2 * v2 + MUL3 * v3))
}

/// `HfModulation`: blocks with high-frequency content get a coarser step.
fn hf_modulation(p: &Plane, x0: usize, y0: usize, out_val: f32) -> f32 {
    const SUM_COEFF: f32 = -2.005_219_3 * INPUT_SCALING / 112.0;
    let mut sum = 0.0f32;
    let stride = p.stride();
    for dy in 0..8usize {
        let row = p.idx(x0 as isize, (y0 + dy) as isize);
        let row_next = if dy == 7 { row } else { row + stride };
        for dx in 0..8usize {
            let v = p.data[row + dx];
            if dx < 7 {
                sum += (v - p.data[row + dx + 1]).abs();
            }
            sum += (v - p.data[row_next + dx]).abs();
        }
    }
    sum * SUM_COEFF + out_val
}

/// `GammaModulation`: darker blocks get a finer step (the eye is more sensitive there).
fn gamma_modulation(g: &GammaRatio, p: &Plane, x0: usize, y0: usize, out_val: f32) -> f32 {
    const BIAS: f32 = 0.16 / INPUT_SCALING;
    const SCALE: f32 = INPUT_SCALING / 64.0;
    let mut overall = 0.0f32;
    for dy in 0..8usize {
        let row = p.idx(x0 as isize, (y0 + dy) as isize);
        for dx in 0..8usize {
            overall += g.ratio::<true>(p.data[row + dx] + BIAS);
        }
    }
    overall *= SCALE;
    // -0.155... of ln(overall): the exponent's gamma term (jpegli folds ln 2 into FastLog2f).
    const GAMMA: f32 = -0.155_268_78;
    GAMMA * overall.ln() + out_val
}

/// `ComputePreErosion`: local pixel differences, masked and averaged over 4x4 pixels.
/// Output is `(width / 4) x (height / 4)`.
fn pre_erosion(p: &Plane, g: &GammaRatio) -> Vec<f32> {
    const MATCH_GAMMA_OFFSET: f32 = 0.019 / INPUT_SCALING;
    const LIMIT: f32 = 0.2;
    // MaskingSqrt constants: 0.25 * sqrt(v * sqrt(kMul * 1e8) + kLogOffset).
    const LOG_OFFSET: f32 = 28.0;
    let mask_mul = (211.507_598_996_380_12f64 * 1e8).sqrt() as f32;
    let w4 = p.width / 4;
    let h4 = p.height / 4;
    let mut out = vec![0f32; w4 * h4];
    let mut diff = vec![0f32; p.width];
    for y in 0..p.height {
        let r = p.idx(0, y as isize);
        let rt = p.idx(0, y as isize - 1);
        let rb = p.idx(0, y as isize + 1);
        for x in 0..p.width {
            // idx of x is r + x; x - 1 and x + 1 use the border column.
            let c = p.data[r + x];
            let left = p.data[p.idx(x as isize - 1, y as isize)];
            let right = p.data[p.idx(x as isize + 1, y as isize)];
            let top = p.data[rt + x];
            let bottom = p.data[rb + x];
            let base = 0.25 * ((right + left) + (top + bottom));
            let gammacv = g.ratio::<false>(c + MATCH_GAMMA_OFFSET);
            let mut d = gammacv * (c - base);
            d *= d;
            d = d.min(LIMIT);
            d = 0.25 * (d * mask_mul + LOG_OFFSET).sqrt();
            if y & 3 == 0 {
                diff[x] = d;
            } else {
                diff[x] += d;
            }
        }
        if y & 3 == 3 {
            let y_out = y / 4;
            for x in 0..w4 {
                out[y_out * w4 + x] =
                    (diff[x * 4] + diff[x * 4 + 1] + diff[x * 4 + 2] + diff[x * 4 + 3]) * 0.25;
            }
        }
    }
    out
}

/// `FuzzyErosion`: a weighted sum of the four lowest values of each 3x3 neighbourhood, then
/// the 2x2 sum per 8x8 block. `pre` is `(w4 x h4)`; the result is `(w4 / 2) x (h4 / 2)`.
fn fuzzy_erosion(pre: &[f32], w4: usize, h4: usize) -> Vec<f32> {
    const MUL: [f32; 4] = [0.125, 0.075, 0.06, 0.05];
    let mut tmp = vec![0f32; w4 * h4];
    for y in 0..h4 {
        let yt = y.saturating_sub(1);
        let yb = (y + 1).min(h4 - 1);
        for x in 0..w4 {
            let xl = x.saturating_sub(1);
            let xr = (x + 1).min(w4 - 1);
            // The four smallest of the nine values, kept sorted ascending.
            let mut m = [f32::INFINITY; 4];
            for &yy in &[yt, y, yb] {
                for &xx in &[xl, x, xr] {
                    let mut v = pre[yy * w4 + xx];
                    for slot in &mut m {
                        if v < *slot {
                            std::mem::swap(&mut v, slot);
                        }
                    }
                }
            }
            tmp[y * w4 + x] = MUL[0] * m[0] + MUL[1] * m[1] + MUL[2] * m[2] + MUL[3] * m[3];
        }
    }
    let wb = w4 / 2;
    let hb = h4 / 2;
    let mut out = vec![0f32; wb * hb];
    for by in 0..hb {
        for bx in 0..wb {
            out[by * wb + bx] = tmp[(2 * by + 1) * w4 + 2 * bx]
                + tmp[(2 * by + 1) * w4 + 2 * bx + 1]
                + tmp[(2 * by) * w4 + 2 * bx]
                + tmp[(2 * by) * w4 + 2 * bx + 1];
        }
    }
    out
}

/// The per-block adaptive quantisation strength (`aq_strength` of the quantiser) for a luma
/// plane whose width and height are multiples of 8. `y_quant_01` is `quantval[1]` of the
/// luma table. Result is `(width / 8) x (height / 8)`.
pub fn compute_field(p: &Plane, y_quant_01: u16) -> Vec<f32> {
    let g = GammaRatio::new();
    let w4 = p.width / 4;
    let h4 = p.height / 4;
    let pre = pre_erosion(p, &g);
    let mut field = fuzzy_erosion(&pre, w4, h4);

    const AC_QUANT: f32 = 0.841;
    const BASE_LEVEL: f32 = 0.48 * AC_QUANT;
    const DAMPEN_RAMP_START: f32 = 9.0;
    const DAMPEN_RAMP_END: f32 = 65.0;
    let y01 = f32::from(y_quant_01);
    let mut dampen = 1.0f32;
    if y01 >= DAMPEN_RAMP_START {
        dampen = (1.0 - (y01 - DAMPEN_RAMP_START) / (DAMPEN_RAMP_END - DAMPEN_RAMP_START)).max(0.0);
    }
    let mul = AC_QUANT * dampen;
    let add = (1.0 - dampen) * BASE_LEVEL;
    let wb = p.width / 8;
    let hb = p.height / 8;
    for by in 0..hb {
        for bx in 0..wb {
            let i = by * wb + bx;
            let mut v = compute_mask(field[i]);
            v = hf_modulation(p, bx * 8, by * 8, v);
            v = gamma_modulation(&g, p, bx * 8, by * 8, v);
            // jpegli computes 2^(v * log2 e) with FastPow2f; that is e^v.
            field[i] = v.exp() * mul + add;
        }
    }
    for v in &mut field {
        *v = (0.6 / *v - 1.0).max(0.0);
    }
    field
}
