# Emela Lint 0.5 の検査

新たに追加した7ルールはすべて要確認です。通常は確認の材料として表示し、`--deny-review` がある場合だけ終了値1の対象にします。従来の警告6種類は引き続き終了値1の対象です。例のコマンドは CLI を PATH に置き、リポジトリまたは配布アーカイブのルートで実行します。安定版を使う場合は `emela-lint-0.29` に読み替えてください。

## 公式警告を一緒に確認する

```sh
emela-lint --review --official cases/integration/official
emela-lint-0.29 --review --official cases/integration/official
emela-lint --deny-official --json cases/integration/clean
```

[テストの例](../cases/integration/official/src/lib.emel)では `fee(3)` の結果を捨て、定数だけを比較しています。[修正例](../cases/integration/clean/src/lib.emel)では計算結果を直接検証します。

| 実行ファイル | `official.mode` | テストの例で得られる診断 |
|---|---|---|
| `emela-lint` | `lint` | 公式 W3003 と独自の EL601 |
| `emela-lint-0.29` | `check` | 独自の EL601。0.29.3 には公式 lint 段階がありません |
| どちらも公式警告を指定しない場合 | `off` | `--review` で EL601。コンパイルエラーは常に表示します |

開発版は組み込んだ [Emela の lint 処理](https://github.com/emela-lang/emela/blob/705452537322d06b99d1714b9aeb0614c0b1860a/spec/tooling/commands.md#L260-L277) で検査します。公式のコマンドや仕様に独自のルールを追加する必要はありません。`--official` では同じ解析結果を使い、元の警告コード、位置、ラベル、補足を `source = "emela"` で表示します。対象の解析に失敗したときは終了値2になり、追加の解析を省くことがあります。`official.ran` は指定した公式処理を呼び出せたかを示します。

- `--deny-official` は `--official` を含み、公式警告を終了値1の対象にします。EL の要確認には独立して `--deny-review` を指定できます。
- `--only`、`--ignore`、`--new-only`、保存した基準は EL が対象です。現在側の公式警告はそのまま表示します。`--limit` は全診断の表示件数に適用します。
- `--fix` で公式の修正は実行しません。修正前後の両方で、指定した同じ段階の警告を照合します。

## 公開 API の互換性

```sh
emela-lint --diff HEAD --only EL516,EL517,EL518 .
emela-lint --review --official --diff main --json .
```

`HEAD` はコミット前の検査に、`main` はそのブランチとの共通祖先からの比較に使います。コミット後に同じブランチと比較すると `baseline.is_head` が `true` になり、未コミットの変更だけが対象になります。比較元と現在のコードを個別に型検査し、どちらかが壊れているときは互換性の結果を出しません。

| ID | 根拠 | 指摘しない例 |
|---|---|---|
| EL516 | 公開名の消失・非公開化、opaque 化、コンストラクタ、フィールド、列挙子、操作や導出の削除 | 本文だけの変更、非公開関数、テスト専用モジュールの変更 |
| EL517 | 引数の個数、以前のラベルの消失、具体的な型、推論された結果や失敗・Effect の増加、必須メンバーや列挙子の追加 | 型変数の名前だけを変更、制約の緩和、失敗の減少 |
| EL518 | 古い利用側を現在の Pome に重ねたときに、変更した公開 API の参照位置で公式の型検査が失敗 | 引数名を変更した関数を位置引数だけで利用、別モジュールの同名関数、関係のない診断 |

[元の API](../cases/integration/api/base/src/api.emel)は `quote(grams: Int)` です。[変更後](../cases/integration/api/changed/src/api.emel)に `quote(weight: Int)` とし、[利用側](../cases/integration/api/changed/src/lib.emel)も同時に修正すると、単独の型検査は通ります。この差分では `legacy` の非公開化に EL516、ラベル `grams` の消失に EL517、以前の `Api.quote(grams: 6)` で発生する E3103 に EL518 が出ます。[公開名とラベルを維持した例](../cases/integration/api/kept/src/api.emel)ではいずれも出ません。

### 判定の読み方

- EL507 はより広い署名変更です。具体的な EL516 または EL517 を表示するときは同じ宣言の EL507 を省きます。`--only EL507` では型の一般化や制約の緩和も含む変更を確認できます。`--ignore EL517` で具体的な説明を除外しても、EL507 が選択されていれば一般的な説明が残ります。
- 型はモジュール、名前、型引数などから照合します。具体的なコールバックでは、以前許可した Effect を許可しなくなる方向に注意します。戻り値として渡す関数は逆方向です。未確定の型、開いた Effect 集合や複雑な型の置換は一般的な変更として扱う場合があります。
- EL518 は同じ Pome 内の別モジュールで、比較元の名前解決を使います。関数値、型、パターン、コンストラクタ、import、列挙型の網羅性にも対応します。入れ子の呼び出しはエラーを含む最も内側の参照を優先します。ひとつの参照に複数のエラーがあればコードをまとめます。`baseline_reference` は以前の参照、`baseline_definition` は以前の宣言です。現在のファイルがないときに現在側の行番号を作ることはありません。
- 現在の検査で読んだソースと依存をメモリに固定し、変更された利用側を1ファイルずつ入れ替えます。テストの実行や作業ツリーへの書き込みはありません。旧コードが現在の環境で失敗したという観測です。すべての外部利用者や実行結果の互換性は保証しません。

### EL518 の未判定

JSON の `api_replay`、SARIF の `runs[0].properties.apiReplay` で確認できます。単一ファイルと Git 比較を実行していない場合は対象外です。`complete: true` でも未判定が残る場合があります。

| 項目 | 意味 |
|---|---|
| `candidates` | 変更した公開 API の参照があった利用側のファイル数 |
| `unchanged` | 内容が同一で、現在側の通常の型検査を通過した数 |
| `replayed` / `limit` | 再検査した数と上限。相対パス順に最大8ファイル。メモリ上の現行版も最初に確認します |
| `failed` | 変更対象の参照に対応するエラーが出たファイル数。EL518 の件数と異なる場合があります |
| `unassessed` / `details` | 判定できなかったファイル数とパス別の理由。別のエラーが混在するファイルは再検査数や失敗数にも含まれます |

理由は `moved_or_deleted`（旧パスがない）、`budget_exhausted`（上限超過）、`other_errors`（関係を特定できないエラー）、`snapshot_unavailable`（固定した入力での再検査を確認できない）です。未判定だけでは終了値は変わりません。

## 検査除外の監査

`--audit-suppressions` を指定するか、`--config` で `[[exception]]` を含むファイルを指定すると、要確認も含めて検査し、実際の除外状況を集計します。`[[exception]]` は理由や期限の記録です。この設定だけでは指摘を隠しません。

```sh
emela-lint --audit-suppressions --ignore EL001 cases/integration/audit
emela-lint --ignore EL001 --config cases/integration/audit/expired.toml cases/integration/audit
emela-lint --ignore EL001 --config cases/integration/audit/approved.toml cases/integration/audit
```

[例のコード](../cases/integration/audit/src/lib.emel)には `todo()` が2件あります。最初のコマンドは未承認の除外を、次は[期限切れの例](../cases/integration/audit/expired.toml)の4つの問題を表示します。最後は[理由、期限、上限を指定した例](../cases/integration/audit/approved.toml)で、除外2件と監査の指摘0件を確認できます。`--ignore EL001` を外すと元の警告2件が出ます。

| ID | 確認する内容 |
|---|---|
| EL701 | 一致する例外がない、理由が空白、有効期限がない |
| EL702 | UTC の有効期限を過ぎた。当日は有効 |
| EL703 | 実際に抑制した件数が `max_count` を超えた |
| EL704 | 対象範囲を検査した結果、該当する指摘がない。`--ignore` を使わなかっただけでは未使用としません |

### 例外の書き方

```toml
[[exception]]
via = "ignore"
id = "EL001"
path = "src/lib.emel"
reason = "外部サービス移行中の仮実装。追跡番号 42"
expires = 2027-03-31
max_count = 2
```

`path` は Pome 内のファイル1つを示す相対パス、`max_count` は正の整数です。絶対パス、親参照、ワイルドカード、重複する例外は拒否します。`via = "ignore"` の例外は ID とファイルで照合します。`via = "baseline"` の場合はさらに2項目を指定します。

1. `emela_revision` には保存基準の先頭にある40桁のリビジョンを使います。
2. `fingerprint` には対象の `entries` 内の64桁の値を使います。同じ ID でも別の構文の許可には使えません。

両方とも小文字の16進文字列です。保存基準は `--baseline FILE --new-only` で実際に抑制したときに監査します。`--diff main --new-only` だけの既存分抽出、表示上限、公式警告は除外に数えません。

### AI が変更した例外も比較する

```sh
emela-lint --audit-suppressions --config emela-lint.toml --diff main \
  --baseline lint-baseline.json --new-only --official --json .
```

例外を同時に追加すれば EL701 が出ないことがあります。そこで EL515 は、Git の共通祖先と比べた新しい例外、対象の拡大、期限延長、上限緩和、全削除、基準件数の増加も知らせます。新規の基準ファイルは全件が増加分です。**CI では `--audit-suppressions` を明示し、`--diff` に変更前の履歴を渡してください。** 同じコミットに承認記録を追加しただけではレビューを終えたことになりません。変更前後のファイルを比較できたかは `audit.policy_compared` と `audit.baseline_compared` で確認します。

- JSON の `audit.entries` に経路、ID、ファイル、一致数、除外数、理由、期限、上限、状態と指摘 ID を記録します。理由は報告書にも含まれるので秘密情報は書かないでください。未実施のルール、別の解析器向けの基準、一部を省略した検査、検査範囲にないファイルは `unassessed` として扱います。
- EL701〜704 は `--ignore` と保存基準で隠せません。監査中は EL515 も除外できません。`--only` は対象選択です。監査だけを選ぶ場合も、集計用に元の規則を実行します。`--only` と `--ignore` は併用できません。
- `--limit` は表示だけを制限します。監査は表示を制限する前に集計します。監査の指摘によって元の除外が取り消されることはありません。CI で監査を失敗条件にするには `--deny-review` を加えます。
