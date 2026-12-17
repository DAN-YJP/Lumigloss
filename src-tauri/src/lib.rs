//! Lumigloss：菜单栏常驻的极简本地翻译（划词翻译 / 截图翻译 / 截图复制）。

pub mod config;
pub mod engine;
pub mod mfr;
pub mod models;
pub mod ocria;
pub mod platform;
pub mod ppocr;
pub mod procs;
pub mod textproc;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Emitter, LogicalPosition, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
            WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use config::Config;
use engine::{Engine, Event};

const TRANSLATE: &str = "translate";
const SETTINGS: &str = "settings";
const PERMDRAG: &str = "permdrag";
const CAPTURE: &str = "capture";

/// 一次截图会话：后台线程截屏，遮罩窗口加载好以后来取图。
#[derive(Default)]
struct CaptureSlot {
    session: u64,                                      // 每次截图递增，后台线程据此判断自己是否已过期
    mode: String,                                      // translate / copy
    displays: Vec<platform::Display>,                  // 每块显示器一个遮罩窗口：capture-0、capture-1 …
    shots: Vec<Option<Result<platform::Shot, String>>>, // None = 还在截
    active: usize,                                     // 当前显示的遮罩（光标所在的显示器）
    ready: Vec<bool>,                                  // 各遮罩页面是否已把截图画好
    locked: bool,                                      // 已开始框选：遮罩不再跟随指针切换屏幕
}

fn capture_label(i: usize) -> String {
    format!("{CAPTURE}-{i}")
}

/// 从窗口标签 capture-N 取出显示器序号。
fn capture_index(label: &str) -> Option<usize> {
    label.strip_prefix(CAPTURE)?.strip_prefix('-')?.parse().ok()
}
const ACTIONS: [&str; 5] = ["selection", "ocr_translate", "formula", "screenshot_copy", "show_window"];

/// Windows：截图遮罩窗口常驻（启动时创建、截图时复用、结束时只隐藏）。WebView2 窗口新建一次要几百毫秒，
/// 而且隐藏状态下页面会被降速，所以每次都新建会让截图很久才出现。macOS 上每次新建很快，保持原样。
/// （LUMIGLOSS_PERSIST_OVERLAYS=1 可在其它平台上开启，用于调试。）
fn persist_overlays() -> bool {
    static P: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| cfg!(windows) || std::env::var_os("LUMIGLOSS_PERSIST_OVERLAYS").is_some());
    *P
}

pub struct AppState {
    cfg: Arc<Config>,
    engine: Arc<Engine>,
    pinned: AtomicBool,
    capturing: AtomicBool,
    hotkeys_paused: AtomicBool,
    hotkey_failed: Mutex<Vec<String>>,
    downloads: Mutex<HashMap<String, models::Download>>,
    shown_at: Mutex<std::time::Instant>,
    capture: Arc<(Mutex<CaptureSlot>, Condvar)>,
    /// PP-OCRv5（启动时加载，常驻内存）及最近一次使用时间
    paddle: Mutex<Option<(Arc<ppocr::PpOcr>, std::time::Instant)>>,
    /// OCRia-nano-1.5（选用时加载，常驻内存）
    ocria: Mutex<Option<Arc<ocria::OcriaNano>>>,
    /// 公式识别模型（第一次用到时加载，常驻内存）
    mfr: Mutex<Option<Arc<mfr::Mfr>>>,
    /// 常驻遮罩窗口对应的显示器布局（布局变化时重建）
    overlays: Mutex<Vec<platform::Display>>,
}

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

// ============================================================================ 窗口
fn build_windows(app: &AppHandle) -> tauri::Result<()> {
    let cfg = &state(app).cfg;
    let width = cfg.get_i64("ui", "width").clamp(360, 900) as f64;
    let tw = WebviewWindowBuilder::new(app, TRANSLATE, WebviewUrl::App("index.html".into()))
        .title("Lumigloss")
        .inner_size(width, 300.0)
        .min_inner_size(360.0, 160.0)
        .visible(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(true)
        .focused(true)
        .visible_on_all_workspaces(true);
    #[cfg(target_os = "macos")]
    let tw = tw
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(LogicalPosition::new(14.0, 19.0))
        .transparent(true)
        .effects(effects(tauri::window::Effect::Popover));
    // Windows：无系统标题栏（页面自带标题栏、置顶 / 设置 / 关闭按钮），Windows 11 上自动圆角 + 阴影
    #[cfg(windows)]
    let tw = tw.decorations(false).shadow(true);
    let tw = tw.build()?;

    let app2 = app.clone();
    tw.on_window_event(move |e| match e {
        WindowEvent::Focused(false) => {
            // 失去焦点：没有置顶、没有在截图时自动隐藏
            let st = state(&app2);
            // 刚显示的 400ms 内忽略：截图遮罩关闭、窗口切换前台时会有短暂的焦点抖动
            let fresh = st.shown_at.lock().unwrap().elapsed() < Duration::from_millis(400);
            if fresh {
                log::info!("ignore focus loss right after show");
            } else if st.cfg.get_bool("ui", "auto_hide") && !st.pinned.load(Ordering::SeqCst) && !st.capturing.load(Ordering::SeqCst) {
                log::info!("translate window lost focus → hide");
                hide_translate_window(&app2);
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide_translate_window(&app2);
        }
        WindowEvent::Resized(size) => {
            if let Some(w) = app2.get_webview_window(TRANSLATE) {
                let scale = w.scale_factor().unwrap_or(1.0);
                let lw = (size.width as f64 / scale).round() as i64;
                let cfg = &state(&app2).cfg;
                // 只有宽度真的变了才写配置（高度随内容变化很频繁）
                if lw >= 360 && w.is_visible().unwrap_or(false) && cfg.get_i64("ui", "width") != lw {
                    cfg.set("ui", "width", json!(lw));
                }
            }
        }
        _ => {}
    });
    apply_theme(app);
    Ok(())
}

#[cfg(target_os = "macos")]
fn effects(e: tauri::window::Effect) -> tauri::utils::config::WindowEffectsConfig {
    tauri::utils::config::WindowEffectsConfig {
        effects: vec![e],
        state: Some(tauri::window::EffectState::Active),
        radius: None,
        color: None,
        ..Default::default()
    }
}

fn apply_theme_to(w: &WebviewWindow, cfg: &Config) {
    let theme = match cfg.get_str("ui", "theme").as_str() {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    };
    let _ = w.set_theme(theme);
}

fn apply_theme(app: &AppHandle) {
    for label in [TRANSLATE, SETTINGS] {
        if let Some(w) = app.get_webview_window(label) {
            apply_theme_to(&w, &state(app).cfg);
        }
    }
    let _ = app.emit("config-changed", state(app).cfg.snapshot());
}

/// 显示翻译窗口。near_mouse：跟随鼠标（会自动避开屏幕边缘）。
fn show_translate(app: &AppHandle, mode: Option<&str>) {
    let Some(w) = app.get_webview_window(TRANSLATE) else { return };
    let cfg = &state(app).cfg;
    let mode = mode.map(String::from).unwrap_or_else(|| cfg.get_str("ui", "position"));
    if !w.is_visible().unwrap_or(false) {
        let _ = place_window(app, &w, &mode);
    }
    // 先记录显示时间：显示过程中可能同步触发焦点事件
    *state(app).shown_at.lock().unwrap() = std::time::Instant::now();
    let _ = w.show();
    let _ = w.unminimize();
    focus(&w);
    let _ = app.emit_to(TRANSLATE, "window-shown", ());
}

/// 把窗口切到前台并获得焦点（Windows 上不用 Tauri 的 set_focus，原因见 platform_win::focus_window）。
fn focus(w: &WebviewWindow) {
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        platform::focus_window(h.0 as *mut std::ffi::c_void);
        return;
    }
    let _ = w.set_focus();
}

/// 收起翻译窗口，并清空里面的原文和译文（下次打开是干净的）。
fn hide_translate_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(TRANSLATE) {
        if w.is_visible().unwrap_or(false) {
            let _ = app.emit_to(TRANSLATE, "reset", ());
        }
        let _ = w.hide();
    }
}

// ---------------------------------------------------------------------------- 多显示器
// 窗口定位用一套「全局坐标」：
// - macOS：全局逻辑点（主屏左上角为原点，与 CoreGraphics 一致）。不用 Tauri 的物理像素：macOS 上它把光标
//   按主屏缩放换算、把窗口位置按窗口当前所在屏幕换算，遇到缩放比例不同的扩展屏就会算到错误的屏幕上。
// - Windows：全局物理像素（进程是 Per-Monitor-V2 DPI 感知，系统 API 和 Tauri 的物理坐标一致）。
//   缩放比例不同的多块屏之间不存在统一的逻辑坐标，所以这里反过来用物理像素。

/// 一个逻辑像素（CSS 像素）在全局坐标里是多长。
fn unit(scale: f64) -> f64 {
    if cfg!(windows) { scale } else { 1.0 }
}

/// 把窗口移到全局坐标 (x, y)。
fn move_window(w: &WebviewWindow, x: f64, y: f64) -> tauri::Result<()> {
    if cfg!(windows) {
        w.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32))
    } else {
        w.set_position(LogicalPosition::new(x, y))
    }
}

