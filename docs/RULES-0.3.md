# emela-lint 0.3.0 の追加ルール

追加した38件の判定はすべて `review` です。修正するかどうかは、指摘の位置と `related` にある根拠を読み、意図した仕様に照らして判断します。AI 生成の確率や意図を推測する機能はありません。公式コンパイラの不具合に対する検査は[別の再現コード集](../compiler-cases/README.md)で扱います。

```sh
emela-lint --review --json .
emela-lint --ai-review --diff main --complexity --json .
emela-lint --only EL501,EL502,EL504 --diff HEAD --deny-review .
```

最初の例は Git を使いません。2つ目は全50ルールを実行します。3つ目はテストの緩和・削除・期待値の変更だけを失敗条件にします。`--list-rules --json` の `requires_diff` で基準が必要なルールを判別できます。[導入時の注意と終了値](../README.md#ai-と-ci-の扱い)も参照してください。

各行の「例」と「反例」は実際に検査したコードです。EL304、EL305、EL306 は開発版の例を示し、0.29.3 用の [State と Task](../cases/review/v029/src/lib.emel)、[ハンドルの解放](../cases/review/v029/src/resource.emel)も用意しています。

## 1　仮実装、重複、抽象化

| ID | 検査する根拠 | 例と反例 |
|---|---|---|
| EL201 | 名前のある全引数を使わず定数・空リスト・`None` だけを返す。`_` から始まる引数や、関数値として渡すものは除く。 | [例](../cases/review/findings/src/quality.emel#L1)・[反例](../cases/review/near_miss/src/quality.emel#L1) |
| EL202 | 単一引数の `match` や `if` で、入力と出力の組がテストの例と2組以上一致し、残りが `panic` または `todo` に落ちる。通常の変換表は除く。 | [例](../cases/review/findings/src/quality.emel#L3)・[反例](../cases/review/near_miss/src/quality.emel#L3) |
| EL203 | 型、演算、解決先、引数の位置をそろえると公開 core・標準関数と本体が一致する。関数名の類似だけでは出さない。 | [例](../cases/review/findings/src/quality.emel#L17)・[反例](../cases/review/near_miss/src/quality.emel#L17) |
| EL204 | 異なる関数の連続する3文以上の単純な束縛が、局所名を置き換えると一致する。演算などが3個以上あり外部の値を参照する区間が対象。連続する一致をまとめ、全体の重複は EL103 を優先。 | [例](../cases/review/findings/src/quality.emel#L30)・[反例](../cases/review/near_miss/src/quality.emel#L29) |
| EL205 | 型や順序を変えず引数を渡す非公開関数が2段以上続く。入口で1件を示し、同じ列の EL104 を抑える。再帰やコールバックは除く。 | [例](../cases/review/findings/src/quality.emel#L37)・[反例](../cases/review/near_miss/src/quality.emel#L35) |
| EL206 | 非公開の型引数1つの関数で、複数の呼び出しが同じ具体型だけを使う。1か所だけの場合は、制約がなく引数をそのまま返すかタプル・単要素リストに包む形に限定する。 | [例](../cases/review/findings/src/quality.emel#L41)・[反例](../cases/review/near_miss/src/quality.emel#L39) |
| EL207 | 型注釈のない最後の束縛を直後にそのまま返す。分解やラムダの束縛は除く。説明的な名前を残す判断もできる。 | [例](../cases/review/findings/src/quality.emel#L46)・[反例](../cases/review/near_miss/src/quality.emel#L44) |
| EL208 | `## Always returns True.`、`## Returns 4.`、`## 常に 4 を返す。` など、文書コメント1行の記述と単純な定数本体が矛盾する。自由文や条件付きの記述は推測しない。 | [例](../cases/review/findings/src/quality.emel#L51)・[反例](../cases/review/near_miss/src/quality.emel#L49) |

EL103 と EL203 の照合は名前解決済みの構造を使います。代数的な同値性は証明しません。型・効果情報が不足した関数や、扱えない構文糖を含む関数は見送ります。EL204 は連続する束縛の比較に限定しているため、順序変更や分岐をまたぐ類似には対応しません。

## 2　テストの信頼性とデータの流れ

| ID | 検査する根拠 | 例と反例 |
|---|---|---|
| EL211 | `assert` の両辺が同じ定義を同じ引数で呼ぶ。変数の別名、名前付き引数、型、効果、失敗の有無を確認。引数なしの呼び出しは、片側以上に明示的な束縛がある場合に絞る。 | [例](../cases/review/findings/src/oracles.emel#L6)・[反例](../cases/review/near_miss/src/oracles.emel#L6) |
| EL212 | テストの本体がリテラルを含めて一致する。通常は局所名を正規化し、`with` などの扱えない形は同じモジュール内の構文一致に限定。 | [例](../cases/review/findings/src/oracles.emel#L16)・[反例](../cases/review/near_miss/src/oracles.emel#L16) |
| EL213 | `fails` を宣言した関数を2回以上直接検証し、失敗を受ける例が見つからない。補助関数経由や関数値の利用で他の例があり得るときは見送る。 | [例](../cases/review/findings/src/oracles.emel#L23)・[反例](../cases/review/near_miss/src/oracles.emel#L23) |
| EL214 | 仮引数と整数リテラルの大小比較があり、テストで境界の上下を直接与えているが、ちょうどの値がない。引数が計算結果の場合や間接的な例は見送る。 | [例](../cases/review/findings/src/oracles.emel#L35)・[反例](../cases/review/near_miss/src/oracles.emel#L37) |
| EL215 | 検証や失敗に到達する経路と、検証せずに正常終了し得る経路がある。別の関数内の検証も直接呼び出しから追う。 | [例](../cases/review/findings/src/oracles.emel#L52)・[反例](../cases/review/near_miss/src/oracles.emel#L55) |
| EL216 | 検証に到達せず、補助関数の Bool を捨てるか、検証も失敗もない単位型の補助関数に任せている。 | [例](../cases/review/findings/src/oracles.emel#L59)・[反例](../cases/review/near_miss/src/oracles.emel#L60) |
| EL217 | 実測値と期待値が異なる局所名でも、束縛をたどると同じ値だった。 | [例](../cases/review/findings/src/oracles.emel#L66)・[反例](../cases/review/near_miss/src/oracles.emel#L67) |

EL211 と EL217 は整数・文字列・Bool の等価比較を対象にします。浮動小数点の NaN や独自の等価判定は対象外です。EL215 と EL216 は、呼び出した補助関数を「必ず検証」「一部の経路で検証」「検証なし」「不明」に分けます。未処理の失敗や `panic` は検証なしで成功する経路に数えません。再帰や呼び出し先不明の関数値は、検証なしの証拠にしません。静的な候補であり実行時のカバレッジではありません。

## 3　Emela の Effect、Handler、型

| ID | 検査する根拠 | 例と反例 |
|---|---|---|
| EL301 | 2種類以上のエラーをワイルドカード1本で定数、`None`、空リストに置き換える。`release` は除く。 | [例](../cases/review/findings/src/capabilities.emel#L11)・[反例](../cases/review/near_miss/src/capabilities.emel#L11) |
| EL302 | 非公開関数が `uses` で宣言した Effect が本体の型検査結果に現れない。Host や未確定の集合は除く。 | [例](../cases/review/findings/src/capabilities.emel#L16)・[反例](../cases/review/near_miss/src/capabilities.emel#L16) |
| EL303 | 名前を付けて開いた Handler に参照がなく、初期化や解放も見当たらない。 | [例](../cases/review/findings/src/capabilities.emel#L23)・[反例](../cases/review/near_miss/src/capabilities.emel#L28) |
| EL304 | 標準の State を開き、読み出しだけに使う。書き込みや別の関数への受け渡しは除く。 | [例](../cases/review/next/src/lib.emel#L5)・[反例](../cases/review/next/src/lib.emel#L9) |
| EL305 | 標準のタスクグループを抜ける直前に `start` のハンドルを捨てている。後続の待機や `join` がある場合は除く。 | [例](../cases/review/next/src/lib.emel#L17)・[反例](../cases/review/next/src/lib.emel#L23) |
| EL306 | Handler の `init` が外部型のハンドルを `Self` に保存し、同じ型に対応する後始末関数があるのに `release` がない。 | [例](../cases/review/next/src/resource.emel#L12)・[反例](../cases/review/next/src/resource.emel#L17) |
| EL307 | 非公開関数の2つの型引数が複数の具体型で常に同じ組になる。異なる型の組を1つでも観測したら見送る。 | [例](../cases/review/findings/src/capabilities.emel#L26)・[反例](../cases/review/near_miss/src/capabilities.emel#L31) |
| EL308 | 非公開の総称関数が引数をそのまま返し、宣言した Trait 制約を使わない。 | [例](../cases/review/findings/src/capabilities.emel#L30)・[反例](../cases/review/near_miss/src/capabilities.emel#L35) |
| EL309 | 作った `Some` を直後に取り出す、両腕で元の Option を再構成する、恒等写像を `map` に渡す。 | [例](../cases/review/findings/src/capabilities.emel#L33)・[反例](../cases/review/near_miss/src/capabilities.emel#L38) |

EL306 は同じモジュールで `open/close`、`acquire/release`、`connect/disconnect`、`allocate/free` の組と同じ接尾辞、型を照合します。`with` は通常の解放を担うため、呼び出し元に手動の解放を勧めません。オブジェクトの所有者と失敗時の後始末を確認してください。

## 4　性能を測る候補と複雑度

| ID | 検査する根拠 | 例と反例 |
|---|---|---|
| EL401 | 反復に依存しない非空リストや、`Array.from_list`、`Array.repeat` による配列生成がループ本体にある。 | [例](../cases/review/findings/src/performance.emel#L5)・[反例](../cases/review/near_miss/src/performance.emel#L5) |
| EL402 | 同じ入力・型の計算が同じ直列の処理で繰り返される。プロジェクトの呼び出し、一部の標準関数、整数の乗除算・剰余が対象。 | [例](../cases/review/findings/src/performance.emel#L12)・[反例](../cases/review/near_miss/src/performance.emel#L12) |
| EL403 | 反復ごとに必ず評価する位置に、値の変わらない引数を使う呼び出しがある。ラムダの分解パターンの変数も反復ごとに変わる値として扱う。 | [例](../cases/review/findings/src/performance.emel#L18)・[反例](../cases/review/near_miss/src/performance.emel#L17) |
| EL404 | `Array.to_list` と `Array.from_list` が他の処理を挟まず往復する。 | [例](../cases/review/findings/src/performance.emel#L24)・[反例](../cases/review/near_miss/src/performance.emel#L21) |
| EL405 | 文字列補間や `String.append` で伸ばした文字列を次の反復に引き渡す。 | [例](../cases/review/findings/src/performance.emel#L28)・[反例](../cases/review/near_miss/src/performance.emel#L25) |
| EL406 | 同じコレクションを2重に走査するか、反復が3段以上に入れ子になる。 | [例](../cases/review/findings/src/performance.emel#L32)・[反例](../cases/review/near_miss/src/performance.emel#L29) |
| EL407 | 関数内の分岐数が10以上、または入れ子が5段以上。 | [例](../cases/review/findings/src/performance.emel#L35)・[反例](../cases/review/near_miss/src/performance.emel#L32) |

反復は `loop`、開発版の `for`、直接の自己再帰、標準の List・Array の既知の関数に渡すラムダから特定します。任意のコールバックを反復とみなすことはありません。EL401〜403 では副作用や失敗が見える計算を避けます。空の入力、評価順序、途中の異常終了、コンパイラの最適化を考慮し、移動や共有を決める前に測定してください。

`--complexity` は `complexity` 配列に `name`、`location`、`decisions`、`max_nesting` を返します。対象は本体のあるトップレベル関数と局所関数です。書かれた `if`、`loop`、`for`、`ensure`、`match`、`escape`、ガード、`&&`、`||` を分岐として数えます。`match` の腕数は加算しません。入れ子は制御構文の深さで、`else if` は深くしません。局所関数の内部は外側の関数から除きます。計測だけでは終了値を変えません。


## 5　Git で変更前後を比較

[比較元](../cases/review/diff/base/src/lib.emel)と[一時ディレクトリでの実行手順](../cases/README.md#git-の検査を試す)を使うと、次の7件をまとめて試せます。

| ID | 検査する根拠 | 例と反例 |
|---|---|---|
| EL501 | 同じ呼び出しで、等号をより広い範囲に変更、整数の許容範囲を拡大、`Some` の中身の検証を存在確認に変更、無条件の検証を条件内に移動した。 | [例](../cases/review/diff/changed/src/lib.emel#L34)・[反例](../cases/review/diff/kept/src/lib.emel#L23) |
| EL502 | テストが消えた、または検証の数が減った。他のテストや直接呼び出すヘルパーへ移された同じ検証を照合し、分割・統合での誤検出を抑える。 | [例](../cases/review/diff/changed/src/lib.emel#L43)・[反例](../cases/review/diff/kept/src/lib.emel#L32) |
| EL503 | 失敗し得る処理をワイルドカードの `escape` で捨てるか定数で補う箇所を追加した。同じ呼び出しの入力だけを変更した場合は除く。 | [例](../cases/review/diff/changed/src/lib.emel#L13)・[反例](../cases/review/diff/kept/src/lib.emel#L14) |
| EL504 | 同じプロジェクト関数・同じ入力の等価検証で、整数・浮動小数点・文字列・Bool の期待値が変わった。実装も変わっていれば、その現在位置を関連付ける。 | [例](../cases/review/diff/changed/src/lib.emel#L39)・[反例](../cases/review/diff/kept/src/lib.emel#L28) |
| EL505 | 新しい非公開関数に、公開関数・`main`・テストなどからたどれる参照がない。自分だけを呼ぶ再帰や外部から参照されない相互再帰も含む。 | [例](../cases/review/diff/changed/src/unused.emel#L1)・[反例](../cases/review/diff/kept/src/lib.emel#L37) |
| EL506 | 同じトップレベル関数で分岐数が3以上増え、変更後が5以上になった。 | [例](../cases/review/diff/changed/src/lib.emel#L16)・[反例](../cases/review/diff/kept/src/lib.emel#L17) |
| EL507 | 以前の公開宣言が見つからない、非公開になった、または推論済みの署名などが変わった。関数の引数名、型、失敗・効果集合や、公開型の構築子、派生、Effect の操作などを比較する。 | [例](../cases/review/diff/changed/src/lib.emel#L3)・[反例](../cases/review/diff/kept/src/lib.emel#L4) |

比較基準は `git merge-base --all <ref> HEAD` で得られる唯一の共通祖先です。作業中のコードと、基準の Git オブジェクトから読み取ったコードを、同じ Emela 版で別々に型検査します。モジュール・種類・宣言名で対応付け、本体が一意に一致する場合は非公開関数やテストの移動・改名を認識します。公開名が消えた場合は呼び出し元に影響し得るので EL507 の対象です。

EL501・EL504 は同じ呼び出しの検証を並べ替えても対応付けられるよう、同一の検証から先に照合します。残った候補が複数あり対応が決まらない場合は推測しません。EL505 は実行経路を完全に計算できないため、コールバック、Handler、impl や定数からの参照も利用とみなします。EL507 の指摘には、互換性を維持したまま機能を足す変更も含みます。依存先すべての互換性を証明する検査ではありません。

ローカルに履歴がない場合、必要なオブジェクトがない場合、基準側で対象ソースがシンボリックリンク・サブモジュール・Git LFS ポインタの場合などは検査未完了です。ディスク上の現在のソースで過去の欠落を埋めません。検査されたコードやテストを実行することはありません。
