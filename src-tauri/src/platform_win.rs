//! Windows 实现（与 macOS 版功能对应）。
//!
//! - 坐标：全局「物理像素」（Tauri / tao 把进程设为 Per-Monitor-V2 DPI 感知，GetCursorPos、
//!   GetMonitorInfo、窗口位置都是物理像素，跨不同缩放比例的显示器也是同一套坐标）。
//! - 取词：先用 UI Automation 直接读取选中文字（不碰剪贴板）；读不到时等快捷键松开、模拟 Ctrl+C，
//!   再把剪贴板原样恢复（所有可复制的格式，不只是文字）。
//! - 截图：GDI BitBlt，快速压缩成 PNG 交给遮罩页面（几 MB，比几十 MB 的原始像素过 IPC 快得多）。
//! - 文字识别：只用 PP-OCRv5（见 ppocr.rs）。
//! - 剪贴板图片：CF_DIB + "PNG" 两种格式（Office、聊天软件、浏览器都能粘贴）。

use super::*;
use std::ffi::c_void;
use std::time::{Duration, Instant};

use image::RgbaImage;
use windows::core::BOOL;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC, GetMonitorInfoW,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC, HMONITOR,
    MONITORINFO, SRCCOPY,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowLongW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, GWL_EXSTYLE, WS_EX_TRANSPARENT,
};

const CF_UNICODETEXT: u32 = 13;
const CF_DIB: u32 = 8;

fn key_down(vk: i32) -> bool {
    unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
}

/// 鼠标左 / 右键是否按下。
pub fn mouse_down() -> bool {
    key_down(0x01) || key_down(0x02)
}

pub fn cursor_point() -> Option<(f64, f64)> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p).ok()? };
    Some((p.x as f64, p.y as f64))
}

// ---------------------------------------------------------------------------- 显示器
pub fn displays() -> Vec<Display> {
    unsafe extern "system" fn cb(hm: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
        let v = &mut *(lp.0 as *mut Vec<HMONITOR>);
        v.push(hm);
        BOOL(1)
    }
    let mut hs: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut hs as *mut _ as isize));
    }
    hs.iter()
        .enumerate()
        .filter_map(|(i, &hm)| unsafe {
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(hm, &mut mi).as_bool() {
                return None;
            }
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let (r, w) = (mi.rcMonitor, mi.rcWork);
            Some(Display {
                id: i as u32,
                x: r.left as f64,
                y: r.top as f64,
                w: (r.right - r.left) as f64,
                h: (r.bottom - r.top) as f64,
                work: [w.left as f64, w.top as f64, (w.right - w.left) as f64, (w.bottom - w.top) as f64],
                scale: (dx.max(96) as f64) / 96.0,
                main: mi.dwFlags & 1 != 0, // MONITORINFOF_PRIMARY
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------- 截屏
pub fn grab_screen(d: &Display) -> anyhow::Result<Shot> {
    let (x, y, w, h) = (d.x as i32, d.y as i32, d.w as i32, d.h as i32);
    if w <= 0 || h <= 0 {
        anyhow::bail!("显示器尺寸无效");
    }
    let mut out: Vec<u8> = Vec::new();
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(screen), &bi, DIB_RGB_COLORS, &mut bits, None, 0);
        let result = match bmp {
            Ok(bmp) => {
                let old = SelectObject(mem, bmp.into());
                // 不加 CAPTUREBLT：DWM 合成桌面下分层窗口本来就会被截到，CAPTUREBLT 反而让截屏慢很多、鼠标闪烁
                let r = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY);
                if r.is_ok() && !bits.is_null() {
                    let px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                    // BGRA → RGBA，GDI 不填 alpha：统一设为不透明
                    out.reserve_exact(px.len());
                    for c in px.chunks_exact(4) {
                        out.extend_from_slice(&[c[2], c[1], c[0], 255]);
                    }
                }
                SelectObject(mem, old);
                let _ = DeleteObject(bmp.into());
                r.map_err(anyhow::Error::from)
            }
            Err(e) => Err(e.into()),
        };
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        result?;
    }
    let img = RgbaImage::from_raw(w as u32, h as u32, out).ok_or_else(|| anyhow::anyhow!("截屏数据不完整"))?;
    Ok(Shot { png: encode_png(&img)?, width: d.w / d.scale, height: d.h / d.scale, windows: window_rects(d) })
}

/// 这块显示器上可见的顶层窗口（从前到后），相对显示器左上角、CSS 像素。用于「单击选中窗口」。
fn window_rects(d: &Display) -> Vec<[f64; 4]> {
    unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
        let v = &mut *(lp.0 as *mut Vec<HWND>);
        v.push(h);
        BOOL(1)
    }
    let mut hs: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut hs as *mut _ as isize));
    }
    let me = std::process::id();
    let mut out = Vec::new();
    for h in hs {
        unsafe {
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
                continue;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == me {
                continue;
            }
            if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 {
                continue; // 鼠标穿透的悬浮层
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
            if cloaked != 0 {
                continue; // 其它虚拟桌面上的 / 挂起的 UWP 窗口
            }
            let mut cls = [0u16; 64];
            let n = GetClassNameW(h, &mut cls) as usize;
            let cls = String::from_utf16_lossy(&cls[..n]);
            if cls == "Progman" || cls == "WorkerW" {
                continue; // 桌面
            }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut c_void, std::mem::size_of::<RECT>() as u32).is_err() {
                continue;
            }
            // 与显示器求交，换成相对坐标（CSS 像素）
            let x0 = (r.left as f64).max(d.x);
            let y0 = (r.top as f64).max(d.y);
            let x1 = (r.right as f64).min(d.x + d.w);
            let y1 = (r.bottom as f64).min(d.y + d.h);
            if x1 - x0 < 8.0 || y1 - y0 < 8.0 {
                continue;
            }
            let s = d.scale;
            out.push([(x0 - d.x) / s, (y0 - d.y) / s, (x1 - x0) / s, (y1 - y0) / s]);
        }
    }
    out
}

