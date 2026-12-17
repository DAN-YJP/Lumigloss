// 开发用：把 LiteParse `lit ocr-serve` 返回的 JSON（{"results":[{"text","bbox":[x0,y0,x1,y1]}]}）
// 用 Lumigloss 的 layout_text 拼成段落，便于和 Lumigloss 自己的识别结果用同一种方式比较。
// 用法：layoutjson < response.json
use lumigloss_lib::platform::{layout_text, OcrLine};
use std::io::Read;

fn main() {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).unwrap();
    let v: serde_json::Value = serde_json::from_str(&s).unwrap();
    let lines = v["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let b: Vec<f64> = r["bbox"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
            OcrLine { text: r["text"].as_str().unwrap_or("").to_string(), x0: b[0], y0: b[1], x1: b[2], y1: b[3] }
        })
        .collect();
    print!("{}", layout_text(lines));
}
