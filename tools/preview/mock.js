// 预览用：模拟 window.__TAURI__（只在浏览器里渲染界面截图时使用，不进安装包）
(() => {
  const params = new URLSearchParams(location.search);
  const listeners = {};
  const services = [
    { id: "quickmt", name: "QuickMT 中英互译", badge: "快", colors: ["#34C759", "#0FA36B"], note: "基础模型 · 专为中英互译训练的 2 亿参数翻译模型，一段话约 0.1–0.3 秒", ram: "约 250–380 MB", license: "CC BY 4.0", speed: "极快", size: 419280937, installed: params.get("nomodel") !== "1", usable: params.get("nomodel") !== "1", bundled: false, loaded: params.get("nomodel") !== "1", enabled: true, collapsed: params.get("collapsed") === "quickmt", downloading: false },
    { id: "plamo-3-translate-0.8b", name: "PLaMo 3 Translate 0.8B", badge: "P", colors: ["#A78BFA", "#6D4AE8"], note: "大模型翻译，长难句和术语更准确，支持 53 种语言；Apple 芯片上用 Metal GPU 加速", ram: "约 0.8 GB", license: "PLaMo Community License（个人/非商业免费）", speed: "较快", size: 547543232, installed: params.get("plamo") !== "missing" && params.get("nomodel") !== "1", usable: params.get("nomodel") !== "1", bundled: false, loaded: false, enabled: true, collapsed: params.get("collapsed") === "plamo", downloading: params.get("plamo") === "downloading" },
  ];
  const config = {
    hotkeys: { selection: "Alt+D", ocr_translate: "Alt+S", formula: "Alt+F", screenshot_copy: "Alt+Shift+S", show_window: "" },
    formula: { auto_copy: true },
    textproc: { newline: true, comments: false, hyphen: true, keep_paragraphs: true },
    lang: { target: "auto", primary: "zh-hans", secondary: "en" },
    services: { enabled: params.get("only") ? [params.get("only")] : ["quickmt", "plamo-3-translate-0.8b"], order: ["quickmt", "plamo-3-translate-0.8b"], collapsed: {} },
    model: { threads: 0, preload: true, idle_unload_min: 0, mirror: "hf-mirror" },
    ui: { theme: params.get("theme") || "light", font_size: 14, position: "mouse", width: 460, auto_hide: true, auto_copy: false, bg: params.get("bg") || "", bg_alpha: Number(params.get("alpha") || 0.92) },
    general: { autostart: false, first_run: false },
    ocr: { engine: params.get("ocr") || "paddle" },
  };
  // README 截图：window.__DEMO = { results: { quickmt: "真实译文" }, delay: 毫秒 } 覆盖默认结果
  const DEMO = window.__DEMO || {};
  const RESULTS = DEMO.results || {
    quickmt: "大型语言模型（LLM）容易产生幻觉，即生成流利但事实上不正确的内容。为了缓解这种情况，我们引入了一种检索增强解码策略，该策略将每一步都作为证据依据。",
    "plamo-3-translate-0.8b": "大语言模型 (LLMs) 容易出现幻觉，即生成内容虽然流畅但在事实上是不正确的。为了缓解这一问题，我们引入了一种检索增强式解码策略，使每个步骤均有证据支持。",
  };
  const emit = (ev, payload) => (listeners[ev] || []).forEach((f) => f({ payload }));
  let job = 100;
  window.__mock = { emit };
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, args) => {
        switch (cmd) {
          case "get_state": return { config, services, enabled: config.services.enabled, pinned: false, hotkeyFailed: params.get("conflict") ? ["screenshot_copy"] : [], platform: params.get("platform") || "macos", version: "3.6.0", appNeedsInstall: params.get("dmg") === "1", appPath: params.get("dmg") === "1" ? "/Volumes/Lumigloss/Lumigloss.app" : "/Applications/Lumigloss.app", paddle: { ok: true }, mfr: { ok: true, size: 31400000, int8: true, loaded: false }, ocria: { id: "ocria-nano", ok: params.get("ocria") === "1", installed: params.get("ocria") === "1", accepted: params.get("ocria") === "1", size: 27400000, loaded: false, downloading: false }, dataDir: "~/Library/Application Support/Lumigloss", modelsDir: "~/Library/Application Support/Lumigloss/models" };
          case "translate": {
            const jobs = config.services.enabled.filter((id) => !services.find((s) => s.id === id).collapsed).map((sid) => {
              const j = ++job;
              const svc = services.find((s) => s.id === sid);
              if (!svc.installed) return { sid, job: j, immediate: "not_installed", loading: false };
              const delay = DEMO.delay || (sid === "quickmt" ? 30 : 60);
              setTimeout(() => { emit("engine", { type: "chunk", sid, job: j, delta: RESULTS[sid] }); emit("engine", { type: "done", sid, job: j, ok: true, msg: "", ms: delay }); }, delay);
              return { sid, job: j, immediate: null, loading: false };
            });
            return { ...(DEMO.dir || { detected: "en", src: "en", tgt: "zh-hans" }), jobs };
          }
          case "process_preview": return "/* We observe that removing the gating mod- * ule leads to diminishing insignificant * details being amplified during training. */";
          case "permissions": return { accessibility: params.get("ax") !== "no", screen: params.get("screen") === "no" ? false : true };
          case "set_config": return window.__TAURI__.core.invoke("get_state");
          default: return null;
        }
      },
    },
    event: { listen: async (ev, f) => { (listeners[ev] = listeners[ev] || []).push(f); return () => {}; } },
  };
})();