// ---------------------------------------------------------------------------- 剪贴板
fn open_clipboard() -> bool {
    // 别的程序可能正占用剪贴板：重试一会儿
    for _ in 0..25 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    false
}

struct ClipGuard;
impl Drop for ClipGuard {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

unsafe fn put_clip(fmt: u32, data: &[u8]) -> anyhow::Result<()> {
    let h = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1))?;
    let p = GlobalLock(h) as *mut u8;
    if p.is_null() {
        anyhow::bail!("GlobalLock 失败");
    }
    std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
    let _ = GlobalUnlock(h);
    SetClipboardData(fmt, Some(HANDLE(h.0)))?;
    Ok(())
}

unsafe fn get_clip(fmt: u32) -> Option<Vec<u8>> {
    let h = GetClipboardData(fmt).ok()?;
    let g = HGLOBAL(h.0);
    let size = GlobalSize(g);
    if size == 0 || size > 256 << 20 {
        return None;
    }
    let p = GlobalLock(g) as *const u8;
    if p.is_null() {
        return None;
    }
    let v = std::slice::from_raw_parts(p, size).to_vec();
    let _ = GlobalUnlock(g);
    Some(v)
}

fn png_format() -> u32 {
    unsafe { RegisterClipboardFormatW(windows::core::w!("PNG")) }
}

