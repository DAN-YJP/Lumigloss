// 截图遮罩：工具栏：画笔、白色覆盖、撤销、取消、保存、复制
//
// 两种模式：
//   截图（copy）：完整的框选 / 标注工具
//     框选前：放大镜显示光标附近像素、坐标和颜色；悬停自动识别窗口，单击即选中该窗口
//     框选后：区域固定，可拖动移动、拖动 8 个控制点调整大小；工具栏：画笔、白色覆盖、撤销、取消、复制
//     快捷键：Esc 取消 · 回车 / 双击 完成 · ⌘Z 撤销 · ⌘C 复制 · P 画笔 · W 白色覆盖
//   截图翻译（translate）：极简，只框选。松开鼠标立即识别翻译；单击窗口 = 翻译整个窗口；Esc / 右键取消
"use strict";
// 页面报错写进 lumigloss.log
window.addEventListener("error", (e) => window.__TAURI__ && window.__TAURI__.core.invoke("js_log", { msg: `${e.message} @${e.filename}:${e.lineno}` }));
window.addEventListener("unhandledrejection", (e) => window.__TAURI__ && window.__TAURI__.core.invoke("js_log", { msg: `unhandled: ${e.reason && (e.reason.stack || e.reason)}` }));

const T = window.__TAURI__;
const invoke = (c, a) => T.core.invoke(c, a);
const listen = (ev, fn) => T.event.listen(ev, (e) => fn(e.payload));

const ICON = {
  pen: '<path d="M4 20l4.2-1 10.3-10.3a2.1 2.1 0 0 0-3-3L5.2 16 4 20z"/><path d="M13.5 6.5l3 3"/>',
  cover: '<rect x="3.5" y="5" width="17" height="14" rx="2"/><rect x="7" y="8.5" width="10" height="7" rx="1" fill="currentColor" stroke="none"/>',
  undo: '<path d="M9 14L4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>',
  cancel: '<path d="M6 6l12 12M18 6L6 18"/>',
  copy: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
  save: '<path d="M12 4v11m0 0-4.5-4.5M12 15l4.5-4.5"/><path d="M5 15.5V18a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-2.5"/>',
};
const svg = (n, s = 18) => `<svg width="${s}" height="${s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">${ICON[n]}</svg>`;
const COLORS = ["#FF3B30", "#FFCC00", "#34C759", "#0A84FF", "#FFFFFF", "#1D1D1F"];
const PEN_SIZES = [2, 4, 7];
const HANDLE = 4;            // 控制点半径
const ACCENT = "#0A84FF";    // 选框颜色（与界面强调色一致）

const $ = (id) => document.getElementById(id);
const view = $("view");
const ctx = view.getContext("2d");
let W = innerWidth, H = innerHeight, DPR = devicePixelRatio || 1;

const S = {
  mode: "copy", img: null, scale: 1, windows: [],
  pixels: null,              // 原图像素（取色、放大镜）
  sel: null,                 // {x,y,w,h} 逻辑像素
  state: "idle",             // idle / selecting / selected / moving / resizing / drawing
  start: null, origin: null, handle: null, hoverWin: null,
  tool: null, color: COLORS[0], penSize: PEN_SIZES[1],
  ops: [], cur: null, annot: null, mouse: { x: -1, y: -1 }, busy: false,
};

// ------------------------------------------------------------------ 初始化
// macOS：每次截图新建遮罩窗口，页面加载完立即开始这一轮。
// Windows：遮罩窗口常驻、反复使用：每轮由后端发 capture-begin 开始，capture-end 结束（清空画面）。
async function init() {
  // 多显示器协同：别的屏开始框选时清掉本屏选区；光标移到别的屏时隐藏本屏的放大镜和提示
  listen("capture-claim", (label) => { if (label !== S.label && (S.sel || S.state !== "idle")) resetSelection(); });
  listen("capture-active", (label) => {
    if (!S.label) return;
    S.active = label === S.label;
    if (!S.active) S.mouse = { x: -1, y: -1 };
    render();
  });
  listen("capture-begin", () => session());
  listen("capture-end", clearSession);
  if (await invoke("capture_pending")) session();
}

