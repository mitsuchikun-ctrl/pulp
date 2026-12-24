// SPDX-FileCopyrightText: the JPEG XL Project Authors
// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
//
// Copyright (c) the JPEG XL Project Authors. All rights reserved.
//
// Rust port of lib/jpegli/entropy_coding.cc (tokenisation, histogram gathering, table choice)
// and bitstream.cc (headers, scan data) from https://github.com/google/jpegli (BSD-3-Clause;
// the licence text is in crates/jpegli/NOTICE). The
// progressive refinement coder follows the same successive-approximation scheme jpegli's
// tokeniser implements, written the way libjpeg's jcphuff.c structures it.

//! Scans, their symbols, and the JFIF byte stream: sequential (one interleaved scan) or the
//! progressive script jpegli uses by default (`progressive_level = 2`).

use crate::huffman::{CodeTable, Histogram, HuffTable, build_codes, build_table, cluster};

/// A component's quantised coefficients, zigzag order, one 64-entry block per `wib x hib`.
pub struct Comp {
    pub h: usize,
    pub v: usize,
    pub wib: usize,
    pub hib: usize,
    pub coeffs: Vec<i16>,
}

pub struct Frame<'a> {
    pub width: usize,
    pub height: usize,
    pub comps: &'a [Comp],
    /// Quantisation tables, natural order, one per component.
    pub quant: &'a [[u16; 64]],
    pub dpi: Option<u16>,
}

#[derive(Clone, Copy)]
pub struct Scan {
    pub comps: [usize; 4],
    pub n: usize,
    pub ss: usize,
    pub se: usize,
    pub ah: u8,
    pub al: u8,
}

fn scan(comps: &[usize], ss: usize, se: usize, ah: u8, al: u8) -> Scan {
    let mut c = [0; 4];
    c[..comps.len()].copy_from_slice(comps);
    Scan { comps: c, n: comps.len(), ss, se, ah, al }
}

/// The scans of a sequential file: everything in one interleaved scan.
pub fn sequential_script(ncomp: usize) -> Vec<Scan> {
    let all: Vec<usize> = (0..ncomp).collect();
    vec![scan(&all, 0, 63, 0, 0)]
}

/// jpegli's `progressive_level = 2`: DC, then AC 1-2, then AC 3-63 in three refinements.
pub fn progressive_script(ncomp: usize, interleave_dc: bool) -> Vec<Scan> {
    let all: Vec<usize> = (0..ncomp).collect();
    let mut v = Vec::new();
    if interleave_dc {
        v.push(scan(&all, 0, 0, 0, 0));
    } else {
        for c in 0..ncomp {
            v.push(scan(&[c], 0, 0, 0, 0));
        }
    }
    for (ss, se, ah, al) in [(1, 2, 0, 0), (3, 63, 0, 2), (3, 63, 2, 1), (3, 63, 1, 0)] {
        for c in 0..ncomp {
            v.push(scan(&[c], ss, se, ah, al));
        }
    }
    v
}

/// Where symbols and literal bits go: a counter (to choose the tables) or the bit writer.
trait Sink {
    /// A Huffman symbol of the table context `ctx`.
    fn symbol(&mut self, ctx: usize, symbol: u8);
    fn bits(&mut self, value: u32, n: u8);
}

struct Counter<'a>(&'a mut [Histogram]);

impl Sink for Counter<'_> {
    #[inline(always)]
    fn symbol(&mut self, ctx: usize, symbol: u8) {
        self.0[ctx].count[symbol as usize] += 1;
    }
    #[inline(always)]
    fn bits(&mut self, _value: u32, _n: u8) {}
}

pub struct BitWriter {
    pub out: Vec<u8>,
    acc: u64,
    nbits: u32,
}

impl BitWriter {
    #[inline(always)]
    pub fn put(&mut self, bits: u32, len: u8) {
        if len == 0 {
            return;
        }
        self.acc = (self.acc << len) | u64::from(bits);
        self.nbits += u32::from(len);
        while self.nbits >= 8 {
            let b = (self.acc >> (self.nbits - 8)) as u8;
            self.out.push(b);
            if b == 0xFF {
                self.out.push(0);
            }
            self.nbits -= 8;
        }
    }

    /// Pad the last byte with one bits, as the standard says.
    pub fn align(&mut self) {
        if self.nbits > 0 {
            let pad = 8 - self.nbits as u8;
            self.put((1u32 << pad) - 1, pad);
        }
        self.acc = 0;
        self.nbits = 0;
    }
}

struct Writer<'a> {
    bw: &'a mut BitWriter,
    /// Code table of each context.
    codes: Vec<&'a CodeTable>,
}

