#!/bin/sh
# 在 Linux 上对 macOS (Apple 芯片) 目标做类型检查（不链接，所以不需要 macOS SDK）。
# tauri-build 会检查 sidecar 和 Framework 文件是否存在，缺的话先放空占位文件，检查完删掉。
cd "$(dirname "$0")/../src-tauri"
T="$(cd ../tools && pwd)"
PLACEHOLDERS=""
for f in engine/llama-server-aarch64-apple-darwin frameworks/libonnxruntime.dylib; do
  if [ ! -e "$f" ]; then mkdir -p "$(dirname "$f")"; : > "$f"; PLACEHOLDERS="$PLACEHOLDERS $f"; fi
done
CC_aarch64_apple_darwin="$T/fake-cc.sh" CXX_aarch64_apple_darwin="$T/fake-cc.sh" AR_aarch64_apple_darwin="$T/fake-ar.sh" \
  cargo check --target aarch64-apple-darwin --no-default-features "$@"
rc=$?
for f in $PLACEHOLDERS; do rm -f "$f"; done
exit $rc
