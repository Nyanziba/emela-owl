# 検証記録

以下は0.2.0 時点の記録です。各版の結果は [0.5.0](VERIFICATION-0.5.md)、[0.4.0](VERIFICATION-0.4.md)、[0.3.0](VERIFICATION-0.3.md) を参照してください。

emela-lint 0.2.0 を 2026-12-30 に macOS 26.6.2 arm64、Rust 1.95.0、Node.js 24.19.0 で確認した。リリース用の CLI は macOS arm64 で動かした。他の OS と CPU では未検証。

## 0.2.0 で増やした検査

[検査用コード集](../cases/README.md)では 12 ルールを検証した。型検査を通る見本で通常の構文を数え、不正な入力だけに現れる `AS_KW`、`RESERVED_KW`、`ERROR_TOKEN`、`ERROR` の 4 種類は別に検証した。先読み用の `EOF` と列挙の終端 `__LAST` を除く。構文木の要素の種類ごとの集計で、全ての構文の組み合わせや検出精度を表す数値ではない。

| Emela | 通常のノード | 通常のトークン | 不正入力を個別に検査 | 要指摘 | 公式のテストに成功 |
|---|---:|---:|---:|---:|---:|
| [0.29.3](../cases/v029/SYNTAX.md) | 104 / 104 | 73 / 73 | 27 / 27 | 51 / 51 | 41 / 41 |
| [0.30.0-dev](../cases/next/SYNTAX.md) | 115 / 115 | 85 / 85 | 30 / 30 | 54 / 54 | 44 / 44 |

両版で共通の 49 件と各版の固有例について、行・ルール ID・重複数まで一致した。反例の 44 個の指定を含む `common/near_miss` では独自の指摘がなく、EL103 で比較を見送った関数もなかった。公式の `fmt --check` と `check` は正常例、要指摘例、反例、旧構文で成功し、不正入力は全て指定したエラーを含んでいた。公式警告は旧構文の W4401 と失敗しない式を捕捉する反例の W3201 のみだった。

[検証が動かない例](../cases/common/findings/test/incomplete.emel)を含む `common/findings` は公式のテスト 23 件が全て成功する。EL105 は関数を呼び忘れた位置を示す。EL106 は全ての腕が同じ単純な値を返す `match` で先頭 2 件の結果の位置を示す。どちらも要確認とし、既定の失敗条件は維持した。

### 開発版の最適化で停止する入力

[静的検査だけを行う回帰テスト](../tests/rules.rs) の `a_failing_match_subject_can_bypass_all_assertions` は次のソースを使う。

```emela
error Missing

fn open() -> Int fails Missing { fail Missing }

@test
fn failure_in_the_subject() {
  {
    open() match {
      0 -> assert 2 < 3
      _ -> assert 4 < 5
    }
  } escape { _ -> () }
}
```

この例を `never.emel` として検証した。両版の `emela check` は終了 0、独立 CLI は EL006 を指摘して終了 1。`emela test` は 0.29.3 では成功し、固定した開発版 7054525 の検証用ビルドでは最適化後の型検証で `literal pattern: expected Never, found Int` と表示して終了 101 になった。コンパイラ本体には変更を加えていない。[両版で実行する例](../cases/common/findings/src/recovery.emel)では `Some(open())` を対象にし、失敗で腕の検証を飛ばす条件を保った。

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
| [0.29.3+6368ef0](https://github.com/emela-lang/emela/commit/6368ef09328cc3ebc7cb4a86939706775e00f9fc) | 43 / 48 | 265 | 0 | 16 | 31 関数 |
| [0.30.0-dev+7054525](https://github.com/emela-lang/emela/commit/705452537322d06b99d1714b9aeb0614c0b1860a) | 37 / 48 | 229 | 0 | 16 | 16 関数 |

対象は手元の上流サンプル 10 件（ab777152）、emath 4 件、emela-ai 3 件、emela-vision 3 件、emela-x 20 件、emela-cabi、emela-data、emela-factor-graph、emela-gpu-kernels、emela-pointcloud、emela-pointcloud-io、emela-selfhost、emela-web。手元のチェックアウトのスナップショットで、プロジェクト間に共通コードもある。精度や発生率を推定する標本ではない。

ディレクトリごとに同じコミットからビルドした公式の `emela check` で成否とエラー ID 別の件数を照合した。どちらの版でも全 48 件が一致した。検査でエラーになった場合は終了 2 になる。独自の警告は出していない。

- 33 件が両方で検査できた。0.29.3 だけで検査できた 10 件には以前の `resume` やレイヤーの構文を使うコードなどが含まれる。
- 上流の clock、http、notes、tasks は開発版で検査できた。開発版の上流サンプルは全 10 件が完了した。
- 少なくとも一方の版で検査できたものは 47 件。両方で検査未完了の emela-selfhost は `asm` ターゲットの E2302 などがある。
- 各プロジェクトで既定と `--review` を実行した。要確認を除いた診断は両モードで同じだった。16 件は全て EL103 で、2 つのビルドで場所とメッセージが一致した。

### 実例から変えた点

- 以前は `match`、ラムダ、パイプなどを含む関数を比較できず、開発版で 1,119 関数を見送っていた。解決したコンストラクタ、パターンの束縛とガード、ラムダが参照する変数、仮引数の位置、型とエラー集合・効果集合を比較し、初版で見送りが 211 関数になった。0.2.0 ではレコード更新、局所関数、`loop`、パターンを引数に取るラムダ、オプションと失敗の変換を比較できるようにした。0.29.3 では 244 から 31 関数、開発版では 211 から 16 関数になった。実例には時刻のパースに使われる `digits` や `milliseconds` の重複があった。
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

各版の debug と release で同じ 44 件を実行した。単一ファイル、標準入力、Pome、テスト、依存、ライブラリ、実験機能、エラー、非 ASCII 文字と CRLF を含む位置、出力順、無視・表示制限と終了値を含む。依存のキャッシュがない場合のエラーと、ソース・ロックファイルの内容が変わらないことも確認した。

- 同形の関数 10,000 件を与え、最初の実装を参照する 9,999 件を数えた。`--limit 1` でも 9,998 件の省略と総数が残る。入れ子の `if` は debug で 200 段、release で 1,000 段を検査した。追加で 1,000 重の括弧と 1,000 項を加える式も release で処理できた。任意の深さを保証するものではない。
- Python の jsonschema 4.26.0 で [Draft 2020-12 のスキーマ](https://github.com/Nyanziba/emela-lint/blob/c9552a8023e6ece45178e0d8572a1b7e63814506/docs/report.schema.json)を検証した。実プロジェクトの 192 文書（2 版 × 48 件 × 2 モード）と、ルール一覧、検査例、異常系、選択・除外・件数制限など 127 文書の計 319 文書が適合した。
- `summary.total` と表示数・省略数の整合、`complete`・`summary.blocking` と終了値の整合を確認した。作業ディレクトリを変えて同じ Pome を検査した統合テストでは JSON がバイト単位で一致した。
