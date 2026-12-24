// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! What Windows is asked to do: show a file in Explorer, open a page or a file, and keep Alt from
//! opening a menu that is not there.

#[cfg(windows)]
pub use shell::{keep_alt_from_the_menu, open, reveal};

/// A path as the shell takes it: Tauri's resource paths can carry the `\\?\` prefix.
#[cfg(any(windows, test))]
fn plain(path: &str) -> String {
    match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => path.strip_prefix(r"\\?\").unwrap_or(path).to_string(),
    }
}

/// Whether a window message asks for the keyboard's way into the menu bar: what Alt on its own
/// and F10 send. Alt+Space has a space as `lparam` and still opens the window's own menu.
#[cfg(any(windows, test))]
fn into_the_menu_bar(message: u32, wparam: usize, lparam: isize) -> bool {
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_KEYMENU: usize = 0xF100;
    // Windows keeps the low four bits of the command for itself.
    message == WM_SYSCOMMAND && wparam & 0xFFF0 == SC_KEYMENU && lparam == 0
}

#[cfg(windows)]
mod shell {
    use super::{into_the_menu_bar, plain};
    use std::ffi::OsStr;
    use std::io;
    use std::os::windows::{ffi::OsStrExt, process::CommandExt};
    use std::path::Path;
    use std::ptr::{null, null_mut};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, ILClone, ILFindLastID, ILFree, ILRemoveLastID, RemoveWindowSubclass, SHOpenFolderAndSelectItems, SHParseDisplayName, SetWindowSubclass, ShellExecuteW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, FindWindowW, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT, SW_SHOWNORMAL, TranslateMessage, WM_NCDESTROY};

    fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
        s.as_ref().encode_wide().chain([0]).collect()
    }

    /// The shell wants COM, set up its own way: a thread for the one job. `f` hands its answer
    /// to the caller, who waits for no more than that, and can go on working after it.
    fn on_com_thread(f: impl FnOnce(&dyn Fn(bool)) + Send + 'static) -> bool {
        let (answer, answered) = mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY: undone on this thread when it succeeded.
            let com = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
            f(&|done| {
                let _ = answer.send(done);
            });
            if com >= 0 {
                // SAFETY: pairs with the call above.
                unsafe { CoUninitialize() };
            }
        });
        answered.recv().unwrap_or(false)
    }

    /// Handle this thread's messages for a while.
    fn pump(time: Duration) {
        let end = Instant::now() + time;
        let mut message = MSG::default();
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            // SAFETY: no handles to wait for, only messages; `message` is filled before it is used.
            unsafe {
                MsgWaitForMultipleObjects(0, null(), 0, left.as_millis() as u32, QS_ALLINPUT);
                while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    }

    /// The class of Explorer's folder windows.
    const EXPLORER_WINDOW: &str = "CabinetWClass";

    fn explorer_is_open() -> bool {
        let class = wide(EXPLORER_WINDOW);
        // SAFETY: a terminated string.
        unsafe { !FindWindowW(class.as_ptr(), null()).is_null() }
    }

    /// Whether the person has, since `before` was in front, turned to something that is neither
    /// Explorer nor this app.
    fn turned_elsewhere(before: HWND) -> bool {
        let mut class = [0u16; 64];
        let mut process = 0;
        // SAFETY: the buffer's own length is given; a window that has gone gives nothing.
        let (front, length) = unsafe {
            let front = GetForegroundWindow();
            GetWindowThreadProcessId(front, &mut process);
            (front, GetClassNameW(front, class.as_mut_ptr(), class.len() as i32))
        };
        !front.is_null() && front != before && process != std::process::id() && String::from_utf16_lossy(&class[..length.max(0) as usize]) != EXPLORER_WINDOW
    }

    /// Open the file's folder in Explorer with the file selected.
    pub fn reveal(path: &Path) -> io::Result<()> {
        // Absolute also turns every "/" into "\", which the shell insists on.
        let path = plain(&std::path::absolute(path)?.to_string_lossy());
        let name = wide(&path);
        let shown = on_com_thread(move |answer| {
            let mut item = null_mut();
            // SAFETY: a terminated string in; `child` points into `item`; both lists made here are
            // freed, after their last use.
            unsafe {
                if SHParseDisplayName(name.as_ptr(), null_mut(), &mut item, 0, null_mut()) < 0 {
                    return answer(false);
                }
                // The folder and the one child in it: given the item alone, Windows 11's Explorer
                // can open the folder with nothing selected.
                let folder = ILClone(item);
                if !folder.is_null() && ILRemoveLastID(folder) != 0 {
                    let child = ILFindLastID(item).cast_const();
                    let select = || SHOpenFolderAndSelectItems(folder, 1, &child, 0) >= 0;
                    let (was_open, front) = (explorer_is_open(), GetForegroundWindow());
                    let done = select();
                    answer(done);
                    if done {
                        // An Explorer that was not running yet can open the folder and lose the
                        // selection. Asked once more, when its window is there, it selects in it.
                        if !was_open {
                            let end = Instant::now() + Duration::from_secs(5);
                            while !explorer_is_open() && Instant::now() < end {
                                pump(Duration::from_millis(100));
                            }
                            if explorer_is_open() {
                                pump(Duration::from_secs(1));
                                if !turned_elsewhere(front) {
                                    select();
                                }
                            }
                        }
                        // The shell can finish its work through messages after the call.
                        pump(Duration::from_secs(5));
                    }
                } else {
                    answer(false);
                }
                ILFree(folder);
                ILFree(item);
            }
        });
        if !shown {
            // Quoted by hand: Explorer reads its command line its own way. A name cannot hold a
            // quote. It exits with 1 when all is well, so the code is not looked at.
            std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn()?;
        }
        Ok(())
    }

    const ALT_SUBCLASS: usize = 0x5075_6c70;

    /// Alt on its own, or F10, would start the loop of a menu bar the window does not have, and the
    /// page stops answering until another key. Every road there, from the web view's process too,
    /// ends in this message to the top window. Call on the window's own thread.
    pub fn keep_alt_from_the_menu(window: HWND) -> bool {
        // SAFETY: a live window of this thread, and a procedure that takes itself off with it.
        unsafe { SetWindowSubclass(window, Some(without_menu_bar), ALT_SUBCLASS, 0) != 0 }
    }

    unsafe extern "system" fn without_menu_bar(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, id: usize, _data: usize) -> LRESULT {
        if into_the_menu_bar(message, wparam, lparam) {
            return 0;
        }
        // SAFETY: the arguments as they came.
        unsafe {
            if message == WM_NCDESTROY {
                RemoveWindowSubclass(window, Some(without_menu_bar), id);
            }
            DefSubclassProc(window, message, wparam, lparam)
        }
    }

    /// Open a web page or a file with whatever the person has for it.
    pub fn open(target: &str) -> io::Result<()> {
        let (verb, target) = (wide("open"), wide(plain(target)));
        // SAFETY: terminated strings that outlive the call.
        let done = on_com_thread(move |answer| answer(unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), target.as_ptr(), null(), null(), SW_SHOWNORMAL) } as isize > 32));
        if done { Ok(()) } else { Err(io::Error::other("Windows could not open it")) }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_alt_alone_and_f10_are_kept_from_the_menu() {
        let into = super::into_the_menu_bar;
        assert!(into(0x0112, 0xF100, 0) && into(0x0112, 0xF102, 0));
        // Alt+Space, Alt+F4 (close), and a key message.
        assert!(!into(0x0112, 0xF100, ' ' as isize));
        assert!(!into(0x0112, 0xF060, 0));
        assert!(!into(0x0105, 0xF100, 0));
    }

    #[test]
    fn the_long_path_prefix_is_taken_off() {
        assert_eq!(super::plain(r"\\?\C:\Program Files\Pulp\a, b.txt"), r"C:\Program Files\Pulp\a, b.txt");
        assert_eq!(super::plain(r"\\?\UNC\server\share\文件.pdf"), r"\\server\share\文件.pdf");
        assert_eq!(super::plain(r"C:\x.pdf"), r"C:\x.pdf");
    }
}
