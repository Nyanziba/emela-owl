# Emela Owl

AI が書いた変更をレビューに出す前に、**何を検証できていないか、どこに仮実装や重複が残ったか**を調べる Emela 用の独立 CLI です。Emela 本体の構文解析・名前解決・型検査を使います。実行時に AI やネットワークは不要です。対象コードを実行せず、作者を推定しません。ソースを変更する CLI 操作は `--fix` だけです。

**v0.6.0 で名前を Emela Owl に変更し、Windows x64 に対応しました。** 公式の `emela lint` と併用できます。独自の検査は112種類で、既定の警告6種類と任意の要確認106種類があります。`--official` を加えると公式の警告も一度に読めます。[公開 API・検査除外の例と反例](docs/RULES-0.5.md) ・ [0.4 の検査一覧](docs/RULES-0.4.md) ・ [0.3 の検査一覧](docs/RULES-0.3.md)

## インストール

**Emela [v0.30.0 正式版](https://github.com/emela-lang/emela/releases/tag/v0.30.0) や selfhost を使う場合は、[このソースからビルド](#ソースからビルドする)してください。** 配布済みの Owl v0.6.0 は Emela 0.30.0-dev と 0.29.3 を同梱し、`--selfhost` には対応していません。

### Windows x64

Windows PowerShell 5.1 以降で実行します。ZIP を手動で展開する場合は [Windows 版](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/emela-owl-0.6.0-windows-x86_64.zip) の `dist` フォルダーから起動できます。

```powershell
$installer = Join-Path $env:TEMP "emela-owl-$([guid]::NewGuid()).ps1"
curl.exe -qfsSL --proto '=https' --proto-redir '=https' https://github.com/Nyanziba/emela-owl/releases/latest/download/install.ps1 -o $installer
if ($LASTEXITCODE -ne 0) { throw 'Download failed' }
& $installer
$env:Path = "$env:LOCALAPPDATA\Programs\Emela Owl\bin;$env:Path"
emela-owl --version
emela-owl-0.29 --version
```

### macOS・Linux

arm64 と x86_64 に対応しています。

```sh
curl -qfsSL --proto '=https' --proto-redir '=https' https://github.com/Nyanziba/emela-owl/releases/latest/download/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
emela-owl --version
emela-owl-0.29 --version
```

どちらの手順も GitHub Release のスクリプトを実行し、アーカイブの SHA-256 と2つの解析器の版を確認します。上の PATH 設定は現在のシェルだけに有効です。事前の内容確認、オフライン導入、CI での版固定については [導入・更新・削除](docs/INSTALL.md) と [v0.6.0 の配布物](https://github.com/Nyanziba/emela-owl/releases/tag/v0.6.0) を参照してください。

### プロジェクトに合う解析器を選ぶ

| コマンド | 組み込んだ Emela | `--official` の処理 |
|---|---|---|
| `emela-owl` | 0.30.0（このソースからビルドした場合） | 公式 `lint` の警告を含める |
| `emela-owl-0.29` | 0.29.3 | この版で利用できる公式 `check` の警告を含める |

プロジェクトのルートで `emela-owl --official --review .` を実行します。コミット前の公開 API 変更を見るには `--diff HEAD`、検査除外を調べるには `--audit-suppressions` を加えます。

### v0.5.0 からの移行

- 旧コマンド `emela-lint` と `emela-lint-0.29` も引き続き使えます。既存の CI は段階的に移行できます。
- `--config emela-lint.toml` と保存済みの基準ファイルはそのまま使えます。JSON 第3版の診断元と SARIF の `tool.driver.name` は引き続き `emela-lint` です。
- VS Code 拡張は表示名を **Emela Owl** に変更しました。拡張 ID と `emelaLint.*` の設定は引き継ぎます。LSP の独自診断元は新コマンドで `emela-owl`、旧コマンドで `emela-lint` です。
- Git のリモートは `git remote set-url origin https://github.com/Nyanziba/emela-owl.git` で更新できます。旧版のファイルは [v0.5.0](https://github.com/Nyanziba/emela-owl/releases/tag/v0.5.0) に残しています。

## 使う場面から探す

| やりたいこと | 使い方 |
|---|---|
| 公式の警告と EL を同時に読む | `emela-owl --official --review --json .` |
| API を使っていた以前のコードを再検査する | `emela-owl --diff HEAD --only EL516,EL517,EL518 .` |
| 検査を除外した根拠と期限を調べる | [検査除外の監査](docs/RULES-0.5.md#検査除外の監査) |
| コミット前の変更で増えた指摘を調べる | `emela-owl --review --diff HEAD --new-only .` |
| 検出理由と直し方を調べる | `emela-owl --explain EL601` |
| 修正案を確認してから適用する | [`--fix-dry-run` と `--fix`](docs/TOOLING.md#修正案を確認してから適用する) |
| 既存の指摘を記録し、新規分だけを CI で使う | [基準ファイルと SARIF](docs/TOOLING.md#基準ファイルと比較する) |
| 独自の依存ルール、公開範囲、変更範囲を決める | [TOML 設定](docs/TOOLING.md#プロジェクト規約を指定する) |
| 編集しながら確認する | [VS Code 拡張](editors/vscode/README.md) または [汎用 LSP とファイル監視](docs/TOOLING.md#編集中の変更を確認する) |

## まず試す

以下のサンプルは `dist/` と `cases/` があるディレクトリで実行します。正式版 0.30.0 を使う場合は[ビルド手順](#ソースからビルドする)に従ってください。CLI を PATH に追加済みなら、コマンドの `./dist/` を省略できます。

VS Code から使う場合は、コマンドパレットの **Extensions: Install from VSIX...** で Windows x64 では `dist/emela-owl-0.6.0-win32-x64.vsix`、Apple Silicon では `dist/emela-owl-0.6.0-darwin-arm64.vsix` を選びます。どちらも解析器を同梱しています。v0.6.0 の VSIX の初期値は 0.30.0-dev です。0.29.3 を使う場合はユーザー設定の `emelaLint.frontend` を `0.29.3` にしてください。外部 CLI を使う場合は汎用版の `dist/emela-owl-0.6.0-universal.vsix` を選びます。[設定と使い方](editors/vscode/README.md)に詳しい手順があります。

```sh
./dist/emela-owl-0.29 --review examples/before
./dist/emela-owl-0.29 --deny-review examples/after
```

1つ目は警告 6 件と要確認 4 件を出し、終了値は 1 です。2つ目は指摘 0 件、終了値 0 です。どちらも公式の `emela test` では 4 件のテストが成功します。

[修正前のテスト](examples/before/test/checkout.emel)の `Lib.quote(1, False) == 141` は、実際には `140 == 141` です。False を返して正常に終了するので、この間違いでテストは落ちません。EL004 はこの比較の位置と、検証する方法を示します。[修正後のテスト](examples/after/test/checkout.emel)は料金の仕様から求めた期待値を `assert` で確かめます。[今回の検証結果](docs/VERIFICATION-0.6.md)と[前版の検証結果](docs/VERIFICATION-0.5.md)も参照してください。

## AI が書いたテストで何を検証できるか

```emela
pub fn fee(n: Int) -> Int { n * 2 }

@test
fn detached() {
  _ = fee(3)
  expected = 6
  assert expected == 6
}
```

この検証は `fee` の結果を使いません。実装を `n * 3` に変えても成功します。EL601 は捨てた呼び出しに印を付けます。仕様が「入力の2倍」であれば `assert fee(3) == 6` で結果を直接検証できます。

```sh
./dist/emela-owl-0.29 --review cases/advanced/findings
./dist/emela-owl-0.29 --deny-review cases/advanced/near_miss
./dist/emela-owl-0.29 --explain EL601
```

1つ目は要確認36件、2つ目は0件で、どちらも終了値0です。3つ目はソース一式がない環境でも、実際に検査した例と反例を表示します。

## 自動修正を試す

```sh
./dist/emela-owl-0.29 --fix-dry-run examples/simplify.emel
```

[送料と割引を扱う例](examples/simplify.emel)に対して、5か所の差分を表示します。元のファイルは変わりません。[一時コピーへの適用手順](docs/TOOLING.md#修正案を確認してから適用する)では、適用後の修正候補が0件になることも確認できます。

## 検査の境界を試す

[検査用コード集](cases/README.md)は全112ルールに、指摘すべき例とよく似た正常例を用意しています。構文名から例を探すには [Emela 0.29.3](cases/v029/SYNTAX.md) と [0.30.0](cases/next/SYNTAX.md) の索引を使えます。

```sh
./dist/emela-owl-0.29 --review cases/review/findings
./dist/emela-owl-0.29 --deny-review cases/review/near_miss
./dist/emela-owl --ai-review --json --complexity cases/review/next
```

1つ目は0.3 の共通の指摘28件で終了値0、2つ目は指摘0件で終了値0です。3つ目は 0.30.0 の `State`、`Task`、外部リソースの使用例で3件を返します。0.29.3 版では `cases/review/v029` を指定します。差分の7件は[一時リポジトリで比較する手順](cases/README.md#git-の検査を試す)で確認できます。

従来の検査も試せます。

```sh
./dist/emela-owl-0.29 --deny-review cases/common/near_miss
./dist/emela-owl-0.29 --only EL105,EL106 cases/common/findings
./dist/emela-owl-0.29 --review --json cases/common/findings
```

1 つ目は独自の指摘 0 件です。2 つ目は、検証を実行しないテスト 5 件と、全ての腕が同じ単純な値を返す `match` 4 件を表示します。3 つ目は既定の警告 25 件と要確認 25 件を JSON で返し、終了値は 1 です。どちらのビルドでも共通の例を検査できます。

## コンパイラの挙動を再現する

[コンパイラ検査用コード集](compiler-cases/README.md)では、Emela CLI を使って構文・型の診断、整形、JS・Wasm・native の実行結果を調べます。各ファイルは独立した入力です。Python 3.9 以降と検査対象の `emela` を用意してください。

```sh
python3 compiler-cases/verify.py language/ diagnostics/
python3 compiler-cases/verify.py --issue 1634 --targets all
```

1 行目は通常の実行例と診断例を検査します。2 行目は最初に見つかったコンパイラの不具合を再現し、期待と異なる場合に終了値 1 を返します。報告した問題は[Issue と再現例の一覧](compiler-cases/ISSUES.md)から選べます。

## プロジェクトに使う

```sh
./dist/emela-owl-0.29 --review --json /path/to/pome
./dist/emela-owl-0.29 --review --diff main --complexity --json /path/to/pome
./dist/emela-owl-0.29 --only EL103,EL104 /path/to/pome
./dist/emela-owl-0.29 --list-rules
printf '@test\nfn check_price() { 1 == 2 }\n' | ./dist/emela-owl-0.29 --json -
```

- パスを省略するとカレントディレクトリから Pome を探します。プロジェクトのソースとテストを調べます。依存先、core、std は独自の指摘から除外します。
- 単一ファイルを指定すると、そのファイルから import で到達する隣接モジュールも対象になります。`-` は UTF-8 の標準入力を独立した `stdin.emel` として扱います。複数モジュールの変更には Pome のディレクトリを渡してください。
- 依存はローカル置換と既存のキャッシュ（`EMELA_POME_CACHE` または `~/.emela/pomes`）から読みます。必要な依存は検査の前にプロジェクト側で `emela pome install` などで用意します。実験機能は Pome の設定と `--experimental-<name>` に従います。
- `--version` が示す Emela の版をプロジェクトと合わせます。0.30.0 では `EMELA_LIB_DIR` を参照し、0.29.3 では同梱ライブラリを使います。PATH 上の `emela` による自動切替はありません。

## selfhost の asm と専用の標準ライブラリ

`--selfhost ROOT` で、使用するコンパイラと標準ライブラリを明示します。**信頼できる ROOT だけを指定してください。** Node.js で `ROOT/seed/emelac.mjs` を実行します。検査対象のリポジトリからコンパイラを自動選択することはありません。

```sh
# 信頼するコンパイラのルートと検査対象のディレクトリを別々に指定
emela-owl --selfhost ../emela-selfhost --review --complexity ../emela-ir
# 同じルートにコンパイラとライブラリが揃っている場合
emela-owl --selfhost ../emela-ir --review --json --limit 5 ../emela-ir
```

- `emelac test` に `--lib ROOT/lib --opt-profile dev` を渡します。`Pome.toml` の `[build].target = "asm"` を selfhost が解釈し、`Std.Bytes.byte_at` などの関数もそのライブラリで型検査します。出力先は一時ディレクトリです。テスト用バイナリは実行せず、検査後に破棄します。
- 引数にプロジェクトのディレクトリか `Pome.toml` を渡すと、`src/` と `test/` 以下のモジュールを検査します。単独の `.emel` ファイルは独立した Main として扱います。プロジェクト内の別モジュールを import する場合はディレクトリを指定します。
- Owl の検査は同一分岐の EL005 と、`--review` 時の制御フローの複雑さ EL407 です。`--complexity` で各関数の値も表示できます。selfhost からは公式コンパイラの型付き中間表現を取得できないため、ほかの規則は `unavailable_rules` に記録します。差分、修正、公式 lint、監視、LSP との併用はできません。
- JSON では `selfhost.compiler_passed` がコンパイル成功を示します。Owl の構文解析を適用できなかったファイルは `selfhost.syntax_skipped` で確認できます。全ファイルの検査が必要な CI では、この配列が空であることも確認してください。検査環境の不備（SH001）、コンパイル失敗（SH002）、全ファイルの構文解析不可（SH003）は終了値 2 です。
- 実際のコンパイラを使う結合テストは `EMELA_SELFHOST_ROOT=../emela-ir cargo test --locked --test selfhost -- --include-ignored` で実行できます。

## 何が見つかるか

| 0.5.0 の追加分 | 確認する内容 | 代表的な例 |
|---|---|---|
| EL516〜518 | [公開 API の互換性](docs/RULES-0.5.md#公開-api-の互換性) | 公開名の消失、引数ラベルや推論結果の変更、以前の利用側を重ねたときの公式エラー |
| EL701〜704 | [検査除外の監査](docs/RULES-0.5.md#検査除外の監査) | 理由や期限の欠落、期限切れ、上限超過、使われなくなった例外 |

| 0.4.0 の追加分 | 確認する内容 | 代表的な例 |
|---|---|---|
| EL601〜607 | テスト | 結果を使わない検証、本体の式を複写した期待値、到達しない検証 |
| EL611〜619 | 論理と数値 | 範囲矛盾、ゼロ除算、配列の境界、整数の折り返し、引数が変わらない再帰 |
| EL621〜628 | 実装と仕様の食い違い | 引数の取り違え、入力例の特別扱い、並び順と文書の矛盾 |
| EL631〜636 | データの流れ | 検証した値と実際に使う値の違い、上書き、失敗情報の消失 |
| EL641〜649 | Effect とリソース | Task の一部経路での待ち漏れ、Handler の解放漏れと二重解放 |
| EL651〜658 | モジュールと設計 | 許可しない依存、公開範囲、似たレコード、標準ライブラリで書ける処理 |
| EL508〜515 | Git 差分 | ガードの削除、固定値への変更、テストが変わらない分岐追加、検査条件の緩和 |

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

以下は規約ファイルを指定しない Pome での件数です。規約が必要な6件は、[必要な設定](docs/TOOLING.md#プロジェクト規約を指定する)を加えると有効になります。全112件を使うには `--review --diff main --config emela-owl.toml --audit-suppressions` と6種類の設定が必要です。公式の警告はこの件数に含みません。

| 指定 | 検査するルール | 終了値 1 にする指摘 |
|---|---|---|
| 指定なし | EL0xx | EL0xx |
| `--review` または `--ai-review` | 静的検査85種類 | EL0xx |
| `--diff main` | 既定6種類と差分17種類 | EL0xx |
| `--review --diff main` | 静的検査85種類と差分17種類 | EL0xx |
| `--review --diff main --audit-suppressions` | 静的検査85種類、差分17種類、監査4種類 | EL0xx |
| `--deny-review` | 静的検査85種類 | 全て |
| `--deny-review --diff main` | 静的検査85種類と差分17種類 | 全て |
| `--only EL103,EL104` | 指定した 2 件 | なし |
| `--only EL103,EL104 --deny-review` | 指定した 2 件 | 両方 |

`--complexity` は各関数の分岐数と最大の深さを追加します。計測を頼むだけでは検査対象や終了条件は変わりません。`--ignore EL002,EL103` は呼び出し側が選んだ例外を除外し、除外数を残します。`--only` とは併用できません。`--limit 20` は指摘の表示件数を絞り、集計と終了値を保ちます。

**0.4.0 からの移行**　[JSON 第3版](docs/report.schema.json)では公式処理を `official`、旧利用側の検証状況を `api_replay`、検査除外の内訳を `audit` に記録します。[第2版](docs/report-v2.schema.json)と[第1版](docs/report-v1.schema.json)も残しています。保存基準は第1版のままです。`[[exception]]` を追加する前に、CI やエディタも更新してください。0.4 ではその設定を読めません。`--deny-review` を使う CI では、新しい要確認で停止する場合があります。まず `--review` で影響を確認してください。従来の EL507 を個別に読む場合は `--only EL507 --diff main` を使えます。

**公式警告の終了条件**　`--official` は公式警告を表示し、`--deny-official` は表示に加えて終了値1の対象にします。`--deny-review` は独自の要確認にだけ作用します。`--new-only` でも公式警告は表示されます。

**0.2.0 からの移行**　既に `--deny-review` を使う CI は、新しい候補でも停止します。従来の範囲を維持するには `--deny-review --only EL001,EL002,EL003,EL004,EL005,EL006,EL101,EL102,EL103,EL104,EL105,EL106` を使えます。新しい検査を段階的に試す場合は、別途 `--review` で一覧を確認してから、必要に応じて `--ignore` を使ってください。

**0** は失敗条件なし、**1** は失敗条件に該当、**2** は検査未完了です。引数・入力・依存・コンパイル・比較基準のエラーは2です。現在のコードがコンパイルできないときは独自検査を実行しません。基準側だけが壊れている場合は、現在側の指摘を残し、基準のエラーを明示します。公式警告の件数は `compiler_warnings` で確認できます。

### Git 比較の基準

`--diff main` はローカルの `main` と `HEAD` の共通祖先から、未コミット・未追跡分を含む現在の検査対象までを比較します。`--diff HEAD` はコミット前の確認に使えます。静的検査はプロジェクトのモジュールを対象にします。EL513〜515 は依存、変更対象のファイル名と内容、検査設定も比較します。`--new-only` を加えると、変更行の外も含めて新しく発生した指摘だけを返します。

Git が必要なのは `--diff` を指定したときだけです。チェックアウトや自動取得はしません。比較元の履歴がない浅いクローン、基準の Pome がない場合、標準入力との併用は終了値2です。リポジトリ外のローカル置換と依存キャッシュは現在のものを使い、参照時に `baseline.external_dependencies` が `true` になります。

`--review` 単独では人向けに差分未実施と表示し、JSON の `active_rules` から差分規則を除きます。`--only` に EL5xx を1件でも含めるときは `--diff` も必要です。`baseline.commit` が実際に比較したコミットです。`baseline.is_head` が `true` の場合は未コミット分だけを比較しています。`related` の `baseline_` で始まる役割はその時点の位置です。ファイルごと削除された場合、現在側の `location` は `null` です。

CI で JSON を保存しても終了値を保つ例です。`EMELA_OWL` にはビルド済みのバイナリのパスを設定し、検査対象のルートで実行します。

```sh
status=0
"$EMELA_OWL" --review --json . > emela-owl.json || status=$?
cat emela-owl.json
exit "$status"
```

`--json` は標準出力に 1 文書を返します。[JSON Schema](docs/report.schema.json) は検査報告、`--list-rules --json`、`--explain ID --json` に対応します。`--help` と `--version` はテキストです。

1. AI は最初に `complete` と `exit_code` を読みます。`complete: false`、JSON が読めない状態、実行失敗を成功として扱わないでください。
2. `diagnostics` の `id`、`message`、`hint`、`location` と `related` を確認します。`blocking` が今回の失敗条件です。パスは通常 Pome のルートまたは単一ファイルの親からの相対パスです。行と列は 1 始まりで列は Unicode スカラー値、バイト位置は UTF-8 で 0 始まりです。終端を含みません。位置や範囲が不明なら `null` です。
3. `summary.total` は除外後・表示制限前の件数です。`summary.omitted` があれば表示制限を外して残りも確認します。`ignored` は規則ごとの除外数、`skipped.EL103` は比較を見送った関数数、`skipped.EL518` は判定できない利用側ファイル数です。`complete: true` でも対応外の構文は残り得ます。
4. 修正時は期待値の根拠を仕様に戻って確認します。テストの削除、結果に合わせた期待値の変更、検査設定の緩和で指摘を消さないでください。修正後は同じ条件で再検査し、`emela check`、利用できる版では `emela lint`、`emela test` も実行します。

## ソースからビルドする

Rust 1.95.0 と Cargo で動作確認しました。初回は Git と crates.io の依存取得が必要です。実行時の Emela フロントエンドはビルド時に固定されます。

```sh
mkdir -p dist
cargo build --release --locked --no-default-features --features emela-0-29
cp target/release/emela-owl dist/emela-owl-0.29
cp target/release/emela-lint dist/emela-lint-0.29
cargo build --release --locked
cp target/release/emela-owl dist/emela-owl
cp target/release/emela-lint dist/emela-lint
```

- 0.29.3 版は [6368ef0](https://github.com/emela-lang/emela/commit/6368ef09328cc3ebc7cb4a86939706775e00f9fc) に固定しています。
- 既定の 0.30.0 版は [3d7eee3](https://github.com/emela-lang/emela/commit/3d7eee3ac63d50dbd083239ddead5fd4cc35393a) に固定しています。`./dist/emela-owl --version` で組み込んだ Emela の版とコミットを確認できます。

## 限界と設計資料

検査できるのはコードに表れている事実です。テストの期待値が仕様に合うか、仕様が漏れていないか、著者が AI かどうかは判定できません。EL005 は離れた分岐や `match` の腕を比較しません。EL006 はテスト内の直接の検証とその前の式、`if` の条件、`match` の対象と各腕のガードを調べます。別の関数やラムダは追跡しません。EL103 は部分的に似た処理を拾いません。`with`、効果の別名、`for`、`ensure`、マークアップ、未解決の型など、安全に照合できない関数を見送ります。構文索引の網羅範囲と、各ルールが判定できる範囲は異なります。書き込みは `--fix` を指定したときの限定的な修正だけです。EL518 は同じ Pome 内で解決できた以前の参照を使い、変更のあった利用側は1回8ファイルまで再検査します。外部利用者や実行結果の互換性は保証しません。

[0.6 の移行と検証結果](docs/VERIFICATION-0.6.md) ・ [0.5 の設計と Claude レビュー](docs/REVIEW-0.5.md) ・ [0.5 の検証手順と結果](docs/VERIFICATION-0.5.md) ・ [4 言語での実測](docs/SURVEY.md) ・ [初版の設計](docs/DESIGN.md) ・ [0.3 の設計とレビュー](docs/REVIEW-0.3.md) ・ [0.4 の設計と Claude レビュー](docs/REVIEW-0.4.md) ・ [0.4 の検証手順と結果](docs/VERIFICATION-0.4.md)
