// 用 Chromium 渲染界面并截图：node tools/preview/shoot.js <输出目录>
const { chromium } = require("playwright");
const path = require("path");
const UI = path.resolve(__dirname, "../../ui");
const out = process.argv[2] || ".";
const SRC = "Large language models (LLMs) are prone to hallucination, i.e., generating content that is fluent but factually incorrect. To mitigate this, we introduce a retrieval-augmented decoding strategy that grounds each step in evidence.";
// 模拟 macOS 毛玻璃背后的桌面颜色
const MATERIAL = { light: "linear-gradient(160deg, #ececf0, #e4e6ee)", dark: "linear-gradient(160deg, #2b2b30, #26262b)" };
(async () => {
  const browser = await chromium.launch();
  for (const theme of ["light", "dark"]) {
    for (const [name, q, w] of [["translate", "", 460], ["translate-collapsed", "&collapsed=plamo", 460], ["translate-missing", "&plamo=missing", 460],
                                 ["translate-sepia", "&bg=%23F5EEDC", 460], ["translate-midnight", "&bg=%231B2233", 460]]) {
      const page = await browser.newPage({ viewport: { width: w, height: 700 }, deviceScaleFactor: 2, colorScheme: theme });
      await page.addInitScript({ path: path.join(__dirname, "mock.js") });
      await page.goto(`file://${UI}/index.html?theme=${theme}${q}`);
      await page.evaluate(([m]) => { document.documentElement.style.background = m; }, [MATERIAL[theme]]);
      await page.evaluate((t) => window.__mock.emit("source", { text: t, hint: "" }), SRC);
      await page.waitForTimeout(400);
      const h = await page.evaluate(() => Math.ceil(document.getElementById("tw").getBoundingClientRect().height));
      await page.setViewportSize({ width: w, height: h });
      await page.screenshot({ path: `${out}/mac-${name}-${theme}.png` });
      await page.close();
    }
    for (const p of ["general", "hotkeys", "textproc", "model", "permissions", "about"]) {
      const page = await browser.newPage({ viewport: { width: 760, height: 560 }, deviceScaleFactor: 2, colorScheme: theme });
      await page.addInitScript({ path: path.join(__dirname, "mock.js") });
      await page.goto(`file://${UI}/settings.html?theme=${theme}&plamo=downloading&screen=no&conflict=1&bg=%23F5EEDC&alpha=0.9`);
      await page.evaluate(([m]) => { document.documentElement.style.background = m; }, [MATERIAL[theme]]);
      await page.waitForTimeout(150);
      await page.evaluate((p) => window.__mock.emit("open-page", p), p);
      if (p === "model") await page.evaluate(() => window.__mock.emit("download", { id: "plamo-3-translate-0.8b", done: 212e6, total: 547543232, speed: 8.4e6, finished: false, ok: true, msg: "" }));
      await page.waitForTimeout(250);
      if (p === "general") await page.evaluate(() => document.getElementById("content").scrollTo(0, 330));
      await page.waitForTimeout(100);
      await page.screenshot({ path: `${out}/mac-settings-${p}-${theme}.png` });
      await page.close();
    }
  }
  await browser.close();
  console.log("done");
})();
