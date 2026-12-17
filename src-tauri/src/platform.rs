//! 平台相关功能：取选中文字、截图、文字识别、系统权限。
//! Windows 实现见 platform_win.rs。
//!
//! macOS 实现：
//! - 取词：优先用辅助功能 API 直接读取选中文本（不碰剪贴板）；读不到时模拟 ⌘C 再恢复剪贴板。
//! - 截图：调用系统自带的 `screencapture -i`（原生框选体验，Esc 取消）。
//! - 文字识别：Apple Vision（系统内置、本地运行、利用神经网络引擎，无需额外模型和常驻内存）。

use std::path::Path;

#[derive(Clone, Debug)]
pub struct OcrLine {
    pub text: String,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// 读取 PNG 文件头中的宽高。
pub fn png_size(path: &Path) -> Option<(u32, u32)> {
    png_size_bytes(&std::fs::read(path).ok()?)
}

pub fn png_size_bytes(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 24 || &b[1..4] != b"PNG" {
        return None;
    }
    let w = u32::from_be_bytes(b[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(b[20..24].try_into().ok()?);
    Some((w, h))
}

fn join_text(a: &str, b: &str) -> String {
    if a.is_empty() {
        return b.to_string();
    }
    let last = a.chars().last().unwrap();
    let first = b.chars().next().unwrap_or(' ');
    if crate::textproc::is_cjk(last) || crate::textproc::is_cjk(first) {
        format!("{a}{b}")
    } else {
        format!("{a} {b}")
    }
}

/// 把识别出的文本行还原成「行」和「段落」：行用 \n 分隔，段落用空行分隔（坐标为像素，原点左上）。
pub fn layout_text(mut lines: Vec<OcrLine>) -> String {
    lines.retain(|l| !l.text.trim().is_empty());
    if lines.is_empty() {
        return String::new();
    }
    lines.sort_by(|a, b| (a.y0 + a.y1).partial_cmp(&(b.y0 + b.y1)).unwrap());
    let mut rows: Vec<Vec<OcrLine>> = Vec::new();
    for it in lines {
        if let Some(row) = rows.last_mut() {
            let ry0 = row.iter().map(|l| l.y0).fold(f64::MAX, f64::min);
            let ry1 = row.iter().map(|l| l.y1).fold(f64::MIN, f64::max);
            let overlap = ry1.min(it.y1) - ry0.max(it.y0);
            if overlap > 0.5 * (ry1 - ry0).min(it.y1 - it.y0) {
                row.push(it);
                continue;
            }
        }
        rows.push(vec![it]);
    }
    struct Row {
        text: String,
        x0: f64,
        x1: f64,
        y0: f64,
        y1: f64,
    }
    let merged: Vec<Row> = rows
        .into_iter()
        .map(|mut row| {
            row.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap());
            let mut text = String::new();
            for l in &row {
                text = join_text(&text, l.text.trim());
            }
            Row {
                text,
                x0: row.iter().map(|l| l.x0).fold(f64::MAX, f64::min),
                x1: row.iter().map(|l| l.x1).fold(f64::MIN, f64::max),
                y0: row.iter().map(|l| l.y0).fold(f64::MAX, f64::min),
                y1: row.iter().map(|l| l.y1).fold(f64::MIN, f64::max),
            }
        })
        .collect();
    let mut heights: Vec<f64> = merged.iter().map(|r| r.y1 - r.y0).collect();
    heights.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mh = heights[heights.len() / 2].max(1.0);
    let left = merged.iter().map(|r| r.x0).fold(f64::MAX, f64::min);
    let right = merged.iter().map(|r| r.x1).fold(f64::MIN, f64::max);
    let width = (right - left).max(1.0);
    let mut out = merged[0].text.clone();
    for w in merged.windows(2) {
        let (prev, cur) = (&w[0], &w[1]);
        let gap = cur.y0 - prev.y1;
        let mut para = gap > 0.9 * mh;
        let ends = prev.text.chars().last().is_some_and(|c| ".!?。！？:：".contains(c));
        if !para && prev.x1 < right - 0.15 * width && ends {
            para = true; // 上一行没写满且以句末标点结束
        }
        if !para && cur.x0 - left > 1.5 * mh && prev.x0 - left < 0.5 * mh {
            para = true; // 首行缩进
        }
        out.push_str(if para { "\n\n" } else { "\n" });
        out.push_str(&cur.text);
    }
    out
}

/// 一块显示器。所有坐标都是「全局逻辑点」：原点在主屏左上角、y 向下，
/// 与 CoreGraphics（CGDisplayBounds、CGEvent 位置）一致；不同缩放比例的屏幕之间不需要换算。
/// 主屏左边 / 上面的扩展屏坐标为负数。
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Display {
    pub id: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// 可用区域（去掉菜单栏和程序坞）[x, y, w, h]
    pub work: [f64; 4],
    /// 像素 / 点（Retina 为 2）
    pub scale: f64,
    pub main: bool,
}

impl Display {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// 找到包含该点的显示器；点落在屏幕缝隙里（屏幕错位排列时可能出现）就取最近的那块。
pub fn display_at(list: &[Display], x: f64, y: f64) -> Option<Display> {
    if let Some(d) = list.iter().find(|d| d.contains(x, y)) {
        return Some(d.clone());
    }
    let dist = |d: &Display| {
        let dx = (d.x - x).max(0.0).max(x - (d.x + d.w));
        let dy = (d.y - y).max(0.0).max(y - (d.y + d.h));
        dx * dx + dy * dy
    };
    list.iter().min_by(|a, b| dist(a).partial_cmp(&dist(b)).unwrap()).cloned()
}

/// 把一个 w×h 的窗口放到 (x, y) 附近，并限制在可用区域 work 内（留 8 点边距）。
pub fn clamp_into(work: [f64; 4], x: f64, y: f64, w: f64, h: f64) -> (f64, f64) {
    let [wx, wy, ww, wh] = work;
    let nx = x.min(wx + ww - w - 8.0).max(wx + 8.0);
    let ny = y.min(wy + wh - h - 8.0).max(wy + 8.0);
    (nx, ny)
}

/// 每块显示器、每次截屏用不同的临时文件：多块屏是并行截取的，共用一个文件会互相覆盖。
pub fn shot_path(d: &Display) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("lumigloss-shot-{}-{}-{n}.png", std::process::id(), d.id))
}

/// 一次截屏：一块显示器的完整画面（PNG，物理像素）+ 该显示器上的窗口位置（用于点选窗口）。
pub struct Shot {
    pub png: Vec<u8>,
    /// 显示器尺寸（逻辑点）
    pub width: f64,
    pub height: f64,
    /// 窗口矩形 [x, y, w, h]（相对显示器左上角，逻辑点），从前到后排列
    pub windows: Vec<[f64; 4]>,
}

#[derive(serde::Serialize, Clone, Copy)]
pub struct Permissions {
    pub accessibility: bool,
    pub screen: bool,
}

// ============================================================================ macOS
#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::process::Command;
    use std::time::{Duration, Instant};

