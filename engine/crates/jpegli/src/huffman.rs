// SPDX-FileCopyrightText: the JPEG XL Project Authors
// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later AND BSD-3-Clause
//
// Copyright (c) the JPEG XL Project Authors. All rights reserved.
//
// Rust port of lib/jpegli/huffman.cc and the Huffman parts of lib/jpegli/entropy_coding.cc
// from https://github.com/google/jpegli (BSD-3-Clause; the licence text is in
// crates/jpegli/NOTICE).

//! Per-image optimal Huffman tables: length-limited tree construction, histogram clustering
//! into at most two tables per class (a baseline decoder may only have two), and the
//! canonical code assignment.

pub const MAX_BIT_LENGTH: usize = 16;
pub const ALPHABET: usize = 256;

#[derive(Clone)]
pub struct Histogram {
    pub count: [u32; ALPHABET],
}

impl Histogram {
    pub fn new() -> Self {
        Self { count: [0; ALPHABET] }
    }
    pub fn is_empty(&self) -> bool {
        self.count.iter().all(|&c| c == 0)
    }
    fn merged(&self, other: &Histogram) -> Histogram {
        let mut c = Histogram::new();
        for i in 0..ALPHABET {
            c.count[i] = self.count[i] + other.count[i];
        }
        c
    }
}

#[derive(Clone, Copy)]
struct Node {
    total_count: u32,
    /// `-1` for a leaf.
    left: i16,
    /// The right child, or the symbol for a leaf.
    right_or_value: i16,
}

fn set_depth(p: Node, pool: &[Node], depth: &mut [u8], level: u8) {
    if p.left >= 0 {
        let level = level + 1;
        set_depth(pool[p.left as usize], pool, depth, level);
        set_depth(pool[p.right_or_value as usize], pool, depth, level);
    } else {
        depth[p.right_or_value as usize] = level;
    }
}

/// `CreateHuffmanTree`: code lengths for `data` (counts), none longer than `tree_limit`; a
/// count floor is doubled until the tree fits.
pub fn create_huffman_tree(data: &[u32], tree_limit: u8, depth: &mut [u8]) {
    let length = data.len();
    let mut count_limit: u32 = 1;
    loop {
        let mut tree: Vec<Node> = Vec::with_capacity(2 * length + 1);
        for i in (0..length).rev() {
            if data[i] != 0 {
                let count = data[i].max(count_limit - 1);
                tree.push(Node { total_count: count, left: -1, right_or_value: i as i16 });
            }
        }
        let n = tree.len();
        if n == 1 {
            // Fake value; the caller fixes it up.
            depth[tree[0].right_or_value as usize] = 1;
            break;
        }
        // Least popular first; equal counts put the higher symbol first.
        tree.sort_by(|a, b| {
            a.total_count
                .cmp(&b.total_count)
                .then(b.right_or_value.cmp(&a.right_or_value))
        });
        let sentinel = Node { total_count: u32::MAX, left: -1, right_or_value: -1 };
        tree.push(sentinel);
        tree.push(sentinel);
        let mut i = 0usize;
        let mut j = n + 1;
        let mut k = n - 1;
        while k != 0 {
            let left;
            let right;
            if tree[i].total_count <= tree[j].total_count {
                left = i;
                i += 1;
            } else {
                left = j;
                j += 1;
            }
            if tree[i].total_count <= tree[j].total_count {
                right = i;
                i += 1;
            } else {
                right = j;
                j += 1;
            }
            // The sentinel at the end becomes the parent node.
            let j_end = tree.len() - 1;
            tree[j_end].total_count = tree[left].total_count + tree[right].total_count;
            tree[j_end].left = left as i16;
            tree[j_end].right_or_value = right as i16;
            tree.push(sentinel);
            k -= 1;
        }
        set_depth(tree[2 * n - 1], &tree, depth, 0);
        let max = depth[..length].iter().copied().max().unwrap_or(0);
        if max <= tree_limit {
            break;
        }
        // Raise the floor and retry; stale depths must not survive.
        for d in depth.iter_mut() {
            *d = 0;
        }
        count_limit *= 2;
    }
}

fn depths_for(histo: &Histogram) -> (Vec<u32>, Vec<u8>) {
    let mut counts = vec![0u32; ALPHABET + 1];
    counts[..ALPHABET].copy_from_slice(&histo.count);
    // A sentinel symbol keeps the all-ones code unused, as the JPEG standard requires.
    counts[ALPHABET] = 1;
    let mut depths = vec![0u8; ALPHABET + 1];
    create_huffman_tree(&counts, MAX_BIT_LENGTH as u8, &mut depths);
    (counts, depths)
}

