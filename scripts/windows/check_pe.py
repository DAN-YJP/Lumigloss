"""静态检查 Windows 包：每个 exe / dll 依赖的 DLL 都能在包内或 Windows 系统中找到，
并且从包内 DLL 导入的每个函数都确实被该 DLL 导出（防止 VC++ 运行库版本过旧导致「找不到入口点」）。

用法：python3 check_pe.py dist/Lumigloss-win-x64
在 Linux 上用 llvm-readobj 读取 PE 导入 / 导出表；无法运行 Windows 程序时用来兜底验证。
"""
import os
import re
import subprocess
import sys

SYSTEM = {s.lower() for s in """
kernel32 user32 gdi32 gdi32full advapi32 shell32 ole32 oleaut32 ws2_32 msvcrt ucrtbase ntdll dwmapi uxtheme
imm32 winmm version shlwapi d3d9 d3d11 d3d12 dxgi dwrite d2d1 crypt32 bcrypt bcryptprimitives ncrypt netapi32
iphlpapi secur32 comdlg32 setupapi opengl32 winspool.drv userenv wtsapi32 authz dbghelp mpr comctl32 dnsapi rpcrt4
psapi powrprof cfgmgr32 shcore propsys wininet winhttp normaliz dcomp d3dcompiler_47 mf mfplat mfreadwrite
mfuuid evr wldap32 hid oleacc dxcore runtimeobject windowscodecs mscms uiautomationcore wintrust imagehlp
combase msimg32 usp10 winhttp ntdll
""".split()}
# Microsoft Visual C++ 2015–2022 运行库：不随包分发，由安装程序检查 / 引导用户从微软官网安装
VCRT = {"msvcp140", "msvcp140_1", "msvcp140_2", "msvcp140_atomic_wait", "msvcp140_codecvt_ids",
        "vcruntime140", "vcruntime140_1", "concrt140", "vcomp140"}


def readobj(args, path):
    return subprocess.run(["llvm-readobj", *args, path], capture_output=True, text=True).stdout


def imports(path):
    """{dll: [symbol, ...]}"""
    out = readobj(["--coff-imports"], path)
    res, cur = {}, None
    for line in out.splitlines():
        m = re.match(r"\s*Name: (\S+\.dll)\s*$", line, re.I)
        if m:
            cur = m.group(1).lower()
            res.setdefault(cur, [])
            continue
        m = re.match(r"\s*Symbol: (\S+) \(\d+\)", line)
        if m and cur:
            res[cur].append(m.group(1))
    return res


def exports(path):
    return set(re.findall(r"Name: (\S+)", readobj(["--coff-exports"], path)))


ROOT = sys.argv[1]
pe, by_dir = [], {}
for d, _, files in os.walk(ROOT):
    for f in files:
        if f.lower().endswith((".exe", ".dll")):
            pe.append(os.path.join(d, f))
            by_dir.setdefault(d, {})[f.lower()] = os.path.join(d, f)

export_cache = {}
bad = 0
for path in sorted(pe):
    fmt = readobj(["--file-headers"], path)
    if "COFF-x86-64" not in fmt:
        print("NOT x64 PE:", path)
        bad += 1
        continue
    here = by_dir[os.path.dirname(path)]
    problems = []
    for dll, syms in imports(path).items():
        stem = dll[:-4]
        if stem in VCRT:
            if dll in here:
                problems.append(f"包里不应附带 {dll}（VC++ 运行库由用户从微软官网安装）")
            continue
        if dll in here:
            if dll not in export_cache:
                export_cache[dll] = exports(here[dll])
            missing = [s for s in syms if s not in export_cache[dll]]
            if missing:
                problems.append(f"{dll} 缺少导出 {missing[:5]}{'…' if len(missing) > 5 else ''}")
        elif stem in SYSTEM or dll.startswith(("api-ms-win-", "ext-ms-")):
            continue
        else:
            problems.append(f"找不到 {dll}")
    if problems:
        bad += 1
        print(f"✗ {os.path.relpath(path, ROOT)}: " + "; ".join(problems))
print(f"检查了 {len(pe)} 个 PE 文件，{bad} 个有问题")
sys.exit(1 if bad else 0)
