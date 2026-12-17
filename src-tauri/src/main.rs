// 发布版在 Windows 上不弹控制台窗口（macOS 无影响）
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    lumigloss_lib::run();
}
