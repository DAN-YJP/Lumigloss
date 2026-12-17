// 两个窗口共用：Tauri 接口、主题、图标、快捷键显示。
"use strict";
// 页面报错写进 lumigloss.log
window.addEventListener("error", (e) => window.__TAURI__ && window.__TAURI__.core.invoke("js_log", { msg: `${e.message} @${e.filename}:${e.lineno}` }));
window.addEventListener("unhandledrejection", (e) => window.__TAURI__ && window.__TAURI__.core.invoke("js_log", { msg: `unhandled: ${e.reason && (e.reason.stack || e.reason)}` }));

const T = window.__TAURI__;
// WKWebView 的 UA 含 Macintosh；WebView2 含 Windows NT
const IS_MAC = /Macintosh|Mac OS X/.test(navigator.userAgent);
const invoke = (cmd, args = {}) => T.core.invoke(cmd, args);
const listen = (ev, fn) => T.event.listen(ev, (e) => fn(e.payload));

const ICONS = {
  pin: '<path d="M9.5 3.5h5l-.8 5.2 3.3 3.3v1.5h-4.5V20l-.5 1-.5-1v-6.5H7V12l3.3-3.3z"/>',
  pinOn: '<path d="M9.5 3.5h5l-.8 5.2 3.3 3.3v1.5h-4.5V20l-.5 1-.5-1v-6.5H7V12l3.3-3.3z" fill="currentColor"/>',
  copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="2.5"/><path d="M15.5 8.5V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v7.5a2 2 0 0 0 2 2h2.5"/>',
  check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>',
  swap: '<path d="M7 7h12m0 0-3.5-3.5M19 7l-3.5 3.5M17 17H5m0 0 3.5 3.5M5 17l3.5-3.5"/>',
  refresh: '<path d="M20 11a8 8 0 0 0-14.7-4.3M4 4v4h4M4 13a8 8 0 0 0 14.7 4.3M20 20v-4h-4"/>',
  chevron: '<path d="M7 10l5 5 5-5"/>',
  chevronRight: '<path d="M10 7l5 5-5 5"/>',
  close: '<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>',
  up: '<path d="M12 18V6m0 0-5 5m5-5 5 5"/>',
  general: '<rect x="3.5" y="4.5" width="17" height="15" rx="3"/><path d="M3.5 9h17M7 6.8h.01M9.5 6.8h.01"/>',
  keyboard: '<rect x="2.5" y="6" width="19" height="12" rx="2.5"/><path d="M6.5 10h1M10 10h1M13.5 10h1M17 10h.5M7 14h10"/>',
  text: '<path d="M4 6h16M4 12h10M4 18h16"/>',
  cpu: '<rect x="6" y="6" width="12" height="12" rx="2"/><rect x="9.5" y="9.5" width="5" height="5" rx="1"/><path d="M9 3v3M15 3v3M9 18v3M15 18v3M3 9h3M3 15h3M18 9h3M18 15h3"/>',
  lock: '<rect x="5" y="10.5" width="14" height="10" rx="2.5"/><path d="M8 10.5V8a4 4 0 0 1 8 0v2.5"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5.5M12 7.5v.5"/>',
};

function icon(name, size = 15) {
  return `<svg class="ic" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`;
}

