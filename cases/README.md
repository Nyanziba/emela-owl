# Emela の検査用コード集

全112ルールで「指摘する例」と「よく似ていても指摘しない例」を比較できます。111ファイルのうち、13ファイルは構文の見本、65ファイルは指摘と誤検知の検証用、33ファイルはコンパイラが拒否する入力です。`.emel` と `.emelx` を数えています。

構文から探す場合は **[0.29.3 の索引](v029/SYNTAX.md)** または **[0.30.0 の索引](next/SYNTAX.md)** を開いてください。各 `SyntaxKind` から実際のコード行へ移動できます。

## 最初に試す

展開した `cases` の親ディレクトリで実行します。検査用コードだけの ZIP を使う場合は、`LINT` に手元の Emela Owl 0.6.0 のパスを設定してください。`--review` は要確認を表示し、既定の警告だけで終了値を決めます。`--deny-review` は要確認でも失敗します。

```sh
LINT=./dist/emela-owl-0.29
"$LINT" --deny-review cases/common/valid
"$LINT" --deny-review cases/common/near_miss
"$LINT" --only EL105,EL106 cases/common/findings
"$LINT" --review --json cases/common/findings
"$LINT" --json cases/common/invalid/wrong_type.emel
```

| 対象 | 確かめられること | 終了値 |
|---|---|---:|
| `valid` | 0.29.3 で型検査が通り、独自の指摘も公式の警告も 0 件 | 0 |
| `near_miss` | 44 個の `# keep` のルール指定を含むプロジェクト全体で独自の指摘 0 件 | 0 |
| `findings` を EL105、EL106 に限定 | 関数を返すだけのテストなど 5 件と、全腕が同じ結果の `match` 4 件 | 0 |
| `findings` を `--review` で検査 | 既定の警告 25 件と要確認 25 件。合計 50 件 | 1 |
| `wrong_type.emel` | E3001。未完了を示す `complete` が `false` になり、同じファイルの `todo()` には独自の指摘を出さない | 2 |

