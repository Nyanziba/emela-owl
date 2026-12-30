# 4 言語の検査機で小さな例を試す

2026-12-30 に macOS arm64 で実行した。ここで確認するのは、検出時に一つの診断からどこまで読み取れるかと、呼び出し元が受け取る終了値。各ツールで選択した規則、入力、バージョンが異なるので、検出数を精度の比較には使わない。[選定と根拠](DESIGN.md)に各ツールの公式資料を載せた。

## Rust

Clippy 0.1.95（rustc 1.95.0）の `clippy-driver` に、次のソースを標準入力で渡した。オプションは `--crate-type=lib --edition=2024 --emit=metadata -Wclippy::assertions_on_constants -Wclippy::todo -Wclippy::if_same_then_else -`。

```rust
pub fn inspect(on: bool) -> i32 {
    assert!(true);
    if on { 4 } else { 4 }
}
pub fn missing() -> i32 { todo!() }
```

常に真になる検証、同じ分岐、仮実装の 3 件を警告し、終了値は 0 だった。分岐の警告では両側に位置が付く。定数の検証に対するヒントは削除を促すものだった。AI にテストを生成させる場面では、検証の意図を保つために「実測結果と独立した期待値を用意する」と伝えたい。

## Python

Ruff 0.17.8 に `ruff check --isolated --no-cache --select F631,S110 --output-format concise -` を指定した。

```python
def example(x):
    assert (x > 0, "positive")
    try:
        run()
    except Exception:
        pass
```

2 行目の 5 列目に F631、5 行目の 5 列目に S110 が出て、終了値は 1 だった。検証が常に通ることと、例外を見過ごす可能性は違う。Emela では後者に相当する形が仕様でも許されているため、任意で読めるようにする。

## C と C++

両方にこのコードを渡した。C では GCC 16.2.0 に `gcc-16 -x c -fsyntax-only -Wduplicated-branches -`、C++ では LLVM 22.1.7 に `clang-tidy --quiet --config={} --checks=-*,bugprone-branch-clone example.cpp -- -std=c++17` を指定した。

```c
int branch(int ok) {
    if (ok) { return 4; } else { return 4; }
}
```

GCC は 2 行目の条件に警告を出した。clang-tidy は `if` に警告を出し、`else` の位置を補足した。終了値はいずれも 0 だった。分岐の片方だけを読んだ AI が、もう一方の仕様を確かめず同じ値を残すのを防ぐには、比較相手を直接たどれるとよい。

## 重複と委譲をどう絞るか

[PMD CPD の C++ 向け設定](https://docs.pmd-code.org/latest/pmd_userdocs_cpd.html)では、重複とするトークン数の下限と識別子名を無視する設定を別々に指定できる。[Clippy の redundant_closure](https://clippy.rust-lang.org/stable/index.html#redundant_closure) には型の調整を伴う転送などの除外がある。Emela では、別名の変数を対応させるときも、どの引数を使ったか、何を呼んだか、どの型かを保存する。値の入れ替え、外部向けの窓口、エラー処理にはそれぞれ役割がある。

## Emela で誤検知になりやすい例

Emela 0.30.0-dev+00d9b51 で空の `Pome.toml` を用意し、次の例をそれぞれ独立に `emela test --reporter agent` で実行した。比較対象のプログラムはこの調査用に用意したもの。Linter 自身はテストも本体も実行しない。

| `@test` の内容 | 実行結果 | 根拠 |
|---|---|---|
| `1 == 2` | 成功 | False が正常に返った |
| `assert 1 == 2` | 失敗 | 左辺 1 と右辺 2 が一致しない |
| `validate()`。呼び出し先は `assert False` | 失敗 | ヘルパー内の検証が失敗した |
| `v = 0.0 / 0.0` の後で `assert v == v` | 失敗 | 両辺の値は NaN。Float の自己比較は常に真とは限らない |
| `send() escape { _ -> () }`。send は Offline で失敗する | 成功 | 意図的に失敗を無視しても同じ形になる |
| ローカル関数 `fn todo() { 1 }` を定義し `assert todo() == 1` | 成功 | 呼び出し先が Prelude の仮実装ではない |

## 機械可読出力の確認

同じツールで行中に日本語を含む入力も渡した。Clippy の `--error-format=json` は片方の分岐を主位置、もう片方を補足として返し、0 始まりの開始バイト 51 と 1 始まりの列 48 を別々に返した。Ruff の `--output-format json` はルール ID、開始と終了の行・列、修正の有無を返した。GCC 16.2.0 は `-fdiagnostics-format=json` を受け付けず、`-fdiagnostics-format=sarif-stderr` で SARIF 2.1.0 にルール ID と位置を出力した。clang-tidy の `--export-fixes` では YAML の主診断と補足にファイル内のオフセットが入った。Emela の診断は、一方を見てもう一方を推測しなくて済むよう、位置の単位と関連箇所の役割を明記する。
