//! 公式识别：截图 → LaTeX。模型是 Pix2Text MFR 1.5（breezedeus，MIT）：DeiT 图像编码器 + TrOCR 式解码器，
//! int8 量化后约 32 MB，随软件内置；与 PP-OCRv5 共用 ONNX Runtime。
//!
//! 流程：图像缩放到 384×384、归一化到 [-1, 1] → 编码器 → 解码器逐个生成记号（贪心）→ 字节级 BPE 还原文字 →
//! 整理成便于粘贴的 LaTeX（模型输出的记号之间都有空格、函数名写成 \operatorname{l o g} 等）。

use std::path::Path;
use std::sync::Mutex;

use image::{imageops::FilterType, RgbImage};
use ort::session::Session;
use ort::value::Tensor;

const SIZE: u32 = 384;
const BOS: i64 = 1;
const EOS: i64 = 2;
const MAX_TOKENS: usize = 512;

pub struct Mfr {
    enc: Mutex<Session>,
    dec: Mutex<Session>,
    /// 记号 id → 字节序列（已从字节级 BPE 的可见字符还原成原始字节）
    vocab: Vec<Vec<u8>>,
}

/// GPT-2 字节级 BPE 的「可见字符 → 字节」映射。
fn byte_decoder() -> std::collections::HashMap<char, u8> {
    let mut bs: Vec<u32> = (33..=126).chain(161..=172).chain(174..=255).collect();
    let mut cs = bs.clone();
    let mut n = 0;
    for b in 0..256u32 {
        if !bs.contains(&b) {
            bs.push(b);
            cs.push(256 + n);
            n += 1;
        }
    }
    bs.into_iter().zip(cs).map(|(b, c)| (char::from_u32(c).unwrap(), b as u8)).collect()
}

impl Mfr {
    /// dir 里需要 encoder.onnx、decoder.onnx、tokenizer.json。
    pub fn new(lib: &Path, dir: &Path, threads: usize) -> anyhow::Result<Self> {
        let env = crate::ppocr::init_runtime(lib)?;
        let tok: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("tokenizer.json"))?)?;
        let map = tok["model"]["vocab"].as_object().ok_or_else(|| anyhow::anyhow!("tokenizer.json 格式不对"))?;
        let bd = byte_decoder();
        let mut vocab = vec![Vec::new(); map.len()];
        for (piece, id) in map {
            let id = id.as_u64().unwrap_or(0) as usize;
            if id < vocab.len() && id > 4 {
                // 0–4 是 <pad> <s> </s> <unk> <mask>
                vocab[id] = piece.chars().filter_map(|c| bd.get(&c).copied()).collect();
            }
        }
        Ok(Mfr {
            enc: Mutex::new(crate::ppocr::session(env, &dir.join("encoder.onnx"), threads)?),
            dec: Mutex::new(crate::ppocr::session(env, &dir.join("decoder.onnx"), threads)?),
            vocab,
        })
    }

    /// 识别一张公式截图，返回整理后的 LaTeX。
    pub fn run(&self, img: &RgbImage) -> anyhow::Result<String> {
        // 与训练时一致：直接拉伸到 384×384（不保持比例），双三次插值
        let im = image::imageops::resize(img, SIZE, SIZE, FilterType::CatmullRom);
        let n = (SIZE * SIZE) as usize;
        let mut x = vec![0f32; 3 * n];
        for (i, p) in im.pixels().enumerate() {
            for c in 0..3 {
                x[c * n + i] = p.0[c] as f32 / 127.5 - 1.0;
            }
        }
        let (hshape, hidden) = {
            let mut enc = self.enc.lock().unwrap();
            let out = enc.run(ort::inputs![Tensor::from_array(([1usize, 3, SIZE as usize, SIZE as usize], x))?])?;
            let (s, d) = out[0].try_extract_tensor::<f32>()?;
            (s.iter().map(|&v| v as usize).collect::<Vec<_>>(), d.to_vec())
        };
        let mut ids: Vec<i64> = vec![BOS];
        let mut dec = self.dec.lock().unwrap();
        while ids.len() <= MAX_TOKENS {
            let out = dec.run(ort::inputs![
                "input_ids" => Tensor::from_array(([1usize, ids.len()], ids.clone()))?,
                "encoder_hidden_states" => Tensor::from_array(([1usize, hshape[1], hshape[2]], hidden.clone()))?,
            ])?;
            let (s, logits) = out[0].try_extract_tensor::<f32>()?;
            let v = s[2] as usize;
            let last = &logits[(ids.len() - 1) * v..ids.len() * v];
            let next = last.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i as i64).unwrap_or(EOS);
            if next == EOS {
                break;
            }
            ids.push(next);
        }
        let bytes: Vec<u8> = ids[1..].iter().flat_map(|&i| self.vocab.get(i as usize).cloned().unwrap_or_default()).collect();
        Ok(tidy(String::from_utf8_lossy(&bytes).trim()))
    }
}