/// 让窗口正好铺满一块显示器（截图遮罩）。
fn cover_display(w: &WebviewWindow, d: &platform::Display) {
    #[cfg(target_os = "macos")]
    if let Ok(ptr) = w.ns_window() {
        platform::raise_overlay(ptr, [d.x, d.y, d.w, d.h]);
    }
    #[cfg(windows)]
    {
        let _ = w.set_position(PhysicalPosition::new(d.x as i32, d.y as i32));
        let _ = w.set_size(PhysicalSize::new(d.w as u32, d.h as u32));
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = w.set_position(LogicalPosition::new(d.x, d.y));
        let _ = w.set_size(tauri::LogicalSize::new(d.w, d.h));
    }
}

/// 所有显示器。macOS 用 CoreGraphics / NSScreen；其它平台（开发调试）用 Tauri 的显示器信息。
fn display_list(app: &AppHandle) -> Vec<platform::Display> {
    let list = platform::displays();
    if !list.is_empty() {
        return list;
    }
    // 开发调试：LUMIGLOSS_FAKE_DISPLAYS="x,y,w,h;x,y,w,h" 模拟多块显示器（仅非 macOS）
    if let Ok(spec) = std::env::var("LUMIGLOSS_FAKE_DISPLAYS") {
        let fake: Vec<platform::Display> = spec.split(';').enumerate().filter_map(|(i, r)| {
            let v: Vec<f64> = r.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            (v.len() == 4).then(|| platform::Display {
                id: i as u32, x: v[0], y: v[1], w: v[2], h: v[3], work: [v[0], v[1], v[2], v[3]], scale: 1.0, main: i == 0,
            })
        }).collect();
        if !fake.is_empty() {
            return fake;
        }
    }
    let primary = app.primary_monitor().ok().flatten().map(|m| *m.position());
    app.available_monitors()
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let s = m.scale_factor();
            let (p, z, wa) = (m.position(), m.size(), m.work_area());
            platform::Display {
                id: i as u32,
                x: p.x as f64 / s,
                y: p.y as f64 / s,
                w: z.width as f64 / s,
                h: z.height as f64 / s,
                work: [wa.position.x as f64 / s, wa.position.y as f64 / s, wa.size.width as f64 / s, wa.size.height as f64 / s],
                scale: s,
                main: Some(*p) == primary,
            }
        })
        .collect()
}

/// 光标位置（全局逻辑点）。
fn cursor_point(app: &AppHandle) -> (f64, f64) {
    if let Some(p) = platform::cursor_point() {
        return p;
    }
    let s = app.primary_monitor().ok().flatten().map(|m| m.scale_factor()).unwrap_or(1.0);
    app.cursor_position().map(|c| (c.x / s, c.y / s)).unwrap_or((0.0, 0.0))
}

/// 光标所在的显示器。
fn cursor_display(app: &AppHandle) -> Option<platform::Display> {
    let (x, y) = cursor_point(app);
    let list = display_list(app);
    log::info!("cursor ({x:.0}, {y:.0}); displays: {}", list.iter()
        .map(|d| format!("#{} [{:.0},{:.0} {:.0}×{:.0} @{}x{}]", d.id, d.x, d.y, d.w, d.h, d.scale, if d.main { " 主屏" } else { "" }))
        .collect::<Vec<_>>().join(" "));
    platform::display_at(&list, x, y)
}

/// 窗口当前的位置和大小（全局坐标）。macOS 按窗口自己的缩放比例换算成逻辑点，和它在哪块屏幕上无关。
fn window_rect(w: &WebviewWindow) -> Option<[f64; 4]> {
    let s = if cfg!(windows) { 1.0 } else { w.scale_factor().ok()? };
    let (p, z) = (w.outer_position().ok()?, w.outer_size().ok()?);
    Some([p.x as f64 / s, p.y as f64 / s, z.width as f64 / s, z.height as f64 / s])
}

fn place_window(app: &AppHandle, w: &WebviewWindow, mode: &str) -> tauri::Result<()> {
    let (cx, cy) = cursor_point(app);
    let Some(d) = platform::display_at(&display_list(app), cx, cy) else { return Ok(()) };
    // 第一次显示前窗口尺寸可能还是 0：用配置里的宽度和一个最小高度估算，保证不会出屏
    let u = unit(d.scale);
    let [_, _, ww, wh] = window_rect(w).unwrap_or([0.0; 4]);
    let ww = if ww < 50.0 * u { state(app).cfg.get_i64("ui", "width").clamp(360, 900) as f64 * u } else { ww };
    let wh = wh.max(300.0 * u);
    let [mx, my, mw, mh] = d.work;
    let (x, y) = match mode {
        "center" => (mx + (mw - ww) / 2.0, my + mh * 0.2),
        _ => (cx + 14.0 * u, cy + 18.0 * u),
    };
    let (x, y) = platform::clamp_into(d.work, x, y, ww, wh);
    log::info!("place translate window at ({x:.0}, {y:.0}) on display #{}", d.id);
    move_window(w, x, y)
}

fn show_settings(app: &AppHandle, page: Option<&str>) {
    if let Some(w) = app.get_webview_window(SETTINGS) {
        let _ = w.show();
        focus(&w);
        if let Some(p) = page {
            let _ = app.emit_to(SETTINGS, "open-page", p);
        }
        return;
    }
    // 设置窗口按需创建，关闭即销毁（不常驻一个 WebView 进程）
    let url = format!("settings.html{}", page.map(|p| format!("#{p}")).unwrap_or_default());
    let b = WebviewWindowBuilder::new(app, SETTINGS, WebviewUrl::App(url.into()))
        .title("Lumigloss 设置")
        .inner_size(760.0, 560.0)
        .min_inner_size(680.0, 440.0)
        .resizable(true)
        .visible(false)
        .focused(true);
    #[cfg(target_os = "macos")]
    let b = b
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(LogicalPosition::new(18.0, 22.0))
        .transparent(true)
        .effects(effects(tauri::window::Effect::Sidebar));
    if let Ok(w) = b.build() {
        // 在光标所在的屏幕上居中（扩展屏也一样）
        if let Some(d) = cursor_display(app) {
            let u = unit(d.scale);
            let [x, y, ww, wh] = d.work;
            let _ = move_window(&w, x + ((ww - 760.0 * u) / 2.0).max(0.0), y + ((wh - 560.0 * u) / 3.0).max(0.0));
        } else {
            let _ = w.center();
        }
        let _ = w.show();
        apply_theme_to(&w, &state(app).cfg);
        let app2 = app.clone();
        w.on_window_event(move |e| {
            if let WindowEvent::Destroyed = e {
                resume_hotkeys(&app2);
            }
        });
        focus(&w);
    }
}

/// 兜底的「点击窗口外自动隐藏」。菜单栏应用的窗口有时没能真正获得焦点，
/// 这时系统不会发出失去焦点事件，所以额外检测：窗口显示期间鼠标在本程序窗口之外按下 → 隐藏。
fn spawn_click_outside_watcher(app: AppHandle) {
    std::thread::spawn(move || {
        let mut prev = false;
        loop {
            std::thread::sleep(Duration::from_millis(80));
            let down = platform::mouse_down();
            let pressed = down && !prev;
            prev = down;
            if !pressed {
                continue;
            }
            let st = state(&app);
            if !st.cfg.get_bool("ui", "auto_hide") || st.pinned.load(Ordering::SeqCst) || st.capturing.load(Ordering::SeqCst)
                || st.shown_at.lock().unwrap().elapsed() < Duration::from_millis(350)
            {
                continue;
            }
            let Some(w) = app.get_webview_window(TRANSLATE) else { continue };
            if !w.is_visible().unwrap_or(false) {
                continue;
            }
            let (cx, cy) = cursor_point(&app);
            let inside = |label: &str| {
                app.get_webview_window(label).is_some_and(|w| {
                    w.is_visible().unwrap_or(false)
                        && window_rect(&w).is_some_and(|[x, y, ww, wh]| cx >= x && cy >= y && cx <= x + ww && cy <= y + wh)
                })
            };
            if !inside(TRANSLATE) && !inside(SETTINGS) {
                log::info!("click outside at ({cx:.0}, {cy:.0}) → hide");
                let a2 = app.clone();
                let _ = app.run_on_main_thread(move || hide_translate_window(&a2));
            }
        }
    });
}

// ============================================================================ 快捷键
fn parse_shortcut(s: &str) -> Option<Shortcut> {
    if s.trim().is_empty() {
        return None;
    }
    s.parse::<Shortcut>().ok()
}

fn register_hotkeys(app: &AppHandle) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let st = state(app);
    let mut failed = Vec::new();
    if !st.hotkeys_paused.load(Ordering::SeqCst) {
        for a in ACTIONS {
            let s = st.cfg.get_str("hotkeys", a);
            if let Some(sc) = parse_shortcut(&s) {
                if let Err(e) = gs.register(sc) {
                    log::warn!("register {a} ({s}) failed: {e}");
                    failed.push(a.to_string());
                }
            }
        }
    }
    *st.hotkey_failed.lock().unwrap() = failed;
    update_tray_menu(app);
}

fn resume_hotkeys(app: &AppHandle) {
    if state(app).hotkeys_paused.swap(false, Ordering::SeqCst) {
        register_hotkeys(app);
    }
}

