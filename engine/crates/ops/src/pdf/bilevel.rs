//! Bi-level images re-encoded losslessly: JBIG2 (a generic region, no globals) or CCITT G4,
//! whichever is smaller. Flate spends a lot on a page of black and white, which these two codecs
//! are built for (a 17-page scan's copy went from 0.938 of the file to 0.370), and a page already
//! in G4 is smaller again as JBIG2 (a 1965 technical report's went from 0.983 to 0.791).
//!
//! Never lossy JBIG2. Its symbol substitution can swap one character for another (Xerox's copiers
//! turned 6s into 8s in 2013) and Germany's BSI TR-03138 rules it out for scans that must stay
//! faithful, so the encoder is asked for its lossless configuration, which turns symbol mode,
//! refinement and duplicate-line removal off, and it is built without the symbol-dictionary
//! feature at all (reader-ops' Cargo.toml).
//!
//! The samples are preserved exactly, each bit as the stream held it, so the image's colour space,
//! its /Decode array and /ImageMask keep whatever they meant and the page draws as it did. Both
//! codecs deliver a black pixel as a 0 sample, which is what Flate holds for one; a G4 stream with
//! `BlackIs1` holds the other, and that is carried through.
//!
//! The work happens on a few threads of its own (`WORKERS`), which is what keeps the peak flat: the
//! encoder asks for a good deal of memory on the way, a save's workers are as many as the machine
//! has cores, and the allocator keeps a heap per thread. Re-encoding a 3.7 MB scan's 82 G4 pages on
//! a save's 32 workers took the process to 68 MB of resident memory; on four threads of their own
//! it peaks at 40 MB, against 29 MB for a save that leaves them as they are.

use super::obj::{Dict, Obj};
use jbig2enc_rust::jbig2sym::BitImage;
use std::io::Read;

/// A re-encoded image: the filter to name, its parameters, and the bytes.
pub(crate) struct Reencoded {
    pub filter: &'static [u8],
    pub parms: Option<Dict>,
    pub data: Vec<u8>,
}

/// An image bigger than this is encoded as G4 alone, a row at a time, or left as it is when it is
/// G4 already: JBIG2 holds the whole page, and a 1,188 dpi map sheet is 720 megapixels. 48 << 20 is
/// enough for a 600 dpi A4.
pub(crate) const JBIG2_MAX_PIXELS: u64 = 48 << 20;

/// The widest image re-encoded: the row buffers are sized from the header before a byte of the
/// stream is read, which for a crafted /Width 2000000000 was gigabytes. 2^20 pixels is a 1,200 dpi
/// image 74 feet wide.
const MAX_WIDTH: i64 = 1 << 20;

/// What the image threads are asked to do. The stream goes over as it is stored, tens of kilobytes
/// a page, and the page is unpacked on the thread that encodes it.
enum Job {
    /// A 1-bit Flate image (or an unfiltered one): G4 and JBIG2, whichever is smaller.
    Bilevel { stored: Vec<u8>, flate: bool, width: u32, height: u32 },
    /// A CCITT G4 image: JBIG2, if that is smaller.
    Ccitt { stored: Vec<u8>, width: u32, height: u32, black_is_1: bool },
}

