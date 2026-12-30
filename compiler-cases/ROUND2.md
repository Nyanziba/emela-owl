# 追加調査で報告した15件と検査用コード

2026-12-30 に Emela の構文・型・診断・整形・実行結果を調べ、既存の Issue と PR を照合して15件を報告しました。前回の227ファイルに、再現例56、対照例60、正常な実行例21、診断例11の計148ファイルを追加しました。コンパイラや Linter の本体に変更はありません。

[検査の入口](README.md) · [全ビルドの測定結果](RESULTS.md) · [段階ごとの比較](MATRIX.tsv) · [初回の23件](ISSUES.md)

開発版 `01960e2` の dev と release では、既定の最適化で15件それぞれに少なくとも1つの不一致がありました。安定版 0.29.3 の release でも12件が再現しました。残る #1673、#1674、#1678 の入力は開発版向けの構文や API を使うため、安定版では検査対象外です。

## まず差が分かる例を試す

```sh
python3 -B verify.py --targets all --issue 1678
python3 -B verify.py --targets all controls/interrupt_named.emel
python3 -B verify.py --targets all --issue 1666
python3 -B verify.py --targets all --no-opt --issue 1666
python3 -B verify.py --issue 1676 --json
```

開発版 `01960e2` の release では、上から順に終了値は `1, 0, 1, 0, 1` です。1 は差を検出したことを表します。検査対象を一覧する場合は `--list` を追加してください。対象の CLI は `--emela /path/to/emela` で選べます。

## 実行結果とコンパイラの停止

