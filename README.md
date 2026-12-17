<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="112" alt="Lumigloss icon">

# Lumigloss

**Read English papers without leaving them.**<br>
Select to translate, screenshot to translate, and turn formulas into LaTeX, all offline on your own computer.

[![macOS](https://img.shields.io/badge/macOS_13.3+-Apple_Silicon-111?logo=apple&logoColor=white)](#download)
[![Windows](https://img.shields.io/badge/Windows_10%2F11-x64-0078D4?logo=windows&logoColor=white)](#download)
[![Offline](https://img.shields.io/badge/100%25_offline-no_account,_no_API_key-34C759)](#privacy)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue)](#license)
[![Built with](https://img.shields.io/badge/Rust_+_Tauri_2-small_&_fast-DEA584?logo=rust&logoColor=white)](docs/DEVELOPMENT.md)

**English** · [简体中文](README.zh-CN.md)

<img src="docs/images/hero.png" alt="Lumigloss translating a paper abstract and recognizing a formula" width="100%">

</div>

## Why Lumigloss?

If you read English papers, documentation or reviews every day, you know the routine. You copy a paragraph, switch to a browser translator, paste it, fix the broken line breaks, and switch back. Formulas are worse, because you retype them by hand.

Lumigloss is a small menu bar (or system tray) app that removes those steps:

- **Select text and press <kbd>⌥ D</kbd>.** The translation appears next to your cursor in about half a second. Line breaks and hyphenation from PDFs are fixed for you.
- **Can't select it?** Press <kbd>⌥ S</kbd> and drag over any part of the screen. It works on scanned PDFs, figures, slides and videos.
- **Need a formula?** Press <kbd>⌥ F</kbd>, drag over an equation, and paste clean LaTeX into your notes or paper.
- **Your drafts stay yours.** Every model runs locally. Unpublished manuscripts, reviews and lab notes never leave your machine.

The name joins *lumi* (light) and *gloss*, the linguists' word for a translation written next to the original text. That's what Lumigloss does: it puts the translation right beside what you're reading.

> [!NOTE]
> Lumigloss is built for reading and writing in **Chinese ⇄ English**. The default translation model, QuickMT, is a dedicated zh↔en model. The optional PLaMo model adds 50+ more languages.

### Who is it for?

| | |
| --- | --- |
| 🎓 **Students** (undergraduate, master's, PhD) | Read papers and textbooks faster. Check your English abstract by translating it back into Chinese. |
| 🔬 **Researchers and reviewers** | Translate manuscripts under review without uploading them to an online service. |
| 🧑‍💻 **Engineers** | Read English docs, issues and error messages. Screenshot-translate text in images and terminals. |

## Features

<table>
<tr>
<td width="50%" valign="top">

### Select to translate · <kbd>⌥ D</kbd>

Select text in any app (PDF reader, browser, Word, IDE) and press the hotkey. Lumigloss reads the selection through the accessibility API, so in most apps your clipboard is never touched.

- **Automatic cleanup** for text copied from PDFs: broken lines are joined and hyphenation is fixed (`mod- ule` → `module`). Stripping code comment markers is optional.
- **Edit and retranslate.** The source text is editable. Press Enter to translate again, or swap languages with one click.
- **Several models side by side**, with results streamed as they arrive.

</td>
<td width="50%"><img src="docs/images/translate-light.png" alt="Translation window"></td>
</tr>
<tr>
<td width="50%"><img src="docs/images/formula-light.png" alt="Formula recognition"></td>
<td width="50%" valign="top">

### Formula to LaTeX · <kbd>⌥ F</kbd>

Drag over an equation in a PDF, slide or web page. Lumigloss recognizes it with **Pix2Text MFR 1.5** in about 0.3 s, and gives you:

- A **live KaTeX preview**, so you can check the result at a glance.
- **Editable LaTeX.** Fix a symbol and the preview updates instantly.
- One-click copy as `LaTeX`, `$…$` or `$$…$$`. Auto-copy is on by default.

</td>
</tr>
<tr>
<td width="50%" valign="top">

### Screenshot translate · <kbd>⌥ S</kbd>

For text you can't select: scanned PDFs, figures, slides and video subtitles. Drag a box and let go, and Lumigloss recognizes the text and translates it. Click a window to capture the whole window.

Three local OCR engines:

- **Apple Vision** (macOS default)
- **PP-OCRv5**, built in (Windows default; best on Chinese)
- **OCRia-nano-1.5**, an optional download (about 3× faster)

</td>
<td width="50%"><img src="docs/images/translate-dark.png" alt="Chinese to English, dark mode"></td>
</tr>
<tr>
<td width="50%"><img src="docs/images/screenshot-tool.png" alt="Screenshot tool with annotation"></td>
<td width="50%" valign="top">

### Screenshot & annotate · <kbd>⌥ ⇧ S</kbd>

A complete screenshot tool:

- Magnifier and color picker.
- Window snapping, and 8 handles to resize the selection.
- **Pen** in 6 colors.
- **White cover** hides sensitive text completely. Unlike a mosaic, it can't be reversed.
- Copy at full Retina resolution, or save as PNG.

</td>
</tr>
</table>

<table>
<tr>
<td width="50%"><img src="docs/images/settings-models.png" alt="Model settings"></td>
<td width="50%"><img src="docs/images/settings-hotkeys.png" alt="Hotkey settings, dark mode"></td>
</tr>
</table>

Lumigloss also follows your system's light and dark mode, offers several window colors, supports multiple monitors with different scaling, and lets you record any hotkey you like.

## Download

Get the latest version from **[Releases](../../releases/latest)**:

| Platform | File | Requirements |
| --- | --- | --- |
| **macOS** | `Lumigloss_<version>_aarch64.dmg` | macOS 13.3 or later, Apple Silicon (M1 or later) |
| **Windows** | `Lumigloss-Setup-<version>-x64.exe` (installer)<br>`Lumigloss-<version>-win-x64-portable.zip` (portable) | Windows 10 (1809+) or 11, 64-bit, with the [Microsoft Visual C++ runtime](https://aka.ms/vs/17/release/vc_redist.x64.exe) and WebView2 (built into Windows 11) |

Each release lists SHA-256 checksums. You can verify a download with `shasum -a 256 <file>` on macOS or `certutil -hashfile <file> SHA256` on Windows.

### macOS

1. Open the DMG and drag **Lumigloss** into **Applications**. Grant permissions only after it is in Applications.
2. The app is not notarized by Apple, so macOS blocks the first launch. Go to **System Settings → Privacy & Security** and click **Open Anyway**, or run:
   ```bash
   xattr -dr com.apple.quarantine /Applications/Lumigloss.app
   ```
3. Lumigloss opens its **Permissions** page. Click **Allow** next to *Accessibility* (for select-to-translate) and *Screen Recording* (for screenshots).
   - System Settings opens, and a small guide appears in its lower-right corner.
   - If Lumigloss isn't in the list, click the **+** button below the list, choose **Applications → Lumigloss**, and turn the switch on. Since macOS 27, apps no longer appear in these lists on their own, and you can't drag them in.
   - Can't find the app in the file picker? Click **Copy path** in the guide, press <kbd>⌘ ⇧ G</kbd> in the picker, paste, and press Enter.

   <img src="docs/images/settings-permissions.png" width="560" alt="Permissions page">

4. Download a translation model on the **Models** page. The Permissions page has a shortcut to it.

### Windows

1. Run `Lumigloss-Setup-<version>-x64.exe`. It installs for your user account only, so you don't need administrator rights.
2. SmartScreen may warn about an unrecognized app because the installer isn't code-signed. Click **More info → Run anyway**.
3. If the Microsoft Visual C++ runtime is missing, the installer offers to open Microsoft's official download page. Install it, then start Lumigloss.
4. On first launch, Lumigloss opens **Settings → Models**. Click **Download** next to *QuickMT* (about 420 MB, resumable).
5. Lumigloss lives in the notification area. Left-click its icon for the translation window; right-click for the menu.

> [!TIP]
> Models download from **hf-mirror.com** by default, which is fast in mainland China. Elsewhere, you can switch **Download source** to **Hugging Face** at the bottom of the **Models** page. If one source fails, Lumigloss tries the other automatically.

## Shortcuts

| Action | macOS | Windows |
| --- | --- | --- |
| Translate selection | <kbd>⌥ D</kbd> | <kbd>Alt</kbd> + <kbd>D</kbd> |
| Screenshot translate | <kbd>⌥ S</kbd> | <kbd>Alt</kbd> + <kbd>S</kbd> |
| Formula → LaTeX | <kbd>⌥ F</kbd> | <kbd>Alt</kbd> + <kbd>F</kbd> |
| Screenshot & annotate | <kbd>⌥ ⇧ S</kbd> | <kbd>Alt</kbd> + <kbd>Shift</kbd> + <kbd>S</kbd> |
| Close window / cancel | <kbd>Esc</kbd> | <kbd>Esc</kbd> |

You can re-record every shortcut in **Settings → Shortcuts**. Inside the screenshot tool:

- <kbd>P</kbd>: pen
- <kbd>W</kbd>: white cover
- <kbd>⌘ Z</kbd>: undo
- <kbd>⌘ S</kbd>: save
- <kbd>Enter</kbd> or double-click: copy

## Models

Everything runs on your CPU (PLaMo uses the Apple GPU on Macs). No model ever calls a server. Every downloaded file is pinned to a tested version and checked against its SHA-256 hash.

| Model | Used for | Size | Speed* | License |
| --- | --- | --- | --- | --- |
| [QuickMT](https://huggingface.co/quickmt/quickmt-en-zh) en↔zh (int8) | Translation (default) | 420 MB, download | ~0.5 s per paragraph | CC BY 4.0 |
| [PLaMo 3 Translate 0.8B](https://huggingface.co/pfnet/plamo-3-translate-0.8b-GGUF) | Translation, 50+ languages (optional) | 550 MB, download | slower, more fluent | PLaMo Community License |
| Apple Vision | OCR (macOS default) | built into macOS | fastest | — |
| [PP-OCRv5 mobile](https://github.com/PaddlePaddle/PaddleOCR) | OCR (Windows default) | 21 MB, built in | ~0.2 s | Apache-2.0 |
| [OCRia-nano-1.5](https://huggingface.co/llamaindex/OCRia-nano) | OCR, fast (optional) | 27 MB, download after accepting its license | ~0.06 s (Windows ~0.09 s) | OCRia-nano Model License |
| [Pix2Text MFR 1.5](https://huggingface.co/breezedeus/pix2text-mfr-1.5) (int8) | Formula → LaTeX | 31 MB, built in | ~0.3 s | MIT |

<sub>* Measured on a 4-thread x86 test machine. Apple Silicon Macs are generally faster.</sub>

<details>
<summary><b>OCR accuracy on 114 screenshots</b></summary>

Character error rate (whitespace ignored) on papers, web pages, Chinese articles and mixed Chinese–English text, at 1× and Retina 2×.

| | English | Chinese | Mixed zh/en | Mixed (held-out set) | Avg. time |
| --- | --- | --- | --- | --- | --- |
| PP-OCRv5 mobile | 0.31% | 0.98% | 1.47% | 1.74% | 211 ms |
| OCRia-nano-1.5 (as tuned in Lumigloss) | 0.36% | 1.55% | 1.77% | 1.81% | 62 ms |

Formula recognition: 27 of 30 test formulas re-render identically to the original. The test set covers fractions, roots, sums and integrals, matrices, Greek letters and attention-style equations.

The methodology and more numbers are in the [changelog](CHANGELOG.md) (versions 3.5.0 and 3.3.0).
</details>

## Privacy

- Translation, OCR and formula recognition all run **locally**. Lumigloss has no account, no telemetry and no API keys, and it doesn't check for updates.
- It connects to the network only when you download a model, from hf-mirror.com or Hugging Face.
- When select-to-translate has to copy, it restores your clipboard afterwards.
- Logs record timings and character counts, never the text you select or translate.

See [PRIVACY.md](PRIVACY.md) for the details.

## FAQ

<details>
<summary><b>Is the translation good enough for papers?</b></summary>

QuickMT is a 200M-parameter model trained only for Chinese ⇄ English. It is fast and usually accurate on academic prose, but it is still machine translation. Use it to read faster, not as the final translation of your own paper. For harder sentences, turn on PLaMo and compare the two results side by side.
</details>

<details>
<summary><b>Why isn't OCRia-nano built in?</b></summary>

Its model license isn't an open-source license. It is free for personal use and research, but restricts commercial use (see [License](#license)). So Lumigloss doesn't redistribute it. Under **Settings → Models → OCR**, click **Download…**, read the key terms, tick the box, and Lumigloss downloads it from Hugging Face for you.
</details>

<details>
<summary><b>Does it work on Intel Macs?</b></summary>

No. The macOS build supports Apple Silicon (M1 or later) only.
</details>

<details>
<summary><b>Select-to-translate grabs nothing in some apps.</b></summary>

- Make sure **Accessibility** shows *Allowed* in **Settings → Permissions**. After reinstalling or updating the app, you may need to turn the permission off and on again in System Settings.
- On macOS, some apps (certain Electron or Java apps) don't expose their selection. For those, Lumigloss uses the app's own **Edit → Copy** menu instead of simulating key presses. This also avoids clashes with shortcuts sent by mouse software such as Logitech Options+.
- Still nothing? Please [open an issue](../../issues/new/choose) with your `lumigloss.log` and the name of the app.
</details>

<details>
<summary><b>Where are my settings and logs?</b></summary>

- **macOS:** `~/Library/Application Support/Lumigloss/` (`config.json`, `lumigloss.log` and downloaded models)
- **Windows:** `%APPDATA%\Lumigloss\`

If something goes wrong, please attach `lumigloss.log` to your issue. Check it first and remove anything you'd rather not share.
</details>

<details>
<summary><b>How do I uninstall?</b></summary>

- **macOS:** quit Lumigloss and delete it from Applications. To remove settings and models too, delete `~/Library/Application Support/Lumigloss/`.
- **Windows:** go to **Settings → Apps**, find *Lumigloss 翻译*, and click **Uninstall**. You'll be asked whether to delete your settings and downloaded models as well.
</details>

## Build from source

Lumigloss is written in Rust and Tauri 2, with a plain HTML/CSS/JS interface that needs no frontend build step.

```bash
bash scripts/build-macos.sh                 # on an Apple Silicon Mac → dist/*.dmg
bash scripts/build-windows.sh               # on Linux (cross-compiles) → dist/Lumigloss-Setup-*.exe
cd src-tauri && cargo test --release        # tests
```

Architecture, platform details, benchmarks and packaging are covered in **[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)** (in Chinese). Release notes are in **[CHANGELOG.md](CHANGELOG.md)**. Contributions are welcome; please read [CONTRIBUTING.md](CONTRIBUTING.md) first, and report security issues as described in [SECURITY.md](SECURITY.md).

## Acknowledgements

Lumigloss stands on the shoulders of these projects:

- **Translation:** [QuickMT](https://huggingface.co/quickmt) (int8 conversion by [value-productions](https://huggingface.co/value-productions)), [CTranslate2](https://github.com/OpenNMT/CTranslate2), [PLaMo 3 Translate](https://huggingface.co/pfnet/plamo-3-translate-0.8b-GGUF) by Preferred Networks (**Built with PLaMo**), [llama.cpp](https://github.com/ggml-org/llama.cpp)
- **OCR:** [PaddleOCR PP-OCRv5](https://github.com/PaddlePaddle/PaddleOCR), and [OCRia-nano](https://huggingface.co/llamaindex/OCRia-nano) by LlamaIndex, run with code adapted from [LiteParse](https://github.com/run-llama/liteparse) (Apache-2.0)
- **Formulas:** [Pix2Text MFR](https://huggingface.co/breezedeus/pix2text-mfr-1.5) by breezedeus, [KaTeX](https://katex.org)
- **Runtime:** [Tauri](https://tauri.app), [ONNX Runtime](https://onnxruntime.ai), [objc2](https://github.com/madsmtm/objc2)
- **macOS permission guide:** inspired by the onboarding flow of [Orca](https://github.com/stablyai/orca) (MIT)

## License

Lumigloss is free software, licensed under the **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)). The [NOTICE](NOTICE) file adds a linking exception (GPL section 7) so that Lumigloss can be distributed together with the CTranslate2, Intel OpenMP/oneMKL and ONNX Runtime binaries it uses.

Third-party code, fonts and runtimes keep their own licenses. The full list and license texts are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and [licenses/](licenses/).

Models are **not** covered by the GPL. Each one keeps its own license, listed in the [Models](#models) table. Please note in particular:

- **PLaMo** is free for personal and academic use. Commercial use requires registering with Preferred Networks and is limited to organizations with annual revenue of ¥1 billion or less. See the [PLaMo Community License](https://huggingface.co/pfnet/plamo-3-translate-0.8b-GGUF/blob/main/LICENSE/en).
- **OCRia-nano** is free for personal use and research. It restricts commercial use by organizations above US$2M in revenue or funding, as well as any use in a competing document-parsing or OCR service. See the [OCRia-nano Model License](https://huggingface.co/llamaindex/OCRia-nano/blob/main/LICENSE).

Lumigloss is not affiliated with Apple, Microsoft, Intel, LlamaIndex, Preferred Networks or Baidu. Product names are trademarks of their respective owners.
