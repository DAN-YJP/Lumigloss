# 安全策略

## 支持的版本

只有最新发布的版本会收到安全修复。

## 报告漏洞

请**不要**在公开的 Issue 里报告安全漏洞。请使用 GitHub 的私密漏洞报告：在本仓库的 **Security → Report a vulnerability** 页面提交（需要仓库在设置里开启 *Private vulnerability reporting*）。

请尽量提供：受影响的版本和平台、复现步骤、可能的影响。我们会尽快确认并在修复发布后公开致谢（如果你愿意）。

## 校验下载

请只从本仓库的 GitHub Releases 下载安装包，并用 Release 里附带的 SHA-256 校验值核对：

```bash
shasum -a 256 Lumigloss_*.dmg          # macOS
certutil -hashfile Lumigloss-Setup-*.exe SHA256   # Windows
```
