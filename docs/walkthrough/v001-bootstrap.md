# Kumo `v001` 首版 Rust Bytecode VM 與發布紀錄

- 專案位置：`C:\Users\liguo\.gemini\antigravity\scratch\kumo`
- 實作核心：`token.rs` / `lexer.rs` / `ast.rs` / `parser.rs` / `bytecode.rs` / `compiler.rs` / `vm.rs` / `error.rs` / `lib.rs` / `main.rs`
- 支援功能：嚴格 `[kumo v001] ... [kumo]` 隔離區塊、Python 式縮排、64 位元整數與浮點數、列表與有序字典 `Map`、`f"..."` 字串插值、型別感知 `input(text, number)`、`if / elif / else / while / for / fn / return`、帶 `^` 對位的原始碼診斷、`run / check / dis / repl` 指令。
- 跨平台 CI / CD：`.github/workflows/ci.yml`（Windows / Ubuntu / macOS 跑 `fmt`、`clippy -D warnings`、`test`、`build --release`）與 `.github/workflows/release.yml`（`v*` Tag 自動編譯三平台執行檔與 `SHA256SUMS.txt`）。
