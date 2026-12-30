# Emela Owl 0.6.0 の検証記録

2026年12月31日、[Emela 0.29.3](https://github.com/emela-lang/emela/commit/6368ef09328cc3ebc7cb4a86939706775e00f9fc) と [0.30.0-dev](https://github.com/emela-lang/emela/commit/705452537322d06b99d1714b9aeb0614c0b1860a) に対して検証しました。Rust は1.95.0です。0.5.0 から解析器のリビジョン、独自の112ルール、既定の終了条件を維持しています。

## 実行環境と自動テスト

| 検査 | 0.29.3 | 0.30.0-dev |
|---|---:|---:|
| Windows 11 x64 の Rust テスト（release） | 162 / 162 | 162 / 162 |
| macOS arm64 の Rust テスト（debug） | 165 / 165 | 165 / 165 |
| macOS arm64 の Rust テスト（release） | 165 / 165 | 165 / 165 |
| 公式 CLI の `fmt --check`、`check`、`test` に通った入力群 | 26 / 26 | 26 / 26 |
| その中の公式テスト | 98 / 98 | 101 / 101 |
| `--official` で確認した段階 | `check` | `lint` |

Windows は RTX 4090 搭載 PC の Windows 11 Pro（ビルド26300）上で `x86_64-pc-windows-gnu` を使ってビルドしました。Git のフック・フィルターの不実行、比較元のシンボリックリンク、修正時のシンボリックリンクを扱う3件は Unix 専用です。ハードリンクを書き換えない試験は両 OS で実行します。

macOS で `cargo fmt --all --check` と両方の解析器に対する `cargo clippy --all-targets -- -D warnings` を実行しました。[検査例](../cases/README.md) の確認には、組み込んだリビジョンと一致する公式 CLI を使いました。

- [公式連携の検査例](../cases/integration/official/src/lib.emel)で独自の EL601 と開発版の公式 W3003 を確認しました。公式の警告だけを失敗条件に加える指定は `--deny-official` です。
- [検証スクリプト](../scripts/check-cases.py)で `n * 2` を `n * 3` に変えると、結果を捨てたテストは両方の計算で成功し、EL601 が残りました。結果を直接確かめたテストは変更後に意図どおり失敗しました。
- [送料の例](../examples/simplify.emel)では、`--fix-dry-run` で示した5か所と `--fix` の変更が一致しました。修正前後に公式テストを通し、再検査で編集候補は0件になりました。

## 改名前の CLI と比較する

公開済み [v0.5.0](https://github.com/Nyanziba/emela-owl/releases/tag/v0.5.0) の実行ファイルと、macOS arm64 用の v0.6.0 を使いました。同じ48件の Pome で、既定、`--review`、`--review --official` の各 JSON を比較しました。対象プロジェクトのコードの実行、ファイルの編集や依存のダウンロードは行っていません。

| 検査 | 0.29.3 | 0.30.0-dev |
|---|---:|---:|
| `tool_version` 以外の全項目が一致 | 144 / 144 | 144 / 144 |
| 検査完了 | 43 / 48 | 37 / 48 |
| 完了分のソースファイル | 265 | 229 |
| 完了分の独自診断 | 105 | 96 |
| 完了分で `--review --diff HEAD --complexity` が成功 | 43 / 43 | 37 / 37 |
| 計測した関数 | 3,521 | 3,075 |

比較の一致件数には、公式のエラーを含む未完了の報告も含みます。終了値2の5件と11件は成功件数に入れていません。`--diff` は別に検証しました。`--config` を指定しない EL515 は新旧両方の名前の規約ファイルを比較します。規約を検査に適用するには引き続き `--config` が必要です。

- v0.5.0 と v0.6.0 で保存した基準を互いに読み込み、[要確認36件](../cases/advanced/findings)すべてを既存のものとして認識しました。既存の EL001 を除外した後、新たに加えた `todo()` は警告になりました。
- [新旧コマンドの試験](../tests/rename.rs)でバージョン表記、JSON、SARIF、基準ファイル、終了値0・1・2を比較しました。機械向けの独自診断元は `emela-lint` です。[LSP の試験](../tests/lsp.rs)では、新旧それぞれの診断元とクイックフィックスを確認しました。
- [JSON 第3版](report.schema.json)に対し、上記の実プロジェクト、検査例、112種類の `--explain`、不正な入力などを含む817件が適合しました。SARIF 2.1.0 は34件を検証しました。

## エディタと配布物

[VS Code 拡張](../editors/vscode/README.md) の単体テストは Windows と macOS の双方で6件すべて成功しました。VS Code 1.151.1 の一時プロファイルを作成し、[実エディタ試験](../editors/vscode/test/suite.cjs)で Emela Owl の表示名、サーバー再起動、未保存の文書、日本語と絵文字を含む UTF-16 の範囲、公式診断、EL619 の提案と適用、取り消しを確認しました。

- macOS では同梱版、汎用版、汎用版での旧 CLI 自動選択、旧名の明示指定をそれぞれ両解析器で試し、計8通り成功しました。汎用版と Apple Silicon 同梱版で0.5.0から実際に更新し、同じ拡張 ID が1つだけ有効でユーザー設定の内容が変わらないことを確認しました。
- Windows では x64 同梱版、汎用版、汎用版での旧名の自動選択を両解析器で試し、計6通り成功しました。v0.5.0 の汎用版から v0.6.0 の同梱版と汎用版にそれぞれ更新し、設定ファイルが変わらず同じ拡張 ID が1つだけ有効なことも確認しました。

Windows で試験後のファイル削除が一度失敗したため、[起動スクリプト](../editors/vscode/test/host.cjs)は一時プロファイルの削除完了を待って成功を報告します。修正候補の問い合わせ中に別の提供元を登録する試験では、Windows と macOS で VS Code によるキャンセルを再現しました。文書の版が変わらない場合だけ、試験側で候補を再取得します。取得した修正の適用は1回です。

### Windows 11 での導入

Windows PowerShell 5.1 の `Expand-Archive` で ZIP を展開し、開発用ツールを PATH に加えていないシェルで4つのコマンドを実行しました。どれも規則一覧は112件でした。警告6件と要確認4件を含む [before](../examples/before) は終了値1、修正後の [after](../examples/after) は0、型エラーを含む標準入力は2です。JSON、SARIF、公式診断と検査除外の監査も照合しました。

- 日本語と空白を含むパスで両解析器を実行し、Git の比較で EL516、EL517、EL518 が同時に出て、作業ツリーの差分が変わらないことを確認しました。
- 同じパスで `simplify.emel` の5か所を修正し、CRLF が維持されました。ハードリンクがある場合は FIX001 で停止しました。モジュール名に使えない `送料.emel` は公式 CLI と同じ E2001 で検査未完了になりました。
- Windows PowerShell 5.1 で標準入力と JSON の文字コードを UTF-8 にそろえ、[日本語を含む入力](INSTALL.md#日本語を含むソースをパイプで渡す)の EL001 が先頭から24バイト目を指すことを確認しました。
- [PowerShell 試験](../scripts/test_windows.ps1)で新規導入、PATH からの起動、相対パスでの再導入に成功しました。壊れた ZIP、別処理のロック、利用者が追加したファイル、変更済みのライセンス表示がある場合には上書きせず停止しました。

### macOS と Linux での導入

macOS は Apple Silicon と Rosetta 上の x86_64、Linux は arm64 と x86_64 の Debian と Alpine コンテナで検証しました。Linux の x86_64 は arm64 ホスト上でのエミュレーションです。各環境で新旧両方の名前から実行し、終了値、JSON、SARIF、LSP の診断と修正候補を確認しました。各アーキテクチャで Git の変更に対する EL516、EL517、EL518 も確認しました。

- アーカイブの取得先をローカルの検証用ファイルに差し替え、4種類すべてで導入と破損時の拒否を確認しました。Rosetta から起動したときの arm64 自動選択と、Intel 版を指定したときの実行は別々に試しました。
- macOS で実際の v0.5.0 の導入先を更新し、旧版に戻して再度更新しました。[配布用の自動テスト](../scripts/test_installer.py)は10件すべて成功しました。

[配布手順](INSTALL.md)にあるファイルの SHA-256 は `SHA256SUMS` に記録しています。診断の正しさやすべての実行環境での動作を保証するものではありません。

## 再実行する

リポジトリのルートで行います。初回は依存の取得が必要です。テスト内で生成する Git リポジトリや編集するサンプルは一時ディレクトリにあります。

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --no-default-features --features emela-0-29 --all-targets -- -D warnings
cargo test --locked
cargo test --locked --no-default-features --features emela-0-29
cargo test --locked --release
cargo test --locked --release --no-default-features --features emela-0-29
shellcheck -s sh scripts/install.sh.in
python3 -B scripts/test_installer.py -v
(cd editors/vscode && npm ci --ignore-scripts && npm test && npm run build)
```

OS 別のアーカイブを展開したルートで、対応する版の公式 CLI を使います。以下のコマンドでは `EMELA_NEXT` と `EMELA_STABLE` にそれぞれのパスを指定します。

```sh
python3 -B scripts/check-cases.py --emela "$EMELA_NEXT" --lint ./dist/emela-owl
python3 -B scripts/check-cases.py --emela "$EMELA_STABLE" --lint ./dist/emela-owl-0.29
```

### Windows x64

Windows 用の [Cargo 設定](../scripts/windows-release.toml)は、DLL のインポートシンボル名にビルドパスが残るのを防ぐため Emela Owl のシンボルを除きます。今回の Windows GNU ツールチェーンでは GNU as と MinGW のリンカーも使用しました。

```powershell
cargo --config scripts/windows-release.toml test --release --locked
cargo --config scripts/windows-release.toml test --release --locked --no-default-features --features emela-0-29
```

[インストーラーの実機試験](../scripts/test_windows.ps1)は、同じ Release の `install.ps1` と ZIP を使います。例ではリポジトリの `dist\v0.6.0` に保存してあります。専用の一時フォルダーだけに導入し、試験後に削除します。

```powershell
.\scripts\test_windows.ps1 -Installer .\dist\v0.6.0\install.ps1 -ArchivePath .\dist\v0.6.0\emela-owl-0.6.0-windows-x86_64.zip
```

### 配布用ファイルの作成と再検証

[配布用スクリプト](../scripts/package_release.py)は、コミット済みのソースにビルド済みファイルを加えます。作業ツリーをクリーンにし、以下を `target/release-input` に用意します。

- `windows-x86_64`、`macos-arm64`、`macos-x86_64`、`linux-arm64`、`linux-x86_64` の各サブディレクトリに対応する `emela-owl` と `emela-owl-0.29` を置きます。Windows だけ両方に `.exe` を付けます。旧名のコマンドは配布時に作られます。
- 直下に全ターゲットの依存のライセンス表示 `THIRD-PARTY-NOTICES.txt` と [VSIX](../editors/vscode/README.md#ソースからの検証) 3点を置きます。ファイル名は `emela-owl-0.6.0-` に `universal.vsix`、`darwin-arm64.vsix`、`win32-x64.vsix` を続けたものです。

```sh
python3 -B scripts/package_release.py target/release-input dist/v0.6.0
```

出力先は新規ディレクトリにします。[生成処理](../scripts/release_installer.py)では、アーカイブ内のパス、実行ファイル、旧名のリンクまたはコピー、Windows の PE ヘッダーを照合します。インストーラーには版、Emela のリビジョン、対象アーカイブの SHA-256 が入ります。

公開済みの配布物だけを検証する場合は、同じ版の全13ファイルを `dist/v0.6.0` にそろえ、次のコマンドを実行します。既存のインストーラーや照合表が再生成したものと異なると処理を止めます。

```sh
python3 -B scripts/release_installer.py dist/v0.6.0
shellcheck -s sh dist/v0.6.0/install.sh
(cd dist/v0.6.0 && shasum -a 256 -c SHA256SUMS)
```

`shasum` のない Linux では `sha256sum -c SHA256SUMS` を利用できます。
