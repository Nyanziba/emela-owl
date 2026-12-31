# Emela Owl を編集と CI に使う

例は対象 Pome のルートで、手元の版に合う `emela-owl` が PATH にあるものとします。[このソースからビルド](../README.md#ソースからビルドする)すると、`dist/emela-owl` は 0.30.0、`dist/emela-owl-0.29` は 0.29.3 になります。配布済みの Owl v0.6.0 は既定で 0.30.0-dev を使います。[Windows・macOS・Linux の導入と更新](INSTALL.md)も参照してください。

## 最初の検査

```sh
emela-owl --version
emela-owl --review --json .
emela-owl --explain EL601
emela-owl --list-rules --json
```

`--review` はすべての利用可能な検査を選びます。通常の警告は6種類です。意図的な実装も含む候補には `review` を付け、`--deny-review` が指定されたときだけ失敗条件に加えます。`--ai-review` は `--review` と同じです。

AI に修正させる場合は、最初に `complete`、`exit_code`、`active_rules`、`unavailable_rules`、`skipped` を読みます。`ignored` は `--ignore` で除外した指摘の件数です。検査できなかった入力を成功と扱うと、壊れた変更まで通してしまいます。

Pome 全体を `--review` で検査すると、設定なしで85種類、さらに `--diff HEAD` を指定すると102種類が対象になります。下の規約例にある6種類の設定を指定すると108種類、`--audit-suppressions` を加えると全112種類が対象です。`unavailable_rules` は必要な入力が欠けた規則があるときだけ出力されます。

| 終了値 | 意味 | 確認すること |
|---|---|---|
| 0 | 失敗条件に当たる指摘なし | `review` も読み、意図を確認 |
| 1 | 失敗条件に当たる指摘あり | `blocking`、位置、根拠、修正のヒント |
| 2 | 検査や操作が未完了 | 入力、版、型、依存、比較元、設定、書き込みエラー |

## 公式の警告と除外の扱い

```sh
emela-owl --review --official --json .
emela-owl --review --deny-official --diff main .
emela-owl --deny-review --audit-suppressions --diff main --config emela-owl.toml .
```

`--official` は 0.30.0 で公式 lint、0.29.3 で公式 check の警告を `source = "emela"` として表示します。公式警告で失敗するのは `--deny-official` を指定したときです。独自の要確認の扱いは `--deny-review` で指定します。通常の EL の絞り込みや保存基準で公式警告は隠れません。

`--audit-suppressions` は `--ignore` と `--baseline FILE --new-only` による実際の除外を数えます。`--config` で `[[exception]]` を読み込んでも監査が有効になります。例外自体は指摘を除外しません。監査の EL701〜704 は基準や `--ignore` で除外できず、監査中は EL515 も除外できません。[例外の設定と CI での検証](RULES-0.5.md#検査除外の監査)を参照してください。

## 基準ファイルと比較する

0.5.0 で保存した基準ファイルも使えます。JSON の診断元 `emela-lint`、指摘の識別方法、SARIF の `tool.driver.name` は継続しています。旧ファイルの名前変更は不要です。

既に指摘があるプロジェクトで、今回増えた問題を知りたい場合に使います。

```sh
emela-owl --review --write-baseline emela-owl-baseline.json .
emela-owl --review --baseline emela-owl-baseline.json --json .
emela-owl --deny-review --baseline emela-owl-baseline.json --new-only .
```

1行目は基準の作成または更新です。警告があれば保存に成功しても終了値1です。2行目は新規と継続の両方を表示して、通常どおり終了値を決めます。3行目は継続分を表示と失敗条件から除外します。基準の更新は、変更内容を確認したうえで別の操作として行います。

- [基準ファイル](baseline.schema.json)には解析器の版、ルール ID、構文に基づく識別子、重複件数だけを保存します。入力ソースは含めません。対象は現在選択している静的検査です。比較時は `--ignore` と未選択の検査を除外し、部分更新時は既存ファイル内のそれらの記録を残します。
- 同じ Pome、対象パス、版、設定で比較します。識別子には通常、ファイルの相対パス、所属する関数、指摘箇所と関連箇所の構文を使います。行の移動やコメントだけの差異に強く、同一箇所の件数が増えれば増分が残ります。改名、ファイル移動、式の変更は新規と解消になる場合があります。1つの基準を複数プロジェクトに共用しないでください。
- `comparison` の `new`、`existing`、`resolved` は新規、継続、解消の件数です。`unassessed` は一部の関数を比較できなかった規則で、解消を確認できない件数です。`suppressed` は `--new-only` による抑制数です。`diagnostics[].status` には `new` または `existing` を返します。
- 比較と基準保存は `--limit` より先です。`summary` は抑制後・表示制限前の集計です。`summary.omitted` は表示制限だけで隠れた件数です。
- 型検査に失敗した場合は以前の基準を更新しません。異なる解析器の版、不正な形式、重複キー、0件の記録は終了値2です。基準ファイル以外の既存データを上書きしません。
- Git 比較の指摘、コンパイラと CLI のエラーは基準で除外できません。`--diff` と `--baseline FILE --new-only` を併用した場合は、静的検査を FILE と比較し、変更の検査を Git の共通祖先と比較します。リポジトリ内で FILE が受け入れる既存件数の増加は、新規に追加したファイルも含めて EL515 の確認対象です。

## Git と比較する

```sh
emela-owl --review --diff HEAD --new-only .
emela-owl --review --diff main --complexity --json .
emela-owl --only EL508,EL509,EL510,EL511,EL512 --diff main .
```

保存済みの基準を指定しない `--new-only --diff REF` は、HEAD と REF の共通祖先でも同じ静的検査を実行します。指定した設定を両側で使います。追加行だけを抜き出す方法では見つからない既存箇所の新しい問題も比較できます。ローカルで参照できる履歴が必要です。取得やチェックアウトは行いません。

テストがどの関数を直接・間接に呼ぶかを調べ、変更した分岐まで届きそうなテストが変わったかを確認します。入力が全ての分岐を実際に通過したかまでは分かりません。指摘を見たら、追加した入力条件で `emela test` を実行してください。

[公開 API の互換性検査](RULES-0.5.md#公開-api-の互換性)は、EL516 で削除や公開範囲の縮小、EL517 で署名変更の理由、EL518 で以前の利用側に出た公式エラーを示します。`api_replay.unassessed` は判定できなかったファイル数です。対象 Pome で変更のあった利用側は相対パス順に最大8ファイルまで再検査します。`baseline.is_head` が真なら、比較しているのは未コミットの変更だけです。

## プロジェクト規約を指定する

`--config FILE` で TOML ファイルを明示します。以下はアプリケーション向けの設定例です。各上限はプロジェクトに合わせて調整してください。

```toml
review = true
application = true
max_module_functions = 45
max_coupling = 6
max_public_functions = 18
max_added_dependencies = 2
forbid_calls = ["Store.read"]
allowed_paths = ["src/", "test/", "Pome.toml", "Pome.lock", "emela-owl.toml"]

[[deny_imports]]
from = "Domain"
to = "Store"
```

```sh
emela-owl --review --config emela-owl.toml .
emela-owl --review --config emela-owl.toml --diff HEAD --json .
```

| 検査 | 設定 | 判定 |
|---|---|---|
| EL651 | `deny_imports` | 指定したモジュール間の import |
| EL652 | `max_module_functions` | モジュール内の関数数が上限を超える |
| EL653 | `max_coupling` | 1関数から参照する呼び出し先モジュール数が上限を超える |
| EL654 | `application = true` と `max_public_functions` | アプリ内の別モジュールから使われていない公開関数数が上限を超える |
| EL658 | `forbid_calls` | 完全なモジュール名で指定した関数の呼び出し |
| EL513 | `max_added_dependencies` | 新規の直接依存が上限を超える。未設定の上限は2 |
| EL514 | `allowed_paths` | プロジェクト内で対象外のファイルを変更 |
| EL515 | 変更前の TOML と現在の TOML | 上限の緩和、禁止事項や設定の削除、例外の追加・期限延長、保存基準の拡大など |

ファイル名はプロジェクトルートからの相対パスです。ディレクトリは末尾に `/` を付けます。ワイルドカードや `..` は使えません。EL514 は追跡対象の削除、移動前後、無視されていない未追跡ファイルも確認します。Git の外部 diff やフィルタの実行を避けるため、ファイルと Git オブジェクトを直接比較します。

`--config` を省略した場合、EL515 は `emela-owl.toml` と旧名の `emela-lint.toml` を調べます。明示した場合は指定したパスだけが対象です。比較のために読んだ設定で検査内容を変更することはありません。`--config` は書き込み、抑制、終了条件を有効にできません。未知のキーや不正な値、`--only` で指定した検査に必要な設定の欠落は終了値2です。`--review` で一括選択したときは利用できない検査と理由を `unavailable_rules` に表示します。

## 修正案を確認してから適用する

```sh
emela-owl --fix-dry-run --json src/lib.emel
emela-owl --fix --only EL207,EL309,EL619 src/lib.emel
emela-owl --review --diff HEAD --new-only .
```

同梱の[送料と割引の例](../examples/simplify.emel)を試す場合は、配布物を展開したディレクトリで次を実行します。入力は一時ディレクトリにコピーします。

```sh
work=$(mktemp -d)
cp examples/simplify.emel "$work/"
./dist/emela-owl-0.29 --fix-dry-run "$work/simplify.emel"
./dist/emela-owl-0.29 --fix "$work/simplify.emel"
./dist/emela-owl-0.29 --fix-dry-run "$work/simplify.emel"
```

最初のプレビューは5か所です。適用後のプレビューは0か所です。公式テストが通ることも含めて確かめるには[検証用スクリプト](VERIFICATION-0.6.md#再実行する)の `--fix-only` を使います。

両方の修正コマンドは `--review` を含みます。`--fix-dry-run` はディスクに変更を加えず、変更前の診断と終了値を返します。`--fix` は適用した後の診断と終了値を返します。対象は引数のファイルまたはディレクトリに含まれるプロジェクトの `.emel` です。依存先やテストモジュール、`@test`、検証を含む関数、編集範囲にコメントがある行、合成された式などは除外します。

| 対象 | 許可する例 | 見送る例 |
|---|---|---|
| EL207 | 関数内のただ1つの束縛を直後に返す場合に、単純な右辺を直接返す | 型注釈、関数呼び出し、変数での除算 |
| EL309 | 標準の `v.map(\|x\| x)` で元のローカル変数 `v` を使う | 任意の `match` の削除、同名の独自関数 |
| EL619 | `if b { True } else { False }` と `!(!b)` を元の条件に戻す | 条件内の関数呼び出し、真偽の反転 |

型検査に成功した編集案について、元の署名、公式警告、独自の指摘、検査の省略、修正対象の減少を確認します。`--only` や `--ignore` を指定しても、修正の検証には全ての利用可能な静的検査を使います。危険な変化、範囲の競合、2回目にさらに編集が必要な場合は適用を中止します。仕様とテストの期待値を推測して変更することはありません。

JSON の `fixes` は、変更箇所数 `changes`、変更前後の指摘数 `before` と `after`、対象 `files`、書き込み済みの `written`、差分 `patch` を返します。差分にはソースの抜粋を含みます。ログの公開範囲に注意してください。

書き込み前に元の内容を照合します。シンボリックリンク経由のファイルと、Windows・macOS・Linux で複数のハードリンクがあるファイルは変更しません。各ファイルを同じディレクトリに用意してから置き換えます。複数ファイル全体の一括ロールバックは行いません。途中で失敗した場合は終了値2と `written` を確認してください。並行編集を避け、適用後は差分を確認して公式のテストを実行してください。

修正コマンドは標準入力、`--diff`、基準ファイルの作成・比較、`--watch`、`--sarif`、`--lsp` と同時に指定できません。

## SARIF で CI に渡す

```sh
status=0
emela-owl --review --diff main --new-only --sarif . > emela-owl.sarif || status=$?
exit "$status"
```

出力は SARIF 2.1.0 です。`warning` は既定の警告と有効にした公式警告、`note` は要確認、`error` は検査自体の失敗を表します。`--deny-review` でも重要度は維持し、`properties.blocking` と終了値で失敗条件を示します。`invocations[].executionSuccessful` は検査が完了したかを表します。

`runs[0].properties` の `official`、`audit`、`apiReplay` で公式処理と除外、再検査の状況を確認できます。パスは通常プロジェクト相対です。リポジトリ直下が Pome でない場合は、取り込み側のソースルートと一致させます。位置は1始まりの Unicode コードポイントです。過去の箇所は `properties.historicalLocations` に入れます。削除されたソースや位置を特定できないエラーには現在の行の注釈が付きません。外部へのアップロードは CLI の機能に含みません。[GitHub の SARIF 対応範囲](https://docs.github.com/en/code-security/code-scanning/integrating-with-code-scanning/sarif-support-for-code-scanning)を参照してください。

## 編集中の変更を確認する

```sh
emela-owl --watch --review .
emela-owl --watch --review --official --audit-suppressions --json-lines --config emela-owl.toml .
emela-owl --lsp --review --official
```

`--watch` は開始時に1回検査し、その後はソース、テスト、Pome 設定・ロックファイル、ローカル置換のソース、明示した規約・基準ファイルの内容を定期的に確認します。Pome の外で単一ファイルを指定したときは、import 先になり得る同じディレクトリの `.emel` と `.emelx` の変更も監視します。型エラーや設定エラーは次の編集で再検査します。`--json-lines` は1回分の結果を1行ずつ返します。終了は Ctrl-C です。監視と Git 比較は別に実行します。`--watch` で `--new-only` を使うには `--baseline FILE` を指定してください。

汎用エディタは [LSP 3.17](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/) の標準入出力で `emela-owl` を起動し、引数を `["--lsp", "--review"]` に設定します。公式警告も必要なら `"--official"` を加えます。`.emel`、`.emelx`、`Pome.toml`、`Pome.lock` のローカルファイルに対応します。CLI の JSON と異なり、LSP の位置は0始まりで UTF-16 の単位です。

- 未保存の内容はメモリ上で重ねて再検査します。文書を閉じると該当ファイルの診断を消去します。全体・差分の同期と `workspace/didChangeWatchedFiles` に対応します。
- 既定ではコンパイラの診断を含めます。公式サーバーを併用する場合は初期化時に `initializationOptions.compilerDiagnostics` を `false` にすると、個別のコンパイラエラーを隠します。明示した公式警告は残ります。
- 初期化時の `capabilities.experimental.emelaOfficial` は `off`、`check`、`lint` のいずれかです。`emelaSuppressionAudit` は `false` です。LSP は Git 比較や除外の監査を実行しません。除外の監査は CLI または `--watch` で実行します。監視中は UTC の日付が変わったときも期限を判定し直します。
- バージョン付きの編集とコードアクションに対応するクライアントには、再検査を通った1件の編集を `quickfix` として返せます。LSP サーバーは書き込みません。
- [VS Code 拡張のインストールと設定](../editors/vscode/README.md)では実行ファイルの選択、信頼済みワークスペース、公式拡張との併用について説明しています。
