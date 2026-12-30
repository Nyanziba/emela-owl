# Emela コンパイラ検査用コード集

Emela の構文・型・診断・実行結果を検査する375ファイルです。通常の例だけを試すことも、報告した問題を Issue 番号で選び、修正前後の結果を比較することもできます。実行には Emela 本体の CLI を使います。Linter の検査ルールは変更していません。

[追加の15件と対照例](ROUND2.md) · [最初の23件](ISSUES.md) · [実測結果と環境](RESULTS.md) · [全段階の結果](MATRIX.tsv) · [各入力の期待値](suite.tsv)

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

最初の行が成功しても、2行目は検証時の 0.30.0-dev で失敗します。3行目は同じコンパイラで通る対照例です。`--issue` は [suite.tsv](suite.tsv) の番号に一致するファイルを選びます。対照例は[最初の調査](ISSUES.md)と[追加調査](ROUND2.md)から選べます。

## 調べたい内容から選ぶ

| ディレクトリ | ファイル | 主な検査 |
|---|---:|---|
| [language](language) | 53 | 556個の `@test` で計算結果、分岐、評価順、文字列、コレクション、タスク、エラーの扱いを検証 |
| [diagnostics](diagnostics) | 70 | 字句、構文、名前解決、型、引数、トレイト、エフェクトの診断番号と発生数 |
| [controls](controls) | 134 | 条件を1か所変える、型を明示する、旧構文を整形するなどの対照例 |
| [regressions](regressions) | 118 | 不具合報告に対応する、修正を検出するための入力 |

すべての入力には [suite.tsv](suite.tsv) で仕様の節を付けています。仕様タグは93種類です。タグは検査の主題を示します。言語仕様の全規則や全組み合わせを網羅したという意味はありません。

- [符号付き整数](language/integers.emel)、[シフト量の境界](language/shifts.emel)、[符号なし整数](language/unsigned.emel)、[丸めと非数](language/numbers.emel) では、桁あふれ、負の商と余り、整数幅以上のシフト、NaN の順序を確認します。
- [Unicode](language/unicode.emel) では、結合文字、国旗、絵文字、改行を、書記素・コードポイント・UTF-8 のバイト数に分けて確認します。[Bytes](language/bytes.emel) には不正な UTF-8 と形式の合わない入力もあります。
- [関数](language/functions.emel)、[入れ子のパターン](language/patterns.emel)、[ループ](language/loops.emel)、[失敗の伝播](language/failures.emel)、[既定のトレイトメソッド](language/traits.emel) は複数の構文を組み合わせた実行例です。
- [ハンドラの解放順](language/release_trace.emel) では `init` で 1、2 と記録し、`release` で 2、1 と記録します。正常終了と途中の `fail` のどちらも最終状態が 1221 になるかを確認します。
- [State](language/state.emel) と [Tasks](language/tasks.emel) は版ごとの API 差を [State.run](language/state_029.emel) と [Task.Group](language/tasks_029.emel) で補っています。[ensure](language/ensure.emel)、[マークアップ](language/markup.emelx)、[エラー演算子](language/propagation.emel) は対応する実験フラグを個別に渡します。
- [評価順](language/evaluation_trace.emel) では関数、レコード更新、演算、コレクション処理など25通りの処理順を `State` に記録し、戻り値と一緒に確認します。
- [キューの終了](language/queue_state.emel)、[待機中の中断](language/queue_cancel.emel)、[セマフォの解放](language/semaphore_lifetime.emel)、[ジェネレータの再開](language/generator_resume.emel)と[途中終了](language/generator_limit.emel)は、時刻に依存しない条件で検査します。
- [JSON のキー欠落と null](language/dynamic_absence.emel)、[複数のデコードエラーの順序](language/dynamic_paths.emel)、[Unicode を含むエラー位置](language/json_scalar.emel)を分けて検証します。
- [Duration の表記](language/duration_detail.emel)、[Instant の境界](language/instants_limit.emel)、[暦の往復](language/calendar_roundtrip.emel)、[浮動小数点の丸め](language/float_round_near.emel)には、最小値・最大値付近や変換で桁が変わる値を含めました。

## CI と AI から使う

最初に、正常例と診断例だけを実行できます。

```sh
python3 verify.py --targets all --jobs 3 --json language/ diagnostics/ > smoke.json
```

