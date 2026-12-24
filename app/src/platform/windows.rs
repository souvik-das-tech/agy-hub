//! Windows implementation (Win32 FFI, no extra crates).
use std::os::windows::process::CommandExt;
use std::process::Command;
use tao::event_loop::EventLoopProxy;
use tao::platform::windows::WindowExtWindows;
use tao::window::Window;

use super::Rect;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
}

#[link(name = "user32")]
extern "system" {
    fn SystemParametersInfoW(ui_action: u32, ui_param: u32, pv_param: *mut Rect, f_win_ini: u32) -> i32;
    fn GetWindowLongPtrW(hwnd: isize, n_index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
    fn SetLayeredWindowAttributes(hwnd: isize, cr_key: u32, b_alpha: u8, dw_flags: u32) -> i32;
    fn SetForegroundWindow(hwnd: isize) -> i32;
    fn RegisterHotKey(hwnd: isize, id: i32, fs_modifiers: u32, vk: u32) -> i32;
    fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
    fn GetAsyncKeyState(vk: i32) -> i16;
    fn GetMessageW(lp_msg: *mut Msg, hwnd: isize, w_min: u32, w_max: u32) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, dw_attribute: u32, pv_attribute: *const u32, cb_attribute: u32) -> i32;
}

const SPI_GETWORKAREA: u32 = 0x0030;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_LAYERED: isize = 0x0008_0000;
const LWA_ALPHA: u32 = 0x0000_0002;
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_CAPTION_COLOR: u32 = 35;
const DWMWA_TEXT_COLOR: u32 = 36;
const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;

const MOD_ALT: u32 = 0x0001;
const MOD_SHIFT: u32 = 0x0004;
const MOD_NOREPEAT: u32 = 0x4000;
const VK_P: u32 = 0x50;
const VK_T: u32 = 0x54;
const VK_S: u32 = 0x53;
const WM_HOTKEY: u32 = 0x0312;
const HOTKEY_PIP_ID: i32 = 1;
const HOTKEY_PIN_ID: i32 = 2;
const HOTKEY_TALK_ID: i32 = 3;

pub fn work_area(_window: &Window) -> Rect {
    let mut r = Rect::default();
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r, 0) };
    if ok != 0 && r.right > r.left && r.bottom > r.top {
        r
    } else {
        Rect { left: 0, top: 0, right: 1920, bottom: 1032 }
    }
}

pub fn apply_dark_chrome(window: &Window, pip: bool) {
    let hwnd = window.hwnd();
    unsafe {
        let dark: u32 = 1;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark, 4);
        let caption: u32 = 0x001A_0E0D; // #0d0e1a in BGR
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &caption, 4);
        let text: u32 = 0x00FF_D3CF; // #cfd3ff in BGR
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TEXT_COLOR, &text, 4);
        // Glowing purple border in PiP mode, default native border otherwise
        let border: u32 = if pip { 0x00F0_6CA5 } else { DWMWA_COLOR_DEFAULT }; // #a56cf0 in BGR
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &border, 4);
    }
}

pub fn apply_opacity(window: &Window, alpha: u8) {
    let hwnd = window.hwnd();
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if alpha >= 255 {
            if (ex & WS_EX_LAYERED) != 0 {
                let _ = SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !WS_EX_LAYERED);
            }
        } else {
            if (ex & WS_EX_LAYERED) == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED);
            }
            let _ = SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        }
    }
}

pub fn bring_to_front(window: &Window) {
    if window.is_minimized() {
        window.set_minimized(false);
    }
    window.set_focus();
    unsafe {
        let _ = SetForegroundWindow(window.hwnd());
    }
}

pub fn data_dir_path() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("AgyHub")
}

pub fn spawn_hotkey_thread(proxy: EventLoopProxy<String>) -> Box<dyn std::any::Any> {
    std::thread::spawn(move || unsafe {
        let pip_ok = RegisterHotKey(0, HOTKEY_PIP_ID, MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_P) != 0;
        let pin_ok = RegisterHotKey(0, HOTKEY_PIN_ID, MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_T) != 0;
        let talk_ok = RegisterHotKey(0, HOTKEY_TALK_ID, MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_S) != 0;
        if !pip_ok && !pin_ok && !talk_ok {
            return;
        }
        let mut msg = Msg {
            hwnd: 0,
            message: 0,
            wparam: 0,
            lparam: 0,
            time: 0,
            pt: Point { x: 0, y: 0 },
        };
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                match msg.wparam as i32 {
                    HOTKEY_PIP_ID => {
                        let _ = proxy.send_event("PIP:TOGGLE".into());
                    }
                    HOTKEY_PIN_ID => {
                        let _ = proxy.send_event("PIP:PIN_TOGGLE".into());
                    }
                    HOTKEY_TALK_ID => {
                        // RegisterHotKey reports only the press, so watch for the release here.
                        let _ = proxy.send_event("TALK:DOWN".into());
                        while GetAsyncKeyState(VK_S as i32) < 0 {
                            std::thread::sleep(std::time::Duration::from_millis(20));
                        }
                        let _ = proxy.send_event("TALK:UP".into());
                    }
                    _ => {}
                }
            }
        }
        if pip_ok {
            let _ = UnregisterHotKey(0, HOTKEY_PIP_ID);
        }
        if pin_ok {
            let _ = UnregisterHotKey(0, HOTKEY_PIN_ID);
        }
        if talk_ok {
            let _ = UnregisterHotKey(0, HOTKEY_TALK_ID);
        }
    });
    Box::new(())
}

/// WebView2 shows its own microphone prompt on first use and remembers the answer.
pub fn allow_microphone(_webview: &wry::WebView) {}

/// Kill the agy server we started (and its children).
pub fn stop_agy(pid: &str) {
    let _ = Command::new("taskkill")
        .args(["/F", "/T", "/PID", pid])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

fn b64(d: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::new();
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        o.push(T[(n >> 18) as usize & 63] as char);
        o.push(T[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    o
}

pub fn start_agy() -> Option<String> {
    let ps = "$a = Join-Path $env:USERPROFILE '.gemini\\bin\\agy.exe'; if (-not (Test-Path $a)) { $c = Get-Command agy -ErrorAction SilentlyContinue; if ($c) { $a = $c.Source } }; if (-not (Test-Path $a)) { exit 2 }; $p = Start-Process -FilePath $a -ArgumentList '--hub','--hub-port','4400' -WorkingDirectory $env:USERPROFILE -WindowStyle Hidden -PassThru; $p.Id";
    let utf16: Vec<u8> = ps.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    let o = Command::new("powershell")
        .args(["-NoProfile", "-EncodedCommand", &b64(&utf16)])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
    if t.is_empty() { None } else { Some(t) }
}

pub fn read_token() -> Option<String> {
    let home = std::env::var("USERPROFILE").ok()?;
    let t = std::fs::read_to_string(format!(
        "{home}\\.gemini\\antigravity-cli\\daemon\\hub_4400.json"
    ))
    .ok()?;
    let i = t.find("\"csrfToken\"")?;
    let rest = &t[i + 11..];
    let a = rest.find('"')? + 1;
    let b = rest[a..].find('"')?;
    Some(rest[a..a + b].to_string())
}
