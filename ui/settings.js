// 设置窗口（macOS 系统设置风格：左侧边栏 + 右侧分组列表）。
"use strict";

// Windows 不需要额外授权，没有「权限」页
const PAGES = [
  ["general", "通用", "general"], ["hotkeys", "快捷键", "keyboard"], ["textproc", "自动化处理", "text"],
  ["model", "模型", "cpu"], ["permissions", "权限", "lock"], ["about", "关于", "info"],
].filter((p) => IS_MAC || p[0] !== "permissions");
const SYS_OCR = IS_MAC ? "Apple Vision" : "Windows OCR";
let ST = null;          // get_state 的结果
let page = "general";
const downloads = {};   // id → 最近一次进度

const cfg = () => ST.config;
async function set(section, key, value) {
  ST = await invoke("set_config", { section, key, value });
  return ST;
}

// ------------------------------------------------------------------ 小部件
function row(title, control = "", sub = "", tt = "") {
  return `<div class="row"><div class="lbl"><div class="t">${title}</div>${sub ? `<div class="s">${sub}</div>` : ""}${tt ? `<div class="tt">${tt}</div>` : ""}</div>${control}</div>`;
}
function sw(section, key, extraClass = "") {
  const on = !!cfg()[section][key];
  return `<label class="switch ${extraClass}"><input type="checkbox" data-sw="${section}.${key}" ${on ? "checked" : ""}><span></span></label>`;
}
function sel(section, key, options) {
  const v = String(cfg()[section][key]);
  return `<select data-sel="${section}.${key}">${options.map(([k, t]) => `<option value="${k}" ${String(k) === v ? "selected" : ""}>${t}</option>`).join("")}</select>`;
}
function group(rows) { return `<div class="group">${rows.join("")}</div>`; }
function h2(t) { return `<div class="h2">${t}</div>`; }

function bindControls(root) {
  root.querySelectorAll("[data-sw]").forEach((el) => {
    el.onchange = async () => {
      const [s, k] = el.dataset.sw.split(".");
      await set(s, k, el.checked);
      if (s === "textproc") preview();
    };
  });
  root.querySelectorAll("[data-sel]").forEach((el) => {
    el.onchange = async () => {
      const [s, k] = el.dataset.sel.split(".");
      const num = typeof cfg()[s][k] === "number";
      await set(s, k, num ? Number(el.value) : el.value);
    };
  });
}

