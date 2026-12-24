// SPDX-FileCopyrightText: the JPEG XL Project Authors
// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
//
// Copyright (c) the JPEG XL Project Authors. All rights reserved.
//
// Rust port of the size-saving core of lib/jpegli from https://github.com/google/jpegli
// (BSD-3-Clause; the licence text is in crates/jpegli/NOTICE).

//! A baseline JPEG encoder using jpegli's compression tricks, in pure Rust:
//!
//! * perceptual quantisation tables scaled by a butteraugli-like distance (`quant`),
//! * an adaptive quantisation field per 8x8 block and a per-block dead zone (`adaptive_quant`,
//!   `dct`),
//! * a float DCT and float RGB to YCbCr conversion with 2x2 box downsampling (`dct`, here),
//! * Huffman tables built for each image and clustered (`huffman`), and jpegli's default
//!   progressive scan script (`entropy`).
//!
//! The output is a JFIF stream every decoder reads, fit for a PDF `/DCTDecode` stream:
//! progressive by default (3 to 12% smaller than sequential), or baseline sequential on request.
//! Not ported: XYB, 16-bit input, streaming, ICC.
//!
//! The call shape follows `jpeg-encoder`: build an [`Encoder`] with a quality, then
//! [`Encoder::encode`] the interleaved 8-bit pixels.

// The ported numeric code indexes several tables by one coefficient or pixel index, as the C++
// does; rewriting every such loop as zipped iterators would hide the correspondence.
#![allow(clippy::needless_range_loop)]

mod adaptive_quant;
mod dct;
mod entropy;
mod huffman;
mod quant;

use adaptive_quant::Plane;
use entropy::{Comp, Frame, ZIGZAG};

pub use quant::quality_to_distance;

/// Pixel layout of the buffer given to [`Encoder::encode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorType {
    /// One byte per pixel.
    Gray,
    /// Three bytes per pixel, R G B.
    Rgb,
}

/// Chroma subsampling of a colour image (ignored for grey).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subsampling {
    /// Full resolution chroma.
    S444,
    /// Chroma at half width and half height.
    S420,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// Width or height is 0 or above 65535.
    BadDimensions,
    /// The buffer is not `width * height * channels` bytes.
    BadBufferLength,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::BadDimensions => f.write_str("image width and height must be 1..=65535"),
            Error::BadBufferLength => f.write_str("pixel buffer does not match width x height"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Debug)]
pub struct Encoder {
    distance: f32,
    subsampling: Subsampling,
    adaptive: bool,
    progressive: bool,
    dpi: Option<u16>,
}

impl Encoder {
    /// `quality` is libjpeg's 1..=100 scale, mapped to a jpegli distance as jpegli does.
    pub fn new(quality: u8) -> Self {
        Self::with_distance(quality_to_distance(quality.clamp(1, 100)))
    }

    /// A butteraugli-like distance directly: 1.0 is visually near-lossless, 0.01 the finest.
    pub fn with_distance(distance: f32) -> Self {
        Self { distance: distance.clamp(0.01, 25.0), subsampling: Subsampling::S420, adaptive: true, progressive: true, dpi: None }
    }

    pub fn set_subsampling(&mut self, s: Subsampling) -> &mut Self {
        self.subsampling = s;
        self
    }

    /// Per-block adaptive quantisation (on by default; the whole point of jpegli).
    pub fn set_adaptive_quantization(&mut self, on: bool) -> &mut Self {
        self.adaptive = on;
        self
    }

    /// Progressive scans (the default, as `cjpegli` writes them) or one baseline sequential scan.
    pub fn set_progressive(&mut self, on: bool) -> &mut Self {
        self.progressive = on;
        self
    }

    /// Write the pixel density into the JFIF header (dots per inch).
    pub fn set_density_dpi(&mut self, dpi: u16) -> &mut Self {
        self.dpi = Some(dpi);
        self
    }

    /// Encode interleaved 8-bit pixels and return the JPEG file.
    pub fn encode(&self, pixels: &[u8], width: u32, height: u32, color: ColorType) -> Result<Vec<u8>, Error> {
        if width == 0 || height == 0 || width > 65535 || height > 65535 {
            return Err(Error::BadDimensions);
        }
        let (w, h) = (width as usize, height as usize);
        let channels = if color == ColorType::Gray { 1 } else { 3 };
        if pixels.len() != w * h * channels {
            return Err(Error::BadBufferLength);
        }
        Ok(self.encode_checked(pixels, w, h, color))
    }

