# emela-lint 0.5.0 の検証記録

2026年12月30日、Emela 0.29.3（`6368ef0`）と 0.30.0-dev（`7054525`）で確認しました。比較には、それぞれ Linter が組み込んでいるリビジョンと同じ公式 CLI を使いました。[設計と Claude のレビュー](REVIEW-0.5.md)と[追加した7種類の例と反例](RULES-0.5.md)も参照してください。

## 両版の結果

| 検査 | 0.29.3 | 0.30.0-dev |
|---|---:|---:|
| Rust のテスト、debug | 159 / 159 | 159 / 159 |
| Rust のテスト、release | 159 / 159 | 159 / 159 |
| 公式 `fmt --check`、`check`、`test` が成功した入力群 | 26 / 26 | 26 / 26 |
| その中の公式テスト | 98 / 98 | 101 / 101 |
| `--official` が呼び出す段階 | `check` | `lint` |
| [結果を捨てるテスト](../cases/integration/official/src/lib.emel)を `--official --review` で検査 | EL601 | EL601、W3003 |

[検査用コード集](../cases/README.md)には `.emel` が107ファイル、`.emelx` が4ファイルあります。反例や意図的に型を間違えた入力も含みます。上表の26群は公式の検査を通すために選んだものです。

- [公式連携](../tests/official.rs)では、診断元、終了値、表示上限、独自ルールの絞り込み、修正前後の警告を確認しました。`--deny-official` を付けると公式警告で失敗し、`--deny-review` では独自の要確認で失敗します。解析できない場合は終了値2です。
- [公開 API](../tests/diff/api.rs)では、公開関数の引数名と呼び出し元を同時に変更しました。変更前後はどちらも型検査を通ります。旧版の利用側だけを戻すと E3103 が出て、EL518 がその参照位置を示しました。位置引数で動く例、同名の別関数、入れ子の呼び出し、パターン、型、コールバック、移動や再検査上限による未判定も確認しました。
- [除外の監査](../tests/audit.rs)では、`--ignore` と保存した基準からの除外を確認しました。[期限切れの設定](../cases/integration/audit/expired.toml)は除外2件、指摘 EL701〜EL704 が各1件、[承認済みの設定](../cases/integration/audit/approved.toml)は除外2件、監査の指摘0件でした。Git 比較では、例外や保存基準を同じ差分で追加しても EL515 が出ることを確認しました。
- [検証用スクリプト](../scripts/check-cases.py)で計算式を `n * 2` から `n * 3` に変えました。計算結果を捨てるテストは変更後も成功し、両版で EL601 が出ました。結果を直接検証するテストは意図どおり失敗しました。[送料と割引の例](../examples/simplify.emel)は5か所の修正がプレビューと一致し、修正前後ともテストに成功しました。2回目の修正候補は0件でした。

## 実プロジェクトでの比較