// ------------------------------------------------------------------ 页面
const RENDER = {
  general() {
    return [
      h2("启动"),
      group([
        row("登录时自动启动", sw("general", "autostart")),
        row("启动时预加载翻译模型", sw("model", "preload"), "首次翻译无需等待"),
      ]),
      h2("翻译窗口"),
      group([
        row("窗口位置", sel("ui", "position", [["mouse", "跟随鼠标"], ["center", "屏幕中上方"]])),
        row("失去焦点时自动隐藏", sw("ui", "auto_hide"), "点击窗口右上角的图钉可临时置顶"),
        row("翻译完成后自动复制译文", sw("ui", "auto_copy")),
        row("公式识别后自动复制 LaTeX", sw("formula", "auto_copy")),
      ]),
      h2("外观"),
      group([
        row("主题", sel("ui", "theme", [["system", "跟随系统"], ["light", "浅色"], ["dark", "深色"]])),
        row("文字大小", sel("ui", "font_size", [12, 13, 14, 15, 16, 18, 20].map((n) => [n, `${n} pt`]))),
        row("翻译窗口颜色", swatches(), IS_MAC ? "「跟随系统」使用 macOS 原生毛玻璃；也可以选一个底色" : "「跟随系统」随浅色 / 深色主题变化；也可以选一个底色"),
        row("不透明度", `<div class="range"><input type="range" min="50" max="100" step="1" id="bg-alpha"
              value="${Math.round((cfg().ui.bg_alpha ?? 0.92) * 100)}" ${cfg().ui.bg ? "" : "disabled"}>
              <span id="bg-alpha-v">${Math.round((cfg().ui.bg_alpha ?? 0.92) * 100)}%</span></div>`, "调低后可以透出窗口下面的内容"),
        `<div class="row"><div class="color-preview" id="color-preview">
           <div class="cp-card"><div class="cp-src">Large language models are prone to hallucination.</div></div>
           <div class="cp-card"><div class="cp-head">QuickMT 中英互译 · 0.21 秒</div><div class="cp-res">大型语言模型容易产生幻觉。</div></div>
         </div></div>`,
      ]),
      h2("语言"),
      group([
        row("首选语言", sel("lang", "primary", LANGS), "外文默认翻译成首选语言"),
        row("第二语言", sel("lang", "secondary", LANGS), "原文是首选语言时，翻译成第二语言"),
      ]),
    ].join("");
  },

  hotkeys() {
    const items = [
      ["selection", "划词翻译", "选中文字后按下，自动获取选中内容并翻译"],
      ["ocr_translate", "截图翻译", "框选屏幕区域，识别文字后翻译"],
      ["formula", "公式识别", "框选屏幕上的公式，识别为 LaTeX 代码（可编辑、带渲染预览）"],
      ["screenshot_copy", "截图复制", "框选屏幕区域，复制图片到剪贴板"],
      ["show_window", "显示翻译窗口", "打开空白的翻译窗口，手动输入"],
    ];
    const failed = ST.hotkeyFailed || [];
    return group(items.map(([k, t, s]) =>
      row(t, `<button class="hk ${failed.includes(k) ? "bad" : ""}" data-hk="${k}" title="${failed.includes(k) ? "该快捷键被其它程序占用" : ""}">${keycaps(cfg().hotkeys[k])}</button>`, s)))
      + `<div class="tip">点击快捷键框后直接按下新的组合键；Esc 取消，Delete 清除。红色边框表示该组合已被其它程序占用。<br>
         ${IS_MAC ? "划词翻译优先通过「辅助功能」直接读取选中的文字，读不到时执行当前程序的「编辑 → 复制」（不模拟按键），并在之后恢复剪贴板。"
           : "划词翻译优先通过 UI Automation 直接读取选中的文字（浏览器、Office、PDF 阅读器等），读不到时等快捷键松开后模拟 Ctrl+C，并在之后原样恢复剪贴板。"}</div>`;
  },

  textproc() {
    return group([
      row("将翻译原文的「换行符」替换为「空格」", sw("textproc", "newline"), "从 PDF 复制的论文段落会被硬换行切断，开启后自动拼回一整段"),
      row("保留段落", sw("textproc", "keep_paragraphs"), "替换换行时，保留空行分隔的段落结构"),
      row("将翻译原文的代码注释符号「/*#」去掉", sw("textproc", "comments"), "去掉每行开头的 /* * # // 和结尾的 */，方便翻译代码注释"),
      row("将翻译原文的「-空格」去掉", sw("textproc", "hyphen"),
        "开启此选项后，英文句子中的「-空格」将被替换掉，例如「diminishing insignif- icant details」将被替换为「diminishing insignificant details」"),
    ]) + h2("效果预览") + `<div class="group preview"><div class="k">原文</div><div class="v src" id="pv-in"></div><hr><div class="k">处理后</div><div class="v" id="pv-out"></div></div>`;
  },

  model() {
    const list = ST.services.map((s, i) => {
      const d = downloads[s.id];
      const busy = s.downloading || (d && !d.finished);
      const btn = busy ? `<button class="btn" data-dl="cancel" data-id="${s.id}">取消</button>`
        : s.installed ? (s.bundled ? `<span class="tt">已内置</span>` : `<button class="btn" data-dl="delete" data-id="${s.id}">删除</button>`)
          : `<button class="btn primary" data-dl="download" data-id="${s.id}">下载</button>`;
      const up = i > 0 ? `<button class="icon-btn" data-up="${s.id}" title="上移（结果显示在更前面）">${icon("up")}</button>` : "";
      const prog = `<div data-prog="${s.id}">${progHTML(d, busy)}</div>`;
      return `<div class="row" style="align-items:flex-start">
        <div class="lbl">
          <div class="t" style="display:flex;align-items:center;gap:6px">${badge(s, 18)}<b>${esc(s.name)}</b>${s.speed ? `<span class="tag">${esc(s.speed)}</span>` : ""}</div>
          <div class="s">${esc(s.note)}</div>
          <div class="tt">${(s.size / 1e6).toFixed(0)} MB · 内存 ${esc(s.ram)} · ${esc(s.license)}</div>
          ${prog}
        </div>
        <div style="display:flex;flex-direction:column;align-items:flex-end;gap:8px">
          <label class="switch"><input type="checkbox" data-en="${s.id}" ${s.enabled ? "checked" : ""}><span></span></label>
          <div style="display:flex;gap:4px;align-items:center">${up}${btn}</div>
        </div></div>`;
    });
    return h2("翻译模型") + group(list)
      + `<div class="tip">打开的模型会同时翻译，结果按这里的顺序显示；在翻译窗口点击结果标题可以折叠，折叠的模型不占用 CPU。</div>`
      + h2("文字识别（OCR）")
      + group(IS_MAC ? [
        row("识别引擎", ocrEngineSelect(), "截图翻译使用的文字识别方式，都完全在本机运行"),
        row("Apple Vision（系统内置）", `<span class="tag">默认</span>`, "macOS 自带，利用神经网络引擎，速度最快，不额外占用内存"),
        row("百度飞桨 PP-OCRv5 mobile（内置模型）", ST.paddle && ST.paddle.ok ? `<span class="tt">已内置</span>` : `<span class="tt" style="color:var(--danger)">${esc((ST.paddle && ST.paddle.reason) || "不可用")}</span>`,
          "中英日混排、标点和公式符号更稳；约 21 MB 模型，单次识别约 0.2 秒，选用后常驻内存约 100–200 MB；需要 macOS 14 或更高版本，加载失败时自动改用 Apple Vision"),
        ocriaRow(),
      ] : [
        row("识别引擎", ocrEngineSelect(), "截图翻译使用的文字识别方式，都完全在本机运行"),
        row("百度飞桨 PP-OCRv5 mobile（内置模型）", ST.paddle && ST.paddle.ok ? `<span class="tag">默认</span>` : `<span class="tt" style="color:var(--danger)">${esc((ST.paddle && ST.paddle.reason) || "不可用")}</span>`,
          "中英日混排、标点和公式符号都很稳；选用时启动即加载并常驻内存（约 60–100 MB），识别一段文字约 0.1–0.3 秒"),
        ocriaRow(),
      ])
      + h2("公式识别（LaTeX）")
      + group([mfrRow()])
      + h2("运行")
      + group([
        row("下载源", sel("model", "mirror", [["hf-mirror", "hf-mirror.com（国内镜像）"], ["huggingface", "Hugging Face（海外）"], ["auto", "自动（国内镜像优先）"]]),
          "下载失败时会自动换另一个下载源重试"),
        row("空闲后释放内存", sel("model", "idle_unload_min", [[0, "从不"], [5, "5 分钟"], [15, "15 分钟"], [60, "1 小时"]]), "释放后下次翻译需要重新加载（基础模型约 0.3 秒，PLaMo 约 1 秒）"),
      ]);
  },

  permissions() {
    // 首次运行时还没有翻译模型：提示去「模型」页下载（授权和下载可以同时进行）
    const noModel = !ST.services.some((s) => s.enabled && s.usable) && !ST.services.some((s) => s.downloading || (downloads[s.id] && !downloads[s.id].finished));
    return (noModel ? `<div class="tip" style="margin:0 4px 10px;display:flex;align-items:center;gap:10px;color:var(--text)">
        <span style="flex:1">还没有翻译模型。请在「模型」页下载 QuickMT 中英互译（约 420 MB），下载时可以继续在这里授权。</span>
        <button class="btn primary" id="go-model">去下载</button></div>` : "")
      + `<div id="perm-root">${permView(PERM_STATE)}</div>`;
  },

  about() {
    return `<div class="about-head"><img src="icon.png" alt=""><div>
        <div style="font-size:20px;font-weight:700">Lumigloss</div>
        <div class="s" style="color:var(--text2);margin-top:4px">版本 ${esc(ST.version)} · GPL-3.0 开源</div>
        <div class="s" style="color:var(--text2);margin-top:6px;line-height:1.5">极简的本地划词 / 截图翻译。翻译、文字识别和公式识别都在本机完成，选中的文字、截图和译文不会上传到任何服务器；只有在下载模型时才会连接 Hugging Face 或其镜像站，模型下载完成后可以离线使用。</div>
      </div></div>`
      + h2("致谢") + group([
        row("QuickMT en↔zh", "", "", "quickmt 项目 · CC BY 4.0（int8 版本由 value-productions 转换）· 首次使用时下载"),
        row("PLaMo 3 Translate", "", "", "Built with PLaMo · Preferred Networks · PLaMo Community License（个人与学术使用免费；商业使用需向 PFN 登记，且年营收不超过 10 亿日元）· 可选下载"),
        row("PP-OCRv5", "", "", "百度飞桨 PaddleOCR · Apache-2.0"),
        row("OCRia-nano-1.5", "", "", "LlamaIndex · OCRia-nano Model License（不是开源许可证，有商业使用限制）· 可选下载，不随软件分发"
          + " · 推理代码来自 LiteParse 2.26（Apache-2.0），针对中英混排做了修改"),
        row("Pix2Text MFR 1.5", "", "", "公式识别模型 · breezedeus · MIT（int8 量化）"),
        row("KaTeX", "", "", "公式渲染预览 · MIT"),
        ...(IS_MAC ? [] : [row("Inter / Noto Sans SC", "", "", "界面字体 · SIL Open Font License 1.1")]),
        ...(IS_MAC ? [row("Apple Vision", "", "", "macOS 系统内置文字识别")] : []),
        row("Tauri / CTranslate2 / llama.cpp / ONNX Runtime", "", "", "MIT / Apache-2.0，以及其它开源组件"),
      ])
      + `<div class="tip"><a href="#" data-open="licenses">查看全部第三方许可证</a></div>`
      + `<div class="tip" style="-webkit-user-select:text;user-select:text">配置目录：<a href="#" data-open="data_dir">${esc(ST.dataDir)}</a>`
      + `<br>模型目录：<a href="#" data-open="models_dir">${esc(ST.modelsDir)}</a></div>`;
  },
};

