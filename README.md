# Agy Hub

A lightweight native **Windows and Ubuntu/Linux** desktop shell for the **Antigravity CLI (`agy`)** hub UI.
It starts the `agy` hub server in the background and shows it in a small WebView2 window,
with a floating Picture-in-Picture mode for quick prompts.

<p align="center"><img src="agy.png" width="96" alt="Agy Hub icon"></p>

## Features

- **One-click launch**: starts `agy --hub --hub-port 4400` hidden and loads it in a native window.
- **Picture-in-Picture / floating prompt** (`Alt+Shift+P`): shrinks to a small window docked in the screen corner; remembers its size and position.
- **Push to talk** (hold `Alt+Shift+S`, or hold the mic button in the floating bar): speak, release, and your words appear in the prompt.
- **Live push to talk** (`PTT` button in the floating bar): in Voice mode the mic stays muted until you hold `Alt+Shift+S` or the mic button. The call and the agent's voice keep running.
- **Always on top** (`Alt+Shift+T`).
- **Adjustable opacity** in PiP mode (100% / 90% / 78%).
- Dark title bar and a purple glow border in PiP mode.
- Cross-platform: Windows 10/11 and Ubuntu/Debian (GTK + WebKitGTK).
- Tiny footprint: Rust + [wry](https://github.com/tauri-apps/wry) / [tao](https://github.com/tauri-apps/tao), ~1 MB executable.
- Cleans up the background `agy` server when the window closes.

Global hotkeys also have in-app fallbacks if another program has already taken them.

## Requirements

**Windows**
- Windows 10/11 (x64)
- [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) (preinstalled on Windows 11)

**Ubuntu / Debian**
- Ubuntu 22.04+ (needs `libwebkit2gtk-4.1-0` and `libgtk-3-0`, installed automatically by the `.deb`)

**Both**
- [Antigravity CLI](https://antigravity.google) installed and signed in. Agy Hub looks for
  `agy` in `~/.gemini/bin/` (`%USERPROFILE%\.gemini\bin\agy.exe` on Windows), then on your `PATH`.

## Install

Download from the [Releases](../../releases) page.

- **Windows:** run `AgyHub-Setup.exe` (per-user install, no admin rights needed).
- **Ubuntu/Debian:** `sudo apt install ./agy-hub_*_amd64.deb`, then start **Agy Hub** from the app menu or run `agy-hub`.

For the Windows portable files, `AgyHub.exe` and `WebView2Loader.dll` must stay in the same folder.

## Usage

| Action | Shortcut |
| --- | --- |
| Toggle Picture-in-Picture | `Alt+Shift+P` |
| Toggle Always on Top | `Alt+Shift+T` |
| Push to talk (hold) | `Alt+Shift+S` |

You can also hold the mic button in the floating bar instead of the shortcut.

Window settings are stored in `%LOCALAPPDATA%\AgyHub` (Windows) or `~/.local/share/AgyHub` (Linux).

### Push to talk

What the shortcut does depends on whether a Live (Voice mode) call is running.

**Dictating a prompt (no Live call)**

1. Hold `Alt+Shift+S` and wait for the mic button in the floating bar to turn red.
2. Speak, then release. Your words appear in the prompt box.
3. Check the text and press Enter. Nothing is sent before that.

When used from another app, this brings Agy Hub to the front.

**Talking in Live**

1. Click **PTT** in the floating bar. Purple means on, and the setting is remembered.
2. Start Voice mode. The mic is muted automatically and the call stays connected.
3. Hold `Alt+Shift+S` to talk and release to mute again. The agent keeps listening and replying as usual.

The window stays where it is, so you can talk while working in another app.
With **PTT** off, Live works normally with an open mic, and the push-to-talk shortcut does nothing during a call.
If you click the call's own mute button, your choice is kept until the next push.

**Microphone and privacy**

- Agy Hub has no speech engine of its own. Recording and transcription are done by Antigravity's built-in voice features, so your account's limits apply.
- During a Live call, a muted mic sends silence, not your voice.
- On Windows, allow the microphone when asked the first time.
- On Linux, Agy Hub allows audio-only capture for the hub page and denies camera requests.

**Troubleshooting**

| Problem | Try this |
| --- | --- |
| Mic button turns orange | Open a chat first, or check the microphone permission. Hover over the button for the reason. |
| Mic button stays purple before turning red | Antigravity is still finishing the previous transcription. Keep holding until it turns red. |
| Shortcut does nothing in other apps | Another program may be using `Alt+Shift+S`. Use the shortcut inside Agy Hub, or hold the mic button. |
| Push to talk stopped working after an `agy` update | It relies on the mic and mute buttons in Antigravity's web UI, which may have changed. Please open an issue. |

**Linux notes**
- Push to talk is new on Linux and has not been tested on a real Linux desktop yet. It needs a WebKitGTK build with microphone support.
- Global hotkeys work on X11 sessions. On Wayland the compositor blocks them, so use the in-app buttons and shortcuts instead (or log in with "Ubuntu on Xorg").
- Opacity needs a compositing window manager (the default on GNOME and KDE).

If the window shows *"Agy server could not start"*, make sure `agy` is installed, signed in, and that port `4400` is free.

## Build from source

Requires [Rust](https://rustup.rs) (stable).

**Windows**
```powershell
cd app
cargo build --release
# output: app\target\release\agy-hub.exe
```

**Ubuntu / Debian**
```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libx11-dev libxdo-dev pkg-config build-essential
cd app && cargo build --release
cd .. && packaging/linux/build-deb.sh   # writes dist/agy-hub_<version>_<arch>.deb
```

Copy `WebView2Loader.dll` next to the exe if your build produced it separately
(found under `app\target\release\build\webview2-com-sys-*\out\x64\`).

### Build the Windows installer

1. Place `AgyHub.exe` (the built exe) and `WebView2Loader.dll` in `installer/`.
2. Compile `installer/AgyHub.iss` with [Inno Setup](https://jrsoftware.org/isinfo.php).
3. The installer is written to `dist/AgyHub-Setup.exe`.

## Project layout

```
app/src/            Shared UI/window logic (main.rs)
app/src/platform/   Per-OS code: windows.rs (Win32), linux.rs (GTK)
installer/          Windows Inno Setup script
packaging/linux/    .desktop entry and .deb build script
.github/workflows/  CI: builds Windows and Linux
agy.ico/png     App icon
```

## Disclaimer

Agy Hub is an unofficial community project and is not affiliated with or endorsed by Google or the Antigravity team.

## License

[MIT](LICENSE)