impl Sink for Writer<'_> {
    #[inline(always)]
    fn symbol(&mut self, ctx: usize, symbol: u8) {
        let t = self.codes[ctx];
        self.bw.put(u32::from(t.code[symbol as usize]), t.len[symbol as usize]);
    }
    #[inline(always)]
    fn bits(&mut self, value: u32, n: u8) {
        self.bw.put(value, n);
    }
}

#[inline(always)]
fn magnitude(v: i32) -> (u8, u32) {
    let a = v.unsigned_abs();
    let nbits = (32 - a.leading_zeros()) as u8;
    // Negative values are coded as the low bits of v - 1.
    let bits = if v < 0 { (v - 1) as u32 & ((1u32 << nbits) - 1) } else { v as u32 };
    (nbits, bits)
}

#[inline(always)]
fn dc_token(sink: &mut impl Sink, ctx: usize, value: i16, pred: &mut i16) {
    let diff = i32::from(value) - i32::from(*pred);
    *pred = value;
    let (nbits, bits) = magnitude(diff);
    sink.symbol(ctx, nbits);
    sink.bits(bits, nbits);
}

/// A whole block of a sequential scan: the DC step, then the AC runs.
#[inline(always)]
fn sequential_block(sink: &mut impl Sink, dc_ctx: usize, ac_ctx: usize, blk: &[i16], pred: &mut i16) {
    dc_token(sink, dc_ctx, blk[0], pred);
    let mut run = 0u8;
    for &c in &blk[1..] {
        if c == 0 {
            run += 1;
            continue;
        }
        while run > 15 {
            sink.symbol(ac_ctx, 0xF0);
            run -= 16;
        }
        let (nbits, bits) = magnitude(i32::from(c));
        sink.symbol(ac_ctx, (run << 4) | nbits);
        sink.bits(bits, nbits);
        run = 0;
    }
    if run > 0 {
        sink.symbol(ac_ctx, 0);
    }
}

/// An end-of-band run being collected across blocks, with the refinement bits that belong to it.
struct EobRun {
    run: u32,
    pending_bits: Vec<u8>,
}

impl EobRun {
    fn flush(&mut self, sink: &mut impl Sink, ctx: usize) {
        if self.run > 0 {
            let nbits = 31 - self.run.leading_zeros();
            sink.symbol(ctx, (nbits << 4) as u8);
            if nbits > 0 {
                sink.bits(self.run & ((1 << nbits) - 1), nbits as u8);
            }
            self.run = 0;
            for b in self.pending_bits.drain(..) {
                sink.bits(u32::from(b), 1);
            }
        }
    }
}

/// Run one scan's symbols through `sink`. `dc_ctx(c)` is component `c`'s DC context; AC symbols
/// of scan position `i` use `ac_ctx + i`.
fn run_scan(frame: &Frame, sc: &Scan, ac_ctx: usize, sink: &mut impl Sink) {
    let comps = frame.comps;
    if sc.ss == 0 && sc.se == 63 {
        // Sequential, interleaved in MCU order. Blocks past a component's edge are padding: a
        // zero DC step and an immediate end of block.
        let mcus_x = frame.width.div_ceil(8 * comps[0].h);
        let mcus_y = frame.height.div_ceil(8 * comps[0].v);
        let mut pred = [0i16; 4];
        for my in 0..mcus_y {
            for mx in 0..mcus_x {
                for i in 0..sc.n {
                    let c = sc.comps[i];
                    let comp = &comps[c];
                    for iy in 0..comp.v {
                        for ix in 0..comp.h {
                            let (bx, by) = (mx * comp.h + ix, my * comp.v + iy);
                            if bx >= comp.wib || by >= comp.hib {
                                sink.symbol(c, 0);
                                sink.symbol(ac_ctx + i, 0);
                            } else {
                                let blk = &comp.coeffs[(by * comp.wib + bx) * 64..][..64];
                                sequential_block(sink, c, ac_ctx + i, blk, &mut pred[i]);
                            }
                        }
                    }
                }
            }
        }
    } else if sc.ss == 0 {
        // Progressive DC (always Ah = 0, Al = 0 in jpegli's script). Several components means
        // every one is a single block per MCU, so raster order is MCU order.
        let c0 = &comps[sc.comps[0]];
        let mut pred = [0i16; 4];
        for by in 0..c0.hib {
            for bx in 0..c0.wib {
                for i in 0..sc.n {
                    let c = sc.comps[i];
                    let comp = &comps[c];
                    let v = comp.coeffs[(by * comp.wib + bx) * 64] >> sc.al;
                    dc_token(sink, c, v, &mut pred[i]);
                }
            }
        }
    } else if sc.ah == 0 {
        ac_first(&comps[sc.comps[0]], sc, ac_ctx, sink);
    } else {
        ac_refine(&comps[sc.comps[0]], sc, ac_ctx, sink);
    }
}