/** 下载进度（翻译模型和 OCRia-nano 共用）。下载中只原地更新这一块，不重绘整页，
 *  否则每 0.3 秒一次的进度事件会关掉正在打开的下拉菜单、打断其它操作。 */
function progHTML(d, busy) {
  if (busy && d && d.total > 1) {
    const left = d.speed > 0 ? Math.round((d.total - d.done) / d.speed) : 0;
    return `<div class="progress"><div style="width:${(d.done / Math.max(1, d.total) * 100).toFixed(1)}%"></div></div>
      <div class="tt">${(d.done / 1e6).toFixed(0)} / ${(d.total / 1e6).toFixed(0)} MB · ${(d.speed / 1e6).toFixed(1)} MB/s · 剩余 ${left} 秒</div>`;
  }
  if (busy) return `<div class="tt">正在连接…</div>`;
  if (d && d.finished && !d.ok) {
    return `<div class="tt" style="color:var(--danger)">下载失败：${esc(d.msg)}<br>可在下方「下载源」换一个下载源后重试。</div>`;
  }
  return "";
}

function mfrRow() {
  const m = ST.mfr || {};
  const st = !m.ok ? `<span class="tt" style="color:var(--danger)">${esc(m.reason || "不可用")}</span>`
    : `<span class="tt">${m.loaded ? "已加载" : "已内置"}</span>`;
  const size = m.size ? `约 ${(m.size / 1e6).toFixed(0)} MB（${m.int8 ? "int8 量化" : "fp32"}）` : "";
  return row("Pix2Text MFR 1.5（内置模型）", st,
    `公式识别${cfg().hotkeys.formula ? `（${hotkeyParts(cfg().hotkeys.formula).join(IS_MAC ? "" : " + ")}）` : ""}：把截图里的公式识别为 LaTeX，完全在本机运行。${size}；单个公式约 0.3 秒；第一次使用时加载，之后常驻内存约 60–100 MB · breezedeus · MIT`);
}

