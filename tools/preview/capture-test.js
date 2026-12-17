// 在 Chromium 里驱动截图页面：框选 → 调整 → 画笔 → 白色覆盖 → 导出，并截图每一步；检查覆盖区域在导出图里全是纯白
// 用法：node capture-test.js <输出目录> <背景 PNG（例如 2880×1800 模拟 Retina）> [copy|translate]
const { chromium } = require("playwright");
const fs = require("fs"), path = require("path");
const out = process.argv[2], bg = process.argv[3], MODE = process.argv[4] || "copy";
(async () => {
  const b = await chromium.launch();
  const page = await b.newPage({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 });
  const png = [...fs.readFileSync(bg)];
  await page.addInitScript(([png, MODE]) => {
    window.__out = null;
    window.__TAURI__ = { core: { invoke: async (cmd, args, opts) => {
      if (cmd === "capture_info") return { mode: MODE, width: 1440, height: 900, windows: [[120, 330, 441, 231]], label: "capture-0", active: true };
      if (cmd === "capture_image") return new Uint8Array(png).buffer;
      if (cmd === "capture_pending") return true;
      if (cmd === "capture_done") { window.__out = { action: opts.headers["x-action"], bytes: Array.from(args) }; return; }
      if (cmd === "js_log") { console.log("JSLOG", args.msg); return; }
    } }, event: { listen: async () => () => {} } };
  }, [png, MODE]);
  page.on("console", (m) => console.log("console:", m.text()));
  page.on("pageerror", (e) => console.log("pageerror:", e.message));
  await page.goto(`file://${path.resolve(__dirname, "../../ui/capture.html")}`);
  await page.waitForTimeout(400);
  if (MODE === "translate") {
    // 截图翻译：拖动框选，松开即完成
    await page.mouse.move(300, 450); await page.waitForTimeout(100);
    await page.screenshot({ path: `${out}/t1-hover.png` });
    await page.mouse.move(100, 180); await page.mouse.down(); await page.mouse.move(600, 230); await page.mouse.move(960, 285);
    await page.screenshot({ path: `${out}/t2-dragging.png` });
    const tools = await page.evaluate(() => ({ bar: getComputedStyle(document.getElementById("bar")).display, loupe: getComputedStyle(document.getElementById("loupe")).display }));
    await page.mouse.up();
    await page.waitForFunction(() => window.__out, null, { timeout: 5000 });
    const res = await page.evaluate(() => window.__out);
    fs.writeFileSync(`${out}/t3-export.png`, Buffer.from(res.bytes));
    console.log("translate mode:", res.action, res.bytes.length, "bytes; during drag bar =", tools.bar, "loupe =", tools.loupe);
    return b.close();
  }
  await page.mouse.move(300, 450); await page.waitForTimeout(100);
  await page.screenshot({ path: `${out}/c1-hover-window.png` });
  await page.mouse.move(420, 225); await page.waitForTimeout(100);
  await page.screenshot({ path: `${out}/c2-loupe.png` });
  await page.mouse.move(100, 130); await page.mouse.down(); await page.mouse.move(600, 400); await page.mouse.move(1000, 600);
  await page.screenshot({ path: `${out}/c3-dragging.png` });
  await page.mouse.up();
  await page.mouse.move(1000, 600); await page.mouse.down(); await page.mouse.move(1060, 640); await page.mouse.up(); // 调整大小
  await page.keyboard.press("p");
  await page.mouse.move(600, 400); await page.mouse.down();
  for (let i = 0; i <= 20; i++) await page.mouse.move(600 + i * 12, 400 + (i % 5) * 8);
  await page.mouse.up();
  await page.keyboard.press("w");
  const COVER = [[560.3, 250.6, 931.7, 291.2], [130, 150, 400, 210]]; // 故意用非整数坐标，检查边缘取整
  for (const [x0, y0, x1, y1] of COVER) {
    await page.mouse.move(x0, y0); await page.mouse.down(); await page.mouse.move((x0 + x1) / 2, (y0 + y1) / 2); await page.mouse.move(x1, y1); await page.mouse.up();
  }
  await page.mouse.move(700, 500); await page.mouse.down(); await page.mouse.move(701, 500); await page.mouse.up(); // 误点：不应产生覆盖
  await page.mouse.move(1200, 800);
  await page.waitForTimeout(100);
  await page.screenshot({ path: `${out}/c4-annotated.png` });
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => window.__out, null, { timeout: 5000 });
  const res = await page.evaluate(() => window.__out);
  const sel = await page.evaluate(() => ({ ...S.sel, scale: S.scale, ops: S.ops.map((o) => o.type) }));
  fs.writeFileSync(`${out}/c5-export.rgba`, Buffer.from(res.bytes));
  fs.writeFileSync(`${out}/c5-export.json`, JSON.stringify({ sel, cover: COVER }));
  console.log("export", res.action, res.bytes.length, "bytes; ops =", sel.ops.join(","));
  await b.close();
})();
