# Kumo 語言規格書（`v001`）

## 1. 詞法與區塊結構
- 任何非空、非 `#` 註解的程式碼必須包覆於 `[kumo v001]` 與 `[kumo]` 之間。
- 不允許巢狀區塊或省略版本號的 `[kumo]` 開頭標籤；不支援的版本號將回報 `KM201`。
- 同檔案多個 `[kumo v001] ... [kumo]` 區塊各自在全新、隔離的 `Vm` 環境執行，變數與函式互不干擾。
- 各區塊以第一行有效敘述的縮排寬度作為基準縮排（`base_indent`）。

## 2. 型別與常數
- `Int(i64)` / `Float(f64)` / `Bool(bool)` / `Str(String)` / `List` / `Map` / `Function` / `TypeTag` / `Builtin` / `None`
- 字串常數須以 `'...'` 或 `"..."` 引號包裹，支援 `\n`、`\t`、`\r`、`\\`、`\'`、`\"`。
- 字串插值 `f'...'` / `f"..."` 支援 `{expr}` 內嵌任意合法運算式（`{{` 與 `}}` 為大括號跳脫）。
- 有序字典 `{ 'key': value }` 採用文字鍵值並保留插入順序。

## 3. 內建函式與型別標記
- `print(...)`：以空白分隔印出多個值並換行（立即刷新輸出）。
- `input(...)`：
  - `input()` / `input(text)`：讀取字串 `Str`。
  - `input(number)` / `input(int)` / `input(float)`：要求有效數字（互動模式輸錯提示重輸，非互動管線回報 `KM402`）。
  - `input(text, number)`：通用輸入；若內容可解析為合法數字則回傳 `Int`／`Float`，否則保留 `Str`。
- 容器與文字工具：`len`、`range`、`type`、`append`、`pop`、`keys`、`contains`、`trim`、`upper`、`lower`、`split`、`join`、`abs`、`min`、`max`
- 型別標記兼轉型：`text(x)`、`number(x)`、`int(x)`、`float(x)`、`bool(x)`

## 4. 控制流與函式
- `if ...:` / `elif ...:` / `else:`
- `while ...:` / `for var in iterable:`（支援 `List`、`Map` 鍵與 `Str` 字元迭代，以及 `break` / `continue`）
- `fn name(p1, p2):` 與 `return`（支援遞迴呼叫）

## 5. 錯誤碼分類
- `KM1xx`：詞法與區塊標籤／縮排錯誤
- `KM2xx`：語法、版本與 `f-string` 解析錯誤
- `KM3xx`：Bytecode 編譯錯誤
- `KM4xx`：執行期錯誤（未定義變數、型別錯誤、除以零、索引／鍵不存在等）
