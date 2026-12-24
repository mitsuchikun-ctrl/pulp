// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
//! The menu bar, in the window's language. The words come from the window (src/i18n), so there
//! is one place for them; this only arranges them. Until the window has spoken, the system's
//! English menus stand. Windows and Linux have no menu bar: a button in the window pops up a
//! short menu.

use serde::Deserialize;
use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem};
#[cfg(target_os = "macos")]
use tauri::menu::{HELP_SUBMENU_ID, Submenu, WINDOW_SUBMENU_ID};
use tauri::path::BaseDirectory;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

const ACKNOWLEDGEMENTS: &str = "acknowledgements";
const CHECK_UPDATES: &str = "check-updates";
/// The only page the app ever opens in a browser.
const RELEASES: &str = "https://github.com/mitsuchikun-ctrl/pulp/releases/latest";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
// The short menu uses only some of them.
#[cfg_attr(not(target_os = "macos"), derive(Clone), allow(dead_code))]
pub struct Labels {
    about: String,
    check_updates: String,
    acknowledgements: String,
    services: String,
    hide: String,
    hide_others: String,
    show_all: String,
    quit: String,
    file: String,
    close: String,
    edit: String,
    undo: String,
    redo: String,
    cut: String,
    copy: String,
    paste: String,
    select_all: String,
    view: String,
    full_screen: String,
    window: String,
    minimize: String,
    zoom: String,
    help: String,
}

/// The words the window last gave, for the menu it asks for later.
#[cfg(not(target_os = "macos"))]
static WORDS: std::sync::Mutex<Option<Labels>> = std::sync::Mutex::new(None);

fn about(app: &AppHandle) -> AboutMetadata<'static> {
    let info = app.package_info();
    AboutMetadata { name: Some(info.name.clone()), version: Some(info.version.to_string()), ..Default::default() }
}

#[cfg(target_os = "macos")]
fn build(app: &AppHandle, l: &Labels) -> tauri::Result<()> {
    use PredefinedMenuItem as P;
    let line = || P::separator(app);
    let info = app.package_info();

    let app_menu = Submenu::with_items(app, &info.name, true, &[
        &P::about(app, Some(&l.about), Some(about(app)))?,
        &MenuItem::with_id(app, CHECK_UPDATES, &l.check_updates, true, None::<&str>)?,
        &MenuItem::with_id(app, ACKNOWLEDGEMENTS, &l.acknowledgements, true, None::<&str>)?,
        &line()?,
        &P::services(app, Some(&l.services))?,
        &line()?,
        &P::hide(app, Some(&l.hide))?,
        &P::hide_others(app, Some(&l.hide_others))?,
        &P::show_all(app, Some(&l.show_all))?,
        &line()?,
        &P::quit(app, Some(&l.quit))?,
    ])?;
    let file = Submenu::with_items(app, &l.file, true, &[&P::close_window(app, Some(&l.close))?])?;
    let edit = Submenu::with_items(app, &l.edit, true, &[
        &P::undo(app, Some(&l.undo))?,
        &P::redo(app, Some(&l.redo))?,
        &line()?,
        &P::cut(app, Some(&l.cut))?,
        &P::copy(app, Some(&l.copy))?,
        &P::paste(app, Some(&l.paste))?,
        &P::select_all(app, Some(&l.select_all))?,
    ])?;
    let view = Submenu::with_items(app, &l.view, true, &[&P::fullscreen(app, Some(&l.full_screen))?])?;
    let window = Submenu::with_id_and_items(app, WINDOW_SUBMENU_ID, &l.window, true, &[
        &P::minimize(app, Some(&l.minimize))?,
        &P::maximize(app, Some(&l.zoom))?,
        &line()?,
        &P::close_window(app, Some(&l.close))?,
    ])?;
    let help = Submenu::with_id(app, HELP_SUBMENU_ID, &l.help, true)?;

    app.set_menu(Menu::with_items(app, &[&app_menu, &file, &edit, &view, &window, &help])?)?;
    // macOS adds its own items (the window list, the help search) to the menus it is told about.
    window.set_as_windows_menu_for_nsapp()?;
    help.set_as_help_menu_for_nsapp()?;
    Ok(())
}

#[tauri::command]
pub fn set_menu(app: AppHandle, labels: Labels) -> Result<(), String> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        *WORDS.lock().unwrap_or_else(|p| p.into_inner()) = Some(labels);
        Ok(())
    }
    #[cfg(target_os = "macos")]
    build(&app, &labels).map_err(|e| e.to_string())
}

#[cfg(not(target_os = "macos"))]
fn pop_up(window: &WebviewWindow, l: &Labels, x: f64, y: f64) -> tauri::Result<()> {
    let app = window.app_handle();
    let menu = Menu::with_items(app, &[
        &MenuItem::with_id(app, CHECK_UPDATES, &l.check_updates, true, None::<&str>)?,
        &MenuItem::with_id(app, ACKNOWLEDGEMENTS, &l.acknowledgements, true, None::<&str>)?,
        &PredefinedMenuItem::separator(app)?,
        &PredefinedMenuItem::about(app, Some(&l.about), Some(about(app)))?,
    ])?;
    #[cfg(target_os = "linux")]
    let (x, y) = {
        let (left, top) = crate::linux::inside_frame(window);
        (x + left, y + top)
    };
    window.popup_menu_at(&menu, tauri::LogicalPosition::new(x, y))
}

/// Windows and Linux: pop up the menu at (`x`, `y`), in logical pixels from the top left corner of the
/// window's content. Async, so the menu is not run from inside the web view's own message.
#[tauri::command]
pub async fn show_menu(window: WebviewWindow, x: f64, y: f64) -> Result<(), String> {
    #[cfg(not(target_os = "macos"))]
    {
        let words = WORDS.lock().unwrap_or_else(|p| p.into_inner()).clone();
        if let Some(l) = words {
            pop_up(&window, &l, x, y).map_err(|e| e.to_string())?;
        }
    }
    #[cfg(target_os = "macos")]
    let _ = (window, x, y);
    Ok(())
}

#[tauri::command]
pub fn open_releases() -> Result<(), String> {
    #[cfg(windows)]
    return crate::win::open(RELEASES).map_err(|e| e.to_string());
    #[cfg(target_os = "linux")]
    return crate::linux::open(RELEASES).map_err(|e| e.to_string());
    #[cfg(target_os = "macos")]
    std::process::Command::new("/usr/bin/open").arg(RELEASES).status().map(drop).map_err(|e| e.to_string())
}

pub fn chosen(app: &AppHandle, id: &str) {
    // The window does the check and shows the dialog, so it comes forward first.
    if id == CHECK_UPDATES {
        crate::front(app);
        let _ = app.emit("pulp://check-updates", ());
    }
    if id == ACKNOWLEDGEMENTS
        && let Ok(file) = app.path().resolve("licences/Acknowledgements.txt", BaseDirectory::Resource)
    {
        #[cfg(windows)]
        let _ = crate::win::open(&file.to_string_lossy());
        #[cfg(target_os = "linux")]
        let _ = crate::linux::open_document(app, &file);
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("/usr/bin/open").arg(file).status();
    }
}
