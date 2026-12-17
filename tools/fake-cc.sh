#!/bin/sh
# 仅用于在 Linux 上对 aarch64-apple-darwin 做 `cargo check`：build.rs 需要编译的 C/ObjC 片段
# 只生成空的目标文件（check 不链接，所以不需要真正的 macOS SDK）。
out=""
while [ $# -gt 0 ]; do
  case "$1" in -o) out="$2"; shift ;; esac
  shift
done
[ -n "$out" ] && : > "$out"
exit 0