function esc(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

const LANGS = [
  ["zh-hans", "简体中文"], ["zh-hant", "繁體中文"], ["en", "英语"], ["ja", "日语"], ["ko", "韩语"],
  ["fr", "法语"], ["de", "德语"], ["es", "西班牙语"], ["ru", "俄语"], ["it", "意大利语"],
  ["vi", "越南语"], ["th", "泰语"], ["ar", "阿拉伯语"],
];
const LANG = Object.fromEntries(LANGS);

function applyTheme(cfg, platform) {
  const t = cfg.ui.theme;
  const root = document.documentElement;
  if (t === "system") root.removeAttribute("data-theme");
  else root.setAttribute("data-theme", t);
  root.style.setProperty("--font-size", `${cfg.ui.font_size || 14}px`);
  // 只有 macOS 有窗口毛玻璃，其它平台用纯色背景
  root.classList.toggle("vibrancy", platform === "macos");
  root.classList.toggle("mac", platform === "macos");
  root.classList.toggle("win", platform === "windows");
}

// ------------------------------------------------------------------ 翻译窗口自定义颜色
const WINDOW_COLORS = [
  ["", "跟随系统"], ["#FFFFFF", "纯白"], ["#F5EEDC", "护眼米黄"], ["#E5F2E7", "豆沙绿"],
  ["#E4EEFB", "天空蓝"], ["#F8E6EB", "樱花粉"], ["#2B2B2E", "石墨"], ["#1B2233", "午夜蓝"],
];
const COLOR_VARS = ["--window", "--card", "--card-border", "--text", "--text2", "--text3", "--separator", "--hover", "--pressed", "--kbd"];

function hexRgb(h) {
  const m = /^#?([0-9a-f]{6})$/i.exec(h || "");
  if (!m) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** 按用户选的底色生成一整套颜色：浅底配深色文字，深底配浅色文字；透明度作用在窗口底色上。 */
function windowPalette(hex, alpha) {
  const rgb = hexRgb(hex);
  if (!rgb) return null;
  const [r, g, b] = rgb;
  const dark = 0.2126 * r + 0.7152 * g + 0.0722 * b < 140;
  const mix = (t) => rgb.map((v) => Math.round(v + (255 - v) * t)); // 往白色混
  const card = dark ? mix(0.07) : mix(0.55);
  const ink = dark ? "255,255,255" : "0,0,0";
  const a = Math.max(0.4, Math.min(1, alpha));
  return {
    dark,
    "--window": `rgba(${r},${g},${b},${a})`,
    "--card": `rgba(${card.join(",")},${Math.min(1, a + 0.05)})`,
    "--card-border": `rgba(${ink},0.08)`,
    "--text": dark ? "#F5F5F7" : "#1D1D1F",
    "--text2": `rgba(${ink},${dark ? 0.62 : 0.56})`,
    "--text3": `rgba(${ink},${dark ? 0.4 : 0.36})`,
    "--separator": `rgba(${ink},0.09)`,
    "--hover": `rgba(${ink},${dark ? 0.08 : 0.05})`,
    "--pressed": `rgba(${ink},${dark ? 0.13 : 0.09})`,
    "--kbd": `rgba(${ink},0.07)`,
  };
}

function applyWindowColor(cfg, el = document.documentElement) {
  for (const v of COLOR_VARS) el.style.removeProperty(v);
  el.removeAttribute("data-ink");
  const p = windowPalette(cfg.ui.bg, cfg.ui.bg_alpha ?? 0.92);
  if (!p) return;
  for (const v of COLOR_VARS) el.style.setProperty(v, p[v]);
  el.setAttribute("data-ink", p.dark ? "light" : "dark");
}

const MOD_ORDER = ["Control", "Alt", "Shift", "Super"];
const MOD_SYMBOL = IS_MAC ? { Control: "⌃", Alt: "⌥", Shift: "⇧", Super: "⌘" } : { Control: "Ctrl", Alt: "Alt", Shift: "Shift", Super: "Win" };
const KEY_NAME = { Comma: ",", Period: ".", Slash: "/", Semicolon: ";", Quote: "'", BracketLeft: "[", BracketRight: "]",
  Backslash: "\\", Minus: "-", Equal: "=", Backquote: "`", ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→" };

function hotkeyParts(s) {
  if (!s) return [];
  if (!IS_MAC) {
    // Windows：Ctrl + Alt + D
    return s.split("+").map((p) => {
      const k = p.toLowerCase();
      if (k === "control" || k === "ctrl" || k === "commandorcontrol") return "Ctrl";
      if (["super", "command", "cmd", "meta"].includes(k)) return "Win";
      if (k === "space") return "空格";
      return KEY_NAME[p] || p;
    });
  }
  return s.split("+").map((p) => {
    const k = p.toLowerCase();
    if (k === "alt" || k === "option") return "⌥";
    if (k === "shift") return "⇧";
    if (k === "control" || k === "ctrl") return "⌃";
    if (["super", "command", "cmd", "meta", "commandorcontrol"].includes(k)) return "⌘";
    if (k === "space") return "空格";
    return p;
  });
}

/** 键盘事件 → Tauri 快捷键字符串（例如 "Alt+Shift+S"）。返回 null 表示还不完整。 */
function eventToHotkey(e) {
  const mods = [];
  if (e.ctrlKey) mods.push("Control");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");
  const c = e.code;
  let key = null;
  if (/^Key[A-Z]$/.test(c)) key = c.slice(3);
  else if (/^Digit[0-9]$/.test(c)) key = c.slice(5);
  else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(c)) key = c;
  else if (c === "Space") key = "Space";
  else if (["Comma", "Period", "Slash", "Semicolon", "Quote", "BracketLeft", "BracketRight", "Backslash", "Minus", "Equal", "Backquote"].includes(c)) key = c;
  else if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Enter", "Tab"].includes(c)) key = c;
  if (!key) return { partial: mods.map((m) => MOD_SYMBOL[m]).join(" ") };
  if (!mods.length && !/^F\d+$/.test(key)) return { error: "需要组合键" };
  return { hotkey: [...MOD_ORDER.filter((m) => mods.includes(m)), key].join("+") };
}

function keycaps(s, placeholder = "点击录制") {
  const parts = hotkeyParts(s);
  if (!parts.length) return `<span class="hk-placeholder">${placeholder}</span>`;
  return parts.map((p) => `<kbd>${esc(p)}</kbd>`).join("");
}

// 复制成功后按钮短暂显示对号。原来的内容只在第一次记下（连点两次也不会把对号当成原图标），
// 窗口收起 / 重新打开、换了新原文时由 resetCopied() 立即复原（窗口隐藏期间定时器可能被系统暂停）。
function flashCopied(btn) {
  if (btn.dataset.orig === undefined) btn.dataset.orig = btn.innerHTML;
  clearTimeout(btn._copiedTimer);
  btn.innerHTML = icon("check");
  btn.classList.add("ok");
  btn._copiedTimer = setTimeout(() => restoreCopied(btn), 1200);
}

function restoreCopied(btn) {
  clearTimeout(btn._copiedTimer);
  if (btn.dataset.orig !== undefined) btn.innerHTML = btn.dataset.orig;
  btn.classList.remove("ok");
}

function resetCopied() {
  document.querySelectorAll("[data-orig]").forEach(restoreCopied);
}

async function copyText(text, btn) {
  if (!text) return;
  try { await navigator.clipboard.writeText(text); } catch (_) {
    const ta = document.createElement("textarea");
    ta.value = text; document.body.appendChild(ta); ta.select(); document.execCommand("copy"); ta.remove();
  }
  if (btn) flashCopied(btn);
}

function badge(svc, size = 16) {
  return `<span class="badge" style="width:${size}px;height:${size}px;font-size:${Math.round(size * 0.56)}px;
    background:linear-gradient(135deg, ${svc.colors[0]}, ${svc.colors[1]})">${esc(svc.badge)}</span>`;
}
