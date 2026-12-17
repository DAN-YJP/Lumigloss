// 开发用：验证「翻译模型不随包附带、由用户下载」的流程。
// 用法：LUMIGLOSS_MODELS=<空目录> dltest <空的资源目录> [quickmt | plamo-3-translate-0.8b]
// 1) 资源目录里没有模型 → QuickMT 显示未安装；2) 用与设置页相同的下载器下载；3) 下载后能加载并翻译中英两个方向。
use lumigloss_lib::{config::{self, Config}, engine::{Engine, Event}, models};
use std::sync::{mpsc, Arc};

fn main() {
    let res = std::env::args().nth(1).expect("resource dir");
    config::set_resource_dir(res.into());
    let id = std::env::args().nth(2).unwrap_or_else(|| "quickmt".into());
    let spec = models::get(&id).unwrap();
    println!("before: installed={} bundled={} size={} MB", models::is_installed(&spec), models::is_bundled(&spec), spec.size() / 1_000_000);

    let (tx, rx) = mpsc::channel();
    let last = std::sync::Mutex::new(0u64);
    let _d = models::download(spec.clone(), "auto".into(), move |p| {
        let pct = p.done * 100 / p.total.max(1);
        let mut l = last.lock().unwrap();
        if p.finished || pct >= *l + 20 {
            *l = pct;
            println!("  {pct:>3}%  {:.1} MB/s  finished={} ok={} {}", p.speed / 1e6, p.finished, p.ok, p.msg);
        }
        if p.finished {
            let _ = tx.send(p.ok);
        }
    });
    let ok = rx.recv().unwrap();
    println!("download ok={ok}; after: installed={}", models::is_installed(&spec));

    let (etx, erx) = mpsc::channel::<Event>();
    let etx = std::sync::Mutex::new(etx);
    let emit: lumigloss_lib::engine::Emit = Arc::new(move |e| { let _ = etx.lock().unwrap().send(e); });
    let eng = Engine::new(Arc::new(Config::load()), emit);
    let s = &eng.services["quickmt"];
    println!("service installed={}", s.installed());
    for (text, src, tgt) in [("Distribution shift degrades the performance of deep neural networks.", "en", "zh-hans"),
                             ("我们提出了一种简单而有效的方法。", "zh-hans", "en")] {
        let t0 = std::time::Instant::now();
        s.translate(text, src, tgt);
        let mut out = String::new();
        loop {
            let j = serde_json::to_value(&erx.recv().unwrap()).unwrap();
            if j["type"] == "chunk" { out.push_str(j["delta"].as_str().unwrap_or("")); }
            if j["type"] == "done" { println!("{src}→{tgt} ({:?}, ok={}): {out}", t0.elapsed(), j["ok"]); break; }
        }
    }
}
