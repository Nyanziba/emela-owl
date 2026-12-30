# 0.4.0 で追加した55ルール

全て要確認です。`--review` で表示し、`--deny-review` のときだけ終了値1の対象にします。`emela-lint --explain EL601` のように1件ずつ表示できます。表のリンクは実際に検査するソースの該当行です。版によって構文が違う場合は2つの例を示します。

- [検査用コードの実行手順](../cases/README.md)と[設定・比較・修正の手順](TOOLING.md)を参照してください。
- 既定の警告と以前の検査は [README](../README.md#何が見つかるか) と [0.3 の38ルール](RULES-0.3.md) にあります。
- テストの妥当性、例外処理、互換性のための公開 API など、コードだけでは判断しきれない意図は人が確認します。

## テストの信頼性

| ID | 検出する形と確認事項 | 検出例 | 反例 |
|---|---|---|---|
| EL601 | テスト対象の結果を捨て、別の値だけを検証する。別名での代入や単純な計算を経て捨てる場合も、ほかに使用箇所がなければ追跡する | [共通](../cases/advanced/findings/src/trust.emel#L5) | [共通](../cases/advanced/near_miss/src/trust.emel#L5) |
| EL602 | 引数を当てはめると、期待値が対象関数の計算式と一致する。独立した実例や性質から期待値を求める | [共通](../cases/advanced/findings/src/trust.emel#L15) | [共通](../cases/advanced/near_miss/src/trust.emel#L12) |
| EL603 | 論理和に常に成立する選択肢があり、評価を終えれば必ず成功する検証 | [共通](../cases/advanced/findings/src/trust.emel#L20) | [共通](../cases/advanced/near_miss/src/trust.emel#L18) |
| EL604 | 失敗時の代替値と、成功時にも得られる値が同じ。成功と失敗のどちらを通ったか確かめる | [共通](../cases/advanced/findings/src/trust.emel#L39) | [共通](../cases/advanced/near_miss/src/trust.emel#L31) |
| EL605 | 同じ不変値への検証の繰り返し。別の入力結果も確認するつもりだったか見直す | [共通](../cases/advanced/findings/src/trust.emel#L47) | [共通](../cases/advanced/near_miss/src/trust.emel#L39) |
| EL606 | 検証用ヘルパーに渡した値が実際の検証に届かない。直接呼び出せる関数の引数と戻り値を追う | [共通](../cases/advanced/findings/src/trust.emel#L56) | [共通](../cases/advanced/near_miss/src/trust.emel#L48) |
| EL607 | 分岐や短絡条件、先行する終了処理によって実行されない検証 | [共通](../cases/advanced/findings/src/trust.emel#L63) | [共通](../cases/advanced/near_miss/src/trust.emel#L55) |

## 論理と数値

| ID | 検出する形と確認事項 | 検出例 | 反例 |
|---|---|---|---|
| EL611 | 整数の型の範囲や先行条件から常に真になる比較。範囲を指定する意図なら論理和を確認する | [共通](../cases/advanced/findings/src/logic.emel#L3) | [共通](../cases/advanced/near_miss/src/logic.emel#L3) |
| EL612 | 常に偽になる比較、同時には成立しない条件の組み合わせ。境界値と等号を確認する | [共通](../cases/advanced/findings/src/logic.emel#L5) | [共通](../cases/advanced/near_miss/src/logic.emel#L5) |
| EL613 | 先の条件で対象が全て処理され、後の分岐に該当する入力が残らない | [共通](../cases/advanced/findings/src/logic.emel#L8) | [共通](../cases/advanced/near_miss/src/logic.emel#L8) |
| EL614 | 同じ対象と境界を判定している条件の繰り返し。もう一方の変数を使う意図がないか確認する | [共通](../cases/advanced/findings/src/logic.emel#L11) | [共通](../cases/advanced/near_miss/src/logic.emel#L11) |
| EL615 | 条件から除数がゼロだと分かる整数の除算・剰余。別名や保存した判定を追い、短絡で評価されない右辺を除く | [共通](../cases/advanced/findings/src/logic.emel#L14) | [共通](../cases/advanced/near_miss/src/logic.emel#L13) |
| EL616 | 定数や既知の長さから分かる境界外の添字。`get` の `None` と `Array.set` の defect を区別する | [共通](../cases/advanced/findings/src/logic.emel#L17) | [共通](../cases/advanced/near_miss/src/logic.emel#L15) |
| EL617 | 定数や条件から、整数の演算結果が型の範囲を越えると分かる箇所。符号付き整数の最小値を反転する場合も含む | [共通](../cases/advanced/findings/src/logic.emel#L19) | [共通](../cases/advanced/near_miss/src/logic.emel#L17) |
| EL618 | 進捗のない直接再帰。引数をそのまま渡す純粋な呼び出しの終了条件を確認する | [共通](../cases/advanced/findings/src/logic.emel#L22) | [共通](../cases/advanced/near_miss/src/logic.emel#L20) |
| EL619 | 真偽値をそのまま返す `if` や二重否定。評価を残して条件式を直接使えるか確認する | [共通](../cases/advanced/findings/src/logic.emel#L25) | [共通](../cases/advanced/near_miss/src/logic.emel#L23) |

## 実装の取り違え

| ID | 検出する形と確認事項 | 検出例 | 反例 |
|---|---|---|---|
| EL621 | 別の引数があるのに同じ値を繰り返し渡す。呼び出し元の束縛と呼び出し先の引数の対応を確認する | [共通](../cases/advanced/findings/src/mistakes.emel#L4) | [共通](../cases/advanced/near_miss/src/mistakes.emel#L4) |
| EL622 | ほかの引数は処理に使うのに、一部の名前付き引数を使っていない | [共通](../cases/advanced/findings/src/mistakes.emel#L7) | [共通](../cases/advanced/near_miss/src/mistakes.emel#L9) |
| EL623 | テストに現れる複数の入力と期待値だけを固定値で特別扱いする。例にない入力で試す | [共通](../cases/advanced/findings/src/mistakes.emel#L9) | [共通](../cases/advanced/near_miss/src/mistakes.emel#L11) |
| EL624 | `String.trim` などの変換を行った値を捨て、元の値を使い続ける | [共通](../cases/advanced/findings/src/mistakes.emel#L20) | [共通](../cases/advanced/near_miss/src/mistakes.emel#L20) |
| EL625 | 昇順・降順の文書と、標準のソート・反転の組み合わせが矛盾する | [共通](../cases/advanced/findings/src/mistakes.emel#L26) | [共通](../cases/advanced/near_miss/src/mistakes.emel#L25) |
| EL626 | 失敗した場合も通常の成功と同じ `True` を返す。呼び出し元が失敗を区別できるか確認する | [共通](../cases/advanced/findings/src/mistakes.emel#L36) | [共通](../cases/advanced/near_miss/src/mistakes.emel#L35) |
| EL627 | 値をまとめただけの関数を呼び、すぐに分解している。抽象化が表す意味を確認する | [共通](../cases/advanced/findings/src/mistakes.emel#L38) | [共通](../cases/advanced/near_miss/src/mistakes.emel#L37) |
| EL628 | 同形の式が並ぶ中で、1か所だけ引数の位置の対応がずれている | [共通](../cases/advanced/findings/src/mistakes.emel#L46) | [共通](../cases/advanced/near_miss/src/mistakes.emel#L45) |

## データの流れ

| ID | 検出する形と確認事項 | 検出例 | 反例 |
|---|---|---|---|
| EL631 | レコードのフィールドを更新し、読み取る前に同じフィールドを再度指定する | [共通](../cases/advanced/findings/src/values.emel#L5) | [共通](../cases/advanced/near_miss/src/values.emel#L5) |
| EL632 | 検査可能な計算結果が使われない。失敗や副作用を消してよいかは別途確認する | [共通](../cases/advanced/findings/src/values.emel#L9) | [共通](../cases/advanced/near_miss/src/values.emel#L10) |
| EL633 | ゼロでないことを確かめた値と除数が異なる。分岐内で実際に使う値を確認する | [共通](../cases/advanced/findings/src/values.emel#L14) | [共通](../cases/advanced/near_miss/src/values.emel#L14) |
| EL634 | 複数の異なる失敗を同じエラーへ変換し、情報を失う | [共通](../cases/advanced/findings/src/values.emel#L30) | [共通](../cases/advanced/near_miss/src/values.emel#L30) |
| EL635 | 元に戻る型変換の連鎖。型幅と変換の意図を確認する | [共通](../cases/advanced/findings/src/values.emel#L34) | [共通](../cases/advanced/near_miss/src/values.emel#L34) |
| EL636 | 保存した状態を、途中の書き込みが読まれる前に復元する | [0.29](../cases/advanced/v029/src/lib.emel#L23) [開発版](../cases/advanced/next/src/lib.emel#L22) | [0.29](../cases/advanced/v029/src/lib.emel#L35) [開発版](../cases/advanced/next/src/lib.emel#L32) |

## Effect とリソース

| ID | 検出する形と確認事項 | 検出例 | 反例 |
|---|---|---|---|
| EL641 | ローカルな標準 State への書き込みが、読まれる前に上書きまたは破棄される | [0.29](../cases/advanced/v029/src/lib.emel#L43) [開発版](../cases/advanced/next/src/lib.emel#L39) | [0.29](../cases/advanced/v029/src/lib.emel#L44) [開発版](../cases/advanced/next/src/lib.emel#L40) |
| EL642 | Task の結果を一部の通常経路だけで待っている。グループ終了時の扱いを確認する | [0.29](../cases/advanced/v029/src/lib.emel#L6) [開発版](../cases/advanced/next/src/lib.emel#L6) | [0.29](../cases/advanced/v029/src/lib.emel#L13) [開発版](../cases/advanced/next/src/lib.emel#L13) |
| EL643 | 取得したリソースを Handler の `release` の一部経路だけで解放する | [0.29](../cases/advanced/v029/src/resource.emel#L10) [開発版](../cases/advanced/next/src/resource.emel#L10) | [0.29](../cases/advanced/v029/src/resource.emel#L25) [開発版](../cases/advanced/next/src/resource.emel#L25) |
| EL644 | 同一の所有フィールドに対する解放が同じ経路で重なる | [0.29](../cases/advanced/v029/src/resource.emel#L18) [開発版](../cases/advanced/next/src/resource.emel#L18) | [0.29](../cases/advanced/v029/src/resource.emel#L25) [開発版](../cases/advanced/next/src/resource.emel#L25) |
| EL645 | 呼び出し先で不要と見られる Effect が呼び出し元まで伝わっている。両方の契約を確認する | [共通](../cases/advanced/findings/src/effects.emel#L6) | [共通](../cases/advanced/near_miss/src/effects.emel#L9) |
| EL646 | `with` が直接4段以上重なる。各 Handler が必要な範囲を確認する | [共通](../cases/advanced/findings/src/effects.emel#L12) | [共通](../cases/advanced/near_miss/src/effects.emel#L15) |
| EL647 | 異なる失敗に対して同じ代替値を返す。呼び出し元に区別が必要か確認する | [共通](../cases/advanced/findings/src/values.emel#L39) | [共通](../cases/advanced/near_miss/src/values.emel#L39) |
| EL648 | 公開した Effect 付きの署名に対して、実装には Effect も失敗も見当たらない。公開契約の意図を確認する | [共通](../cases/advanced/findings/src/effects.emel#L3) | [共通](../cases/advanced/near_miss/src/effects.emel#L3) |
| EL649 | 外部ハンドルの取得から解放までに、失敗が伝播して後始末を飛ばせる | [0.29](../cases/advanced/v029/src/resource.emel#L37) [開発版](../cases/advanced/next/src/resource.emel#L37) | [0.29](../cases/advanced/v029/src/resource.emel#L42) [開発版](../cases/advanced/next/src/resource.emel#L42) |

## モジュールと設計

EL651〜654 と EL658 はプロジェクト規約が必要です。EL655 は Pome でのみ動きます。

| ID | 検出する形と確認事項 | 検出例 | 反例 |
|---|---|---|---|
| EL651 | `deny_imports` に指定した依存境界を越える import | [共通](../cases/advanced/policy/src/lib.emel#L2) | [共通](../cases/advanced/policy_ok/src/lib.emel#L3) |
| EL652 | `max_module_functions` で指定した関数数を超えるモジュール | [共通](../cases/advanced/policy/src/lib.emel#L8) | [共通](../cases/advanced/policy_ok/src/lib.emel#L9) |
| EL653 | `max_coupling` より多い呼び出し先モジュールを持つ関数 | [共通](../cases/advanced/policy/src/lib.emel#L4) | [共通](../cases/advanced/policy_ok/src/lib.emel#L5) |
| EL654 | アプリで別モジュールからの参照がない公開関数が、`max_public_functions` の上限を超える | [共通](../cases/advanced/policy/src/lib.emel#L8) | [共通](../cases/advanced/policy_ok/src/lib.emel#L9) |
| EL655 | `Pome.toml` に宣言され、検査したモジュールの import に現れない直接依存。テスト専用の用途も確認する | [共通](../cases/advanced/policy/Pome.toml#L7) | [共通](../cases/advanced/policy_ok/Pome.toml#L7) |
| EL656 | 異なるモジュールに同じフィールド構成のレコードがある。意図した型の分離か確認する | [共通](../cases/advanced/policy/src/store.emel#L1) | [共通](../cases/advanced/policy_ok/src/store.emel#L1) |
| EL657 | `List.is_empty`、`Array.is_empty`、`List.flat_map` で直接表せる標準操作の組み合わせ | [共通](../cases/advanced/findings/src/values.emel#L43) | [共通](../cases/advanced/near_miss/src/values.emel#L43) |
| EL658 | `forbid_calls` で明示した関数への解決済みの呼び出し | [共通](../cases/advanced/policy/src/lib.emel#L5) | [共通](../cases/advanced/policy_ok/src/lib.emel#L6) |

## Git で変更を比較

`--diff REF` と共通祖先が必要です。EL514 はさらに変更を許すパスの指定が必要です。EL512 は呼び出し関係から見た候補で、実行カバレッジは測定しません。

| ID | 検出する形と確認事項 | 検出例 | 反例 |
|---|---|---|---|
| EL508 | 検証自体を残したまま、対象関数を呼ばなくなったテスト。変更後のヘルパーがその関数を呼ぶ場合は除く | [共通](../cases/advanced/diff/changed/src/lib.emel#L25) | [共通](../cases/advanced/diff/kept/src/lib.emel#L28) |
| EL509 | 引数の不正な値を拒否するチェックが消えた。直接のヘルパーへ移した場合は渡した引数も照合する | [共通](../cases/advanced/diff/changed/src/lib.emel#L7) | [共通](../cases/advanced/diff/kept/src/lib.emel#L5) |
| EL510 | 特定のエラーを固定値に置き換える処理が増えた。成功時の値と混同しないか確認する | [共通](../cases/advanced/diff/changed/src/lib.emel#L17) | [共通](../cases/advanced/diff/kept/src/lib.emel#L20) |
| EL511 | 引数を使った計算が定数に変わった。局所変数を経由する参照も追う | [共通](../cases/advanced/diff/changed/src/lib.emel#L20) | [共通](../cases/advanced/diff/kept/src/lib.emel#L23) |
| EL512 | 条件分岐が増えても、その関数へ到達するテストに変更が見当たらない。分岐がある新しい公開関数も対象 | [共通](../cases/advanced/diff/changed/src/lib.emel#L22) | [共通](../cases/advanced/diff/kept/src/lib.emel#L25) |
| EL513 | 新しく追加した直接依存の個数が `max_added_dependencies` を超える。既存依存の版変更は除く | [共通](../cases/advanced/diff/changed/Pome.toml#L6) | [共通](../cases/advanced/diff/kept/Pome.toml#L5) |
| EL514 | `allowed_paths` の範囲外でファイルを作成・変更・削除した。移動は変更前後のパスを確認する | [共通](../cases/advanced/diff/changed/notes.txt#L1) | [共通](../cases/advanced/diff/base/notes.txt#L1) |
| EL515 | 検査設定を緩和・削除した。`--new-only` 用に指定した追跡中の基準の受け入れ件数が増えた場合も対象 | [共通](../cases/advanced/diff/changed/emela-lint.toml#L2) | [共通](../cases/advanced/diff/kept/emela-lint.toml#L2) |