fn on_hotkey(app: &AppHandle, sc: &Shortcut) {
    log::info!("hotkey {sc:?}");
    let st = state(app);
    // 截图期间临时注册的全局 Esc：无论键盘焦点在哪都能取消截图
    if st.capturing.load(Ordering::SeqCst) && parse_shortcut("Escape").is_some_and(|x| &x == sc) {
        defer_main(app, end_capture);
        return;
    }
    for a in ACTIONS {
        if parse_shortcut(&st.cfg.get_str("hotkeys", a)).is_some_and(|x| &x == sc) {
            trigger(app, a);
        }
    }
}

fn trigger(app: &AppHandle, action: &str) {
    let app = app.clone();
    match action {
        "selection" => {
            std::thread::spawn(move || {
                let text = platform::selected_text();
                let app2 = app.clone();
                let _ = app.run_on_main_thread(move || {
                    show_translate(&app2, None);
                    send_source(&app2, text.as_deref().unwrap_or(""), "没有获取到选中的文字，可以直接在这里输入");
                });
            });
        }
        "ocr_translate" | "screenshot_copy" | "formula" => {
            let mode = match action {
                "ocr_translate" => "translate",
                "formula" => "formula",
                _ => "copy",
            };
            if persist_overlays() {
                std::thread::spawn(move || start_capture(app, mode));
            } else {
                start_capture(app, mode);
            }
        }
        "show_window" => {
            if !app.get_webview_window(TRANSLATE).is_some_and(|w| w.is_visible().unwrap_or(false)) {
                let _ = app.emit_to(TRANSLATE, "reset", ());
            }
            show_translate(&app, Some("center"));
            let _ = app.emit_to(TRANSLATE, "focus-input", ());
        }
        _ => {}
    }
}

/// 把原文发给翻译窗口（先做自动化处理），窗口收到后开始翻译。
fn send_source(app: &AppHandle, raw: &str, empty_hint: &str) {
    let text = textproc::process(raw, state(app).cfg.textproc());
    let _ = app.emit_to(TRANSLATE, "source", json!({ "text": text, "hint": if text.is_empty() { empty_hint } else { "" } }));
}

/// 截图：所有显示器同时变暗，每块屏一个遮罩窗口，各自静默截屏（并行）。
/// 可以在任意一块屏上框选；在任意一块屏上按 Esc / 右键都会取消整个截图。
/// mode：copy = 截图（完整的框选 / 标注工具）；translate = 截图翻译；formula = 公式识别（后两种只框选，不带工具）。
fn start_capture(app: AppHandle, mode: &'static str) {
    let st = state(&app);
    if st.capturing.swap(true, Ordering::SeqCst) {
        return;
    }
    if !platform::permissions().screen {
        st.capturing.store(false, Ordering::SeqCst);
        show_settings(&app, Some("permissions"));
        perm_allow(app.clone(), "screen".into()); // 打开系统设置的屏幕录制页，并显示拖拽助手
        return;
    }
    let translate_was_visible = app.get_webview_window(TRANSLATE).is_some_and(|w| w.is_visible().unwrap_or(false));
    if !st.pinned.load(Ordering::SeqCst) {
        hide_translate_window(&app);
    }
    let displays = display_list(&app);
    if displays.is_empty() {
        log::warn!("no display found");
        st.capturing.store(false, Ordering::SeqCst);
        return;
    }
    let (cx, cy) = cursor_point(&app);
    let active = platform::display_at(&displays, cx, cy)
        .and_then(|d| displays.iter().position(|x| x.id == d.id))
        .unwrap_or(0);
    let session = {
        let mut slot = st.capture.0.lock().unwrap();
        let session = slot.session + 1;
        *slot = CaptureSlot {
            session,
            mode: mode.into(),
            displays: displays.clone(),
            shots: (0..displays.len()).map(|_| None).collect(),
            active,
            ready: vec![false; displays.len()],
            locked: false,
        };
        session
    };
    log::info!("capture started ({mode}) on {} display(s), active #{active}", displays.len());
    // 用户框选的同时在后台加载模型（已加载时立即返回）
    match mode {
        "translate" => preload_ocr(&app),
        "formula" => preload_mfr(&app),
        _ => {}
    }

    if persist_overlays() {
        ensure_overlays(&app, &displays);
    }
    // 只有翻译窗口刚才开着时才需要等它收起
    let settle = if translate_was_visible { 60 } else { 0 };
    let pending = Arc::new(std::sync::atomic::AtomicUsize::new(displays.len()));
    for (i, d) in displays.iter().enumerate() {
        // 1) 截屏（每块屏一个线程，并行）
        let cap = st.capture.clone();
        let d2 = d.clone();
        let (pending, app_g) = (pending.clone(), app.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(settle));
            let t0 = std::time::Instant::now();
            let r = platform::grab_screen(&d2).map_err(|e| e.to_string());
            match &r {
                Ok(s) => log::info!("display #{i} grabbed in {:?}: {} bytes, {} windows", t0.elapsed(), s.png.len(), s.windows.len()),
                Err(e) => log::warn!("display #{i} grab failed: {e}"),
            }
            {
                let (m, cv) = &*cap;
                let mut slot = m.lock().unwrap();
                if slot.session == session {
                    slot.shots[i] = Some(r);
                }
                cv.notify_all();
            }
            // Windows：所有屏都截好以后才显示常驻遮罩（遮罩不能出现在截图里）
            if persist_overlays() && pending.fetch_sub(1, Ordering::SeqCst) == 1 {
                show_overlays(&app_g, session);
            }
        });
        // 2) macOS：每次新建遮罩窗口，铺满这块显示器，先不显示，等页面把截图画好再显示
        if !persist_overlays() {
            build_overlay(&app, i, d);
        }
    }
    if persist_overlays() {
        // 让常驻页面开始这一轮（页面会等截图就绪后取图）
        for i in 0..displays.len() {
            let _ = app.emit_to(capture_label(i).as_str(), "capture-begin", session);
        }
    }

    // 3) 遮罩跟随指针：只有指针所在的屏幕变暗。所有屏幕在开始时就已截好、页面已预先加载（隐藏），
    //    指针移到别的屏幕时直接切换显示，没有加载等待。已经开始框选（locked）或按着鼠标时不切换。
    let app2 = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(30));
        let st = state(&app2);
        let (displays, cur, locked, ready) = {
            let slot = st.capture.0.lock().unwrap();
            if slot.session != session || !st.capturing.load(Ordering::SeqCst) {
                return;
            }
            (slot.displays.clone(), slot.active, slot.locked, slot.ready.clone())
        };
        if locked || platform::mouse_down() {
            continue;
        }
        let (cx, cy) = cursor_point(&app2);
        let Some(i) = platform::display_at(&displays, cx, cy).and_then(|d| displays.iter().position(|x| x.id == d.id)) else {
            continue;
        };
        if i == cur {
            continue;
        }
        st.capture.0.lock().unwrap().active = i;
        if persist_overlays() {
            // Windows：所有屏的遮罩都已显示（非当前屏只显示原样截图，不变暗），这里只换焦点
            if let Some(w) = app2.get_webview_window(&capture_label(i)) {
                focus(&w);
            }
            let _ = app2.emit("capture-active", capture_label(i));
            continue;
        }
        let a3 = app2.clone();
        let new_ready = ready.get(i).copied().unwrap_or(false);
        let _ = app2.run_on_main_thread(move || {
            if new_ready {
                if let Some(w) = a3.get_webview_window(&capture_label(i)) {
                    let _ = w.show();
                    focus(&w);
                }
            }
            if let Some(w) = a3.get_webview_window(&capture_label(cur)) {
                let _ = w.hide();
            }
        });
        let _ = app2.emit("capture-active", capture_label(i));
    });

    // 4) 截图期间临时注册全局 Esc（结束时注销），键盘焦点不在遮罩上也能取消。
    //    注意：这里通常处在全局快捷键的回调里，直接注册会和快捷键管理器的锁死锁，所以推迟到回调返回之后。
    defer_main(&app, move |a: &AppHandle| {
        let still = state(a).capture.0.lock().unwrap().session == session && state(a).capturing.load(Ordering::SeqCst);
        if let (true, Some(esc)) = (still, parse_shortcut("Escape")) {
            if let Err(e) = a.global_shortcut().register(esc) {
                log::warn!("register Escape: {e}");
            }
        }
    });

    // 5) 兜底：8 秒内遮罩没全部显示出来就放弃，免得卡在「截图中」
    let app3 = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        let st = state(&app3);
        let stuck = {
            let slot = st.capture.0.lock().unwrap();
            slot.session == session && st.capturing.load(Ordering::SeqCst) && !slot.ready.get(slot.active).copied().unwrap_or(false)
        };
        if stuck {
            log::warn!("capture overlays did not show in time, giving up");
            let a4 = app3.clone();
            let _ = app3.run_on_main_thread(move || end_capture(&a4));
        }
    });
}