/// 截图写入剪贴板：CF_DIB（所有程序都认）+ PNG（保留无损原图，Office、浏览器、聊天软件优先用它）。
pub fn set_clipboard_image(img: &RgbaImage) -> anyhow::Result<()> {
    let (w, h) = img.dimensions();
    let mut dib = Vec::with_capacity(40 + (w * h * 4) as usize);
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(w as i32).to_le_bytes());
    dib.extend_from_slice(&(h as i32).to_le_bytes()); // 正数 = 自下而上（兼容性最好）
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&(w * h * 4).to_le_bytes());
    dib.extend_from_slice(&[0u8; 16]);
    for row in (0..h).rev() {
        for x in 0..w {
            let p = img.get_pixel(x, row).0;
            dib.extend_from_slice(&[p[2], p[1], p[0], 255]);
        }
    }
    let png = encode_png(img)?;
    if !open_clipboard() {
        anyhow::bail!("剪贴板被其它程序占用");
    }
    let _g = ClipGuard;
    unsafe {
        EmptyClipboard()?;
        put_clip(CF_DIB, &dib)?;
        put_clip(png_format(), &png)?;
    }
    Ok(())
}

/// 剪贴板快照：保存所有基于内存块的格式（文字、HTML、RTF、图片、文件列表……），取词后原样恢复。
struct ClipSnapshot(Vec<(u32, Vec<u8>)>);

fn is_handle_format(f: u32) -> bool {
    // GDI 句柄类格式不能按内存复制（位图会由 CF_DIB 自动合成）
    matches!(f, 2 | 3 | 9 | 14 | 0x80 | 0x82 | 0x83 | 0x8E) || (0x200..=0x3FF).contains(&f)
}

fn snapshot_clipboard() -> Option<ClipSnapshot> {
    if !open_clipboard() {
        return None;
    }
    let _g = ClipGuard;
    let mut v = Vec::new();
    let mut f = 0u32;
    let mut total = 0usize;
    loop {
        f = unsafe { EnumClipboardFormats(f) };
        if f == 0 {
            break;
        }
        if is_handle_format(f) {
            continue;
        }
        if let Some(data) = unsafe { get_clip(f) } {
            total += data.len();
            if total > 256 << 20 {
                break;
            }
            v.push((f, data));
        }
    }
    Some(ClipSnapshot(v))
}

fn restore_clipboard(s: ClipSnapshot) {
    if !open_clipboard() {
        return;
    }
    let _g = ClipGuard;
    unsafe {
        let _ = EmptyClipboard();
        for (f, data) in &s.0 {
            let _ = put_clip(*f, data);
        }
    }
}

fn read_clipboard_text() -> Option<String> {
    if !open_clipboard() {
        return None;
    }
    let _g = ClipGuard;
    let data = unsafe { get_clip(CF_UNICODETEXT)? };
    let u16s: Vec<u16> = data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    Some(String::from_utf16_lossy(&u16s))
}

// ---------------------------------------------------------------------------- 取词
fn kb(vk: u16, up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if matches!(vk, 0x5B | 0x5C | 0xA3 | 0xA5) {
        flags |= KEYEVENTF_EXTENDEDKEY; // 左右 Win、右 Ctrl、右 Alt
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    }
}

/// 把窗口切到前台。不用 Tauri 的 set_focus：它在 SetForegroundWindow 被拒绝时会模拟按一下 Alt 来「抢」前台，
/// 如果此时快捷键还按着（尤其是罗技等鼠标按键映射的 Ctrl+A，按住鼠标键期间 Ctrl 一直是按下状态），
/// 就会变成 Ctrl+Alt+A 之类的组合，触发别的程序的截图 / 裁剪（屏幕变灰），单独的 Alt 还会激活 WPS / Office 的功能区按键提示。
/// 这里改用 AttachThreadInput：临时把输入状态挂到当前前台窗口的线程上，就有权限切换前台，不产生任何按键。
pub fn focus_window(hwnd: *mut c_void) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    let h = HWND(hwnd);
    unsafe {
        let fg = GetForegroundWindow();
        if fg == h || SetForegroundWindow(h).as_bool() {
            return;
        }
        let me = GetCurrentThreadId();
        let other = GetWindowThreadProcessId(fg, None);
        let attached = other != 0 && other != me && AttachThreadInput(me, other, true).as_bool();
        let _ = BringWindowToTop(h);
        let ok = SetForegroundWindow(h).as_bool();
        if attached {
            let _ = AttachThreadInput(me, other, false);
        }
        if !ok {
            log::info!("SetForegroundWindow refused");
        }
    }
}

