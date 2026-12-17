//! 百度飞桨 PP-OCRv5 mobile（检测 + 识别）。ONNX Runtime 推理（动态加载随包附带的 libonnxruntime），
//! 前后处理用纯 Rust 实现，不依赖 OpenCV。
//!
//! 截图里的文字都是正向水平排列，所以检测框用轴对齐矩形（省掉旋转矩形和透视变换），
//! 其余流程与 PaddleOCR 一致：DB 概率图 → 阈值 → 连通域 → 框得分过滤 → 按面积 / 周长外扩 →
//! 裁剪 → 缩放到高 48 → 批量识别 → CTC 解码。

use std::path::Path;
use std::sync::{Mutex, OnceLock};

use image::{imageops, imageops::FilterType, RgbImage};
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;

use crate::platform::OcrLine;

pub struct PpOcr {
    det: Mutex<Session>,
    rec: Mutex<Session>,
    chars: Vec<String>, // 0 = CTC blank，最后一个是空格
    pub thresh: f32,
    pub box_thresh: f32,
    pub unclip_ratio: f32,
}

static RUNTIME: OnceLock<Result<ort::environment::Environment, String>> = OnceLock::new();

/// 错误及其全部原因（libloading 0.9 的 Display 只有「dlopen failed」，macOS 给出的具体原因在 source 里）。
fn error_chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut cur = e.source();
    while let Some(c) = cur {
        s.push_str("：");
        s.push_str(&c.to_string());
        cur = c.source();
    }
    s
}

/// 加载 ONNX Runtime 动态库并创建运行环境（整个进程只做一次）。
pub fn init_runtime(lib: &Path) -> anyhow::Result<&'static ort::environment::Environment> {
    let r = RUNTIME.get_or_init(|| {
        if !lib.exists() {
            return Err(format!("找不到 ONNX Runtime：{}", lib.display()));
        }
        ort::init_from(lib)
            .map_err(|e| match &e {
                // macOS 拒绝加载的具体原因（签名、架构、依赖库）在 libloading 的错误链里
                ort::LoadDynamicError::Dlopen { error, .. } => format!("加载 ONNX Runtime 失败：{e}：{}", error_chain(error)),
                _ => format!("加载 ONNX Runtime 失败：{e}"),
            })?
            .with_name("lumigloss")
            .with_telemetry(false)
            .build()
            .map_err(|e| format!("初始化 ONNX Runtime 失败：{e}"))
    });
    r.as_ref().map_err(|e| anyhow::anyhow!("{e}"))
}

pub(crate) fn session(env: &ort::environment::Environment, path: &Path, threads: usize) -> anyhow::Result<Session> {
    let err = |e: &dyn std::fmt::Display| anyhow::anyhow!("加载 OCR 模型失败：{e}");
    // 只用 CPU：新版 ONNX Runtime 默认按设备自动选择执行器，macOS 上会在加载时先把模型编译成 CoreML（慢且结果略有差异）。
    // 关掉 CPU 内存池：内存池会长到处理过的最大截图所需的大小并一直占着（大截图后常驻可达 400 MB）。
    let cpu = ort::ep::CPU::default().with_arena_allocator(false).build();
    Session::builder(env)
        .map_err(|e| err(&e))?
        .with_auto_device(ort::session::builder::AutoDevicePolicy::PreferCPU)
        .map_err(|e| err(&e))?
        .with_execution_providers([cpu])
        .map_err(|e| err(&e))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| err(&e))?
        .with_intra_threads(threads)
        .map_err(|e| err(&e))?
        .with_memory_pattern(false)
        .map_err(|e| err(&e))?
        .commit_from_file(path)
        .map_err(|e| err(&e))
}

impl PpOcr {
    /// dir 里需要 det.onnx、rec.onnx、keys.txt（每行一个字符）。
    /// lib：libonnxruntime 动态库路径；dir：模型目录。
    pub fn new(lib: &Path, dir: &Path, threads: usize) -> anyhow::Result<Self> {
        let env = init_runtime(lib)?;
        let keys = std::fs::read_to_string(dir.join("keys.txt"))?;
        let mut chars = vec![String::new()];
        chars.extend(keys.split('\n').map(|s| s.trim_end_matches('\r').to_string()));
        if chars.last().is_some_and(|s| s.is_empty()) {
            chars.pop();
        }
        chars.push(" ".into());
        Ok(PpOcr {
            det: Mutex::new(session(env, &dir.join("det.onnx"), threads)?),
            rec: Mutex::new(session(env, &dir.join("rec.onnx"), threads)?),
            chars,
            thresh: 0.3,
            box_thresh: 0.6,
            unclip_ratio: 1.5,
        })
    }

