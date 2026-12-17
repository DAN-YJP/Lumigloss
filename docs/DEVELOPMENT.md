# Lumigloss 开发文档

> 面向开发者：架构、模型与评测、构建与打包。用户文档见 [README](../README.zh-CN.md)，更新记录见 [CHANGELOG](../CHANGELOG.md)。

## 概览

macOS 13.3 及以上（Apple 芯片）和 Windows 10/11 共用同一套 Rust（Tauri 2）代码和界面：
macOS 上常驻菜单栏，使用系统原生的红绿灯、毛玻璃；Windows 上常驻任务栏通知区域，使用 WebView2，Windows 11 上为系统圆角和阴影。
下文快捷键以 macOS 写法为例，Windows 上分别是 `Alt + D`、`Alt + S`、`Alt + F`、`Alt + Shift + S`。Windows 版的差异见「[Windows 版](#windows-版)」。

| 功能 | 默认快捷键 | 实现 |
| --- | --- | --- |
| 划词翻译 | `⌥ D` | 辅助功能 API 直接读取选中文字（不碰剪贴板）；读不到时执行前台程序的「编辑 → 复制」菜单项（不模拟按键）并恢复剪贴板 |
| 截图翻译 | `⌥ S` | 极简框选：松开鼠标立即用 Apple Vision 识别并翻译（单击窗口 = 翻译整个窗口） |
| 公式识别 | `⌥ F` | 框选屏幕上的公式，识别为 LaTeX（Pix2Text MFR 1.5，本地推理约 0.3 秒），带渲染预览，可编辑、复制 |
| 截图复制 | `⌥ ⇧ S` | 截图标注工具：框选、标注、遮挡后复制到剪贴板 |

### 截图工具（仅「截图复制」）

「截图翻译」不带任何工具：拖动框选，松开即识别翻译；Esc / 右键取消。下面的完整工具只在「截图复制」（⌥⇧S）里出现：

- **框选前**：光标旁的放大镜显示像素、坐标和颜色（RGB）；鼠标悬停时自动识别窗口，单击直接选中该窗口（不拖动单击空白处 = 全屏）。
- **框选后**：区域固定，拖动内部移动、拖动 8 个控制点调整大小，方向键微调（⇧ 一次 10 像素）。
- **工具栏**：画笔（6 种颜色、3 种粗细）、白色覆盖（拖出矩形，用不透明纯白完全遮住）、撤销、取消、保存、复制。
- **快捷键**：回车 / 双击 / ⌘C = 复制 · ⌘Z 撤销 · P 画笔 · W 白色覆盖 · 右键 重选 / 取消 · Esc 取消。
- 导出为 Retina 原始分辨率 PNG，画笔和白色覆盖会一起导出（覆盖区域在导出图里是纯白像素，边缘对齐到整像素、没有半透明过渡，无法还原；屏幕上的灰色虚线边框只用于显示，不会导出）。

快捷键可在「设置 → 快捷键」中点击后直接按键重新录制。

**本地运行**：翻译和文字识别都在本机完成，不调用任何在线翻译 / 识别服务。只有下载模型时会联网：默认从国内镜像 hf-mirror.com 下载（可以在设置里改用 Hugging Face 官方源，失败时自动换另一个），模型下载完成后可以完全离线使用。

## 模型

| | 体积 | 速度 | 内存 | 说明 |
| --- | --- | --- | --- | --- |
| **QuickMT 中英互译**（基础，首次运行时下载） | 419 MB | 一段话 0.1–0.4 秒 | 250–380 MB | CTranslate2 int8，macOS 上用 Apple Accelerate |
| PLaMo 3 Translate 0.8B（可选，设置里下载） | 548 MB | Metal GPU 加速 | ~0.8 GB | 大模型翻译，长难句和术语更准 |
| Apple Vision（OCR，默认） | 系统内置 | ~0.1–0.3 秒 | 不额外占用 | 中英混排，神经网络引擎加速 |
| 百度飞桨 PP-OCRv5 mobile（OCR，可选） | 21 MB，已内置 | ~0.2 秒 | 60–100 MB，3 分钟不用自动释放 | 中英日混排，标点和公式符号更稳；需要 macOS 14+ |
| OCRia-nano-1.5（OCR，可选，需同意模型许可证后下载） | 27 MB | 约为 PP-OCRv5 的 3 倍快 | 50–100 MB | 英文准确，中文略逊；**模型许可证有商业使用限制**，见下文 |

所有下载的模型都固定到经过测试的版本（Hugging Face 提交号），下载完成后逐个文件校验 SHA-256。

### 模型许可

Lumigloss 的代码以 GPL-3.0-or-later 开源，但**模型各有自己的许可证**，使用前请确认符合你的用途：

| 模型 | 许可证 | 分发方式 |
| --- | --- | --- |
| QuickMT 中英互译 | CC BY 4.0 | 用户首次运行时下载 |
| PLaMo 3 Translate 0.8B | PLaMo Community License（个人与学术使用免费；商业使用需向 PFN 登记且年营收不超过 10 亿日元；须标注 Built with PLaMo） | 用户可选下载，许可证随模型一起下载 |
| PP-OCRv5 mobile | Apache-2.0 | 随安装包附带 |
| Pix2Text MFR 1.5 | MIT | 随安装包附带（int8 量化） |
| OCRia-nano-1.5 | OCRia-nano Model License（**不是开源许可证**：个人使用和研究免费；收入或融资超过 200 万美元的机构商用、以及与 LlamaIndex 竞争的文档解析 / OCR 产品需另行授权） | **不随安装包分发**；用户在设置里阅读并同意许可证后下载 |

（截屏本身用系统的 `screencapture -x -D` 静默截取光标所在显示器，约 0.1–0.2 秒。）

- 多个模型的结果同时显示，每个一张卡片，点标题折叠；折叠的模型不翻译、不占资源。
- 快模型优先：PLaMo 会等 QuickMT 先出结果再开始，第一条译文不会被拖慢。
- 自动化处理与 Windows 版完全一致（换行符→空格、去注释符号、去「-空格」）。

## 外观

- 字体：macOS 系统默认字体（SF Pro + 苹方），使用系统默认的文字渲染。
- 翻译窗口颜色可自定义：「设置 → 通用 → 外观」里可选跟随系统（原生毛玻璃）、纯白、护眼米黄、豆沙绿、天空蓝、樱花粉、石墨、午夜蓝，或用取色器自定义；不透明度 50–100% 可调，文字颜色会根据底色深浅自动切换。

## 多显示器

- 截图翻译 / 截图复制时**只有指针所在的屏幕变暗**，指针移到哪块屏，哪块屏变暗（其它屏保持正常）。所有屏幕在按下快捷键的瞬间就已截好、遮罩已预先加载，切换屏幕没有等待；扩展屏、竖屏、放在主屏左边或上方的屏幕都可以。
- 开始框选后遮罩固定在该屏，拖到屏幕边缘也不会切走；取消选区（右键）后重新跟随指针。
- **Esc** 在任何情况下都能取消截图（截图期间临时注册为全局快捷键，结束后立即释放）；在变暗的屏幕上点右键也可以取消。
- **镜像（复制屏）**：多块屏显示同一画面时，按主镜像屏处理，遮罩和截图在所有镜像屏上同步显示。
- 缩放比例不同的屏幕混用（例如 Retina 笔记本 + 1080p 外接屏）时，选区导出为该屏幕的原始分辨率。
- 翻译窗口、设置窗口也会出现在光标所在的屏幕，并限制在该屏可用区域内（避开菜单栏和程序坞）。

## 公式识别

`⌥ F`（菜单栏 →「公式识别」）后框选屏幕上的公式，松开鼠标即识别，结果显示在翻译窗口里：上方是 KaTeX 渲染的预览，下方是可编辑的 LaTeX（改动后预览实时更新），可复制为纯 LaTeX、`$…$` 或 `$$…$$`。默认识别后自动复制 LaTeX（可在设置里关闭）。快捷键可在「设置 → 快捷键」中修改。

- **模型**：[Pix2Text MFR 1.5](https://huggingface.co/breezedeus/pix2text-mfr-1.5)（MIT，TrOCR 结构的公式识别模型），构建时量化为 int8（约 31 MB），随软件附带，与 PP-OCRv5 共用 ONNX Runtime；第一次使用时加载（约 0.3 秒），之后常驻内存。推理和 LaTeX 整理都在 `src-tauri/src/mfr.rs`（纯 Rust）。
- **准确率**（30 个常见公式：分式、根式、求和积分、矩阵、希腊字母、上下标、注意力公式等，KaTeX 渲染后截图，1 倍和 2 倍各一组）：识别结果再次渲染后与原图一致的 27 / 30（1 倍）、27 / 30（2 倍）；int8 与原始 fp32 模型准确率相当（fp32 为 27 / 30、25 / 30），速度快一倍。
- **速度**：x86 测试机上单个公式约 0.3 秒（复杂矩阵约 0.6 秒）。
- **输出整理**：模型输出的 `\operatorname { l o g }` 合并为 `\log`、`\left[ \begin{matrix}…\right]` 改为 `bmatrix` / `pmatrix` / `vmatrix`、`\cfrac` 改为 `\frac`、去掉多余空格和花括号，便于直接粘贴到 LaTeX / Markdown / Typora / Notion。
- **局限**：手写公式、多行公式组（`align`）、带中文的公式准确率较低；截图越清晰越好（Retina 屏效果更好）。

## 文字识别引擎

「设置 → 模型 → 文字识别」里可以选择：

- **Apple Vision**（默认）：macOS 自带，不占额外内存。
- **OCRia-nano-1.5**（可选下载，约 27 MB）：LlamaIndex 的 CPU 文字识别模型，速度约为 PP-OCRv5 的 3 倍，英文同样准确，中文和中英混排略逊于 PP-OCRv5（见 [CHANGELOG](../CHANGELOG.md) 3.5.0 的对比）。模型许可证有使用限制，因此不随软件分发：在「设置 → 模型」里点「下载…」，阅读许可证要点并勾选同意后才会下载。
- **百度飞桨 PP-OCRv5 mobile**：模型随软件内置，ONNX Runtime 推理（`Lumigloss.app/Contents/Frameworks/libonnxruntime.dylib`），前后处理（DB 检测后处理、连通域、CTC 解码）用纯 Rust 实现。在 36 张屏幕截图测试集（11–20 px 英文、12–18 px 中文、浅色 / 深色背景）上字符错误率 0.22%，平均 0.19 秒。截图翻译开始时就在后台预加载，框选完成时通常已经就绪。加载失败（例如 macOS 13）时自动改用 Apple Vision。

## Windows 版

功能和界面与 macOS 版一致（原先的 Python + Qt 版已由这一版取代）。平台相关部分在 `src-tauri/src/platform_win.rs`：

| | Windows 实现 |
| --- | --- |
| 划词翻译 | 先用 **UI Automation** 直接读取焦点控件中的选中文字（浏览器、Office、PDF 阅读器、记事本等，不碰剪贴板，限时 0.35 秒）；读不到时**等快捷键完全松开**再模拟 Ctrl+C（仍按着的 Alt / Win 在按下 Ctrl 之后才抬起，不会激活菜单栏或开始菜单），按剪贴板序列号判断是否真的复制到了内容，最后把剪贴板**所有格式**原样恢复 |
| 截图 | GDI BitBlt，快速 PNG 交给常驻的遮罩窗口（启动时创建，截图时复用）；单击可选中窗口（DWM 窗口边界，跳过其它虚拟桌面上的窗口） |
| 截图复制 | 剪贴板同时写入 CF_DIB 和 PNG（Office、浏览器、聊天软件都能粘贴）；「保存」弹出系统「另存为」对话框（IFileSaveDialog），默认位置为上次保存的文件夹，第一次为「图片\屏幕截图」 |
| 文字识别 | **PP-OCRv5 mobile**（内置，默认），启动时加载、常驻内存；可在「设置 → 模型」下载并改用 **OCRia-nano-1.5**（u8 识别器：在任何 x86 CPU 上结果一致），加载失败时自动退回 PP-OCRv5 |
| 运行库 | 需要 [Microsoft Visual C++ 2015–2022 运行库（x64）](https://aka.ms/vs/17/release/vc_redist.x64.exe)。安装包不附带微软的运行库文件：安装程序检查系统里是否已有，没有时提示从微软官网下载安装 |
| 翻译模型 | 不随免安装包附带。首次运行（以及任何时候没有可用的翻译模型时）启动后自动打开「设置 → 模型」提示下载；下载支持断点续传，默认使用国内镜像。模型下载前，截图复制、文字识别、公式识别照常可用 |
| 翻译 | QuickMT 使用 PyPI 上官方发布的 `ctranslate2.dll`（**Intel MKL + oneDNN**），通过很小的 C++ 桥接层 `ct2shim.dll`（`src-tauri/ct2shim/`）在运行时加载；源码编译的 CTranslate2 在 x86 上只能用 ruy 后端，实测慢 5–7 倍 |
| 线程数 | 自动 = 性能核（P 核）的物理核心数；超线程和能效核参与矩阵运算反而更慢 |
| 多显示器 | 全局坐标用物理像素（进程为 Per-Monitor-V2 DPI 感知），缩放比例不同的多块屏也能精确铺满 |
| 子进程 | Lumigloss 自身和它启动的所有子进程（llama-server、curl、WebView2）都在一个「关闭即结束」的 Job Object 里：以任何方式退出（包括被任务管理器结束），子进程都会被系统结束 |
| 字体 | 优先 SF Pro / 苹方（如果电脑上装了）；否则用附带的 Inter + 思源黑体（`ui/fonts/`，SIL OFL） |
| 其它 | 单实例（重复启动直接退出）；登录时启动写 `HKCU\…\Run`；托盘左键打开翻译窗口、右键菜单；配置和日志在 `%APPDATA%\Lumigloss\` |

### 构建 Windows 版

在 Linux（x86_64）上交叉编译，不需要 Windows 机器：

```bash
sudo apt install clang-19 lld-19 llvm-19 cmake ninja-build mingw-w64 zip unzip nsis python3-venv
rustup target add x86_64-pc-windows-msvc && cargo install cargo-xwin --locked
scripts/build-windows.sh          # 默认从 hf-mirror.com 下载模型；海外网络可加 MIRROR=https://huggingface.co
```

产物是安装程序 `dist/Lumigloss-Setup-<版本>-x64.exe`（约 120 MB，NSIS，脚本 `scripts/windows/installer.nsi`）：按用户安装到 `%LOCALAPPDATA%\Programs\Lumigloss`，不需要管理员权限；开始菜单快捷方式、可选桌面快捷方式，在「设置 → 应用」里可以卸载（卸载时询问是否删除设置和已下载的模型）。`PORTABLE=1` 另外生成免安装的 `Lumigloss-<版本>-win-x64-portable.zip`，并输出 `SHA256SUMS-win-<版本>.txt`。免安装包只内置小模型（PP-OCRv5 文字识别 21 MB、公式识别 31 MB）；翻译模型（QuickMT 约 420 MB、PLaMo 约 550 MB）在首次运行时于「设置 → 模型」下载，存到 `%APPDATA%\Lumigloss\models\`。脚本最后用 `scripts/windows/check_pe.py` 静态检查包里每个 exe / dll 的依赖和导入函数都能找到。

## 构建 DMG

DMG 必须在 macOS 上构建（需要 Apple 的 SDK 和链接器）。任选一种方式：

### 方式一：在自己的 Mac 上一键构建（推荐）

```bash
xcode-select --install
```

```bash
brew install cmake node
```

```bash
curl https://sh.rustup.rs -sSf | sh
```

```bash
scripts/build-macos.sh
```

完成后得到 `dist/Lumigloss_<版本>_aarch64.dmg`（约 60 MB，不含翻译模型），最低支持 macOS 13.3（由 `tauri.conf.json` 的 `minimumSystemVersion` 决定，构建脚本会同步给 llama.cpp 和 Rust）。模型默认从国内镜像 hf-mirror.com 下载；海外网络可以改用官方源：

```bash
MIRROR=https://huggingface.co scripts/build-macos.sh
```

脚本会：编译 Metal 版 `llama-server`（静态链接）→ 下载 PP-OCRv5、公式识别模型（校验 SHA-256）和 ONNX Runtime（取自 PyPI 官方 macOS arm64 发布包）→ 收集许可证 → 编译 Rust 程序 → 打包 `.app` 和 `.dmg`（默认 ad-hoc 签名）→ 输出 `.dmg.sha256` 校验值。首次约 10–15 分钟，之后增量构建很快。翻译模型（QuickMT、PLaMo）不打进安装包，由用户在首次运行时下载；以前构建时下载到 `src-tauri/resources/models/` 里的翻译模型会被移到 `build/unbundled/`。

正式发布时建议使用 Apple Developer ID 签名并公证，用户打开时不会被拦截：

```bash
APPLE_SIGNING_IDENTITY="Developer ID Application: 你的名字 (TEAMID)" \
APPLE_ID=你的AppleID APPLE_PASSWORD=App专用密码 APPLE_TEAM_ID=TEAMID \
scripts/build-macos.sh
```

设置 `APPLE_SIGNING_IDENTITY` 后脚本会开启 Hardened Runtime；同时设置 `APPLE_ID` 等变量时 Tauri 会自动提交公证。

### 方式二：GitHub Actions

把本项目推送到 GitHub，在 Actions 页面手动运行 **build-macos**（或推送 `v*` 标签），完成后在运行记录的 Artifacts 里下载 `Lumigloss-dmg`。工作流在 GitHub 的 Apple M1 机器上运行（`.github/workflows/build-macos.yml`）。

## 安装与首次使用

1. 打开 DMG，把 Lumigloss 拖进「应用程序」。
2. 如果下载的是 ad-hoc 签名的版本（没有 Apple 开发者证书），首次打开会被 macOS 拦截：在「系统设置 → 隐私与安全性」底部点「仍要打开」即可。请只从本项目的 GitHub Releases 下载，并用 Release 里的 SHA-256 校验值核对文件：

   ```bash
   shasum -a 256 Lumigloss_*.dmg
   ```

   在自己 Mac 上构建的不会有这个问题。
3. 首次启动会打开「设置 → 权限」，按提示授予：
   - **辅助功能**（划词翻译）
   - **屏幕录制**（截图翻译 / 截图复制）

   点每一项的「允许」：Lumigloss 会打开系统设置对应的隐私页，并在系统设置窗口右下角放一个步骤提示。macOS 27 起新应用不会自动出现在列表里，也不能拖进去，需要**点列表下方的「＋」**，在「应用程序」里选择 Lumigloss 并打开开关；找不到时在选择窗口里按 ⌘⇧G，粘贴提示里「复制路径」复制的路径即可（浮窗交互参考 [Orca](https://github.com/stablyai/orca)）。授权成功后浮窗自动收起，权限页显示「已允许」。屏幕录制授权后 macOS 要求重新打开 Lumigloss，权限页上有「重新打开 Lumigloss」。
   请先把 Lumigloss 拖进「应用程序」文件夹再授权：从 DMG 或临时位置运行时，权限页会提示（加进列表的是临时路径，下次启动就失效）。每次重新构建后 ad-hoc 签名会变化，macOS 可能要求重新授权。
4. 下载翻译模型：权限页顶部会提示「还没有翻译模型」，点「去下载」，在「设置 → 模型」里下载 QuickMT 中英互译（约 420 MB，断点续传；默认从国内镜像下载，可在页面底部切换「下载源」）。下载和授权可以同时进行；以后启动时如果仍没有可用的翻译模型，会自动打开模型页。截图复制、文字识别和公式识别不需要翻译模型。
5. Lumigloss 只出现在菜单栏（右上角的「译」图标），不占程序坞。

## 项目结构

```
src-tauri/src/
  lib.rs        窗口、菜单栏、全局快捷键、自动隐藏、前后端命令
  engine.rs     多模型翻译引擎（每个模型一个工作线程，流式输出，快模型优先）
  platform.rs   macOS：辅助功能取词、⌘C 模拟、静默截屏、窗口位置、图片剪贴板、Apple Vision OCR、权限
  platform_win.rs  Windows：UI Automation / Ctrl+C 取词、GDI 截屏、剪贴板、Windows OCR、DPI、注册表自启
  procs.rs      子进程登记与清理（macOS：信号 + 看门狗；Windows：Job Object）
  ppocr.rs      PP-OCRv5 mobile：ONNX Runtime 推理 + 纯 Rust 前后处理
  ocria/        OCRia-nano-1.5：来自 LiteParse 2.26 的 Rust 推理代码（Apache-2.0），针对中英混排做了两处修改（模型需用户另行下载）
  mfr.rs        公式识别：Pix2Text MFR 1.5 编码器 / 解码器推理、BPE 解码、LaTeX 整理
  textproc.rs   自动化处理、语言判断、句子切分、中文标点与术语后处理
  models.rs     模型清单（固定版本 + SHA-256）、下载（curl 断点续传 + hf-mirror 回退 + 校验）
  config.rs     配置（~/Library/Application Support/Lumigloss/config.json）
ui/             界面（纯 HTML/CSS/JS，无需构建工具）；capture.* 是截图工具；katex/ 是公式渲染
scripts/build-macos.sh   一键构建 DMG
scripts/build-windows.sh 在 Linux 上交叉编译 Windows 免安装包
scripts/prepare_mfr.sh   下载公式识别模型并量化为 int8（构建脚本自动调用）
scripts/collect_licenses.sh   把 LICENSE、第三方声明和许可证全文复制进安装包（构建脚本自动调用）
scripts/gen_rust_licenses.py  重新生成 licenses/RUST_CRATES.md（Rust 依赖更新后运行）
licenses/                第三方组件的许可证全文
src-tauri/ct2shim/       Windows 用的 CTranslate2 C 接口桥接层（头文件来自 CTranslate2 4.9.1，MIT）
tools/check-macos.sh     在 Linux 上对 macOS 目标做类型检查
tools/preview/           在浏览器里渲染界面截图、驱动截图工具做自动化测试（模拟 Tauri 接口）
tools/preview/readme-shots.js  生成 README 用的截图和主视觉图（docs/images/）；src-tauri/examples/trans.rs 生成其中的真实译文
```

## 开发

```bash
cd src-tauri && cargo test --release
```

用真实模型跑引擎集成测试：

```bash
LUMIGLOSS_MODELS=/path/to/models LUMIGLOSS_LLAMA_SERVER=/path/to/llama-server cargo test --release --test live_engine -- --ignored --nocapture
```

## 致谢

- [QuickMT](https://huggingface.co/quickmt/quickmt-en-zh)（int8：[value-productions](https://huggingface.co/value-productions/quickmt-en-zh-int8)）— CC BY 4.0
- [PLaMo 3 Translate](https://huggingface.co/pfnet/plamo-3-translate-0.8b-GGUF)（Preferred Networks）— PLaMo Community License
- [PaddleOCR PP-OCRv5](https://github.com/PaddlePaddle/PaddleOCR) — Apache-2.0
- [Pix2Text MFR 1.5](https://huggingface.co/breezedeus/pix2text-mfr-1.5)（breezedeus）— MIT · [KaTeX](https://katex.org) — MIT
- [OCRia-nano](https://huggingface.co/llamaindex/OCRia-nano)（LlamaIndex）— OCRia-nano Model License（不随本项目分发）· 推理代码来自 [LiteParse](https://github.com/run-llama/liteparse) 2.26 — Apache-2.0（有修改）
- [Tauri](https://tauri.app)、[CTranslate2](https://github.com/OpenNMT/CTranslate2) / [ct2rs](https://crates.io/crates/ct2rs)、[llama.cpp](https://github.com/ggml-org/llama.cpp)、[ONNX Runtime](https://onnxruntime.ai)、[objc2](https://github.com/madsmtm/objc2)
- macOS 权限引导浮窗的交互参考了 [Orca](https://github.com/stablyai/orca)（MIT）

## 许可证

Lumigloss 的源代码以 [GPL-3.0-or-later](../LICENSE) 发布，[NOTICE](../NOTICE) 中附有 GPL 第 7 条链接例外（允许与 CTranslate2、Intel OpenMP / oneMKL、ONNX Runtime 二进制一起分发）。第三方代码、字体和模型各自保留原许可证，完整列表见 [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) 和 [licenses/](../licenses/)。

本项目与 Apple、Microsoft、LlamaIndex、Preferred Networks、百度等公司没有关联；文中提到的产品名称和商标归各自所有者。

参与开发见 [CONTRIBUTING.md](../CONTRIBUTING.md)，报告安全问题见 [SECURITY.md](../SECURITY.md)。