// ============================================================================ LaTeX 整理
const FUNCS: &[&str] = &[
    "log", "ln", "exp", "sin", "cos", "tan", "sec", "csc", "cot", "sinh", "cosh", "tanh", "arcsin", "arccos",
    "arctan", "lim", "max", "min", "sup", "inf", "arg", "det", "dim", "ker", "deg", "gcd", "Pr", "hom",
];

fn tokens(s: &str) -> Vec<String> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '\\' && i + 1 < cs.len() && cs[i + 1].is_ascii_alphabetic() {
            let mut j = i + 1;
            while j < cs.len() && cs[j].is_ascii_alphabetic() {
                j += 1;
            }
            if j < cs.len() && cs[j] == '*' {
                j += 1;
            }
            out.push(cs[i..j].iter().collect());
            i = j;
        } else if c == '\\' && i + 1 < cs.len() {
            out.push(cs[i..i + 2].iter().collect());
            i += 2;
        } else {
            out.push(c.to_string());
            i += 1;
        }
    }
    out
}

fn is_cmd(t: &str) -> bool {
    t.len() > 1 && t.starts_with('\\') && t[1..].trim_end_matches('*').chars().all(|c| c.is_ascii_alphabetic())
}

/// 与 `{` 配对的 `}` 的位置。
fn matching(t: &[String], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (k, x) in t.iter().enumerate().skip(open) {
        match x.as_str() {
            "{" => depth += 1,
            "}" => {
                depth -= 1;
                if depth == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

/// 把模型输出整理成常见写法，渲染结果不变：
/// - `\operatorname { l o g }` → `\log`；`\mathrm { d a t a }` → `\mathrm{data}`
/// - `\left[ \begin{matrix} … \end{matrix} \right]` → `bmatrix`（圆括号 → pmatrix 等）
/// - 矩阵 / cases 每格外面多余的花括号、最后一行多余的 `\\`
/// - 记号之间的空格去掉（命令后面紧跟字母或数字时保留一个）
pub fn tidy(s: &str) -> String {
    let mut t = tokens(s);
    // 0) 环境名拼回一个记号：\begin { m a t r i x } → \begin { matrix }
    let mut i = 0;
    while i + 2 < t.len() {
        if (t[i] == "\\begin" || t[i] == "\\end") && t[i + 1] == "{" {
            if let Some(close) = matching(&t, i + 1) {
                let name: String = t[i + 2..close].concat();
                t.splice(i + 2..close, [name]);
            }
        }
        i += 1;
    }
    // 1) 字体 / 文本命令的参数：拼成一个词
    let mut i = 0;
    while i + 1 < t.len() {
        let name = t[i].trim_end_matches('*');
        let text_cmd = matches!(name, "\\operatorname" | "\\mathrm" | "\\mathbf" | "\\mathit" | "\\mathsf" | "\\mathtt"
            | "\\text" | "\\textrm" | "\\textbf" | "\\mathcal" | "\\mathbb" | "\\boldsymbol");
        if text_cmd && t[i + 1] == "{" {
            if let Some(close) = matching(&t, i + 1) {
                if t[i + 2..close].iter().all(|x| x.chars().all(|c| c.is_ascii_alphanumeric())) {
                    let word: String = t[i + 2..close].concat();
                    // 2) 常见函数名
                    if name == "\\operatorname" && FUNCS.contains(&word.as_str()) {
                        t.splice(i..=close, [format!("\\{word}")]);
                    } else {
                        t.splice(i + 2..close, [word]);
                    }
                }
            }
        }
        i += 1;
    }
    // 3) \left[ \begin{matrix} … \end{matrix} \right] → bmatrix
    let mut i = 0;
    while i + 3 < t.len() {
        let env = match (t[i].as_str(), t[i + 1].as_str()) {
            ("\\left", "[") => Some(("]", "bmatrix")),
            ("\\left", "(") => Some((")", "pmatrix")),
            ("\\left", "|") => Some(("|", "vmatrix")),
            ("\\left", "\\{") => Some(("\\}", "Bmatrix")),
            _ => None,
        };
        if let Some((close, name)) = env {
            if t[i + 2..].starts_with(&["\\begin".into(), "{".into(), "matrix".into(), "}".into()]) {
                // 找到配对的 \end{matrix} \right close
                let mut depth = 0;
                let mut k = i + 2;
                let mut end = None;
                while k + 3 < t.len() {
                    if t[k] == "\\begin" {
                        depth += 1;
                    } else if t[k] == "\\end" {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(k);
                            break;
                        }
                    }
                    k += 1;
                }
                if let Some(e) = end {
                    if e + 5 < t.len() && t[e + 2] == "matrix" && t.get(e + 4).is_some_and(|x| x == "\\right") && t.get(e + 5).is_some_and(|x| x == close) {
                        t.splice(e..=e + 5, ["\\end".into(), "{".into(), name.into(), "}".into()]);
                        t.splice(i..i + 6, ["\\begin".into(), "{".into(), name.into(), "}".into()]);
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    // 4) 环境里每格外面的花括号；最后一行多余的 \\
    let mut i = 0;
    while i < t.len() {
        let cell_start = t[i] == "&" || t[i] == "\\\\" || (t[i] == "}" && i >= 3 && t[i - 3] == "\\begin");
        if cell_start && t.get(i + 1).is_some_and(|x| x == "{") {
            if let Some(close) = matching(&t, i + 1) {
                let after = t.get(close + 1).map(|x| x.as_str());
                if matches!(after, Some("&") | Some("\\\\") | Some("\\end")) {
                    t.remove(close);
                    t.remove(i + 1);
                    continue;
                }
            }
        }
        if t[i] == "\\\\" && t.get(i + 1).is_some_and(|x| x == "\\end") {
            t.remove(i);
            continue;
        }
        i += 1;
    }
    // 5) 模型偶尔输出连分式写法 \cfrac：改成普通的 \frac
    for x in t.iter_mut() {
        if x == "\\cfrac" {
            *x = "\\frac".into();
        }
    }
    // 6) 拼接：命令后面紧跟字母 / 数字时留一个空格
    let mut out = String::new();
    let mut prev_cmd = false;
    for x in &t {
        if prev_cmd && x.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) {
            out.push(' ');
        }
        out.push_str(x);
        prev_cmd = is_cmd(x);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::tidy;

    #[test]
    fn tidy_model_output() {
        assert_eq!(tidy("E = m c ^ { 2 }"), "E=mc^{2}");
        assert_eq!(tidy("\\operatorname { l o g } p _ { \\theta }"), "\\log p_{\\theta}");
        assert_eq!(tidy("\\operatorname* { l i m } _ { n \\to \\infty }"), "\\lim_{n\\to\\infty}");
        assert_eq!(tidy("\\mathrm { d a t a }"), "\\mathrm{data}");
        assert_eq!(tidy("\\cfrac { a } { b }"), "\\frac{a}{b}");
        assert_eq!(tidy("\\operatorname { s o f t m a x }"), "\\operatorname{softmax}");
        assert_eq!(tidy("\\| w \\| _ { 2 } \\leq 1"), "\\|w\\|_{2}\\leq 1");
        assert_eq!(
            tidy("A = \\left[ \\begin{matrix} { a _ { 1 1 } } & { a _ { 1 2 } } \\\\ { a _ { 2 1 } } & { a _ { 2 2 } } \\\\ \\end{matrix} \\right]"),
            "A=\\begin{bmatrix}a_{11}&a_{12}\\\\a_{21}&a_{22}\\end{bmatrix}"
        );
        assert_eq!(
            tidy("f ( x ) = \\begin{cases} { x ^ { 2 } } & { x \\geq 0 } \\\\ { - x } & { x < 0 } \\\\ \\end{cases}"),
            "f(x)=\\begin{cases}x^{2}&x\\geq 0\\\\-x&x<0\\end{cases}"
        );
    }
}