    pub fn run(&self, img: &RgbImage) -> anyhow::Result<Vec<OcrLine>> {
        let boxes = self.detect(img)?;
        if boxes.is_empty() {
            return Ok(Vec::new());
        }
        let crops: Vec<RgbImage> = boxes
            .iter()
            .map(|b| imageops::crop_imm(img, b[0], b[1], b[2] - b[0], b[3] - b[1]).to_image())
            .collect();
        let texts = self.recognize(&crops)?;
        Ok(boxes
            .iter()
            .zip(texts)
            .filter(|(_, (t, s))| !t.trim().is_empty() && *s >= 0.5)
            .map(|(b, (t, _))| OcrLine { text: t.trim().to_string(), x0: b[0] as f64, y0: b[1] as f64, x1: b[2] as f64, y1: b[3] as f64 })
            .collect())
    }

    // ------------------------------------------------------------------ 检测
    /// 缩放比例：大图限制长边，小截图（只框了一两行）适当放大，最后对齐到 32 的倍数。
    fn det_size(w: u32, h: u32) -> (u32, u32) {
        let (w, h) = (w as f64, h as f64);
        let mut r = 1.0;
        if w.max(h) > 2240.0 {
            r = 2240.0 / w.max(h);
        }
        if w.max(h) * r < 800.0 && w.min(h) * r < 200.0 {
            r = (800.0 / w.max(h)).min(2.0);
        }
        if w.min(h) * r < 64.0 {
            r = 64.0 / w.min(h);
        }
        let a = |v: f64| ((v * r / 32.0).round() as u32 * 32).max(32);
        (a(w), a(h))
    }

