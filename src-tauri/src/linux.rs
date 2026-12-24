// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! What Linux is asked to do: open a page or a file, show a file in the file manager, and keep
//! an AppImage's own libraries to itself.

#[cfg(target_os = "linux")]
pub use shell::{arrived, inside_frame, open, open_document, quit_on_signals, reveal, start, start_folder};

use std::ffi::OsString;
use std::path::Path;

/// What an AppImage's start script sets for the bundle alone.
const BUNDLE_ONLY: &[&str] = &[
    "APPDIR", "APPIMAGE", "ARGV0", "OWD", "GDK_BACKEND", "GTK_THEME", "GTK_DATA_PREFIX", "GTK_EXE_PREFIX", "GTK_PATH",
    "GTK_IM_MODULE_FILE", "GDK_PIXBUF_MODULE_FILE", "GDK_PIXBUF_MODULEDIR", "GIO_MODULE_DIR", "GIO_EXTRA_MODULES",
    "GSETTINGS_SCHEMA_DIR", "PYTHONHOME", "PYTHONDONTWRITEBYTECODE",
];

/// What to change in the environment of another program started from the AppImage unpacked at
/// `appdir`: `None` takes a variable out, else its list without the bundle's own folders.
#[cfg(any(target_os = "linux", test))]
fn without_bundle(vars: impl IntoIterator<Item = (OsString, OsString)>, appdir: &Path) -> Vec<(OsString, Option<OsString>)> {
    let mut changes = Vec::new();
    for (name, value) in vars {
        if BUNDLE_ONLY.iter().any(|n| name == *n) {
            changes.push((name, None));
            continue;
        }
        let parts: Vec<_> = std::env::split_paths(&value).collect();
        if !parts.iter().any(|p| p.starts_with(appdir)) {
            continue;
        }
        let kept: Vec<_> = parts.into_iter().filter(|p| !p.as_os_str().is_empty() && !p.starts_with(appdir)).collect();
        let value = if kept.is_empty() { None } else { std::env::join_paths(kept).ok() };
        changes.push((name, value));
    }
    changes
}

/// The `file://` address of an absolute path, byte by byte.
#[cfg(any(target_os = "linux", test))]
fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

#[cfg(target_os = "linux")]
mod shell {
    use super::{file_uri, without_bundle};
    use std::ffi::OsStr;
    use std::io::{self, Read};
    use std::os::fd::IntoRawFd;
    use std::os::unix::net::UnixStream;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
    use std::time::Duration;
    use tauri::{AppHandle, Manager, WebviewWindow};

    const DMABUF: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    static SET_DMABUF: AtomicBool = AtomicBool::new(false);
    /// Where the person started the app, and the folder to go back to after that.
    static FOLDERS: OnceLock<(PathBuf, Option<PathBuf>)> = OnceLock::new();

    /// The unpacked AppImage this program runs from. `APPDIR` alone may be another app's.
    fn bundle() -> Option<PathBuf> {
        let dir = PathBuf::from(std::env::var_os("APPDIR")?);
        std::env::current_exe().ok()?.starts_with(&dir).then_some(dir)
    }

    /// Call first in `main`, while there is one thread.
    ///
    /// WebKitGTK's DMABUF renderer leaves the window blank or flickering with NVIDIA's own driver,
    /// so it is turned off where that driver is loaded, unless the person has said otherwise.
    ///
    /// An AppImage runs inside its own `usr`, which WebKit needs to find its helper programs.
    /// File names are read, and handed to a running instance, from the folder the person was in,
    /// so the app is there until [`arrived`].
    pub fn start() {
        if Path::new("/proc/driver/nvidia/version").exists() && std::env::var_os(DMABUF).is_none() {
            // SAFETY: nothing else runs yet.
            unsafe { std::env::set_var(DMABUF, "1") };
            SET_DMABUF.store(true, Ordering::Relaxed);
        }
        let mut back = None;
        if let Some(dir) = bundle()
            && let Ok(inside) = std::env::current_dir()
            && inside.starts_with(&dir)
            && let Some(before) = std::env::var_os("OWD")
            && std::env::set_current_dir(before).is_ok()
        {
            back = Some(inside);
        }
        let _ = FOLDERS.set((std::env::current_dir().unwrap_or_default(), back));
    }

    /// No other instance took the files: back inside the bundle, before the window is made.
    pub fn arrived() {
        if let Some((_, Some(inside))) = FOLDERS.get() {
            let _ = std::env::set_current_dir(inside);
        }
    }

    pub fn start_folder() -> PathBuf {
        FOLDERS.get().map(|f| f.0.clone()).unwrap_or_default()
    }

