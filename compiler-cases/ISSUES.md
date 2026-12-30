# 初回調査の Issue と再現例

2026-12-30 に [emela-lang/emela](https://github.com/emela-lang/emela) へ最初の23件を報告しました。[追加調査の15件](ROUND2.md)と合わせて新規報告は38件です。各行のリンクは、報告した現象を切り分ける入力です。1つの Issue に複数の入力がある場合、`python3 verify.py --list --issue 1634` のように番号で一覧を取得できます。`--list` を `--targets all` に替えるとその場で実行します。

## 実行結果が変わる

| Issue | 確認したこと | 対照例 |
|---|---|---|
| [#1655](https://github.com/emela-lang/emela/issues/1655) | [先に束縛した `List.all`](regressions/eager_and.emel) の失敗が短絡評価で消える。[状態の更新](regressions/eager_side.emel) も3回のはずが0回になる | [先に検査結果を条件にする](controls/eager_branch.emel)と失敗を伝播。[右辺に直接置く](controls/lazy_and.emel)と評価の省略が正しい |
| [#1636](https://github.com/emela-lang/emela/issues/1636) | 2段の `List.map` で、[2段目の自作 Eq](regressions/eq_order.emel) が1段目の失敗より先に実行される | [明示的な `Eq.eq`](controls/eq_explicit.emel) と [中間結果の観測](controls/eq_barrier.emel) では `first map` が先に出る |
| [#1657](https://github.com/emela-lang/emela/issues/1657) | [2つ目の `release`](regressions/double_release.emel) や [2つ目の `init`](regressions/double_init_unresolved.emel) が無視され、未定義名も見逃す | [同じ参照を唯一の `release` に書く](controls/single_release_unresolved.emel)と E2101。[初期化と解放の順序](language/release_trace.emel)も確認 |

## コンパイラの停止・コード生成

| Issue | 確認したこと | 対照例 |
|---|---|---|
| [#1634](https://github.com/emela-lang/emela/issues/1634) | [`fail` だけの関数の結果をリテラルで照合](regressions/subject.emel)すると Core IR の検査で `expected Never, found Int`。[通常の `main`](regressions/direct.emel) でも発生 | [`match` の前に失敗を処理](controls/subject_recovered.emel)、[戻り値のある経路を追加](controls/subject_conditional.emel) |
| [#1637](https://github.com/emela-lang/emela/issues/1637) | [計算を含むタプルを直接 `match`](regressions/pair_value.emel) すると定数評価器が panic | [タプルを先に束縛](controls/pair_value_named.emel)、[リテラルだけに変更](controls/pair_value_literal.emel) |
| [#1639](https://github.com/emela-lang/emela/issues/1639) | ハンドラの[局所関数](regressions/self_local.emel)や [`loop`](regressions/loop_cap.emel) から `self` を渡すと参照を失う | [操作の本体から直接渡す](controls/self_local_inline.emel) |
| [#1640](https://github.com/emela-lang/emela/issues/1640) | [型パラメータを持つハンドラから `self` を渡す](regressions/self_cap_used.emel)と、単相化後にも型変数が残る | [ハンドラの型を具体化](controls/self_cap_concrete.emel) |
| [#1643](https://github.com/emela-lang/emela/issues/1643) | [多相な `const` 内の `loop`](regressions/generic_const_length.emel) に型変数が残る。[局所関数](regressions/const_fn.emel) の例は開発ビルドで再現 | [型引数を持つ通常の関数](controls/generic_fn_length.emel) |
| [#1649](https://github.com/emela-lang/emela/issues/1649) | [空リストを制約付き関数に渡す](regressions/unresolved_pass.emel)と、`check` 成功後に `()` の実装を要求される。[`Json.encode([])`](regressions/unresolved_json.emel) でも再現 | [要素型を明示](controls/json_typed.emel)。[`List[()]` の明示](controls/unresolved_unit.emel)は E3302 |
| [#1658](https://github.com/emela-lang/emela/issues/1658) | [関数を含む定数パターン](regressions/constant_callback.emel)が型検査を通り、生成時に `Eq.eq` を要求される | [同じ位置を整数のフィールドにする](controls/constant_value.emel) |
| [#1660](https://github.com/emela-lang/emela/issues/1660) | 型パラメータを値の型に使わない[入れ子のレコード](regressions/phantom_nested.emel)や [`List.fold`](regressions/phantom_fold_int.emel) で native の C が型不一致になり E9103 | [フィールドで型引数を使用](controls/phantom_inner_param.emel)、[具体型を使用](controls/phantom_concrete.emel) |

## 型・パターン・引数の診断

| Issue | 確認したこと | 対照例 |
|---|---|---|
| [#1635](https://github.com/emela-lang/emela/issues/1635) | [論理演算を直接照合](regressions/logical.emel)すると不足する腕の E3102 や[到達しない腕](regressions/logical_redundant.emel)の W3101 が出ない | [結果を先に束縛](controls/logical_typed.emel) |
| [#1642](https://github.com/emela-lang/emela/issues/1642) | [パターン引数のラムダ直下にある `loop`](regressions/pattern_loop.emel) が初期値の型を使えず E3005 | [引数を受け取ってから分解](controls/pattern_bind.emel) |
| [#1644](https://github.com/emela-lang/emela/issues/1644) | [同じケイパビリティで操作を2回実行](regressions/alias_repeat.emel)すると、同じ型が候補に2つ並んで E4107 | [1回だけ呼ぶ](controls/alias_once.emel)、[型引数を明示](controls/alias_explicit.emel) |
| [#1645](https://github.com/emela-lang/emela/issues/1645) | 関数が返すラムダで [Ord](regressions/missing_ord.emel)・[Eq](regressions/eq_bad.emel)・[Show](regressions/missing_show.emel) の実装不足を見逃す | [直接比較](controls/direct_ord.emel)では E3302。[明示した実装](controls/eq_custom.emel)も検証 |
| [#1646](https://github.com/emela-lang/emela/issues/1646) | [普通の型引数を変える直接再帰](regressions/simple_rec_non_tail.emel)で `uses` を省略すると E3001 | [`uses {}` を明示](controls/simple_rec_non_tail_uses.emel)、[相互再帰](controls/mutual_rec.emel) |
| [#1647](https://github.com/emela-lang/emela/issues/1647) | 標準の [`Ord`](regressions/blank_ord.emel)・[`Eq`](regressions/blank_eq.emel)・[`Show`](regressions/blank_display.emel) に対する空の `impl` を見逃す | [自作トレイトの必須メソッド不足](controls/partial_impl.emel)は E3301。[既定実装のみ](controls/blank_defaults.emel)なら成功 |
| [#1650](https://github.com/emela-lang/emela/issues/1650) | effect エイリアスの型引数の誤りを[未使用時に見逃し](regressions/scope_alias.emel)、[複数回使用時に重複診断](regressions/alias_wrong_count.emel) | [1回の使用](controls/alias_wrong_once.emel)、[正しい型引数](controls/typed_alias.emel) |
| [#1651](https://github.com/emela-lang/emela/issues/1651) | [ハンドラメンバーの余分な型引数](regressions/member_excess.emel)が無視される | [通常のハンドラ](controls/plain_handler_arg.emel)は E3101。[型引数を外したメンバー](controls/member_regular.emel)は成功 |
| [#1656](https://github.com/emela-lang/emela/issues/1656) | [`Shape.pattern` と `Shape.format` の `text:`](regressions/shape_text.emel) が同梱の仕様にあるのに E3103 | [位置引数](controls/shape_positional.emel)、[`Shape.description` の `text:`](controls/shape_named.emel) |

## 整形・実行環境の案内

| Issue | 確認したこと | 対照例 |
|---|---|---|
| [#1652](https://github.com/emela-lang/emela/issues/1652) | [enum のカンマ直後の文書コメント](regressions/enum_comment.emel)や [裸の `uses` の末尾コメント](regressions/uses_comment.emel)で `fmt` が内部エラー | [コメントを改行](controls/enum_normal.emel)、[波括弧を明示](controls/uses_normal.emel) |
| [#1653](https://github.com/emela-lang/emela/issues/1653) | [空のラムダ引数内のコメント](regressions/lambda_empty.emel)で2回目の字下げが変わり、[旧構文の変換](regressions/lambda_old.emel)で内部エラー | [コメントを移動](controls/lambda_normal.emel)、[旧構文の正常な変換](controls/lambda_upgrade.emel) |
| [#1659](https://github.com/emela-lang/emela/issues/1659) | [Wasm テストで Wasmtime が見つからない](regressions/host_wasm.emel)と JS ホストを案内する | [同じ設定で `run`](controls/host_main.emel) は正しく `EMELA_WASMTIME` を案内 |

## 既存の報告と一致した例

- [#1407](https://github.com/emela-lang/emela/issues/1407) は [正規化前後で値が等しい小数](regressions/number_exponent.emel) のうち片方だけを読み取れません。[#1448](https://github.com/emela-lang/emela/issues/1448) は [不正な指数に対するエラー](regressions/number_input.emel) が入力全体を返しません。両方とも既存の Issue 番号を台帳に付けています。
- 0.29.3 では [#1335](https://github.com/emela-lang/emela/issues/1335) の関数値を置いた `const`、[#1235](https://github.com/emela-lang/emela/issues/1235) の型引数が変わる末尾再帰、[#1512](https://github.com/emela-lang/emela/issues/1512) の `Never` を受け取る関数が関わる例も、0.30.0-dev と挙動が異なります。これらは修正済みの問題を確認する対照例です。

#1649、#1658 は型検査で受理された入力の実行を期待値としています。将来、言語仕様が型検査での拒否を定めた場合は、公式の診断番号を確認して変更してください。#1656 は仕様表の名前を使った例です。公開する引数名が決まった時点で仕様表と呼び出し側の両方を確認します。