    use accessibility_sys::{
        kAXChildrenAttribute, kAXErrorSuccess, kAXFocusedApplicationAttribute, kAXFocusedUIElementAttribute,
        kAXMenuBarAttribute, kAXMenuItemCmdCharAttribute, kAXMenuItemCmdModifiersAttribute, kAXPressAction,
        kAXSelectedTextAttribute, kAXTrustedCheckOptionPrompt, AXIsProcessTrusted, AXIsProcessTrustedWithOptions,
        AXUIElementCopyAttributeValue, AXUIElementCreateSystemWide, AXUIElementPerformAction, AXUIElementRef,
        AXUIElementSetMessagingTimeout,
    };
    use core_foundation::array::{CFArrayGetCount, CFArrayGetTypeID, CFArrayGetValueAtIndex, CFArrayRef};
    use core_foundation::base::{CFGetTypeID, CFRelease, CFTypeRef, TCFType};
    use core_foundation::dictionary::{CFDictionaryGetValue, CFDictionaryRef};
    use core_foundation::number::{kCFNumberSInt64Type, CFNumberGetValue, CFNumberRef};
    use core_graphics::display::CGDisplay;
    use core_graphics::geometry::{CGPoint, CGRect, CGSize};
    use core_graphics::window::{
        copy_window_info, kCGNullWindowID, kCGWindowBounds, kCGWindowLayer, kCGWindowListExcludeDesktopElements,
        kCGWindowListOptionOnScreenOnly, kCGWindowOwnerPID,
    };
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::string::{CFString, CFStringGetTypeID, CFStringRef};
    use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation, CGEventType};
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
    use objc2::rc::autoreleasepool;
    use objc2::AnyThread;
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG, NSPasteboardTypeString, NSScreen};
    use objc2_foundation::{NSArray, NSData, NSDictionary, NSString, NSURL};
    use objc2_vision::{
        VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
    };

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGPreflightScreenCaptureAccess() -> bool;
        fn CGRequestScreenCaptureAccess() -> bool;
        fn CGEventSourceKeyState(state_id: i32, key: u16) -> bool;
        fn CGEventSourceFlagsState(state_id: i32) -> u64;
        fn CGEventSourceButtonState(state_id: i32, button: u32) -> bool;
    }

    /// 鼠标左 / 右键是否按下（不需要任何权限）。
    pub fn mouse_down() -> bool {
        unsafe { CGEventSourceButtonState(0, 0) || CGEventSourceButtonState(0, 1) }
    }

    unsafe fn copy_attr(el: AXUIElementRef, name: &str) -> Option<CFTypeRef> {
        let mut v: CFTypeRef = std::ptr::null();
        let key = CFString::new(name);
        let err = AXUIElementCopyAttributeValue(el, key.as_concrete_TypeRef(), &mut v);
        (err == kAXErrorSuccess && !v.is_null()).then_some(v)
    }

    /// 通过辅助功能 API 读取当前焦点控件里的选中文本。
    fn selected_text_ax() -> Option<String> {
        unsafe {
            let sys = AXUIElementCreateSystemWide();
            let focused = copy_attr(sys, kAXFocusedUIElementAttribute);
            CFRelease(sys as CFTypeRef);
            let focused = focused?;
            let sel = copy_attr(focused as AXUIElementRef, kAXSelectedTextAttribute);
            CFRelease(focused);
            let sel = sel?;
            if CFGetTypeID(sel) != CFStringGetTypeID() {
                CFRelease(sel);
                return None;
            }
            let s = CFString::wrap_under_create_rule(sel as CFStringRef).to_string();
            (!s.trim().is_empty()).then_some(s)
        }
    }

    // 修饰键的键码：左右 ⇧、⌥、⌃、⌘
    const MOD_KEYS: [(u16, CGEventFlags); 8] = [
        (56, CGEventFlags::CGEventFlagShift), (60, CGEventFlags::CGEventFlagShift),
        (58, CGEventFlags::CGEventFlagAlternate), (61, CGEventFlags::CGEventFlagAlternate),
        (59, CGEventFlags::CGEventFlagControl), (62, CGEventFlags::CGEventFlagControl),
        (55, CGEventFlags::CGEventFlagCommand), (54, CGEventFlags::CGEventFlagCommand),
    ];

    /// 系统认为还按着 ⇧ / ⌃ / ⌥ / ⌘（合并会话状态和硬件状态；鼠标软件的虚拟键盘按住的修饰键只出现在标志里）。
    fn modifiers_down() -> bool {
        let m = CGEventFlags::CGEventFlagAlternate | CGEventFlags::CGEventFlagShift
            | CGEventFlags::CGEventFlagControl | CGEventFlags::CGEventFlagCommand;
        // 0 = CombinedSessionState，1 = HIDSystemState
        [0, 1].iter().any(|&st| CGEventFlags::from_bits_truncate(unsafe { CGEventSourceFlagsState(st) }).intersects(m))
    }

    /// 现在按着的键（Caps Lock、fn 除外）。快捷键刚触发时手往往还没松开；
    /// 罗技等鼠标按键映射的快捷键（Logi Options+ 设成 ⌥A）在按住鼠标键期间一直是按下状态。
    fn held_keys() -> Vec<u16> {
        (0u16..128).filter(|&k| k != 57 && k != 63 && unsafe { CGEventSourceKeyState(0, k) }).collect()
    }

    fn post_key(src: &CGEventSource, key: u16, down: bool, flags: CGEventFlags) {
        if let Ok(ev) = CGEvent::new_keyboard_event(src.clone(), key, down) {
            if MOD_KEYS.iter().any(|&(k, _)| k == key) {
                ev.set_type(CGEventType::FlagsChanged);
            }
            ev.set_flags(flags);
            // 发到会话层而不是 HID 层：HID 层的事件会被系统叠加上硬件层仍按着的修饰键
            ev.post(CGEventTapLocation::Session);
        }
    }

    /// 模拟 ⌘C。只给 C 加上 ⌘ 标志还不够：WPS 等程序读取的是系统「当前」的修饰键状态，
    /// 用户还按着快捷键里的 ⌥ 时，它看到的是 ⌥⌘C（会触发别的功能，例如 WPS 的裁剪页面）。
    /// 所以先等所有键松开（最多 1 秒）；仍按着的键先发送抬起事件，再完整地按下 ⌘ → C → 抬起。
    fn post_cmd_c() {
        const KEY_C: u16 = 8;
        const KEY_CMD: u16 = 55;
        let t0 = Instant::now();
        let mut held = held_keys();
        while (!held.is_empty() || modifiers_down()) && t0.elapsed() < Duration::from_millis(1000) {
            std::thread::sleep(Duration::from_millis(10));
            held = held_keys();
        }
        let Ok(src) = CGEventSource::new(CGEventSourceStateID::Private) else { return };
        if !held.is_empty() {
            log::info!("keys still held after {:?}: {held:?}", t0.elapsed());
            for &k in &held {
                post_key(&src, k, false, CGEventFlags::CGEventFlagNull);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let cmd = CGEventFlags::CGEventFlagCommand;
        for (key, down, flags) in [(KEY_CMD, true, cmd), (KEY_C, true, cmd), (KEY_C, false, cmd), (KEY_CMD, false, CGEventFlags::CGEventFlagNull)] {
            post_key(&src, key, down, flags);
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    /// 一个 AX 元素的子元素（借用，不需要逐个释放；整个数组在 f 返回后释放）。
    unsafe fn with_children<R>(el: AXUIElementRef, f: impl FnOnce(&[AXUIElementRef]) -> R) -> Option<R> {
        let arr = copy_attr(el, kAXChildrenAttribute)?;
        if CFGetTypeID(arr) != CFArrayGetTypeID() {
            CFRelease(arr);
            return None;
        }
        let n = CFArrayGetCount(arr as CFArrayRef);
        let v: Vec<AXUIElementRef> = (0..n).map(|i| CFArrayGetValueAtIndex(arr as CFArrayRef, i) as AXUIElementRef).collect();
        let r = f(&v);
        CFRelease(arr);
        Some(r)
    }

    unsafe fn attr_string(el: AXUIElementRef, name: &str) -> Option<String> {
        let v = copy_attr(el, name)?;
        let s = (CFGetTypeID(v) == CFStringGetTypeID()).then(|| CFString::wrap_under_get_rule(v as CFStringRef).to_string());
        CFRelease(v);
        s
    }

    unsafe fn attr_i64(el: AXUIElementRef, name: &str) -> Option<i64> {
        let v = copy_attr(el, name)?;
        let mut n: i64 = 0;
        let ok = CFGetTypeID(v) == core_foundation::number::CFNumberGetTypeID()
            && CFNumberGetValue(v as CFNumberRef, kCFNumberSInt64Type, &mut n as *mut i64 as *mut _);
        CFRelease(v);
        ok.then_some(n)
    }

    enum MenuCopy {
        /// 找到了「复制」菜单项并已执行
        Pressed,
        /// 找到了，但执行失败（通常是菜单项不可用 = 没有选中内容）
        Refused,
        /// 前台程序没有快捷键为 ⌘C 的菜单项
        NotFound,
    }

    /// 通过辅助功能 API 直接执行前台程序菜单栏里的「编辑 → 复制」（快捷键为 ⌘C 的菜单项，不依赖菜单语言）。
    /// 完全不产生按键：罗技 Options+ 等鼠标软件把快捷键（例如 ⌥A）映射到鼠标按键时，⌥ 是由它的虚拟键盘在硬件层按住的，
    /// 模拟的 ⌘C 会被系统叠加成 ⌥⌘C —— Brave / Chrome 里是「检查元素」（打开开发者工具），WPS 里会触发裁剪页面。
    fn copy_via_menu() -> MenuCopy {
        unsafe {
            let sys = AXUIElementCreateSystemWide();
            let app = copy_attr(sys, kAXFocusedApplicationAttribute);
            CFRelease(sys as CFTypeRef);
            let Some(app) = app else { return MenuCopy::NotFound };
            AXUIElementSetMessagingTimeout(app as AXUIElementRef, 0.4);
            let bar = copy_attr(app as AXUIElementRef, kAXMenuBarAttribute);
            CFRelease(app);
            let Some(bar) = bar else { return MenuCopy::NotFound };
            let found = with_children(bar as AXUIElementRef, |tops| {
                // 「编辑」菜单通常是第 4 个（苹果、程序名、文件、编辑），先找它附近
                let mut order: Vec<usize> = [3usize, 2, 4, 1, 5].into_iter().filter(|&i| i < tops.len()).collect();
                order.extend((6..tops.len()).chain(std::iter::once(0)));
                for i in order {
                    let hit = with_children(tops[i], |menus| {
                        menus.iter().find_map(|&menu| {
                            with_children(menu, |items| {
                                items.iter().copied().find(|&it| {
                                    attr_string(it, kAXMenuItemCmdCharAttribute).is_some_and(|c| c.eq_ignore_ascii_case("c"))
                                        && attr_i64(it, kAXMenuItemCmdModifiersAttribute).unwrap_or(0) == 0
                                }).map(|it| {
                                    let err = AXUIElementPerformAction(it, CFString::new(kAXPressAction).as_concrete_TypeRef());
                                    if err == kAXErrorSuccess { MenuCopy::Pressed } else { MenuCopy::Refused }
                                })
                            })
                            .flatten()
                        })
                    })
                    .flatten();
                    if hit.is_some() {
                        return hit;
                    }
                }
                None
            })
            .flatten();
            CFRelease(bar);
            found.unwrap_or(MenuCopy::NotFound)
        }
    }

    /// 读取选中文字：执行「复制」菜单项（没有时才模拟 ⌘C），再恢复剪贴板里原来的文字。
    fn selected_text_copy() -> Option<String> {
        autoreleasepool(|_| unsafe {
            let pb = NSPasteboard::generalPasteboard();
            let before = pb.changeCount();
            let saved = pb.stringForType(NSPasteboardTypeString).map(|s| s.to_string());
            let t = Instant::now();
            match copy_via_menu() {
                MenuCopy::Pressed => log::info!("copy via menu ({:?})", t.elapsed()),
                MenuCopy::Refused => {
                    log::info!("menu copy refused ({:?}): no selection", t.elapsed());
                    return None;
                }
                MenuCopy::NotFound => {
                    log::info!("no ⌘C menu item ({:?}), simulating ⌘C", t.elapsed());
                    post_cmd_c();
                }
            }
            let t0 = Instant::now();
            while pb.changeCount() == before && t0.elapsed() < Duration::from_millis(1000) { // WPS 复制较慢
                std::thread::sleep(Duration::from_millis(15));
            }
            if pb.changeCount() == before {
                return None;
            }
            std::thread::sleep(Duration::from_millis(20));
            let text = pb.stringForType(NSPasteboardTypeString).map(|s| s.to_string());
            pb.clearContents();
            if let Some(s) = saved {
                pb.setString_forType(&NSString::from_str(&s), NSPasteboardTypeString);
            }
            text.filter(|t| !t.trim().is_empty())
        })
    }

    pub fn selected_text() -> Option<String> {
        // 辅助功能 API 读取不受按着的键影响，先试；读不到再模拟 ⌘C（post_cmd_c 里会等快捷键松开）
        let t0 = Instant::now();
        if let Some(s) = selected_text_ax() {
            log::info!("selection via Accessibility in {:?}: {} chars", t0.elapsed(), s.chars().count());
            return Some(s);
        }
        let r = selected_text_copy();
        log::info!("selection via ⌘C in {:?}: {:?} chars", t0.elapsed(), r.as_ref().map(|s| s.chars().count()));
        r
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGRectMakeWithDictionaryRepresentation(dict: CFDictionaryRef, rect: *mut CGRect) -> bool;
    }

    extern "C" {
        fn CGDisplayMirrorsDisplay(display: u32) -> u32;
    }

    /// 光标位置（全局逻辑点）。
    pub fn cursor_point() -> Option<(f64, f64)> {
        CGEventSource::new(CGEventSourceStateID::CombinedSessionState)
            .ok()
            .and_then(|s| CGEvent::new(s).ok())
            .map(|e| e.location())
            .map(|p| (p.x, p.y))
    }

    /// 当前所有显示器（镜像 / 复制屏只保留主镜像那一块，它们内容和坐标完全相同）。
    pub fn displays() -> Vec<Display> {
        let Ok(ids) = CGDisplay::active_displays() else { return Vec::new() };
        let main_id = CGDisplay::main().id;
        let main_h = CGDisplay::main().bounds().size.height;
        // 可用区域和缩放比例来自 NSScreen（只能在主线程访问；不在主线程时用 CG 的数据估算）
        let mut ns: Vec<([f64; 4], [f64; 4], f64)> = Vec::new(); // (frame, visibleFrame, scale)，已换成左上角原点
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            for sc in NSScreen::screens(mtm).iter() {
                let f = sc.frame();
                let v = sc.visibleFrame();
                let flip = |r: objc2_foundation::NSRect| [r.origin.x, main_h - (r.origin.y + r.size.height), r.size.width, r.size.height];
                ns.push((flip(f), flip(v), sc.backingScaleFactor()));
            }
        }
        let mut out = Vec::new();
        for id in ids {
            if unsafe { CGDisplayMirrorsDisplay(id) } != 0 {
                continue; // 复制屏里的从属屏幕
            }
            let d = CGDisplay::new(id);
            let b = d.bounds();
            let (x, y, w, h) = (b.origin.x, b.origin.y, b.size.width, b.size.height);
            let near = |a: f64, b: f64| (a - b).abs() < 1.0;
            let info = ns.iter().find(|(f, _, _)| near(f[0], x) && near(f[1], y) && near(f[2], w) && near(f[3], h));
            let scale = info.map(|i| i.2).or_else(|| {
                d.display_mode().map(|m| m.pixel_width() as f64 / (m.width().max(1) as f64))
            }).unwrap_or(1.0);
            let work = info.map(|i| i.1).unwrap_or(if id == main_id { [x, y + 25.0, w, h - 25.0] } else { [x, y, w, h] });
            out.push(Display { id, x, y, w, h, work, scale, main: id == main_id });
        }
        out
    }

    /// 静默截取指定显示器（需要「屏幕录制」权限）。
    /// 用 -R 全局矩形而不是 -D 序号：序号和 CoreGraphics 的显示器顺序没有保证一一对应，
    /// 扩展屏在主屏左边 / 上面时坐标为负数，-R 同样适用。
    pub fn grab_screen(d: &Display) -> anyhow::Result<Shot> {
        let path = shot_path(d);
        let _ = std::fs::remove_file(&path);
        let rect = format!("{},{},{},{}", d.x.round(), d.y.round(), d.w.round(), d.h.round());
        let st = Command::new("/usr/sbin/screencapture")
            .args(["-x", "-t", "png", "-R", &rect])
            .arg(&path)
            .status()?;
        if !st.success() || !path.exists() {
            anyhow::bail!("截屏失败，请检查「屏幕录制」权限");
        }
        let png = std::fs::read(&path)?;
        let _ = std::fs::remove_file(&path);
        let bounds = CGRect::new(&CGPoint::new(d.x, d.y), &CGSize::new(d.w, d.h));
        Ok(Shot { png, width: d.w, height: d.h, windows: window_rects(bounds) })
    }

    /// 屏幕上普通窗口（layer 0）的位置，从前到后。窗口位置不需要额外权限。
    fn window_rects(display: CGRect) -> Vec<[f64; 4]> {
        let me = std::process::id() as i64;
        let mut out = Vec::new();
        let Some(list) = copy_window_info(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID)
        else {
            return out;
        };
        unsafe {
            for item in list.iter() {
                let dict = *item as CFDictionaryRef;
                let num = |key: CFStringRef| -> Option<i64> {
                    let v = CFDictionaryGetValue(dict, key as *const _);
                    if v.is_null() {
                        return None;
                    }
                    let mut n: i64 = 0;
                    CFNumberGetValue(v as CFNumberRef, kCFNumberSInt64Type, &mut n as *mut i64 as *mut _).then_some(n)
                };
                if num(kCGWindowLayer) != Some(0) || num(kCGWindowOwnerPID) == Some(me) {
                    continue;
                }
                let bd = CFDictionaryGetValue(dict, kCGWindowBounds as *const _);
                if bd.is_null() {
                    continue;
                }
                let mut r = CGRect::new(&CGPoint::new(0.0, 0.0), &CGSize::new(0.0, 0.0));
                if !CGRectMakeWithDictionaryRepresentation(bd as CFDictionaryRef, &mut r) || r.size.width < 40.0 || r.size.height < 30.0 {
                    continue;
                }
                // 裁到当前显示器内，换成显示器坐标
                let x0 = r.origin.x.max(display.origin.x);
                let y0 = r.origin.y.max(display.origin.y);
                let x1 = (r.origin.x + r.size.width).min(display.origin.x + display.size.width);
                let y1 = (r.origin.y + r.size.height).min(display.origin.y + display.size.height);
                if x1 - x0 > 20.0 && y1 - y0 > 20.0 {
                    out.push([x0 - display.origin.x, y0 - display.origin.y, x1 - x0, y1 - y0]);
                }
            }
        }
        out
    }

    /// 把 PNG 图片放进剪贴板。
    pub fn set_clipboard_png(png: &[u8]) -> anyhow::Result<()> {
        autoreleasepool(|_| unsafe {
            let pb = NSPasteboard::generalPasteboard();
            pb.clearContents();
            let data = NSData::with_bytes(png);
            if pb.setData_forType(Some(&data), NSPasteboardTypePNG) {
                Ok(())
            } else {
                Err(anyhow::anyhow!("写入剪贴板失败"))
            }
        })
    }

    /// 系统「存储」对话框（NSSavePanel），返回用户选择的路径；取消返回 None。必须在主线程调用。
    pub fn save_dialog(dir: &Path, name: &str) -> Option<std::path::PathBuf> {
        use objc2::msg_send;
        use objc2::rc::Retained;
        use objc2::runtime::{AnyClass, AnyObject};
        autoreleasepool(|_| unsafe {
            let panel_cls = AnyClass::get(c"NSSavePanel")?;
            let panel: Retained<AnyObject> = msg_send![panel_cls, savePanel];
            let _: () = msg_send![&*panel, setNameFieldStringValue: &*NSString::from_str(name)];
            let url = NSURL::fileURLWithPath(&NSString::from_str(&dir.to_string_lossy()));
            let _: () = msg_send![&*panel, setDirectoryURL: &*url];
            let _: () = msg_send![&*panel, setCanCreateDirectories: true];
            let _: () = msg_send![&*panel, setTitle: &*NSString::from_str("保存截图")];
            // 菜单栏应用平时不在前台：先激活，对话框才会出现在最前面并获得键盘焦点
            let app_cls = AnyClass::get(c"NSApplication")?;
            let app: Retained<AnyObject> = msg_send![app_cls, sharedApplication];
            let _: () = msg_send![&*app, activateIgnoringOtherApps: true];
            let r: isize = msg_send![&*panel, runModal];
            if r != 1 {
                return None; // NSModalResponseCancel
            }
            let url: Option<Retained<NSURL>> = msg_send![&*panel, URL];
            let path = url?.path()?;
            Some(std::path::PathBuf::from(path.to_string()))
        })
    }

    /// 系统截图的默认保存位置（「截屏」App 的设置，未设置时为桌面）。
    pub fn screenshot_dir() -> std::path::PathBuf {
        let set = Command::new("/usr/bin/defaults")
            .args(["read", "com.apple.screencapture", "location"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty());
        let home = dirs::home_dir().unwrap_or_default();
        match set {
            Some(p) => {
                let p = if let Some(rest) = p.strip_prefix("~/") { home.join(rest) } else { std::path::PathBuf::from(p) };
                if p.is_dir() { p } else { home.join("Desktop") }
            }
            None => home.join("Desktop"),
        }
    }

    /// 截图遮罩窗口：放到屏保层级（盖住菜单栏和程序坞），在所有桌面空间和全屏应用上都能显示。
    /// frame：[x, y, w, h] 全局逻辑点。直接设置 NSWindow 的 frame，不经过物理像素换算，
    /// 所以在缩放比例不同的扩展屏上也能精确铺满。
    pub fn raise_overlay(ns_window: *mut std::ffi::c_void, frame: [f64; 4]) {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        use objc2_foundation::{NSPoint, NSRect, NSSize};
        if ns_window.is_null() {
            return;
        }
        unsafe {
            let w = ns_window as *mut AnyObject;
            let main_h = CGDisplay::main().bounds().size.height;
            let [x, y, fw, fh] = frame;
            let r = NSRect::new(NSPoint::new(x, main_h - (y + fh)), NSSize::new(fw, fh)); // 换成左下角原点
            let _: () = msg_send![w, setFrame: r, display: true];
            let _: () = msg_send![w, setLevel: 1000isize]; // NSScreenSaverWindowLevel
            // canJoinAllSpaces | stationary | ignoresCycle | fullScreenAuxiliary
            let _: () = msg_send![w, setCollectionBehavior: (1usize | 16 | 64 | 256)];
            let _: () = msg_send![w, setHasShadow: false];
            // 透明窗口默认会让透明像素处的鼠标点击穿透；明确设为不忽略，整块屏都接收鼠标
            let _: () = msg_send![w, setIgnoresMouseEvents: false];
            let _: () = msg_send![w, setAnimationBehavior: 2isize]; // NSWindowAnimationBehaviorNone：显示时不做淡入动画
        }
    }

    /// Apple Vision 文字识别（中英混排，准确模式 + 语言校正）。
    pub fn ocr_vision(path: &Path) -> anyhow::Result<Vec<OcrLine>> {
        let (w, h) = png_size(path).ok_or_else(|| anyhow::anyhow!("无法读取截图"))?;
        let (w, h) = (w as f64, h as f64);
        autoreleasepool(|_| unsafe {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
            let handler = VNImageRequestHandler::initWithURL_options(VNImageRequestHandler::alloc(), &url, &NSDictionary::new());
            let req = VNRecognizeTextRequest::new();
            req.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
            req.setUsesLanguageCorrection(true);
            let langs = NSArray::from_retained_slice(&[NSString::from_str("zh-Hans"), NSString::from_str("en-US")]);
            req.setRecognitionLanguages(&langs);
            let base: &VNRequest = &req;
            let reqs = NSArray::from_slice(&[base]);
            handler.performRequests_error(&reqs).map_err(|e| anyhow::anyhow!("文字识别失败：{}", e.localizedDescription()))?;
            let mut out = Vec::new();
            if let Some(results) = req.results() {
                for obs in results.iter() {
                    let cands = obs.topCandidates(1);
                    let Some(best) = cands.firstObject() else { continue };
                    if best.confidence() < 0.3 {
                        continue;
                    }
                    let bb = obs.boundingBox(); // 归一化坐标，原点在左下
                    out.push(OcrLine {
                        text: best.string().to_string(),
                        x0: bb.origin.x * w,
                        x1: (bb.origin.x + bb.size.width) * w,
                        y0: (1.0 - bb.origin.y - bb.size.height) * h,
                        y1: (1.0 - bb.origin.y) * h,
                    });
                }
            }
            Ok(out)
        })
    }

    pub fn permissions() -> Permissions {
        unsafe { Permissions { accessibility: AXIsProcessTrusted(), screen: CGPreflightScreenCaptureAccess() } }
    }

    pub fn request_permission(kind: &str) {
        unsafe {
            match kind {
                // 先走系统的授权请求（旧版 macOS 会把 Lumigloss 加进列表并弹窗），再打开对应的隐私设置页：
                // macOS 27 起这两个列表不再自动出现新应用，也不接受拖入，要点列表下方的「＋」手动添加（见权限引导浮窗）
                "accessibility" => {
                    let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
                    let opts = CFDictionary::from_CFType_pairs(&[(key.as_CFType(), CFBoolean::true_value().as_CFType())]);
                    if !AXIsProcessTrustedWithOptions(opts.as_concrete_TypeRef() as _) {
                        open_settings_pane("Privacy_Accessibility");
                    }
                }
                _ => {
                    if !CGRequestScreenCaptureAccess() {
                        open_settings_pane("Privacy_ScreenCapture");
                    }
                }
            }
        }
    }

    pub fn open_settings_pane(anchor: &str) {
        let _ = Command::new("/usr/bin/open")
            .arg(format!("x-apple.systempreferences:com.apple.preference.security?{anchor}"))
            .status();
    }

    // ------------------------------------------------------------------ 权限引导浮窗
    // macOS 27 起，「辅助功能」「屏幕录制」列表不会自动出现请求授权的应用，拖入也不被接受（实测 27.3），
    // 只能点列表下方的「＋」，在文件选择窗口里选中 Lumigloss.app。Lumigloss 在系统设置窗口右下角放一个小浮窗说明步骤，
    // 并可以把 Lumigloss.app 的路径复制到剪贴板（在选择窗口里按 ⌘⇧G 粘贴即可直接定位）。

    /// 正在运行的 Lumigloss.app 的路径（可执行文件在 Lumigloss.app/Contents/MacOS/ 里）。
    pub fn app_bundle_path() -> Option<std::path::PathBuf> {
        let exe = std::env::current_exe().ok()?;
        exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(|p| p.to_path_buf())
    }

    /// 从 DMG 里直接运行、或被系统「隔离运行」（App Translocation，路径是随机的临时目录）时，
    /// 拖进权限列表的是临时路径，下次启动就失效：要先把 Lumigloss 拖进「应用程序」文件夹。
    pub fn app_needs_install() -> bool {
        app_bundle_path().is_some_and(|p| {
            let s = p.to_string_lossy();
            s.contains("/AppTranslocation/") || s.starts_with("/Volumes/")
        })
    }

    /// 把一段文字写入剪贴板（权限引导里「复制路径」用）。
    pub fn set_clipboard_text(s: &str) -> bool {
        unsafe {
            let pb = NSPasteboard::generalPasteboard();
            pb.clearContents();
            pb.setString_forType(&NSString::from_str(s), NSPasteboardTypeString)
        }
    }

    /// 系统设置主窗口的位置（全局逻辑点，左上角为原点），以及它是否露在外面（没被其它窗口完全挡住）。
    /// 按进程号找窗口：窗口的所属程序名是本地化的（「系统设置」）。
    pub fn settings_window_frame() -> Option<([f64; 4], bool)> {
        use objc2_app_kit::NSRunningApplication;
        let pids: Vec<i64> = ["com.apple.systempreferences", "com.apple.SystemSettings"]
            .iter()
            .flat_map(|id| NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(id)).to_vec())
            .map(|a| a.processIdentifier() as i64)
            .collect();
        if pids.is_empty() {
            return None;
        }
        let list = copy_window_info(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID)?;
        let mut covering: Vec<[f64; 4]> = Vec::new();
        unsafe {
            for item in list.iter() {
                let dict = *item as CFDictionaryRef;
                let num = |key: CFStringRef| -> Option<i64> {
                    let v = CFDictionaryGetValue(dict, key as *const _);
                    if v.is_null() {
                        return None;
                    }
                    let mut n: i64 = 0;
                    CFNumberGetValue(v as CFNumberRef, kCFNumberSInt64Type, &mut n as *mut i64 as *mut _).then_some(n)
                };
                if num(kCGWindowLayer) != Some(0) {
                    continue;
                }
                let bd = CFDictionaryGetValue(dict, kCGWindowBounds as *const _);
                if bd.is_null() {
                    continue;
                }
                let mut r = CGRect::new(&CGPoint::new(0.0, 0.0), &CGSize::new(0.0, 0.0));
                if !CGRectMakeWithDictionaryRepresentation(bd as CFDictionaryRef, &mut r) || r.size.width <= 0.0 {
                    continue;
                }
                let f = [r.origin.x, r.origin.y, r.size.width, r.size.height];
                if num(kCGWindowOwnerPID).is_some_and(|p| pids.contains(&p)) && f[2] > 520.0 && f[3] > 360.0 {
                    return Some((f, !fully_covered(f, &covering)));
                }
                // 只有排在它前面的窗口才可能挡住它（列表按从前到后排列）
                covering.push(f);
            }
        }
        None
    }

    /// 矩形 f 是否被这些矩形完全覆盖（逐个减去覆盖部分，看还剩不剩）。
    fn fully_covered(f: [f64; 4], by: &[[f64; 4]]) -> bool {
        let mut rest = vec![f];
        for c in by {
            rest = rest.into_iter().flat_map(|r| subtract(r, *c)).collect();
            if rest.is_empty() {
                return true;
            }
        }
        false
    }

    fn subtract(r: [f64; 4], c: [f64; 4]) -> Vec<[f64; 4]> {
        let (x0, y0, x1, y1) = (r[0].max(c[0]), r[1].max(c[1]), (r[0] + r[2]).min(c[0] + c[2]), (r[1] + r[3]).min(c[1] + c[3]));
        if x1 <= x0 || y1 <= y0 {
            return vec![r];
        }
        let mut out = Vec::new();
        if y0 > r[1] { out.push([r[0], r[1], r[2], y0 - r[1]]); }
        if y1 < r[1] + r[3] { out.push([r[0], y1, r[2], r[1] + r[3] - y1]); }
        if x0 > r[0] { out.push([r[0], y0, x0 - r[0], y1 - y0]); }
        if x1 < r[0] + r[2] { out.push([x1, y0, r[0] + r[2] - x1, y1 - y0]); }
        out.into_iter().filter(|q| q[2] > 0.0 && q[3] > 0.0).collect()
    }
}

// ============================================================================ Windows
#[cfg(windows)]
#[path = "platform_win.rs"]
mod imp;

// ============================================================================ 其它平台（仅用于开发调试）
#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    use super::*;

    pub fn selected_text() -> Option<String> {
        std::env::var("LUMIGLOSS_FAKE_SELECTION").ok()
    }
    /// 其它平台由调用方用 Tauri 的显示器信息代替。
    pub fn displays() -> Vec<Display> {
        Vec::new()
    }
    pub fn cursor_point() -> Option<(f64, f64)> {
        None
    }
    /// 开发调试：用 ImageMagick 截取整个 X 屏幕。
    pub fn grab_screen(d: &Display) -> anyhow::Result<Shot> {
        let path = shot_path(d);
        // 只截这一块显示器（多显示器时 X 根窗口包含所有屏幕）
        let crop = format!("{}x{}+{}+{}", (d.w * d.scale) as i64, (d.h * d.scale) as i64, (d.x * d.scale) as i64, (d.y * d.scale) as i64);
        let st = std::process::Command::new("import").args(["-window", "root", "-crop", &crop, "+repage"]).arg(&path).status()?;
        if !st.success() {
            anyhow::bail!("截屏失败");
        }
        let png = std::fs::read(&path)?;
        let _ = std::fs::remove_file(&path);
        Ok(Shot { png, width: d.w, height: d.h, windows: Vec::new() })
    }
    /// 开发调试：不弹对话框，直接存到默认目录。
    pub fn save_dialog(dir: &Path, name: &str) -> Option<std::path::PathBuf> {
        Some(dir.join(name))
    }
    pub fn screenshot_dir() -> std::path::PathBuf {
        std::env::var_os("LUMIGLOSS_SAVE_DIR").map(std::path::PathBuf::from)
            .or_else(dirs::picture_dir).unwrap_or_else(std::env::temp_dir)
    }
    /// 开发调试：没有系统剪贴板时，写到 LUMIGLOSS_CAPTURE_OUT 指定的文件。
    pub fn set_clipboard_png(png: &[u8]) -> anyhow::Result<()> {
        if let Ok(p) = std::env::var("LUMIGLOSS_CAPTURE_OUT") {
            std::fs::write(p, png)?;
        }
        Ok(())
    }
    pub fn raise_overlay(_ns_window: *mut std::ffi::c_void, _frame: [f64; 4]) {}
    pub fn ocr_vision(_path: &Path) -> anyhow::Result<Vec<OcrLine>> {
        anyhow::bail!("系统文字识别仅支持 macOS")
    }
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
        false
    }
    pub fn settings_window_frame() -> Option<([f64; 4], bool)> {
        None
    }
    pub fn mouse_down() -> bool {
        false
    }
}

