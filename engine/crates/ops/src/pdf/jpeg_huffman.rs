// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! A sequential Huffman JPEG with its Huffman tables rebuilt for its own symbols. The picture is
//! never decoded: every symbol and every extra bit is written again as it was read, only with
//! shorter codes, so the coefficients are exactly the same. Every marker but DHT is copied.

/// A table decoded by the next 16 bits: (code length << 8 | symbol), 0 for no code.
type Lut = Vec<u16>;

#[derive(Clone, Copy, Default)]
struct Component {
    id: u8,
    h: u32,
    v: u32,
}

struct Frame {
    width: u32,
    height: u32,
    comps: Vec<Component>,
}

/// One scan: (component index, DC table, AC table) each, and the restart interval in force.
struct Scan {
    parts: Vec<(usize, usize, usize)>,
    restart: u32,
}

enum Event {
    /// Table class (0 DC, 1 AC), table id, component, symbol, extra bits and their number.
    Symbol(usize, usize, usize, u8, u32, u32),
    Restart(u8),
}

struct Bits<'a> {
    d: &'a [u8],
    at: usize,
    acc: u64,
    n: u32,
}

impl Bits<'_> {
    /// Fills from the data up to the next marker.
    fn fill(&mut self) {
        while self.n <= 56 {
            let Some(&b) = self.d.get(self.at) else { return };
            if b == 0xff {
                if self.d.get(self.at + 1) != Some(&0) {
                    return;
                }
                self.at += 2;
            } else {
                self.at += 1;
            }
            self.acc = self.acc << 8 | b as u64;
            self.n += 8;
        }
    }
    fn take(&mut self, len: u32) -> Option<u32> {
        if len > self.n {
            return None;
        }
        self.n -= len;
        Some((self.acc >> self.n) as u32 & ((1u32 << len) - 1))
    }
    fn symbol(&mut self, t: &Lut) -> Option<u8> {
        self.fill();
        // Short of 16 bits near a marker: padded with zeros, and `take` refuses a code that
        // needs them.
        let next = if self.n >= 16 { self.acc >> (self.n - 16) } else { self.acc << (16 - self.n) } as u16;
        let e = t[next as usize];
        if e == 0 {
            return None;
        }
        self.take((e >> 8) as u32)?;
        Some(e as u8)
    }
    fn extra(&mut self, len: u32) -> Option<u32> {
        self.fill();
        self.take(len)
    }
    /// The interval's end: nothing left but the padding of the last byte.
    fn end(&mut self) -> Option<()> {
        self.fill();
        (self.n < 8).then(|| self.n = 0)
    }
}

