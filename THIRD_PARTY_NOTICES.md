# 第三方声明（Third-Party Notices）

Lumigloss 自身的源代码以 [GNU GPL v3.0 或更新版本](LICENSE)（GPL-3.0-or-later）发布，并附有 [`NOTICE`](NOTICE) 中所述的 GPL 第 7 条链接例外。本文件列出 Lumigloss 使用、修改或随安装包分发的第三方代码、字体、运行库和模型，以及它们各自的许可证。许可证全文在 [`licenses/`](licenses/) 目录里，安装包里的副本位于：

- macOS：`Lumigloss.app/Contents/Resources/resources/licenses/`
- Windows：`<安装目录>\resources\licenses\`

也可以在软件的「设置 → 关于 → 查看全部第三方许可证」里打开。

> **模型不在 GPL 范围内。** 每个模型都有自己的许可证，见下面的「模型」一节。

## 1. 包含在源码仓库里的第三方代码

| 组件 | 位置 | 许可证 | 许可证全文 | 说明 |
| --- | --- | --- | --- | --- |
| [LiteParse](https://github.com/run-llama/liteparse) 2.26.0 的 OCRia-nano 推理代码 | `src-tauri/src/ocria/nano/` | Apache-2.0 | `src-tauri/src/ocria/LICENSE-Apache-2.0.txt`、`licenses/LiteParse-Apache-2.0.txt` | **有修改**：只保留 OCR 部分；修改处标有「Lumigloss 改动」（原注释为 Glance），说明见 `nano/mod.rs` 文件开头。OCRia-nano 模型许可证明确说明 LiteParse 不属于其 “Licensed Code” |
| [CTranslate2](https://github.com/OpenNMT/CTranslate2) 4.9.1 头文件 | `src-tauri/ct2shim/include/ctranslate2/` | MIT | `src-tauri/ct2shim/LICENSE-CTranslate2` | 原样复制，只用于编译 Windows 桥接层 |
| [FlashAttention](https://github.com/Dao-AILab/flash-attention) 头文件（经 CTranslate2 引入） | `src-tauri/ct2shim/include/ctranslate2/ops/flash-attention/` | BSD-3-Clause | `licenses/FlashAttention-BSD-3-Clause.txt` | 原样复制 |
| [nlohmann/json](https://github.com/nlohmann/json) | `src-tauri/ct2shim/include/nlohmann/` | MIT | `licenses/nlohmann-json-MIT.txt` | 原样复制 |
| [half](https://half.sourceforge.net/)（Christian Rau） | `src-tauri/ct2shim/include/half_float/` | MIT | `licenses/half-MIT.txt` | 原样复制 |
| [KaTeX](https://katex.org) | `ui/katex/` | MIT | `ui/katex/LICENSE.txt` | 公式渲染预览 |
| [Inter](https://rsms.me/inter/) 字体 | `ui/fonts/inter-*.woff2` | SIL OFL 1.1 | `ui/fonts/OFL-Inter.txt` | 只在 Windows 版使用；字体族在 CSS 里改名为 “Lumigloss Sans” 引用，字体文件本身未修改 |
| [Noto Sans SC](https://fonts.google.com/noto/specimen/Noto+Sans+SC)（思源黑体）字体 | `ui/fonts/noto-sans-sc-*.woff2` | SIL OFL 1.1 | `ui/fonts/OFL-NotoSansSC.txt` | 只在 Windows 版使用；按 Unicode 范围拆分的 woff2 子集 |
| [PP-OCRv5](https://github.com/PaddlePaddle/PaddleOCR) 字符表 | `src-tauri/assets/ppocrv5-keys.txt` | Apache-2.0 | `licenses/PaddleOCR-Apache-2.0.txt` | 识别模型的字符字典 |

## 2. 编译进程序的依赖

| 组件 | 许可证 | 说明 |
| --- | --- | --- |
| [Tauri](https://tauri.app) 及其插件 | MIT 或 Apache-2.0 | 应用框架 |
| 其它 Rust crate（约 300 个） | 大多为 MIT / Apache-2.0，也有 BSD-3-Clause、ISC、Zlib、Unicode-3.0、MPL-2.0、Unlicense 等 | 完整列表和许可证全文见 [`licenses/RUST_CRATES.md`](licenses/RUST_CRATES.md)，由 `scripts/gen_rust_licenses.py` 生成。其中 `cssparser`、`cssparser-macros`、`dtoa-short` 等少数 crate 为 MPL-2.0，未经修改，源代码可从 crates.io 获取 |
| [ct2rs](https://crates.io/crates/ct2rs) + CTranslate2（macOS，源码编译） | MIT | QuickMT 翻译推理 |

## 3. 随安装包分发的二进制组件

| 组件 | 平台 | 许可证 | 来源 |
| --- | --- | --- | --- |
| [llama.cpp](https://github.com/ggml-org/llama.cpp) `llama-server` | macOS、Windows | MIT（`licenses/llama.cpp-MIT.txt`） | 构建脚本从源码编译（固定提交） |
| [ONNX Runtime](https://onnxruntime.ai) | macOS、Windows | MIT（`licenses/ONNXRuntime-MIT.txt`）；第三方声明随包附带 | PyPI 官方发布包 `onnxruntime` |
| `ctranslate2.dll`（CTranslate2 官方 Windows 版） | Windows | CTranslate2：MIT（`CTranslate2-MIT.txt`） | PyPI 官方发布包 `ctranslate2` 4.9.1 |
| ↳ 其中静态链接的 Intel® oneMKL | Windows | Intel Simplified Software License（`windows/Intel-oneMKL-ISSL.txt`，第三方声明 `windows/Intel-oneMKL-third-party-programs.txt`） | 同上 |
| ↳ 其中静态链接的 oneDNN | Windows | Apache-2.0（`windows/oneDNN-Apache-2.0.txt`、`windows/oneDNN-third-party-programs.txt`） | 同上 |
| `libiomp5md.dll`（Intel® OpenMP 运行库） | Windows | Intel End User License Agreement for Developer Tools（`windows/Intel-OpenMP-EULA.txt`，第三方声明 `windows/Intel-OpenMP-third-party-programs.txt`） | Intel 在 PyPI 上发布的 `intel-openmp` 2025.3.0（构建时校验 SHA-256；与 ctranslate2 轮子自带的文件逐字节相同） |

`licenses/windows/` 里的文件只随 Windows 版分发（安装后位于 `resources\licenses\`）。

**Intel 组件的使用条款。** `libiomp5md.dll` 是 Intel EULA 中列出的可再分发组件（Redistributables），oneMKL 以 ISSL 授权。按照这些许可证的要求，Windows 版的最终用户须同意：不对这些 Intel 组件进行逆向工程、反编译或反汇编，也不修改其运行；它们只作为 Lumigloss 的一部分使用；不得使用 Intel 及其供应商的名称为衍生产品背书。Windows 安装程序在许可页上展示这些条款（`scripts/windows/安装许可.txt`）。以 GPL 授权的只是 Lumigloss 自己的代码，不包括这些 Intel 组件；`NOTICE` 中的链接例外允许把 Lumigloss 与它们一起分发。

**Microsoft Visual C++ 运行库不随 Lumigloss 分发**：Windows 版需要系统里已安装 [Microsoft Visual C++ 2015–2022 运行库（x64）](https://aka.ms/vs/17/release/vc_redist.x64.exe)，缺少时安装程序会引导用户从微软官网安装。

## 4. 模型

| 模型 | 许可证 | 分发方式 |
| --- | --- | --- |
| [PP-OCRv5 mobile](https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_det_onnx)（百度飞桨，检测 + 识别） | Apache-2.0 | 随安装包附带，模型目录里附有许可证 |
| [Pix2Text MFR 1.5](https://huggingface.co/breezedeus/pix2text-mfr-1.5)（breezedeus） | MIT（`licenses/Pix2Text-MFR-MIT.txt`） | 随安装包附带。**有修改**：构建时做了 int8 动态量化 |
| [QuickMT en↔zh](https://huggingface.co/quickmt/quickmt-en-zh)（int8 版由 [value-productions](https://huggingface.co/value-productions/quickmt-en-zh-int8) 转换） | CC BY 4.0 | **不随安装包分发**，用户在设置里下载 |
| [PLaMo 3 Translate 0.8B](https://huggingface.co/pfnet/plamo-3-translate-0.8b-GGUF)（Preferred Networks） | PLaMo Community License | **不随安装包分发**，用户在设置里自行选择下载；商业使用请阅读其许可证的条件 |
| [OCRia-nano-1.5](https://huggingface.co/llamaindex/OCRia-nano)（LlamaIndex, Inc.） | OCRia-nano Model License（基于 OpenRAIL-M 修改，**不是开源许可证**） | **不随安装包或源码仓库分发**。用户在「设置 → 模型 → 文字识别」里阅读许可证要点并勾选同意后，软件才从 Hugging Face 下载，许可证全文一起保存在模型目录里 |

关于 OCRia-nano Model License 的要点（以[许可证原文](https://huggingface.co/llamaindex/OCRia-nano/blob/main/LICENSE)为准）：

- 个人使用和研究（非商业研究、教学、评测）免费；
- 使用者（或其雇主、所属机构）上一年度总收入或累计融资超过 200 万美元时，除个人使用和研究外的用途需要另行取得 LlamaIndex 授权；
- 不论收入多少，不得用于与 LlamaIndex 竞争的文档解析、OCR 或信息提取产品 / 服务（研究除外）；
- 再分发模型时须附带完整许可证并传达使用限制。

## 5. 设计参考

- macOS 权限引导浮窗（把应用图标拖进系统设置权限列表）的交互参考了 [Orca](https://github.com/stablyai/orca)（MIT，`licenses/Orca-MIT.txt`）。

## 6. 商标

Apple、macOS、Apple Vision、Microsoft、Windows、Visual C++、Intel、LlamaIndex、PaddlePaddle、Hugging Face 等名称是其各自所有者的商标。Lumigloss 与这些公司没有关联，也未获得其认可。
