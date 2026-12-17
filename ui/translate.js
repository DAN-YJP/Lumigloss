// 翻译窗口：原文 → 语言栏 → 每个模型一张可折叠的结果卡片。
"use strict";

const $ = (id) => document.getElementById(id);
const S = {
  cfg: null, services: [], enabled: [], platform: "", pinned: false,
  srcSel: "auto", tgtSel: "auto", detected: "en", resolvedTgt: "zh-hans",
  cards: {},        // sid → { el, job, text, t0, busy, stale }
};
const DEFAULT_HINT = IS_MAC ? "输入文字，回车翻译（⇧ + 回车换行）" : "输入文字，回车翻译（Shift + 回车换行）";

// ------------------------------------------------------------------ 初始化
async function init() {
  const st = await invoke("get_state");
  S.cfg = st.config; S.services = st.services; S.enabled = st.enabled; S.platform = st.platform;
  S.pinned = st.pinned; S.tgtSel = S.cfg.lang.target || "auto";
  applyTheme(S.cfg, S.platform);
  applyWindowColor(S.cfg);
  $("btn-pin").innerHTML = icon(S.pinned ? "pinOn" : "pin");
  $("btn-pin").classList.toggle("on", S.pinned);
  $("btn-settings").innerHTML = icon("gear");
  $("btn-close").innerHTML = icon("close");
  $("btn-close").onclick = () => invoke("hide_translate");
  $("src").placeholder = DEFAULT_HINT;
  $("btn-copy-src").innerHTML = icon("copy");
  $("btn-swap").innerHTML = icon("swap");
  buildCards();
  updateChips();
  fit();

  $("btn-pin").onclick = () => {
    S.pinned = !S.pinned;
    $("btn-pin").innerHTML = icon(S.pinned ? "pinOn" : "pin");
    $("btn-pin").classList.toggle("on", S.pinned);
    invoke("set_pinned", { pinned: S.pinned });
  };
  $("btn-settings").onclick = () => invoke("open_settings", {});
  $("btn-copy-src").onclick = (e) => { e.stopPropagation(); copyText($("src").value, e.currentTarget); };
  $("btn-swap").onclick = swap;
  $("chip-src").onclick = (e) => openMenu(e.currentTarget, [["auto", "自动检测"], null, ...LANGS], S.srcSel, (v) => { S.srcSel = v; translateAll(); });
  $("chip-tgt").onclick = (e) => openMenu(e.currentTarget, [["auto", "自动（中⇄英）"], null, ...LANGS], S.tgtSel, (v) => { S.tgtSel = v; translateAll(); });

  const src = $("src");
  src.addEventListener("input", () => { autosize(); });
  src.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); translateAll(); }
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") { closeMenu(); invoke("hide_translate"); }
  });

  listen("source", (p) => {
    formulaMode(false);
    src.placeholder = p.hint || DEFAULT_HINT;
    src.value = p.text || "";
    resetCopied();
    autosize();
    translateAll();
  });
  listen("source-loading", (msg) => {
    formulaMode(false);
    invoke("cancel_all");
    src.value = ""; src.placeholder = msg; autosize();
    for (const c of Object.values(S.cards)) resetCard(c);
    setInfo("");
    fit();
  });
  // 窗口收起时清空：下次打开（新的划词 / 截图翻译）不会先看到上一次的内容
  listen("reset", () => {
    formulaMode(false);
    invoke("cancel_all");
    closeMenu();
    src.value = ""; src.placeholder = DEFAULT_HINT;
    resetCopied();
    for (const c of Object.values(S.cards)) { resetCard(c); c.stale = true; }
    S.srcSel = "auto"; S.tgtSel = S.cfg.lang.target || "auto";
    setInfo(""); updateChips(); autosize();
  });
  listen("engine", onEngine);
  listen("formula", onFormula);
  $("fx-src").addEventListener("input", () => { renderFormula($("fx-src").value); sizeFx(); });
  document.querySelectorAll(".fx-actions [data-fmt]").forEach((b) => (b.onclick = (e) => copyFormula(b.dataset.fmt, e.currentTarget)));
  listen("services-changed", (list) => { S.services = list; S.enabled = list.filter((s) => s.enabled).map((s) => s.id); buildCards(); if (src.value.trim()) translateAll(); });
  listen("config-changed", (cfg) => { S.cfg = cfg; applyTheme(cfg, S.platform); applyWindowColor(cfg); autosize(); });
  listen("window-shown", () => { closeMenu(); resetCopied(); autosize(); setTimeout(() => src.focus(), 30); });
  listen("focus-input", () => { formulaMode(false); src.focus(); src.select(); });

  new ResizeObserver(fit).observe($("tw"));
  // 窗口宽度变化（包括刚显示时）后重新计算原文框高度
  let lastW = 0;
  new ResizeObserver(() => {
    const w = src.clientWidth;
    if (w !== lastW) { lastW = w; autosize(); }
  }).observe(src);
}