async function session() {
  try {
    await load();
  } catch (e) {
    // 只放弃这一块屏，其它显示器上的截图照常
    return invoke("capture_fail", { reason: String(e && (e.message || e)) });
  }
}

/** 一轮结束：丢掉截图、清空画面（常驻窗口隐藏前要先画成透明，下次显示时才不会闪出上一次的截图）。 */
function clearSession() {
  S.img = null; S.pixels = null;
  S.sel = null; S.ops = []; S.cur = null; S.annot = null; S.state = "idle"; S.hoverWin = null; S.busy = false;
  S.tool = null; S.mouse = { x: -1, y: -1 };
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, view.width, view.height);
  for (const id of ["loupe", "size", "bar", "sub"]) $(id).style.display = "none";
  $("hint").style.opacity = 0;
}

async function load() {
  const info = await invoke("capture_info");
  if (info.session != null && info.session === S.session) return; // 这一轮已经在加载（启动时询问和事件可能同时到达）
  S.session = info.session;
  clearSession();
  S.live = !!info.live;        // Windows：所有屏的遮罩同时显示，只有光标所在的屏变暗
  S.mode = info.mode;
  S.label = info.label;        // 每块显示器一个遮罩窗口
  S.active = !!info.active;    // 光标是否在这块屏上
  S.quick = info.mode !== "copy";   // 截图翻译 / 公式识别：框选完直接识别，不显示任何工具
  $("hint").textContent = info.mode === "formula" ? "拖动框选公式 · Esc 取消"
    : S.quick ? "拖动框选要翻译的文字，单击窗口翻译整个窗口 · Esc 取消" : "拖动框选区域，单击选择窗口 · 右键 / Esc 取消";
  if (S.quick) document.body.classList.add("quick");
  S.windows = info.windows || [];
  // 窗口还没显示时 innerWidth 可能是 0，尺寸以后端给的显示器大小为准
  W = info.width || innerWidth; H = info.height || innerHeight;
  const buf = await invoke("capture_image");
  // macOS 上是 ArrayBuffer；IPC 回退到 JSON 时（如 Linux 调试）是数字数组
  const bytes = buf instanceof ArrayBuffer ? new Uint8Array(buf) : Uint8Array.from(buf);
  const bmp = bytes[0] === 0x42 && bytes[1] === 0x4d;
  const blob = new Blob([bytes], { type: bmp ? "image/bmp" : "image/png" });
  const img = new Image();
  img.src = URL.createObjectURL(blob);   // blob: 与页面同源，画布不会被「污染」，可以导出
  await img.decode();
  if (S.session !== info.session) return; // 解码期间这一轮已经结束
  S.img = img;
  S.scale = img.naturalWidth / W;
  buildBar();
  resize();
  render();
  await invoke("capture_show");
  // 截图工具才需要：取色 / 放大镜用的原图像素（画面显示出来以后再准备，不拖慢出现速度）
  if (!S.quick) setTimeout(() => preparePixels(info.session), 0);
}

function preparePixels(sess) {
  if (!S.img || S.session !== sess) return;
  const img = S.img;
  // 原图像素：取色、放大镜
  const pc = document.createElement("canvas");
  pc.width = img.naturalWidth; pc.height = img.naturalHeight;
  const pctx = pc.getContext("2d", { willReadFrequently: true });
  pctx.drawImage(img, 0, 0);
  S.pixels = pctx;
  render();
}

function resize() {
  if (innerWidth > 0 && innerHeight > 0) { W = innerWidth; H = innerHeight; }
  DPR = devicePixelRatio || 1;
  view.width = Math.round(W * DPR); view.height = Math.round(H * DPR);
  S.annot = null;
}
// 遮罩移到缩放比例不同的屏幕上时（Retina ↔ 普通屏），devicePixelRatio 会变，需要重建画布
function watchDpr() {
  const mq = matchMedia(`(resolution: ${devicePixelRatio}dppx)`);
  mq.addEventListener("change", () => {
    if (S.img) { resize(); render(); }
    watchDpr();
  }, { once: true });
}
watchDpr();

