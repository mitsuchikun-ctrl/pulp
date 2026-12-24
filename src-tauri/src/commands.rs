// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! The commands `src/api.ts` calls. Each is thin: the work is in pulp-core.

use crate::{Opened, Pending};
use pulp_core::{Fault, Info, JobResult, Mode, Queue, Wanted};
use std::path::PathBuf;
use tauri::{State, ipc::Response};

/// Run file work off the thread the window draws on.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, Fault> + Send + 'static) -> Result<T, Fault> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| Fault::new("engine", e.to_string()))?
}

#[tauri::command]
pub async fn inspect(path: PathBuf, password: Option<String>) -> Result<Info, Fault> {
    blocking(move || pulp_core::inspect(&path, password.as_deref())).await
}

#[tauri::command]
pub async fn compress(queue: State<'_, Queue>, job_id: String, path: PathBuf, mode: Mode, password: Option<String>) -> Result<JobResult, Fault> {
    let (tx, mut rx) = tauri::async_runtime::channel(1);
    queue.submit(job_id, path, mode, password, move |r| {
        let _ = tx.try_send(r);
    });
    rx.recv().await.unwrap_or_else(|| Err(Fault::new("cancelled", "cancelled")))
}

#[tauri::command]
pub fn cancel(queue: State<'_, Queue>, job_id: String) {
    queue.cancel(&job_id);
}

/// The files the window shows, to be sized up while nothing else runs. Figures come as events.
#[tauri::command]
pub async fn estimate(queue: State<'_, Queue>, files: Vec<Wanted>) -> Result<(), Fault> {
    let queue = queue.inner().clone();
    blocking(move || {
        queue.estimate(files);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn save(queue: State<'_, Queue>, job_id: String, destination: PathBuf) -> Result<PathBuf, Fault> {
    let queue = queue.inner().clone();
    blocking(move || queue.save(&job_id, &destination)).await
}

#[tauri::command]
pub async fn save_beside(queue: State<'_, Queue>, job_id: String, word: String) -> Result<PathBuf, Fault> {
    let queue = queue.inner().clone();
    blocking(move || queue.save_beside(&job_id, &word)).await
}

/// The PNG's bytes, of a file (`path`) or of a job's copy (`job_id`; its source while it has none).
#[tauri::command]
pub async fn render_page(queue: State<'_, Queue>, path: Option<PathBuf>, job_id: Option<String>, page: usize, width: u32, password: Option<String>) -> Result<Response, Fault> {
    let (path, password) = match (path, job_id) {
        (Some(p), None) => (p, password),
        (None, Some(id)) => queue.document(&id)?,
        _ => return Err(Fault::new("invalid", "give a path or a job id")),
    };
    blocking(move || pulp_core::render_page(&path, password.as_deref(), page, width)).await.map(Response::new)
}

#[tauri::command]
pub fn reveal(path: PathBuf) -> Result<(), Fault> {
    if !path.exists() {
        return Err(Fault::new("io", format!("{} is not there", path.display())));
    }
    #[cfg(target_os = "macos")]
    std::process::Command::new("/usr/bin/open").arg("-R").arg(&path).spawn().and_then(|mut c| c.wait()).map_err(|e| Fault::new("io", e.to_string()))?;
    #[cfg(windows)]
    crate::win::reveal(&path).map_err(|e| Fault::new("io", e.to_string()))?;
    #[cfg(target_os = "linux")]
    crate::linux::reveal(&path).map_err(|e| Fault::new("io", e.to_string()))?;
    Ok(())
}

/// The files the system has handed the app since the last call.
#[tauri::command]
pub fn take_opened(pending: State<'_, Pending>) -> Vec<Opened> {
    pending.take()
}