function ocrEngineSelect() {
  const ocria = ST.ocria || {};
  const opts = [...(IS_MAC ? [["vision", `${SYS_OCR}（系统内置）`]] : []), ["paddle", "PP-OCRv5 mobile（内置模型）"],
                ["ocria", `OCRia-nano-1.5（${ocria.ok ? "已下载" : "需先下载"}）`]];
  const ok = ST.paddle && ST.paddle.ok;
  let v = cfg().ocr && cfg().ocr.engine || (IS_MAC ? "vision" : "paddle");
  if (!IS_MAC && v !== "ocria") v = "paddle";
  const disabled = (k) => (k === "paddle" && !ok) || (k === "ocria" && !ocria.ok);
  return `<select data-sel="ocr.engine">${opts.map(([k, t]) =>
    `<option value="${k}" ${k === v ? "selected" : ""} ${disabled(k) ? "disabled" : ""}>${t}</option>`).join("")}</select>`;
}

/** 可选的识别模型 OCRia-nano-1.5：许可证有使用限制，不随软件分发；用户阅读并同意许可证后下载。 */
let ocriaReview = false;   // 是否展开许可证确认面板
function ocriaRow() {
  const o = ST.ocria || {};
  const d = downloads[o.id];
  const busy = o.downloading || (d && !d.finished);
  const mb = `${((o.size || 0) / 1e6).toFixed(0)} MB`;
  let control;
  if (busy) control = `<button class="btn" data-ocria="cancel">取消</button>`;
  else if (o.installed && o.accepted) control = `<div style="display:flex;gap:6px;align-items:center"><span class="tt">${o.loaded ? "已加载" : "已下载"}</span><button class="btn" data-ocria="delete">删除</button></div>`;
  else control = `<button class="btn primary" data-ocria="review">${ocriaReview ? "收起" : "下载…"}</button>`;
  const prog = `<div data-prog="${o.id}">${progHTML(d, busy)}</div>`;
  const panel = ocriaReview && !busy && !(o.installed && o.accepted) ? `<div class="license-box">
      <b>下载前请阅读 OCRia-nano Model License</b>
      <ul>
        <li>该模型由 LlamaIndex 发布，<b>不是</b> Lumigloss 的一部分，也<b>不是</b>开源许可证授权；Lumigloss 只帮你从 Hugging Face 下载。</li>
        <li>个人使用和研究（非商业研究、教学、评测）可以免费使用。</li>
        <li>如果你（或你的雇主、所属机构）上一年度总收入或累计融资超过 200 万美元，除个人使用和研究外的任何用途都需要另行取得 LlamaIndex 的授权。</li>
        <li>不论收入多少，都不能把它用于与 LlamaIndex 竞争的文档解析、OCR 或信息提取产品 / 服务（研究除外）。</li>
        <li>再次分发模型时必须附带完整许可证，并把上述限制传达给接收者。</li>
      </ul>
      <div style="margin:6px 0 10px"><a href="#" data-ocria="license">阅读完整许可证（英文）</a>，下载后全文也会保存在模型目录里。</div>
      <label class="agree"><input type="checkbox" id="ocria-agree"> 我已阅读并同意 OCRia-nano Model License，并确认我的使用符合其中的限制</label>
      <div style="margin-top:10px;text-align:right"><button class="btn primary" data-ocria="accept" disabled>同意并下载（约 ${mb}）</button></div>
    </div>` : "";
  return `<div class="row" style="align-items:flex-start;flex-wrap:wrap">
    <div class="lbl">
      <div class="t">LlamaIndex OCRia-nano-1.5（可选下载）<span class="tag" style="margin-left:6px">极快</span></div>
      <div class="s">识别速度约为 PP-OCRv5 的 3 倍，英文同样准确；中文和中英混排略逊于 PP-OCRv5。约 ${mb} 模型，选用后常驻内存约 50–100 MB。</div>
      <div class="tt">OCRia-nano Model License：个人使用和研究免费，商业使用有限制；不随软件分发</div>
      ${prog}
    </div>${control}${panel}</div>`;
}
function bindOcria() {
  const o = ST.ocria || {};
  const agree = $("ocria-agree");
  const accept = document.querySelector('[data-ocria="accept"]');
  if (agree && accept) agree.onchange = () => { accept.disabled = !agree.checked; };
  document.querySelectorAll("[data-ocria]").forEach((b) => (b.onclick = async (e) => {
    e.preventDefault();
    const a = b.dataset.ocria;
    if (a === "review") { ocriaReview = !ocriaReview; render(); }
    else if (a === "license") invoke("open_link", { which: "ocria_license" });
    else if (a === "accept") {
      if (!agree || !agree.checked) return;
      ST = await invoke("model_action", { id: o.id, action: "accept_license" });
      ocriaReview = false;
      await modelAction(o.id, "download");
    } else if (a === "cancel" || a === "delete") await modelAction(o.id, a);
  }));
}