#[cfg(not(target_arch = "wasm32"))]
mod threads {
    use super::{Job, Reencoded};
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex, OnceLock};

    /// How many threads re-encode images. Their number is what the peak follows, so it is the
    /// balance between memory and time. On that 3.7 MB scan one thread peaks at 32 MB and takes
    /// 0.81 s, two at 35 MB and 0.41 s, four at 40 MB and 0.22 s. Over a corpus of 53 files the
    /// peak is 152 MB with two or four.
    const WORKERS: usize = 4;

    type Task = (Job, mpsc::Sender<Option<Reencoded>>);

    static QUEUE: OnceLock<mpsc::Sender<Task>> = OnceLock::new();

    /// The threads, started when the first image needs them. Detached on purpose: they live as long
    /// as the process, parked between saves.
    fn queue() -> &'static mpsc::Sender<Task> {
        QUEUE.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<Task>();
            let rx = Arc::new(Mutex::new(rx));
            for i in 0..WORKERS {
                let rx = rx.clone();
                let _ = std::thread::Builder::new().name(format!("bilevel-{i}")).spawn(move || {
                    loop {
                        // One thread waits on the queue at a time, and lets it go before the work.
                        let got = rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
                        let Ok((job, reply)) = got else { return };
                        let _ = reply.send(super::run(job));
                    }
                });
            }
            tx
        })
    }

    /// Hands a job to the threads and waits for the answer: none when a thread failed on it, which
    /// leaves the stream as it was. When not one of them could be started the job is done here.
    pub(super) fn ask(job: Job) -> Option<Reencoded> {
        let (reply, answer) = mpsc::channel();
        match queue().send((job, reply)) {
            Ok(()) => answer.recv().ok()?,
            Err(mpsc::SendError((job, _))) => super::run(job),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
use threads::ask;

/// The browser has no threads to start: the job is done where it was asked.
#[cfg(target_arch = "wasm32")]
fn ask(job: Job) -> Option<Reencoded> {
    run(job)
}

fn run(job: Job) -> Option<Reencoded> {
    match job {
        Job::Bilevel { stored, flate, width, height } => {
            // One pass over the samples writes the G4 and fills the JBIG2 bitmap; an image too big
            // for that is read for G4 alone.
            let mut bits = if width as u64 * height as u64 <= JBIG2_MAX_PIXELS { BitImage::new(width, height).ok() } else { None };
            let g4 = g4_rows(&stored, flate, width, height, bits.as_mut())?;
            let best = match bits.and_then(jbig2) {
                Some(jb) if jb.len() <= g4.len() => Reencoded { filter: b"JBIG2Decode", parms: None, data: jb },
                _ => {
                    let mut p = Dict::new();
                    p.set("K", Obj::Int(-1));
                    p.set("Columns", Obj::Int(width as i64));
                    p.set("Rows", Obj::Int(height as i64));
                    Reencoded { filter: b"CCITTFaxDecode", parms: Some(p), data: g4 }
                }
            };
            (best.data.len() + 16 < stored.len()).then_some(best)
        }
        Job::Ccitt { stored, width, height, black_is_1 } => {
            let jb = jbig2(g4_bits(&stored, width, height, black_is_1)?)?;
            (jb.len() + 16 < stored.len()).then_some(Reencoded { filter: b"JBIG2Decode", parms: None, data: jb })
        }
    }
}

/// The bitmap, 1 for black, encoded as a lossless JBIG2 generic region for a PDF stream: what
/// `encode_single_image_lossless` does, given the bitmap it would first pack from a byte a pixel,
/// so that buffer, eight times the bitmap's size, is never made. A generic region carries no symbol
/// dictionary, so there is nothing for /JBIG2Globals to point at; were the encoder ever to produce
/// one, dropping it would make the image undecodable, so the result is refused instead.
fn jbig2(bits: BitImage) -> Option<Vec<u8>> {
    let mut config = jbig2enc_rust::Jbig2Config::lossless();
    config.want_full_headers = false;
    config.text_refine = false;
    let mut encoder = jbig2enc_rust::jbig2enc::Jbig2Encoder::new(&config);
    encoder.add_page_bitimage(bits).ok()?;
    let out = encoder.flush_pdf_split().ok()?;
    if out.global_segments.is_some_and(|g| !g.is_empty()) {
        return None;
    }
    let [page] = <[Vec<u8>; 1]>::try_from(out.page_streams).ok()?;
    Some(trim_flush(page))
}

/// The encoder ends an arithmetic-coded generic region with the 0xFF 0xAC marker, but does not
/// drop the last data byte when that is 0xFF too (T.88 Annex E, FLUSH: "if B is 0xFF it is
/// discarded"), so about three streams in four end `FF FF AC`. A decoder takes the first 0xFF
/// and the 0xFF after it for a marker already, leaves the segment one byte short of its declared
/// length (poppler: "1 extraneous byte after segment"). Dropping that byte, and counting it out of
/// the segment's length, leaves the same bits: a decoder fills with 1s from the marker on.
/// Anything that isn't a plain run of segments with known lengths is returned as it came.
fn trim_flush(page: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(page.len());
    let mut at = 0;
    while at < page.len() {
        // Segment header: number (4), flags (1), referred-to count (1, short form), those
        // segments' numbers (1 each at up to 256 segments), page (1, or 4 when flag bit 6), length (4).
        let (Some(&flags), Some(&refs)) = (page.get(at + 4), page.get(at + 5)) else { return page };
        if refs >> 5 == 7 {
            return page;
        }
        let head = at + 6 + (refs >> 5) as usize + if flags & 0x40 != 0 { 4 } else { 1 };
        let Some(len) = page.get(head..head + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])) else { return page };
        let end = head + 4 + len as usize;
        if len == u32::MAX || end > page.len() {
            return page;
        }
        let generic = matches!(flags & 63, 36 | 38 | 39);
        if generic && page[head + 4..end].ends_with(&[0xff, 0xff, 0xac]) {
            out.extend_from_slice(&page[at..head]);
            out.extend_from_slice(&(len - 1).to_be_bytes());
            out.extend_from_slice(&page[head + 4..end - 3]);
            out.extend_from_slice(&[0xff, 0xac]);
        } else {
            out.extend_from_slice(&page[at..end]);
        }
        at = end;
    }
    out
}