// ------------------------------------------------------------------ 结果卡片
function svcById(id) { return S.services.find((s) => s.id === id); }

function buildCards() {
  const box = $("results");
  box.innerHTML = "";
  S.cards = {};
  for (const id of S.enabled) {
    const svc = svcById(id);
    if (!svc) continue;
    const el = document.createElement("div");
    el.className = "card res" + (svc.collapsed ? " collapsed" : "");
    el.innerHTML = `
      <div class="res-head">
        ${badge(svc)}<span class="name">${esc(svc.name)}</span><span class="time"></span>
        <button class="icon-btn act retry" title="重新翻译">${icon("refresh")}</button>
        <button class="icon-btn act copy" title="复制译文">${icon("copy")}</button>
        <button class="icon-btn fold" title="折叠 / 展开">${icon(svc.collapsed ? "chevronRight" : "chevron")}</button>
      </div>
      <div class="res-body"><div class="res-text"></div><div class="res-status"></div></div>`;
    const card = { id, el, job: 0, text: "", t0: 0, busy: false, stale: true, collapsed: !!svc.collapsed };
    el.querySelector(".res-head").addEventListener("click", (e) => {
      // 用事件路径判断：复制按钮点击后会立即换成对号图标，e.target 那时已不在页面里，closest() 找不到按钮
      if (e.composedPath().some((n) => n.classList && n.classList.contains("act"))) return;
      toggleCard(card);
    });
    el.querySelector(".retry").onclick = (e) => { e.stopPropagation(); translateOne(id); };
    el.querySelector(".copy").onclick = (e) => { e.stopPropagation(); copyText(card.text, e.currentTarget); };
    el.querySelector(".res-status").addEventListener("click", (e) => {
      if (e.target.tagName === "A") invoke("open_settings", { page: "model" });
    });
    box.appendChild(el);
    S.cards[id] = card;
    resetCard(card);
  }
  fit();
}

function resetCard(c) {
  c.text = ""; c.busy = false;
  c.el.querySelector(".res-text").textContent = "";
  c.el.querySelector(".res-text").style.display = "none";
  c.el.querySelector(".time").textContent = "";
  setStatus(c, "");
}

function setStatus(c, html, spinning = false) {
  const st = c.el.querySelector(".res-status");
  st.innerHTML = html ? (spinning ? `<span class="spinner-dots">${html}</span>` : html) : "";
  st.style.display = html ? "" : "none";
  c.el.querySelector(".res-body").style.paddingBottom = html || c.text ? "10px" : "0";
  fit();
}

function setCollapsed(c, on) {
  c.collapsed = on;
  c.el.classList.toggle("collapsed", on);
  c.el.querySelector(".fold").innerHTML = icon(on ? "chevronRight" : "chevron");
  const collapsed = { ...(S.cfg.services.collapsed || {}), [c.id]: on };
  S.cfg.services.collapsed = collapsed;
  return invoke("set_config", { section: "services", key: "collapsed", value: collapsed });
}

function toggleCard(c) {
  setCollapsed(c, !c.collapsed);
  if (!c.collapsed && c.stale && $("src").value.trim()) translateOne(c.id);
  fit();
}

// ------------------------------------------------------------------ 翻译
function setInfo(s) { $("src-info").textContent = s; }