pub use imp::*;

/// 本地时间，格式「2026-11-30 10.23.45」（与 macOS 截屏文件名一致；文件名里不能有冒号）。
pub fn local_timestamp() -> String {
    #[cfg(unix)]
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!("{:04}-{:02}-{:02} {:02}.{:02}.{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
    }
    #[cfg(windows)]
    {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!("{:04}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
}

/// PNG 编码（快速压缩：截图复制时几十毫秒内完成）。
pub fn encode_png(img: &image::RgbaImage) -> anyhow::Result<Vec<u8>> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::ImageEncoder;
    let mut out = Vec::new();
    // Up 过滤 + 快速压缩：屏幕截图大块同色，这样编码最快（4K 截屏几十毫秒），体积也只有几 MB
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Up)
        .write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8)?;
    Ok(out)
}

/// 截图写入剪贴板。
#[cfg(not(windows))]
pub fn set_clipboard_image(img: &image::RgbaImage) -> anyhow::Result<()> {
    set_clipboard_png(&encode_png(img)?)
}

/// 系统内置文字识别（macOS：Apple Vision）。
#[cfg(not(windows))]
pub fn ocr_system(img: &image::RgbaImage) -> anyhow::Result<Vec<OcrLine>> {
    let path = std::env::temp_dir().join(format!("lumigloss-ocr-{}.png", std::process::id()));
    std::fs::write(&path, encode_png(img)?)?;
    let r = ocr_vision(&path);
    let _ = std::fs::remove_file(&path);
    r
}

