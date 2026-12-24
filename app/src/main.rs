#![cfg_attr(windows, windows_subsystem = "windows")]
mod platform;
use platform::*;

use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon, Window, WindowBuilder};
use wry::WebViewBuilder;

const PORT: u16 = 4400;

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
        let wa = work_area(window);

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
        apply_dark_chrome(window, true);
        apply_opacity(window, OPACITY_LEVELS[self.cfg.opacity_idx]);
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
        apply_opacity(window, 255);
        apply_dark_chrome(&window, false);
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
            let wa = work_area(window);
            let new_y = (bottom - phys_h as i32).clamp(wa.top, (wa.bottom - 120).max(wa.top));
            window.set_outer_position(PhysicalPosition::new(p.x, new_y));
        }
        self.save_current_pip_bounds(window);
    }

    fn cycle_opacity(&mut self, window: &Window) {
        self.cfg.opacity_idx = (self.cfg.opacity_idx + 1) % OPACITY_LEVELS.len();
        if self.pip {
            apply_opacity(window, OPACITY_LEVELS[self.cfg.opacity_idx]);
        }
        self.cfg.save();
    }
}

fn up() -> bool {
    let a: SocketAddr = ([127, 0, 0, 1], PORT).into();
    TcpStream::connect_timeout(&a, Duration::from_millis(300)).is_ok()
}