    fn encode_checked(&self, pixels: &[u8], w: usize, h: usize, color: ColorType) -> Vec<u8> {
        let ncomp = if color == ColorType::Gray { 1 } else { 3 };
        let is_420 = ncomp == 3 && self.subsampling == Subsampling::S420;
        // Luma sampling factors; chroma is always 1x1.
        let (hmax, vmax) = if is_420 { (2, 2) } else { (1, 1) };
        let mcus_x = w.div_ceil(8 * hmax);
        let mcus_y = h.div_ceil(8 * vmax);
        let pw = mcus_x * 8 * hmax;
        let ph = mcus_y * 8 * vmax;

        let planes = build_planes(pixels, w, h, pw, ph, ncomp, is_420);
        let q = quant::setup(self.distance, ncomp, is_420, self.adaptive);

        // Adaptive quantisation field, one value per luma 8x8 block.
        let aq_field = if self.adaptive { Some(adaptive_quant::compute_field(&planes[0], q.tables[0][1])) } else { None };
        let luma_blocks_wide = pw / 8;

        // Quantised coefficients (zigzag order) per component, in raster block order.
        // `hf`/`vf`: luma blocks per block of this component, per axis.
        let mut comps: Vec<(Comp, usize, usize)> = (0..ncomp)
            .map(|c| {
                let (ch, cv) = if c == 0 { (hmax, vmax) } else { (1, 1) };
                let (hf, vf) = (hmax / ch, vmax / cv);
                let wib = w.div_ceil(hf).div_ceil(8);
                let hib = h.div_ceil(vf).div_ceil(8);
                (Comp { h: ch, v: cv, wib, hib, coeffs: vec![0i16; wib * hib * 64] }, hf, vf)
            })
            .collect();

        let mut last_dc = [0i16; 3];
        let mut dct = [0f32; 64];
        let mut block = [0i16; 64];
        for my in 0..mcus_y {
            for mx in 0..mcus_x {
                for (c, (comp, hf, vf)) in comps.iter_mut().enumerate() {
                    for iy in 0..comp.v {
                        for ix in 0..comp.h {
                            let bx = mx * comp.h + ix;
                            let by = my * comp.v + iy;
                            if bx >= comp.wib || by >= comp.hib {
                                continue;
                            }
                            let plane = &planes[c];
                            let start = plane.idx((bx * 8) as isize, (by * 8) as isize);
                            dct::transform(&plane.data[start..], plane.stride(), &mut dct);
                            let aq = aq_field.as_ref().map_or(0.0, |f| f[(by * *vf) * luma_blocks_wide + bx * *hf]);
                            dct::quantize_block(
                                &dct,
                                &q.quant_mul[c],
                                aq,
                                &q.zero_bias_offset[c],
                                &q.zero_bias_mul[c],
                                last_dc[c],
                                &mut block,
                            );
                            last_dc[c] = block[0];
                            let out = &mut comp.coeffs[(by * comp.wib + bx) * 64..][..64];
                            for k in 0..64 {
                                out[k] = block[ZIGZAG[k]];
                            }
                        }
                    }
                }
            }
        }

        let comps: Vec<Comp> = comps.into_iter().map(|(c, _, _)| c).collect();
        let frame = Frame { width: w, height: h, comps: &comps, quant: &q.tables, dpi: self.dpi };
        let scans = if self.progressive {
            entropy::progressive_script(ncomp, hmax == 1 && vmax == 1)
        } else {
            entropy::sequential_script(ncomp)
        };
        entropy::write_file(&frame, &scans)
    }
}

/// Float colour conversion and padding to whole MCUs. Returns one plane per component:
/// luma at `pw x ph` with a replicated one pixel border, chroma at the subsampled size.
fn build_planes(pixels: &[u8], w: usize, h: usize, pw: usize, ph: usize, ncomp: usize, is_420: bool) -> Vec<Plane> {
    let new_plane = |width: usize, height: usize| Plane { width, height, data: vec![0f32; (width + 2) * (height + 2)] };
    let fill_border = |p: &mut Plane| {
        let stride = p.stride();
        for y in 0..p.height {
            let row = (y + 1) * stride;
            p.data[row] = p.data[row + 1];
            p.data[row + stride - 1] = p.data[row + stride - 2];
        }
        let (first, last) = (stride, p.height * stride);
        p.data.copy_within(first..first + stride, 0);
        p.data.copy_within(last..last + stride, (p.height + 1) * stride);
    };
    // YCbCr of the pixel at (x, y), clamped to the image so the padding repeats the edge.
    let ycc = |x: usize, y: usize| -> [f32; 3] {
        let (x, y) = (x.min(w - 1), y.min(h - 1));
        if ncomp == 1 {
            return [f32::from(pixels[y * w + x]), 0.0, 0.0];
        }
        let i = (y * w + x) * 3;
        let (r, g, b) = (f32::from(pixels[i]), f32::from(pixels[i + 1]), f32::from(pixels[i + 2]));
        // Full-range BT.601, as jpegli's ExtRGBToYCbCr computes it.
        let yv = 0.299 * r + 0.587 * g + 0.114 * b;
        let norm_b = 1.0 / (0.299 + 0.587 + 0.886);
        let norm_r = 1.0 / (0.701 + 0.587 + 0.114);
        [yv, (b - yv) * norm_b + 128.0, (r - yv) * norm_r + 128.0]
    };

    let mut planes = Vec::with_capacity(ncomp);
    let mut luma = new_plane(pw, ph);
    for y in 0..ph {
        let row = luma.idx(0, y as isize);
        for x in 0..pw {
            luma.data[row + x] = ycc(x, y)[0];
        }
    }
    fill_border(&mut luma);
    planes.push(luma);
    if ncomp == 3 {
        let (cw, ch) = if is_420 { (pw / 2, ph / 2) } else { (pw, ph) };
        let (mut cb, mut cr) = (new_plane(cw, ch), new_plane(cw, ch));
        for y in 0..ch {
            let row = cb.idx(0, y as isize);
            for x in 0..cw {
                let mut s = [0f32; 2];
                if is_420 {
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let p = ycc(2 * x + dx, 2 * y + dy);
                        s[0] += p[1];
                        s[1] += p[2];
                    }
                    s = [s[0] * 0.25, s[1] * 0.25];
                } else {
                    let p = ycc(x, y);
                    s = [p[1], p[2]];
                }
                cb.data[row + x] = s[0];
                cr.data[row + x] = s[1];
            }
        }
        planes.push(cb);
        planes.push(cr);
    }
    planes
}