addEventListener("resize", () => {
  if (!S.img || innerWidth <= 0) return;
  resize();
  S.scale = S.img.naturalWidth / W;
  render();
});

// ------------------------------------------------------------------ 绘制
const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
const norm = (a, b) => ({ x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) });
const inside = (r, p) => r && p.x >= r.x && p.y >= r.y && p.x <= r.x + r.w && p.y <= r.y + r.h;

/** 把标注画到 c 上。坐标映射：逻辑 (x,y) → ((x-ox)*s, (y-oy)*s)。preview：屏幕上显示（给白色覆盖加一圈虚线边框，导出时不画）。 */
function drawOps(c, ops, ox, oy, s, preview = false) {
  for (const op of ops) {
    if (!op.pts.length) continue;
    if (op.type === "cover") {
      // 白色覆盖：不透明纯白矩形，向外取整到整像素——边缘没有半透明的抗锯齿像素，不会透出底下的内容
      const [a, b] = [op.pts[0], op.pts[op.pts.length - 1]];
      const x0 = Math.floor((Math.min(a.x, b.x) - ox) * s), y0 = Math.floor((Math.min(a.y, b.y) - oy) * s);
      const x1 = Math.ceil((Math.max(a.x, b.x) - ox) * s), y1 = Math.ceil((Math.max(a.y, b.y) - oy) * s);
      c.save();
      c.globalAlpha = 1; c.globalCompositeOperation = "source-over";
      c.fillStyle = "#FFFFFF";
      c.fillRect(x0, y0, x1 - x0, y1 - y0);
      if (preview) {
        c.strokeStyle = "rgba(0, 0, 0, 0.28)"; c.lineWidth = Math.max(1, s * 0.75); c.setLineDash([4 * s, 3 * s]);
        c.strokeRect(x0 + 0.5, y0 + 0.5, x1 - x0 - 1, y1 - y0 - 1);
      }
      c.restore();
      continue;
    }
    const path = (g) => {
      g.beginPath();
      const p0 = op.pts[0];
      g.moveTo((p0.x - ox) * s, (p0.y - oy) * s);
      if (op.pts.length === 1) g.lineTo((p0.x - ox) * s + 0.01, (p0.y - oy) * s);
      for (let i = 1; i < op.pts.length; i++) g.lineTo((op.pts[i].x - ox) * s, (op.pts[i].y - oy) * s);
    };
    c.save();
    c.strokeStyle = op.color; c.lineWidth = op.size * s; c.lineCap = "round"; c.lineJoin = "round";
    path(c); c.stroke();
    c.restore();
  }
}

function annotLayer() {
  // 已完成的标注缓存成一层，拖动画笔时只重画当前这一笔
  if (!S.annot) {
    const a = document.createElement("canvas");
    a.width = view.width; a.height = view.height;
    drawOps(a.getContext("2d"), S.ops, 0, 0, DPR, true);
    S.annot = a;
  }
  return S.annot;
}

function render() {
  if (!S.img) return;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.imageSmoothingEnabled = true;
  ctx.drawImage(S.img, 0, 0, view.width, view.height);
  const r = S.sel || (S.state === "idle" ? S.hoverWin : null);
  if (S.sel) {
    ctx.save();
    ctx.beginPath(); ctx.rect(S.sel.x * DPR, S.sel.y * DPR, S.sel.w * DPR, S.sel.h * DPR); ctx.clip();
    ctx.drawImage(annotLayer(), 0, 0);
    if (S.cur) drawOps(ctx, [S.cur], 0, 0, DPR, true);
    ctx.restore();
  }
  // Windows：所有屏的遮罩同时显示，光标不在的屏只显示原样截图（看起来没变化），光标在哪块屏哪块屏变暗
  if (S.live && !S.active && !S.sel && S.state === "idle") { updateChrome(); return; }
  // 遮罩
  ctx.fillStyle = "rgba(0,0,0,0.42)";
  ctx.beginPath();
  ctx.rect(0, 0, view.width, view.height);
  if (r) ctx.rect(r.x * DPR, r.y * DPR, r.w * DPR, r.h * DPR);
  ctx.fill("evenodd");
  if (r) {
    ctx.strokeStyle = S.quick ? "#0A84FF" : S.sel ? ACCENT : "rgba(10,132,255,0.9)";
    ctx.lineWidth = (S.sel ? 1.5 : 3) * DPR;
    ctx.strokeRect(r.x * DPR, r.y * DPR, r.w * DPR, r.h * DPR);
  }
  if (S.sel && S.state !== "selecting" && !S.quick) {
    ctx.fillStyle = ACCENT;
    for (const h of handles(S.sel)) {
      ctx.beginPath(); ctx.arc(h.x * DPR, h.y * DPR, HANDLE * DPR, 0, Math.PI * 2); ctx.fill();
    }
  }
  updateChrome();
}

