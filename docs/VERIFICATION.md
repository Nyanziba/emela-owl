# 検証記録

2026-12-30、macOS 26.6.2 arm64、Rust 1.95.0、Node.js 24.19.0 で確認した。リリース用の CLI は macOS arm64 で動かした。他の OS と CPU では未検証。

## 1. テストが通っても見逃す例

[修正前](../examples/before) と [修正後](../examples/after) は、同じ公開関数と 4 つのテスト名を使う小さな買い物の例。1 点 120、通常送料 30、速達送料 60、割引は注文ごとに 10。数量 0 以下は `InvalidCount` で拒否する。期待値はこの仕様から計算した。

```sh
./dist/emela-lint --review examples/before
./dist/emela-lint --deny-review examples/after
emela check examples/before
emela test examples/before
emela test examples/after
```

両方の Emela で、修正前後とも `check` が成功し、`test` は 4 件成功した。開発版の公式 `emela lint` は両方とも終了 0。独立 CLI は両ビルドとも修正前に警告 6 件・要確認 4 件、修正後に指摘 0 件だった。`tests/examples.rs` で 10 ID が各 1 件あることと、修正後に重複比較の見送りもないことを検証している。

- `standard_order` は誤った比較の結果を返すだけだった。EL004 が比較式を指す。
- `express_order` は常に成功し、`discount_applies_once` は空だった。EL002 と EL003 が検証不足を示す。
- `rejects_zero` は料金計算が失敗すると検証が完了しないまま成功した。EL006 が失敗を捨てる箇所と検証の両方を指す。
- 残りは [料金計算の実装](../examples/before/src/lib.emel)にある。仮実装の呼び出し、どちらも同じ金額を返す分岐、入力エラーの破棄、同じ料金計算、転送だけの関数。

修正後のテストが誤りを検出できるか確かめるため、[修正後の実装](../examples/after/src/lib.emel)のコピーに 1 回 1 か所だけ変更を入れた。どちらの Emela でも次のテストが失敗し、`emela test` はそれぞれ終了 1 になった。

| 入れた変更 | 失敗したテスト |
|---|---|
| 速達送料を 60 から 30 へ | `express_order` |
| 注文ごとの値引きを個数倍へ | `discount_applies_once` |
| 数量の検証を `<= 0` から `< 0` へ | `rejects_zero` |
| 単価を 120 から 121 へ | `standard_order`、`express_order`、`discount_applies_once` |

動作を壊したときにテストが失敗することは、検査を運用する人が別途確かめる。Linter はテストを実行しない。

## 2. 本体との整合と実プロジェクト

[設計とレビュー](REVIEW.md)で選んだ開発版に加え、既存の Pome で使える 0.29.3 版を用意した。2 版の構文、型検査、ライブラリの違いを混ぜないようにビルド時に選択する。実行中に他の版へ切り替わることはない。

| 組み込んだ Emela | 検査完了 | 完了分のファイル数 | 既定の警告 | 要確認 | EL103 の比較見送り |
|---|---:|---:|---:|---:|---:|
| [0.29.3+6368ef0](https://github.com/emela-lang/emela/commit/6368ef09328cc3ebc7cb4a86939706775e00f9fc) | 43 / 48 | 265 | 0 | 16 | 244 関数 |
| [0.30.0-dev+7054525](https://github.com/emela-lang/emela/commit/705452537322d06b99d1714b9aeb0614c0b1860a) | 37 / 48 | 229 | 0 | 16 | 211 関数 |

対象は手元の上流サンプル 10 件（ab777152）、emath 4 件、emela-ai 3 件、emela-vision 3 件、emela-x 20 件、emela-cabi、emela-data、emela-factor-graph、emela-gpu-kernels、emela-pointcloud、emela-pointcloud-io、emela-selfhost、emela-web。手元のチェックアウトのスナップショットで、プロジェクト間に共通コードもある。精度や発生率を推定する標本ではない。

ディレクトリごとに同じコミットからビルドした公式の `emela check` で成否とエラー ID 別の件数を照合した。どちらの版でも全 48 件が一致した。検査でエラーになった場合は終了 2 になる。独自の警告は出していない。

- 33 件が両方で検査できた。0.29.3 だけで検査できた 10 件には以前の `resume` やレイヤーの構文を使うコードなどが含まれる。
- 上流の clock、http、notes、tasks は開発版で検査できた。開発版の上流サンプルは全 10 件が完了した。
- 少なくとも一方の版で検査できたものは 47 件。両方で検査未完了の emela-selfhost は `asm` ターゲットの E2302 などがある。
- 各プロジェクトで既定と `--review` を実行した。要確認を除いた診断は両モードで同じだった。16 件は全て EL103 で、2 つのビルドで場所とメッセージが一致した。

### 実例から変えた点

- 以前は `match`、ラムダ、パイプなどを含む関数を比較できず、開発版で 1,119 関数を見送っていた。解決したコンストラクタ、パターンの束縛とガード、ラムダが参照する変数、仮引数の位置、型とエラー集合・効果集合を比較し、見送りが 211 関数になった。実例には時刻のパースに使われる `digits` や `milliseconds` の重複があった。
- テスト用の乱数生成ヘルパーや、テストが独自に期待値を求める変換も一致した。テストモジュールと一致した場合は期待値の独立性を保つようヒントを変えた。一致だけを根拠に共通化しない。
- 通常のレビュー出力でこれらの候補を CI 失敗にしない方針を維持した。比較対象外の構文は [README の限界](../README.md#限界と設計資料)に記載した。

## 3. 自動テストと出力

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --release --locked
cargo clippy --locked --no-default-features --features emela-0-29 --all-targets -- -D warnings
cargo test --locked --no-default-features --features emela-0-29
cargo test --release --locked --no-default-features --features emela-0-29
```

各版の debug と release で同じ 34 件を実行した。単一ファイル、標準入力、Pome、テスト、依存、ライブラリ、実験機能、エラー、非 ASCII 文字と CRLF を含む位置、出力順、無視・表示制限と終了値を含む。依存のキャッシュがない場合のエラーと、ソース・ロックファイルの内容が変わらないことも確認した。

- 同形の関数 10,000 件を与え、最初の実装を参照する 9,999 件を数えた。`--limit 1` でも 9,998 件の省略と総数が残る。入れ子の `if` は debug で 200 段、release で 1,000 段を検査した。追加で 1,000 重の括弧と 1,000 項を加える式も release で処理できた。任意の深さを保証するものではない。
- Python の jsonschema 4.26.0 で [Draft 2020-12 のスキーマ](report.schema.json)を検証した。2 ビルド ×（実プロジェクト 48 件 × 2 モード ＋ 一覧、サンプル、異常系など 11 件）で計 214 文書が適合した。
- `summary.total` と表示数・省略数の整合、`complete`・`summary.blocking` と終了値の整合を確認した。作業ディレクトリを変えて同じ Pome を検査した統合テストでは JSON がバイト単位で一致した。