function swatches() {
  const cur = (cfg().ui.bg || "").toUpperCase();
  const known = WINDOW_COLORS.some(([c]) => c.toUpperCase() === cur);
  return `<div class="swatches">${WINDOW_COLORS.map(([c, name]) =>
    `<button class="swatch ${c.toUpperCase() === cur ? "on" : ""} ${c ? "" : "system"}" data-bg="${c}" title="${name}"
      style="${c ? `background:${c}` : ""}"></button>`).join("")}
    <label class="swatch custom ${cur && !known ? "on" : ""}" title="自定义颜色"
      style="${cur && !known ? `background:${cur}` : ""}"><input type="color" id="bg-custom" value="${cur || "#F5EEDC"}"></label></div>`;
}

function bindColors() {
  const prev = $("color-preview");
  if (!prev) return;
  const paint = () => {
    applyWindowColor(cfg(), prev);
    if (!cfg().ui.bg) prev.classList.add("system"); else prev.classList.remove("system");
  };
  paint();
  document.querySelectorAll(".swatch[data-bg]").forEach((b) => (b.onclick = async () => { await set("ui", "bg", b.dataset.bg); render(); }));
  const picker = $("bg-custom");
  picker.oninput = () => { cfg().ui.bg = picker.value; paint(); };       // 拖动时只更新预览
  picker.onchange = async () => { await set("ui", "bg", picker.value.toUpperCase()); render(); };
  const alpha = $("bg-alpha");
  alpha.oninput = () => { $("bg-alpha-v").textContent = `${alpha.value}%`; cfg().ui.bg_alpha = alpha.value / 100; paint(); };
  alpha.onchange = () => set("ui", "bg_alpha", alpha.value / 100);
}

