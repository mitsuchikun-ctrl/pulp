// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! The app's logic without the window. Sources are only ever read: copies are made in a
//! temporary folder and saved elsewhere.

mod estimate;
mod files;
mod job;
mod queue;
mod render;

pub use estimate::{Estimated, Figure, Kind, Wanted, estimate};
pub use files::{TempRoot, save_as, save_beside};
pub use job::{Fault, Info, JobResult, Mode, compress, inspect};
pub use queue::{Event, Queue};
pub use reader_core::CancelToken;
pub use reader_ops::edit::progress::{Phase, Progress};
pub use render::render_page;
