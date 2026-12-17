#!/bin/sh
# 配合 fake-cc.sh：生成一个合法的空静态库
for a in "$@"; do case "$a" in *.a) printf '!<arch>\n' > "$a"; exit 0 ;; esac; done
exit 0
