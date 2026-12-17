#!/usr/bin/env bash
# 在 Linux（x86_64，Ubuntu 24.04 测试过）上交叉编译 Windows 版 Lumigloss，输出安装程序（NSIS）。
#
# 需要：rustup + cargo、cargo-xwin、clang ≥ 19（clang-cl）、lld、llvm 工具（llvm-lib、llvm-dlltool、llvm-readobj）、
#       cmake、ninja、python3、curl、unzip、zip、nsis（makensis）；编译 llama-server（PLaMo 用）还需要 mingw-w64。
#   sudo apt install clang-19 lld-19 llvm-19 cmake ninja-build mingw-w64 zip unzip nsis python3-venv   （python3-venv：公式识别模型 int8 量化用）
#   rustup target add x86_64-pc-windows-msvc && cargo install cargo-xwin --locked
#
# 用法：scripts/build-windows.sh            （默认从国内镜像 hf-mirror.com 下载模型；海外网络可设 MIRROR=https://huggingface.co）
# 产物：dist/Lumigloss-Setup-<版本>-x64.exe（安装程序）；dist/Lumigloss-win-x64/ 是安装前的程序目录；PORTABLE=1 另出免安装 zip
#
# Microsoft Visual C++ 运行库（msvcp140.dll、vcruntime140.dll 等）不随包分发：
# 安装程序会检查系统里是否已有 VC++ 2015–2022 x64 运行库，没有时引导用户从微软官网安装（见 installer.nsi）。
# OCRia-nano 文字识别模型的许可证有使用限制，不打进安装包：用户同意许可证后在设置里自行下载。
#
# 翻译引擎：Windows 上不从源码编译 CTranslate2（源码版在 x86 上只能用 ruy 后端，比官方 MKL 版慢 5 倍以上），
# 而是直接使用 PyPI 上官方发布的 ctranslate2.dll（Intel MKL + oneDNN），通过一个很小的 C++ 桥接 DLL（ct2shim）调用。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TAURI="$ROOT/src-tauri"
RES="$TAURI/resources"
WORK="$ROOT/build/win"
OUT="$ROOT/dist/Lumigloss-win-x64"
TARGET=x86_64-pc-windows-msvc
MIRROR="${MIRROR:-https://hf-mirror.com}"
# 模型下载固定到经过测试的版本（提交号），作者更新仓库也不影响构建结果
ppocr_rev() { [ "$1" = det ] && echo e6f4fa85f00e168c862bc462aebca69eef9b3d3d || echo ed152b8b495f84de93cda5709d768548a9127622; }
ppocr_sha() { [ "$1" = det ] && echo a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d || echo da72dc72ca4dc220df0dfde68c1dedc31c58d3e76a25871122e5056227d50092; }
sha() { sha256sum "$1" | cut -d' ' -f1; }
PYPI="${PYPI:-https://pypi.org/pypi}"
CT2_VER="${CT2_VER:-4.9.1}"          # 必须与 src-tauri/ct2shim/include 的头文件版本一致
ORT_VER="${ORT_VER:-1.32.0}"
# Intel OpenMP 运行库（libiomp5md.dll，ctranslate2.dll 依赖它）：直接取自 Intel 在 PyPI 上发布的 intel-openmp，
# 按 Intel End User License Agreement for Developer Tools 作为「Redistributables」随产品分发。
# 2025.3.0 里的 libiomp5md.dll 与 ctranslate2 4.9.1 轮子自带的那份逐字节相同。
INTEL_OMP_VER="2025.3.0"
INTEL_OMP_SHA="8ff899d01a41b92ffe0e618b221ea633127d16df726086082d381c431c31339d"
LLAMA_REF="${LLAMA_REF:-e6443bd}"   # 经过测试的 llama.cpp 版本（支持 plamo3 架构）
mkdir -p "$WORK" "$RES/models" "$ROOT/dist"

step() { printf '\n\033[1;34m==> %s\033[0m\n' "$*"; }
need() { command -v "$1" >/dev/null 2>&1 || { echo "缺少 $1：$2"; exit 1; }; }
need cargo "https://rustup.rs"
need cargo-xwin "cargo install cargo-xwin --locked"
need cmake "apt install cmake"
need ninja "apt install ninja-build"
need python3 "apt install python3"
need zip "apt install zip"
rustup target add "$TARGET" >/dev/null 2>&1 || true

