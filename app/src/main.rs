#![windows_subsystem = "windows"]
use std::net::{SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::WindowExtWindows;
use tao::window::{Icon, Window, WindowBuilder};
use wry::WebViewBuilder;

const PORT: u16 = 4400;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const DEFAULT_NORMAL_W: f64 = 1280.0;
const DEFAULT_NORMAL_H: f64 = 860.0;
const DEFAULT_PIP_W: f64 = 420.0;
const DEFAULT_PIP_H: f64 = 560.0;
const COMPACT_PIP_H: f64 = 220.0;
const OPACITY_LEVELS: [u8; 3] = [255, 230, 198]; // 100%, 90%, 78%

const LOADING: &str = r#"<html><body style="margin:0;height:100vh;display:flex;flex-direction:column;align-items:center;justify-content:center;background:#0d0e1a;color:#cfd3ff;font-family:Segoe UI,sans-serif">
<div style="width:46px;height:46px;border:4px solid #2a2d4d;border-top-color:#a56cf0;border-radius:50%;animation:s 1s linear infinite"></div>
<p style="margin-top:22px;font-size:15px;letter-spacing:.5px">Starting Agy Hub…</p>
<style>@keyframes s{to{transform:rotate(360deg)}}</style></body></html>"#;

// Minimal Win32 FFI (no extra crates needed)
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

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
const WM_HOTKEY: u32 = 0x0312;
const HOTKEY_PIP_ID: i32 = 1;
const HOTKEY_PIN_ID: i32 = 2;

fn work_area() -> Rect {
    let mut r = Rect::default();
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut r, 0) };
    if ok != 0 && r.right > r.left && r.bottom > r.top {
        r
    } else {
        Rect { left: 0, top: 0, right: 1920, bottom: 1032 }
    }
}

fn apply_dark_chrome(hwnd: isize, pip: bool) {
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

fn apply_opacity(hwnd: isize, alpha: u8) {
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

fn bring_to_front(window: &Window) {
    if window.is_minimized() {
        window.set_minimized(false);
    }
    window.set_focus();
    unsafe {
        let _ = SetForegroundWindow(window.hwnd());
    }
}

fn data_dir_path() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("AgyHub")
}

#[derive(Clone)]
struct PipConfig {
    x: Option<i32>,
    y: Option<i32>,
    w: f64, // logical width
    h: f64, // logical height (non-compact)
    compact: bool,
    opacity_idx: usize,
}

impl Default for PipConfig {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            w: DEFAULT_PIP_W,
            h: DEFAULT_PIP_H,
            compact: false,
            opacity_idx: 0,
        }
    }
}

impl PipConfig {
    fn path() -> std::path::PathBuf {
        data_dir_path().join("pip.json")
    }

    fn load() -> Self {
        let mut cfg = Self::default();
        let Ok(raw) = std::fs::read_to_string(Self::path()) else {
            return cfg;
        };
        let get_num = |key: &str| -> Option<f64> {
            let pat = format!("\"{key}\":");
            let i = raw.find(&pat)?;
            let rest = raw[i + pat.len()..].trim_start();
            let end = rest
                .find(|c: char| !c.is_ascii_digit() && c != '-' && c != '.')
                .unwrap_or(rest.len());
            rest[..end].parse::<f64>().ok()
        };
        if let Some(v) = get_num("x") { cfg.x = Some(v as i32); }
        if let Some(v) = get_num("y") { cfg.y = Some(v as i32); }
        if let Some(v) = get_num("w") { if (300.0..=1200.0).contains(&v) { cfg.w = v; } }
        if let Some(v) = get_num("h") { if (240.0..=1200.0).contains(&v) { cfg.h = v; } }
        if let Some(v) = get_num("opacity_idx") {
            let idx = v as usize;
            if idx < OPACITY_LEVELS.len() { cfg.opacity_idx = idx; }
        }
        if raw.contains("\"compact\":true") { cfg.compact = true; }
        cfg
    }