/// A bi-level page as a byte a pixel (1 black) encoded as lossless JBIG2 (a generic region) or G4,
/// whichever is smaller: `true` for JBIG2. Used for the text mask of a mixed-raster page
/// (`edit/mrc.rs`), where a clean mask is about the size of the text's outlines, not of the
/// page's pixels. Over `JBIG2_MAX_PIXELS` it is G4 alone.
pub(crate) fn encode_ink(ink: &[u8], w: u32, h: u32) -> (bool, Vec<u8>) {
    let mut g4 = fax::encoder::Encoder::new(fax::VecWriter::new());
    for row in ink.chunks_exact(w as usize).take(h as usize) {
        let _ = g4.encode_line(row.iter().map(|&b| if b == 1 { fax::Color::Black } else { fax::Color::White }), w);
    }
    let g4 = match g4.finish() {
        Ok(wr) => wr.finish(),
        Err(never) => match never {},
    };
    let jb = (w as u64 * h as u64 <= JBIG2_MAX_PIXELS)
        .then(|| {
            let mut bits = BitImage::new(w, h).ok()?;
            for (y, row) in ink.chunks_exact(w as usize).take(h as usize).enumerate() {
                for x in row.iter().enumerate().filter(|(_, b)| **b == 1).map(|(x, _)| x) {
                    bits.set(x as u32, y as u32, true);
                }
            }
            jbig2(bits)
        })
        .flatten();
    match jb {
        Some(jb) if jb.len() <= g4.len() => (true, jb),
        _ => (false, g4),
    }
}

/// Reads the samples a row at a time and G4-encodes every row, setting the black pixels in `bits`
/// when it's given. A 0 sample is what Flate holds for a black pixel, and what both codecs deliver.
fn g4_rows(stored: &[u8], flate: bool, w: u32, h: u32, mut bits: Option<&mut BitImage>) -> Option<Vec<u8>> {
    let mut g4 = fax::encoder::Encoder::new(fax::VecWriter::new());
    let mut row = vec![0u8; (w as usize).div_ceil(8)];
    let mut ink = vec![false; w as usize];
    let mut src: Box<dyn Read> = if flate { Box::new(flate2::read::ZlibDecoder::new(stored)) } else { Box::new(stored) };
    for y in 0..h {
        src.read_exact(&mut row).ok()?;
        for x in 0..w as usize {
            ink[x] = row[x / 8] >> (7 - x % 8) & 1 == 0;
        }
        g4.encode_line(ink.iter().map(|&b| if b { fax::Color::Black } else { fax::Color::White }), w).ok()?;
        if let Some(bits) = &mut bits {
            for x in (0..w).filter(|&x| ink[x as usize]) {
                bits.set(x, y, true);
            }
        }
    }
    match g4.finish() {
        Ok(w) => Some(w.finish()),
        Err(never) => match never {},
    }
}

/// A G4 stream's `h` rows of `w` pixels as a bitmap, 1 where the sample is 0, as JBIG2 wants it:
/// the codec's black is a 0 sample, or a 1 with `BlackIs1`. None unless the stream holds every
/// row: readers make up the rest of one that ends early as they please (hayro and fax pad it with
/// white), and a copy has to draw what the original does.
fn g4_bits(stored: &[u8], w: u32, h: u32, black_is_1: bool) -> Option<BitImage> {
    let mut bits = BitImage::new(w, h).ok()?;
    let bytes = stored.iter().map(|&b| Ok::<u8, std::convert::Infallible>(b));
    let mut g4 = fax::decoder::Group4Decoder::new(bytes, w).ok()?;
    for y in 0..h {
        if g4.advance().ok()? == fax::decoder::DecodeStatus::End {
            return None;
        }
        for (x, c) in fax::decoder::pels(g4.transition(), w).enumerate() {
            if (c == fax::Color::Black) != black_is_1 {
                bits.set(x as u32, y, true);
            }
        }
    }
    Some(bits)
}