/// 新建一块显示器的遮罩窗口（隐藏）。
fn build_overlay(app: &AppHandle, i: usize, d: &platform::Display) -> Option<WebviewWindow> {
    let built = WebviewWindowBuilder::new(app, capture_label(i), WebviewUrl::App("capture.html".into()))
        .title("Lumigloss 截图")
        .decorations(false)
        .resizable(false)
        .visible(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .focused(false)
        // 透明窗口：页面首次画出截图前的一两帧里露出的是真实桌面（和截图一模一样），
        // 而不是黑色背景，所以显示的瞬间不会闪黑屏
        .transparent(true)
        .visible_on_all_workspaces(true)
        .position(d.x, d.y)
        .inner_size(d.w, d.h)
        .build();
    match built {
        // macOS：直接设置 NSWindow frame（全局逻辑点），并提到屏保层级盖住菜单栏和程序坞；
        // Windows：按物理像素铺满（置顶窗口盖住任务栏）
        Ok(w) => {
            cover_display(&w, d);
            Some(w)
        }
        Err(e) => {
            log::warn!("capture window #{i}: {e}");
            None
        }
    }
}

/// Windows：保证每块显示器都有一个常驻遮罩窗口；显示器布局变了（插拔、改分辨率 / 缩放）就重建。
fn ensure_overlays(app: &AppHandle, displays: &[platform::Display]) {
    let st = state(app);
    let mut cur = st.overlays.lock().unwrap();
    let all = (0..displays.len()).all(|i| app.get_webview_window(&capture_label(i)).is_some());
    if *cur == displays && all {
        return;
    }
    let t0 = std::time::Instant::now();
    for (label, w) in app.webview_windows() {
        if capture_index(&label).is_some() {
            let _ = w.destroy();
        }
    }
    for (i, d) in displays.iter().enumerate() {
        build_overlay(app, i, d);
    }
    *cur = displays.to_vec();
    log::info!("overlay windows (re)built for {} display(s) in {:?}", displays.len(), t0.elapsed());
}

/// Windows：截图完成后一起显示所有常驻遮罩，光标所在的那块获得焦点。
fn show_overlays(app: &AppHandle, session: u64) {
    let st = state(app);
    let (displays, active) = {
        let slot = st.capture.0.lock().unwrap();
        if slot.session != session || !st.capturing.load(Ordering::SeqCst) {
            return;
        }
        (slot.displays.clone(), slot.active)
    };
    for (i, d) in displays.iter().enumerate() {
        if let Some(w) = app.get_webview_window(&capture_label(i)) {
            cover_display(&w, d);
            let _ = w.show();
        }
    }
    if let Some(w) = app.get_webview_window(&capture_label(active)) {
        focus(&w);
    }
}

/// 在主线程上执行，但一定排在当前回调之后（先切到后台线程再投递回主线程）。
/// 用于全局快捷键回调里需要注册 / 注销快捷键的场景，避免死锁。
fn defer_main(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let a = app.clone();
    std::thread::spawn(move || {
        let a2 = a.clone();
        let _ = a.run_on_main_thread(move || f(&a2));
    });
}

/// 关闭所有显示器上的遮罩。
fn end_capture(app: &AppHandle) {
    // 注销截图期间的全局 Esc（同样推迟，end_capture 可能就是在 Esc 的回调里被调用的）
    defer_main(app, |a| {
        if !state(a).capturing.load(Ordering::SeqCst) {
            if let Some(esc) = parse_shortcut("Escape") {
                let _ = a.global_shortcut().unregister(esc);
            }
        }
    });
    if persist_overlays() {
        // 先让页面清空画面，稍等它画完再隐藏：否则下次显示时会先闪一下上一次的截图
        let _ = app.emit("capture-end", ());
        let a = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            if state(&a).capturing.load(Ordering::SeqCst) {
                return; // 已经开始了新的一轮
            }
            for (label, w) in a.webview_windows() {
                if capture_index(&label).is_some() {
                    let _ = w.hide();
                }
            }
        });
    } else {
        for (label, w) in app.webview_windows() {
            if capture_index(&label).is_some() {
                let _ = w.destroy();
            }
        }
    }
    let st = state(app);
    {
        let mut slot = st.capture.0.lock().unwrap();
        slot.shots.clear();
        slot.displays.clear();
    }
    st.capturing.store(false, Ordering::SeqCst);
}

