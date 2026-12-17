// Windows 版界面预览：node tools/preview/shoot-win.js <输出目录> [名称过滤]
const { chromium } = require("playwright");
const path = require("path");
const UI = path.resolve(__dirname, "../../ui");
const out = process.argv[2] || ".";
const only = process.argv[3] || "";
const UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
const SRC = "Large language models (LLMs) are prone to hallucination, i.e., generating content that is fluent but factually incorrect. To mitigate this, we introduce a retrieval-augmented decoding strategy that grounds each step in evidence.";
(async () => {
  const browser = await chromium.launch();
  for (const theme of ["light", "dark"]) {
    for (const [name, q, w] of [["translate", "", 460], ["translate-collapsed", "&collapsed=plamo", 460], ["translate-sepia", "&bg=%23F5EEDC", 460]]) {
      if (only && !name.includes(only)) continue;
      const ctx = await browser.newContext({ viewport: { width: w, height: 700 }, deviceScaleFactor: 2, colorScheme: theme, userAgent: UA });
      const page = await ctx.newPage();
      await page.addInitScript({ path: path.join(__dirname, "mock.js") });
      await page.goto(`file://${UI}/index.html?platform=windows&theme=${theme}${q}`);
      await page.evaluate((t) => window.__mock.emit("source", { text: t, hint: "" }), SRC);
      await page.waitForTimeout(400);
      const h = await page.evaluate(() => Math.ceil(document.getElementById("tw").getBoundingClientRect().height));
      await page.setViewportSize({ width: w, height: h });
      await page.screenshot({ path: `${out}/win-${name}-${theme}.png` });
      await ctx.close();
    }
    for (const p of ["general", "hotkeys", "model", "about"]) {
      if (only && !("settings-" + p).includes(only)) continue;
      const ctx = await browser.newContext({ viewport: { width: 760, height: 560 }, deviceScaleFactor: 2, colorScheme: theme, userAgent: UA });
      const page = await ctx.newPage();
      await page.addInitScript({ path: path.join(__dirname, "mock.js") });
      await page.goto(`file://${UI}/settings.html?platform=windows&theme=${theme}&plamo=missing`);
      await page.waitForTimeout(150);
      await page.evaluate((p) => window.__mock.emit("open-page", p), p);
      await page.waitForTimeout(250);
      if (p === "model") await page.evaluate(() => document.getElementById("content").scrollTo(0, 260));
      await page.screenshot({ path: `${out}/win-settings-${p}-${theme}.png` });
      await ctx.close();
    }
  }
  await browser.close();
  console.log("done");
})();
