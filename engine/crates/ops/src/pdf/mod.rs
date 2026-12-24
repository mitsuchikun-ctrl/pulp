//! The PDF engine for writing: lazy sources, an owned object model for what changes, an edit
//! session (operations, undo, redo, overlay) and a streaming writer.

pub(crate) mod bilevel;
mod exact;
mod jpeg_huffman;
pub(crate) mod tighten;
pub mod crypt;
pub mod doc;
pub mod durable;
pub mod obj;
pub mod names;
mod overlay;
pub mod parse;
mod predict;
pub mod source;
pub mod trees;
pub mod write;

pub use doc::{CompressOptions, EditDoc, SaveMode, SaveOptions, SaveReport};
pub use obj::{Data, Dict, Obj, Ref, StreamObj};
pub use source::Source;
