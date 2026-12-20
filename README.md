# Agy Hub

A lightweight native Windows desktop shell for the **Antigravity CLI (`agy`)** hub UI.
It starts the `agy` hub server in the background and shows it in a small WebView2 window,
with a floating Picture-in-Picture mode for quick prompts.

<p align="center"><img src="agy.png" width="96" alt="Agy Hub icon"></p>

## Features

- **One-click launch**: starts `agy --hub --hub-port 4400` hidden and loads it in a native window.
- **Picture-in-Picture / floating prompt** (`Alt+Shift+P`): shrinks to a small window docked in the screen corner; remembers its size and position.
- **Always on top** (`Alt+Shift+T`).
- **Adjustable opacity** in PiP mode (100% / 90% / 78%).
- Dark title bar and a purple glow border in PiP mode.
- Tiny footprint: Rust + [wry](https://github.com/tauri-apps/wry) / [tao](https://github.com/tauri-apps/tao), ~1 MB executable.
- Cleans up the background `agy` server when the window closes.

Global hotkeys also have in-app fallbacks if another program has already taken them.

## Requirements

- Windows 10/11 (x64)
- [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) (preinstalled on Windows 11)
- [Antigravity CLI](https://antigravity.google) installed and signed in. Agy Hub looks for
  `%USERPROFILE%\.gemini\bin\agy.exe`, then falls back to `agy` on your `PATH`.

## Install

Download `AgyHub-Setup.exe` from the [Releases](../../releases) page and run it
(per-user install, no admin rights needed). `AgyHub.exe` and `WebView2Loader.dll` must stay in the same folder if you use the portable files instead.

## Usage

| Action | Shortcut |
| --- | --- |
| Toggle Picture-in-Picture | `Alt+Shift+P` |
| Toggle Always on Top | `Alt+Shift+T` |

Window settings are stored in `%LOCALAPPDATA%\AgyHub`.

If the window shows *"Agy server could not start"*, make sure `agy` is installed, signed in, and that port `4400` is free.

## Build from source

Requires [Rust](https://rustup.rs) (stable, MSVC or GNU toolchain on Windows).

```powershell
cd app
cargo build --release
# output: app\target\release\agy-hub.exe
```

Copy `WebView2Loader.dll` next to the exe if your build produced it separately
(found under `app\target\release\build\webview2-com-sys-*\out\x64\`).

### Build the installer

1. Place `AgyHub.exe` (the built exe) and `WebView2Loader.dll` in `installer/`.
2. Compile `installer/AgyHub.iss` with [Inno Setup](https://jrsoftware.org/isinfo.php).
3. The installer is written to `dist/AgyHub-Setup.exe`.

## Project layout

```
app/            Rust source (main.rs), Cargo manifest, build script, icons
installer/      Inno Setup script
agy.ico/png     App icon
```

## Disclaimer

Agy Hub is an unofficial community project and is not affiliated with or endorsed by Google or the Antigravity team.

## License

[MIT](LICENSE)
