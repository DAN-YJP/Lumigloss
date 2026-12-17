#!/usr/bin/env bash
# 在 Apple 芯片的 Mac 上一键构建 Lumigloss.dmg。
#
# 需要：Xcode 命令行工具（xcode-select --install）、cmake、Rust、Node.js
#   brew install cmake node && curl https://sh.rustup.rs -sSf | sh
#
# 用法：
#   scripts/build-macos.sh                 # 输出 dist/Lumigloss_<版本>_aarch64.dmg
#   MIRROR=https://huggingface.co scripts/build-macos.sh  # 默认从国内镜像 hf-mirror.com 下载模型，海外网络可改用官方源
#
# 正式发布（可选）：设置下面的环境变量后，用 Developer ID 签名、开启 Hardened Runtime 并提交 Apple 公证；
# 不设置时为 ad-hoc 签名（用户首次打开需要在「系统设置 → 隐私与安全性」里点「仍要打开」）。
#   APPLE_SIGNING_IDENTITY="Developer ID Application: 你的名字 (TEAMID)"
#   APPLE_ID=... APPLE_PASSWORD=<App 专用密码> APPLE_TEAM_ID=...     # 公证（Tauri 自动提交并装订）
#
# 翻译模型（QuickMT 约 420 MB、PLaMo 约 550 MB）不打进安装包：首次运行时在「设置 → 模型」里下载。
# OCRia-nano 文字识别模型的许可证有使用限制，不打进安装包：用户同意许可证后在设置里自行下载。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TAURI="$ROOT/src-tauri"
RES="$TAURI/resources"
WORK="$ROOT/build"
MIRROR="${MIRROR:-https://hf-mirror.com}"   # 默认国内镜像（模型文件都校验 SHA-256，换源不影响结果）
# 模型下载固定到经过测试的版本（提交号），作者更新仓库也不影响构建结果
ppocr_rev() { [ "$1" = det ] && echo e6f4fa85f00e168c862bc462aebca69eef9b3d3d || echo ed152b8b495f84de93cda5709d768548a9127622; }
ppocr_sha() { [ "$1" = det ] && echo a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d || echo da72dc72ca4dc220df0dfde68c1dedc31c58d3e76a25871122e5056227d50092; }
sha() { shasum -a 256 "$1" | cut -d' ' -f1; }
LLAMA_REF="${LLAMA_REF:-e6443bd}"   # 经过测试的 llama.cpp 版本（支持 plamo3 架构）
TARGET=aarch64-apple-darwin
# 最低系统版本（与 tauri.conf.json 的 minimumSystemVersion 一致）：llama.cpp 用到的 Accelerate 新版 BLAS 接口需要 13.3
MACOS_MIN="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["bundle"]["macOS"]["minimumSystemVersion"])' "$TAURI/tauri.conf.json")"
export MACOSX_DEPLOYMENT_TARGET="$MACOS_MIN"
SIDECAR="$TAURI/engine/llama-server-$TARGET"   # Tauri externalBin：打包进 Contents/MacOS 并签名
# 最低版本变了以后旧的 llama-server 要重新编译
[ -s "$SIDECAR.min" ] && [ "$(cat "$SIDECAR.min")" = "$MACOS_MIN" ] || rm -f "$SIDECAR"
mkdir -p "$WORK" "$TAURI/engine" "$RES/models" "$ROOT/dist"

step() { printf '\n\033[1;34m==> %s\033[0m\n' "$*"; }
need() { command -v "$1" >/dev/null 2>&1 || { echo "缺少 $1：$2"; exit 1; }; }

[ "$(uname -s)" = Darwin ] || { echo "请在 macOS 上运行"; exit 1; }
[ "$(uname -m)" = arm64 ] || echo "提示：当前不是 Apple 芯片，将交叉编译 arm64 版本"
xcode-select -p >/dev/null 2>&1 || { echo "缺少 Xcode 命令行工具：xcode-select --install"; exit 1; }
need cmake "brew install cmake"
need cargo "curl https://sh.rustup.rs -sSf | sh"
need npm "brew install node"
# 需要 Rust 1.88 以上（rustup update stable）
RUSTV=$(rustc --version | grep -oE '[0-9]+\.[0-9]+' | head -1)
if [ "$(printf '%s\n' "1.88" "$RUSTV" | sort -V | head -1)" != "1.88" ]; then
  echo "Rust 版本 $RUSTV 太旧，需要 1.88 以上：rustup update stable"; exit 1
