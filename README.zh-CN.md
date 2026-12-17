<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="112" alt="Lumigloss 图标">

# Lumigloss

**读英文论文，不用再来回切窗口。**<br>
划词翻译、截图翻译、公式转 LaTeX，全部在你自己的电脑上离线完成。

[![macOS](https://img.shields.io/badge/macOS_13.3+-Apple_芯片-111?logo=apple&logoColor=white)](#下载)
[![Windows](https://img.shields.io/badge/Windows_10%2F11-64_位-0078D4?logo=windows&logoColor=white)](#下载)
[![离线](https://img.shields.io/badge/完全离线-无需账号与_API_Key-34C759)](#隐私)
[![许可](https://img.shields.io/badge/许可-GPL--3.0-blue)](#许可)
[![技术栈](https://img.shields.io/badge/Rust_+_Tauri_2-小巧快速-DEA584?logo=rust&logoColor=white)](docs/DEVELOPMENT.md)

[English](README.md) · **简体中文**

<img src="docs/images/hero.png" alt="Lumigloss 翻译论文摘要、识别公式" width="100%">

</div>

## 为什么做 Lumigloss

读英文文献的日常往往是这样的：

1. 复制一段话。
2. 切到浏览器里的翻译网站，粘贴。
3. 手动删掉 PDF 带来的换行和断词。
4. 再切回来接着读。

碰到公式更麻烦，只能对着屏幕一个符号一个符号地敲 LaTeX。

Lumigloss 是一个常驻菜单栏（Windows 上是托盘）的小工具，把这些步骤都省掉了：

- **选中文字，按 <kbd>⌥ D</kbd>**：译文就出现在光标旁边，一段话约半秒。PDF 里的断行和连字符会自动处理好。
- **选不中的文字**：按 <kbd>⌥ S</kbd> 框一下。扫描版 PDF、论文插图、PPT、视频字幕都能翻。
- **要用公式**：按 <kbd>⌥ F</kbd> 框住公式，直接得到能粘贴进论文或笔记的 LaTeX。
- **稿子不外传**：所有模型都在本机运行。未发表的论文、审稿意见、组会材料都不会上传到任何地方。

名字由 *lumi*（光）和 *gloss* 组成。gloss 在语言学里指写在原文旁边的译注，Lumigloss 做的正是这件事：把译文放在你正在读的文字旁边。

> [!NOTE]
> Lumigloss 主要面向**中英互译**。默认的翻译模型 QuickMT 是专门的中英互译模型；可选的 PLaMo 模型额外支持 50 多种语言。

### 适合谁

| | |
| --- | --- |
| 🎓 **本科生、硕士生、博士生** | 读论文、读英文教材更快。写完英文摘要，可以反向翻译回中文，检查意思有没有写偏。 |
| 🔬 **科研人员、审稿人** | 审稿中的稿件可以直接在本地翻译，不用上传到在线翻译网站。 |
| 🧑‍💻 **工程师** | 读英文文档、Issue 和报错信息。图片和终端里的文字，截图就能翻。 |

## 功能

<table>
<tr>
<td width="50%" valign="top">

### 划词翻译 · <kbd>⌥ D</kbd>

在任何程序里选中文字后按快捷键，PDF 阅读器、浏览器、Word、IDE 都可以。Lumigloss 通过系统的辅助功能接口直接读取选中的内容，大多数程序里完全不动你的剪贴板。

- **自动清理 PDF 文本**：合并被拆开的行，修复断词（`mod- ule` → `module`），还可以选择去掉代码注释符号。
- **原文可改**：改完按回车重新翻译，中英方向一键对调。
- **多个模型并排显示**，译文逐字流式输出。

</td>
<td width="50%"><img src="docs/images/translate-light.png" alt="翻译窗口"></td>
</tr>
<tr>
<td width="50%"><img src="docs/images/formula-light.png" alt="公式识别"></td>
<td width="50%" valign="top">

### 公式识别 · <kbd>⌥ F</kbd>

在 PDF、PPT、网页上框住一个公式，Lumigloss 用 **Pix2Text MFR 1.5** 识别，约 0.3 秒出结果：

- **KaTeX 实时渲染预览**，识别得对不对一眼就能看出来。
- **LaTeX 可以直接改**，改一个符号，预览立刻跟着变。
- 可复制为 `LaTeX`、`$…$`、`$$…$$` 三种格式，默认识别完就自动复制。

</td>
</tr>
<tr>
<td width="50%" valign="top">

### 截图翻译 · <kbd>⌥ S</kbd>

专治选不中的文字：扫描版 PDF、论文插图、幻灯片、视频字幕。拖出一个框，松开鼠标就识别并翻译；单击某个窗口，可以翻译整个窗口。

三种本地文字识别引擎：

- **Apple Vision**：macOS 默认。
- **PP-OCRv5**：内置，Windows 默认，中文最准。
- **OCRia-nano-1.5**：可选下载，速度快约 3 倍。

</td>
<td width="50%"><img src="docs/images/translate-dark.png" alt="中译英（深色模式）"></td>
</tr>
<tr>
<td width="50%"><img src="docs/images/screenshot-tool.png" alt="截图标注"></td>
<td width="50%" valign="top">

### 截图标注 · <kbd>⌥ ⇧ S</kbd>

一个完整的截图工具：

- 放大镜和取色。
- 自动识别窗口，8 个控制点调整选区。
- **画笔**：6 种颜色。
- **白色覆盖**：用纯白完全遮住敏感信息，不像马赛克那样可能被还原。
- 按 Retina 原始分辨率复制，或保存为 PNG。

</td>
</tr>
</table>

<table>
<tr>
<td width="50%"><img src="docs/images/settings-models.png" alt="模型设置"></td>
<td width="50%"><img src="docs/images/settings-hotkeys.png" alt="快捷键设置（深色）"></td>
</tr>
</table>

此外，Lumigloss 跟随系统的浅色和深色模式，可以更换窗口底色，支持缩放比例不同的多块显示器，所有快捷键都可以重新录制。

## 下载

在 **[Releases](../../releases/latest)** 下载最新版本：

| 平台 | 文件 | 要求 |
| --- | --- | --- |
| **macOS** | `Lumigloss_<版本>_aarch64.dmg` | macOS 13.3 及以上，Apple 芯片（M1 及更新） |
| **Windows** | `Lumigloss-Setup-<版本>-x64.exe`（安装版）<br>`Lumigloss-<版本>-win-x64-portable.zip`（免安装版） | Windows 10（1809 及以上）或 Windows 11，64 位；需要 [Microsoft Visual C++ 运行库](https://aka.ms/vs/17/release/vc_redist.x64.exe) 和 WebView2（Windows 11 已自带） |

每个版本都附有 SHA-256 校验值。下载后可以核对：macOS 上用 `shasum -a 256 <文件>`，Windows 上用 `certutil -hashfile <文件> SHA256`。

### macOS 安装

1. 打开 DMG，把 **Lumigloss** 拖进「应用程序」。请先放进「应用程序」再授权。
2. 安装包没有经过苹果公证，第一次打开会被拦截。到「系统设置 → 隐私与安全性」底部点「仍要打开」，或者在终端执行：
   ```bash
   xattr -dr com.apple.quarantine /Applications/Lumigloss.app
   ```
3. Lumigloss 会打开「权限」页，分别点「辅助功能」（划词翻译需要）和「屏幕录制」（截图需要）旁边的「允许」：
   - 系统设置打开后，右下角会出现一个步骤提示。
   - 如果列表里没有 Lumigloss，点列表下方的 **＋**，在「应用程序」里选中 Lumigloss，再打开开关。macOS 27 起，应用不会再自动出现在这两个列表里，也不能拖进去。
   - 在选择窗口里找不到时：点提示里的「复制路径」，在选择窗口中按 <kbd>⌘ ⇧ G</kbd>，粘贴后回车即可。

   <img src="docs/images/settings-permissions.png" width="560" alt="权限页">

4. 到「模型」页下载翻译模型。权限页上也有直达按钮。

### Windows 安装

1. 双击 `Lumigloss-Setup-<版本>-x64.exe`。只为当前用户安装，**不需要管理员权限**。
2. 安装程序没有代码签名，SmartScreen 可能提示「Windows 已保护你的电脑」，点「更多信息 → 仍要运行」即可。
3. 如果系统缺少 Microsoft Visual C++ 运行库，安装程序会提示并打开微软官方下载页面，装好后再启动 Lumigloss。
4. 第一次启动会打开「设置 → 模型」，点 QuickMT 的「下载」（约 420 MB，支持断点续传）。
5. Lumigloss 常驻在任务栏右下角：左键单击图标打开翻译窗口，右键是菜单。

> [!TIP]
> 模型默认从国内镜像 **hf-mirror.com** 下载。在海外可以到「模型」页底部把「下载源」改成 **Hugging Face**。一个下载源失败时，Lumigloss 会自动换另一个。

## 快捷键

| 功能 | macOS | Windows |
| --- | --- | --- |
| 划词翻译 | <kbd>⌥ D</kbd> | <kbd>Alt</kbd> + <kbd>D</kbd> |
| 截图翻译 | <kbd>⌥ S</kbd> | <kbd>Alt</kbd> + <kbd>S</kbd> |
| 公式识别 | <kbd>⌥ F</kbd> | <kbd>Alt</kbd> + <kbd>F</kbd> |
| 截图标注 | <kbd>⌥ ⇧ S</kbd> | <kbd>Alt</kbd> + <kbd>Shift</kbd> + <kbd>S</kbd> |
| 关闭窗口 / 取消 | <kbd>Esc</kbd> | <kbd>Esc</kbd> |

所有快捷键都可以在「设置 → 快捷键」里重新录制。截图工具里还有这些按键：

- <kbd>P</kbd>：画笔
- <kbd>W</kbd>：白色覆盖
- <kbd>⌘ Z</kbd>：撤销
- <kbd>⌘ S</kbd>：保存
- <kbd>回车</kbd> 或双击：复制

## 模型

全部在本机 CPU 上运行（PLaMo 在 Mac 上用 Apple GPU 加速），任何模型都不会访问服务器。所有下载的文件都固定到经过测试的版本，并逐个校验 SHA-256。

| 模型 | 用途 | 体积 | 速度* | 许可 |
| --- | --- | --- | --- | --- |
| [QuickMT](https://huggingface.co/quickmt/quickmt-en-zh) 中英互译（int8） | 翻译（默认） | 420 MB，需下载 | 一段话约 0.5 秒 | CC BY 4.0 |
| [PLaMo 3 Translate 0.8B](https://huggingface.co/pfnet/plamo-3-translate-0.8b-GGUF) | 翻译，50 多种语言（可选） | 550 MB，需下载 | 较慢，译文更通顺 | PLaMo Community License |
| Apple Vision | 文字识别（macOS 默认） | 系统自带 | 最快 | — |
| [PP-OCRv5 mobile](https://github.com/PaddlePaddle/PaddleOCR) | 文字识别（Windows 默认） | 21 MB，内置 | 约 0.2 秒 | Apache-2.0 |
| [OCRia-nano-1.5](https://huggingface.co/llamaindex/OCRia-nano) | 文字识别（快速，可选） | 27 MB，同意许可后下载 | 约 0.06 秒（Windows 约 0.09 秒） | OCRia-nano Model License |
| [Pix2Text MFR 1.5](https://huggingface.co/breezedeus/pix2text-mfr-1.5)（int8） | 公式转 LaTeX | 31 MB，内置 | 约 0.3 秒 | MIT |

<sub>* 在 4 线程的 x86 测试机上测得，Apple 芯片的 Mac 通常更快。</sub>

<details>
<summary><b>文字识别准确率（114 张截图）</b></summary>

测试图包括论文、网页、中文文章和中英混排，分 1 倍和 Retina 2 倍两种分辨率。指标是字符错误率，计算时忽略空白：

| | 英文 | 中文 | 中英混排 | 混排验证集 | 平均耗时 |
| --- | --- | --- | --- | --- | --- |
| PP-OCRv5 mobile | 0.31% | 0.98% | 1.47% | 1.74% | 211 ms |
| OCRia-nano-1.5（Lumigloss 调整版） | 0.36% | 1.55% | 1.77% | 1.81% | 62 ms |

公式识别：30 个测试公式中，有 27 个的识别结果重新渲染后与原图一致。测试公式覆盖分式、根式、求和与积分、矩阵、希腊字母、注意力公式等。

测试方法和更多数据见[更新记录](CHANGELOG.md)的 3.5.0 和 3.3.0。
</details>

## 隐私

- 翻译、文字识别、公式识别都在**本机**完成。没有账号，不收集任何使用数据，不需要 API Key，也不检查更新。
- 只有下载模型时才会联网，从 hf-mirror.com 或 Hugging Face 下载。
- 划词翻译需要借用复制功能时，会在之后把剪贴板恢复原样。
- 日志只记录耗时和字符数量，不记录你选中或翻译的文字。

详见 [PRIVACY.md](PRIVACY.md)。

## 常见问题

<details>
<summary><b>翻译质量够读论文吗？</b></summary>

QuickMT 是一个只做中英互译的 2 亿参数模型，速度很快，处理学术文本通常也比较准，但终究是机器翻译。它适合用来加快阅读，不建议直接拿来当作自己论文的最终译文。遇到难句，可以同时开启 PLaMo，把两个译文并排对照着看。
</details>

<details>
<summary><b>为什么 OCRia-nano 不是内置的？</b></summary>

它的模型许可证不是开源许可证：个人使用和研究免费，但对商业使用有限制（见[许可](#许可)）。所以 Lumigloss 不随软件分发它。在「设置 → 模型 → 文字识别」里点「下载…」，读完许可要点、勾选同意后，Lumigloss 会替你从 Hugging Face 下载。
</details>

<details>
<summary><b>支持 Intel 芯片的 Mac 吗？</b></summary>

不支持。macOS 版只面向 Apple 芯片（M1 及更新）。
</details>

<details>
<summary><b>在某些程序里划词取不到文字？</b></summary>

- 先确认「设置 → 权限」里「辅助功能」显示「已允许」。重新安装或更新应用后，可能需要在系统设置里把开关关掉再打开。
- 在 macOS 上，有些程序（部分 Electron、Java 程序）不提供选中的文字。遇到这种情况，Lumigloss 会改为执行这个程序自己的「编辑 → 复制」菜单，而不是模拟按键，所以也不会和罗技 Options+ 这类鼠标软件发出的快捷键冲突。
- 还是不行的话，请[提交 Issue](../../issues/new/choose)，附上 `lumigloss.log` 和出问题的程序名称。
</details>

<details>
<summary><b>设置和日志在哪里？</b></summary>

- **macOS**：`~/Library/Application Support/Lumigloss/`，包括 `config.json`、`lumigloss.log` 和下载的模型。
- **Windows**：`%APPDATA%\Lumigloss\`

遇到问题时，请在 Issue 里附上 `lumigloss.log`。发送前请先看一遍，删掉不想公开的内容。
</details>

<details>
<summary><b>怎么卸载？</b></summary>

- **macOS**：退出 Lumigloss，把它从「应用程序」里删掉。如果想连设置和模型一起清理，再删除 `~/Library/Application Support/Lumigloss/`。
- **Windows**：在「设置 → 应用」里找到「Lumigloss 翻译」，点卸载。卸载时会询问是否一并删除设置和已下载的模型。
</details>

## 从源码构建

Lumigloss 用 Rust + Tauri 2 编写，界面是纯 HTML/CSS/JS，不需要前端构建工具。

```bash
bash scripts/build-macos.sh                 # 在 Apple 芯片的 Mac 上构建 → dist/*.dmg
bash scripts/build-windows.sh               # 在 Linux 上交叉编译 → dist/Lumigloss-Setup-*.exe
cd src-tauri && cargo test --release        # 运行测试
```

架构、各平台的实现细节、评测和打包流程见 **[开发文档](docs/DEVELOPMENT.md)**，版本变化见 **[更新记录](CHANGELOG.md)**。欢迎参与开发，提交前请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)；安全问题请按 [SECURITY.md](SECURITY.md) 私下报告。

## 致谢

Lumigloss 建立在这些优秀的项目之上：

- **翻译**：[QuickMT](https://huggingface.co/quickmt)（int8 版由 [value-productions](https://huggingface.co/value-productions) 转换）、[CTranslate2](https://github.com/OpenNMT/CTranslate2)、Preferred Networks 的 [PLaMo 3 Translate](https://huggingface.co/pfnet/plamo-3-translate-0.8b-GGUF)（**Built with PLaMo**）、[llama.cpp](https://github.com/ggml-org/llama.cpp)
- **文字识别**：[PaddleOCR PP-OCRv5](https://github.com/PaddlePaddle/PaddleOCR)、LlamaIndex 的 [OCRia-nano](https://huggingface.co/llamaindex/OCRia-nano)，推理代码改编自 [LiteParse](https://github.com/run-llama/liteparse)（Apache-2.0）
- **公式**：breezedeus 的 [Pix2Text MFR](https://huggingface.co/breezedeus/pix2text-mfr-1.5)、[KaTeX](https://katex.org)
- **运行时**：[Tauri](https://tauri.app)、[ONNX Runtime](https://onnxruntime.ai)、[objc2](https://github.com/madsmtm/objc2)
- **macOS 权限引导**：交互参考了 [Orca](https://github.com/stablyai/orca)（MIT）的授权流程

## 许可

Lumigloss 是自由软件，以 **GNU 通用公共许可证第 3 版或（由你选择）任何更新版本**（GPL-3.0-or-later，见 [LICENSE](LICENSE)）发布。[NOTICE](NOTICE) 中附加了一条 GPL 第 7 条链接例外，允许 Lumigloss 与它用到的 CTranslate2、Intel OpenMP / oneMKL、ONNX Runtime 二进制一起分发。

第三方代码、字体和运行库保留各自的许可证，完整列表和许可证全文见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) 和 [licenses/](licenses/)。

模型**不在** GPL 范围内，各自遵循自己的许可证，见上面的[模型](#模型)表。尤其注意：

- **PLaMo**：个人和学术使用免费；商业使用需要先向 Preferred Networks 登记，且仅限上一财年营收不超过 10 亿日元的个人或机构。详见 [PLaMo Community License](https://huggingface.co/pfnet/plamo-3-translate-0.8b-GGUF/blob/main/LICENSE/en)。
- **OCRia-nano**：个人使用和研究免费；年收入或融资超过 200 万美元的机构的商业使用，以及用于与其竞争的文档解析或 OCR 服务，需要另行授权。详见 [OCRia-nano Model License](https://huggingface.co/llamaindex/OCRia-nano/blob/main/LICENSE)。

Lumigloss 与 Apple、Microsoft、Intel、LlamaIndex、Preferred Networks、百度等公司没有关联，文中提到的产品名称和商标归各自所有者。
