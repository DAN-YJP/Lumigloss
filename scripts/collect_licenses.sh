#!/usr/bin/env bash
# 把本项目的许可证、第三方声明和各组件的许可证全文复制到安装包里的 licenses 目录。
# 用法：scripts/collect_licenses.sh <输出目录>      （build-macos.sh / build-windows.sh 调用）
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:?输出目录}"
rm -rf "$OUT" && mkdir -p "$OUT"
cp "$ROOT/LICENSE" "$OUT/LICENSE.txt"
cp "$ROOT/NOTICE" "$OUT/NOTICE.txt"
cp "$ROOT/THIRD_PARTY_NOTICES.md" "$OUT/THIRD_PARTY_NOTICES.md"
cp "$ROOT/PRIVACY.md" "$OUT/PRIVACY.md"
# licenses/ 下的文件两个平台都要；licenses/windows/ 只有 Windows 版附带的组件才需要（由 build-windows.sh 另外复制）
find "$ROOT/licenses" -maxdepth 1 -type f -exec cp {} "$OUT/" \;
cp "$ROOT/src-tauri/ct2shim/LICENSE-CTranslate2" "$OUT/CTranslate2-MIT.txt"
cp "$ROOT/ui/katex/LICENSE.txt" "$OUT/KaTeX-MIT.txt"
cp "$ROOT/ui/fonts/OFL-Inter.txt" "$OUT/Inter-OFL-1.1.txt"
cp "$ROOT/ui/fonts/OFL-NotoSansSC.txt" "$OUT/NotoSansSC-OFL-1.1.txt"
[ -s "$OUT/RUST_CRATES.md" ] || { echo "缺少 licenses/RUST_CRATES.md，请先运行 python3 scripts/gen_rust_licenses.py"; exit 1; }
echo "许可证：$(ls "$OUT" | wc -l | tr -d ' ') 个文件 → $OUT"
