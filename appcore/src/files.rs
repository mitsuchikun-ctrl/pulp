// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! The temporary folder, and putting a finished copy where the person wants it. A source file is
//! never written to.

use crate::job::Fault;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const PREFIX: &str = "pulp-tmp-";

/// This process's temporary folder, removed when dropped. Folders left by processes that are
/// gone (a crash) are removed when one is made.
pub struct TempRoot(PathBuf);

impl TempRoot {
    pub fn new() -> io::Result<Self> {
        Self::within(&std::env::temp_dir())
    }

    pub fn within(base: &Path) -> io::Result<Self> {
        for e in std::fs::read_dir(base)?.flatten() {
            if e.file_name().to_str().and_then(|n| n.strip_prefix(PREFIX)?.split('-').next()).is_some_and(gone) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = base.join(format!("{PREFIX}{}-{n}", std::process::id()));
        let mut new = std::fs::DirBuilder::new();
        // Only this person's to read. Windows' temporary folder is already theirs alone.
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut new, 0o700);
        new.recursive(true).create(&dir)?;
        Ok(TempRoot(dir))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn remove(&self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        self.remove();
    }
}

/// Whether the process `pid` names is surely gone.
#[cfg(unix)]
fn gone(pid: &str) -> bool {
    // SAFETY: signal 0 only asks whether the process exists.
    pid.parse::<i32>().is_ok_and(|p| unsafe { libc::kill(p, 0) } != 0 && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH))
}

#[cfg(windows)]
fn gone(pid: &str) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let Ok(pid) = pid.parse::<u32>() else { return false };
    // SAFETY: the handle is only asked for the exit code, and closed.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            // Only "no such process" says so; "access denied" is a process that is there.
            return io::Error::last_os_error().raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32);
        }
        let mut code = 0;
        let ended = GetExitCodeProcess(process, &mut code) != 0 && code != STILL_ACTIVE as u32;
        CloseHandle(process);
        ended
    }
}

#[cfg(unix)]
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

/// By volume and file index, so hard links, short names and other cases of a name are one file.
#[cfg(windows)]
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, GetFileInformationByHandle};
    fn id(path: &Path) -> io::Result<(u32, u32, u32)> {
        // No access asked for: a file someone else holds locked still tells who it is.
        let file = OpenOptions::new().access_mode(0).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(path)?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: an open handle and a structure of the right type to fill.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow))
    }
    let missing = |r: &io::Result<_>| matches!(r, Err(e) if e.kind() == io::ErrorKind::NotFound);
    match (id(a), id(b)) {
        (Ok(a), Ok(b)) => a == b,
        // Two files that are there and cannot be compared count as one: the original is never
        // written to.
        (a, b) => !missing(&a) && !missing(&b),
    }
}

/// Copy `made` to `destination`, replacing a file there (the save dialog has asked), but never
/// one of `sources`, by any of its names.
pub fn save_as(made: &Path, destination: &Path, sources: &[PathBuf]) -> Result<PathBuf, Fault> {
    if sources.iter().any(|s| s == destination || same_file(s, destination)) {
        return Err(Fault::new("invalid", "that is the original file; choose another name"));
    }
    let tmp = reader_ops::pdf::durable::temp_beside(destination, "save");
    let done = (|| {
        let mut out = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        io::copy(&mut File::open(made)?, &mut out)?;
        out.sync_all()?;
        reader_ops::pdf::durable::replace(&tmp, destination)
    })();
    done.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Fault::io(destination, e)
    })?;
    Ok(destination.to_path_buf())
}

/// Save beside `source` as "name (smaller).pdf", then "(smaller 2)" and so on: the first name
/// nothing has. Nothing is ever replaced. `word` is "smaller" in the window's language.
pub fn save_beside(made: &Path, source: &Path, word: &str) -> Result<PathBuf, Fault> {
    // The word is only ever part of a name, never a path.
    let word = if word.is_empty() || word.len() > 60 || word.contains(|c: char| c.is_control() || r#"\/:*?"<>|"#.contains(c)) { "smaller" } else { word };
    let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "document".into());
    // macOS allows 255 bytes a name (Windows 255 UTF-16 units, never more); leave room for the suffix, " (word 9999).pdf".
    let most = 255 - word.len() - " ( 9999).pdf".len();
    let mut stem = stem.as_str();
    while stem.len() > most.min(230) {
        let mut chars = stem.chars();
        chars.next_back();
        stem = chars.as_str();
    }
    let mut input = File::open(made).map_err(|e| Fault::io(made, e))?;
    for n in 1..10_000 {
        let name = if n == 1 { format!("{stem} ({word}).pdf") } else { format!("{stem} ({word} {n}).pdf") };
        let to = source.with_file_name(name);
        let mut out = match OpenOptions::new().write(true).create_new(true).open(&to) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Fault::io(&to, e)),
        };
        let done = io::copy(&mut input, &mut out).and_then(|_| out.flush()).and_then(|_| out.sync_all());
        return match done {
            Ok(()) => Ok(to),
            Err(e) => {
                let _ = std::fs::remove_file(&to);
                Err(Fault::io(&to, e))
            }
        };
    }
    Err(Fault::new("io", "no free name beside the original"))
}