/// Whether an image holds one sample a pixel at one bit. The colour space only has to say how many
/// samples a pixel holds, since the samples themselves are kept: a name for grey, or an indexed
/// space, which is one. Anything else is left alone.
fn one_bit(d: &Dict) -> bool {
    if d.name(b"Subtype") != Some(b"Image") {
        return false;
    }
    if matches!(d.get(b"ImageMask"), Some(Obj::Bool(true))) {
        return true;
    }
    d.get(b"BitsPerComponent").and_then(|v| v.as_f64()).map(|v| v as i64) == Some(1)
        && match d.get(b"ColorSpace") {
            Some(Obj::Name(n)) => matches!(n.as_slice(), b"DeviceGray" | b"CalGray" | b"G"),
            Some(Obj::Array(a)) => matches!(a.first().and_then(|o| o.as_name()), Some(b"Indexed") | Some(b"I")),
            _ => false,
        }
}

/// An image's /Width and /Height, when both are ones this re-encodes (`MAX_WIDTH`).
pub(crate) fn dims(d: &Dict) -> Option<(u32, u32)> {
    let num = |k: &[u8]| d.get(k).and_then(|v| v.as_f64()).map(|v| v as i64);
    let (w, h) = (num(b"Width")?, num(b"Height")?);
    (w > 0 && h > 0 && w <= MAX_WIDTH && h <= u32::MAX as i64).then_some((w as u32, h as u32))
}

/// A stream's size as a bi-level image, when it is one this can re-encode: one sample a pixel at
/// one bit (`one_bit`), and no predictor in the way (an unpredicted Flate stream, or none at all).
pub(crate) fn size(d: &Dict) -> Option<(u32, u32)> {
    if !one_bit(d) {
        return None;
    }
    // A predictor would have to be undone first; those streams stay as they are for now.
    let predictor = match d.get(b"DecodeParms") {
        None | Some(Obj::Null) => Some(1),
        Some(Obj::Dict(p)) => p.get(b"Predictor").map_or(Some(1), |v| v.as_f64().map(|v| v as i64)),
        Some(Obj::Array(a)) if a.len() == 1 => match &a[0] {
            Obj::Null => Some(1),
            Obj::Dict(p) => p.get(b"Predictor").map_or(Some(1), |v| v.as_f64().map(|v| v as i64)),
            _ => None,
        },
        _ => None,
    };
    if predictor != Some(1) {
        return None;
    }
    dims(d)
}

/// `stored` (Flate-compressed when `flate`) re-encoded, or none when neither codec is smaller.
pub(crate) fn reencode(stored: &[u8], flate: bool, w: u32, h: u32) -> Option<Reencoded> {
    ask(Job::Bilevel { stored: stored.to_vec(), flate, width: w, height: h })
}

/// A CCITT G4 image's size, when it is one this can re-encode, and whether its codec calls black a
/// 1 sample (`BlackIs1`). One sample a pixel at one bit (`one_bit`), no bigger than
/// `JBIG2_MAX_PIXELS`, and parameters read literally: Group 4 (`K` negative), rows neither
/// byte-aligned nor marked by end-of-line codes, and the filter's row length and count the image's
/// own. Anything else, a parameter given as a reference included, is left as it is.
pub(crate) fn ccitt_size(d: &Dict) -> Option<(u32, u32, bool)> {
    let single = match d.get(b"Filter") {
        Some(Obj::Name(n)) => n == b"CCITTFaxDecode" || n == b"CCF",
        Some(Obj::Array(a)) => a.len() == 1 && matches!(a[0].as_name(), Some(b"CCITTFaxDecode") | Some(b"CCF")),
        _ => false,
    };
    if !single || !one_bit(d) {
        return None;
    }
    // No parameters at all is Group 3, which is left to the decoders that know it.
    let parms = match d.get(b"DecodeParms") {
        Some(Obj::Dict(p)) => p,
        Some(Obj::Array(a)) if a.len() == 1 => a[0].as_dict()?,
        _ => return None,
    };
    let int = |k: &[u8], absent: i64| match parms.get(k) {
        None | Some(Obj::Null) => Some(absent),
        Some(v) => v.as_f64().map(|v| v as i64),
    };
    let flag = |k: &[u8]| match parms.get(k) {
        None | Some(Obj::Null) => Some(false),
        Some(Obj::Bool(b)) => Some(*b),
        Some(_) => None,
    };
    // Group 3, byte-aligned rows and end-of-line codes are all left to the decoders that know them.
    // EndOfBlock may be either: exactly the image's rows are read, and an end-of-block code
    // before the last of them leaves the image alone (`g4_bits`). DamagedRowsBeforeError only
    // counts damage that end-of-line codes mark, so it has nothing to say here.
    if int(b"K", 0)? >= 0 || flag(b"EncodedByteAlign")? || flag(b"EndOfLine")? {
        return None;
    }
    let black_is_1 = flag(b"BlackIs1")?;
    let (w, h) = dims(d)?;
    // Columns defaults to 1728, which a scan's width almost never is: it has to agree with the
    // image, or the rows the codec reads aren't the rows the image draws. Rows 0, its default,
    // means the stream doesn't say.
    let rows = int(b"Rows", 0)?;
    if int(b"Columns", 1728)? != w as i64 || (rows != 0 && rows != h as i64) || w as u64 * h as u64 > JBIG2_MAX_PIXELS {
        return None;
    }
    Some((w, h, black_is_1))
}

