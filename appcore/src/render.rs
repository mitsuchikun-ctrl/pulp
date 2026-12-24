// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! A page as a PNG, with the engine's own renderer (no platform code).

use crate::job::Fault;
use reader_core::{CancelToken, Document, RenderRequest};
use std::path::Path;

/// Page `page` (from 0) of `path`, `width` pixels wide (at most 4000).
pub fn render_page(path: &Path, password: Option<&str>, page: usize, width: u32) -> Result<Vec<u8>, Fault> {
    let fault = |e| Fault::engine(e, password.is_some());
    let doc = Document::open_with_password(path, password).map_err(fault)?;
    let size = doc.page_size(page).map_err(fault)?;
    let scale = width.clamp(16, 4000) as f32 / size.w.max(1.0);
    let scale = RenderRequest::fitting_scale(size, scale);
    let bitmap = doc.render(&RenderRequest::page(page, scale).threads(4), &CancelToken::new()).map_err(fault)?;
    let bad = |e: png::EncodingError| Fault::new("engine", e.to_string());
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, bitmap.width, bitmap.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    let mut writer = enc.write_header().map_err(bad)?;
    writer.write_image_data(&bitmap.data).map_err(bad)?;
    writer.finish().map_err(bad)?;
    Ok(out)
}