# ---------------------------------------------------------------------------- 工具链：clang ≥ 19
# Windows SDK 里新版 MSVC STL 要求 clang 19 以上；把选中的 clang 以 clang / clang-cl 的名字放到 PATH 最前面
TC="$WORK/toolchain"
mkdir -p "$TC"
CLANG=""
for c in clang-21 clang-20 clang-19 clang; do
  if command -v "$c" >/dev/null 2>&1; then
    v=$("$c" --version | grep -oE 'version [0-9]+' | grep -oE '[0-9]+' | head -1)
    if [ "${v:-0}" -ge 19 ]; then CLANG="$(command -v "$c")"; break; fi
  fi
done
[ -n "$CLANG" ] || { echo "需要 clang 19 或更高版本：sudo apt install clang-19 lld-19 llvm-19"; exit 1; }
LLVM_BIN="$(dirname "$(readlink -f "$CLANG")")"
ln -sf "$CLANG" "$TC/clang"; ln -sf "$CLANG" "$TC/clang-cl"
for t in lld-link llvm-lib llvm-dlltool llvm-readobj llvm-rc llvm-ar llvm-ranlib; do
  for cand in "$LLVM_BIN/$t" "$(command -v "$t" 2>/dev/null || true)"; do
    [ -n "$cand" ] && [ -x "$cand" ] && { ln -sf "$cand" "$TC/$t"; break; }
  done
done
export PATH="$TC:$PATH"

pypi_wheel() { # 包名 版本 文件名关键字 → 下载地址
  curl -fsSL "$PYPI/$1/$2/json" | python3 -c '
import json, sys
key = sys.argv[1]
for f in json.load(sys.stdin)["urls"]:
    if key in f["filename"] and f["filename"].endswith(".whl"):
        print(f["url"]); break' "$3"
}
fetch_wheel() { # 包名 版本 关键字 输出文件
  [ -s "$4" ] && return
  local url; url=$(pypi_wheel "$1" "$2" "$3")
  [ -n "$url" ] || { echo "PyPI 上找不到 $1 $2 ($3)"; exit 1; }
  curl -fL --retry 3 -o "$4.part" "$url" && mv "$4.part" "$4"
}

# ---------------------------------------------------------------------------- 1. 运行库
step "1/6 下载 CTranslate2（MKL 版）、ONNX Runtime、Intel OpenMP 运行库"
fetch_wheel ctranslate2 "$CT2_VER" "cp313-cp313-win_amd64" "$WORK/ctranslate2.whl"
fetch_wheel onnxruntime "$ORT_VER" "cp313-cp313-win_amd64" "$WORK/onnxruntime.whl"
fetch_wheel intel-openmp "$INTEL_OMP_VER" "win_amd64" "$WORK/intel-openmp.whl"
[ "$(sha "$WORK/intel-openmp.whl")" = "$INTEL_OMP_SHA" ] || { echo "intel-openmp $INTEL_OMP_VER 校验失败（SHA-256 不一致）"; rm -f "$WORK/intel-openmp.whl"; exit 1; }
DLLS="$WORK/dlls"
rm -rf "$DLLS" && mkdir -p "$DLLS"
unzip -q -j -o "$WORK/ctranslate2.whl" 'ctranslate2/ctranslate2.dll' -d "$DLLS"
unzip -q -j -o "$WORK/onnxruntime.whl" 'onnxruntime/capi/onnxruntime.dll' -d "$DLLS"
unzip -q -j -o "$WORK/intel-openmp.whl" '*/Library/bin/libiomp5md.dll' -d "$DLLS"
[ -s "$DLLS/libiomp5md.dll" ] || { echo "intel-openmp 里找不到 libiomp5md.dll"; exit 1; }
# 轮子自带的许可证和第三方声明（ctranslate2 的轮子里没有；它内含的 Intel oneMKL / oneDNN 的许可证见 licenses/windows/）
WHEEL_LIC="$WORK/wheel-licenses"
rm -rf "$WHEEL_LIC" && mkdir -p "$WHEEL_LIC"
for w in ctranslate2 onnxruntime; do
  mkdir -p "$WHEEL_LIC/$w"
  unzip -q -o "$WORK/$w.whl" '*.dist-info/*LICEN[CS]E*' '*.dist-info/licenses/*' '*ThirdPartyNotices*' '*THIRD_PARTY*' -d "$WHEEL_LIC/$w" 2>/dev/null || true
  find "$WHEEL_LIC/$w" -type f | while read -r f; do cp "$f" "$WHEEL_LIC/$w-$(basename "$f")"; done
  rm -rf "${WHEEL_LIC:?}/$w"