| Issue | 再現例と観測結果 | 比較する入力 |
|---|---|---|
| [#1678](https://github.com/emela-lang/emela/issues/1678) | [子タスクがキューに値を渡して失敗する例](regressions/interrupt_send.emel)で、JS だけが中断後の `send` を実行し、状態が0から4に変わる。`--no-opt` でも再現 | [引数を先に束縛](controls/interrupt_named.emel)すると全ターゲットで0のまま。[引数の副作用が消える例](regressions/pause_effect.emel)と[先に評価する例](controls/pause_before.emel)も収録 |
| [#1674](https://github.com/emela-lang/emela/issues/1674) | [`self` を捕まえる無名関数](regressions/wait_live.emel)の呼び出しで E4303 が出ない。[待機を許可した場合](regressions/wait_live_ok.emel)も JS・Wasm・native すべてで `defect: deadlock` | [直接呼ぶと E4303](controls/wait_live_direct.emel)。[待機可能な操作から直接呼ぶ例](controls/wait_pause.emel)は3を返す |
| [#1679](https://github.com/emela-lang/emela/issues/1679) | [必要な State がない例](regressions/demand_missing.emel)で `check` が停止。[文字列を返す例](regressions/demand_label.emel)は `check` を通って全ターゲットで実行に失敗。[末尾を整数に変更](regressions/demand_int.emel)すると要求も `State[List[Int]]` に変化 | [型引数を具体化](controls/demand_label_fixed.emel)するか[関数から直接呼ぶ](controls/demand_direct.emel)と成功。[具体型で State を省いた例](controls/demand_concrete_missing.emel)は E4301 |
| [#1665](https://github.com/emela-lang/emela/issues/1665) | [初期化中に `map` の後の `or_fail` に引数を書き忘れる](regressions/init_bad.emel)と、`with` で開く側の検査中に終了値101 | [ハンドラを開かない](controls/init_dead.emel)場合と [`map` を省く](controls/init_bare.emel)場合は E3101。[正しい引数を渡す例](controls/init_good.emel)は成功 |
| [#1666](https://github.com/emela-lang/emela/issues/1666) | [片側が `panic` の条件式から配列を取り出すループ](regressions/array_small.emel)で Wasm・native の最適化が停止 | [配列を先に取り出す](controls/array_outside.emel)と成功。元の例も `--no-opt` なら合計15 |
| [#1667](https://github.com/emela-lang/emela/issues/1667) | [`fail` を関数内で `escape`](regressions/catch_local.emel)すると、エラー型ではない `Int` を渡しても E3202 が出ない。release では JS が実行でき、Wasm・native は単相化で失敗 | [呼び出し側で捕捉](controls/catch_external.emel)すると E3202。[エラー型を渡す](controls/catch_ok.emel)と成功 |

型検査で拒否すべき例は `check` の結果を検査します。たとえば #1667 の実行段階まで確認する場合は、`emela test --target wasm regressions/catch_local.emel` を直接実行できます。#1674 の `wait_live_ok.emel` は待機を許す正しいソースなので、`verify.py` も各ターゲットで実行します。

## 型推論・宣言・警告

| Issue | 再現例と観測結果 | 比較する入力 |
|---|---|---|
| [#1675](https://github.com/emela-lang/emela/issues/1675) | ハンドラの[未定義名を含むシグネチャ](regressions/opsig_every.emel)や[矛盾する戻り値型](regressions/opsig_return.emel)、[impl 内の型パラメータ](regressions/implsig_type.emel)を無診断で受理 | [ハンドラの引数型の不一致](controls/opsig_param.emel)は E3001。[impl の戻り値型](controls/implsig_return.emel)は E1210 |
| [#1680](https://github.com/emela-lang/emela/issues/1680) | [`v! * v!`](regressions/late_float_mul.emel) や [`-v!`](regressions/late_i64_unary.emel) が、渡した `Float` や `Int64` より先に `Int` と判断される | [ラムダ引数を明示](controls/late_float_mul_typed.emel)すると `1.5625`。[比較演算](controls/late_float_eq.emel)は推論できる。台帳から `--experimental-option-error-operators` を渡す |
| [#1668](https://github.com/emela-lang/emela/issues/1668) | [`uses { R }` にのみ現れる型パラメータ](regressions/uses_only.emel)に W3002 と「型としても使用した」というエラー | [関数型の引数に書く例](controls/uses_parameter.emel)、[どこにも使わない正当な W3002](controls/uses_unreferenced.emel) |
| [#1669](https://github.com/emela-lang/emela/issues/1669) | [`self.one()`](regressions/self_op.emel) や [`fn two by self.one`](regressions/self_by.emel) が E3106 | [同じ `self` を `use` 型の引数に渡す](controls/self_arg.emel)と呼び出せる |
| [#1670](https://github.com/emela-lang/emela/issues/1670) | [未定義のコンストラクタ](regressions/unknown_arm.emel)に E2101 が出ると、後続の正しい腕まで W3101 になる | [正しい名前](controls/unknown_good.emel)は警告なし。[先頭が `_`](controls/unreachable_valid.emel)なら W3101 が2つ必要 |
| [#1681](https://github.com/emela-lang/emela/issues/1681) | [関数引数に隠れたエラー集合](regressions/err_opaque_dup.emel)や[明示した集合変数](regressions/err_combo_dup.emel)がある `escape` でも、同じコンストラクタの腕に W3101 が出る | [集合が具体的な場合](controls/err_explicit_dup.emel)や[`_` より下の腕](controls/err_opaque_wild.emel)では W3101 が必要 |

#1668 は `uses` の位置を正しく認識すること、#1669 は `[effect.handler]` にある `self` の説明から操作を呼べることを期待しています。仕様側で制限や専用診断が定まった場合は台帳を見直してください。#1675 は専用の診断番号が定まっていないため、番号付きのエラーで拒否することを要求しています。

## 診断の表示・修正候補・整形

| Issue | 再現例と観測結果 | 比較する入力 |
|---|---|---|
| [#1673](https://github.com/emela-lang/emela/issues/1673) | [日本語のコメント](regressions/column_long.emel)が先にあると E4405 の表示中に停止。[1文字の例](regressions/column_short.emel)では4行12列が4行10列にずれる | [ASCII のコメント](controls/column_ascii.emel)では正しい。E3005 の位置もあわせて照合 |
| [#1676](https://github.com/emela-lang/emela/issues/1676) | [同名の関数とトレイト](regressions/qualify_bad.emel)で E3110 の修正候補 `QualifyBad.show(meter)` を適用すると E2101 | [`show(meter)`](controls/qualify_short.emel) と [`Show.show(meter)`](controls/qualify_explicit.emel) は通る。`suggest` は元のファイル名のまま2案を別々に再検査 |
| [#1671](https://github.com/emela-lang/emela/issues/1671) | [長いパイプライン](regressions/wrap_pipeline.emel)、[ガード末尾のコメント](regressions/wrap_guard.emel)、[引数内の with](regressions/wrap_with_named.emel) では `fmt` を2回かけると出力が変わる | [短くした例](controls/wrap_pipeline_short.emel)、[コメントを前に移した例](controls/wrap_with_before.emel)は1回で安定 |

## 重複を確認したもの

- 効果の型引数だけを手掛かりにした[トレイト制約](regressions/row_pure.emel)と[エラー型](regressions/row_fail.emel)の検査漏れは [#1488](https://github.com/emela-lang/emela/issues/1488) と同じ問題と判断し、台帳に既存番号を記録しました。前者は E3302、後者は E3202 を期待します。#1667 は効果を一切使わない入力です。
- [ハンドラの実装が既知のときの中断](regressions/interrupt_known.emel)は [#1396](https://github.com/emela-lang/emela/issues/1396) と一致し、`--no-opt` で成功します。[初期値0での State の型推論](regressions/number_state_early.emel)は [#1405](https://github.com/emela-lang/emela/issues/1405) と一致しました。
- 0.29.3 の Wasm での[浮動小数点の剰余の符号](controls/float_zero.emel)と、JS での [NaN を含むレコードの等価性](controls/float_record_eq.emel)は [#1171](https://github.com/emela-lang/emela/issues/1171) と [#1388](https://github.com/emela-lang/emela/issues/1388) に対応します。開発版での修正を確認できるように対照例として残しました。

## 自動生成した入力の再現

3つのツールは `--emela`、`--jobs`、`--json`、`--show` に対応します。`--show` は対象のソースを標準出力に書き、コンパイラを実行しません。`--json` の `results` は不一致と環境エラーだけです。終了値は `verify.py` と同じく、一致が0、不一致が1、実行環境や設定の問題が2です。

```sh
python3 -B tools/patterns.py --pairs --samples 1000 --jobs 3 --json > patterns.json
python3 -B tools/patterns.py --pairs --samples 1000 --show product_50
python3 -B tools/keywords.py --profile reserved --jobs 3 --json > keywords.json
python3 -B tools/keywords.py --show alias_uses
python3 -B tools/layouts.py --jobs 2 --json > layouts.json
python3 -B tools/layouts.py --show guard_or_5_line
```

| release 版 | 予約語の指定 | パターン一致 | 予約語・識別子一致 | 整形安定 | 構文上の除外 | 整形不一致 |
|---|---|---:|---:|---:|---:|---:|
| 0.29.3 `6368ef0` | `--profile 0.29` | 10,852 | 1,008 | 1,045 | 496 | 30 |
| 0.30.0-dev `68d9b05` | `--profile pre-1663` | 10,852 | 1,008 | 1,083 | 458 | 30 |
| 0.30.0-dev `01960e2` | `--profile reserved` | 10,852 | 1,008 | 1,083 | 458 | 30 |

- [パターン検査](tools/patterns.py)は真偽値、定数、Option、列挙、タプル、レコード、リスト、エラー、入れ子の列挙、Option の直積の10種類を使います。各パターンに合う値の集合を Python で計算し、未網羅の診断と到達不能な腕の行を照合します。リストは空・1要素・2要素以上に分け、先頭2個までを調べる入力に限定しています。ガードは成立しない場合も考慮します。`--pairs` は各種類で用意したパターンを順序付きで2個並べる全2,582組を含めます。重複を除くので件数は単純な足し算にはなりません。再現には生成時と同じ `--samples` と `--pairs` を指定してください。
- [予約語検査](tools/keywords.py)は小文字の予約語、将来の予約語、文脈で意味が変わる語、通常の識別子など63語を16か所に置きます。構文としての拒否、`self` の誤用の E2108、移行中の W1001、無診断を区別します。`@key` の文字列はどの語も通る対照例です。`--profile` は比較したコミットの扱いを選ぶためのもので、将来の仕様変更は自動で取り込みません。
- [整形検査](tools/layouts.py)はコメントの挿入位置や行の長さを変えます。1回目の整形で構文エラーになり、入力が変更されなかったものは `excluded` に分けました。30件の差は、[旧ラムダの変換](https://github.com/emela-lang/emela/issues/1653)4件、[enum の文書コメント](https://github.com/emela-lang/emela/issues/1652)2件、[#1671](https://github.com/emela-lang/emela/issues/1671) の24件です。最後の24件はパイプライン16、ガード7、`with` 1です。ここではコメントと再整形の安定性を調べており、生成した整形例すべての型や実行結果を保証するものではありません。
