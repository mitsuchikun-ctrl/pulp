// SPDX-FileCopyrightText: the JPEG XL Project Authors
// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
//
// Copyright (c) the JPEG XL Project Authors. All rights reserved.
//
// Rust port of lib/jpegli/dct-inl.h from https://github.com/google/jpegli (BSD-3-Clause; the
// licence text is in crates/jpegli/NOTICE).

//! The float 8x8 DCT and the quantiser, with jpegli's per-block zero-bias dead zone.

/// Eight lanes: one 1-D DCT step runs on eight columns at once, which LLVM turns into SIMD.
type V = [f32; 8];

#[inline(always)]
fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
#[inline(always)]
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
#[inline(always)]
fn scale(a: V, s: f32) -> V {
    std::array::from_fn(|i| a[i] * s)
}

// 1 / (2 cos((i + 0.5) pi / N)) for i < N / 2.
const WC4: [f32; 2] = [0.541_196_1, 1.306_562_9];
const WC8: [f32; 4] = [0.509_795_6, 0.601_344_9, 0.899_976_2, 2.562_915_4];

fn dct1d_2(m: &mut [V]) {
    let (a, b) = (m[0], m[1]);
    m[0] = add(a, b);
    m[1] = sub(a, b);
}

/// The recursive even/odd split of jpegli's `DCT1DImpl<N>`, written out for N = 4 and 8.
fn dct1d_4(m: &mut [V]) {
    let mut tmp = [[0f32; 8]; 4];
    for i in 0..2 {
        tmp[i] = add(m[i], m[3 - i]);
        tmp[2 + i] = sub(m[i], m[3 - i]);
    }
    for i in 0..2 {
        tmp[2 + i] = scale(tmp[2 + i], WC4[i]);
    }
    dct1d_2(&mut tmp[0..2]);
    dct1d_2(&mut tmp[2..4]);
    // B<2>: first element gets sqrt(2) * a + b.
    tmp[2] = std::array::from_fn(|i| tmp[2][i] * std::f32::consts::SQRT_2 + tmp[3][i]);
    // InverseEvenOdd<4>.
    m[0] = tmp[0];
    m[2] = tmp[1];
    m[1] = tmp[2];
    m[3] = tmp[3];
}

fn dct1d_8(m: &mut [V; 8]) {
    let mut tmp = [[0f32; 8]; 8];
    for i in 0..4 {
        tmp[i] = add(m[i], m[7 - i]);
        tmp[4 + i] = sub(m[i], m[7 - i]);
    }
    for i in 0..4 {
        tmp[4 + i] = scale(tmp[4 + i], WC8[i]);
    }
    dct1d_4(&mut tmp[0..4]);
    dct1d_4(&mut tmp[4..8]);
    // B<4>: [a0 * sqrt2 + a1, a1 + a2, a2 + a3, a3].
    let odd = &mut tmp[4..8];
    odd[0] = std::array::from_fn(|i| odd[0][i] * std::f32::consts::SQRT_2 + odd[1][i]);
    odd[1] = add(odd[1], odd[2]);
    odd[2] = add(odd[2], odd[3]);
    // InverseEvenOdd<8>.
    for i in 0..4 {
        m[2 * i] = tmp[i];
        m[2 * i + 1] = tmp[4 + i];
    }
}

/// One pass: the 1-D DCT down each of the eight columns of `src` (row stride `stride`), each
/// result scaled by 1/8, written to `out` in the same layout (row `i` is output frequency `i`).
fn pass(src: &[f32], stride: usize, out: &mut [f32; 64]) {
    let mut m = [[0f32; 8]; 8];
    for (i, row) in m.iter_mut().enumerate() {
        row.copy_from_slice(&src[i * stride..i * stride + 8]);
    }
    dct1d_8(&mut m);
    for (i, row) in m.iter().enumerate() {
        for j in 0..8 {
            out[i * 8 + j] = row[j] * 0.125;
        }
    }
}

fn transpose(a: &[f32; 64], b: &mut [f32; 64]) {
    for i in 0..8 {
        for j in 0..8 {
            b[j * 8 + i] = a[i * 8 + j];
        }
    }
}

/// `TransformFromPixels`: `coefficients[v * 8 + u]` is the (vertical v, horizontal u) frequency
/// in units where the DC is the block mean and `coefficient * 8` is the standard JPEG value.
pub fn transform(pixels: &[f32], stride: usize, coefficients: &mut [f32; 64]) {
    let mut a = [0f32; 64];
    let mut b = [0f32; 64];
    pass(pixels, stride, &mut a);
    transpose(&a, &mut b);
    pass(&b, 8, &mut a);
    transpose(&a, coefficients);
}

/// `QuantizeBlock` + the DC handling of `ComputeCoefficientBlock`. Writes natural-order
/// quantised values to `block`.
pub fn quantize_block(
    dct: &[f32; 64],
    qmc: &[f32; 64],
    aq_strength: f32,
    zero_bias_offset: &[f32; 64],
    zero_bias_mul: &[f32; 64],
    last_dc: i16,
    block: &mut [i16; 64],
) {
    for k in 0..64 {
        let qval = dct[k] * qmc[k];
        let threshold = zero_bias_offset[k] + zero_bias_mul[k] * aq_strength;
        block[k] = if qval.abs() >= threshold { qval.round_ties_even() as i16 } else { 0 };
    }
    // Centre DC around zero (the level shift), then keep the previous DC when the step is
    // inside the dead zone.
    let dc = (dct[0] - 128.0) * qmc[0];
    let dc_threshold = zero_bias_offset[0] + aq_strength * zero_bias_mul[0];
    block[0] = if (dc - f32::from(last_dc)).abs() < dc_threshold { last_dc } else { dc.round() as i16 };
}
