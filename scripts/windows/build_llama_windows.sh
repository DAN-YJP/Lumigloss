#!/usr/bin/env bash
# 用 mingw-w64 交叉编译 Windows 版 llama-server.exe（CPU，按指令集自动选择最优内核）。
# 用法：packaging/build_llama_windows.sh /path/to/llama.cpp
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
SRC="${1:?llama.cpp 源码目录}"
BUILD="$SRC/build-win"

python3 "$HERE/llama-mingw-compat.patch.py" "$SRC"

cat > "$BUILD.toolchain.cmake" <<'EOF'
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR x86_64)
set(CMAKE_C_COMPILER x86_64-w64-mingw32-gcc-posix)
set(CMAKE_CXX_COMPILER x86_64-w64-mingw32-g++-posix)
set(CMAKE_RC_COMPILER x86_64-w64-mingw32-windres)
set(CMAKE_FIND_ROOT_PATH /usr/x86_64-w64-mingw32)
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
EOF

# 静态链接 libgcc/libstdc++/winpthread，避免依赖 MinGW 运行库；
# --exclude-libs 防止各 DLL 重复导出 libgcc 的符号（否则会出现 _Unwind_Resume 重复定义）
LD="-static -static-libgcc -static-libstdc++ -Wl,--exclude-libs,libgcc.a:libgcc_eh.a:libstdc++.a:libwinpthread.a:libpthread.a"
cmake -S "$SRC" -B "$BUILD" -DCMAKE_TOOLCHAIN_FILE="$BUILD.toolchain.cmake" -DCMAKE_BUILD_TYPE=Release \
  -DBUILD_SHARED_LIBS=ON -DGGML_NATIVE=OFF -DGGML_BACKEND_DL=ON -DGGML_CPU_ALL_VARIANTS=ON -DGGML_OPENMP=OFF \
  -DLLAMA_CURL=OFF -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF \
  "-DCMAKE_EXE_LINKER_FLAGS=-static -static-libgcc -static-libstdc++" \
  "-DCMAKE_SHARED_LINKER_FLAGS=$LD" "-DCMAKE_MODULE_LINKER_FLAGS=$LD"
VARIANTS=$(cmake --build "$BUILD" --target help | grep -oE 'ggml-cpu-[a-z0-9]+' | sort -u | tr '\n' ' ')
cmake --build "$BUILD" -j"$(nproc)" --target llama-server $VARIANTS
x86_64-w64-mingw32-strip "$BUILD"/bin/*.exe "$BUILD"/bin/*.dll
echo "done: $BUILD/bin"