// ------------------------------------------------------------------ 渲染
function renderNav() {
  $("nav").innerHTML = PAGES.map(([k, t, ic]) => `<div class="nav ${k === page ? "sel" : ""}" data-page="${k}">${icon(ic, 16)}<span>${t}</span></div>`).join("");
  $("nav").querySelectorAll(".nav").forEach((el) => (el.onclick = () => go(el.dataset.page)));
}

function render() {
  const title = PAGES.find((p) => p[0] === page)[1];
  const c = $("content");
  const scroll = c.scrollTop;
  c.innerHTML = `<div class="page"><div class="page-title" data-tauri-drag-region>${title}</div>${RENDER[page]()}</div>`;
  c.scrollTop = scroll;
  bindControls(c);
  if (page === "textproc") preview();
  if (page === "general") bindColors();
  if (page === "hotkeys") bindHotkeys();
  if (page === "model") { bindModels(); bindOcria(); }
  c.querySelectorAll("[data-open]").forEach((a) => (a.onclick = (e) => { e.preventDefault(); invoke("open_link", { which: a.dataset.open }); }));
  if (page === "permissions") {
    bindPerms(); refreshPerms();
    const g = $("go-model");
    if (g) g.onclick = () => go("model");
  }
}

function go(p) {
  page = p;
  $("content").scrollTop = 0;
  renderNav();
  render();
}

const SAMPLE = "/* We observe that removing the gating mod-\n * ule leads to diminishing insignif- icant\n * details being amplified during training. */";
async function preview() {
  const i = $("pv-in"), o = $("pv-out");
  if (!i) return;
  i.textContent = SAMPLE.replace(/\n/g, "⏎\n");
  o.textContent = await invoke("process_preview", { text: SAMPLE });
}