/// Reads a scan's entropy-coded data, which starts at `at`; gives where the marker after it is.
fn walk(d: &[u8], at: usize, f: &Frame, s: &Scan, tables: &[[Option<Lut>; 4]; 2], each: &mut impl FnMut(Event)) -> Option<usize> {
    let hmax = f.comps.iter().map(|c| c.h).max()?;
    let vmax = f.comps.iter().map(|c| c.v).max()?;
    // Blocks of each component in an MCU, and the number of MCUs.
    let (per, mcus): (Vec<u32>, u64) = if let [(c, _, _)] = s.parts[..] {
        let c = f.comps[c];
        let w = (f.width as u64 * c.h as u64).div_ceil(hmax as u64).div_ceil(8);
        let h = (f.height as u64 * c.v as u64).div_ceil(vmax as u64).div_ceil(8);
        (vec![1], w * h)
    } else {
        let per: Vec<u32> = s.parts.iter().map(|p| f.comps[p.0].h * f.comps[p.0].v).collect();
        if per.iter().sum::<u32>() > 10 {
            return None;
        }
        (per, (f.width as u64).div_ceil(8 * hmax as u64) * (f.height as u64).div_ceil(8 * vmax as u64))
    };
    let luts: Vec<(&Lut, &Lut)> = s.parts.iter().map(|p| Some((tables[0][p.1].as_ref()?, tables[1][p.2].as_ref()?))).collect::<Option<_>>()?;
    let mut bits = Bits { d, at, acc: 0, n: 0 };
    let mut rst = 0u8;
    // Every block takes at least two bits, so the data bounds the work whatever the header says.
    for m in 0..mcus {
        if s.restart != 0 && m != 0 && m % s.restart as u64 == 0 {
            bits.end()?;
            while d.get(bits.at) == Some(&0xff) && d.get(bits.at + 1) == Some(&0xff) {
                bits.at += 1;
            }
            if d.get(bits.at..bits.at + 2)? != [0xff, 0xd0 + rst] {
                return None;
            }
            each(Event::Restart(rst));
            bits.at += 2;
            rst = (rst + 1) & 7;
        }
        for (k, &(comp, dc, ac)) in s.parts.iter().enumerate() {
            for _ in 0..per[k] {
                let size = bits.symbol(luts[k].0)?;
                if size > 11 {
                    return None;
                }
                let v = bits.extra(size as u32)?;
                each(Event::Symbol(0, dc, comp, size, v, size as u32));
                let mut i = 1;
                while i < 64 {
                    let sym = bits.symbol(luts[k].1)?;
                    let (run, size) = ((sym >> 4) as u32, (sym & 15) as u32);
                    if size > 10 || (size == 0 && run != 0 && run != 15) {
                        return None;
                    }
                    let v = bits.extra(size)?;
                    each(Event::Symbol(1, ac, comp, sym, v, size));
                    if sym == 0 {
                        break;
                    }
                    i += run + 1;
                    if i > 64 {
                        return None;
                    }
                }
            }
        }
    }
    bits.end()?;
    Some(bits.at)
}

/// The decoding table of a DHT entry; none when the lengths don't make a prefix code.
fn lut(counts: &[u8], symbols: &[u8]) -> Option<Lut> {
    let mut t = vec![0u16; 1 << 16];
    let (mut code, mut k) = (0u32, 0usize);
    for len in 1..=16u32 {
        for _ in 0..counts[len as usize - 1] {
            if code >= 1 << len {
                return None;
            }
            let from = (code << (16 - len)) as usize;
            t[from..from + (1 << (16 - len))].fill((len as u16) << 8 | symbols[k] as u16);
            code += 1;
            k += 1;
        }
        code <<= 1;
    }
    Some(t)
}

/// The code lengths (how many of each of 1..16) and symbols of the best table for `freq`, no code
/// all ones (T.81 K.2, as libjpeg's jpeg_gen_optimal_table).
fn optimal(freq: &[u64; 256]) -> ([u8; 16], Vec<u8>) {
    let mut f = [0u64; 257];
    f[..256].copy_from_slice(freq);
    f[256] = 1;
    let (mut size, mut other) = ([0usize; 257], [usize::MAX; 257]);
    loop {
        // The two rarest, ties going to the larger symbol.
        let least = |f: &[u64; 257], not: usize| (0..257).rev().filter(|&i| i != not && f[i] > 0).min_by_key(|&i| f[i]);
        let Some(mut a) = least(&f, 257) else { break };
        let Some(mut b) = least(&f, a) else { break };
        f[a] += f[b];
        f[b] = 0;
        size[a] += 1;
        while other[a] != usize::MAX {
            a = other[a];
            size[a] += 1;
        }
        other[a] = b;
        size[b] += 1;
        while other[b] != usize::MAX {
            b = other[b];
            size[b] += 1;
        }
    }
    let mut bits = [0i32; 258];
    for &s in &size {
        if s > 0 {
            bits[s] += 1;
        }
    }
    for i in (17..258).rev() {
        while bits[i] > 0 {
            let mut j = i - 2;
            while bits[j] == 0 {
                j -= 1;
            }
            bits[i] -= 2;
            bits[i - 1] += 1;
            bits[j + 1] += 2;
            bits[j] -= 1;
        }
    }
    // The reserved symbol leaves the longest length in use.
    let mut i = 16;
    while i > 0 && bits[i] == 0 {
        i -= 1;
    }
    bits[i] -= 1;
    let mut counts = [0u8; 16];
    for (c, &b) in counts.iter_mut().zip(&bits[1..17]) {
        *c = b as u8;
    }
    let mut symbols: Vec<u8> = (0..=255u8).filter(|&s| size[s as usize] > 0).collect();
    symbols.sort_by_key(|&s| size[s as usize]);
    (counts, symbols)
}

