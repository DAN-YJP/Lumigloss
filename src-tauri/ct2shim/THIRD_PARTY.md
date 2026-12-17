# ct2shim 目录中的第三方代码

`ct2shim.cpp` 是 Lumigloss 自己的代码（GPL-3.0-or-later）。`include/` 目录是编译它所需的第三方头文件，原样复制自上游，各自保留原许可证：

| 路径 | 来源 | 许可证 | 许可证全文 |
| --- | --- | --- | --- |
| `include/ctranslate2/`（不含 `ops/flash-attention/`） | [CTranslate2](https://github.com/OpenNMT/CTranslate2) 4.9.1 | MIT | `LICENSE-CTranslate2` |
| `include/ctranslate2/ops/flash-attention/` | [FlashAttention](https://github.com/Dao-AILab/flash-attention)（经 CTranslate2 引入） | BSD-3-Clause | `../../licenses/FlashAttention-BSD-3-Clause.txt` |
| `include/nlohmann/` | [nlohmann/json](https://github.com/nlohmann/json) | MIT | `../../licenses/nlohmann-json-MIT.txt` |
| `include/half_float/` | [half](https://half.sourceforge.net/) 2.2 | MIT | `../../licenses/half-MIT.txt`（文件头里也有） |
