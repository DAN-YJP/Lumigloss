// 生成 README 用的截图与主视觉图：node tools/preview/readme-shots.js
// 界面用真实的 ui/ 页面 + mock.js 渲染；译文、公式、耗时都是 QuickMT / Pix2Text MFR 在测试机上的真实输出
// （见 src-tauri/examples/trans.rs）。Linux 上没有苹果字体，用同类的 Inter + 思源黑体代替。
const { chromium } = require("playwright");
const fs = require("fs");
const path = require("path");
const ROOT = path.resolve(__dirname, "../..");
const UI = `${ROOT}/ui`;
const OUT = `${ROOT}/docs/images`;
const TMP = fs.mkdtempSync(path.join(require("os").tmpdir(), "lumigloss-shots-"));
const MAC_UA = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
// macOS 上直接用系统字体（与真实界面一致）；Linux 上没有苹果字体，用同类的 Inter + 思源黑体代替
const FONT_CSS = process.platform === "darwin" ? "" : `:root, :root.win { --font: "Inter", "Noto Sans CJK SC", sans-serif !important; }`;
const MATERIAL = { light: "linear-gradient(160deg, #eef0f4, #e6e8ef)", dark: "linear-gradient(160deg, #2c2c31, #26262b)" };

// 真实输出（QuickMT int8，x86 测试机 4 线程，模型加载后的耗时）
const EN = "Large language models (LLMs) have achieved remarkable performance across a wide range of reasoning tasks. However, they remain prone to hallucination, producing fluent but factually incorrect statements. To address this issue, we propose a retrieval-augmented decoding method that consults external evidence before generating each sentence. Experiments on three benchmarks show that our method reduces the hallucination rate by 38% while keeping inference fast.";
const EN_ZH = "大型语言模型（LLM）在广泛的推理任务中取得了卓越的性能。然而，它们仍然容易产生幻觉，产生流利但事实上不正确的陈述。为了解决这个问题，我们提出了一种检索增强解码方法，在生成每个句子之前先咨询外部证据。对三个基准的实验表明，我们的方法将幻觉率降低了38%，同时保持推理速度。";
const ZH = "本文提出了一种基于检索增强的解码方法，在三个基准数据集上将幻觉率降低了 38%。";
const ZH_EN = "This paper proposes a retrieval-enhanced decoding method that reduces hallucination rates by 38% on three benchmark datasets.";
const LATEX = "\\mathrm{Attention}(Q,K,V)=\\mathrm{softmax}\\left(\\frac{QK^{\\top}}{\\sqrt{d_{k}}}\\right)V";

async function newPage(browser, { width, height, theme = "light", scale = 2, demo = null }) {
  const ctx = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: scale, userAgent: MAC_UA, colorScheme: theme });
  const page = await ctx.newPage();
  page.on("pageerror", (e) => console.log("pageerror:", e.message));
  if (demo) await page.addInitScript((d) => { window.__DEMO = d; }, demo);
  await page.addInitScript({ path: `${__dirname}/mock.js` });
  await page.addInitScript((css) => {
    document.addEventListener("DOMContentLoaded", () => { const s = document.createElement("style"); s.textContent = css; document.head.appendChild(s); });
  }, FONT_CSS);
  return { ctx, page };
}

async function translateShot(browser, { file, theme, text, result, dir, delay }) {
  const w = 460;
  const { ctx, page } = await newPage(browser, { width: w, height: 700, theme, demo: { results: { quickmt: result }, delay, dir } });
  await page.goto(`file://${UI}/index.html?theme=${theme}&only=quickmt`);
  await page.evaluate((m) => { document.documentElement.style.background = m; }, MATERIAL[theme]);
  await page.evaluate((t) => window.__mock.emit("source", { text: t, hint: "" }), text);
  await page.waitForTimeout(delay + 500);
  const h = await page.evaluate(() => Math.ceil(document.getElementById("tw").getBoundingClientRect().height));
  await page.setViewportSize({ width: w, height: h });
  await page.screenshot({ path: file });
  await ctx.close();
}

async function formulaShot(browser, file, theme) {
  const w = 460;
  const { ctx, page } = await newPage(browser, { width: w, height: 500, theme });
  await page.goto(`file://${UI}/index.html?theme=${theme}&only=quickmt`);
  await page.evaluate((m) => { document.documentElement.style.background = m; }, MATERIAL[theme]);
  await page.evaluate((l) => window.__mock.emit("formula", { latex: l, ms: 460 }), LATEX);
  await page.waitForTimeout(400);
  const h = await page.evaluate(() => Math.ceil(document.getElementById("tw").getBoundingClientRect().height));
  await page.setViewportSize({ width: w, height: h });
  await page.screenshot({ path: file });
  await ctx.close();
}