/// 遮罩页面加载后调用：等这块屏截好，返回模式、屏幕尺寸、窗口位置、是否为当前活动屏。
#[tauri::command]
async fn capture_info(app: AppHandle, window: WebviewWindow) -> Result<Value, String> {
    let idx = capture_index(window.label()).ok_or("not a capture window")?;
    let label = window.label().to_string();
    let cap = state(&app).capture.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (m, cv) = &*cap;
        let guard = cv
            .wait_timeout_while(m.lock().unwrap(), Duration::from_secs(6), |s| s.shots.get(idx).is_some_and(|x| x.is_none()))
            .unwrap()
            .0;
        match guard.shots.get(idx) {
            Some(Some(Ok(s))) => Ok(json!({
                "mode": guard.mode, "width": s.width, "height": s.height, "windows": s.windows,
                "label": label, "active": guard.active == idx, "displays": guard.displays.len(),
                "session": guard.session, "live": persist_overlays(),
            })),
            Some(Some(Err(e))) => Err(e.clone()),
            _ => Err("截屏超时".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 这块屏的截屏原图（PNG 二进制，不走 JSON 编码）。
#[tauri::command]
fn capture_image(app: AppHandle, window: WebviewWindow) -> Response {
    let st = state(&app);
    let slot = st.capture.0.lock().unwrap();
    match capture_index(window.label()).and_then(|i| slot.shots.get(i)) {
        Some(Some(Ok(s))) => Response::new(s.png.clone()),
        _ => Response::new(Vec::<u8>::new()),
    }
}

/// 页面已把截图画好。只有指针所在屏幕的遮罩显示出来，其它的保持隐藏、随时待命。
#[tauri::command]
fn capture_show(app: AppHandle, window: WebviewWindow) {
    let Some(idx) = capture_index(window.label()) else { return };
    let active = {
        let st = state(&app);
        let mut slot = st.capture.0.lock().unwrap();
        if let Some(r) = slot.ready.get_mut(idx) {
            *r = true;
        }
        slot.active == idx
    };
    if active && !persist_overlays() {
        let _ = window.show();
        focus(&window);
    }
}

/// 页面加载完成时询问：当前是否有一轮截图在等这块屏（macOS 每次新建的遮罩用；Windows 常驻遮罩靠 capture-begin 事件）。
#[tauri::command]
fn capture_pending(app: AppHandle, window: WebviewWindow) -> bool {
    let st = state(&app);
    let slot = st.capture.0.lock().unwrap();
    st.capturing.load(Ordering::SeqCst) && capture_index(window.label()).is_some_and(|i| i < slot.shots.len())
}

/// 开始 / 结束框选：框选期间遮罩固定在当前屏幕，不随指针切换。
#[tauri::command]
fn capture_lock(app: AppHandle, locked: bool) {
    state(&app).capture.0.lock().unwrap().locked = locked;
}

/// 某块屏截图失败（或页面加载失败）：只关掉这一块的遮罩，其它屏照常；全都失败才结束截图。
#[tauri::command]
fn capture_fail(app: AppHandle, window: WebviewWindow, reason: String) {
    log::warn!("[{}] overlay failed: {reason}", window.label());
    if persist_overlays() {
        let _ = window.hide();
        let active = state(&app).capture.0.lock().unwrap().active;
        if capture_index(window.label()) == Some(active) {
            end_capture(&app);
        }
        return;
    }
    let _ = window.destroy();
    let all_gone = !app.webview_windows().keys().any(|l| capture_index(l).is_some() && l != window.label());
    if all_gone {
        end_capture(&app);
    }
}

/// 某块屏开始新的框选：通知其它屏清掉各自的选区（同一时间只有一个选区）。
#[tauri::command]
fn capture_claim(app: AppHandle, window: WebviewWindow) {
    let _ = app.emit("capture-claim", window.label());
}

/// 页面导出的选区：8 字节头（宽、高，u32 小端）+ RGBA 原始像素。不在页面里编码 PNG（大选区要几百毫秒）。
/// 也兼容 PNG。
fn decode_capture(b: &[u8]) -> Option<image::RgbaImage> {
    if b.starts_with(b"\x89PNG") {
        return image::load_from_memory(b).ok().map(|i| i.to_rgba8());
    }
    let w = u32::from_le_bytes(b.get(0..4)?.try_into().ok()?);
    let h = u32::from_le_bytes(b.get(4..8)?.try_into().ok()?);
    let px = b.get(8..)?;
    (px.len() as u64 == w as u64 * h as u64 * 4).then(|| image::RgbaImage::from_raw(w, h, px.to_vec())).flatten()
}

/// 结束截图。请求头 x-action：copy / translate / cancel；请求体是裁剪并标注后的图像。
#[tauri::command]
fn capture_done(app: AppHandle, request: Request<'_>) {
    let action = request.headers().get("x-action").and_then(|v| v.to_str().ok()).unwrap_or("cancel").to_string();
    let body = match request.body() {
        InvokeBody::Raw(b) => b.clone(),
        // IPC 回退到 JSON 时，二进制会变成数字数组
        InvokeBody::Json(Value::Array(a)) => a.iter().filter_map(|v| v.as_u64().map(|x| x as u8)).collect(),
        _ => Vec::new(),
    };
    log::info!("capture done: {action}, {} bytes", body.len());
    end_capture(&app);
    if body.is_empty() || action == "cancel" {
        return;
    }
    let Some(img) = decode_capture(&body) else {
        log::warn!("capture: bad image data");
        return;
    };
    match action.as_str() {
        "copy" => {
            std::thread::spawn(move || {
                let t0 = std::time::Instant::now();
                match platform::set_clipboard_image(&img) {
                    Ok(()) => log::info!("clipboard: {}×{} in {:?}", img.width(), img.height(), t0.elapsed()),
                    Err(e) => log::warn!("clipboard: {e}"),
                }
            });
        }
        "save" => save_capture(&app, img),
        "formula" => {
            show_translate(&app, None);
            let _ = app.emit_to(TRANSLATE, "formula", json!({ "loading": true }));
            let app2 = app.clone();
            std::thread::spawn(move || {
                let t0 = std::time::Instant::now();
                let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
                let r = mfr(&app2).and_then(|m| m.run(&rgb));
                let ms = t0.elapsed().as_millis() as u64;
                let payload = match r {
                    Ok(latex) => {
                        log::info!("formula: {}×{} in {ms} ms: {latex}", rgb.width(), rgb.height());
                        json!({ "latex": latex, "ms": ms })
                    }
                    Err(e) => {
                        log::warn!("formula failed: {e}");
                        json!({ "error": e.to_string() })
                    }
                };
                let _ = app2.emit_to(TRANSLATE, "formula", payload);
            });
        }
        "translate" => {
            show_translate(&app, None);
            let _ = app.emit_to(TRANSLATE, "source-loading", "正在识别文字…");
            let app2 = app.clone();
            std::thread::spawn(move || {
                let result = run_ocr(&app2, &img).map(platform::layout_text);
                let a3 = app2.clone();
                let _ = app2.run_on_main_thread(move || match result {
                    Ok(t) => send_source(&a3, &t, "没有识别到文字"),
                    Err(e) => send_source(&a3, "", &e.to_string()),
                });
            });
        }
        _ => {}
    }
}

/// 截图工具的「保存」：macOS 弹出系统存储对话框（默认文件名同系统截屏，默认位置为上次保存的文件夹，
/// 第一次为系统截屏的保存位置，通常是桌面）；Windows 直接存进「图片\屏幕截图」。
fn save_capture(app: &AppHandle, img: image::RgbaImage) {
    let app = app.clone();
    std::thread::spawn(move || {
        let png = match platform::encode_png(&img) {
            Ok(p) => p,
            Err(e) => return log::warn!("save: encode failed: {e}"),
        };
        let cfg = state(&app).cfg.clone();
        let last = std::path::PathBuf::from(cfg.get_str("ui", "save_dir"));
        let dir = if last.is_dir() { last } else { platform::screenshot_dir() };
        let name = format!("Lumigloss 截图 {}.png", platform::local_timestamp());
        // 对话框必须在主线程上运行；遮罩窗口此时已经关闭
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = app.run_on_main_thread(move || {
            let _ = tx.send(platform::save_dialog(&dir, &name));
        });
        let Ok(Some(mut path)) = rx.recv() else {
            return log::info!("save: cancelled");
        };
        if path.extension().is_none() {
            path.set_extension("png");
        }
        match std::fs::write(&path, &png) {
            Ok(()) => {
                log::info!("save: {}×{} → {}", img.width(), img.height(), path.display());
                if let Some(parent) = path.parent() {
                    cfg.set("ui", "save_dir", json!(parent.to_string_lossy()));
                }
            }
            Err(e) => log::warn!("save to {} failed: {e}", path.display()),
        }
    });
}

// ---------------------------------------------------------------------------- 文字识别
/// 文字识别引擎：vision = Apple Vision；paddle = PP-OCRv5 mobile；ocria = OCRia-nano-1.5（用户同意许可证后自行下载）。
/// Windows 没有 Apple Vision，只在 PP-OCRv5 和 OCRia-nano-1.5 之间选。LUMIGLOSS_OCR_ENGINE 仅供开发调试。
fn ocr_engine(app: &AppHandle) -> String {
    if let Ok(e) = std::env::var("LUMIGLOSS_OCR_ENGINE") {
        return e;
    }
    let e = state(app).cfg.get_str("ocr", "engine");
    if cfg!(target_os = "macos") || e == "ocria" { e } else { "paddle".into() }
}

/// 后台加载当前选用的识别模型（启动时、截图开始时、切换引擎时调用；加载后常驻内存）。
fn preload_ocr(app: &AppHandle) {
    let engine = ocr_engine(app);
    if engine != "paddle" && engine != "ocria" {
        return;
    }
    let a = app.clone();
    std::thread::spawn(move || {
        let r = if engine == "paddle" { paddle(&a).map(|_| ()) } else { ocria(&a).map(|_| ()) };
        if let Err(e) = r {
            log::warn!("{engine} preload failed: {e}");
        }
    });
}

// ---------------------------------------------------------------------------- 公式识别
fn mfr_dir() -> std::path::PathBuf {
    config::find_model_file("mfr/encoder.onnx").parent().map(|p| p.to_path_buf()).unwrap_or_default()
}

/// 设置页「模型」里显示的公式识别模型状态。
fn mfr_json(app: &AppHandle) -> Value {
    let dir = mfr_dir();
    let size: u64 = ["encoder.onnx", "decoder.onnx", "tokenizer.json"]
        .iter()
        .filter_map(|f| std::fs::metadata(dir.join(f)).ok())
        .map(|m| m.len())
        .sum();
    let reason = if !dir.join("encoder.onnx").exists() || !dir.join("decoder.onnx").exists() {
        Some("缺少模型文件")
    } else if !config::onnxruntime_path().exists() {
        Some("缺少 ONNX Runtime")
    } else {
        None
    };
    json!({
        "ok": reason.is_none(),
        "reason": reason,
        "size": size,
        // 构建时量化成 int8 约 31 MB；没量化（fp32）约 110 MB
        "int8": size > 0 && size < 60_000_000,
        "loaded": state(app).mfr.lock().unwrap().is_some(),
    })
}

/// 取得（必要时加载）公式识别模型，约 0.3 秒；第一次用到后常驻内存（约 60 MB）。
fn mfr(app: &AppHandle) -> anyhow::Result<Arc<mfr::Mfr>> {
    let st = state(app);
    let mut g = st.mfr.lock().unwrap();
    if let Some(m) = g.as_ref() {
        return Ok(m.clone());
    }
    let dir = mfr_dir();
    if !dir.join("encoder.onnx").exists() {
        anyhow::bail!("缺少公式识别模型");
    }
    let t0 = std::time::Instant::now();
    let m = Arc::new(mfr::Mfr::new(&config::onnxruntime_path(), &dir, engine::default_threads().min(4))?);
    log::info!("formula model loaded in {:?}", t0.elapsed());
    *g = Some(m.clone());
    Ok(m)
}

fn preload_mfr(app: &AppHandle) {
    let a = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = mfr(&a) {
            log::warn!("formula model preload failed: {e}");
        }
    });
}

/// OCRia-nano-1.5 的模型目录。模型的许可证有使用限制，不随安装包分发：
/// 用户在「设置 → 模型」里阅读并同意许可证后下载到用户模型目录（macOS 为 int8 识别器，其它平台为 u8 识别器）。
fn ocria_dir() -> std::path::PathBuf {
    config::find_model_file("ocria-nano/det.onnx").parent().map(|p| p.to_path_buf()).unwrap_or_default()
}

/// 用户是否已经同意当前版本的 OCRia-nano Model License。
fn ocria_license_accepted(app: &AppHandle) -> bool {
    state(app).cfg.get_str("ocr", "ocria_license") == models::OCRIA_LICENSE_VERSION
}

fn ocria_available(app: &AppHandle) -> Result<(), String> {
    if !ocria_license_accepted(app) {
        return Err("尚未同意模型许可证".into());
    }
    if !models::is_installed(&models::ocria()) {
        return Err("尚未下载".into());
    }
    if !config::onnxruntime_path().exists() {
        return Err("缺少 ONNX Runtime".into());
    }
    Ok(())
}

fn ocria(app: &AppHandle) -> anyhow::Result<Arc<ocria::OcriaNano>> {
    let st = state(app);
    let mut g = st.ocria.lock().unwrap();
    if let Some(o) = g.as_ref() {
        return Ok(o.clone());
    }
    ocria_available(app).map_err(anyhow::Error::msg)?;
    let t0 = std::time::Instant::now();
    let o = Arc::new(ocria::OcriaNano::new(&config::onnxruntime_path(), &ocria_dir(), engine::default_threads().min(4))?);
    log::info!("OCRia-nano-1.5 loaded in {:?}", t0.elapsed());
    *g = Some(o.clone());
    Ok(o)
}

fn paddle_dir() -> std::path::PathBuf {
    config::find_model_file("ocr/det.onnx").parent().map(|p| p.to_path_buf()).unwrap_or_default()
}

/// PP-OCRv5 是否可用（模型文件和 ONNX Runtime 都在）。
fn paddle_available() -> Result<(), String> {
    let dir = paddle_dir();
    for f in ["det.onnx", "rec.onnx", "keys.txt"] {
        if !dir.join(f).exists() {
            return Err(format!("缺少模型文件 {f}"));
        }
    }
    if !config::onnxruntime_path().exists() {
        return Err("缺少 ONNX Runtime".into());
    }
    Ok(())
}

/// 取得（必要时加载）PP-OCRv5。首次加载约 1–2 秒，所以截图翻译一开始就在后台预加载。
fn paddle(app: &AppHandle) -> anyhow::Result<Arc<ppocr::PpOcr>> {
    let st = state(app);
    let mut g = st.paddle.lock().unwrap();
    if let Some((o, t)) = g.as_mut() {
        *t = std::time::Instant::now();
        return Ok(o.clone());
    }
    paddle_available().map_err(anyhow::Error::msg)?;
    let t0 = std::time::Instant::now();
    let o = Arc::new(ppocr::PpOcr::new(&config::onnxruntime_path(), &paddle_dir(), engine::default_threads().min(4))?);
    log::info!("PP-OCRv5 loaded in {:?}", t0.elapsed());
    *g = Some((o.clone(), std::time::Instant::now()));
    Ok(o)
}

/// 按设置选择识别引擎；PP-OCRv5 / OCRia-nano-1.5 加载失败（例如系统版本太旧、模型被删）时自动改用系统内置识别。
fn run_ocr(app: &AppHandle, img: &image::RgbaImage) -> anyhow::Result<Vec<platform::OcrLine>> {
    let t0 = std::time::Instant::now();
    let engine = ocr_engine(app);
    if engine == "paddle" || engine == "ocria" {
        let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
        let (name, r) = if engine == "paddle" {
            ("PP-OCRv5", paddle(app).and_then(|o| o.run(&rgb)))
        } else {
            ("OCRia-nano-1.5", ocria(app).and_then(|o| o.run(&rgb)))
        };
        match r {
            Ok(lines) => {
                log::info!("{name}: {} lines in {:?} ({}×{})", lines.len(), t0.elapsed(), img.width(), img.height());
                return Ok(lines);
            }
            Err(e) if cfg!(target_os = "macos") => log::warn!("{name} failed, fallback to Apple Vision: {e}"),
            // Windows：OCRia-nano-1.5 不可用时改用内置的 PP-OCRv5
            Err(e) if engine == "ocria" => {
                log::warn!("{name} failed, fallback to PP-OCRv5: {e}");
                let lines = paddle(app)?.run(&rgb)?;
                log::info!("PP-OCRv5: {} lines in {:?}", lines.len(), t0.elapsed());
                return Ok(lines);
            }
            Err(e) => return Err(e),
        }
    }
    let lines = platform::ocr_system(img)?;
    log::info!("system OCR: {} lines in {:?}", lines.len(), t0.elapsed());
    Ok(lines)
}

/// 登录时启动：写 / 删 ~/Library/LaunchAgents 里的启动项（不再依赖额外插件）。
fn set_autostart(enable: bool) {
    #[cfg(target_os = "macos")]
    {
        let Some(home) = dirs::home_dir() else { return };
        let path = home.join("Library/LaunchAgents/app.lumigloss.translator.plist");
        if !enable {
            let _ = std::fs::remove_file(path);
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>app.lumigloss.translator</string>
  <key>ProgramArguments</key><array><string>{}</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict></plist>
"#,
            exe.display()
        );
        let _ = std::fs::create_dir_all(path.parent().unwrap());
        let _ = std::fs::write(path, plist);
    }
    #[cfg(windows)]
    platform::set_autostart(enable);
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = enable;
}

// ============================================================================ 托盘（菜单栏）
fn tray_label(app: &AppHandle, action: &str, name: &str) -> String {
    let hk = state(app).cfg.get_str("hotkeys", action);
    if hk.is_empty() { name.to_string() } else { format!("{name}    {}", pretty_hotkey(&hk)) }
}

pub fn pretty_hotkey(s: &str) -> String {
    if !cfg!(target_os = "macos") {
        // Windows 习惯写法：Ctrl+Alt+D
        return s.split('+')
            .map(|p| match p.to_lowercase().as_str() {
                "control" | "ctrl" | "commandorcontrol" => "Ctrl".to_string(),
                "super" | "command" | "cmd" => "Win".to_string(),
                "space" => "空格".to_string(),
                _ => p.to_string(),
            })
            .collect::<Vec<_>>()
            .join("+");
    }
    s.split('+')
        .map(|p| match p.to_lowercase().as_str() {
            "alt" | "option" => "⌥".to_string(),
            "shift" => "⇧".to_string(),
            "control" | "ctrl" => "⌃".to_string(),
            "super" | "command" | "cmd" | "commandorcontrol" => "⌘".to_string(),
            "space" => "空格".to_string(),
            _ => p.to_string(),
        })
        .collect::<Vec<_>>()
        .join("")
}

fn build_tray_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let m = Menu::new(app)?;
    m.append(&MenuItem::with_id(app, "selection", tray_label(app, "selection", "划词翻译"), true, None::<&str>)?)?;
    m.append(&MenuItem::with_id(app, "ocr_translate", tray_label(app, "ocr_translate", "截图翻译"), true, None::<&str>)?)?;
    m.append(&MenuItem::with_id(app, "formula", tray_label(app, "formula", "公式识别"), true, None::<&str>)?)?;
    m.append(&MenuItem::with_id(app, "screenshot_copy", tray_label(app, "screenshot_copy", "截图复制"), true, None::<&str>)?)?;
    m.append(&PredefinedMenuItem::separator(app)?)?;
    m.append(&MenuItem::with_id(app, "show_window", "显示翻译窗口", true, None::<&str>)?)?;
    m.append(&MenuItem::with_id(app, "settings", "设置…", true, Some("CmdOrCtrl+,"))?)?;
    m.append(&PredefinedMenuItem::separator(app)?)?;
    m.append(&MenuItem::with_id(app, "quit", "退出 Lumigloss", true, Some("CmdOrCtrl+Q"))?)?;
    Ok(m)
}