[0.4 の検証](VERIFICATION-0.4.md#実プロジェクトでの比較)と同じ48件の Pome を使いました。実プロジェクトはオフラインで検査し、対象コードを実行せず、ファイルも変更していません。検査中にソースが変わった1件は、同じ入力で比較元の CLI も実行し直しました。

| 結果 | 0.29.3 | 0.30.0-dev |
|---|---:|---:|
| 公式の診断コードごとの件数が対応する公式 CLI と一致 | 48 / 48 | 48 / 48 |
| 既定と `--review` の診断が同じ入力の 0.4.0 と一致 | 48 / 48 | 48 / 48 |
| 検査を完了したプロジェクト | 43 / 48 | 37 / 48 |
| 完了したプロジェクトのファイル数 | 265 | 229 |
| 完了分の独自の警告 / 要確認 | 0 / 105 | 0 / 96 |
| 完了分で `--review --diff HEAD --complexity` が成功 | 43 / 43 | 37 / 37 |
| 複雑度を計測した関数 | 3,521 | 3,075 |

未完了の5件と11件には公式のエラーがあり、指摘ゼロや成功として扱っていません。公式診断の比較はエラーと警告の ID と出現数が対象です。メッセージの整形や表示順は比較から外しました。

Git 管理下で `--official --review --diff HEAD --audit-suppressions --json .` も実行しました。両版で計96件の JSON が第3版のスキーマに適合しました。完了した計80件は、プロジェクト規約の指定が不要な106ルールが有効で、終了値は0でした。残りの16件は終了値2でした。

0.29.3 では Git 差分で見つかった4件のうち、Effect の必須操作の追加1件が EL507 から EL517 に変わり、導出の追加3件は EL507 のままでした。以前の利用側を1ファイル再検査し、その参照に対応するエラーは出ませんでした。EL518 の再検査は同じ Pome 内で最大8ファイルです。外部プロジェクトや実行結果の互換性は判定できません。

## 出力とエディタ

- [JSON 第3版](report.schema.json)に対し、実プロジェクト、検査例、`--list-rules`、全112種類の `--explain`、エラーなど計817件を検証しました。別に両版で日本語、CRLF、ローカル依存、旧テストや除外の変更を組み合わせた8件も確認しました。[SARIF 2.1.0 のスキーマ](https://docs.oasis-open.org/sarif/sarif/v2.1.0/os/schemas/sarif-schema-2.1.0.json)で両版計34件を検証しました。
- 10,000関数に1関数を追加しました。`--review --diff HEAD --limit 1` は10,000件中9,999件を省略し、`--new-only` では既存9,999件を除いた EL505 だけが残りました。表示上限が1件でも、監査は `--ignore` と保存した基準の試験でそれぞれ9,999件の除外を集計しました。
- [汎用 LSP](../tests/lsp.rs)では未保存の文書、UTF-16 の位置、診断の更新と消去、修正候補を確認しました。公式警告は設定で有効になります。除外監査と Git 比較は CLI で実行します。
- [VS Code 拡張](../editors/vscode/README.md)では単体テスト4件が成功しました。汎用版と macOS arm64 同梱版の VSIX を展開し、2つの解析器と組み合わせた4通りの[実エディタ試験](../editors/vscode/test/suite.cjs)が成功しました。再起動、未保存の診断、公式警告、修正の適用と取り消し、ディスク上の元ファイルが変わらないことを確認しました。

## 配布物

4つの配布アーカイブを展開し、両方の CLI でバージョン、ルール一覧、終了値、公式診断、除外監査、JSON、SARIF、修正プレビュー、標準入出力の LSP と修正候補を確認しました。Linux の試験はネットワークを無効にした読み取り専用コンテナ内で実施しました。

| 配布先 | 試験環境 |
|---|---|
| macOS arm64 | Apple Silicon 上で直接実行 |
| macOS x86_64 | Apple Silicon 上の Rosetta |
| Linux arm64 | Docker の Debian bookworm-slim と Ubuntu 24.04 |
| Linux x86_64 | Docker の Debian stable-slim と Alpine 3.20 |

4つの配布先で一時 Git リポジトリも検査し、両版で EL516、EL517、EL518 を確認しました。Linux の Git 比較では Git を含む Alpine イメージを使いました。Intel Mac や個別の Linux 実機での試験は行っていません。

[インストーラーのテスト](../scripts/test_installer.py)は6件が成功しました。破損、版の不一致、途中で切れたスクリプト、既存ファイル、リンク、同時実行、再導入、更新、旧版への切り替えを含みます。[導入手順](INSTALL.md)で案内しているスクリプトは各アーカイブの SHA-256 を固定します。配布元とは別の電子署名や Apple の公証はありません。

## 再実行する

ホストは macOS 26.6.2 arm64 です。Rust 1.95.0、Git 2.54.0、Python 3.9.6、ShellCheck 0.11.0、Node.js 24.19.0、npm 11.17.0、VS Code 1.151.1 を使いました。リポジトリのルートで次のコマンドを順に実行します。Rust の依存を取得した後は Cargo に `--offline` を追加できます。

```sh
cargo fmt --all --check
cargo clippy --locked --no-default-features --features emela-0-29 --all-targets -- -D warnings
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --no-default-features --features emela-0-29
cargo test --locked
cargo test --locked --release --no-default-features --features emela-0-29
cargo test --locked --release
shellcheck -s sh scripts/install.sh.in
python3 -B scripts/test_installer.py -v
```

[ビルド手順](../README.md#ソースからビルドする)で CLI を用意し、`EMELA_029` と `EMELA_NEXT` にそれぞれ対応する公式 CLI のパスを指定します。

```sh
python3 scripts/check-cases.py --emela "$EMELA_029" --lint ./dist/emela-lint-0.29
python3 scripts/check-cases.py --emela "$EMELA_NEXT" --lint ./dist/emela-lint
```

計算式を変える実験だけなら `--mutation-only`、修正前後の確認だけなら `--fix-only` を付けます。公開 API の変更は[一時リポジトリを使う手順](../cases/README.md#以前の利用側を検査する)で確認できます。拡張機能は [VS Code の検証手順](../editors/vscode/README.md#ソースからの検証)を参照してください。

### 配布用ファイルを再検証する

同じ版の4つのプラットフォーム用アーカイブ、2つの VSIX、ソースの tar.gz、検査例の ZIP を `dist/v0.5.0/` に揃えます。[生成用スクリプト](../scripts/release_installer.py)は Cargo のバージョン情報と依存の固定先を確認し、アーカイブのパス、ファイルの種類、必要な3ファイルの有無を調べます。続いて[テンプレート](../scripts/install.sh.in)から `install.sh` を生成し、これを含む9ファイル分の `SHA256SUMS` を作ります。

```sh
python3 -B scripts/release_installer.py dist/v0.5.0
shellcheck -s sh dist/v0.5.0/install.sh
(cd dist/v0.5.0 && shasum -a 256 -c SHA256SUMS)
```

既に `install.sh` と `SHA256SUMS` がある場合は、生成結果と一致しないと停止します。Linux で `shasum` がなければ `sha256sum -c SHA256SUMS` で確認できます。