/// 除鼠标键以外，按着的键（快捷键刚触发时，手往往还没松开；鼠标按键映射的快捷键会在按住鼠标键期间一直按着）。
fn keys_down() -> Vec<u16> {
    (0x08u16..=0xFE)
        .filter(|&vk| !matches!(vk, 0x01 | 0x02 | 0x04 | 0x05 | 0x06 | 0x10 | 0x11 | 0x12))
        .filter(|&vk| key_down(vk as i32))
        .collect()
}

/// 模拟 Ctrl+C。先等所有键松开（最多 1 秒），避免和还按着的 Alt / Shift / 字母键组合成别的快捷键；
/// 超时仍按着的键（例如一直按住鼠标侧键）在按下 Ctrl 之后先抬起——先按 Ctrl 能防止单独抬起 Alt 激活菜单栏、
/// 抬起 Win 弹出开始菜单；快捷键里的字母键也一起抬起，否则目标程序收到的是 Ctrl+A+C。
fn send_copy() {
    let t0 = Instant::now();
    let mut held = keys_down();
    while !held.is_empty() && t0.elapsed() < Duration::from_millis(1000) {
        std::thread::sleep(Duration::from_millis(10));
        held = keys_down();
    }
    if !held.is_empty() {
        log::info!("keys still held after {:?}: {held:x?}", t0.elapsed());
    }
    let mut seq = vec![kb(0x11, false)]; // Ctrl 按下
    for vk in held.into_iter().filter(|&vk| !matches!(vk, 0xA2 | 0xA3)) {
        seq.push(kb(vk, true));
    }
    seq.extend([kb(0x43, false), kb(0x43, true), kb(0x11, true)]); // C 按下、抬起，Ctrl 抬起
    unsafe {
        SendInput(&seq, std::mem::size_of::<INPUT>() as i32);
    }
}

fn selected_text_clipboard() -> Option<String> {
    let snap = snapshot_clipboard();
    let seq0 = unsafe { GetClipboardSequenceNumber() };
    send_copy();
    // 等目标程序写入剪贴板（浏览器、Office 通常 20–100 毫秒）
    let t0 = Instant::now();
    let mut changed = false;
    while t0.elapsed() < Duration::from_millis(1200) { // WPS 复制大段文字时偶尔要 0.5 秒以上
        if unsafe { GetClipboardSequenceNumber() } != seq0 && unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) }.is_ok() {
            changed = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    if !changed {
        log::info!("Ctrl+C: clipboard unchanged (no selection?)");
        return None;
    }
    std::thread::sleep(Duration::from_millis(15)); // 让程序写完其余格式
    let text = read_clipboard_text();
    if let Some(s) = snap {
        restore_clipboard(s);
    }
    text
}

/// UI Automation：读取焦点控件里的选中文字（浏览器、Office、记事本、大多数现代程序都支持）。
fn selected_text_uia() -> Option<String> {
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
    use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, IUIAutomationTextPattern, UIA_TextPatternId};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let ua: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let el = ua.GetFocusedElement().ok()?;
        let pat: IUIAutomationTextPattern = el.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let ranges = pat.GetSelection().ok()?;
        let mut out = String::new();
        for i in 0..ranges.Length().ok()? {
            let r = ranges.GetElement(i).ok()?;
            let s = r.GetText(-1).ok()?.to_string();
            if !out.is_empty() && !s.is_empty() {
                out.push('\n');
            }
            out.push_str(&s);
        }
        Some(out)
    }
}