    /// Open a web page, a file or a folder with whatever the person has for it. Not waited for:
    /// `xdg-open` can stay as long as the program it starts.
    pub fn open(target: impl AsRef<OsStr>) -> io::Result<()> {
        let mut command = Command::new("xdg-open");
        command.arg(target).stdin(Stdio::null()).current_dir("/");
        if let Some(dir) = bundle() {
            for (name, value) in without_bundle(std::env::vars_os(), &dir) {
                match value {
                    Some(v) => command.env(name, v),
                    None => command.env_remove(name),
                };
            }
        }
        if SET_DMABUF.load(Ordering::Relaxed) {
            command.env_remove(DMABUF);
        }
        let mut child = command.spawn()?;
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    /// Open a file that came with the app. An AppImage's files go when it quits, and sandboxed
    /// viewers cannot see them, so a copy in the cache folder is opened.
    pub fn open_document(app: &AppHandle, file: &Path) -> io::Result<()> {
        if bundle().is_some()
            && let Some(name) = file.file_name()
            && let Ok(cache) = app.path().app_cache_dir()
        {
            let copy = cache.join(name);
            std::fs::create_dir_all(&cache)?;
            // The one in the bundle is read-only, and so would the copy of it be.
            std::fs::write(&copy, std::fs::read(file)?)?;
            return open(copy);
        }
        open(file)
    }

    /// Ask the file manager to show the file, selected; without one that can, open its folder.
    /// On its own thread: the window never waits for either.
    pub fn reveal(path: &Path) -> io::Result<()> {
        let path = std::path::absolute(path)?;
        std::thread::spawn(move || {
            if show_items(&file_uri(&path)).is_err()
                && let Some(folder) = path.parent()
                && let Err(e) = open(folder)
            {
                eprintln!("the folder could not be opened: {e}");
            }
        });
        Ok(())
    }

    fn show_items(uri: &str) -> zbus::Result<()> {
        const NAME: &str = "org.freedesktop.FileManager1";
        let bus = zbus::blocking::connection::Builder::session()?.method_timeout(Duration::from_secs(5)).build()?;
        bus.call_method(Some(NAME), "/org/freedesktop/FileManager1", Some(NAME), "ShowItems", &(vec![uri], ""))?;
        Ok(())
    }

    static SIGNALLED: AtomicI32 = AtomicI32::new(-1);

    extern "C" fn signalled(_: libc::c_int) {
        // SAFETY: `write` is safe in a signal handler; the socket is never closed.
        unsafe { libc::write(SIGNALLED.load(Ordering::Relaxed), [0u8].as_ptr().cast(), 1) };
    }

    /// Ending the session or `kill` quits as closing the window does, so temporary folders go.
    pub fn quit_on_signals(app: AppHandle) -> io::Result<()> {
        let (mut read, write) = UnixStream::pair()?;
        SIGNALLED.store(write.into_raw_fd(), Ordering::Relaxed);
        for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            let handler: extern "C" fn(libc::c_int) = signalled;
            // SAFETY: the handler only writes a byte.
            unsafe { libc::signal(signal, handler as libc::sighandler_t) };
        }
        std::thread::spawn(move || {
            if read.read_exact(&mut [0]).is_ok() {
                app.exit(0);
            }
        });
        Ok(())
    }

    /// Where the window's content begins inside its frame, in logical pixels. Zero where the
    /// desktop draws the title bar; where GTK draws it (GNOME on Wayland), menus are placed from
    /// the corner of the title bar's shadow.
    pub fn inside_frame(window: &WebviewWindow) -> (f64, f64) {
        let (tx, rx) = std::sync::mpsc::channel();
        let w = window.clone();
        let _ = window.run_on_main_thread(move || {
            use gtk::prelude::WidgetExt;
            let at = w.default_vbox().ok().zip(w.gtk_window().ok()).and_then(|(content, frame)| content.translate_coordinates(&frame, 0, 0));
            let _ = tx.send(at);
        });
        rx.recv_timeout(Duration::from_secs(1)).ok().flatten().map_or((0.0, 0.0), |(x, y)| (x.into(), y.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_programs_do_not_get_the_bundles_folders() {
        let vars = [
            ("APPDIR", "/tmp/.mount_a"),
            ("GTK_PATH", "/tmp/.mount_a//usr/lib/gtk-3.0:/usr/lib/gtk-3.0"),
            ("LD_LIBRARY_PATH", "/tmp/.mount_a/usr/lib/:/tmp/.mount_a/lib/:"),
            ("PATH", "/tmp/.mount_a/usr/bin/:/usr/bin:/bin"),
            ("XDG_DATA_DIRS", "/tmp/.mount_a/usr/share:/usr/share:/usr/local/share"),
            ("HOME", "/home/a"),
            ("OTHER", "/tmp/.mount_ab/usr"),
        ];
        let changes = without_bundle(vars.map(|(n, v)| (n.into(), v.into())), Path::new("/tmp/.mount_a"));
        let expected = [("APPDIR", None), ("GTK_PATH", None), ("LD_LIBRARY_PATH", None), ("PATH", Some("/usr/bin:/bin")), ("XDG_DATA_DIRS", Some("/usr/share:/usr/local/share"))];
        assert_eq!(changes, expected.map(|(n, v)| (OsString::from(n), v.map(OsString::from))));
    }

    #[test]
    fn file_addresses_are_percent_encoded() {
        assert_eq!(file_uri(Path::new("/home/a/x-y_1.~.pdf")), "file:///home/a/x-y_1.~.pdf");
        assert_eq!(file_uri(Path::new("/a b/文.pdf")), "file:///a%20b/%E6%96%87.pdf");
        assert_eq!(file_uri(Path::new("/q\"u'o#t?e%,.pdf")), "file:///q%22u%27o%23t%3Fe%25%2C.pdf");
    }
}
