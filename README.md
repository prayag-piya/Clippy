# Clippy

A lightweight clipboard history manager for macOS built with [Tauri](https://tauri.app/) (Rust + vanilla JS).

Clippy lives in your system tray and lets you capture, browse, and re-paste up to 50 recent clipboard entries — all without leaving your keyboard.

---

## Features

- Stores up to 50 clipboard entries in memory (nothing written to disk)
- Global shortcuts to capture and open the popup
- Popup appears near your cursor, stays on top, and closes on `Esc`
- Clicking an entry writes it back to the clipboard and auto-pastes it
- System tray icon with a Show / Quit menu

---

## Requirements

- macOS (paste automation relies on `osascript`)
- [Rust + Cargo](https://www.rust-lang.org/tools/install)
- [Node.js](https://nodejs.org/) (for the Tauri CLI)
- [Tauri CLI v2](https://tauri.app/start/): `cargo install tauri-cli --version "^2"`

> **macOS Accessibility permission** — on first use, macOS will prompt you to grant Accessibility access so Clippy can send the `Cmd+V` keystroke after selecting an entry. Without it, the entry is still written to the clipboard but the auto-paste step is skipped.

---

## Getting Started

```bash
# Clone the repo
git clone <repo-url>
cd clippy

# Install JS dependencies
npm install

# Run in development mode
cargo tauri dev

# Build a release bundle (.app / .dmg)
cargo tauri build
```

---

## How It Works

### Architecture

```
┌─────────────────────────────────────────────────┐
│  Tauri app (Rust backend)                       │
│                                                 │
│  ClipboardState ─── VecDeque<String> (≤ 50)    │
│  Global shortcuts ─ Cmd+Shift+C / Cmd+Shift+V  │
│  System tray icon                               │
│  IPC commands ──── get_clipboard_history        │
│                    select_clipboard_entry       │
│                    hide_popup                   │
└───────────────┬─────────────────────────────────┘
                │ Tauri IPC (invoke / emit)
┌───────────────▼─────────────────────────────────┐
│  Webview frontend (HTML / CSS / JS)             │
│                                                 │
│  Renders clipboard list                         │
│  Handles click → invoke select_clipboard_entry  │
│  Listens for "clipboard-updated" event          │
└─────────────────────────────────────────────────┘
```

### Capture flow (`Cmd+Shift+C`)

1. Global shortcut fires → `capture_clipboard_to_history` is called
2. Reads the current system clipboard via `arboard`
3. If the value is new, it's pushed to the front of the `VecDeque`; duplicates are de-duplicated and moved to the top
4. A `clipboard-updated` event is emitted to the webview so the list re-renders live

### Show flow (`Cmd+Shift+V` or tray click)

1. `show_popup_near_cursor` reads the current mouse position via `device_query`
2. The popup window is positioned at cursor + 14 px offset, resized, shown, and focused

### Select / paste flow (click an entry)

1. Frontend calls `invoke("select_clipboard_entry", { index })`
2. Rust writes the chosen entry back to the system clipboard
3. The popup is hidden
4. After an 80 ms delay (to return focus to the previous app), `osascript` sends `Cmd+V`

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Cmd+Shift+C` | Capture current clipboard to history |
| `Cmd+Shift+V` | Open the clipboard popup |
| `Esc` | Close the popup |

---

## Project Structure

```
clippy/
├── src/                    # Frontend
│   ├── index.html
│   ├── main.js             # Clipboard list rendering & IPC calls
│   └── styles.css
└── src-tauri/              # Rust backend
    ├── Cargo.toml
    ├── tauri.conf.json
    └── src/
        ├── main.rs         # Entry point
        └── lib.rs          # All app logic
```

---

## Security Notes

- **Clipboard data stays in memory** — nothing is written to disk or sent over the network.
- **XSS caveat** — clipboard entries are rendered via `innerHTML`. If you copy malicious HTML (e.g. `<img src=x onerror=...>`), it will execute inside the webview. The practical risk is low (no network access, sandboxed process), but be aware if you regularly copy untrusted HTML.
- **CSP is currently disabled** (`"csp": null` in `tauri.conf.json`). Setting a strict policy is recommended for hardening.
- **Accessibility permission** — the app requests macOS Accessibility access solely to send the paste keystroke. It does not read any other input.

---

## Dependencies

| Crate / Package | Purpose |
|---|---|
| `tauri` v2 | App framework, window management, IPC |
| `tauri-plugin-global-shortcut` | Register system-wide keyboard shortcuts |
| `arboard` | Read / write the system clipboard |
| `device_query` | Read current mouse cursor position |
| `serde` / `serde_json` | Serialization for IPC payloads |