fn update_tray_menu(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), build_tray_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    // macOS 菜单栏用单色模板图标；Windows 任务栏用彩色图标（单色黑图标在深色任务栏上看不见）
    let icon = if cfg!(target_os = "macos") {
        tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?
    } else {
        tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?
    };
    TrayIconBuilder::with_id("main")
        .icon(icon)
        .icon_as_template(cfg!(target_os = "macos"))
        .tooltip("Lumigloss 翻译")
        .menu(&build_tray_menu(app)?)
        // Windows 习惯：左键单击打开翻译窗口，右键弹出菜单
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_tray_icon_event(|tray, e| {
            if cfg!(target_os = "macos") {
                return;
            }
            if let tauri::tray::TrayIconEvent::Click { button: tauri::tray::MouseButton::Left, button_state: tauri::tray::MouseButtonState::Up, .. } = e {
                trigger(tray.app_handle(), "show_window");
            }
        })
        .on_menu_event(|app, e| {
            let id = e.id().as_ref();
            match id {
                "settings" => {
                    let app = app.clone();
                    std::thread::spawn(move || show_settings(&app, None));
                }
                "quit" => {
                    shutdown(app);
                    app.exit(0);
                }
                // 从菜单触发截图时，等菜单收起再开始
                "ocr_translate" | "screenshot_copy" | "formula" => {
                    let (app, id) = (app.clone(), id.to_string());
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(250));
                        let a2 = app.clone();
                        let _ = app.run_on_main_thread(move || trigger(&a2, &id));
                    });
                }
                other => trigger(app, other),
            }
        })
        .build(app)?;
    Ok(())
}

// ============================================================================ 命令（供界面调用）
fn services_json(app: &AppHandle) -> Value {
    let st = state(app);
    let enabled: Vec<&str> = st.engine.enabled().iter().map(|s| s.spec.id).collect();
    let collapsed = st.cfg.get("services", "collapsed");
    let downloading: Vec<String> = st.downloads.lock().unwrap().keys().cloned().collect();
    let list: Vec<Value> = st.engine.order().iter().filter_map(|id| st.engine.services.get(id.as_str())).map(|s| {
        let m = &s.spec;
        json!({
            "id": m.id, "name": m.name, "badge": m.badge, "colors": m.colors, "note": m.note, "ram": m.ram,
            "license": m.license, "speed": m.speed, "size": m.size(),
            "installed": models::is_installed(m), "usable": s.installed(), "bundled": models::is_bundled(m),
            "loaded": s.loaded(), "enabled": enabled.contains(&m.id),
            "collapsed": collapsed[m.id].as_bool().unwrap_or(false),
            "downloading": downloading.iter().any(|d| d == m.id),
        })
    }).collect();
    json!(list)
}

/// 设置页「文字识别」里 OCRia-nano-1.5 的状态。
fn ocria_json(app: &AppHandle) -> Value {
    let spec = models::ocria();
    let r = ocria_available(app);
    json!({ "id": spec.id, "ok": r.is_ok(), "reason": r.err(), "size": spec.size(),
            "installed": models::is_installed(&spec),
            "accepted": ocria_license_accepted(app),
            "licenseUrl": models::ocria_license_url(&state(app).cfg.get_str("model", "mirror")),
            "downloading": state(app).downloads.lock().unwrap().contains_key(spec.id),
            "loaded": state(app).ocria.lock().unwrap().is_some() })
}

#[tauri::command]
fn get_state(app: AppHandle) -> Value {
    let st = state(&app);
    json!({
        "config": st.cfg.snapshot(),
        "services": services_json(&app),
        "enabled": st.engine.enabled().iter().map(|s| s.spec.id).collect::<Vec<_>>(),
        "pinned": st.pinned.load(Ordering::SeqCst),
        "hotkeyFailed": *st.hotkey_failed.lock().unwrap(),
        "appPath": platform::app_bundle_path(),
        "appNeedsInstall": platform::app_needs_install(),
        "platform": std::env::consts::OS,
        "osBuild": platform::os_build(),
        "version": env!("CARGO_PKG_VERSION"),
        "dataDir": config::data_dir(),
        "paddle": match paddle_available() { Ok(()) => json!({ "ok": true }), Err(e) => json!({ "ok": false, "reason": e }) },
        "ocria": ocria_json(&app),
        "mfr": mfr_json(&app),
        "modelsDir": config::user_models_dir(),
    })
}