fn ac_first(comp: &Comp, sc: &Scan, ctx: usize, sink: &mut impl Sink) {
    let mut eob = EobRun { run: 0, pending_bits: Vec::new() };
    for blk in comp.coeffs.as_chunks::<64>().0 {
        let mut r = 0u8;
        for k in sc.ss..=sc.se {
            let c = i32::from(blk[k]);
            if c == 0 {
                r += 1;
                continue;
            }
            let mag = c.abs() >> sc.al;
            if mag == 0 {
                r += 1;
                continue;
            }
            eob.flush(sink, ctx);
            while r > 15 {
                sink.symbol(ctx, 0xF0);
                r -= 16;
            }
            let nbits = (32 - (mag as u32).leading_zeros()) as u8;
            sink.symbol(ctx, (r << 4) | nbits);
            // A negative value codes the complement of its magnitude.
            let lit = if c < 0 { !mag as u32 } else { mag as u32 } & ((1u32 << nbits) - 1);
            sink.bits(lit, nbits);
            r = 0;
        }
        if r > 0 {
            eob.run += 1;
            if eob.run == 0x7FFF {
                eob.flush(sink, ctx);
            }
        }
    }
    eob.flush(sink, ctx);
}

fn ac_refine(comp: &Comp, sc: &Scan, ctx: usize, sink: &mut impl Sink) {
    const MAX_CORR_BITS: usize = 1000;
    let mut eob = EobRun { run: 0, pending_bits: Vec::new() };
    let mut br: Vec<u8> = Vec::new();
    let mut absv = [0i32; 64];
    for blk in comp.coeffs.as_chunks::<64>().0 {
        let mut eob_pos = 0usize;
        for k in sc.ss..=sc.se {
            absv[k] = i32::from(blk[k]).abs() >> sc.al;
            if absv[k] == 1 {
                eob_pos = k;
            }
        }
        let mut r = 0u8;
        br.clear();
        for k in sc.ss..=sc.se {
            let t = absv[k];
            if t == 0 {
                r += 1;
                continue;
            }
            // ZRLs that can't be folded into the end of block.
            while r > 15 && k <= eob_pos {
                eob.flush(sink, ctx);
                sink.symbol(ctx, 0xF0);
                r -= 16;
                for b in br.drain(..) {
                    sink.bits(u32::from(b), 1);
                }
            }
            if t > 1 {
                // Already nonzero in an earlier scan: only the next magnitude bit.
                br.push((t & 1) as u8);
                continue;
            }
            eob.flush(sink, ctx);
            sink.symbol(ctx, (r << 4) | 1);
            sink.bits(u32::from(blk[k] >= 0), 1);
            for b in br.drain(..) {
                sink.bits(u32::from(b), 1);
            }
            r = 0;
        }
        if r > 0 || !br.is_empty() {
            eob.run += 1;
            eob.pending_bits.append(&mut br);
            if eob.run == 0x7FFF || eob.pending_bits.len() > MAX_CORR_BITS - 64 + 1 {
                eob.flush(sink, ctx);
            }
        }
    }
    eob.flush(sink, ctx);
}

fn marker(out: &mut Vec<u8>, m: u8, payload: &[u8]) {
    out.extend_from_slice(&[0xFF, m]);
    out.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(payload);
}

/// JPEG zigzag scan: `ZIGZAG[k]` is the natural-order index of the k-th coefficient.
pub const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21,
    28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61,
    54, 47, 55, 62, 63,
];

fn dht_entry(payload: &mut Vec<u8>, class: u8, slot: usize, t: &HuffTable) {
    payload.push((class << 4) | slot as u8);
    payload.extend_from_slice(&t.bits[1..]);
    payload.extend_from_slice(&t.huffval);
}