async function translateAll(only) {
  const text = $("src").value.trim();
  closeMenu();
  if (!only) for (const c of Object.values(S.cards)) { resetCard(c); c.stale = true; }
  if (!text) { setInfo(""); updateChips(); invoke("cancel_all"); return; }
  // 所有模型都折叠了就看不到任何译文：自动展开第一个
  const cards = S.enabled.map((id) => S.cards[id]).filter(Boolean);
  if (!only && cards.length && cards.every((c) => c.collapsed)) await setCollapsed(cards[0], false);
  setInfo(`${text.length} 字符`);
  const r = await invoke("translate", { text, srcSel: S.srcSel, tgtSel: S.tgtSel, only: only || null });
  S.detected = r.detected; S.resolvedTgt = r.tgt;
  updateChips();
  for (const j of r.jobs) {
    const c = S.cards[j.sid];
    if (!c) continue;
    resetCard(c);
    c.job = j.job; c.t0 = performance.now(); c.stale = false;
    if (j.immediate) { finish(c, false, j.immediate); continue; }
    c.busy = true;
    setStatus(c, j.loading ? "正在加载模型" : "翻译中", true);
  }
}

function translateOne(id) { translateAll(id); }

function onEngine(ev) {
  const c = S.cards[ev.sid];
  if (!c) return;
  if (ev.type === "status") {
    if (c.busy && !c.text) setStatus(c, ev.state === "loading" ? "正在加载模型" : "翻译中", true);
    return;
  }
  if (ev.job !== c.job) return;
  if (ev.type === "chunk") {
    if (!c.text) setStatus(c, "");
    c.text += ev.delta;
    const t = c.el.querySelector(".res-text");
    t.style.display = "";
    t.textContent = c.text;
    c.el.querySelector(".time").textContent = `${((performance.now() - c.t0) / 1000).toFixed(1)} 秒`;
    c.el.querySelector(".res-body").style.paddingBottom = "10px";
    fit();
  } else if (ev.type === "done") {
    finish(c, ev.ok, ev.msg);
  }
}

function finish(c, ok, msg) {
  c.busy = false;
  if (ok) {
    c.el.querySelector(".time").textContent = `${((performance.now() - c.t0) / 1000).toFixed(2)} 秒`;
    setStatus(c, "");
    const first = S.enabled.find((id) => !S.cards[id].collapsed);
    if (S.cfg.ui.auto_copy && first === c.id && c.text) copyText(c.text);
    return;
  }
  c.el.querySelector(".time").textContent = "";
  if (msg === "cancelled") setStatus(c, "");
  else if (msg === "unsupported") setStatus(c, "该模型只支持中英互译，可在上方切换语言或启用其它模型");
  else if (msg === "not_installed" || msg.includes("尚未下载")) setStatus(c, '模型尚未下载。<a>前往下载 →</a>');
  else setStatus(c, `<span class="err">翻译失败：${esc(msg)}</span>`);
}

// ------------------------------------------------------------------ 语言
function updateChips() {
  const has = $("src").value.trim().length > 0;
  const srcTxt = S.srcSel === "auto" ? (has ? `${LANG[S.detected] || S.detected} · 自动` : "自动检测") : (LANG[S.srcSel] || S.srcSel);
  const tgtCode = S.tgtSel === "auto" ? (has ? S.resolvedTgt : S.cfg.lang.primary) : S.tgtSel;
  $("chip-src").innerHTML = `${esc(srcTxt)}${icon("chevron", 11)}`;
  $("chip-tgt").innerHTML = `${esc(LANG[tgtCode] || tgtCode)}${icon("chevron", 11)}`;
}

function swap() {
  const src = S.srcSel === "auto" ? S.detected : S.srcSel;
  const tgt = S.resolvedTgt;
  S.srcSel = tgt; S.tgtSel = src;
  const first = S.enabled.map((id) => S.cards[id]).find((c) => c && c.text.trim());
  if (first) { $("src").value = first.text; autosize(); }
  translateAll();
}

let menuEl = null;
function openMenu(anchor, items, current, onPick) {
  closeMenu();
  menuEl = document.createElement("div");
  menuEl.className = "menu";
  menuEl.innerHTML = items.map((it) => it ? `<div data-v="${it[0]}" class="${it[0] === current ? "sel" : ""}">${esc(it[1])}</div>` : "<hr>").join("");
  document.body.appendChild(menuEl);
  const r = anchor.getBoundingClientRect();
  const mh = Math.min(300, menuEl.scrollHeight);
  const top = r.bottom + 4 + mh > window.innerHeight ? Math.max(4, r.top - mh - 4) : r.bottom + 4;
  menuEl.style.left = `${Math.max(4, Math.min(r.left, window.innerWidth - 160))}px`;
  menuEl.style.top = `${top}px`;
  menuEl.onclick = (e) => {
    const v = e.target.dataset && e.target.dataset.v;
    if (v) { closeMenu(); onPick(v); }
  };
  setTimeout(() => document.addEventListener("mousedown", outside), 0);
}
function outside(e) { if (menuEl && !menuEl.contains(e.target)) closeMenu(); }
function closeMenu() {
  if (menuEl) { menuEl.remove(); menuEl = null; }
  document.removeEventListener("mousedown", outside);
}