pub fn selected_text() -> Option<String> {
    let t0 = Instant::now();
    // UI Automation 放到单独线程并限时：个别程序响应很慢甚至卡住，不能拖住取词
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(selected_text_uia());
    });
    match rx.recv_timeout(Duration::from_millis(350)) {
        Ok(Some(s)) if !s.trim().is_empty() => {
            log::info!("selection via UI Automation in {:?}: {} chars", t0.elapsed(), s.chars().count());
            return Some(s);
        }
        Ok(_) => log::info!("UI Automation: no selection ({:?})", t0.elapsed()),
        Err(_) => log::info!("UI Automation timed out"),
    }
    let r = selected_text_clipboard();
    log::info!("selection via Ctrl+C in {:?}: {:?} chars", t0.elapsed(), r.as_ref().map(|s| s.chars().count()));
    r.filter(|s| !s.trim().is_empty())
}

// ---------------------------------------------------------------------------- 文字识别
/// Windows 只用 PP-OCRv5（不提供系统 OCR）。
pub fn ocr_system(_img: &RgbaImage) -> anyhow::Result<Vec<OcrLine>> {
    anyhow::bail!("Windows 版只使用 PP-OCRv5")
}

pub fn ocr_vision(_path: &Path) -> anyhow::Result<Vec<OcrLine>> {
    anyhow::bail!("ocr_vision is macOS only")
}

// ---------------------------------------------------------------------------- 其它
pub fn set_clipboard_png(png: &[u8]) -> anyhow::Result<()> {
    set_clipboard_image(&image::load_from_memory(png)?.to_rgba8())
}

pub fn raise_overlay(_ns_window: *mut c_void, _frame: [f64; 4]) {}

pub fn permissions() -> Permissions {
    Permissions { accessibility: true, screen: true }
}
pub fn request_permission(_kind: &str) {}
pub fn open_settings_pane(_anchor: &str) {}
pub fn app_bundle_path() -> Option<std::path::PathBuf> {
    None
}
pub fn app_needs_install() -> bool {
    false
}
pub fn set_clipboard_text(_s: &str) -> bool {
    false // 只有 macOS 的权限引导用到
}
pub fn settings_window_frame() -> Option<([f64; 4], bool)> {
    None
}

/// Windows 版本号（build）。用于判断是否支持 Windows 11 的圆角、Mica 等。
pub fn os_build() -> u32 {
    #[repr(C)]
    struct OsVersionInfoW {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        csd: [u16; 128],
    }
    #[link(name = "ntdll")]
    extern "system" {
        fn RtlGetVersion(info: *mut OsVersionInfoW) -> i32;
    }
    let mut v = OsVersionInfoW { size: std::mem::size_of::<OsVersionInfoW>() as u32, major: 0, minor: 0, build: 0, platform: 0, csd: [0; 128] };
    unsafe { RtlGetVersion(&mut v) };
    v.build
}

/// 性能核的物理核心数（混合架构的 Intel 处理器只算 P 核）。CTranslate2 / ONNX Runtime 用超线程或能效核反而更慢。
pub fn perf_cores() -> Option<usize> {
    use windows::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX};
    unsafe {
        let mut len = 0u32;
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len);
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        GetLogicalProcessorInformationEx(RelationProcessorCore, Some(buf.as_mut_ptr() as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX), &mut len).ok()?;
        let mut classes = Vec::new();
        let mut off = 0usize;
        while off < len as usize {
            let p = buf.as_ptr().add(off) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX;
            let size = (*p).Size as usize;
            if size == 0 {
                break;
            }
            classes.push((*p).Anonymous.Processor.EfficiencyClass);
            off += size;
        }
        let top = *classes.iter().max()?;
        Some(classes.iter().filter(|&&c| c == top).count())
    }
}

