use std::collections::VecDeque;
use std::process::Command;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use arboard::Clipboard;
use device_query::{DeviceQuery, DeviceState};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, PhysicalPosition, Position, State,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

const MAX_ENTRIES: usize = 50;
const POPUP_WIDTH: f64 = 360.0;
const POPUP_HEIGHT: f64 = 440.0;
const POPUP_OFFSET: i32 = 14;

struct ClipboardState {
    entries: Mutex<VecDeque<String>>,
}

fn read_system_clipboard() -> Option<String> {
    let mut clipboard = Clipboard::new().ok()?;
    let text = clipboard.get_text().ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_string())
}

fn write_system_clipboard(value: &str) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(|e| format!("clipboard init failed: {e}"))?;
    clipboard
        .set_text(value.to_string())
        .map_err(|e| format!("clipboard write failed: {e}"))
}

#[cfg(target_os = "macos")]
fn trigger_paste_shortcut() -> Result<(), String> {
    let script = r#"tell application "System Events" to keystroke "v" using command down"#;
    let status = Command::new("osascript")
        .arg("-e")
        .arg(script)
        .status()
        .map_err(|e| format!("failed to run osascript: {e}"))?;

    if !status.success() {
        return Err("osascript paste command failed".to_string());
    }

    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn trigger_paste_shortcut() -> Result<(), String> {
    Ok(())
}

fn push_clipboard_entry(state: &ClipboardState, value: String) {
    let mut entries = state.entries.lock().unwrap();
    if entries.front().map(|v| v == &value).unwrap_or(false) {
        return;
    }

    if let Some(existing_index) = entries.iter().position(|v| v == &value) {
        entries.remove(existing_index);
    }

    entries.push_front(value);
    while entries.len() > MAX_ENTRIES {
        entries.pop_back();
    }
}

fn current_entries(state: &ClipboardState) -> Vec<String> {
    state.entries.lock().unwrap().iter().cloned().collect()
}

fn emit_entries(app: &tauri::AppHandle, state: &ClipboardState) {
    let payload = current_entries(state);
    if let Err(error) = app.emit("clipboard-updated", payload) {
        eprintln!("failed to emit clipboard-updated: {error}");
    }
}

fn show_popup_near_cursor(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        eprintln!("main window not found");
        return;
    };

    let mouse = DeviceState::new().get_mouse().coords;
    let x = mouse.0 + POPUP_OFFSET;
    let y = mouse.1 + POPUP_OFFSET;

    if let Err(error) = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
        POPUP_WIDTH,
        POPUP_HEIGHT,
    ))) {
        eprintln!("failed to set popup size: {error}");
    }

    if let Err(error) = window.set_position(Position::Physical(PhysicalPosition::new(x, y))) {
        eprintln!("failed to set popup position: {error}");
    }

    if let Err(error) = window.show() {
        eprintln!("failed to show window: {error}");
    }

    if let Err(error) = window.set_focus() {
        eprintln!("failed to focus window: {error}");
    }
}

fn capture_clipboard_to_history(app: &tauri::AppHandle) {
    let Some(value) = read_system_clipboard() else {
        return;
    };

    let state = app.state::<ClipboardState>();
    push_clipboard_entry(&state, value);
    emit_entries(app, &state);
}

#[tauri::command]
fn get_clipboard_history(state: State<ClipboardState>) -> Vec<String> {
    current_entries(&state)
}

#[tauri::command]
fn select_clipboard_entry(
    index: usize,
    state: State<ClipboardState>,
    app: tauri::AppHandle,
) -> Result<String, String> {
    let value = {
        let entries = state.entries.lock().unwrap();
        entries
            .get(index)
            .cloned()
            .ok_or_else(|| "clipboard item not found".to_string())?
    };

    write_system_clipboard(&value)?;

    if let Some(window) = app.get_webview_window("main") {
        if let Err(error) = window.hide() {
            eprintln!("failed to hide popup before paste: {error}");
        }
    }

    // Give focus back to the previous app before sending Cmd+V.
    thread::sleep(Duration::from_millis(80));
    if let Err(error) = trigger_paste_shortcut() {
        eprintln!("paste trigger failed: {error}");
    }

    Ok(value)
}

#[tauri::command]
fn hide_popup(app: tauri::AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "main window not found".to_string())?;
    window.hide().map_err(|e| format!("hide failed: {e}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let tray_show = MenuItem::with_id(app, "tray_show", "Show Clippy", true, None::<&str>)?;
            let tray_quit = MenuItem::with_id(app, "tray_quit", "Quit", true, None::<&str>)?;
            let tray_menu = Menu::with_items(app, &[&tray_show, &tray_quit])?;

            let tray_icon = app
                .default_window_icon()
                .ok_or_else(|| tauri::Error::AssetNotFound("default window icon missing".into()))?
                .clone();

            TrayIconBuilder::with_id("clippy-tray")
                .icon(tray_icon)
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event: tauri::menu::MenuEvent| match event.id().as_ref() {
                    "tray_show" => show_popup_near_cursor(app),
                    "tray_quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray: &TrayIcon<_>, event: TrayIconEvent| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_popup_near_cursor(tray.app_handle());
                    }
                })
                .build(app)?;

            let copy_modifiers = if cfg!(target_os = "macos") {
                Modifiers::SUPER | Modifiers::SHIFT
            } else {
                Modifiers::CONTROL | Modifiers::SHIFT
            };

            let copy_shortcut = Shortcut::new(Some(copy_modifiers), Code::KeyC);
            let show_shortcut = Shortcut::new(Some(copy_modifiers), Code::KeyV);

            app.global_shortcut().on_shortcut(copy_shortcut, |app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    capture_clipboard_to_history(app);
                }
            })?;

            app.global_shortcut().on_shortcut(show_shortcut, |app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    show_popup_near_cursor(app);
                }
            })?;

            if let Some(window) = app.get_webview_window("main") {
                window.hide()?;
            }

            Ok(())
        })
        .manage(ClipboardState {
            entries: Mutex::new(VecDeque::new()),
        })
        .invoke_handler(tauri::generate_handler![
            get_clipboard_history,
            select_clipboard_entry,
            hide_popup
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