/// A CCITT G4 image re-encoded as lossless JBIG2, when that comes out smaller.
pub(crate) fn ccitt_to_jbig2(stored: &[u8], w: u32, h: u32, black_is_1: bool) -> Option<Reencoded> {
    ask(Job::Ccitt { stored: stored.to_vec(), width: w, height: h, black_is_1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Page info (19 bytes) and a generic region whose data is `data`, as `flush_pdf_split` frames them.
    fn page(data: &[u8]) -> Vec<u8> {
        let mut p = vec![0, 0, 0, 1, 48, 0, 1, 0, 0, 0, 19];
        p.extend_from_slice(&[0; 19]);
        p.extend_from_slice(&[0, 0, 0, 2, 38, 0, 1]);
        p.extend_from_slice(&(data.len() as u32).to_be_bytes());
        p.extend_from_slice(data);
        p
    }

    /// The segment lengths of `p` add up to what it holds, and the last one's data ends in `tail`.
    fn walk(p: &[u8]) -> Vec<u8> {
        let (mut at, mut last) = (0, Vec::new());
        while at < p.len() {
            let head = at + 6 + 1;
            let len = u32::from_be_bytes(p[head..head + 4].try_into().unwrap()) as usize;
            last = p[head + 4..head + 4 + len].to_vec();
            at = head + 4 + len;
        }
        assert_eq!(at, p.len(), "the lengths don't add up");
        last
    }

    #[test]
    fn a_data_byte_of_ff_before_the_end_marker_is_dropped_and_counted_out() {
        let data = [1u8, 2, 3, 0x73, 0xff, 0xff, 0xac];
        let out = trim_flush(page(&data));
        assert_eq!(walk(&out), [1, 2, 3, 0x73, 0xff, 0xac]);
        // Nothing to drop: as it was.
        let plain = page(&[1, 2, 3, 0x73, 0xff, 0xac]);
        assert_eq!(trim_flush(plain.clone()), plain);
        // A header it can't follow: as it was.
        let odd = vec![0, 0, 0, 1, 38, 0xe0, 1, 0, 0, 0, 3, 0xff, 0xff, 0xac];
        assert_eq!(trim_flush(odd.clone()), odd);
    }

    /// Whatever the bitmap, a JBIG2 mask ends with the marker alone and its lengths add up.
    #[test]
    fn encoded_masks_never_end_with_a_doubled_ff_before_the_marker() {
        let mut seed = 0x1234_5678u32;
        let mut jbig2s = 0;
        for n in 0..60u32 {
            let (w, h) = (97 + n * 13, 61 + n * 7);
            let ink: Vec<u8> = (0..w * h)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    u8::from(seed >> 24 < 40)
                })
                .collect();
            let (jb, data) = encode_ink(&ink, w, h);
            if jb {
                jbig2s += 1;
                let last = walk(&data);
                assert!(last.ends_with(&[0xac]) && !last.ends_with(&[0xff, 0xff, 0xac]), "{w}x{h}: {:02x?}", &last[last.len().saturating_sub(4)..]);
            }
        }
        assert!(jbig2s > 0, "no mask came out as JBIG2");
    }
}