fi
rustup target add "$TARGET" >/dev/null 2>&1 || true

# ------------------------------------------------------------------------------------------
step "1/4 编译 llama-server（Metal GPU 加速，静态链接）"
if [ ! -x "$SIDECAR" ] || [ ! -s "$SIDECAR" ]; then
  if [ ! -d "$WORK/llama.cpp" ]; then
    git clone --filter=blob:none https://github.com/ggml-org/llama.cpp "$WORK/llama.cpp"
  fi
  (cd "$WORK/llama.cpp" && git fetch -q origin && git checkout -q "$LLAMA_REF")
  cmake -S "$WORK/llama.cpp" -B "$WORK/llama-build" -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET="$MACOS_MIN" \
    -DBUILD_SHARED_LIBS=OFF -DGGML_METAL=ON -DGGML_METAL_EMBED_LIBRARY=ON -DGGML_NATIVE=OFF \
    -DLLAMA_CURL=OFF -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF >/dev/null
  cmake --build "$WORK/llama-build" -j"$(sysctl -n hw.ncpu)" --target llama-server
  cp "$WORK/llama-build/bin/llama-server" "$SIDECAR"
  strip -x "$SIDECAR" || true
  echo "$MACOS_MIN" > "$SIDECAR.min"
fi
otool -L "$SIDECAR" | grep -v -E "/usr/lib/|/System/Library/|:$" && { echo "llama-server 依赖了非系统库"; exit 1; } || true

# ------------------------------------------------------------------------------------------
step "2/4 下载模型：PP-OCRv5 mobile（21 MB）、公式识别（32 MB）、ONNX Runtime"
# 以前的版本把翻译模型下载到 resources/ 里一起打包；现在不内置，挪到 build/unbundled/（不删除，需要时可以手动放回）
mkdir -p "$RES/models"
for old in "$RES/models/quickmt-en-zh" "$RES/models/quickmt-zh-en" "$RES/models/plamo-3-translate-0.8b-Q4_0.gguf" "$RES/models/ocria-nano"; do
  if [ -e "$old" ]; then
    mkdir -p "$WORK/unbundled" && rm -rf "$WORK/unbundled/$(basename "$old")" && mv "$old" "$WORK/unbundled/"
    echo "不再打包 $(basename "$old")，已移到 build/unbundled/"
  fi
done
# 百度飞桨 PP-OCRv5 mobile（检测 4.8 MB + 识别 16.5 MB，字符表在仓库里）
mkdir -p "$RES/models/ocr"
cp "$TAURI/assets/ppocrv5-keys.txt" "$RES/models/ocr/keys.txt"
for m in det rec; do
  dest="$RES/models/ocr/$m.onnx"
  [ -s "$dest" ] && [ "$(sha "$dest")" = "$(ppocr_sha $m)" ] && continue
  curl -fL --retry 3 -o "$dest.part" "$MIRROR/PaddlePaddle/PP-OCRv5_mobile_${m}_onnx/resolve/$(ppocr_rev $m)/inference.onnx"
  [ "$(sha "$dest.part")" = "$(ppocr_sha $m)" ] || { echo "PP-OCRv5 $m.onnx 校验失败（SHA-256 不一致）"; rm -f "$dest.part"; exit 1; }
  mv "$dest.part" "$dest"
done
# PP-OCRv5 的许可证（Apache-2.0）随模型一起打包
cp "$ROOT/licenses/PaddleOCR-Apache-2.0.txt" "$RES/models/ocr/LICENSE"

