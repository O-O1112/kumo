# Kumo Programming Language (`v001`)

[![CI](https://github.com/O-O1112/kumo/actions/workflows/ci.yml/badge.svg)](https://github.com/O-O1112/kumo/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

`Kumo` 是一門結合「嚴格版本化獨立區塊」、「Python 式純淨縮排語法」與「Rust Bytecode 虛擬機」的全新程式語言。零外部 crate 依賴，編譯即可輸出跨平台單一執行檔。

## 核心設計原則
- **嚴格版本化區塊 `[kumo v001] ... [kumo]`**：所有程式碼必須包覆於明確版本標記內，確保語言演進時既有腳本永久相容；同檔案的多個區塊預設**完全隔離**運作。
- **低噪音縮排語法**：自動偵測各區塊基準縮排（2、3 或 4 格空白皆可），支援單／雙引號字串、`f"..."` 字串插值、列表 `[...]` 與有序字典 `{...}`。
- **64 位元整數與型別感知 `input(...)`**：採用 `i64` 整數與 `f64` 浮點數運算，內建 `input(text)`、`input(number)`、`input(text, number)` 型別約束輸入。
- **清晰原始碼診斷**：詞法、語法、編譯與執行期錯誤皆附上出錯行內容與 `^` 標記（`KM1xx–KM4xx`）。

## 語法一覽

```kumo
[kumo v001]
   x = 1234567890
   y = x + 987654321
   z = x + y
   print(z)
[kumo]

[kumo v001]
   print('請輸入文字或是數字')
   a = input(text, number)
   print(f"{a} 已接收! (型別: {type(a)})")
[kumo]
```

## 快速開始

```powershell
# 執行範例
cargo run -- run examples/hello.kumo
cargo run -- run examples/map_and_fstring.kumo

# 檢查區塊版本、縮排與語法
cargo run -- check examples/hello.kumo

# 反組譯檢視 Bytecode
cargo run -- dis examples/hello.kumo

# 啟動互動式 REPL
cargo run -- repl

# 執行完整單元與整合測試
cargo test --all-targets
```

## 文件與授權
- [Kumo v001 語言規格書](docs/spec/kumo-v001.md)
- [MIT License](LICENSE)