// ------------------------------------------------------------------ 公式识别
// 翻译窗口切换成「公式」视图：上面是渲染出来的公式（KaTeX），下面是可编辑的 LaTeX，改了实时重新渲染
function formulaMode(on) {
  document.body.classList.toggle("fx", on);
  if (!on) $("fx-time").textContent = "";
  fit();
}

function renderFormula(tex) {
  const el = $("fx-preview");
  if (!tex.trim()) { el.innerHTML = ""; return; }
  try {
    katex.render(tex, el, { displayMode: true, throwOnError: true, strict: "ignore" });
  } catch (e) {
    el.innerHTML = `<div class="fx-err">${esc(String(e.message || e).replace(/^KaTeX parse error: /, "无法渲染："))}</div>`;
  }
}

function sizeFx() {
  const ta = $("fx-src");
  ta.style.height = "auto";
  ta.style.height = `${Math.min(ta.scrollHeight + 2, 160)}px`; // +2：上下边框
  fit();
}

function onFormula(p) {
  invoke("cancel_all");
  formulaMode(true);
  const ta = $("fx-src");
  if (p.loading) {
    ta.value = "";
    $("fx-preview").innerHTML = `<div class="fx-wait spinner-dots">正在识别公式</div>`;
    $("fx-time").textContent = "";
    sizeFx();
    return;
  }
  if (p.error) {
    ta.value = "";
    $("fx-preview").innerHTML = `<div class="fx-err">识别失败：${esc(p.error)}</div>`;
    sizeFx();
    return;
  }
  ta.value = p.latex;
  renderFormula(p.latex);
  $("fx-time").textContent = `${(p.ms / 1000).toFixed(2)} 秒`;
  sizeFx();
  if (S.cfg.formula && S.cfg.formula.auto_copy && p.latex) {
    copyText(p.latex);
    $("fx-time").textContent += " · 已复制";
  }
}

function copyFormula(fmt, btn) {
  const t = $("fx-src").value.trim();
  copyText(fmt === "inline" ? `$${t}$` : fmt === "display" ? `$$\n${t}\n$$` : t, btn);
}

// ------------------------------------------------------------------ 尺寸
// 原文框高度：用隐藏的镜像元素量高度，不再把 textarea 先压成 auto（那会导致文字在流式输出时来回跳）
let mirror = null;
let srcH = 0;
function autosize() {
  const src = $("src");
  if (!mirror) {
    mirror = document.createElement("div");
    mirror.id = "src-mirror";
    $("src-card").appendChild(mirror);
  }
  mirror.style.width = `${src.clientWidth}px`;
  mirror.textContent = src.value + "\u200b";
  // 原文最多显示约 7 行（再多就在框内滚动），把空间留给译文
  const lineH = parseFloat(getComputedStyle(src).lineHeight) || 22;
  const max = Math.round(Math.min(window.screen.availHeight * 0.24, lineH * 7 + 2));
  const h = Math.min(Math.max(44, Math.ceil(mirror.getBoundingClientRect().height)), max);
  if (h !== srcH) {
    srcH = h;
    src.style.height = `${h}px`;
  }
  fit();
}

// 窗口高度 = 内容高度（由后端限制在屏幕内）；超出时只有结果区域滚动，原文区域的宽度永远不变
let fitPending = false;
let lastAsk = 0;
function fit() {
  if (fitPending) return;
  fitPending = true;
  requestAnimationFrame(async () => {
    fitPending = false;
    const res = $("results");
    const top = res.offsetTop;
    const fx = document.body.classList.contains("fx");
    const need = fx ? Math.ceil($("fx-card").offsetTop + $("fx-card").offsetHeight + 12) : Math.ceil(top + res.scrollHeight + 12);
    if (need === lastAsk) return;
    lastAsk = need;
    const applied = await invoke("fit_height", { height: need });
    res.style.maxHeight = applied && applied < need - 1 ? `${Math.max(80, applied - top - 12)}px` : "none";
  });
}

init();