fn log(msg: &str) {
    let dir = data_dir_path();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("error.log"), msg);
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

  const ICON_MIC = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="2" width="6" height="12" rx="3"/><path d="M5 11a7 7 0 0 0 14 0"/><line x1="12" y1="18" x2="12" y2="22"/></svg>';

  let host = null;
  let shadow = null;
  let bar = null;
  let btnTalk = null;
  let btnPtt = null;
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
    const maxRight = Math.max(8, window.innerWidth - 165);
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
      button.talk { touch-action: none; }
      button.talk.rec {
        background: #e5484d;
        color: #fff;
        animation: talk 1.1s ease-in-out infinite;
      }
      button.talk.err { background: rgba(245, 166, 35, 0.5); color: #fff; }
      @keyframes talk {
        0%, 100% { box-shadow: 0 0 0 0 rgba(229, 72, 77, 0.6); }
        50% { box-shadow: 0 0 0 5px rgba(229, 72, 77, 0); }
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

    btnTalk = document.createElement('button');
    btnTalk.type = 'button';
    btnTalk.className = 'talk';
    btnTalk.innerHTML = ICON_MIC;
    btnTalk.title = TALK_TITLE;
    btnTalk.setAttribute('aria-label', 'Push to talk');
    btnTalk.addEventListener('pointerdown', e => {
      if (e.button !== 0) return;
      e.preventDefault();
      btnTalk.setPointerCapture(e.pointerId);
      talkDown('pointer');
    });
    btnTalk.addEventListener('mousedown', e => e.preventDefault()); // keep the prompt focused
    for (const t of ['pointerup', 'pointercancel', 'lostpointercapture']) {
      btnTalk.addEventListener(t, () => talkUp('pointer'));
    }

    btnPtt = document.createElement('button');
    btnPtt.type = 'button';
    btnPtt.textContent = 'PTT';
    btnPtt.addEventListener('click', e => { e.stopPropagation(); setPtt(!live.ptt); });
    renderPtt();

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

    bar.append(grip, btnTalk, btnPtt, btnOpacity, btnCompact, btnPin, btnPip);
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
      const right = Math.min(Math.max(8, startRight - (e.clientX - startX)), Math.max(8, window.innerWidth - 165));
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

  // Push to talk: holds the hub's own dictation button "down". The hub does the recording and
  // transcription and puts the text in the prompt; nothing is sent until the user presses Enter.
  const TALK_TITLE = 'Hold to talk (Alt+Shift+S)';
  const TALK_TAIL_MS = 250;      // keep recording briefly after release so the last word is not cut
  const TALK_NO_CHAT_MS = 1000;  // give up quickly on pages without a prompt box
  const TALK_READY_MS = 20000;   // the hub hides its mic while finishing the previous transcription
  const TALK_START_MS = 30000;   // wait for the mic to open (first use shows a permission prompt)
  const talk = { src: null, phase: 'idle', at: 0, timer: 0 };

  function hubMic() {
    const all = [...document.querySelectorAll(
      'button[data-tooltip-id="input-send-button-record-tooltip"], button[aria-label="Record voice memo"], button[aria-label="Stop recording"]')]
      .filter(b => b.getBoundingClientRect().width > 0);
    return all.find(hubRecording) || all[all.length - 1] || null;
  }

  function hubRecording(b) {
    return b.getAttribute('aria-label') === 'Stop recording' || b.classList.contains('bg-red-500');
  }

  function hasPrompt() {
    return [...document.querySelectorAll('[contenteditable="true"], textarea')]
      .some(el => el.getBoundingClientRect().width > 40);
  }

  function talkEnd(error) {
    clearInterval(talk.timer);
    talk.timer = 0;
    talk.src = null;
    talk.phase = 'idle';
    if (btnTalk) {
      btnTalk.classList.remove('active', 'rec');
      if (error) {
        btnTalk.classList.add('err');
        btnTalk.title = error;
        setTimeout(() => { btnTalk.classList.remove('err'); btnTalk.title = TALK_TITLE; }, 2500);
      }
    }
  }

  function talkTick() {
    const now = Date.now();
    const mic = hubMic();
    const rec = !!mic && hubRecording(mic);
    if (btnTalk) btnTalk.classList.toggle('rec', rec);

    if (talk.src) {
      if (rec) {
        talk.phase = 'rec';
      } else if (talk.phase === 'rec') {
        talkEnd(); // the hub stopped by itself
      } else if (talk.phase === 'idle') {
        if (mic && !mic.disabled) {
          talk.phase = 'starting';
          talk.at = now;
          mic.click();
        } else if (now - talk.at > (hasPrompt() ? TALK_READY_MS : TALK_NO_CHAT_MS)) {
          talkEnd('Voice input is not available here. Open a chat first.');
        }
      } else if (now - talk.at > TALK_START_MS) {
        talkEnd('Microphone did not start. Check the microphone permission.');
      }
      return;
    }
    // Released: stop once recording has actually begun, or give up.
    if (rec) {
      if (now - talk.at >= TALK_TAIL_MS) { mic.click(); talkEnd(); }
    } else if (talk.phase !== 'starting' || now - talk.at > TALK_START_MS) {
      talkEnd();
    }
  }

  // Live (Voice mode) push to talk: while PTT is on, the call's mic stays muted except while
  // talking. Only the mic is muted; the call and the agent's voice carry on. The hub sends
  // silence while muted, so it still notices the end of a sentence.
  const PTT_KEY = 'agy_live_ptt_v1';
  const live = { ptt: false, src: null, releasedAt: 0, inCall: false, manual: false };
  try { live.ptt = localStorage.getItem(PTT_KEY) === '1'; } catch (e) {}

  function liveMute() {
    return document.querySelector('[data-testid="voice-mute-button"], [data-testid="voice-dock-mute"]');
  }

  function renderPtt() {
    if (!btnPtt) return;
    btnPtt.classList.toggle('active', live.ptt);
    btnPtt.setAttribute('aria-pressed', String(live.ptt));
    btnPtt.title = live.ptt
      ? 'Live push to talk: ON. Mic is muted in Live until you hold Alt+Shift+S or the mic button'
      : 'Live push to talk: OFF. Mic stays open in Live';
  }

  function setPtt(on) {
    live.ptt = on;
    live.manual = false;
    try { localStorage.setItem(PTT_KEY, on ? '1' : '0'); } catch (e) {}
    renderPtt();
    const b = liveMute();
    if (on) liveSync();
    else if (b && b.getAttribute('aria-pressed') === 'true') b.click();
  }

  function liveSync() {
    const b = liveMute();
    if (!b) {
      if (live.inCall && btnTalk) btnTalk.classList.remove('rec');
      live.inCall = false;
      return;
    }
    if (!live.inCall) { live.inCall = true; live.manual = false; }
    if (!live.ptt || live.manual) return;
    const talking = !!live.src || Date.now() - live.releasedAt < TALK_TAIL_MS;
    if ((b.getAttribute('aria-pressed') === 'true') === talking) b.click();
    if (btnTalk) btnTalk.classList.toggle('rec', talking);
  }
  setInterval(liveSync, 100);

  // Respect a manual click on the hub's own mute button until the next push.
  window.addEventListener('click', e => {
    const b = e.isTrusted && liveMute();
    if (b && b.contains(e.target)) live.manual = true;
  }, true);

  function talkDown(src) {
    if (talk.src || live.src) return;
    if (liveMute()) {
      if (!live.ptt) return; // mic is already open in Live
      live.src = src;
      live.manual = false;
      liveSync();
      return;
    }
    if (src === 'global') send('TALK:FRONT'); // dictation: show the prompt being filled
    talk.src = src;
    talk.phase = 'idle';
    talk.at = Date.now();
    if (btnTalk) btnTalk.classList.add('active');
    if (!talk.timer) talk.timer = setInterval(talkTick, 50);
    talkTick();
  }

  function talkUp(src) {
    if (live.src === src) {
      live.src = null;
      live.releasedAt = Date.now();
      setTimeout(liveSync, TALK_TAIL_MS);
      return;
    }
    if (talk.src !== src) return;
    talk.src = null;
    talk.at = Date.now();
    if (btnTalk) btnTalk.classList.remove('active');
  }

  window.__agyTalk = down => down ? talkDown('global') : talkUp('global');

  // If the user works the hub's mic button directly, leave that recording alone.
  window.addEventListener('click', e => {
    const mic = talk.timer && e.isTrusted && hubMic();
    if (mic && mic.contains(e.target)) talkEnd();
  }, true);
  window.addEventListener('keyup', e => {
    if (e.code === 'KeyS' || e.key === 'Alt' || e.key === 'Shift') talkUp('key');
  }, true);
  window.addEventListener('blur', () => talkUp('key'));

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
      else if (e.code === 'KeyS') { e.preventDefault(); e.stopPropagation(); if (!e.repeat) talkDown('key'); }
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
    apply_dark_chrome(&window, false);

    let mut win_state = WindowState::new(&window);

    let data_dir = data_dir_path();
    let mut ctx = wry::WebContext::new(Some(data_dir));
    let builder = WebViewBuilder::with_web_context(&mut ctx)
        .with_html(LOADING)
        .with_initialization_script(INIT_SCRIPT)
        .with_ipc_handler(move |req| {
            let body = req.body();
            if body.starts_with("PIP:") || body == "TALK:FRONT" {
                let _ = ipc_proxy.send_event(body.to_string());
                return;
            }
            use std::io::Write;
            let path = data_dir_path().join("page.log");
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{body}");
            }
        });

    #[cfg(windows)]
    let webview = builder.build(&window).unwrap();
    #[cfg(unix)]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().unwrap()).unwrap()
    };

    allow_microphone(&webview);

    // Global hotkeys: Alt+Shift+P (PiP toggle), Alt+Shift+T (Always-on-top toggle),
    // Alt+Shift+S (hold to talk)
    let _hotkeys = spawn_hotkey_thread(hk_proxy);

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
                "TALK:FRONT" => {
                    if !window.is_focused() {
                        bring_to_front(&window);
                    }
                }
                "TALK:DOWN" => {
                    let _ = webview.evaluate_script("window.__agyTalk&&window.__agyTalk(true)");
                }
                "TALK:UP" => {
                    let _ = webview.evaluate_script("window.__agyTalk&&window.__agyTalk(false)");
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
                    stop_agy(pid);
                }
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