    fn save(&self) {
        let dir = data_dir_path();
        let _ = std::fs::create_dir_all(&dir);
        let x_str = self.x.map(|v| v.to_string()).unwrap_or_else(|| "null".into());
        let y_str = self.y.map(|v| v.to_string()).unwrap_or_else(|| "null".into());
        let json = format!(
            "{{\"x\":{x_str},\"y\":{y_str},\"w\":{:.0},\"h\":{:.0},\"compact\":{},\"opacity_idx\":{}}}",
            self.w, self.h, self.compact, self.opacity_idx
        );
        let _ = std::fs::write(Self::path(), json);
    }
}

struct WindowState {
    pip: bool,
    pinned: bool,
    normal_pos: Option<PhysicalPosition<i32>>,
    normal_size: PhysicalSize<u32>,
    normal_maximized: bool,
    cfg: PipConfig,
}

impl WindowState {
    fn new(window: &Window) -> Self {
        let sf = window.scale_factor();
        Self {
            pip: false,
            pinned: false,
            normal_pos: window.outer_position().ok(),
            normal_size: PhysicalSize::new(
                (DEFAULT_NORMAL_W * sf) as u32,
                (DEFAULT_NORMAL_H * sf) as u32,
            ),
            normal_maximized: window.is_maximized(),
            cfg: PipConfig::load(),
        }
    }

    fn opacity_pct(&self) -> u32 {
        match OPACITY_LEVELS[self.cfg.opacity_idx] {
            255 => 100,
            230 => 90,
            198 => 78,
            a => ((a as u32) * 100) / 255,
        }
    }

    fn sync_js(&self, focus_prompt: bool) -> String {
        format!(
            "try{{window.__agyPipSync&&window.__agyPipSync({{pip:{},pinned:{},compact:{},opacity:{}}});{}}}catch(e){{}}",
            self.pip,
            self.pinned,
            self.cfg.compact,
            self.opacity_pct(),
            if focus_prompt { "window.__agyPipFocusPrompt&&window.__agyPipFocusPrompt();" } else { "" }
        )
    }

    fn update_title(&self, window: &Window) {
        if self.pip {
            let tag = if self.pinned { "PiP • Always on Top" } else { "PiP" };
            window.set_title(&format!("Agy Hub — {tag}"));
        } else if self.pinned {
            window.set_title("Agy Hub — Pinned");
        } else {
            window.set_title("Agy Hub");
        }
    }

    fn save_current_pip_bounds(&mut self, window: &Window) {
        if !self.pip || window.is_minimized() || window.is_maximized() {
            return;
        }
        let sf = window.scale_factor();
        if let Ok(p) = window.outer_position() {
            self.cfg.x = Some(p.x);
            self.cfg.y = Some(p.y);
        }
        let s = window.inner_size();
        let lw = (s.width as f64) / sf;
        let lh = (s.height as f64) / sf;
        if lw >= 300.0 {
            self.cfg.w = lw;
        }
        if !self.cfg.compact && lh >= 240.0 {
            self.cfg.h = lh;
        }
        self.cfg.save();
    }

    fn apply_pip_geometry(&self, window: &Window) {
        let sf = window.scale_factor();
        let target_w = self.cfg.w.clamp(300.0, 1200.0);
        let target_h = if self.cfg.compact {
            COMPACT_PIP_H
        } else {
            self.cfg.h.clamp(240.0, 1200.0)
        };
        let phys_w = (target_w * sf).round() as u32;
        let phys_h = (target_h * sf).round() as u32;
        let margin = (18.0 * sf).round() as i32;
        let wa = work_area();

        // Rough frame chrome allowance so bottom edge clears the taskbar cleanly
        let frame_h = (44.0 * sf).round() as i32;
        let frame_w = (16.0 * sf).round() as i32;
        let default_x = (wa.right - phys_w as i32 - frame_w - margin).max(wa.left);
        let default_y = (wa.bottom - phys_h as i32 - frame_h - margin).max(wa.top);

        let (raw_x, raw_y) = match (self.cfg.x, self.cfg.y) {
            (Some(x), Some(y)) => (x, y),
            _ => (default_x, default_y),
        };
        let max_x = (wa.right - (220.0 * sf) as i32).max(wa.left);
        let max_y = (wa.bottom - (120.0 * sf) as i32).max(wa.top);
        let x = raw_x.clamp(wa.left, max_x);
        let y = raw_y.clamp(wa.top, max_y);

        window.set_inner_size(PhysicalSize::new(phys_w, phys_h));
        window.set_outer_position(PhysicalPosition::new(x, y));
    }

