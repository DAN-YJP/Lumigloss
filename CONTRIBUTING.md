# 参与开发

欢迎提交 Issue 和 Pull Request。

## 开发环境

- macOS 13.3+（Apple 芯片）：Xcode 命令行工具、Rust 1.88+、Node.js、cmake。一键构建见 README 的「构建 DMG」。
- Windows 版在 Linux 上交叉编译，见 README 的「构建 Windows 版」。
- 只做类型检查（不需要 C++ 工具链）：`cd src-tauri && cargo check --no-default-features`
- 单元测试：`cd src-tauri && cargo test --no-default-features --lib`

## 提交前请注意

1. **许可证**：提交的代码将以 GPL-3.0-or-later 授权（含 `NOTICE` 里的链接例外）。请不要提交来源不明或与 GPLv3 不兼容（例如 GPLv2-only、无许可证、仅限非商业使用）的代码、图片、字体或模型。引入第三方代码时，在 `THIRD_PARTY_NOTICES.md` 登记并把许可证全文放进 `licenses/`。
2. **依赖**：新增或升级 Rust 依赖后，运行 `python3 scripts/gen_rust_licenses.py` 重新生成 `licenses/RUST_CRATES.md`。
3. **模型**：不要把模型文件提交到仓库。新增可下载的模型时，在 `src-tauri/src/models.rs` 里固定 Hugging Face 提交号，并填写每个文件的大小和 SHA-256；说明模型的许可证，限制性许可证（例如 OCRia-nano）的模型不能打进安装包。
4. **隐私**：不要加入遥测、在线翻译接口或任何上传用户内容的功能；如果新增联网行为，请同步更新 `PRIVACY.md`。
5. **不要提交**：`node_modules/`、`build/`、`dist/`、`src-tauri/target/`、模型、签名证书、`.env` 等（见 `.gitignore`）。
