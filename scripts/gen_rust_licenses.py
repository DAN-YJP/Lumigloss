#!/usr/bin/env python3
"""生成 Rust 依赖的许可证清单 licenses/RUST_CRATES.md。

对 macOS（aarch64-apple-darwin）和 Windows（x86_64-pc-windows-msvc）两个发布平台实际用到的每个 crate，
记录名称、版本、SPDX 许可证表达式、仓库地址，并附上 crate 源码包里自带的 LICENSE / COPYING / NOTICE 全文。
依赖有变化（Cargo.lock 更新）后重新运行：

    python3 scripts/gen_rust_licenses.py

需要 cargo；第一次运行时 cargo 可能会下载尚未缓存的 crate 源码。
"""
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MANIFEST = os.path.join(ROOT, "src-tauri", "Cargo.toml")
OUT = os.path.join(ROOT, "licenses", "RUST_CRATES.md")
TARGETS = [
    ("aarch64-apple-darwin", ["--features", "quickmt"]),
    ("x86_64-pc-windows-msvc", ["--no-default-features", "--features", "ct2dyn"]),
]
LICENSE_PREFIXES = ("license", "licence", "copying", "notice", "copyright", "unlicense")


def metadata(target, feature_args):
    cmd = ["cargo", "metadata", "--format-version", "1", "--manifest-path", MANIFEST,
           "--filter-platform", target, *feature_args]
    return json.loads(subprocess.run(cmd, check=True, capture_output=True, text=True).stdout)


def used_packages(meta):
    """从根 crate 出发，沿解析后的依赖图（只含普通依赖和构建依赖）找出真正被编译的 crate。"""
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = meta["resolve"]["root"]
    seen, stack = set(), [root]
    while stack:
        nid = stack.pop()
        if nid in seen:
            continue
        seen.add(nid)
        for dep in nodes[nid].get("deps", []):
            kinds = {k.get("kind") for k in dep.get("dep_kinds", [])}
            if kinds - {"dev"}:
                stack.append(dep["pkg"])
    seen.discard(root)
    return seen


def license_files(manifest_path):
    d = os.path.dirname(manifest_path)
    out = []
    for name in sorted(os.listdir(d)):
        p = os.path.join(d, name)
        if os.path.isfile(p) and name.lower().startswith(LICENSE_PREFIXES):
            out.append(p)
    return out


def main():
    pkgs = {}
    for target, feats in TARGETS:
        meta = metadata(target, feats)
        by_id = {p["id"]: p for p in meta["packages"]}
        for pid in used_packages(meta):
            p = by_id[pid]
            key = (p["name"], p["version"])
            pkgs.setdefault(key, {"pkg": p, "targets": set()})["targets"].add(target)

    lines = [
        "# Rust 依赖的许可证",
        "",
        "本文件由 `scripts/gen_rust_licenses.py` 自动生成，列出 Lumigloss 在 macOS 和 Windows 发布版中编译进程序的全部 Rust crate。",
        "每个 crate 的许可证全文取自其 crates.io 源码包；源码包里没有许可证文件的，按 SPDX 标识对应的标准文本授权"
        "（标准文本见 `licenses/` 目录与 https://spdx.org/licenses/ ）。",
        "",
        f"共 {len(pkgs)} 个 crate。",
        "",
        "| crate | 版本 | 许可证 | 平台 |",
        "| --- | --- | --- | --- |",
    ]
    missing = []
    for (name, ver), v in sorted(pkgs.items()):
        lic = v["pkg"].get("license") or ("见 " + v["pkg"]["license_file"] if v["pkg"].get("license_file") else "未声明")
        plat = ", ".join("macOS" if t.startswith("aarch64-apple") else "Windows" for t in sorted(v["targets"]))
        lines.append(f"| {name} | {ver} | {lic} | {plat} |")
    lines.append("")
    for (name, ver), v in sorted(pkgs.items()):
        p = v["pkg"]
        lines.append(f"## {name} {ver}")
        lines.append("")
        lines.append(f"- 许可证：{p.get('license') or '见下方文件'}")
        if p.get("repository"):
            lines.append(f"- 仓库：{p['repository']}")
        if p.get("authors"):
            lines.append(f"- 作者：{', '.join(p['authors'])}")
        files = license_files(p["manifest_path"])
        if not files:
            missing.append(f"{name} {ver}")
            lines.append("- 源码包中没有单独的许可证文件，按上面的 SPDX 许可证授权。")
        lines.append("")
        for f in files:
            with open(f, encoding="utf-8", errors="replace") as fh:
                text = fh.read().strip()
            lines += [f"<details><summary>{os.path.basename(f)}</summary>", "", "```text", text.replace("```", "ʼʼʼ"), "```", "", "</details>", ""]
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8") as fh:
        fh.write("\n".join(lines))
    print(f"写入 {os.path.relpath(OUT, ROOT)}：{len(pkgs)} 个 crate，其中 {len(missing)} 个没有单独的许可证文件")
    unknown = [f"{n} {v}" for (n, v), x in pkgs.items() if not x["pkg"].get("license") and not x["pkg"].get("license_file")]
    if unknown:
        print("警告：以下 crate 没有声明许可证，请人工确认：", ", ".join(unknown))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