    fn enter_pip(&mut self, window: &Window) {
        if self.pip {
            bring_to_front(window);
            return;
        }
        self.normal_maximized = window.is_maximized();
        if !self.normal_maximized && !window.is_minimized() {
            self.normal_pos = window.outer_position().ok();
            self.normal_size = window.inner_size();
        }
        if self.normal_maximized {
            window.set_maximized(false);
        }
        self.pip = true;
        self.pinned = true;
        window.set_min_inner_size(Some(LogicalSize::new(300.0, 170.0)));
        window.set_always_on_top(true);
        self.apply_pip_geometry(window);
        apply_dark_chrome(window.hwnd(), true);
        apply_opacity(window.hwnd(), OPACITY_LEVELS[self.cfg.opacity_idx]);
        self.update_title(window);
        bring_to_front(window);
    }

    fn exit_pip(&mut self, window: &Window) {
        if !self.pip {
            return;
        }
        self.save_current_pip_bounds(window);
        self.pip = false;
        self.pinned = false;
        window.set_always_on_top(false);
        apply_opacity(window.hwnd(), 255);
        apply_dark_chrome(window.hwnd(), false);
        window.set_min_inner_size(Some(LogicalSize::new(400.0, 300.0)));
        if let Some(p) = self.normal_pos {
            window.set_outer_position(p);
        }
        if self.normal_size.width >= 300 && self.normal_size.height >= 200 {
            window.set_inner_size(self.normal_size);
        }
        if self.normal_maximized {
            window.set_maximized(true);
        }
        self.update_title(window);
        bring_to_front(window);
    }

    fn toggle_pin(&mut self, window: &Window) {
        self.pinned = !self.pinned;
        window.set_always_on_top(self.pinned);
        self.update_title(window);
    }

    fn toggle_compact(&mut self, window: &Window) {
        if !self.pip {
            self.cfg.compact = true;
            self.enter_pip(window);
            return;
        }
        let sf = window.scale_factor();
        let old_outer = window.outer_position().ok();
        let old_inner = window.inner_size();
        let old_bottom = old_outer.map(|p| p.y + old_inner.height as i32);

        if !self.cfg.compact && old_inner.height as f64 / sf >= 240.0 {
            self.cfg.h = old_inner.height as f64 / sf;
        }
        if old_inner.width as f64 / sf >= 300.0 {
            self.cfg.w = old_inner.width as f64 / sf;
        }
        self.cfg.compact = !self.cfg.compact;

        let new_h = if self.cfg.compact {
            COMPACT_PIP_H
        } else {
            self.cfg.h.clamp(240.0, 1200.0)
        };
        let phys_w = (self.cfg.w.clamp(300.0, 1200.0) * sf).round() as u32;
        let phys_h = (new_h * sf).round() as u32;
        window.set_inner_size(PhysicalSize::new(phys_w, phys_h));

        // Keep bottom edge anchored like a sleek floating prompt bar
        if let (Some(p), Some(bottom)) = (old_outer, old_bottom) {
            let wa = work_area();
            let new_y = (bottom - phys_h as i32).clamp(wa.top, (wa.bottom - 120).max(wa.top));
            window.set_outer_position(PhysicalPosition::new(p.x, new_y));
        }
        self.save_current_pip_bounds(window);
    }

    fn cycle_opacity(&mut self, window: &Window) {
        self.cfg.opacity_idx = (self.cfg.opacity_idx + 1) % OPACITY_LEVELS.len();
        if self.pip {
            apply_opacity(window.hwnd(), OPACITY_LEVELS[self.cfg.opacity_idx]);
        }
        self.cfg.save();
    }
}

