// 开发用：测量 QuickMT 翻译耗时（LUMIGLOSS_MODELS 指向模型目录）。
use std::sync::{mpsc, Arc};
use lumigloss_lib::{config::Config, engine::{Engine, Event}};
fn main() {
    let (tx, rx) = mpsc::channel::<Event>();
    let tx = std::sync::Mutex::new(tx);
    let emit: lumigloss_lib::engine::Emit = Arc::new(move |e| { let _ = tx.lock().unwrap().send(e); });
    let eng = Engine::new(Arc::new(Config::load()), emit);
    let s = &eng.services["quickmt"];
    let text = "Deep neural networks have achieved remarkable success in a wide range of applications, including computer vision, natural language processing, and speech recognition. However, their performance often degrades significantly when the test distribution differs from the training distribution, a phenomenon known as distribution shift.\n\nIn this paper, we propose a simple yet effective method that improves robustness by diminishing insignificant details in the input representations. Extensive experiments on five benchmarks demonstrate that our approach consistently outperforms strong baselines while requiring negligible additional computation.";
    for round in 0..4 {
        let t0 = std::time::Instant::now();
        s.translate(text, "en", "zh-hans");
        loop {
            let e = rx.recv().unwrap();
            let j = serde_json::to_value(&e).unwrap();
            if j["type"] == "chunk" && round == 0 { println!("{}", j["delta"].as_str().unwrap_or("")); }
            if j["type"] == "done" { println!("round {round}: {:?} ok={} {}", t0.elapsed(), j["ok"], j["msg"]); break; }
        }
    }
    for _ in 0..2 {
    let t0 = std::time::Instant::now();
    s.translate("深度学习模型在许多任务上都取得了显著的进展，但它们仍然容易受到对抗样本的影响。", "zh-hans", "en");
    loop { let j = serde_json::to_value(&rx.recv().unwrap()).unwrap();
        if j["type"] == "chunk" { println!("{}", j["delta"].as_str().unwrap_or("")); }
        if j["type"] == "done" { println!("zh-en: {:?}", t0.elapsed()); break; } }
    }
}