// ------------------------------------------------------------------ 快捷键录制
let recording = null;
function bindHotkeys() {
  document.querySelectorAll("[data-hk]").forEach((b) => (b.onclick = () => startRecord(b)));
}
function startRecord(btn) {
  stopRecord();
  recording = btn;
  btn.classList.add("rec");
  btn.innerHTML = "请按下快捷键…";
  invoke("pause_hotkeys", { paused: true });
}
function stopRecord(rerender = true) {
  if (!recording) return;
  recording = null;
  invoke("pause_hotkeys", { paused: false });
  if (rerender) setTimeout(async () => { ST = await invoke("get_state"); render(); }, 80);
}
document.addEventListener("keydown", async (e) => {
  if (!recording) return;
  e.preventDefault();
  const key = recording.dataset.hk;
  if (e.key === "Escape" && !e.metaKey && !e.altKey && !e.ctrlKey && !e.shiftKey) return stopRecord();
  if ((e.key === "Backspace" || e.key === "Delete") && !e.metaKey && !e.altKey && !e.ctrlKey && !e.shiftKey) {
    const b = recording; stopRecord(false);
    await set("hotkeys", key, ""); b.classList.remove("rec"); render();
    return;
  }
  const r = eventToHotkey(e);
  if (r.partial !== undefined) { recording.innerHTML = r.partial || "请按下快捷键…"; return; }
  if (r.error) { recording.innerHTML = r.error; return; }
  // 同一组合不能分给两个功能
  for (const k of Object.keys(cfg().hotkeys)) if (k !== key && cfg().hotkeys[k] === r.hotkey) await set("hotkeys", k, "");
  stopRecord(false);
  await set("hotkeys", key, r.hotkey);
  render();
});
window.addEventListener("blur", () => stopRecord());

// ------------------------------------------------------------------ 模型
function bindModels() {
  document.querySelectorAll("[data-en]").forEach((el) => {
    el.onchange = async () => {
      const id = el.dataset.en;
      let en = ST.services.filter((s) => s.enabled).map((s) => s.id);
      if (el.checked) en.push(id); else en = en.filter((x) => x !== id);
      if (!en.length) { el.checked = true; return; } // 至少保留一个
      const order = ST.services.map((s) => s.id);
      en.sort((a, b) => order.indexOf(a) - order.indexOf(b));
      await set("services", "enabled", en);
      const svc = ST.services.find((s) => s.id === id);
      if (el.checked && svc && !svc.installed && !svc.downloading) await modelAction(id, "download");
      render();
    };
  });
  document.querySelectorAll("[data-dl]").forEach((b) => (b.onclick = () => modelAction(b.dataset.id, b.dataset.dl)));
  document.querySelectorAll("[data-up]").forEach((b) => (b.onclick = async () => {
    const order = ST.services.map((s) => s.id);
    const i = order.indexOf(b.dataset.up);
    [order[i - 1], order[i]] = [order[i], order[i - 1]];
    await set("services", "order", order);
    render();
  }));
}
async function modelAction(id, action) {
  if (action === "delete" && ST.services.some((s) => s.id === id)) {
    const en = ST.services.filter((s) => s.enabled).map((s) => s.id);
    if (en.length === 1 && en[0] === id) return;
  }
  if (action === "download") downloads[id] = { done: 0, total: 1, speed: 0, finished: false };
  ST = await invoke("model_action", { id, action });
  render();
}
listen("download", async (p) => {
  downloads[p.id] = p;
  if (p.finished) {
    // 下载结束：按钮、状态都变了，整页重绘一次
    ST = await invoke("get_state");
    if (page === "model") render();
    return;
  }
  if (page !== "model") return;
  // 下载中：只更新进度条，不重绘整页（避免关掉正在打开的下拉菜单）
  const el = document.querySelector(`[data-prog="${CSS.escape(p.id)}"]`);
  if (el) el.innerHTML = progHTML(p, true);
});