`common/findings` の 23 個のテストは、両版の `emela test` で全て通ります。[検証を返すだけの例](common/findings/test/incomplete.emel#L45)では `|| assert False` を呼んでいません。[実行する例](common/near_miss/src/assertions.emel#L52)では `verify()` が検証を実行します。この違いは EL105 で確認できます。

## 0.5 の公式連携と監査を試す

```sh
"$LINT" --official --review cases/integration/official
"$LINT" --official --review cases/integration/clean
"$LINT" --ignore EL001 --config cases/integration/audit/expired.toml cases/integration/audit
"$LINT" --ignore EL001 --config cases/integration/audit/approved.toml cases/integration/audit
```

最初の例は EL601 を出し、0.30.0 では公式 W3003 も表示します。2番目は0件です。続く例は `todo()` 2件を除外します。期限切れの設定で EL701〜704、適切な理由と期限を付けた設定で0件を確認できます。

### 以前の利用側を検査する

```sh
work=$(mktemp -d)
cp -R cases/integration/api/base/. "$work/"
git init -q "$work"
git -C "$work" add Pome.toml Pome.lock src
git -C "$work" -c user.name=Example -c user.email=test@example.invalid -c commit.gpgSign=false commit -qm base
cp cases/integration/api/changed/src/*.emel "$work/src/"
"$LINT" --diff HEAD --only EL516,EL517,EL518 "$work"
cp cases/integration/api/kept/src/*.emel "$work/src/"
"$LINT" --diff HEAD --only EL516,EL517,EL518 "$work"
```

[元の利用側](integration/api/base/src/lib.emel)は `Api.quote(grams: 6)` と書かれています。[変更後](integration/api/changed/src/lib.emel)は `weight:` に直しているため通常の型検査は通ります。最初の差分では非公開化の EL516、引数名変更の EL517、以前の呼び出し位置で E3103 が出る EL518 を確認できます。次の差分は0件です。

## 0.4 の新しい検査を試す

```sh
"$LINT" --review cases/advanced/findings
"$LINT" --deny-review cases/advanced/near_miss
"$LINT" --review cases/advanced/v029
"$LINT" --review --config cases/advanced/policy/emela-lint.toml cases/advanced/policy
"$LINT" --deny-review --config cases/advanced/policy_ok/emela-lint.toml cases/advanced/policy_ok
"$LINT" --explain EL601
```

最初の5行は順に36件、0件、6件、7件、0件で、全て終了値0です。0.30.0 では3行目を `cases/advanced/next` に替えてください。各ルールの確認には `--only EL601` のように ID を指定します。検査に必要な規約が欠けている場合は終了値2です。

| 見るところ | 検出例 | 反例 |
|---|---|---|
| 戻り値が検証に届かないテスト、期待値への複写 | [trust](advanced/findings/src/trust.emel) | [trust](advanced/near_miss/src/trust.emel) |
| 数値範囲、ゼロ除算、添字、再帰 | [logic](advanced/findings/src/logic.emel) | [logic](advanced/near_miss/src/logic.emel) |
| 引数の取り違え、テスト入力の特別扱い | [mistakes](advanced/findings/src/mistakes.emel) | [mistakes](advanced/near_miss/src/mistakes.emel) |
| 値の上書き、失敗の変換、検証と利用 | [values](advanced/findings/src/values.emel) | [values](advanced/near_miss/src/values.emel) |
| Effect の宣言、Handler の範囲 | [effects](advanced/findings/src/effects.emel) | [effects](advanced/near_miss/src/effects.emel) |
| 依存境界、呼び出し、関数数、公開範囲 | [policy](advanced/policy) | [policy_ok](advanced/policy_ok) |

版ごとの [0.29.3](advanced/v029/src) と [0.30.0](advanced/next/src) は、State、Task、外部ハンドルの取得と解放の例です。1つのファイル内に検出例と反例があります。

## 0.3 の検査を試す

```sh
"$LINT" --review cases/review/findings
"$LINT" --deny-review cases/review/near_miss
"$LINT" --review --complexity --json cases/review/v029
```

順に、要確認28件、指摘なし、要確認3件と関数ごとの計測値が返ります。すべて終了値0です。1つ目の `--review` を `--deny-review` に替えると同じ28件で終了値1になります。0.30.0 版では3行目に `cases/review/next` を指定します。

| 主な内容 | 指摘する例 | 指摘しない例 |
|---|---|---|
| 仮実装、再実装、転送、汎用化 | [8件](review/findings/src/quality.emel) | [8件](review/near_miss/src/quality.emel) |
| 期待値と検証経路 | [7件](review/findings/src/oracles.emel) | [7件](review/near_miss/src/oracles.emel) |
| Effect、Handler、型、Option | [6件](review/findings/src/capabilities.emel) | [6件](review/near_miss/src/capabilities.emel) |
| 性能と複雑度 | [7件](review/findings/src/performance.emel) | [7件](review/near_miss/src/performance.emel) |

各版の専用例では、同じファイルに `# expect` と `# keep` を並べています。

| 主な内容 | 0.29.3 | 0.30.0 |
|---|---|---|
| State、Task | [State.run、Task.Group](review/v029/src/lib.emel) | [State、Tasks](review/next/src/lib.emel) |
| 外部リソースの解放 | [0.29.3 の例](review/v029/src/resource.emel) | [0.30.0 の例](review/next/src/resource.emel) |

共通の検査例では `emela test` が9件とも成功しても、同じ実装を期待値の計算に使うテストや、結果を捨てるヘルパーなどが残ります。

## Git の検査を試す

[比較元](review/diff/base/src/lib.emel)を一時ディレクトリにコミットし、先に[検証を保った変更](review/diff/kept/src/lib.emel)、次に[確認が必要な変更](review/diff/changed/src/lib.emel)と[未追跡の関数](review/diff/changed/src/unused.emel)を重ねます。既存のリポジトリの履歴は変更しません。

```sh
work=$(mktemp -d)
git init -q "$work"
cp cases/review/diff/base/Pome.toml "$work/"
cp -R cases/review/diff/base/src "$work/"
git -C "$work" add Pome.toml src
git -C "$work" -c user.name=Example -c user.email=test@example.invalid -c commit.gpgSign=false commit -qm base
cp cases/review/diff/kept/src/lib.emel "$work/src/"
"$LINT" --deny-review --diff HEAD "$work"
cp cases/review/diff/changed/src/*.emel "$work/src/"
"$LINT" --review --diff HEAD "$work"
```

最初の検査は0件です。次の検査では EL501〜EL507 が1件ずつ表示されます。たとえば `increment(9)` の期待値が10から11に変わり、実装側も変更されています。EL504 の位置は現在の期待値、`baseline_expectation` は以前の期待値、`changed_implementation` は現在の関数の宣言です。`--json` でも同じ情報を取得できます。

### 0.4 の Git 比較8種類

別の一時ディレクトリで、テストと引数の検証を維持した変更と、確認が必要な変更を比較します。上の例と別の `work` を使います。

```sh
work=$(mktemp -d)
cp -R cases/advanced/diff/base/. "$work/"
git init -q "$work"
git -C "$work" add -A
git -C "$work" -c user.name=Example -c user.email=test@example.invalid -c commit.gpgSign=false commit -qm base
cp -R cases/advanced/diff/kept/. "$work/"
"$LINT" --diff HEAD --config "$work/emela-lint.toml" --deny-review "$work"
cp -R cases/advanced/diff/changed/. "$work/"
"$LINT" --diff HEAD --config "$work/emela-lint.toml" "$work"
```

[検証を保った変更](advanced/diff/kept/src/lib.emel)は0件です。[確認が必要な変更](advanced/diff/changed/src/lib.emel)は EL508〜515 の8件です。実装以外の変更も [直接依存](advanced/diff/changed/Pome.toml)、[対象外のファイル](advanced/diff/changed/notes.txt)、[上限の緩和](advanced/diff/changed/emela-lint.toml) に分けて表示します。

## 既存の指摘と反例を見比べる

同じ ID の二つのリンクを開くと、判定が変わる箇所を確認できます。件数は `common` 内の指定数です。同じ行に同じ ID が 2 つあれば 2 件です。

| ID | 指摘する例 | 指摘しない例 | 指摘 / 反例 |
|---|---|---|---:|
| EL001 | [Prelude の todo](common/findings/src/stubs.emel#L1) | [同じ名前の局所関数](common/near_miss/src/assertions.emel#L18) | 6 / 3 |
| EL002 | [定数と自分自身を比較](common/findings/test/incomplete.emel#L24) | [NaN を取り得る Float](common/near_miss/src/assertions.emel#L10) | 6 / 8 |
| EL003 | [空のテスト](common/findings/test/incomplete.emel#L6) | [検証をヘルパーに委譲](common/near_miss/src/assertions.emel#L40) | 2 / 1 |
| EL004 | [False を返すだけ](common/findings/test/incomplete.emel#L36) | [検証後に Bool を返す](common/near_miss/src/assertions.emel#L48) | 2 / 1 |
| EL005 | [コメントだけが違う分岐](common/findings/src/branches.emel#L4) | [文字列の中の空白が違う](common/near_miss/src/branches.emel#L2) | 2 / 2 |
| EL006 | [読み取り失敗で検証を飛ばす](common/findings/src/recovery.emel#L19) | [期待する失敗を名前で処理](common/near_miss/src/recovery.emel#L28) | 7 / 3 |
| EL101 | [エラーを全て破棄](common/findings/src/recovery.emel#L9) | [後始末での失敗処理](common/near_miss/src/recovery.emel#L19) | 3 / 5 |
| EL102 | [パイプで渡す仮実装メッセージ](common/findings/src/stubs.emel#L14) | [適用条件を説明するメッセージ](common/near_miss/src/assertions.emel#L28) | 3 / 3 |
| EL103 | [変数を改名したレコード更新](common/findings/src/structure.emel#L7) | [更新先のフィールドが違う](common/near_miss/src/structure.emel#L5) | 7 / 4 |
| EL104 | [引数をそのまま転送](common/findings/src/structure.emel#L15) | [公開 API の境界](common/near_miss/src/structure.emel#L21) | 2 / 4 |
| EL105 | [検証処理を呼ばずに返す](common/findings/test/incomplete.emel#L45) | [検証処理を呼び出す](common/near_miss/src/assertions.emel#L54) | 5 / 4 |
| EL106 | [全ての状態で同じ金額](common/findings/src/branches.emel#L25) | [腕ごとに別の変数を束縛](common/near_miss/src/branches.emel#L15) | 4 / 6 |

## 構文と版の違い

| 読みたい内容 | 例 |
|---|---|
| 演算子、関数型、局所関数、名前付き引数、パイプ、ラムダ、`loop` | [calculation.emel](common/valid/src/calculation.emel) |
| 列挙、パターン、ガード、リスト、タプル、数値表記、複数行文字列と補間 | [values.emel](common/valid/src/values.emel) |
| 不透明型、型引数、制約、トレイト、実装、レコード更新 | [parcel.emel](common/valid/src/parcel.emel) |
| 効果、別名、ハンドラ、初期化と後始末、レイヤー、`with` | [effects.emel](common/valid/src/effects.emel) |
| `fail`、`escape`、実験的な `!`・`?`・`?T?` | [recovery.emel](common/valid/src/recovery.emel) |
| インポート、公開 API、`@entry`、`@export` と外部テスト | [lib.emel](common/valid/src/lib.emel)、[adapter.emel](common/valid/src/adapter.emel)、[public.emel](common/valid/test/public.emel) |
| 0.29.3 の `UInt` と `resume` | [v029/valid](v029/valid/src/lib.emel)、[指摘 2 件](v029/findings/src/old.emel) |
| 0.30.0 の `pure fn`、`by`、`ensure`、`for`、`break`、`dyn handler`、`provide`、`scoped with`、マークアップ | [lib.emel](next/valid/src/lib.emel)、[operation.emel](next/valid/src/operation.emel)、[page.emelx](next/valid/src/page.emelx)、[指摘 5 件](next/findings/src) |

`common` と、使う版に合うディレクトリを選びます。各プロジェクトの `Pome.toml` が実験機能を有効にします。`invalid` は不正な入力を **1 ファイルずつ** 試すためのディレクトリです。[共通 24 件](common/invalid)、[0.29.3 専用 3 件](v029/invalid)、[0.30.0 専用 6 件](next/invalid) を用意しています。

```sh
./dist/emela-owl-0.29 --review cases/v029/findings
./dist/emela-owl --review cases/next/findings
./dist/emela-owl --experimental-markup --json cases/next/invalid/markup_close.emelx
```

0.30.0 の索引には、通常の構文ノード 117 種類、トークン 86 種類、不正入力と構文回復 5 種類があります。[スナップショットの例](next/valid/src/operation.emel#L25)では、`dyn handler` と `provide` で値を保持し、`scoped with` でブロックの残りから読み出します。

0.30.0 で `common/valid` を確認すると、安定化した `option-error-operators` の指定に W2304 が 1 件、[旧ハンドラ構文](common/valid/src/effects.emel)に W4004 が 2 件出ます。[旧構文の例](common/legacy.emel)にある `use Scale` 式は、0.29.3 で W4401、0.30.0 でエラー E4410 になります。[失敗しない式への escape](common/near_miss/src/recovery.emel#L12) の W3201 は意図した公式警告です。

構文の網羅は、固定した 2 版で構文木に現れるノード・トークンの種類について測っています。型や演算の組み合わせ、全ての実行経路、各ルールの検知率はこの数に含めません。

## 例を追加して検証する

ソース一式のルートで次のコマンドを実行します。テストは CLI の JSON と終了値を読み、実際の構文木を走査します。

```sh
cargo test --release --locked --test corpus --test variants --test review --test advanced --test diff -- --nocapture
cargo test --release --locked --no-default-features --features emela-0-29 --test corpus --test variants --test review --test advanced --test diff -- --nocapture
```

- `valid` には型検査が通る例を置きます。通常の構文はこのグループから数え、0.29.3 では `legacy.emel` も含めます。索引の行番号が動いた場合は、上記コマンドの前に `EMELA_LINT_UPDATE_INDEX=1` を付けて各版の索引を更新し、差分を確認します。
- `findings` には指摘範囲の先頭行に `# expect EL001` のように書きます。ファイル名、行、ID、重複数を照合します。表記が文字列やマークアップの本文に現れてもコメント扱いしません。
- `near_miss` には残したい行に `# keep EL103` のように書きます。全ルールの反例が揃っていることとプロジェクト全体の独自の指摘が 0 件であることを確認します。`# keep` は警告を抑制する指示ではありません。
- `invalid` では先頭行を `# error E3001` のようにします。指定したエラーが含まれること、独自診断が混入しないこと、終了値が 2 であることを確かめます。