#[tauri::command]
fn translate(app: AppHandle, text: String, src_sel: String, tgt_sel: String, only: Option<String>) -> Value {
    let st = state(&app);
    let text = text.trim().to_string();
    let detected = textproc::detect_lang(&text);
    let src = if src_sel == "auto" { detected.to_string() } else { src_sel };
    let lang = st.cfg.snapshot()["lang"].clone();
    let tgt = engine::resolve_target(
        &src, &tgt_sel, lang["primary"].as_str().unwrap_or("zh-hans"), lang["secondary"].as_str().unwrap_or("en"));
    let collapsed = st.cfg.get("services", "collapsed");
    let mut jobs = Vec::new();
    for s in st.engine.enabled() {
        let id = s.spec.id;
        let skip = match &only {
            Some(o) => o != id,
            None => collapsed[id].as_bool().unwrap_or(false), // 折叠的模型不翻译，展开时再翻（省 CPU）
        };
        if skip {
            continue;
        }
        if text.is_empty() {
            s.cancel();
            continue;
        }
        let (job, immediate) = s.translate(&text, &src, &tgt);
        jobs.push(json!({ "sid": id, "job": job, "immediate": immediate, "loading": !s.loaded() }));
    }
    json!({ "detected": detected, "src": src, "tgt": tgt, "jobs": jobs })
}

#[tauri::command]
fn cancel_all(app: AppHandle) {
    state(&app).engine.cancel_all();
}

#[tauri::command]
fn set_pinned(app: AppHandle, pinned: bool) {
    state(&app).pinned.store(pinned, Ordering::SeqCst);
}

#[tauri::command]
fn hide_translate(app: AppHandle) {
    hide_translate_window(&app);
}

/// 界面根据内容计算出需要的高度，这里负责限制在屏幕内并保持顶部位置。
/// 只改高度：宽度用物理像素原样保留，避免逻辑像素取整让宽度来回 ±1px、文字反复重排。
#[tauri::command]
fn fit_height(app: AppHandle, height: f64) -> f64 {
    let Some(w) = app.get_webview_window(TRANSLATE) else { return height };
    let scale = w.scale_factor().unwrap_or(1.0);
    let Ok(size) = w.inner_size() else { return height };
    let mut h = height.max(160.0);
    let u = unit(scale);
    // 窗口所在的屏幕（按窗口自身的坐标判断，扩展屏、缩放比例不同的屏都适用）
    if let Some([x, y, ww, _]) = window_rect(&w) {
        if let Some(d) = platform::display_at(&display_list(&app), x + ww / 2.0, y + 10.0 * u) {
            let [_, wy, _, wh] = d.work;
            h = h.min((wh * 0.85).max(240.0 * u) / u);
            if y + h * u > wy + wh - 8.0 * u {
                let ny = (wy + wh - 8.0 * u - h * u).max(wy + 8.0 * u);
                let _ = move_window(&w, x, ny);
            }
        }
    }
    let ph = (h * scale).round() as u32;
    if size.height.abs_diff(ph) > 1 {
        let _ = w.set_size(PhysicalSize::new(size.width, ph));
    }
    ph as f64 / scale // 实际高度（逻辑像素），界面据此决定结果区是否需要滚动
}

/// 从翻译窗口打开设置：翻译窗口随之收起（置顶时保留）。
/// 必须是 async 命令：Windows 上在同步命令里新建 WebView2 窗口会和 IPC 互相等待，整个程序卡死。
#[tauri::command]
async fn open_settings(app: AppHandle, page: Option<String>) {
    if !state(&app).pinned.load(Ordering::SeqCst) {
        hide_translate_window(&app);
    }
    show_settings(&app, page.as_deref());
}

#[tauri::command]
fn process_preview(app: AppHandle, text: String) -> String {
    textproc::process(&text, state(&app).cfg.textproc())
}

#[tauri::command]
fn set_config(app: AppHandle, section: String, key: String, value: Value) -> Value {
    let st = state(&app);
    st.cfg.set(&section, &key, value.clone());
    match (section.as_str(), key.as_str()) {
        ("hotkeys", _) => register_hotkeys(&app),
        ("services", "enabled") | ("services", "order") => {
            st.engine.unload_disabled();
            if st.cfg.get_bool("model", "preload") {
                st.engine.preload();
            }
            let _ = app.emit_to(TRANSLATE, "services-changed", services_json(&app));
        }
        ("general", "autostart") => set_autostart(value.as_bool().unwrap_or(false)),
        ("ui", "theme") => apply_theme(&app),
        ("ocr", "engine") => {
            // 只保留选中的那个模型在内存里
            if value.as_str() != Some("paddle") {
                *st.paddle.lock().unwrap() = None;
            }
            if value.as_str() != Some("ocria") {
                *st.ocria.lock().unwrap() = None;
            }
            preload_ocr(&app);
        }
        _ => {}
    }
    let _ = app.emit("config-changed", st.cfg.snapshot());
    get_state(app)
}

#[tauri::command]
fn pause_hotkeys(app: AppHandle, paused: bool) {
    let st = state(&app);
    st.hotkeys_paused.store(paused, Ordering::SeqCst);
    if paused {
        let _ = app.global_shortcut().unregister_all();
    } else {
        register_hotkeys(&app);
    }
}

#[tauri::command]
fn check_hotkey(hotkey: String) -> bool {
    parse_shortcut(&hotkey).is_some()
}

#[tauri::command]
fn model_action(app: AppHandle, id: String, action: String) -> Value {
    let st = state(&app);
    let Some(spec) = models::get(&id) else { return get_state(app) };
    let is_ocria = id == models::OCRIA_ID;
    match action.as_str() {
        // OCRia-nano：用户在设置里阅读许可证要点并勾选同意后才能下载（同意的版本记在配置里）
        "accept_license" if is_ocria => {
            st.cfg.set("ocr", "ocria_license", json!(models::OCRIA_LICENSE_VERSION));
        }
        "download" if is_ocria && !ocria_license_accepted(&app) => {
            log::warn!("OCRia-nano download refused: license not accepted");
        }
        "download" => {
            let mut dl = st.downloads.lock().unwrap();
            if !dl.contains_key(&id) {
                let app2 = app.clone();
                let d = models::download(spec, st.cfg.get_str("model", "mirror"), move |p| {
                    if p.finished {
                        let st = state(&app2);
                        st.downloads.lock().unwrap().remove(&p.id);
                        if p.ok {
                            if let Some(s) = st.engine.services.get(p.id.as_str()) {
                                s.preload();
                            }
                            let _ = app2.emit_to(TRANSLATE, "services-changed", services_json(&app2));
                        }
                    }
                    let _ = app2.emit_to(SETTINGS, "download", p);
                });
                dl.insert(id, d);
            }
        }
        "cancel" => {
            if let Some(d) = st.downloads.lock().unwrap().remove(&id) {
                d.cancel();
            }
        }
        "delete" => {
            if let Some(s) = st.engine.services.get(id.as_str()) {
                s.unload();
            }
            if is_ocria {
                *st.ocria.lock().unwrap() = None;
                // 正在使用 OCRia-nano 时删除：改回默认引擎
                if st.cfg.get_str("ocr", "engine") == "ocria" {
                    let default = config::defaults()["ocr"]["engine"].clone();
                    st.cfg.set("ocr", "engine", default);
                    preload_ocr(&app);
                }
            }
            models::remove(&spec);
        }
        _ => {}
    }
    get_state(app)
}

/// 页面里的报错写进 lumigloss.log。
#[tauri::command]
fn js_log(window: tauri::WebviewWindow, msg: String) {
    log::warn!("[{}] {msg}", window.label());
}

#[tauri::command]
fn permissions() -> platform::Permissions {
    platform::permissions()
}

#[tauri::command]
fn request_permission(kind: String) {
    platform::request_permission(&kind);
}

// ---------------------------------------------------------------------------- 权限引导浮窗（macOS，交互参考 Orca，MIT）
// 点「允许」：先走系统的授权请求，再打开对应的隐私设置页，并在系统设置窗口右下角放一个小浮窗，
// 说明怎样手动添加：macOS 27 起新应用不会自动出现在列表里，拖入也不被接受，要点列表下方的「＋」选择 Lumigloss.app。
// 浮窗里可以一键复制 Lumigloss.app 的路径（在选择窗口里按 ⌘⇧G 粘贴）。
// 浮窗跟随系统设置窗口移动，系统设置被挡住时隐藏；授权成功或系统设置关闭后自动收起。

/// 当前这一轮助手的编号：开新一轮或关闭时加一，旧的跟随线程看到编号变了就退出。
static PERMDRAG_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
const PERMDRAG_W: f64 = 372.0;
const PERMDRAG_H: f64 = 214.0;

fn perm_granted(kind: &str) -> bool {
    let p = platform::permissions();
    if kind == "accessibility" { p.accessibility } else { p.screen }
}

#[tauri::command]
fn perm_allow(app: AppHandle, kind: String) {
    platform::request_permission(&kind);
    if cfg!(target_os = "macos") && !perm_granted(&kind) {
        show_perm_assistant(&app, &kind);
    }
}