done
ls "$WHEEL_LIC" | grep -q onnxruntime || { echo "没有从 onnxruntime 轮子里找到第三方声明"; exit 1; }

# ---------------------------------------------------------------------------- 2. ct2shim.dll
step "2/6 编译 CTranslate2 桥接层 ct2shim.dll"
cargo xwin env --target "$TARGET" >/dev/null 2>&1 || true   # 首次运行时下载 Windows SDK / MSVC CRT
XWIN="${XWIN_CACHE_DIR:-$HOME/.cache/cargo-xwin}/xwin"
[ -d "$XWIN/crt/include" ] || { echo "找不到 cargo-xwin 下载的 Windows SDK：$XWIN"; exit 1; }
SHIM="$WORK/shim"
mkdir -p "$SHIM"
{ echo "LIBRARY ctranslate2.dll"; echo "EXPORTS"; llvm-readobj --coff-exports "$DLLS/ctranslate2.dll" | awk '/Name: /{print "  "$2}'; } > "$SHIM/ctranslate2.def"
llvm-dlltool -m i386:x86-64 -d "$SHIM/ctranslate2.def" -l "$SHIM/ctranslate2.lib"
clang-cl --target=x86_64-pc-windows-msvc /std:c++17 /EHsc /O2 /MD /DNDEBUG -D_ITERATOR_DEBUG_LEVEL=0 -D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH \
  /imsvc "$XWIN/crt/include" /imsvc "$XWIN/sdk/include/ucrt" /imsvc "$XWIN/sdk/include/um" /imsvc "$XWIN/sdk/include/shared" \
  -I"$TAURI/ct2shim/include" /c "$TAURI/ct2shim/ct2shim.cpp" /Fo"$SHIM/ct2shim.obj"
lld-link /nologo /dll /out:"$DLLS/ct2shim.dll" "$SHIM/ct2shim.obj" "$SHIM/ctranslate2.lib" \
  /libpath:"$XWIN/crt/lib/x86_64" /libpath:"$XWIN/sdk/lib/um/x86_64" /libpath:"$XWIN/sdk/lib/ucrt/x86_64"

# ---------------------------------------------------------------------------- 3. llama-server（PLaMo 用）
step "3/6 编译 llama-server.exe（CPU，按指令集自动选择内核）"
LLAMA_BIN="$WORK/llama.cpp/build-win/bin"
if [ ! -s "$LLAMA_BIN/llama-server.exe" ]; then
  if command -v x86_64-w64-mingw32-g++-posix >/dev/null 2>&1; then
    [ -d "$WORK/llama.cpp" ] || git clone --filter=blob:none https://github.com/ggml-org/llama.cpp "$WORK/llama.cpp"
    (cd "$WORK/llama.cpp" && git fetch -q origin && git checkout -q "$LLAMA_REF")
    bash "$ROOT/scripts/windows/build_llama_windows.sh" "$WORK/llama.cpp"
  else
    echo "未安装 mingw-w64，跳过（PLaMo 模型将不可用；基础模型不受影响）"
  fi
fi

# ---------------------------------------------------------------------------- 4. 模型
# 翻译模型（QuickMT 约 420 MB、PLaMo 约 550 MB）不打进免安装包：首次运行时在「设置 → 模型」里下载
step "4/6 下载模型：PP-OCRv5 mobile（21 MB）、公式识别（约 31 MB）"
mkdir -p "$RES/models/ocr"
cp "$TAURI/assets/ppocrv5-keys.txt" "$RES/models/ocr/keys.txt"
for m in det rec; do
  dest="$RES/models/ocr/$m.onnx"
  [ -s "$dest" ] && [ "$(sha "$dest")" = "$(ppocr_sha $m)" ] && continue
  curl -fL --retry 3 -o "$dest.part" "$MIRROR/PaddlePaddle/PP-OCRv5_mobile_${m}_onnx/resolve/$(ppocr_rev $m)/inference.onnx"
  [ "$(sha "$dest.part")" = "$(ppocr_sha $m)" ] || { echo "PP-OCRv5 $m.onnx 校验失败（SHA-256 不一致）"; rm -f "$dest.part"; exit 1; }
  mv "$dest.part" "$dest"
done
cp "$ROOT/licenses/PaddleOCR-Apache-2.0.txt" "$RES/models/ocr/LICENSE"