function handles(r) {
  const { x, y, w, h } = r;
  return [
    { id: "nw", x, y }, { id: "n", x: x + w / 2, y }, { id: "ne", x: x + w, y },
    { id: "e", x: x + w, y: y + h / 2 }, { id: "se", x: x + w, y: y + h }, { id: "s", x: x + w / 2, y: y + h },
    { id: "sw", x, y: y + h }, { id: "w", x, y: y + h / 2 },
  ];
}
const CURSORS = { nw: "nwse-resize", se: "nwse-resize", ne: "nesw-resize", sw: "nesw-resize", n: "ns-resize", s: "ns-resize", e: "ew-resize", w: "ew-resize" };
function hitHandle(p) {
  if (!S.sel) return null;
  const hh = handles(S.sel).find((h) => Math.abs(h.x - p.x) <= HANDLE + 4 && Math.abs(h.y - p.y) <= HANDLE + 4);
  return hh ? hh.id : null;
}

// ------------------------------------------------------------------ 放大镜、尺寸、工具栏
function updateChrome() {
  const m = S.mouse;
  const showLoupe = !S.quick && m.x >= 0 && ["idle", "selecting", "resizing"].includes(S.state);
  const loupe = $("loupe");
  loupe.style.display = showLoupe ? "block" : "none";
  $("hint").style.opacity = S.active && S.state === "idle" && !S.sel ? 1 : 0;
  if (showLoupe) drawLoupe(m);
  const size = $("size");
  if (S.sel) {
    size.style.display = "block";
    size.textContent = `${Math.round(S.sel.w * S.scale)} × ${Math.round(S.sel.h * S.scale)}`;
    const top = S.sel.y > 24 ? S.sel.y - 24 : S.sel.y + 6;
    size.style.left = `${clamp(S.sel.x, 4, W - 90)}px`;
    size.style.top = `${top}px`;
  } else size.style.display = "none";
  placeBar();
}

function drawLoupe(m) {
  if (!S.pixels) return; // 还在准备（画面刚出现的几十毫秒内）
  const c = $("loupe-c").getContext("2d");
  const s = S.scale, cols = 19, rows = 14, z = 16; // 19×14 个物理像素，每个放大成 16×16（画布 304×224）
  const px = Math.round(m.x * s), py = Math.round(m.y * s);
  c.imageSmoothingEnabled = false;
  c.fillStyle = "#000"; c.fillRect(0, 0, 304, 224);
  c.drawImage(S.pixels.canvas, px - (cols >> 1), py - (rows >> 1), cols, rows, 0, 0, cols * z, rows * z);
  c.fillStyle = "rgba(10,132,255,0.35)";
  c.fillRect(0, (rows >> 1) * z, 304, z); c.fillRect((cols >> 1) * z, 0, z, 224);
  c.strokeStyle = "#fff"; c.lineWidth = 2; c.strokeRect((cols >> 1) * z, (rows >> 1) * z, z, z);
  const d = S.pixels.getImageData(clamp(px, 0, S.pixels.canvas.width - 1), clamp(py, 0, S.pixels.canvas.height - 1), 1, 1).data;
  const hex = "#" + [d[0], d[1], d[2]].map((v) => v.toString(16).padStart(2, "0")).join("").toUpperCase();
  const pos = S.state === "selecting" && S.sel ? `${Math.round(S.sel.w * s)} × ${Math.round(S.sel.h * s)}` : `${px}, ${py}`;
  $("loupe-info").innerHTML = `${pos}<br><b style="background:${hex}" title="${hex}"></b>RGB ${d[0]},${d[1]},${d[2]}`;
  const lw = 152, lh = 112 + 40;
  let lx = m.x + 18, ly = m.y + 22;
  if (lx + lw > W - 4) lx = m.x - lw - 18;
  if (ly + lh > H - 4) ly = m.y - lh - 18;
  const lo = $("loupe");
  lo.style.left = `${lx}px`; lo.style.top = `${ly}px`;
}

