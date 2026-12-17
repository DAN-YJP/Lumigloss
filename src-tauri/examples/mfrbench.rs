// 开发用：mfrbench <模型目录> <cases.json> <线程数>：逐张识别公式，输出 JSON（ORT_LIB 指向 ONNX Runtime）
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let t0 = std::time::Instant::now();
    let m = lumigloss_lib::mfr::Mfr::new(std::path::Path::new(&std::env::var("ORT_LIB")?), std::path::Path::new(&a[1]), a[3].parse()?)?;
    eprintln!("load {:?}", t0.elapsed());
    let cases: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&a[2])?)?;
    let mut out = vec![];
    for (k, c) in cases.as_array().unwrap().iter().enumerate() {
        let img = image::open(c["file"].as_str().unwrap())?.to_rgb8();
        if k == 0 { m.run(&img)?; }
        let t = std::time::Instant::now();
        let latex = m.run(&img)?;
        out.push(serde_json::json!({"file": c["file"], "latex": latex, "ms": t.elapsed().as_secs_f64() * 1000.0}));
    }
    println!("{}", serde_json::Value::Array(out));
    Ok(())
}
