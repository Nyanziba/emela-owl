# emela-lint

AI が書いた変更をレビューに出す前に、**何を検証できていないか、どこに仮実装や重複が残ったか**を調べる Emela 用の独立 CLI です。Emela 本体の構文解析・名前解決・型検査を使います。実行時に AI やネットワークは不要です。対象コードの実行、ファイルの書き換え、作者の推定はしません。

**0.3.0 では5分野の38ルールを追加し、合計50ルールになりました。** [追加ルールの一覧と検出条件](docs/RULES-0.3.md)から、各分野の検出例と反例を開けます。既定の警告は従来どおり6種類です。追加の指摘はすべて「要確認」で、`--deny-review` のときだけ終了値1の対象になります。

## まず試す

macOS arm64 用アーカイブを展開したディレクトリで実行します。`dist/emela-lint-0.29` は Emela 0.29.3 向け、`dist/emela-lint` は 0.30.0 開発版向けです。ソースから作る場合は[ビルド手順](#ソースからビルドする)を使ってください。

```sh
./dist/emela-lint-0.29 --review examples/before
./dist/emela-lint-0.29 --deny-review examples/after
```

1つ目は警告 6 件と要確認 4 件を出し、終了値は 1 です。2つ目は指摘 0 件、終了値 0 です。どちらも公式の `emela test` では 4 件のテストが成功します。

[修正前のテスト](examples/before/test/checkout.emel)の `Lib.quote(1, False) == 141` は、実際には `140 == 141` です。False を返して正常に終了するので、この間違いでテストは落ちません。EL004 はこの比較の位置と、検証する方法を示します。[修正後のテスト](examples/after/test/checkout.emel)は料金の仕様から求めた期待値を `assert` で確かめます。[実装と検証結果](docs/VERIFICATION-0.3.md)も参照してください。

## 検査の境界を試す

[検査用コード集](cases/README.md)は全50ルールに、指摘すべき例とよく似た正常例を用意しています。構文名から例を探すには [Emela 0.29.3](cases/v029/SYNTAX.md) と [0.30.0-dev](cases/next/SYNTAX.md) の索引を使えます。

```sh
./dist/emela-lint-0.29 --review cases/review/findings
./dist/emela-lint-0.29 --deny-review cases/review/near_miss
./dist/emela-lint --ai-review --json --complexity cases/review/next
```

1つ目は共通の新しい指摘28件で終了値0、2つ目は指摘0件で終了値0です。3つ目は開発版の `State`、`Task`、外部リソースの使用例で3件を返します。0.29.3 版では `cases/review/v029` を指定します。差分の7件は[一時リポジトリで比較する手順](cases/README.md#git-の検査を試す)で確認できます。

従来の検査も試せます。

```sh
./dist/emela-lint-0.29 --deny-review cases/common/near_miss
./dist/emela-lint-0.29 --only EL105,EL106 cases/common/findings
./dist/emela-lint-0.29 --review --json cases/common/findings
```

1 つ目は独自の指摘 0 件です。2 つ目は、検証を実行しないテスト 5 件と、全ての腕が同じ単純な値を返す `match` 4 件を表示します。3 つ目は既定の警告 25 件と要確認 24 件を JSON で返し、終了値は 1 です。どちらのビルドでも共通の例を検査できます。

## コンパイラの挙動を再現する

[コンパイラ検査用コード集](compiler-cases/README.md)では、Emela CLI を使って構文・型の診断、整形、JS・Wasm・native の実行結果を調べます。各ファイルは独立した入力です。Python 3.9 以降と検査対象の `emela` を用意してください。

```sh
python3 compiler-cases/verify.py language/ diagnostics/
python3 compiler-cases/verify.py --issue 1634 --targets all
```

1 行目は通常の実行例と診断例を検査します。2 行目は最初に見つかったコンパイラの不具合を再現し、期待と異なる場合に終了値 1 を返します。報告した問題は[Issue と再現例の一覧](compiler-cases/ISSUES.md)から選べます。

## プロジェクトに使う

```sh
./dist/emela-lint-0.29 --review --json /path/to/pome
./dist/emela-lint-0.29 --review --diff main --complexity --json /path/to/pome
./dist/emela-lint-0.29 --only EL103,EL104 /path/to/pome
./dist/emela-lint-0.29 --list-rules
printf '@test\nfn check_price() { 1 == 2 }\n' | ./dist/emela-lint-0.29 --json -
```

- パスを省略するとカレントディレクトリから Pome を探します。プロジェクトのソースとテストを調べます。依存先、core、std は独自の指摘から除外します。
- 単一ファイルを指定すると、そのファイルから import で到達する隣接モジュールも対象になります。`-` は UTF-8 の標準入力を独立した `stdin.emel` として扱います。複数モジュールの変更には Pome のディレクトリを渡してください。
- 依存はローカル置換と既存のキャッシュ（`EMELA_POME_CACHE` または `~/.emela/pomes`）から読みます。必要な依存は検査の前にプロジェクト側で `emela pome install` などで用意します。実験機能は Pome の設定と `--experimental-<name>` に従います。
- `--version` が示す Emela の版をプロジェクトと合わせます。0.30.0 開発版では `EMELA_LIB_DIR` を参照し、0.29.3 では同梱ライブラリを使います。PATH 上の `emela` による自動切替はありません。

## 何が見つかるか

| 0.3.0 の追加分 | 確認する内容 | 代表的な例 |
|---|---|---|
| EL201〜208 | 仮実装・重複・過剰な抽象化 | テスト対象の入力だけ特別扱いして残りを `panic` にする、多段転送、標準関数の再実装 |
| EL211〜217 | テストの信頼性とデータの流れ | 期待値の自己参照、同じテスト、境界値漏れ、一部の経路でしか検証しないヘルパー |
| EL301〜309 | Emela 固有の機能 | エラーの一括処理、未使用の Effect、読み取り専用 State、破棄される Task、不要な Option |
| EL401〜407 | 性能を測る候補と複雑度 | 反復中の不変な処理、コレクションの往復、文字列の蓄積、深い分岐 |
| EL501〜507 | Git 差分 | テストの緩和・削除、期待値の変更、エラーの握り潰し、新規の未到達関数、複雑度増加、公開 API 変更 |

[全38件の条件と限界](docs/RULES-0.3.md)も参照してください。以下は既存の12ルールです。

| ID | 検査内容 | 判定の範囲 |
|---|---|---|
| EL001 | 仮実装の `todo()` | Prelude の定義への直接呼び出し。コメントや同名の別関数は除外 |
| EL002 | 常に通る検証 | `assert True`、`assert !False`、整数・文字列・Bool で同じ値や同じ変数・定数を比べる `==`、整数の自己比較 `<=` と `>=`。Float、独自の Eq、腕で成功を示す単独の真偽値は除外 |
| EL003 | 空のテスト | 空の `@test` や `()` だけの本体 |
| EL004 | 合否に使われない Bool | 直接の `assert` がなく Bool を返す `@test` |
| EL005 | 同じ分岐 | `if` の両ブロックの構文が一致。コメントと空白は無視。条件の副作用は保持する |
| EL006 | 失敗して検証まで進めないテスト | 検証前や条件内の通常の失敗を `escape { _ -> () }` で捨てられる。検証の不成立自体は捕捉されない |
| EL101 | 失敗の握りつぶし候補 | 失敗しうる式へのワイルドカードで `()` を返す。後始末の `release` 内は除外 |
| EL102 | 未実装を示す `panic` | Prelude への直接呼び出しとパイプ。前後の空白と英字の大小を除き `todo`、`unimplemented`、`not implemented`、`not yet implemented` に一致 |
| EL103 | 重複実装の候補 | 関数全体の型、変数の対応、呼び出し先、演算順などが一致。両方の位置を返す |
| EL104 | 転送だけの関数 | 非公開で引数を同じ順に渡す。型や効果の変換、関数値としての利用、再帰、外部への委譲は除外 |
| EL105 | 値を作るだけのテスト | リテラルや関数値を返す、局所関数を宣言するなど、呼び出しも検証も実行しない本体。ヘルパーを呼ぶテストは除外 |
| EL106 | 全ての腕が同じ結果の `match` | ガードなしで 2 腕以上。整数・文字列・Bool の同じ値か同じ参照に限定。別の束縛、呼び出し、途中の処理は除外 |

既定は EL001〜EL006 です。EL101〜EL106 は意図的な処理も含むため、`--review` で確認できます。`--only EL101` のように個別選択もできます。EL006 と EL101 の両方が有効なら、同じ箇所では EL006 を優先します。両分岐が `todo()` だけのときも、EL001 と EL005 の両方が有効なら EL001 を優先します。

EL103 は、演算、呼び出し、分岐、束縛の合計が 3 個以上のトップレベル関数を比較します。引数と局所変数の名前の違いを許します。局所関数、`loop`、レコード更新、分解を伴うラムダ、実験的な `!`・`?` も比較します。N 件の同形実装を見つけたら、最初の定義を参照する N−1 件の指摘を返します。`@test` 自体は対象外です。テスト用ヘルパーは対象ですが、期待値を計算するコードには独立した役割があり得ます。

## AI と CI の扱い

| 指定 | 検査するルール | 終了値 1 にする指摘 |
|---|---|---|
| 指定なし | EL0xx | EL0xx |
| `--review` または `--ai-review` | 差分以外の43種類 | EL0xx |
| `--diff main` | 既定6種類と差分7種類 | EL0xx |
| `--review --diff main` | 全50種類 | EL0xx |
| `--deny-review` | 差分以外の43種類 | 全て |
| `--deny-review --diff main` | 全50種類 | 全て |
| `--only EL103,EL104` | 指定した 2 件 | なし |
| `--only EL103,EL104 --deny-review` | 指定した 2 件 | 両方 |

`--complexity` は各関数の分岐数と最大の深さを追加します。計測を頼むだけでは検査対象や終了条件は変わりません。`--ignore EL002,EL103` は呼び出し側が選んだ例外を除外し、除外数を残します。`--only` とは併用できません。`--limit 20` は指摘の表示件数を絞り、集計と終了値を保ちます。

**0.2.0 からの移行**　既に `--deny-review` を使う CI は、新しい候補でも停止します。従来の範囲を維持するには `--deny-review --only EL001,EL002,EL003,EL004,EL005,EL006,EL101,EL102,EL103,EL104,EL105,EL106` を使えます。新しい検査を段階的に試す場合は、別途 `--review` で一覧を確認してから、必要に応じて `--ignore` を使ってください。

**0** は失敗条件なし、**1** は失敗条件に該当、**2** は検査未完了です。引数・入力・依存・コンパイル・比較基準のエラーは2です。現在のコードがコンパイルできないときは独自検査を実行しません。基準側だけが壊れている場合は、現在側の指摘を残し、基準のエラーを明示します。公式の警告は件数を返し、独自の失敗条件から除きます。

### Git 比較の基準

`--diff main` はローカルの `main` と `HEAD` の共通祖先から、未コミット・未追跡分を含む現在の検査対象までを比較します。`--diff HEAD` はコミット前の確認に使えます。対象は Emela が読み込むモジュールで、差分の行だけに通常の検査を絞る機能ではありません。

Git が必要なのは `--diff` を指定したときだけです。チェックアウトや自動取得はしません。比較元の履歴がない浅いクローン、基準の Pome がない場合、標準入力との併用は終了値2です。リポジトリ外のローカル置換と依存キャッシュは現在のものを使い、参照時に `baseline.external_dependencies` が `true` になります。

`--review` 単独では人向けに差分未実施と表示し、JSON の `active_rules` から差分規則を除きます。`--only` に EL5xx を1件でも含めるときは `--diff` も必要です。`baseline.commit` が実際に比較したコミットです。`related` の `baseline_` で始まる役割はその時点の位置です。ファイルごと削除された場合、現在側の `location` は `null` です。

CI で JSON を保存しても終了値を保つ例です。`EMELA_LINT` にはビルド済みのバイナリのパスを設定し、検査対象のルートで実行します。

```sh
status=0
"$EMELA_LINT" --review --json . > emela-lint.json || status=$?
cat emela-lint.json
exit "$status"
```

`--json` は標準出力に 1 文書を返します。[JSON Schema](docs/report.schema.json) は検査報告と `--list-rules --json` の両方に対応します。`--help` と `--version` はテキストです。

1. AI は最初に `complete` と `exit_code` を読みます。`complete: false`、JSON が読めない状態、実行失敗を成功として扱わないでください。
2. `diagnostics` の `id`、`message`、`hint`、`location` と `related` を確認します。`blocking` が今回の失敗条件です。パスは通常 Pome のルートまたは単一ファイルの親からの相対パスです。行と列は 1 始まりで列は Unicode スカラー値、バイト位置は UTF-8 で 0 始まりです。終端を含みません。位置や範囲が不明なら `null` です。
3. `summary.total` は除外後・表示制限前の件数です。`summary.omitted` があれば表示制限を外して残りも確認します。`ignored` は規則ごとの除外数、`skipped.EL103` は比較を見送った関数数です。`complete: true` でも対応外の構文は残り得ます。
4. 修正時は期待値の根拠を仕様に戻って確認します。テストの削除、結果に合わせた期待値の変更、検査設定の緩和で指摘を消さないでください。修正後は同じ条件で再検査し、`emela check`、利用できる版では `emela lint`、`emela test` も実行します。

## ソースからビルドする

Rust 1.95.0 と Cargo で動作確認しました。初回は Git と crates.io の依存取得が必要です。実行時の Emela フロントエンドはビルド時に固定されます。

```sh
mkdir -p dist
cargo build --release --locked --no-default-features --features emela-0-29
cp target/release/emela-lint dist/emela-lint-0.29
cargo build --release --locked
cp target/release/emela-lint dist/emela-lint
```

- 0.29.3 版は [6368ef0](https://github.com/emela-lang/emela/commit/6368ef09328cc3ebc7cb4a86939706775e00f9fc) に固定しています。
- 既定の開発版は [7054525](https://github.com/emela-lang/emela/commit/705452537322d06b99d1714b9aeb0614c0b1860a) に固定しています。

## 限界と設計資料

検査できるのはコードに表れている事実です。テストの期待値が仕様に合うか、仕様が漏れていないか、著者が AI かどうかは判定できません。EL005 は離れた分岐や `match` の腕を比較しません。EL006 はテスト内の直接の検証とその前の式、`if` の条件、`match` の対象と各腕のガードを調べます。別の関数やラムダは追跡しません。EL103 は部分的に似た処理を拾いません。`with`、効果の別名、`for`、`ensure`、マークアップ、未解決の型など、安全に照合できない関数を見送ります。構文索引の網羅範囲と、各ルールが判定できる範囲は異なります。コードの自動修正は行いません。

[4 言語での実測](docs/SURVEY.md) ・ [初版の設計](docs/DESIGN.md) ・ [追加分の設計と Claude レビュー](docs/REVIEW-0.3.md) ・ [検証手順と結果](docs/VERIFICATION-0.3.md)