function buildBar() {
  const mac = /Macintosh|Mac OS X/.test(navigator.userAgent);
  document.querySelectorAll("#bar button").forEach((b) => {
    if (!mac && b.title.includes("⌘")) b.title = b.title.replace("⌘", "Ctrl+");
    b.innerHTML = svg(b.dataset.tool || b.dataset.act);
    b.onmousedown = (e) => e.stopPropagation();
    b.onclick = (e) => {
      e.stopPropagation();
      if (b.dataset.tool) return setTool(S.tool === b.dataset.tool ? null : b.dataset.tool);
      const a = b.dataset.act;
      if (a === "undo") undo();
      else done(a);
    };
  });
  $("sub").onmousedown = (e) => e.stopPropagation();
  document.querySelector('#bar [data-act="copy"]').classList.add("primary");
}

function setTool(t) {
  S.tool = t;
  document.querySelectorAll("#bar [data-tool]").forEach((b) => b.classList.toggle("on", b.dataset.tool === t));
  const sub = $("sub");
  if (t === "pen") {
    sub.innerHTML = PEN_SIZES.map((s) => `<button class="dot ${s === S.penSize ? "on" : ""}" data-size="${s}"><span style="width:${s + 3}px;height:${s + 3}px"></span></button>`).join("")
      + "<i></i>" + COLORS.map((c) => `<button class="sw ${c === S.color ? "on" : ""}" data-color="${c}" style="background:${c}"></button>`).join("");
  } else sub.innerHTML = "";  // 白色覆盖没有选项
  sub.querySelectorAll("button").forEach((b) => (b.onclick = (e) => {
    e.stopPropagation();
    if (b.dataset.color) S.color = b.dataset.color;
    if (b.dataset.size) S.penSize = +b.dataset.size;
    setTool(S.tool);
  }));
  view.style.cursor = t ? "crosshair" : "default";
  placeBar();
}

function placeBar() {
  const bar = $("bar"), sub = $("sub");
  const show = !S.quick && S.sel && ["selected", "drawing"].includes(S.state);
  bar.style.display = show ? "flex" : "none";
  const hasSub = show && sub.childElementCount > 0;
  sub.style.display = hasSub ? "flex" : "none";
  if (!show) return;
  document.querySelector('#bar [data-act="undo"]').disabled = !S.ops.length;
  const bw = bar.offsetWidth, bh = bar.offsetHeight, gap = 8;
  const r = S.sel;
  let x = clamp(r.x + r.w - bw, 4, W - bw - 4);
  let y = r.y + r.h + gap;
  const subH = hasSub ? sub.offsetHeight + 6 : 0;
  if (y + bh + subH > H - 4) y = r.y - bh - gap - subH;                 // 下方放不下就放上方
  if (y < 4) y = clamp(r.y + r.h - bh - gap - subH, 4, H - bh - 4);  // 都放不下就放进选区内
  bar.style.left = `${x}px`; bar.style.top = `${y}px`;
  if (hasSub) {
    sub.style.left = `${clamp(x, 4, W - sub.offsetWidth - 4)}px`;
    sub.style.top = `${y + bh + 6}px`;
  }
}