/// `HistogramCost`: header bits plus data bits of the best table for this histogram.
fn histogram_cost(histo: &Histogram) -> f32 {
    let (counts, depths) = depths_for(histo);
    let mut header_bits = (1 + MAX_BIT_LENGTH) * 8;
    let mut data_bits = 0usize;
    for i in 0..ALPHABET {
        if depths[i] > 0 {
            header_bits += 8;
            data_bits += counts[i] as usize * depths[i] as usize;
        }
    }
    (header_bits + data_bits) as f32
}

/// A table in JPEG DHT form.
#[derive(Clone)]
pub struct HuffTable {
    /// `bits[l]` symbols of length `l` (index 0 unused).
    pub bits: [u8; MAX_BIT_LENGTH + 1],
    pub huffval: Vec<u8>,
}

/// `BuildJpegHuffmanTable`.
pub fn build_table(histo: &Histogram) -> HuffTable {
    let (_, depths) = depths_for(histo);
    let mut bits = [0u8; MAX_BIT_LENGTH + 1];
    for &d in &depths[..ALPHABET] {
        if d > 0 {
            bits[d as usize] += 1;
        }
    }
    let mut offset = [0usize; MAX_BIT_LENGTH + 2];
    for l in 1..=MAX_BIT_LENGTH {
        offset[l] = offset[l - 1] + bits[l - 1] as usize;
    }
    let total: usize = bits.iter().map(|&b| b as usize).sum();
    let mut huffval = vec![0u8; total];
    for (sym, &d) in depths[..ALPHABET].iter().enumerate() {
        if d > 0 {
            huffval[offset[d as usize]] = sym as u8;
            offset[d as usize] += 1;
        }
    }
    HuffTable { bits, huffval }
}

/// Code and length for every symbol (`BuildHuffmanCodeTable`, without the extra bits fused in).
#[derive(Clone)]
pub struct CodeTable {
    pub code: [u16; ALPHABET],
    pub len: [u8; ALPHABET],
}

pub fn build_codes(table: &HuffTable) -> CodeTable {
    let mut out = CodeTable { code: [0; ALPHABET], len: [0; ALPHABET] };
    let mut code = 0u32;
    let mut p = 0usize;
    for l in 1..=MAX_BIT_LENGTH {
        for _ in 0..table.bits[l] {
            let sym = table.huffval[p] as usize;
            out.code[sym] = code as u16;
            out.len[sym] = l as u8;
            code += 1;
            p += 1;
        }
        code <<= 1;
    }
    out
}

/// Result of clustering: the merged histograms (one table each), for every input context the
/// index of its cluster, and for every cluster the decoder table slot (0..=3) it is loaded into.
pub struct Clusters {
    pub histograms: Vec<Histogram>,
    pub index_of: Vec<usize>,
    pub slot_ids: Vec<usize>,
}

/// `ClusterJpegHistograms`: contexts are visited in order; a context opens a new table unless
/// merging it into one of the (at most four) tables in the slots costs fewer bits. In baseline
/// mode only two tables may exist, so once two do every further context must merge. With more
/// than four tables a new one takes over the slot after the previous new table's.
pub fn cluster(histograms: &[Histogram], force_baseline: bool) -> Clusters {
    let mut out = Clusters { histograms: Vec::new(), index_of: vec![0; histograms.len()], slot_ids: Vec::new() };
    // Per slot: the cluster it holds and what that cluster has cost so far.
    let mut slot_histograms: Vec<usize> = Vec::new();
    let mut slot_costs: Vec<f32> = Vec::new();
    for (i, cur) in histograms.iter().enumerate() {
        if cur.is_empty() {
            continue;
        }
        let mut best_slot = slot_histograms.len();
        let mut best_cost = if force_baseline && best_slot > 1 { f32::MAX } else { histogram_cost(cur) };
        for j in 0..slot_histograms.len() {
            let combined = out.histograms[slot_histograms[j]].merged(cur);
            let cost = histogram_cost(&combined) - slot_costs[j];
            if cost < best_cost {
                best_cost = cost;
                best_slot = j;
            }
        }
        if best_slot == slot_histograms.len() {
            let idx = out.histograms.len();
            out.histograms.push(cur.clone());
            out.index_of[i] = idx;
            if best_slot < 4 {
                slot_histograms.push(idx);
                slot_costs.push(best_cost);
            } else {
                best_slot = (out.slot_ids[out.slot_ids.len() - 1] + 1) % 4;
            }
            slot_histograms[best_slot] = idx;
            slot_costs[best_slot] = best_cost;
            out.slot_ids.push(best_slot);
        } else {
            let idx = slot_histograms[best_slot];
            out.histograms[idx] = out.histograms[idx].merged(cur);
            out.index_of[i] = idx;
            slot_costs[best_slot] += best_cost;
        }
    }
    out
}