#[derive(Default)]
struct Writer {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Writer {
    fn put(&mut self, v: u32, len: u32) {
        self.acc = self.acc << len | v as u64;
        self.n += len;
        while self.n >= 8 {
            self.n -= 8;
            let b = (self.acc >> self.n) as u8;
            self.out.push(b);
            if b == 0xff {
                self.out.push(0);
            }
        }
    }
    fn align(&mut self) {
        if self.n > 0 {
            let pad = 8 - self.n;
            self.put((1 << pad) - 1, pad);
        }
    }
}

/// FNV-1a over what a scan says.
fn mix(h: &mut u64, e: &Event) {
    let words = match *e {
        Event::Symbol(class, _, comp, sym, v, _) => [class as u64 | (comp as u64) << 8 | (sym as u64) << 16, v as u64],
        Event::Restart(n) => [u64::MAX, n as u64],
    };
    for w in words {
        *h = (*h ^ w).wrapping_mul(0x100_0000_01b3);
    }
}

/// Goes through the whole file. With `write`, gives the file again with new tables; either way,
/// a hash of everything but the tables: each marker segment and each scan's symbols.
fn transcode(d: &[u8], write: bool) -> Option<(Vec<u8>, u64)> {
    if d.get(..2)? != [0xff, 0xd8] {
        return None;
    }
    let mut w = Writer::default();
    w.out.extend_from_slice(&[0xff, 0xd8]);
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut tables: [[Option<Lut>; 4]; 2] = Default::default();
    let mut frame: Option<Frame> = None;
    let mut coded = [false; 4];
    let mut restart = 0u32;
    let mut at = 2;
    loop {
        if *d.get(at)? != 0xff {
            return None;
        }
        while *d.get(at + 1)? == 0xff {
            at += 1;
        }
        let marker = d[at + 1];
        if marker == 0xd9 {
            // Nothing may follow, and every component must have been coded.
            let f = frame?;
            if at + 2 != d.len() || !coded[..f.comps.len()].iter().all(|&c| c) {
                return None;
            }
            w.out.extend_from_slice(&[0xff, 0xd9]);
            return Some((w.out, hash));
        }
        let len = u16::from_be_bytes([*d.get(at + 2)?, *d.get(at + 3)?]) as usize;
        if len < 2 {
            return None;
        }
        let whole = d.get(at..at + 2 + len)?;
        let body = &whole[4..];
        at += 2 + len;
        if marker != 0xc4 {
            for &b in whole {
                hash = (hash ^ b as u64).wrapping_mul(0x100_0000_01b3);
            }
        }
        match marker {
            0xc4 => {
                let mut p = body;
                while !p.is_empty() {
                    let (class, id) = ((p[0] >> 4) as usize, (p[0] & 15) as usize);
                    let counts = p.get(1..17)?;
                    let n: usize = counts.iter().map(|&c| c as usize).sum();
                    if class > 1 || id > 3 || n > 256 {
                        return None;
                    }
                    tables[class][id] = Some(lut(counts, p.get(17..17 + n)?)?);
                    p = &p[17 + n..];
                }
            }
            0xc0 | 0xc1 => {
                let n = *body.get(5)? as usize;
                if frame.is_some() || body[0] != 8 || !matches!(n, 1 | 3 | 4) || body.len() != 6 + 3 * n {
                    return None;
                }
                let comps: Vec<Component> = body[6..].as_chunks::<3>().0.iter().map(|c| Component { id: c[0], h: (c[1] >> 4) as u32, v: (c[1] & 15) as u32 }).collect();
                let f = Frame { height: u16::from_be_bytes([body[1], body[2]]) as u32, width: u16::from_be_bytes([body[3], body[4]]) as u32, comps };
                if f.width == 0 || f.height == 0 || f.comps.iter().any(|c| !(1..=4).contains(&c.h) || !(1..=4).contains(&c.v)) {
                    return None;
                }
                frame = Some(f);
                w.out.extend_from_slice(whole);
            }
            0xdd => {
                restart = u16::from_be_bytes([*body.first()?, *body.get(1)?]) as u32;
                w.out.extend_from_slice(whole);
            }
            0xda => {
                let f = frame.as_ref()?;
                let n = *body.first()? as usize;
                if n == 0 || n > f.comps.len() || body.len() != 4 + 2 * n || body[1 + 2 * n..] != [0, 63, 0] {
                    return None;
                }
                // zune-jpeg, which Pulp draws with, misreads some subsampled pictures written in
                // separate scans (libjpeg reads them), more so with other tables: left alone.
                if n < f.comps.len() && f.comps.iter().any(|c| c.h != 1 || c.v != 1) {
                    return None;
                }
                let mut parts = Vec::with_capacity(n);
                for p in body[1..1 + 2 * n].as_chunks::<2>().0 {
                    let c = f.comps.iter().position(|c| c.id == p[0])?;
                    let (dc, ac) = ((p[1] >> 4) as usize, (p[1] & 15) as usize);
                    if dc > 3 || ac > 3 || std::mem::replace(&mut coded[c], true) {
                        return None;
                    }
                    parts.push((c, dc, ac));
                }
                let scan = Scan { parts, restart };
                let mut freq = [[[0u64; 256]; 4]; 2];
                let end = walk(d, at, f, &scan, &tables, &mut |e| {
                    mix(&mut hash, &e);
                    if let Event::Symbol(class, id, _, sym, _, _) = e {
                        freq[class][id][sym as usize] += 1;
                    }
                })?;
                if write {
                    let mut codes = [[[(0u32, 0u32); 256]; 4]; 2];
                    let mut dht = Vec::new();
                    for class in 0..2 {
                        for id in 0..4 {
                            if freq[class][id].iter().all(|&n| n == 0) {
                                continue;
                            }
                            let (counts, symbols) = optimal(&freq[class][id]);
                            dht.push((class << 4 | id) as u8);
                            dht.extend_from_slice(&counts);
                            dht.extend_from_slice(&symbols);
                            let (mut code, mut k) = (0u32, 0);
                            for len in 1..=16u32 {
                                for _ in 0..counts[len as usize - 1] {
                                    codes[class][id][symbols[k] as usize] = (code, len);
                                    code += 1;
                                    k += 1;
                                }
                                code <<= 1;
                            }
                        }
                    }
                    w.out.extend_from_slice(&[0xff, 0xc4]);
                    w.out.extend_from_slice(&(u16::try_from(dht.len() + 2).ok()?).to_be_bytes());
                    w.out.extend_from_slice(&dht);
                    w.out.extend_from_slice(whole);
                    walk(d, at, f, &scan, &tables, &mut |e| match e {
                        Event::Symbol(class, id, _, sym, v, extra) => {
                            let (code, len) = codes[class][id][sym as usize];
                            w.put(code, len);
                            w.put(v, extra);
                        }
                        Event::Restart(n) => {
                            w.align();
                            w.out.extend_from_slice(&[0xff, 0xd0 + n]);
                        }
                    })?;
                    w.align();
                }
                at = end;
            }
            // Quantisation tables, application data, comments: as they are.
            0xdb | 0xe0..=0xef | 0xfe => w.out.extend_from_slice(whole),
            // Progressive, lossless, arithmetic, hierarchical, a height given later, the unknown.
            _ => return None,
        }
    }
}

/// `jpeg` with optimal Huffman tables, when that is smaller. None for anything but a whole,
/// sound, sequential 8-bit Huffman file, and unless reading the result back gives the same
/// markers and the same symbols.
pub(crate) fn optimize(jpeg: &[u8]) -> Option<Vec<u8>> {
    let (out, hash) = transcode(jpeg, true)?;
    (out.len() < jpeg.len() && transcode(&out, false)?.1 == hash).then_some(out)
}
