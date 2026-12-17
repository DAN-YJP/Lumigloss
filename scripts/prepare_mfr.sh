#!/usr/bin/env bash
# 准备公式识别模型（Pix2Text MFR 1.5，MIT）：从 Hugging Face 下载官方 ONNX，做 int8 动态量化
# （120 MB → 32 MB，识别快约一倍，测试集上准确率不变），放到 src-tauri/resources/models/mfr/。
# 量化需要 Python 3.10+（会建一个临时虚拟环境装 onnx / onnxruntime）；找不到时直接使用官方 fp32 模型。
# 用法：scripts/prepare_mfr.sh <工作目录>     （MIRROR 环境变量同其它构建脚本）
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="${1:-$ROOT/build}/mfr"
OUT="$ROOT/src-tauri/resources/models/mfr"
MIRROR="${MIRROR:-https://hf-mirror.com}"
REPO="breezedeus/pix2text-mfr-1.5"
REV="1cef9f0bdcd6a4c63df7de1311fb0894593340cc"   # 固定版本（提交号）
if [ -s "$OUT/encoder.onnx" ] && [ -s "$OUT/decoder.onnx" ] && [ -s "$OUT/tokenizer.json" ]; then
  cp "$ROOT/licenses/Pix2Text-MFR-MIT.txt" "$OUT/LICENSE"; exit 0
fi
mkdir -p "$WORK" "$OUT"
sha() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
# 下载后逐个校验 SHA-256（与固定提交里的文件一致）
while read -r sum f; do
  [ -s "$WORK/$f" ] && [ "$(sha "$WORK/$f")" = "$sum" ] && continue
  curl -fL --retry 3 -o "$WORK/$f.part" "$MIRROR/$REPO/resolve/$REV/$f"
  [ "$(sha "$WORK/$f.part")" = "$sum" ] || { echo "公式识别模型：$f 校验失败（SHA-256 不一致）"; rm -f "$WORK/$f.part"; exit 1; }
  mv "$WORK/$f.part" "$WORK/$f"
done <<'EOS'
080a3f660f08bc9ebcacdd96e34be6b6400f8c7e62d7cd0dd8251badc37f610b  encoder_model.onnx
917deb98e91a0453c5f234f58a0f32f9fb037de8527c7eb4ed394daf9e692f2a  decoder_model.onnx
4ffbeb2143e6a38324bb6111b7a8109530d38a076a8439aa5777535f0a32758a  tokenizer.json
EOS
cp "$WORK/tokenizer.json" "$OUT/tokenizer.json"
# 模型以 MIT 许可发布（Hugging Face 仓库元数据），许可证随模型一起打包
cp "$ROOT/licenses/Pix2Text-MFR-MIT.txt" "$OUT/LICENSE"

PY=""
for p in python3.13 python3.12 python3.11 python3.10 python3; do
  if command -v "$p" >/dev/null 2>&1 && "$p" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 10) else 1)'; then PY="$p"; break; fi
done
if [ -n "$PY" ] && { [ -x "$WORK/venv/bin/python" ] || "$PY" -m venv "$WORK/venv"; } \
   && "$WORK/venv/bin/pip" install -q --disable-pip-version-check onnx onnxruntime \
   && "$WORK/venv/bin/python" - "$WORK" "$OUT" <<'PY'
import sys
from onnxruntime.quantization import quantize_dynamic, QuantType
w, o = sys.argv[1], sys.argv[2]
for src, dst in (("encoder_model", "encoder"), ("decoder_model", "decoder")):
    quantize_dynamic(f"{w}/{src}.onnx", f"{o}/{dst}.onnx", weight_type=QuantType.QInt8)
PY
then
  echo "公式识别模型：int8 量化完成（$(du -sh "$OUT" | cut -f1)）"
else
  echo "提示：没有找到可用的 Python 3.10+（或安装 onnxruntime 失败），公式识别使用未量化的官方模型（约 120 MB，速度慢一些）"
  cp "$WORK/encoder_model.onnx" "$OUT/encoder.onnx"
  cp "$WORK/decoder_model.onnx" "$OUT/decoder.onnx"
fi
