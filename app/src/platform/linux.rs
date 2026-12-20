//! Linux (Ubuntu/Debian, GTK + WebKitGTK) implementation.
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use gtk::prelude::WidgetExt;
use tao::event_loop::EventLoopProxy;
use tao::platform::unix::WindowExtUnix;
use tao::window::{Theme, Window};

use super::Rect;

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}

/// Usable screen area. GTK/tao do not expose the panel-excluded work area, so we take the
/// monitor rectangle and leave room for a typical top bar and dock.
pub fn work_area(window: &Window) -> Rect {
    if let Some(m) = window.current_monitor().or_else(|| window.primary_monitor()) {
        let p = m.position();
        let s = m.size();
        let sf = m.scale_factor();
        let top_bar = (32.0 * sf) as i32;
        let bottom_bar = (8.0 * sf) as i32;
        return Rect {
            left: p.x,
            top: p.y + top_bar,
            right: p.x + s.width as i32,
            bottom: p.y + s.height as i32 - bottom_bar,
        };
    }
    Rect { left: 0, top: 32, right: 1920, bottom: 1072 }
}

/// Follow the dark theme (title bar colours come from the user's GTK theme on Linux).
pub fn apply_dark_chrome(window: &Window, _pip: bool) {
    window.set_theme(Some(Theme::Dark));
}

pub fn apply_opacity(window: &Window, alpha: u8) {
    // Needs a compositing window manager (default on Ubuntu GNOME/KDE).
    window.gtk_window().set_opacity(alpha as f64 / 255.0);
}

pub fn bring_to_front(window: &Window) {
    if window.is_minimized() {
        window.set_minimized(false);
    }
    window.set_focus();
}

pub fn data_dir_path() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(".local/share"));
    base.join("AgyHub")
}

/// Global hotkeys via the `global-hotkey` crate (X11). On Wayland sessions global hotkeys are
/// not allowed by the compositor; the in-app shortcuts keep working there.
/// The returned guard must stay alive for the hotkeys to remain registered.
pub fn spawn_hotkey_thread(proxy: EventLoopProxy<String>) -> Box<dyn std::any::Any> {
    use global_hotkey::hotkey::{Code, HotKey, Modifiers};
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

    let Ok(manager) = GlobalHotKeyManager::new() else {
        return Box::new(());
    };
    let mods = Some(Modifiers::ALT | Modifiers::SHIFT);
    let pip = HotKey::new(mods, Code::KeyP);
    let pin = HotKey::new(mods, Code::KeyT);
    let _ = manager.register(pip);
    let _ = manager.register(pin);
    let (pip_id, pin_id) = (pip.id(), pin.id());

    std::thread::spawn(move || {
        let rx = GlobalHotKeyEvent::receiver();
        while let Ok(ev) = rx.recv() {
            if ev.state != HotKeyState::Pressed {
                continue;
            }
            if ev.id == pip_id {
                let _ = proxy.send_event("PIP:TOGGLE".into());
            } else if ev.id == pin_id {
                let _ = proxy.send_event("PIP:PIN_TOGGLE".into());
            }
        }
    });
    Box::new(manager)
}

fn find_agy() -> Option<PathBuf> {
    let candidates = [
        home().join(".gemini/bin/agy"),
        home().join(".local/bin/agy"),
    ];
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }
    // Fall back to $PATH
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join("agy"))
        .find(|p| p.is_file())
}

/// Start `agy --hub` in its own process group; returns its pid.
pub fn start_agy() -> Option<String> {
    let agy = find_agy()?;
    let child = Command::new(agy)
        .args(["--hub", "--hub-port", "4400"])
        .current_dir(home())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()?;
    Some(child.id().to_string())
}

pub fn read_token() -> Option<String> {
    let t = std::fs::read_to_string(home().join(".gemini/antigravity-cli/daemon/hub_4400.json")).ok()?;
    let i = t.find("\"csrfToken\"")?;
    let rest = &t[i + 11..];
    let a = rest.find('"')? + 1;
    let b = rest[a..].find('"')?;
    Some(rest[a..a + b].to_string())
}

/// Stop the agy server we started (the whole process group).
pub fn stop_agy(pid: &str) {
    let _ = Command::new("kill")
        .args(["-TERM", "--", &format!("-{pid}")])
        .status();
}
