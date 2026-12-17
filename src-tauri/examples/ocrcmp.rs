// 开发用：在 Lumigloss 自己的实现上对比 PP-OCRv5 与 OCRia-nano-1（每个引擎单独一个进程）。
// 用法：ocrcmp <paddle|ocria> <threads> <cases.json>...；环境变量 ORT_LIB、PADDLE_DIR、OCRIA_DIR
use lumigloss_lib::{ocria::OcriaNano, platform::{layout_text, OcrLine}, ppocr::PpOcr};
use std::path::Path;
use std::time::Instant;
fn status(k: &str) -> f64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.split(k).nth(1).and_then(|r| r.split_whitespace().next()).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0) / 1024.0
}
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let threads: usize = a[2].parse()?;
    let lib = std::env::var("ORT_LIB")?;
    let r0 = status("VmRSS:");
    let t0 = Instant::now();
    let run: Box<dyn Fn(&image::RgbImage) -> anyhow::Result<Vec<OcrLine>>> = if a[1] == "paddle" {
        let o = PpOcr::new(Path::new(&lib), Path::new(&std::env::var("PADDLE_DIR")?), threads)?;
        Box::new(move |i| o.run(i))
    } else {
        let o = OcriaNano::new(Path::new(&lib), Path::new(&std::env::var("OCRIA_DIR")?), threads)?;
        Box::new(move |i| o.run(i))
    };
    let load = t0.elapsed().as_secs_f64() * 1000.0;
    let rl = status("VmRSS:") - r0;
    let mut out = vec![];
    let mut warm = true;
    for f in &a[3..] {
        let list: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(f)?)?;
        for c in list.as_array().unwrap() {
            let file = c["file"].as_str().unwrap();
            let img = image::open(file)?.to_rgb8();
            if warm { run(&img)?; warm = false; }
            let (mut best, mut text) = (f64::MAX, String::new());
            for _ in 0..3 {
                let t = Instant::now();
                let l = run(&img)?;
                best = best.min(t.elapsed().as_secs_f64() * 1000.0);
                text = layout_text(l);
            }
            out.push(serde_json::json!({"file": file, "ms": best, "cpu_ms": 0.0, "text": text}));
        }
    }
    println!("{}", serde_json::json!({"engine": a[1], "threads": threads, "load_ms": load, "rss_load_mb": rl,
        "rss_peak_mb": status("VmHWM:") - r0, "rss_end_mb": status("VmRSS:") - r0, "results": out}));
    Ok(())
}
