// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
// (Its tests need paths as Unix writes them.)
#[cfg(any(target_os = "linux", all(test, unix)))]
mod linux;
mod menu;
#[cfg(target_os = "macos")]
mod services;
#[cfg(any(windows, test))]
mod win;

use pulp_core::{Queue, TempRoot};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, RunEvent};

/// A file the system handed the app, and how: `open` (Open With, Dock, the command line) or
/// `service` (the file manager's right-click item).
#[derive(Clone, serde::Serialize)]
pub struct Opened {
    path: PathBuf,
    source: &'static str,
}

/// Held until the window asks: files can arrive before it is listening.
#[derive(Default)]
pub struct Pending(Mutex<Vec<Opened>>);

impl Pending {
    fn take(&self) -> Vec<Opened> {
        std::mem::take(&mut self.0.lock().unwrap_or_else(|p| p.into_inner()))
    }
}

pub fn is_pdf(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

fn opened(app: &AppHandle, paths: Vec<PathBuf>, source: &'static str) {
    let files: Vec<Opened> = paths.into_iter().filter(|p| is_pdf(p)).map(|path| Opened { path, source }).collect();
    if files.is_empty() {
        return;
    }
    // A count only: names are the person's.
    eprintln!("received {} file(s) by {source}", files.len());
    app.state::<Pending>().0.lock().unwrap_or_else(|p| p.into_inner()).extend(files);
    let _ = app.emit("pulp://opened", ());
    front(app);
}

fn front(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// The files a command line names: those to open, and those after `--squeeze` (the right-click
/// item on Windows and Linux), which start by themselves. The first argument is the program.
fn arguments<A: Into<OsString>>(args: impl IntoIterator<Item = A>, cwd: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut open, mut squeeze, mut squeezing) = (Vec::new(), Vec::new(), false);
    for a in args.into_iter().skip(1).map(Into::into) {
        if a == "--squeeze" {
            squeezing = true;
        } else if !a.is_empty() && !a.as_encoded_bytes().starts_with(b"-") {
            if squeezing { &mut squeeze } else { &mut open }.push(cwd.join(a));
        }
    }
    (open, squeeze)
}

/// Take the files of a launch, this one's or a later one's.
fn launched<A: Into<OsString>>(app: &AppHandle, args: impl IntoIterator<Item = A>, cwd: &Path) {
    let (mut open, mut squeeze) = arguments(args, cwd);
    open.retain(|p| p.is_file());
    squeeze.retain(|p| p.is_file());
    opened(app, open, "open");
    #[cfg(any(windows, target_os = "linux"))]
    gather(app, squeeze);
    #[cfg(not(any(windows, target_os = "linux")))]
    opened(app, squeeze, "service");
}

/// Explorer, and some Linux file managers, start the app once for each selected file. They are
/// held until none has come for a moment, so that they make one batch.
#[cfg(any(windows, target_os = "linux"))]
fn gather(app: &AppHandle, paths: Vec<PathBuf>) {
    static HELD: Mutex<(Vec<PathBuf>, u64)> = Mutex::new((Vec::new(), 0));
    let held = || HELD.lock().unwrap_or_else(|p| p.into_inner());
    if paths.is_empty() {
        return;
    }
    let mine = {
        let mut h = held();
        h.0.extend(paths);
        h.1 += 1;
        h.1
    };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        let batch = {
            let mut h = held();
            // A later arrival has its own wait.
            if h.1 != mine {
                return;
            }
            std::mem::take(&mut h.0)
        };
        opened(&app, batch, "service");
    });
}

fn main() {
    #[cfg(target_os = "linux")]
    linux::start();
    let app = tauri::Builder::default()
        // First, so a second launch hands its files over and stops before doing anything else.
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            front(app);
            launched(app, args, Path::new(&cwd));
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(Pending::default())
        .invoke_handler(tauri::generate_handler![commands::inspect, commands::compress, commands::cancel, commands::estimate, commands::save, commands::save_beside, commands::render_page, commands::reveal, commands::take_opened, menu::set_menu, menu::show_menu, menu::open_releases])
        .on_menu_event(|app, event| menu::chosen(app, event.id().as_ref()))
        .setup(|app| {
            let handle = app.handle().clone();
            let temp = TempRoot::new()?;
            app.manage(Queue::new(temp, move |e| {
                let _ = handle.emit("pulp://job", e);
            }));
            #[cfg(target_os = "macos")]
            {
                let handle = app.handle().clone();
                services::register(move |paths| opened(&handle, paths, "service"));
            }
            #[cfg(windows)]
            if let Some(w) = app.get_webview_window("main")
                && !win::keep_alt_from_the_menu(w.hwnd()?.0)
            {
                eprintln!("Alt is not kept from the menu");
            }
            #[cfg(target_os = "linux")]
            if let Err(e) = linux::quit_on_signals(app.handle().clone()) {
                eprintln!("signals are not handled: {e}");
            }
            #[cfg(not(target_os = "linux"))]
            let cwd = std::env::current_dir().unwrap_or_default();
            #[cfg(target_os = "linux")]
            let cwd = linux::start_folder();
            launched(app.handle(), std::env::args_os(), &cwd);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the app failed to start");
    #[cfg(target_os = "linux")]
    linux::arrived();
    app.run(|app, event| match event {
        #[cfg(target_os = "macos")]
        RunEvent::Opened { urls } => opened(app, urls.iter().filter_map(|u| u.to_file_path().ok()).collect(), "open"),
        RunEvent::Exit => {
            if let Some(queue) = app.try_state::<Queue>() {
                queue.shutdown();
            }
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> (Vec<PathBuf>, Vec<PathBuf>) {
        arguments(args.iter().copied(), Path::new("/here"))
    }

    #[test]
    fn files_are_opened_and_those_after_squeeze_start_themselves() {
        let at = |names: &[&str]| names.iter().map(|n| Path::new("/here").join(n)).collect::<Vec<_>>();
        assert_eq!(parse(&["pulp"]), (vec![], vec![]));
        assert_eq!(parse(&["pulp", "a b, c.pdf", "文件.pdf"]), (at(&["a b, c.pdf", "文件.pdf"]), vec![]));
        assert_eq!(parse(&["pulp", "--squeeze", "a.pdf"]), (vec![], at(&["a.pdf"])));
        assert_eq!(parse(&["pulp", "a.pdf", "--squeeze", "b.pdf", "c.pdf"]), (at(&["a.pdf"]), at(&["b.pdf", "c.pdf"])));
        // Other flags and empty arguments are not files.
        assert_eq!(parse(&["pulp", "-x.pdf", "", "--squeeze", "-psn_0"]), (vec![], vec![]));
        // An absolute path stays as it is.
        assert_eq!(parse(&["pulp", "--squeeze", "/there/a.pdf"]), (vec![], vec![PathBuf::from("/there/a.pdf")]));
    }
}