/// 给只认「窄字符」路径的 C++ 库（官方 ctranslate2.dll 用 std::ifstream 按系统 ANSI 代码页打开文件）用的路径：
/// 优先用 8.3 短路径（纯 ASCII）；没有短路径时转成 ANSI 代码页（中文系统为 GBK）。
/// 这样程序放在「C:\Users\张三\桌面」这类含中文的目录里也能加载模型。
pub fn narrow_path(p: &Path) -> Vec<u8> {
    use windows::Win32::Globalization::{WideCharToMultiByte, CP_ACP};
    use windows::Win32::Storage::FileSystem::GetShortPathNameW;
    let s = p.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
    if s.is_ascii() {
        return s.into_bytes();
    }
    let wide: Vec<u16> = s.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let mut buf = vec![0u16; 1024];
        let n = GetShortPathNameW(windows::core::PCWSTR(wide.as_ptr()), Some(&mut buf)) as usize;
        if n > 0 && n < buf.len() {
            let short = String::from_utf16_lossy(&buf[..n]);
            if short.is_ascii() {
                return short.into_bytes();
            }
        }
        let src = &wide[..wide.len() - 1];
        let n = WideCharToMultiByte(CP_ACP, 0, src, None, windows::core::PCSTR::null(), None);
        if n > 0 {
            let mut out = vec![0u8; n as usize];
            WideCharToMultiByte(CP_ACP, 0, src, Some(&mut out), windows::core::PCSTR::null(), None);
            return out;
        }
    }
    s.into_bytes()
}

/// 截图保存：Windows 版不弹对话框，直接存进「图片\\屏幕截图」（与 Win+PrtSc 相同的位置），存好后在资源管理器里选中它。
/// 系统「另存为」对话框（与 macOS 一致）：默认文件名同系统截屏，默认位置为上次保存的文件夹；取消返回 None。
/// 必须在主线程（STA）上调用。
pub fn save_dialog(dir: &Path, name: &str) -> Option<std::path::PathBuf> {
    use windows::core::{w, HSTRING};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FileSaveDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName, FOS_FORCEFILESYSTEM,
        FOS_OVERWRITEPROMPT, SIGDN_FILESYSPATH,
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); // 主线程上 Tauri 已初始化过，重复调用无害
        let dlg: IFileSaveDialog = match CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER) {
            Ok(d) => d,
            Err(e) => {
                // 极少数精简系统没有通用对话框：直接存到默认位置
                log::warn!("save dialog unavailable ({e}), saving to {}", dir.display());
                return Some(dir.join(name));
            }
        };
        let types = [COMDLG_FILTERSPEC { pszName: w!("PNG 图片"), pszSpec: w!("*.png") }];
        let _ = dlg.SetFileTypes(&types);
        let _ = dlg.SetDefaultExtension(w!("png"));
        let _ = dlg.SetTitle(w!("保存截图"));
        let _ = dlg.SetFileName(&HSTRING::from(name));
        if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir.as_os_str()), None::<&windows::Win32::System::Com::IBindCtx>) {
            let _ = dlg.SetFolder(&folder);
        }
        if let Ok(o) = dlg.GetOptions() {
            let _ = dlg.SetOptions(o | FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM);
        }
        dlg.Show(None).ok()?; // 用户取消时返回错误
        let item = dlg.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s.map(std::path::PathBuf::from)
    }
}

pub fn screenshot_dir() -> std::path::PathBuf {
    let pics = dirs::picture_dir().unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join("Pictures"));
    let d = pics.join("Screenshots");
    if d.is_dir() { d } else { pics }
}

/// 单实例：已经有一个 Lumigloss 在运行时返回 false（重复启动会抢同一组全局快捷键）。
pub fn single_instance() -> bool {
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    unsafe {
        // 句柄故意不关闭：进程存活期间一直持有
        let _ = CreateMutexW(None, false, windows::core::w!("Local\\Lumigloss.Translator.SingleInstance"));
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}

/// 登录时启动：写 / 删 HKCU\...\Run。
pub fn set_autostart(enable: bool) {
    use windows::Win32::System::Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    let key = windows::core::w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = windows::core::w!("Lumigloss");
    unsafe {
        if enable {
            let Ok(exe) = std::env::current_exe() else { return };
            let v: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain(Some(0)).collect();
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(v.as_ptr() as *const c_void), (v.len() * 2) as u32);
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name);
        }
    }
}

fn encode_png(img: &RgbaImage) -> anyhow::Result<Vec<u8>> {
    super::encode_png(img)
}