fn spawn_hotkey_thread(proxy: EventLoopProxy<String>) {
    std::thread::spawn(move || unsafe {
        let pip_ok = RegisterHotKey(0, HOTKEY_PIP_ID, MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_P) != 0;
        let pin_ok = RegisterHotKey(0, HOTKEY_PIN_ID, MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_T) != 0;
        if !pip_ok && !pin_ok {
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
    });
}

fn up() -> bool {
    let a: SocketAddr = ([127, 0, 0, 1], PORT).into();
    TcpStream::connect_timeout(&a, Duration::from_millis(300)).is_ok()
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

fn log(msg: &str) {
    let dir = data_dir_path();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("error.log"), msg);
}

fn start_agy() -> Option<String> {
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

fn read_token() -> Option<String> {
    let home = std::env::var("USERPROFILE").ok()?;
    let t = std::fs::read_to_string(format!(
        "{home}\\.gemini\\antigravity-cli\\daemon\\hub_{PORT}.json"
    ))
    .ok()?;
    let i = t.find("\"csrfToken\"")?;
    let rest = &t[i + 11..];
    let a = rest.find('"')? + 1;
    let b = rest[a..].find('"')?;
    Some(rest[a..a + b].to_string())
}

const INIT_SCRIPT: &str = r#"
(function(){
  try {
    var m = location.hash.match(/agytok=([^&]+)/);
    if (m) {
      document.cookie = 'csrfToken=' + m[1] + '; path=/; max-age=31536000';
      history.replaceState(null, '', location.pathname + location.search);
    }
  } catch (e) {}

  const send = m => { try { window.ipc.postMessage(String(m)); } catch (e) {} };
  window.addEventListener('error', e => send('ERR ' + e.message + ' @' + e.filename + ':' + e.lineno));
  window.addEventListener('unhandledrejection', e => send('REJ ' + (e.reason && e.reason.stack || e.reason)));
  const ce = console.error;
  console.error = function() { send('CE ' + [...arguments].join(' ')); ce.apply(console, arguments); };

  if (window.top !== window) return;

  const state = { pip: false, pinned: false, compact: false, opacity: 100 };
  const POS_KEY = 'agy_pip_bar_pos_v1';

  const ICON_PIP_IN = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="3" width="20" height="14" rx="2"/><rect x="12" y="10" width="8" height="5" rx="1" fill="currentColor" fill-opacity="0.35"/></svg>';
  const ICON_PIP_OUT = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" y1="3" x2="14" y2="10"/><line x1="3" y1="21" x2="10" y2="14"/></svg>';
  const ICON_PIN = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 1 1 0 0 0 0-2H8a1 1 0 0 0 0 2 1 1 0 0 1 1 1z"/></svg>';
  const ICON_COMPACT = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="13" width="18" height="7" rx="2"/><line x1="7" y1="16.5" x2="14" y2="16.5"/><polyline points="9 5 12 8 15 5"/></svg>';
  const ICON_EXPAND = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><line x1="7" y1="10" x2="17" y2="10"/><line x1="7" y1="14" x2="13" y2="14"/></svg>';
  const ICON_OPACITY = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2.69l5.66 5.66a8 8 0 1 1-11.31 0z"/></svg>';
  const ICON_GRIP = '<svg viewBox="0 0 10 16" width="8" height="13" fill="currentColor"><circle cx="3" cy="3" r="1.15"/><circle cx="7" cy="3" r="1.15"/><circle cx="3" cy="8" r="1.15"/><circle cx="7" cy="8" r="1.15"/><circle cx="3" cy="13" r="1.15"/><circle cx="7" cy="13" r="1.15"/></svg>';

  let host = null;
  let shadow = null;
  let bar = null;
  let btnPip = null;
  let btnPin = null;
  let btnCompact = null;
  let btnOpacity = null;
  let lblOpacity = null;

  function loadPos() {
    try {
      const p = JSON.parse(localStorage.getItem(POS_KEY) || 'null');
      if (p && typeof p.right === 'number' && typeof p.top === 'number') return p;
    } catch (e) {}
    return { top: 52, right: 14 };
  }

  function savePos(top, right) {
    try { localStorage.setItem(POS_KEY, JSON.stringify({ top, right })); } catch (e) {}
  }

  function clampBarPos() {
    if (!bar) return;
    if (state.pip) {
      bar.style.top = '8px';
      bar.style.right = '10px';
      return;
    }
    const p = loadPos();
    const maxTop = Math.max(8, window.innerHeight - 40);
    const maxRight = Math.max(8, window.innerWidth - 96);
    bar.style.top = Math.min(Math.max(8, p.top), maxTop) + 'px';
    bar.style.right = Math.min(Math.max(8, p.right), maxRight) + 'px';
  }

  function render() {
    if (!bar) return;
    btnPip.innerHTML = state.pip ? ICON_PIP_OUT : ICON_PIP_IN;
    btnPip.title = state.pip ? 'Exit Picture-in-Picture (Alt+Shift+P)' : 'Picture-in-Picture / Floating Prompt (Alt+Shift+P)';
    btnPip.classList.toggle('active', state.pip);

    btnPin.classList.toggle('active', state.pinned);
    btnPin.title = state.pinned ? 'Always on Top: ON (Alt+Shift+T)' : 'Always on Top: OFF (Alt+Shift+T)';

    btnCompact.style.display = state.pip ? 'inline-flex' : 'none';
    btnCompact.innerHTML = state.compact ? ICON_EXPAND : ICON_COMPACT;
    btnCompact.title = state.compact ? 'Expand PiP Chat View' : 'Mini Prompt Bar Mode';
    btnCompact.classList.toggle('active', state.compact);

    btnOpacity.style.display = state.pip ? 'inline-flex' : 'none';
    lblOpacity.textContent = state.opacity + '%';
    btnOpacity.title = 'Window Opacity: ' + state.opacity + '% (Click to cycle)';

    bar.classList.toggle('in-pip', state.pip);
    clampBarPos();
  }

  function mount() {
    if (location.protocol !== 'http:' && location.protocol !== 'https:') return;
    if (!document.body) return;
    if (document.getElementById('agy-pip-host')) return;

    host = document.createElement('div');
    host.id = 'agy-pip-host';
    host.style.cssText = 'position:fixed;inset:0;pointer-events:none;z-index:2147483647;';
    shadow = host.attachShadow({ mode: 'open' });

    const style = document.createElement('style');
    style.textContent = `
      .bar {
        position: fixed;
        top: 52px;
        right: 14px;
        display: inline-flex;
        align-items: center;
        gap: 3px;
        padding: 4px 5px;
        border-radius: 999px;
        background: rgba(16, 18, 34, 0.78);
        border: 1px solid rgba(165, 108, 240, 0.34);
        box-shadow: 0 6px 20px rgba(0, 0, 0, 0.42), inset 0 1px 0 rgba(255,255,255,0.06);
        backdrop-filter: blur(12px);
        -webkit-backdrop-filter: blur(12px);
        color: #cfd3ff;
        font-family: 'Segoe UI', system-ui, sans-serif;
        pointer-events: auto;
        user-select: none;
        opacity: 0.72;
        transition: opacity 0.16s ease, border-color 0.16s ease, box-shadow 0.16s ease;
      }
      .bar:hover, .bar.in-pip {
        opacity: 1;
        border-color: rgba(165, 108, 240, 0.72);
        box-shadow: 0 8px 24px rgba(0, 0, 0, 0.55), 0 0 0 1px rgba(165, 108, 240, 0.2);
      }
      .grip {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 14px;
        height: 24px;
        cursor: grab;
        color: rgba(207, 211, 255, 0.45);
        border-radius: 6px;
      }
      .grip:hover { color: rgba(207, 211, 255, 0.9); }
      .grip:active { cursor: grabbing; }
      .bar.in-pip .grip { display: none; }
      button {
        appearance: none;
        border: none;
        background: transparent;
        color: #cfd3ff;
        height: 24px;
        min-width: 24px;
        padding: 0 5px;
        border-radius: 999px;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 3px;
        cursor: pointer;
        font-size: 10px;
        font-weight: 600;
        transition: background 0.14s ease, color 0.14s ease, transform 0.1s ease;
      }
      button:hover {
        background: rgba(165, 108, 240, 0.24);
        color: #fff;
      }
      button:active { transform: scale(0.92); }
      button.active {
        background: rgba(165, 108, 240, 0.42);
        color: #fff;
        box-shadow: 0 0 10px rgba(165, 108, 240, 0.35);
      }
      .op-lbl {
        font-variant-numeric: tabular-nums;
        letter-spacing: -0.2px;
      }
    `;

    bar = document.createElement('div');
    bar.className = 'bar';

    const grip = document.createElement('span');
    grip.className = 'grip';
    grip.title = 'Drag to move floating button';
    grip.innerHTML = ICON_GRIP;

    btnPip = document.createElement('button');
    btnPip.type = 'button';
    btnPip.addEventListener('click', e => { e.stopPropagation(); send('PIP:TOGGLE'); });

    btnPin = document.createElement('button');
    btnPin.type = 'button';
    btnPin.innerHTML = ICON_PIN;
    btnPin.addEventListener('click', e => { e.stopPropagation(); send('PIP:PIN_TOGGLE'); });

    btnCompact = document.createElement('button');
    btnCompact.type = 'button';
    btnCompact.addEventListener('click', e => { e.stopPropagation(); send('PIP:SIZE_TOGGLE'); });

    btnOpacity = document.createElement('button');
    btnOpacity.type = 'button';
    btnOpacity.innerHTML = ICON_OPACITY;
    lblOpacity = document.createElement('span');
    lblOpacity.className = 'op-lbl';
    btnOpacity.appendChild(lblOpacity);
    btnOpacity.addEventListener('click', e => { e.stopPropagation(); send('PIP:OPACITY_CYCLE'); });

    bar.append(grip, btnOpacity, btnCompact, btnPin, btnPip);
    shadow.append(style, bar);
    document.body.appendChild(host);

    // Drag to reposition floating pill in normal mode
    let dragging = false, startX = 0, startY = 0, startTop = 0, startRight = 0;
    grip.addEventListener('pointerdown', e => {
      if (state.pip) return;
      dragging = true;
      startX = e.clientX;
      startY = e.clientY;
      startTop = parseFloat(bar.style.top) || 52;
      startRight = parseFloat(bar.style.right) || 14;
      grip.setPointerCapture(e.pointerId);
      e.preventDefault();
    });
    grip.addEventListener('pointermove', e => {
      if (!dragging) return;
      const top = Math.min(Math.max(8, startTop + (e.clientY - startY)), Math.max(8, window.innerHeight - 40));
      const right = Math.min(Math.max(8, startRight - (e.clientX - startX)), Math.max(8, window.innerWidth - 96));
      bar.style.top = top + 'px';
      bar.style.right = right + 'px';
    });
    grip.addEventListener('pointerup', e => {
      if (!dragging) return;
      dragging = false;
      grip.releasePointerCapture(e.pointerId);
      savePos(parseFloat(bar.style.top) || 52, parseFloat(bar.style.right) || 14);
    });

    render();
    send('PIP:READY');
  }

  window.__agyPipSync = function(next) {
    if (!next) return;
    Object.assign(state, next);
    render();
  };

  window.__agyPipFocusPrompt = function() {
    setTimeout(() => {
      try {
        const candidates = [...document.querySelectorAll('textarea:not([disabled]), [contenteditable="true"]')];
        const visible = candidates.filter(el => {
          const r = el.getBoundingClientRect();
          return r.width > 40 && r.height > 16;
        });
        // Prefer the bottom-most visible input (chat prompt box)
        visible.sort((a, b) => b.getBoundingClientRect().bottom - a.getBoundingClientRect().bottom);
        const el = visible[0];
        if (el) {
          el.scrollIntoView({ behavior: 'smooth', block: 'end' });
          el.focus({ preventScroll: false });
        }
      } catch (e) {}
    }, 120);
  };

  // In-app keyboard shortcuts (works even if global hotkey is taken by another app)
  window.addEventListener('keydown', e => {
    if (e.altKey && e.shiftKey && !e.ctrlKey && !e.metaKey) {
      const k = (e.key || '').toLowerCase();
      if (k === 'p') { e.preventDefault(); e.stopPropagation(); send('PIP:TOGGLE'); }
      else if (k === 't') { e.preventDefault(); e.stopPropagation(); send('PIP:PIN_TOGGLE'); }
    }
  }, true);

  window.addEventListener('resize', clampBarPos);
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', mount);
  } else {
    mount();
  }
  const obs = new MutationObserver(() => {
    if (document.body && !document.getElementById('agy-pip-host')) mount();
  });
  obs.observe(document.documentElement, { childList: true, subtree: false });

  setTimeout(() => send('STATE ' + location.href + ' | body=' + (document.body ? document.body.innerText.length : -1) + ' | html=' + document.documentElement.outerHTML.length), 6000);
})();
"#;

fn main() {
    std::panic::set_hook(Box::new(|i| log(&i.to_string())));

    let img = image::load_from_memory(include_bytes!("icon.png"))
        .unwrap()
        .to_rgba8();
    let (w, h) = img.dimensions();
    let icon = Icon::from_rgba(img.into_raw(), w, h).ok();

    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let ipc_proxy = event_loop.create_proxy();
    let hk_proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("Agy Hub")
        .with_window_icon(icon)
        .with_inner_size(LogicalSize::new(DEFAULT_NORMAL_W, DEFAULT_NORMAL_H))
        .build(&event_loop)
        .unwrap();
    apply_dark_chrome(window.hwnd(), false);

    let mut win_state = WindowState::new(&window);

    let data_dir = data_dir_path();
    let mut ctx = wry::WebContext::new(Some(data_dir));
    let webview = WebViewBuilder::with_web_context(&mut ctx)
        .with_html(LOADING)
        .with_initialization_script(INIT_SCRIPT)
        .with_ipc_handler(move |req| {
            let body = req.body();
            if body.starts_with("PIP:") {
                let _ = ipc_proxy.send_event(body.to_string());
                return;
            }
            use std::io::Write;
            let path = data_dir_path().join("page.log");
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{body}");
            }
        })
        .build(&window)
        .unwrap();

    // Global hotkeys: Alt+Shift+P (PiP toggle), Alt+Shift+T (Always-on-top toggle)
    spawn_hotkey_thread(hk_proxy);

    // start server in background, then tell the UI thread to load it
    let agy_pid: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let pid_bg = agy_pid.clone();
    std::thread::spawn(move || {
        if !up() {
            *pid_bg.lock().unwrap() = start_agy();
            for _ in 0..120 {
                if up() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        std::thread::sleep(Duration::from_millis(800));
        let _ = proxy.send_event(if up() {
            format!("ok:{}", read_token().unwrap_or_default())
        } else {
            "fail".into()
        });
    });

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(s) => match s.as_str() {
                "PIP:TOGGLE" => {
                    let entered = !win_state.pip;
                    if entered {
                        win_state.enter_pip(&window);
                    } else {
                        win_state.exit_pip(&window);
                    }
                    let _ = webview.evaluate_script(&win_state.sync_js(entered));
                }
                "PIP:ENTER" => {
                    win_state.enter_pip(&window);
                    let _ = webview.evaluate_script(&win_state.sync_js(true));
                }
                "PIP:EXIT" => {
                    win_state.exit_pip(&window);
                    let _ = webview.evaluate_script(&win_state.sync_js(false));
                }
                "PIP:PIN_TOGGLE" => {
                    win_state.toggle_pin(&window);
                    if win_state.pinned {
                        bring_to_front(&window);
                    }
                    let _ = webview.evaluate_script(&win_state.sync_js(false));
                }
                "PIP:SIZE_TOGGLE" => {
                    win_state.toggle_compact(&window);
                    let _ = webview.evaluate_script(&win_state.sync_js(true));
                }
                "PIP:OPACITY_CYCLE" => {
                    win_state.cycle_opacity(&window);
                    let _ = webview.evaluate_script(&win_state.sync_js(false));
                }
                "PIP:READY" => {
                    let _ = webview.evaluate_script(&win_state.sync_js(false));
                }
                _ => {
                    if let Some(tok) = s.strip_prefix("ok:") {
                        let _ = webview.load_url(&format!("http://localhost:{PORT}/#agytok={tok}"));
                    } else if s == "fail" {
                        let _ = webview.load_html("<body style='background:#0d0e1a;color:#f88;font-family:Segoe UI;padding:40px'>Agy server could not start.<br><br>Make sure the Antigravity CLI (agy) is installed and signed in, then reopen Agy Hub.</body>");
                    }
                }
            },
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if win_state.pip {
                    win_state.save_current_pip_bounds(&window);
                }
                if let Some(pid) = agy_pid.lock().unwrap().as_ref() {
                    let _ = Command::new("taskkill")
                        .args(["/F", "/T", "/PID", pid])
                        .creation_flags(CREATE_NO_WINDOW)
                        .status();
                }
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