    /// 返回轴对齐的文字框 [x0, y0, x1, y1]（原图像素）。
    pub fn detect(&self, img: &RgbImage) -> anyhow::Result<Vec<[u32; 4]>> {
        let (sw, sh) = img.dimensions();
        let (dw, dh) = Self::det_size(sw, sh);
        let resized = imageops::resize(img, dw, dh, FilterType::Triangle);
        // PaddleOCR 用 BGR 通道顺序 + ImageNet 均值方差
        let mean = [0.485f32, 0.456, 0.406];
        let std = [0.229f32, 0.224, 0.225];
        let (h, w) = (dh as usize, dw as usize);
        let mut data = vec![0f32; 3 * h * w];
        for (x, y, px) in resized.enumerate_pixels() {
            for c in 0..3 {
                let v = px[2 - c] as f32 / 255.0; // c=0 → B
                data[c * h * w + y as usize * w + x as usize] = (v - mean[c]) / std[c];
            }
        }
        let mut det = self.det.lock().unwrap();
        let out = det.run(ort::inputs![Tensor::from_array(([1usize, 3, h, w], data))?])?;
        let (shape, prob) = out[0].try_extract_tensor::<f32>()?;
        let (ph, pw) = (shape[2] as usize, shape[3] as usize);
        let p = |x: usize, y: usize| prob[y * pw + x];

        // 连通域（4 邻接）
        let mut seen = vec![false; pw * ph];
        let mut boxes = Vec::new();
        let mut stack = Vec::new();
        for sy in 0..ph {
            for sx in 0..pw {
                if seen[sy * pw + sx] || p(sx, sy) <= self.thresh {
                    continue;
                }
                let (mut x0, mut y0, mut x1, mut y1) = (sx, sy, sx, sy);
                seen[sy * pw + sx] = true;
                stack.push((sx, sy));
                while let Some((x, y)) = stack.pop() {
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    y0 = y0.min(y);
                    y1 = y1.max(y);
                    let mut push = |nx: usize, ny: usize| {
                        let i = ny * pw + nx;
                        if !seen[i] && p(nx, ny) > self.thresh {
                            seen[i] = true;
                            stack.push((nx, ny));
                        }
                    };
                    if x > 0 { push(x - 1, y); }
                    if x + 1 < pw { push(x + 1, y); }
                    if y > 0 { push(x, y - 1); }
                    if y + 1 < ph { push(x, y + 1); }
                }
                let (bw, bh) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
                if bw.min(bh) < 3.0 {
                    continue;
                }
                // 框得分：框内概率均值（与 PaddleOCR 的 box_score_fast 一致）
                let mut sum = 0.0f32;
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        sum += p(x, y);
                    }
                }
                if sum / (bw * bh) < self.box_thresh {
                    continue;
                }
                // 外扩：距离 = 面积 × 系数 / 周长
                let d = bw * bh * self.unclip_ratio / (2.0 * (bw + bh));
                let (fx, fy) = (sw as f32 / pw as f32, sh as f32 / ph as f32);
                let bx0 = ((x0 as f32 - d) * fx).max(0.0) as u32;
                let by0 = ((y0 as f32 - d) * fy).max(0.0) as u32;
                let bx1 = (((x1 + 1) as f32 + d) * fx).min(sw as f32) as u32;
                let by1 = (((y1 + 1) as f32 + d) * fy).min(sh as f32) as u32;
                if bx1 > bx0 + 4 && by1 > by0 + 4 {
                    boxes.push([bx0, by0, bx1, by1]);
                }
            }
        }
        boxes.sort_by_key(|b| (b[1], b[0]));
        Ok(boxes)
    }

    // ------------------------------------------------------------------ 识别
    pub fn recognize(&self, crops: &[RgbImage]) -> anyhow::Result<Vec<(String, f32)>> {
        let mut results = vec![(String::new(), 0.0f32); crops.len()];
        let ratio = |c: &RgbImage| c.width() as f32 / c.height().max(1) as f32;
        let mut order: Vec<usize> = (0..crops.len()).collect();
        order.sort_by(|a, b| ratio(&crops[*a]).partial_cmp(&ratio(&crops[*b])).unwrap());
        for chunk in order.chunks(8) {
            let max_ratio = chunk.iter().map(|i| ratio(&crops[*i])).fold(0.0f32, f32::max);
            let width = ((48.0 * max_ratio).ceil() as usize).clamp(320, 3200);
            let n = chunk.len();
            let plane = 48 * width;
            let mut data = vec![0f32; n * 3 * plane];
            for (k, &i) in chunk.iter().enumerate() {
                let c = &crops[i];
                let rw = ((48.0 * ratio(c)).ceil() as u32).clamp(1, width as u32);
                let r = imageops::resize(c, rw, 48, FilterType::Triangle);
                for (x, y, px) in r.enumerate_pixels() {
                    for ch in 0..3 {
                        data[(k * 3 + ch) * plane + y as usize * width + x as usize] = (px[2 - ch] as f32 / 255.0 - 0.5) / 0.5;
                    }
                }
            }
            let mut rec = self.rec.lock().unwrap();
            let out = rec.run(ort::inputs![Tensor::from_array(([n, 3usize, 48, width], data))?])?;
            let (shape, probs) = out[0].try_extract_tensor::<f32>()?; // [N, T, C]
            let (t_len, n_cls) = (shape[1] as usize, shape[2] as usize);
            for (k, &i) in chunk.iter().enumerate() {
                let (mut text, mut scores, mut prev) = (String::new(), Vec::new(), 0usize);
                for t in 0..t_len {
                    let (mut best, mut bp) = (0usize, f32::MIN);
                    for c in 0..n_cls {
                        let v = probs[(k * t_len + t) * n_cls + c];
                        if v > bp {
                            bp = v;
                            best = c;
                        }
                    }
                    if best != 0 && best != prev {
                        if let Some(ch) = self.chars.get(best) {
                            text.push_str(ch);
                            scores.push(bp);
                        }
                    }
                    prev = best;
                }
                let s = if scores.is_empty() { 0.0 } else { scores.iter().sum::<f32>() / scores.len() as f32 };
                results[i] = (text, s);
            }
        }
        Ok(results)
    }
}