既定の最適化を使うと、この組み合わせは検証した5コミットの dev・release で成功します。`--no-opt` では [配列内のレコード](language/phantom_array.emel) が native で [#1660](https://github.com/emela-lang/emela/issues/1660) と同じ C の型不一致になります。全件実行は既知の問題を含みます。既知の失敗も終了値に反映し、修正後に成功へ変わった段階が分かるようにしています。入力の組み合わせは `--list --json` で、各段階の判定は `--json` の `results` で取得できます。

| 終了値 | 意味 |
|---:|---|
| 0 | 選択した検査がすべて期待どおり |
| 1 | 診断の不足・過剰、テストの不成功、内部エラー、整形の変化などの不一致がある |
| 2 | 引数や台帳の不備、実行環境の問題、タイムアウトなどで検査を完了できない |

実行開始前に起きた設定エラーは標準エラー出力に表示します。`--timeout` はコマンド1回の上限秒数です。既定は60秒です。1ファイルずつ一時ディレクトリにコピーし、ターゲットごとに出力先を分けます。`fmt` もコピー上で実行し、提供したソースは変更しません。テストは実際にプログラムを実行します。外部から追加したファイルを隔離するサンドボックスではありません。

`--targets` は `js` が既定です。`wasm,native` のように列挙するか `all` を選べます。複数のパス片を渡すと、どれかを含む入力を選びます。`--section` はタグと完全一致した入力を選びます。バージョン外の入力は `excluded_by_version` に、前段階で止まった後続の検査数は `skipped` に記録します。`tests_passed` は成功を確認したテスト実行回数です。同じテストを3ターゲットで実行すれば3回と数えます。

### 前の結果から変わったものを調べる

```sh
python3 -B verify.py --targets all --jobs 3 --json > full.json || [ "$?" -eq 1 ] || exit 2
python3 -B tools/compare.py --column next-rel full.json --json
```

[比較ツール](tools/compare.py) は全件の JSON と [MATRIX.tsv](MATRIX.tsv) の1列を照合します。`next-rel` は開発版 `01960e2` の release です。検査したいビルドに合わせて[列を選べます](RESULTS.md)。コンパイラの最適化の影響は `verify.py --no-opt` で調べられます。このオプションを付けると、`build`・`run`・`test` に Emela の比較検査用オプション `--no-opt` を渡します。

- `new_failure` は新たな不一致、`changed_failure` は不一致の終了値や診断番号の変化です。どちらかがあれば比較ツールは終了値1を返します。既知の失敗がそのままなら終了値0です。
- `recovered` は期待どおりになった段階、`blocked` は前段で止まった段階、`unblocked` は再び実行できて成功した段階です。`accepted_change` は許容している別の診断への変化です。
- 入力が不足している場合や言語バージョンによる除外範囲が違う場合は終了値2です。比較単位はファイルと段階です。同じ終了値・診断番号でのメッセージの変化は比較しません。

### 組み合わせを生成する

[パターン](tools/patterns.py)、[予約語](tools/keywords.py)、[整形](tools/layouts.py) は `suite.tsv` の固定例とは別に入力を生成します。`--show` で個々のソースを取り出せます。詳しい条件と結果は [追加調査](ROUND2.md) にあります。

```sh
python3 -B tools/patterns.py --samples 1000 --pairs --jobs 3 --json > patterns.json
python3 -B tools/keywords.py --profile reserved --jobs 3 --json > keywords.json
python3 -B tools/layouts.py --group wrapping --show wide_pipe_4
```

## 期待値の読み方

[suite.tsv](suite.tsv) の `mode` と `expected` で判定を定義します。`-` はフラグや Issue 番号の指定なしを表します。すべての入力は最初に `check` を通します。

| mode | 判定方法 |
|---|---|
| `check` | `ok` は診断なし。診断番号の列は順不同で件数も一致させ、エラーの有無と終了値も照合。`E4405@4:12` は4行12列の診断を要求。`reject` は #1657・#1675 のように診断番号を一つに決められない例で、環境エラー以外のエラー診断と終了値1を要求 |
| `suggest` | E3110 の位置と、引数のないメソッド呼び出しに対する2通りの修正候補を検査。同じファイル名のコピーに1案ずつ反映し、それぞれ `check` を実行 |
| `test` | ターゲットごとに `test --reporter agent` を実行。所定の件数が成功し、失敗・除外ともに0件であること |
| `build` | コード生成が成功すること。生成物を実行する必要がない最小例に使用 |
| `defect` | 評価順の検査。終了値101に加えて、実行時の `defect: first map` が1回だけ出ること |
| `fmt` | 整形前は記載の診断を許容。2回整形し、各回の `check` が正常で、1回目と2回目がバイト単位で一致すること。`W1401\|E1406` はガードの移行期間に対応 |
| `missing-test` / `missing-run` | 子プロセス内の対象ツールのパスだけを存在しないものに指定。E9101 とターゲットに対応した環境変数の案内を照合 |

## 例の追加と再検査

手書きの入力を追加するときは台帳に1行追加します。未登録の入力、重複、存在しないファイルはエラーです。固定例のうち自動生成する205件は [生成スクリプト](tools/generate.py) で、Python の整数演算や手作業で区切った書記素から期待値を計算します。`--write` のときだけ生成対象の4ファイルと台帳を更新します。

```sh
python3 tools/generate.py
python3 -B -m unittest discover -s tools
python3 tools/check_labels.py /path/to/emela-source
python3 -B tools/matrix.py before.json after.json > comparison.tsv
```

[引数名の検査](tools/check_labels.py) は Emela 本体のチェックアウトを読み、同梱する仕様表と公開関数の引数名を比較します。表と宣言の両方でシグネチャを読み取れた関数が対象で、差異があれば終了値1です。[比較表の作成](tools/matrix.py) には全件を `--targets all --json` で実行した、別名のファイルを指定します。実行環境のエラー、段階の重複や欠落、台帳と一致しない入力を含む結果は比較表に採用しません。