// ------------------------------------------------------------------ 鼠标
function pt(e) { return { x: clamp(e.clientX, 0, W), y: clamp(e.clientY, 0, H) }; }

view.addEventListener("mousedown", (e) => {
  if (S.busy) return;
  if (e.button === 2) return;
  const p = pt(e);
  if (!S.sel) {
    S.state = "selecting"; S.start = p;
    invoke("capture_claim");
    invoke("capture_lock", { locked: true }); // 开始框选：遮罩固定在这块屏
  } else {
    const h = hitHandle(p);
    if (h) { S.state = "resizing"; S.handle = h; S.origin = { ...S.sel }; S.start = p; }
    else if (inside(S.sel, p) && S.tool) {
      S.state = "drawing";
      S.cur = { type: S.tool, color: S.color, size: S.penSize, pts: [p] };
    } else if (inside(S.sel, p)) { S.state = "moving"; S.origin = { ...S.sel }; S.start = p; }
    else if (!S.ops.length) { S.sel = null; S.state = "selecting"; S.start = p; invoke("capture_claim"); } // 还没标注：选区外拖动重新框选
  }
  render();
});

addEventListener("mousemove", (e) => {
  const p = pt(e);
  S.mouse = p;
  S.active = true;
  switch (S.state) {
    case "idle":
      S.hoverWin = S.windows.map(([x, y, w, h]) => ({ x, y, w, h })).find((r) => inside(r, p)) || null;
      break;
    case "selecting":
      if (Math.abs(p.x - S.start.x) + Math.abs(p.y - S.start.y) > 3) S.sel = norm(S.start, p);
      break;
    case "moving": {
      const o = S.origin;
      S.sel = { ...o, x: clamp(o.x + p.x - S.start.x, 0, W - o.w), y: clamp(o.y + p.y - S.start.y, 0, H - o.h) };
      S.annot = null;
      break;
    }
    case "resizing": {
      const o = S.origin, h = S.handle;
      let x0 = o.x, y0 = o.y, x1 = o.x + o.w, y1 = o.y + o.h;
      if (h.includes("w")) x0 = p.x;
      if (h.includes("e")) x1 = p.x;
      if (h.includes("n")) y0 = p.y;
      if (h.includes("s")) y1 = p.y;
      S.sel = norm({ x: x0, y: y0 }, { x: x1, y: y1 });
      break;
    }
    case "drawing":
      if (S.cur.type === "cover") S.cur.pts[1] = { x: clamp(p.x, S.sel.x, S.sel.x + S.sel.w), y: clamp(p.y, S.sel.y, S.sel.y + S.sel.h) }; // 矩形：只记起点和终点
      else S.cur.pts.push(p);
      break;
    case "selected": {
      const h = hitHandle(p);
      view.style.cursor = h ? CURSORS[h] : inside(S.sel, p) ? (S.tool ? "crosshair" : "move") : "default";
      break;
    }
  }
  render();
});

addEventListener("mouseup", (e) => {
  if (e.button === 2) return;
  const p = pt(e);
  if (S.state === "selecting") {
    if (!S.sel || S.sel.w < 4 || S.sel.h < 4) {
      // 单击：选中光标下的窗口；没有窗口时，截图模式选整个屏幕，截图翻译模式忽略这次单击
      const win = S.windows.map(([x, y, w, h]) => ({ x, y, w, h })).find((r) => inside(r, p));
      S.sel = win || (S.quick ? null : { x: 0, y: 0, w: W, h: H });
    }
    if (S.quick) {
      if (S.sel) { render(); return done(S.mode === "formula" ? "formula" : "translate"); } // 框选完立即识别
      S.state = "idle"; render(); invoke("capture_lock", { locked: false }); return;
    }
    S.state = "selected";
  } else if (S.state === "drawing") {
    const c = S.cur, b = c.pts[c.pts.length - 1];
    // 白色覆盖：太小的框（误点）不算
    if (c.type !== "cover" || (Math.abs(b.x - c.pts[0].x) >= 2 && Math.abs(b.y - c.pts[0].y) >= 2)) S.ops.push(c);
    S.cur = null; S.annot = null; S.state = "selected";
  } else if (["moving", "resizing"].includes(S.state)) {
    S.state = "selected";
  }
  render();
});

