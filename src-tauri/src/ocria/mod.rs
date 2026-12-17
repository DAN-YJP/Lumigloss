//! OCRia-nano-1.5（LlamaIndex，2026）：可选的第三种文字识别引擎（Windows 上是第二种）。
//!
//! - 推理代码：`nano/` 目录，来自 LiteParse 2.26.0（Apache-2.0，见 LICENSE-Apache-2.0.txt），只保留 OCR 部分
//!   （行检测 → 脚本路由 → 拉丁 / 中日韩 / 从右到左 / 其它文字四个识别器），不含表格与版面模型；
//!   另有两处针对中英混排截图的改动（见 nano/mod.rs 开头）。
//! - 模型：v1.5.2（Hugging Face llamaindex/OCRia-nano，提交 10a92129）。模型权重、字符集和元数据使用
//!   OCRia-nano Model License（不是开源许可证；Attachment A 限制：年收入或融资超过 200 万美元的机构的商业使用、
//!   以及与 LlamaIndex 竞争的文档解析 / OCR 服务需另行授权），因此**不随安装包和源码仓库分发**：
//!   用户在「设置 → 模型」里阅读并同意许可证后才会下载（见 models::ocria()，逐个文件校验 SHA-256），
//!   macOS 下载 int8 识别器，其它平台下载 u8 识别器（约 27 MB），许可证全文一起保存在模型目录里。
//!   LiteParse 推理代码不属于该许可证所说的 Licensed Code，仍按 Apache-2.0 使用。
//! - 与 PP-OCRv5 共用同一个 ONNX Runtime。

pub mod nano;

use std::path::Path;

use crate::platform::OcrLine;

/// 一行识别结果（LiteParse 的 OcrResult，原样保留字段，供 nano 模块使用）。
#[derive(Debug, Clone)]
pub struct OcrResult {
    pub text: String,
    /// [x1, y1, x2, y2]，像素
    pub bbox: [f32; 4],
    pub confidence: f32,
    pub polygon: Option<[[f32; 2]; 4]>,
    pub words: Vec<OcrWord>,
    pub rotation: Option<f32>,
    pub faint: bool,
}

/// 行内一个词的位置。
#[derive(Debug, Clone)]
pub struct OcrWord {
    pub text: String,
    pub bbox: [f32; 4],
}

pub struct OcriaNano {
    engine: nano::OcriaEngine,
}

impl OcriaNano {
    /// 加载模型（约 0.1 秒）。`lib`：ONNX Runtime 动态库；`threads`：推理线程数。
    pub fn new(lib: &Path, dir: &Path, threads: usize) -> anyhow::Result<Self> {
        let opts = nano::OcriaOptions { threads, ..Default::default() };
        let engine = nano::OcriaEngine::load(dir, Some(lib), opts).map_err(|e| anyhow::anyhow!("加载 OCRia-nano-1.5 失败：{e}"))?;
        Ok(OcriaNano { engine })
    }

    pub fn run(&self, img: &image::RgbImage) -> anyhow::Result<Vec<OcrLine>> {
        let res = self.engine.run(img.as_raw(), img.width(), img.height()).map_err(|e| anyhow::anyhow!("OCRia-nano-1.5：{e}"))?;
        Ok(res
            .into_iter()
            .map(|r| OcrLine { text: r.text, x0: r.bbox[0] as f64, y0: r.bbox[1] as f64, x1: r.bbox[2] as f64, y1: r.bbox[3] as f64 })
            .collect())
    }
}