# ONNX Runtime（Apple 芯片版动态库，取自官方 PyPI 发布包；作为 Framework 打进 .app 并签名）
ORT_VER="${ORT_VER:-1.32.0}"
ORT_LIB="$TAURI/frameworks/libonnxruntime.dylib"
if [ ! -s "$ORT_LIB" ]; then
  mkdir -p "$TAURI/frameworks" "$WORK/ort"
  WHL_URL=$(curl -fsSL "${PYPI_JSON:-https://pypi.org/pypi}/onnxruntime/$ORT_VER/json" | python3 -c '
import json, sys
for f in json.load(sys.stdin)["urls"]:
    n = f["filename"]
    if "macosx" in n and n.endswith("arm64.whl") and "cp313" in n:
        print(f["url"]); break')
  [ -n "$WHL_URL" ] || { echo "找不到 onnxruntime $ORT_VER 的 macOS arm64 安装包"; exit 1; }
  curl -fL --retry 3 -o "$WORK/ort/ort.whl" "$WHL_URL"
  (cd "$WORK/ort" && rm -rf x && mkdir x && cd x && unzip -q ../ort.whl 'onnxruntime/capi/libonnxruntime*.dylib')
  cp "$WORK"/ort/x/onnxruntime/capi/libonnxruntime*.dylib "$ORT_LIB"
fi

# 公式识别模型（Pix2Text MFR 1.5，int8 量化）
MIRROR="$MIRROR" bash "$ROOT/scripts/prepare_mfr.sh" "$WORK"

# 许可证：本项目的 LICENSE / NOTICE、第三方声明和各组件的许可证全文，打包到 Resources/resources/licenses
bash "$ROOT/scripts/collect_licenses.sh" "$RES/licenses"
# ONNX Runtime 自带的第三方声明
if [ -s "$WORK/ort/ort.whl" ]; then
  (cd "$WORK/ort" && rm -rf lic && mkdir lic && cd lic && unzip -q -j ../ort.whl '*.dist-info/*LICENSE*' 'onnxruntime/ThirdPartyNotices.txt' 2>/dev/null || true)
  for f in "$WORK"/ort/lic/*; do [ -s "$f" ] && cp "$f" "$RES/licenses/onnxruntime-$(basename "$f")"; done
fi
cp "$WORK/llama.cpp/LICENSE" "$RES/licenses/llama.cpp-LICENSE" 2>/dev/null || true


# ------------------------------------------------------------------------------------------
step "3/4 编译 Lumigloss（Rust + Tauri）并打包 .app / .dmg"
cd "$ROOT"
[ -d node_modules/@tauri-apps/cli ] || npm install --no-audit --no-fund
# macOS 用系统字体（苹方 / SF），Windows 专用的界面字体（ui/fonts，约 4.8 MB）不打进包里
UIMAC="$ROOT/build/ui-mac"
rm -rf "$UIMAC" && mkdir -p "$UIMAC" && cp -R "$ROOT/ui/." "$UIMAC/" && rm -rf "$UIMAC/fonts"
echo "/* macOS：使用系统字体 */" > "$UIMAC/fonts.css"
CONF='{"build":{"frontendDist":"../build/ui-mac"}}'
if [ -n "${APPLE_SIGNING_IDENTITY:-}" ]; then
  # Developer ID 签名：开启 Hardened Runtime（公证的前提），Entitlements.plist 里已允许加载随包附带的动态库
  CONF='{"build":{"frontendDist":"../build/ui-mac"},"bundle":{"macOS":{"hardenedRuntime":true}}}'
  echo "使用 Developer ID 签名：$APPLE_SIGNING_IDENTITY"
fi
npx tauri build --target "$TARGET" --bundles app,dmg --config "$CONF"

# ------------------------------------------------------------------------------------------
step "4/4 收尾"
BUNDLE="$TAURI/target/$TARGET/release/bundle"
APP="$BUNDLE/macos/Lumigloss.app"
codesign --verify --deep --strict "$APP" && echo "签名校验通过（${APPLE_SIGNING_IDENTITY:-ad-hoc}）"
# 翻译模型和 OCRia-nano 不应出现在安装包里（由用户在设置里下载）
if ls "$APP/Contents/Resources/resources/models" 2>/dev/null | grep -q -E "quickmt|plamo|ocria"; then
  echo "错误：安装包里还有翻译模型：$(ls "$APP/Contents/Resources/resources/models")"; exit 1
fi
echo "内置模型：$(ls "$APP/Contents/Resources/resources/models" | tr '\n' ' ')"
[ -s "$APP/Contents/Resources/resources/licenses/THIRD_PARTY_NOTICES.md" ] || { echo "错误：安装包里缺少第三方许可证"; exit 1; }
DMG="$(ls -t "$BUNDLE"/dmg/*.dmg | head -1)"
cp "$DMG" "$ROOT/dist/"
# 发布用的校验值（上传到 GitHub Releases 时一并附上）
(cd "$ROOT/dist" && shasum -a 256 "$(basename "$DMG")" > "$(basename "$DMG").sha256")
echo
echo "完成：$ROOT/dist/$(basename "$DMG")"
cat "$ROOT/dist/$(basename "$DMG").sha256"
du -h "$ROOT/dist/$(basename "$DMG")"