// ------------------------------------------------------------------ 权限
// 点「允许」：打开系统设置对应的隐私页，并在系统设置窗口右下角放一个引导浮窗：
// macOS 27 起新应用不会自动出现在列表里、也不能拖入，要点列表下方的「＋」手动选择 Lumigloss。授权状态每秒刷新。
const PERM_ICONS = {
  accessibility: '<circle cx="12" cy="4.6" r="2"/><path d="M5 8.2c2.3.7 4.6 1 7 1s4.7-.3 7-1M12 9.2v4.6M12 13.8l-3 6.4M12 13.8l3 6.4"/>',
  screen: '<path d="M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2"/><circle cx="12" cy="12" r="3.2"/>',
};
const PERMS = [
  ["accessibility", "辅助功能", "划词翻译：读取其它程序里选中的文字"],
  ["screen", "屏幕录制", "截图翻译、公式识别、截图复制：截取屏幕画面"],
];
let PERM_STATE = null;   // null = 正在检查

function permView(p) {
  const missing = p ? PERMS.filter(([k]) => !p[k]) : [];
  const ready = p && !missing.length;
  const title = !p ? "正在检查权限" : ready ? "Lumigloss 已就绪" : "授予 Lumigloss 系统权限";
  const sub = !p ? "正在检查辅助功能和屏幕录制权限…" : ready ? "划词翻译、截图翻译和公式识别都可以正常使用。"
    : "点「允许」后会打开系统设置。如果列表里没有 Lumigloss，点列表下方的「＋」，在「应用程序」里选择 Lumigloss 并打开开关（系统设置右下角会有步骤提示）。";
  const install = ST.appNeedsInstall ? `<div class="perm-warn">Lumigloss 正在从安装盘或临时位置运行（${esc(ST.appPath || "")}）。请先把它拖进「应用程序」文件夹，再从那里打开并授权，否则下次启动权限会失效。</div>` : "";
  const rows = PERMS.map(([k, name, detail]) => {
    const ok = p && p[k];
    return `<div class="perm-row">
      <svg class="perm-icon" width="30" height="30" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">${PERM_ICONS[k]}</svg>
      <div class="perm-text"><b>${name}</b><span>${detail}</span></div>
      ${!p ? "" : ok ? `<span class="perm-ok">${icon("check", 14)} 已允许</span>` : `<button class="btn primary" data-allow="${k}">允许</button>`}
    </div>`;
  }).join("");
  return `<div class="perm-hero"><img src="icon.png" alt=""><div class="perm-title">${title}</div><div class="perm-sub">${sub}</div></div>
    ${install}<div class="perm-list">${rows}</div>
    <div class="tip" style="margin:12px 4px 0">如果列表里已经有 Lumigloss 但开关是关的，直接打开开关。屏幕录制授权后，macOS 要求重新打开 Lumigloss 才生效：
      <a href="#" id="perm-relaunch">重新打开 Lumigloss</a></div>`;
}

function bindPerms() {
  document.querySelectorAll("[data-allow]").forEach((b) => (b.onclick = () => invoke("perm_allow", { kind: b.dataset.allow })));
  const r = document.getElementById("perm-relaunch");
  if (r) r.onclick = (e) => { e.preventDefault(); invoke("relaunch"); };
}
async function refreshPerms() {
  const p = await invoke("permissions");
  if (PERM_STATE && p.accessibility === PERM_STATE.accessibility && p.screen === PERM_STATE.screen) return;
  PERM_STATE = p;
  const root = document.getElementById("perm-root");
  if (root) { root.innerHTML = permView(p); bindPerms(); }
}
setInterval(() => { if (page === "permissions") refreshPerms(); }, 1000);


// ------------------------------------------------------------------ 初始化
const $ = (id) => document.getElementById(id);
(async function init() {
  ST = await invoke("get_state");
  applyTheme(cfg(), ST.platform);
  const initial = location.hash.slice(1);
  if (PAGES.some((p) => p[0] === initial)) page = initial;
  renderNav();
  render();
  listen("open-page", (p) => go(p));
  listen("permissions-changed", () => { if (page === "permissions") refreshPerms(); });
  listen("config-changed", (c) => { ST.config = c; applyTheme(c, ST.platform); });
  listen("settings-hidden", () => stopRecord(false));
  window.addEventListener("focus", async () => { ST = await invoke("get_state"); if (!recording) render(); });
})();
