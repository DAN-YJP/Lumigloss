// 开发用：用 QuickMT 翻译一段文字（经过和界面相同的自动化处理），输出译文。用于生成 README 截图里的真实译文。
// 用法：LUMIGLOSS_MODELS=<模型目录> trans <src> <tgt> "<text>"     例：trans en zh-hans "Large language models ..."
use lumigloss_lib::{config::Config, engine::{Engine, Event}, textproc};
use std::sync::{mpsc, Arc};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (src, tgt, raw) = (&a[1], &a[2], &a[3]);
    let cfg = Arc::new(Config::load());
    let text = textproc::process(raw, cfg.textproc());
    let (tx, rx) = mpsc::channel::<Event>();
    let tx = std::sync::Mutex::new(tx);
    let emit: lumigloss_lib::engine::Emit = Arc::new(move |e| { let _ = tx.lock().unwrap().send(e); });
    let eng = Engine::new(cfg, emit);
    let s = &eng.services["quickmt"];
    // 先翻译一次让模型加载完，第二次的耗时才是平时的速度
    let mut out = String::new();
    for round in 0..2 {
    let t0 = std::time::Instant::now();
    s.translate(&text, src, tgt);

    loop {
        let j = serde_json::to_value(&rx.recv().unwrap()).unwrap();
        if j["type"] == "chunk" { out.push_str(j["delta"].as_str().unwrap_or("")); }
        if j["type"] == "done" { eprintln!("round {round}: {:?} ok={}", t0.elapsed(), j["ok"]); break; }
    }
    if round == 1 { println!("{out}"); }
    out.clear();
    }
}