# 公式识别模型（Pix2Text MFR 1.5，int8 量化）
MIRROR="$MIRROR" bash "$ROOT/scripts/prepare_mfr.sh" "$WORK"

# ---------------------------------------------------------------------------- 5. Lumigloss.exe
step "5/6 编译 Lumigloss.exe（Rust + Tauri / WebView2）"
cd "$TAURI"
# 动态 C 运行库：msvcp140.dll 等由系统里的 VC++ 运行库提供（安装程序负责检查）。
# 注意不要加 +crt-static：tauri-build 与 Rust 标准库对 ucrt 的链接设置互相排除，会链接失败
env -u RUSTFLAGS cargo xwin build --release --target "$TARGET" --no-default-features --features ct2dyn
EXE="$TAURI/target/$TARGET/release/lumigloss.exe"

# ---------------------------------------------------------------------------- 6. 组装
step "6/6 组装 dist/Lumigloss-win-x64"
rm -rf "$OUT" && mkdir -p "$OUT/resources/engine"
cp "$EXE" "$OUT/Lumigloss.exe"
cp "$DLLS"/*.dll "$OUT/"
# 只带小模型：文字识别（PP-OCRv5）和公式识别；翻译模型和 OCRia-nano 由用户在设置里下载
mkdir -p "$OUT/resources/models"
cp -r "$RES/models/ocr" "$RES/models/mfr" "$OUT/resources/models/"
# 许可证：本项目、第三方声明、各组件许可证全文，以及 PyPI 轮子自带的许可证
bash "$ROOT/scripts/collect_licenses.sh" "$OUT/resources/licenses"
cp "$WHEEL_LIC"/* "$OUT/resources/licenses/"
cp "$ROOT"/licenses/windows/* "$OUT/resources/licenses/"   # Intel OpenMP / oneMKL、oneDNN
cp "$WORK/llama.cpp/LICENSE" "$OUT/resources/licenses/llama.cpp-LICENSE" 2>/dev/null || true
rm -f "$OUT"/resources/models/*/*.part
if [ -s "$LLAMA_BIN/llama-server.exe" ]; then
  cp "$LLAMA_BIN"/llama-server.exe "$LLAMA_BIN"/*.dll "$OUT/resources/engine/"
fi
cp "$ROOT/scripts/windows/使用说明.txt" "$OUT/" 2>/dev/null || true
python3 "$ROOT/scripts/windows/check_pe.py" "$OUT"
# 安装程序（NSIS）：按用户安装，不需要管理员权限。文件名用纯英文
VERSION="$(grep -m1 '^version' "$TAURI/Cargo.toml" | cut -d'"' -f2)"
SETUP="$ROOT/dist/Lumigloss-Setup-$VERSION-x64.exe"
rm -f "$ROOT"/dist/Lumigloss-Setup-*.exe "$ROOT"/dist/Lumigloss-*win-x64*.zip
# makensis 按当前区域设置解读文件名，要用 UTF-8（包里有「使用说明.txt」）
# 安装程序的许可页：NSIS 的 Unicode 安装程序读取 UTF-16LE（带 BOM）的文本
LICTXT="$WORK/installer-license.txt"
{ printf '\xff\xfe'; iconv -f UTF-8 -t UTF-16LE "$ROOT/scripts/windows/安装许可.txt"; } > "$LICTXT"
LC_ALL=C.UTF-8 makensis -V2 -DVERSION="$VERSION" -DSRC="$OUT" -DOUTFILE="$SETUP" -DICON="$TAURI/icons/icon.ico" -DLICENSE="$LICTXT" \
  "$ROOT/scripts/windows/installer.nsi"
# 免安装版（可选）：PORTABLE=1
if [ "${PORTABLE:-0}" = 1 ]; then
  (cd "$ROOT/dist" && zip -qr -9 "Lumigloss-$VERSION-win-x64-portable.zip" Lumigloss-win-x64)
fi
# 发布用的校验值（上传到 GitHub Releases 时一并附上）
(cd "$ROOT/dist" && sha256sum Lumigloss-Setup-"$VERSION"-x64.exe Lumigloss-"$VERSION"-win-x64-portable.zip 2>/dev/null > "SHA256SUMS-win-$VERSION.txt" || true)
cat "$ROOT/dist/SHA256SUMS-win-$VERSION.txt"
du -sh "$OUT" "$SETUP"
echo "完成：$SETUP（双击安装，不需要管理员权限）"