/// Write the whole file: headers, then every scan with its own Huffman table choice made over
/// the whole image (`OptimizeHuffmanCodes`).
pub fn write_file(frame: &Frame, scans: &[Scan]) -> Vec<u8> {
    let ncomp = frame.comps.len();
    let progressive = scans.len() > 1;

    // Contexts: 0..ncomp are the DC contexts; each scan with AC data gets its components'
    // AC contexts from 4 upward, in script order.
    let mut ac_ctx_of = Vec::with_capacity(scans.len());
    let mut num_ctx = 4;
    for sc in scans {
        ac_ctx_of.push(num_ctx);
        if sc.se > 0 {
            num_ctx += sc.n;
        }
    }
    let mut hist = vec![Histogram::new(); num_ctx];
    for (i, sc) in scans.iter().enumerate() {
        run_scan(frame, sc, ac_ctx_of[i], &mut Counter(&mut hist));
    }
    // Baseline allows only two tables per class, and the standard decoders of that kind hold
    // no more; progressive streams may use four.
    let dc = cluster(&hist[..ncomp], !progressive);
    let ac = cluster(&hist[4..], !progressive);
    let dc_tables: Vec<HuffTable> = dc.histograms.iter().map(build_table).collect();
    let ac_tables: Vec<HuffTable> = ac.histograms.iter().map(build_table).collect();
    let dc_codes: Vec<CodeTable> = dc_tables.iter().map(build_codes).collect();
    let ac_codes: Vec<CodeTable> = ac_tables.iter().map(build_codes).collect();
    let dc_cluster = |ctx: usize| dc.index_of[ctx];
    let ac_cluster = |ctx: usize| ac.index_of[ctx - 4];

    let mut out: Vec<u8> = Vec::with_capacity(frame.width * frame.height / 6 + 1024);
    out.extend_from_slice(&[0xFF, 0xD8]);
    // JFIF.
    let (unit, d) = match frame.dpi {
        Some(d) => (1u8, d),
        None => (0u8, 1),
    };
    let mut jfif = vec![b'J', b'F', b'I', b'F', 0, 1, 1, unit];
    jfif.extend_from_slice(&d.to_be_bytes());
    jfif.extend_from_slice(&d.to_be_bytes());
    jfif.extend_from_slice(&[0, 0]);
    marker(&mut out, 0xE0, &jfif);
    // DQT: every table in zigzag order, 8-bit precision.
    let mut dqt = Vec::new();
    for (id, t) in frame.quant.iter().enumerate() {
        dqt.push(id as u8);
        dqt.extend(ZIGZAG.iter().map(|&n| t[n] as u8));
    }
    marker(&mut out, 0xDB, &dqt);
    // SOF0 (baseline) or SOF2 (progressive).
    let mut sof = vec![8];
    sof.extend_from_slice(&(frame.height as u16).to_be_bytes());
    sof.extend_from_slice(&(frame.width as u16).to_be_bytes());
    sof.push(ncomp as u8);
    for (c, comp) in frame.comps.iter().enumerate() {
        sof.extend_from_slice(&[c as u8 + 1, ((comp.h << 4) | comp.v) as u8, c as u8]);
    }
    marker(&mut out, if progressive { 0xC2 } else { 0xC0 }, &sof);

    // Which cluster each decoder slot holds right now, per class.
    let mut loaded: [[Option<usize>; 4]; 2] = [[None; 4]; 2];
    let mut bw = BitWriter { out, acc: 0, nbits: 0 };
    for (i, sc) in scans.iter().enumerate() {
        let a0 = ac_ctx_of[i];
        let has_ac = sc.se > 0;
        // Tables this scan needs that its slots don't hold yet.
        let mut dht = Vec::new();
        let mut need = |class: usize, cluster: usize, slot: usize, payload: &mut Vec<u8>, t: &HuffTable| {
            if loaded[class][slot] != Some(cluster) {
                loaded[class][slot] = Some(cluster);
                dht_entry(payload, class as u8, slot, t);
            }
        };
        for j in 0..sc.n {
            let cl = dc_cluster(sc.comps[j]);
            need(0, cl, dc.slot_ids[cl], &mut dht, &dc_tables[cl]);
            if has_ac {
                let cl = ac_cluster(a0 + j);
                need(1, cl, ac.slot_ids[cl], &mut dht, &ac_tables[cl]);
            }
        }
        if !dht.is_empty() {
            marker(&mut bw.out, 0xC4, &dht);
        }
        // SOS.
        let mut sos = vec![sc.n as u8];
        for j in 0..sc.n {
            let c = sc.comps[j];
            let td = dc.slot_ids[dc_cluster(c)];
            let ta = if has_ac { ac.slot_ids[ac_cluster(a0 + j)] } else { 0 };
            sos.extend_from_slice(&[c as u8 + 1, ((td << 4) | ta) as u8]);
        }
        sos.extend_from_slice(&[sc.ss as u8, sc.se as u8, (sc.ah << 4) | sc.al]);
        marker(&mut bw.out, 0xDA, &sos);

        // Scan data. Contexts map to the table of their cluster.
        let mut codes: Vec<&CodeTable> = Vec::with_capacity(num_ctx);
        for ctx in 0..num_ctx {
            codes.push(if ctx < 4 {
                &dc_codes[dc.index_of.get(ctx).copied().unwrap_or(0)]
            } else if let Some(&cl) = ac.index_of.get(ctx - 4) {
                &ac_codes[cl.min(ac_codes.len() - 1)]
            } else {
                &ac_codes[0]
            });
        }
        // A context nothing uses (a grey image's chroma) points at table 0, never read.
        run_scan(frame, sc, a0, &mut Writer { bw: &mut bw, codes });
        bw.align();
    }
    bw.out.extend_from_slice(&[0xFF, 0xD9]);
    bw.out
}