#[cfg(not(windows))]
pub fn os_build() -> u32 {
    0
}

/// 用于推理的核心数：Apple 芯片只算性能核，其它平台算物理核（超线程对矩阵运算没有帮助）。
#[cfg(not(windows))]
pub fn perf_cores() -> Option<usize> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/sbin/sysctl")
            .args(["-n", "hw.perflevel0.physicalcpu"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<usize>().ok())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let s = std::fs::read_to_string("/proc/cpuinfo").ok()?;
        let mut cores = std::collections::HashSet::new();
        let mut phys = String::new();
        for line in s.lines() {
            if let Some(v) = line.strip_prefix("physical id") {
                phys = v.trim_start_matches([' ', '\t', ':']).to_string();
            } else if let Some(v) = line.strip_prefix("core id") {
                cores.insert(format!("{phys}/{}", v.trim_start_matches([' ', '\t', ':'])));
            }
        }
        (!cores.is_empty()).then_some(cores.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(text: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> OcrLine {
        OcrLine { text: text.into(), x0, y0, x1, y1 }
    }

    #[test]
    fn layout_paragraphs() {
        let lines = vec![
            l("Transformers have become the dominant", 10.0, 10.0, 500.0, 30.0),
            l("architecture for sequence modeling.", 10.0, 36.0, 300.0, 56.0),
            l("We find that scaling the number of", 10.0, 90.0, 500.0, 110.0),
            l("parameters alone is not enough.", 10.0, 116.0, 420.0, 136.0),
        ];
        assert_eq!(
            layout_text(lines),
            "Transformers have become the dominant\narchitecture for sequence modeling.\n\nWe find that scaling the number of\nparameters alone is not enough."
        );
    }

    fn disp(id: u32, x: f64, y: f64, w: f64, h: f64, scale: f64) -> Display {
        Display { id, x, y, w, h, work: [x, y + 25.0, w, h - 25.0], scale, main: id == 1 }
    }

    #[test]
    fn multi_display_lookup() {
        // 主屏 Retina 1512×982（2x），左边一块 1920×1080 外接屏（1x），上方再一块 2560×1440（2x）
        let list = vec![
            disp(1, 0.0, 0.0, 1512.0, 982.0, 2.0),
            disp(2, -1920.0, -98.0, 1920.0, 1080.0, 1.0),
            disp(3, -300.0, -1440.0, 2560.0, 1440.0, 2.0),
        ];
        assert_eq!(display_at(&list, 700.0, 500.0).unwrap().id, 1);
        assert_eq!(display_at(&list, -10.0, 500.0).unwrap().id, 2);   // 左边的扩展屏（负坐标）
        assert_eq!(display_at(&list, 100.0, -20.0).unwrap().id, 3);   // 上方的扩展屏
        assert_eq!(display_at(&list, -1000.0, 1000.0).unwrap().id, 2); // 落在缝隙里：取最近的屏幕
        assert!(display_at(&[], 0.0, 0.0).is_none());
    }

    #[test]
    fn clamp_on_extended_display() {
        // 窗口要放在左侧扩展屏的右下角附近：应被限制在该屏的可用区域内
        let work = [-1920.0, -73.0, 1920.0, 1055.0];
        let (x, y) = clamp_into(work, -100.0, 900.0, 460.0, 300.0);
        assert_eq!((x, y), (-468.0, 674.0));
        let (x, y) = clamp_into(work, -5000.0, -5000.0, 460.0, 300.0);
        assert_eq!((x, y), (-1912.0, -65.0));
    }

    #[test]
    fn layout_same_row_merge() {
        let lines = vec![l("深度学习", 10.0, 10.0, 80.0, 30.0), l("模型", 85.0, 11.0, 130.0, 29.0)];
        assert_eq!(layout_text(lines), "深度学习模型");
    }
}
