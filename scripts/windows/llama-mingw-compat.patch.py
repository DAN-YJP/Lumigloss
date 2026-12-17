"""给 llama.cpp 打一个 MinGW 兼容补丁：mingw-w64 v11 缺少 THREAD_POWER_THROTTLING_STATE 定义。"""
import sys, pathlib
p = pathlib.Path(sys.argv[1]) / "ggml/src/ggml-cpu/ggml-cpu.c"
s = p.read_text()
marker = "#include <windows.h>\n"
compat = marker + """#ifndef THREAD_POWER_THROTTLING_CURRENT_VERSION
typedef struct _THREAD_POWER_THROTTLING_STATE { ULONG Version; ULONG ControlMask; ULONG StateMask; } THREAD_POWER_THROTTLING_STATE;
#define THREAD_POWER_THROTTLING_CURRENT_VERSION 1
#define THREAD_POWER_THROTTLING_EXECUTION_SPEED 0x1
#endif
"""
if "THREAD_POWER_THROTTLING_STATE { ULONG" not in s:
    s = s.replace(marker, compat, 1)
    p.write_text(s)
print("patched", p)
