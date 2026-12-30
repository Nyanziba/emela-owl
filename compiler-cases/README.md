# Emela コンパイラ検査用コード集

最初の不具合は、`fail` だけの関数の結果を整数リテラルで `match` すると、型検査を通ったあとでコンパイラが停止する [#1634](https://github.com/emela-lang/emela/issues/1634) です。[元のテスト](regressions/subject.emel)、[`@test` を使わない例](regressions/direct.emel)、[先に失敗を処理する例](controls/subject_recovered.emel)、[正常経路もある例](controls/subject_conditional.emel) を別ファイルにしました。

[Issue と再現例](ISSUES.md) · [実測結果と環境](RESULTS.md) · [全段階の結果](MATRIX.tsv) · [各入力の期待値](suite.tsv)

## まず試す

このディレクトリで Python 3.9 以降と Emela CLI を使います。Python の外部パッケージ、Pome プロジェクト、リンターのビルドは不要です。各ファイルは独立したモジュールです。1つのプロジェクトにまとめると、同名の関数や `main` が衝突します。

```sh
python3 verify.py --list --issue 1634
python3 verify.py --targets js language/ diagnostics/
python3 verify.py --targets all --issue 1634
python3 verify.py --targets all --section fn.loop
```

既定の JS には Node.js または Bun、Wasm には Wasmtime、native には C コンパイラが必要です。[検証したバージョンとビルド手順](RESULTS.md) を参照してください。CLI が PATH にない環境では `--emela /path/to/emela` を指定します。Emela のバージョンを変えるときはビルド済みの CLI を切り替えます。

1件を直接調べるときは、同じファイルで `check` と `test` を順に実行します。

```sh
emela check regressions/subject.emel
emela test --target wasm regressions/subject.emel
emela test --target wasm controls/subject_recovered.emel
```

最初の行が成功しても、2行目は検証時の 0.30.0-dev で失敗します。3行目は同じコンパイラで通る対照例です。`--issue` は [suite.tsv](suite.tsv) の番号に一致するファイルを選びます。関連する対照例は [ISSUES.md](ISSUES.md) から選べます。

## 調べたい内容から選ぶ

| ディレクトリ | ファイル | 主な検査 |
|---|---:|---|
| [language](language) | 32 | 279個の `@test` で、計算結果、分岐、評価順、文字列、コレクション、タスク、エラーの扱いを検証 |
| [diagnostics](diagnostics) | 59 | 字句、構文、名前解決、型、引数、トレイト、エフェクトの診断番号と発生数 |
| [controls](controls) | 74 | 条件を1か所変える、型を明示する、旧構文を整形するなどの対照例 |
| [regressions](regressions) | 62 | 不具合報告に対応する、修正を検出するための入力 |

すべての入力には [suite.tsv](suite.tsv) で仕様の節を付けています。仕様タグは81種類です。タグは検査の主題を示します。言語仕様の全規則や全組み合わせを網羅したという意味はありません。

- [符号付き整数](language/integers.emel)、[シフト量の境界](language/shifts.emel)、[符号なし整数](language/unsigned.emel)、[丸めと非数](language/numbers.emel) では、桁あふれ、負の商と余り、整数幅以上のシフト、NaN の順序を確認します。
- [Unicode](language/unicode.emel) では、結合文字、国旗、絵文字、改行を、書記素・コードポイント・UTF-8 のバイト数に分けて確認します。[Bytes](language/bytes.emel) には不正な UTF-8 と形式の合わない入力もあります。
- [関数](language/functions.emel)、[入れ子のパターン](language/patterns.emel)、[ループ](language/loops.emel)、[失敗の伝播](language/failures.emel)、[既定のトレイトメソッド](language/traits.emel) は複数の構文を組み合わせた実行例です。
- [ハンドラの解放順](language/release_trace.emel) では `init` で 1、2 と記録し、`release` で 2、1 と記録します。正常終了と途中の `fail` のどちらも最終状態が 1221 になるかを確認します。
- [State](language/state.emel) と [Tasks](language/tasks.emel) は版ごとの API 差を [State.run](language/state_029.emel) と [Task.Group](language/tasks_029.emel) で補っています。[ensure](language/ensure.emel)、[マークアップ](language/markup.emelx)、[エラー演算子](language/propagation.emel) は対応する実験フラグを個別に渡します。

## CI と AI から使う

```sh
python3 verify.py --targets all --jobs 3 --json language/ diagnostics/ > smoke.json
python3 verify.py --targets all --jobs 3 --json > full.json
```

通常の実行例と診断例の検査は3コミットの両ビルドで成功することを期待します。全件実行は既知の問題を含みます。既知の失敗も終了値に反映し、修正後に成功へ変わった段階が分かるようにしています。入力の組み合わせは `--list --json` で、各段階の判定は `--json` の `results` で取得できます。

| 終了値 | 意味 |
|---:|---|
| 0 | 選択した検査がすべて期待どおり |
| 1 | 診断の不足・過剰、テストの不成功、内部エラー、整形の変化などの不一致がある |
| 2 | 引数や台帳の不備、実行環境の問題、タイムアウトなどで検査を完了できない |

実行開始前に起きた設定エラーは標準エラー出力に表示します。`--timeout` はコマンド1回の上限秒数です。既定は60秒です。1ファイルずつ一時ディレクトリにコピーし、ターゲットごとに出力先を分けます。`fmt` もコピー上で実行し、提供したソースは変更しません。テストは実際にプログラムを実行します。外部から追加したファイルを隔離するサンドボックスではありません。

`--targets` は `js` が既定です。`wasm,native` のように列挙するか `all` を選べます。複数のパス片を渡すと、どれかを含む入力を選びます。`--section` はタグと完全一致した入力を選びます。バージョン外の入力は `excluded_by_version` に、前段階で止まった後続の検査数は `skipped` に記録します。`tests_passed` は成功を確認したテスト実行回数です。同じテストを3ターゲットで実行すれば3回と数えます。

## 期待値の読み方

[suite.tsv](suite.tsv) の `mode` と `expected` で判定を定義します。`-` はフラグや Issue 番号の指定なしを表します。すべての入力は最初に `check` を通します。

| mode | 判定方法 |
|---|---|
| `check` | `ok` は診断なし。診断番号の列は順不同で件数も一致させ、エラーの有無と終了値も照合。`reject` は #1657 の2例だけで、重複宣言または未定義名で拒否する診断を想定 |
| `test` | ターゲットごとに `test --reporter agent` を実行。所定の件数が成功し、失敗・除外ともに0件であること |
| `build` | コード生成が成功すること。生成物を実行する必要がない最小例に使用 |
| `defect` | 評価順の検査。終了値101に加えて、実行時の `defect: first map` が1回だけ出ること |
| `fmt` | 整形前は記載の診断を許容。2回整形し、各回の `check` が正常で、1回目と2回目がバイト単位で一致すること。`W1401\|E1406` はガードの移行期間に対応 |
| `missing-test` / `missing-run` | 子プロセス内の対象ツールのパスだけを存在しないものに指定。E9101 とターゲットに対応した環境変数の案内を照合 |

## 例の追加と再検査

手書きの入力を追加するときは台帳に1行追加します。未登録の入力、重複、存在しないファイルはエラーです。自動生成する205件は [生成スクリプト](tools/generate.py) で、Python の整数演算や手作業で区切った書記素から期待値を計算します。`--write` のときだけ生成対象の4ファイルと台帳を更新します。

```sh
python3 tools/generate.py
python3 -B -m unittest discover -s tools
python3 tools/check_labels.py /path/to/emela-source
python3 -B tools/matrix.py before.json after.json > comparison.tsv
```

[引数名の検査](tools/check_labels.py) は Emela 本体のチェックアウトを読み、同梱する仕様表と公開関数の引数名を比較します。表と宣言の両方でシグネチャを読み取れた関数が対象で、差異があれば終了値1です。[比較表の作成](tools/matrix.py) には全件を `--targets all --json` で実行した、別名のファイルを指定します。実行環境のエラー、段階の重複や欠落、台帳と一致しない入力を含む結果は比較表に採用しません。
