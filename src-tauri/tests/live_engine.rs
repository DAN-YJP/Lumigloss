//! 用真实模型跑一遍翻译引擎（需要 LUMIGLOSS_MODELS 指向模型目录，LUMIGLOSS_LLAMA_SERVER 指向 llama-server）。
//! 运行：cargo test --release --test live_engine -- --ignored --nocapture
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use lumigloss_lib::config::Config;
use lumigloss_lib::engine::{Engine, Event};

#[test]
#[ignore]
fn translate_with_real_models() {
    let cfg = Arc::new(Config::load());
    cfg.set("services", "enabled", serde_json::json!(["quickmt", "plamo-3-translate-0.8b"]));
    let (tx, rx) = mpsc::channel::<Event>();
    let tx = std::sync::Mutex::new(tx);
    let engine = Engine::new(cfg, Arc::new(move |e| { let _ = tx.lock().unwrap().send(e); }));
    let src = lumigloss_lib::textproc::process(
        "Transformers have become the dominant architecture for sequence modeling, yet their quadratic complex-\nity limits their applicability to long contexts (e.g., documents with >100k tokens).\n\nLarge language models (LLMs) are prone to hallucination, i.e., generating content that is fluent but factually incorrect.",
        Default::default());
    for (text, s, t) in [(src.as_str(), "en", "zh-hans"), ("我们提出了一种基于对比学习的自监督预训练方法。实验表明，该方法将推理延迟降低了40%。", "zh-hans", "en")] {
        let mut pending = std::collections::HashMap::new();
        for svc in engine.enabled() {
            let (job, imm) = svc.translate(text, s, t);
            assert!(imm.is_none(), "{} immediate failure {imm:?}", svc.spec.id);
            pending.insert(svc.spec.id.to_string(), (job, String::new()));
        }
        let t0 = Instant::now();
        while !pending.is_empty() {
            match rx.recv_timeout(Duration::from_secs(120)).expect("timeout") {
                Event::Chunk { sid, job, delta } => {
                    if let Some(p) = pending.get_mut(&sid) { if p.0 == job { p.1.push_str(&delta); } }
                }
                Event::Done { sid, job, ok, msg, ms } => {
                    if pending.get(&sid).is_some_and(|p| p.0 == job) {
                        let (_, text) = pending.remove(&sid).unwrap();
                        println!("[{sid}] ok={ok} {msg} {ms}ms (wall {:?})\n  {text}", t0.elapsed());
                        assert!(ok, "{sid} failed: {msg}");
                        assert!(!text.is_empty());
                    }
                }
                Event::Status { sid, state } => println!("  status {sid}: {state}"),
            }
        }
    }
    engine.shutdown();
}

#[test]
#[ignore]
fn quickmt_timing() {
    let cfg = Arc::new(Config::load());
    cfg.set("services", "enabled", serde_json::json!(["quickmt"]));
    let (tx, rx) = mpsc::channel::<Event>();
    let tx = std::sync::Mutex::new(tx);
    let engine = Engine::new(cfg, Arc::new(move |e| { let _ = tx.lock().unwrap().send(e); }));
    let svc = &engine.services["quickmt"];
    let text = "Large language models (LLMs) are prone to hallucination, i.e., generating content that is fluent but factually incorrect. To mitigate this, we introduce a retrieval-augmented decoding strategy that grounds each step in evidence.";
    for i in 0..3 {
        let t0 = Instant::now();
        let (job, _) = svc.translate(text, "en", "zh-hans");
        loop {
            if let Event::Done { job: j, ms, ok, .. } = rx.recv_timeout(Duration::from_secs(60)).unwrap() {
                if j == job { println!("run {i}: ok={ok} engine {ms}ms wall {:?}", t0.elapsed()); break; }
            }
        }
    }
}