async function settingsShot(browser, file, pageName, query = "", theme = "light", height = 560) {
  const { ctx, page } = await newPage(browser, { width: 760, height, theme });
  await page.goto(`file://${UI}/settings.html?theme=${theme}${query}`);
  await page.waitForTimeout(200);
  await page.evaluate((p) => window.__mock.emit("open-page", p), pageName);
  await page.waitForTimeout(1300);
  await page.screenshot({ path: file });
  await ctx.close();
}

async function captureShot(browser, paperPng, file) {
  const png = [...fs.readFileSync(paperPng)];
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2, userAgent: MAC_UA });
  const page = await ctx.newPage();
  await page.addInitScript((png) => {
    window.__TAURI__ = { core: { invoke: async (cmd) => {
      if (cmd === "capture_info") return { mode: "copy", width: 1440, height: 900, windows: [], label: "capture-0", active: true };
      if (cmd === "capture_image") return new Uint8Array(png).buffer;
      if (cmd === "capture_pending") return true;
    } }, event: { listen: async () => () => {} } };
  }, png);
  await page.goto(`file://${UI}/capture.html`);
  // 大图解码要一点时间：等截图加载完再框选，否则鼠标操作会被忽略
  await page.waitForFunction(() => typeof S !== "undefined" && S.img && S.pixels, null, { timeout: 10000 });
  // 框选：从作者邮箱一行到公式（坐标是页面上的位置，标注必须画在选区里面，否则会变成重新框选）
  await page.mouse.move(250, 200); await page.mouse.down(); await page.mouse.move(800, 400); await page.mouse.move(1150, 560); await page.mouse.up();
  // 白色覆盖：遮住邮箱
  await page.keyboard.press("w");
  await page.mouse.move(584, 214); await page.mouse.down(); await page.mouse.move(700, 225); await page.mouse.move(856, 236); await page.mouse.up();
  // 画笔：圈出「38%」
  await page.keyboard.press("p");
  await page.mouse.move(571, 387); await page.mouse.down();
  for (let i = 0; i <= 36; i++) {
    const t = (i / 36) * Math.PI * 2.1;
    await page.mouse.move(541 + 30 * Math.cos(t), 387 + 15 * Math.sin(t));
  }
  await page.mouse.up();
  await page.mouse.move(1300, 820);
  await page.waitForTimeout(200);
  await page.screenshot({ path: file, clip: { x: 190, y: 160, width: 1010, height: 500 } });
  await ctx.close();
}

async function heroShot(browser, files, file) {
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 780 }, deviceScaleFactor: 2 });
  const page = await ctx.newPage();
  await page.goto(`file://${__dirname}/readme/hero.html?paper=${encodeURIComponent(files.paper)}&tr=${encodeURIComponent(files.translate)}&fx=${encodeURIComponent(files.formula)}`);
  await page.waitForTimeout(500);
  await page.screenshot({ path: file });
  await ctx.close();
}

(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch();
  // 1. 论文页面（截图工具和主视觉图的背景）
  {
    const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 });
    const page = await ctx.newPage();
    await page.goto(`file://${__dirname}/readme/paper.html`);
    await page.waitForTimeout(400);
    await page.screenshot({ path: `${TMP}/paper.png` });
    await ctx.close();
  }
  // 2. 翻译窗口
  await translateShot(browser, { file: `${OUT}/translate-light.png`, theme: "light", text: EN, result: EN_ZH, delay: 480 });
  await translateShot(browser, { file: `${OUT}/translate-dark.png`, theme: "dark", text: ZH, result: ZH_EN, delay: 330,
    dir: { detected: "zh-hans", src: "zh-hans", tgt: "en" } });
  // 3. 公式识别
  await formulaShot(browser, `${OUT}/formula-light.png`, "light");
  await formulaShot(browser, `${OUT}/formula-dark.png`, "dark");
  // 4. 截图工具
  await captureShot(browser, `${TMP}/paper.png`, `${OUT}/screenshot-tool.png`);
  // 5. 设置
  await settingsShot(browser, `${OUT}/settings-models.png`, "model", "&ocria=installed");
  await settingsShot(browser, `${OUT}/settings-permissions.png`, "permissions", "&screen=no", "light", 420);
  await settingsShot(browser, `${OUT}/settings-hotkeys.png`, "hotkeys", "", "dark");
  // 6. 主视觉图
  await heroShot(browser, { paper: `${TMP}/paper.png`, translate: `${OUT}/translate-light.png`, formula: `${OUT}/formula-light.png` }, `${OUT}/hero.png`);
  await browser.close();
  console.log("done:", fs.readdirSync(OUT).join(", "));
})();