view.addEventListener("dblclick", (e) => { if (!S.quick && S.sel && inside(S.sel, pt(e))) done("copy"); });

addEventListener("contextmenu", (e) => {
  e.preventDefault();
  if (S.quick) return done("cancel");
  if (S.sel) resetSelection();
  else done("cancel");   // 本屏没有选区：取消整个截图（所有显示器）
});

addEventListener("keydown", (e) => {
  const k = e.key.toLowerCase();
  if (e.key === "Escape") return done("cancel");
  if (S.quick) return;  // 截图翻译模式没有其它快捷键
  if (e.key === "Enter" && S.sel) return done("copy");
  if ((e.metaKey || e.ctrlKey) && k === "z") return undo();
  if ((e.metaKey || e.ctrlKey) && k === "c" && S.sel) return done("copy");
  if ((e.metaKey || e.ctrlKey) && k === "s" && S.sel) { e.preventDefault(); return done("save"); }
  if (S.sel && k === "p") setTool(S.tool === "pen" ? null : "pen");
  if (S.sel && k === "w") setTool(S.tool === "cover" ? null : "cover");
  // 方向键微调选区（⇧ 一次 10px）
  if (S.sel && e.key.startsWith("Arrow")) {
    const d = e.shiftKey ? 10 : 1;
    const dx = e.key === "ArrowLeft" ? -d : e.key === "ArrowRight" ? d : 0;
    const dy = e.key === "ArrowUp" ? -d : e.key === "ArrowDown" ? d : 0;
    S.sel = { ...S.sel, x: clamp(S.sel.x + dx, 0, W - S.sel.w), y: clamp(S.sel.y + dy, 0, H - S.sel.h) };
    S.annot = null; render(); e.preventDefault();
  }
});

function resetSelection() {
  S.sel = null; S.ops = []; S.cur = null; S.annot = null; S.state = "idle"; S.hoverWin = null;
  setTool(null);
  render();
  invoke("capture_lock", { locked: false }); // 选区清掉了：遮罩重新跟随指针
}

// 鼠标离开这块屏：隐藏放大镜
document.addEventListener("mouseleave", () => { S.mouse = { x: -1, y: -1 }; S.hoverWin = null; render(); });
addEventListener("focus", () => { S.active = true; render(); });

function undo() {
  if (!S.ops.length) return;
  S.ops.pop(); S.annot = null; render();
}

// ------------------------------------------------------------------ 导出
// 输出原始像素：8 字节头（宽、高，u32 小端）+ RGBA。不在页面里编码 PNG——大选区编码要几百毫秒，
// 交给后端按需处理（识别直接用像素；复制时用快速压缩）。
function exportRaw() {
  const r = S.sel, s = S.scale;
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(r.w * s)); c.height = Math.max(1, Math.round(r.h * s));
  const g = c.getContext("2d", { willReadFrequently: true });
  g.drawImage(S.img, Math.round(r.x * s), Math.round(r.y * s), c.width, c.height, 0, 0, c.width, c.height);
  drawOps(g, S.ops, r.x, r.y, s);
  const px = g.getImageData(0, 0, c.width, c.height).data;
  const out = new Uint8Array(8 + px.length);
  const dv = new DataView(out.buffer);
  dv.setUint32(0, c.width, true); dv.setUint32(4, c.height, true);
  out.set(px, 8);
  return out;
}

async function done(action) {
  if (S.busy) return;
  S.busy = true;
  let body = new Uint8Array(0);
  try {
    if (action !== "cancel" && S.sel) body = exportRaw();
  } catch (e) {
    invoke("js_log", { msg: `export failed: ${e && e.name}: ${e && e.message}` });
  }
  // 原始二进制请求体（不经 JSON 编码），动作放在请求头里
  await T.core.invoke("capture_done", body, { headers: { "x-action": action } });
}

init();