fn show_perm_assistant(app: &AppHandle, kind: &str) {
    let gen = PERMDRAG_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    if let Some(w) = app.get_webview_window(PERMDRAG) {
        let _ = w.hide();
        let _ = app.emit_to(PERMDRAG, "perm-kind", kind);
    } else {
        let url = format!("permdrag.html?kind={kind}");
        let built = WebviewWindowBuilder::new(app, PERMDRAG, WebviewUrl::App(url.into()))
            .title("添加 Lumigloss")
            .inner_size(PERMDRAG_W, PERMDRAG_H)
            .resizable(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .visible_on_all_workspaces(true)
            .focused(false)
            .visible(false)
            .build();
        if let Err(e) = built {
            return log::warn!("permission assistant window: {e}");
        }
    }
    let app = app.clone();
    let kind = kind.to_string();
    std::thread::spawn(move || {
        let t0 = std::time::Instant::now();
        let mut seen = false;
        while PERMDRAG_GEN.load(Ordering::SeqCst) == gen && t0.elapsed() < Duration::from_secs(15 * 60) {
            std::thread::sleep(Duration::from_millis(350));
            let Some(w) = app.get_webview_window(PERMDRAG) else { return };
            if perm_granted(&kind) {
                log::info!("permission {kind} granted");
                let _ = app.emit_to(SETTINGS, "permissions-changed", ());
                break;
            }
            match platform::settings_window_frame() {
                Some((f, visible)) => {
                    seen = true;
                    if visible {
                        // 放在系统设置窗口的右下角（与 Orca 相同：距右边、底边各 18 点）
                        let _ = move_window(&w, f[0] + f[2] - PERMDRAG_W - 18.0, f[1] + f[3] - PERMDRAG_H - 18.0);
                        if !w.is_visible().unwrap_or(false) {
                            let _ = w.show();
                        }
                    } else if w.is_visible().unwrap_or(false) {
                        let _ = w.hide();
                    }
                }
                // 系统设置已经关掉：这一轮结束
                None if seen => break,
                // 系统设置还没打开（或者在别的桌面）：等它出现
                None => {}
            }
        }
        if PERMDRAG_GEN.load(Ordering::SeqCst) == gen {
            close_perm_assistant(&app);
        }
    });
}

fn close_perm_assistant(app: &AppHandle) {
    PERMDRAG_GEN.fetch_add(1, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window(PERMDRAG) {
        let _ = w.close();
    }
}

#[tauri::command]
fn perm_drag_close(app: AppHandle) {
    close_perm_assistant(&app);
}

/// 引导浮窗里的「复制路径」：把 Lumigloss.app 的路径写入剪贴板，返回路径（失败时返回 None）。
#[tauri::command]
fn perm_copy_path() -> Option<String> {
    let p = platform::app_bundle_path()?.to_string_lossy().to_string();
    platform::set_clipboard_text(&p).then_some(p)
}

/// 屏幕录制授权后，macOS 要求重新打开应用才生效。
#[tauri::command]
fn relaunch(app: AppHandle) {
    log::info!("relaunch requested");
    app.restart();
}

/// 用系统默认程序打开设置页里的链接或目录。只接受固定的几个名字，页面不能让它打开任意路径或网址。
#[tauri::command]
fn open_link(app: AppHandle, which: String) {
    let target = match which.as_str() {
        "ocria_license" => models::ocria_license_url(&state(&app).cfg.get_str("model", "mirror")),
        "data_dir" => config::data_dir().display().to_string(),
        "models_dir" => config::user_models_dir().display().to_string(),
        // 随安装包附带的许可证（LICENSE、THIRD_PARTY_NOTICES.md、licenses/）
        "licenses" => config::resource_dir().join("licenses").display().to_string(),
        _ => return,
    };
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("/usr/bin/open").arg(target).status();
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(target).spawn();
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = std::process::Command::new("xdg-open").arg(target).spawn();
}

// ============================================================================ 日志
/// 极简文件日志：写到配置目录下的 lumigloss.log（每次启动覆盖），便于排查问题。
struct FileLog(Mutex<std::fs::File>);

impl log::Log for FileLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Info
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            use std::io::Write;
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let _ = writeln!(self.0.lock().unwrap(), "{t:.3} {} {}: {}", r.level(), r.target(), r.args());
        }
    }
    fn flush(&self) {}
}

fn init_log() {
    if let Ok(f) = std::fs::File::create(config::data_dir().join("lumigloss.log")) {
        if log::set_logger(Box::leak(Box::new(FileLog(Mutex::new(f))))).is_ok() {
            log::set_max_level(log::LevelFilter::Info);
        }
    }
}

/// 退出前同步清理：取消下载、结束 llama-server 等所有子进程（可重复调用）。
fn shutdown(app: &AppHandle) {
    let st = state(app);
    for (_, d) in st.downloads.lock().unwrap().drain() {
        d.cancel();
    }
    procs::kill_all();
    st.engine.shutdown();
    let _ = std::fs::remove_file(config::data_dir().join("llama-server.pid"));
}

// ============================================================================ 入口
pub fn run() {
    #[cfg(windows)]
    if !platform::single_instance() {
        return; // 已经在运行（托盘里），不重复启动
    }
    init_log();
    procs::install_handlers();
    // 上次异常退出残留的 llama-server
    procs::cleanup_stale(&config::data_dir().join("llama-server.pid"), "llama-server");
    let cfg = Arc::new(Config::load());
    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, sc, ev| {
                    if ev.state() == ShortcutState::Pressed {
                        on_hotkey(app, sc);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            get_state, translate, cancel_all, set_pinned, hide_translate, fit_height, open_settings, process_preview,
            set_config, pause_hotkeys, check_hotkey, model_action, permissions, request_permission, open_link,
            perm_allow, perm_copy_path, perm_drag_close, relaunch,
            capture_info, capture_image, capture_show, capture_done, capture_claim, capture_fail, capture_lock, capture_pending, js_log
        ])
        .setup(move |app| {
            if let Ok(res) = app.path().resource_dir() {
                config::set_resource_dir(res.join("resources"));
            }
            let handle = app.handle().clone();
            let emit: engine::Emit = Arc::new(move |ev: Event| {
                let _ = handle.emit_to(TRANSLATE, "engine", ev);
            });
            let engine = Arc::new(Engine::new(cfg.clone(), emit));
            app.manage(AppState {
                cfg: cfg.clone(),
                engine: engine.clone(),
                pinned: AtomicBool::new(false),
                capturing: AtomicBool::new(false),
                hotkeys_paused: AtomicBool::new(false),
                hotkey_failed: Mutex::new(Vec::new()),
                downloads: Mutex::new(HashMap::new()),
                shown_at: Mutex::new(std::time::Instant::now()),
                capture: Arc::new((Mutex::new(CaptureSlot::default()), Condvar::new())),
                paddle: Mutex::new(None),
                overlays: Mutex::new(Vec::new()),
                ocria: Mutex::new(None),
                mfr: Mutex::new(None),
            });
            // 菜单栏应用：不在程序坞显示图标
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            build_windows(app.handle())?;
            build_tray(app.handle())?;
            register_hotkeys(app.handle());
            if cfg.get_bool("model", "preload") {
                engine.preload();
            }
            spawn_click_outside_watcher(app.handle().clone());
            // 空闲释放内存
            let e2 = engine.clone();
            let h2 = app.handle().clone();
            // Windows：启动时就建好截图遮罩窗口，按下截图快捷键时直接复用
            if persist_overlays() {
                let ds = display_list(app.handle());
                log::info!("startup: {} display(s), building overlay windows", ds.len());
                ensure_overlays(app.handle(), &ds);
            }
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(30));
                e2.idle_check();
            });
            // PP-OCRv5 启动时就加载并常驻（约 60–100 MB），截图翻译不用等模型
            // 开机自启开着时刷新启动项里的程序路径（例如从免安装版换成安装版后，路径变了）
            if cfg.get_bool("general", "autostart") {
                set_autostart(true);
            }
            preload_ocr(&h2);
            // 首次运行：macOS 打开设置引导授权（权限页顶部会提示下载翻译模型）；Windows 不需要授权，打开翻译窗口提示用法
            let first_run = cfg.get_bool("general", "first_run");
            if first_run {
                cfg.set("general", "first_run", json!(false));
                if cfg!(target_os = "macos") {
                    show_settings(app.handle(), Some("permissions"));
                } else {
                    show_translate(app.handle(), Some("center"));
                }
            }
            // 还没有任何可用的翻译模型（安装包不内置翻译模型权重）：打开「设置 → 模型」提示下载。每次启动都检查，下载好之后就不再出现。
            // macOS 首次运行时先留在权限页（授权更要紧），那里有下载提示
            if !engine.enabled().iter().any(|s| s.installed()) && !(first_run && cfg!(target_os = "macos")) {
                log::info!("startup: no translation model installed, opening model settings");
                show_settings(app.handle(), Some("model"));
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build Lumigloss")
        .run(|app, ev| {
            match ev {
                tauri::RunEvent::ExitRequested { api, code, .. } => {
                    // 关闭所有窗口时保持在菜单栏运行；只有「退出」才真正退出
                    if code.is_none() {
                        api.prevent_exit();
                    } else {
                        shutdown(app);
                    }
                }
                // ⌘Q、注销 / 关机等所有退出路径最后都会到这里
                tauri::RunEvent::Exit => shutdown(app),
                _ => {}
            }
        });
}
