# Emela Lint の導入と更新

[GitHub Releases](https://github.com/Nyanziba/emela-lint/releases) で CLI、VSIX、ソースと検査用コードを配布しています。0.5.0 から各 Release の `install.sh` で2つの CLI をまとめて導入できます。プロジェクトで使う Emela に合わせて実行ファイルを選びます。

## ターミナルから導入する

```sh
curl -qfsSL --proto '=https' --proto-redir '=https' https://github.com/Nyanziba/emela-lint/releases/latest/download/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
emela-lint --version
emela-lint-0.29 --version
```

上のコマンドは最新の公開版のスクリプトをダウンロードし、現在のユーザーとして実行します。スクリプトとその取得経路を信頼する必要があります。先に内容を確認したい場合や、CI で版を固定したい場合は次の方法を使います。ダウンロードに失敗したときにも確実に停止させるには、パイプを使わず取得に成功してから実行します。

```sh
url=https://github.com/Nyanziba/emela-lint/releases/download/v0.5.0
curl -qfsSL --proto '=https' --proto-redir '=https' "$url/install.sh" -o install.sh
less install.sh
```

保存したスクリプトの内容を確認した後に実行します。`EMELA_LINT_INSTALL_DIR` には実行ファイルを置くディレクトリを指定できます。

```sh
EMELA_LINT_INSTALL_DIR="$PWD/.tools/bin" sh install.sh
"$PWD/.tools/bin/emela-lint" --version
"$PWD/.tools/bin/emela-lint-0.29" --version
```

- 既定では `$HOME/.local/bin` にインストールします。sudo を使わず、シェル設定を書き換えません。必要に応じて普段使うシェルの PATH に追加してください。
- macOS、Linux の arm64 と x86_64 に対応します。Apple Silicon 上で Rosetta から起動した場合は arm64 版を選びます。Windows ネイティブ用の配布物はありません。
- POSIX sh、curl、gzip 圧縮を扱える tar、`shasum` または `sha256sum` と、`mktemp`、`cmp`、`readlink`、`mv` など通常のシステムコマンドを使います。Linux では `mv -T` が必要です。
- 版とアーカイブの SHA-256 は Release のスクリプト内に固定されています。ダウンロードしたアーカイブを検証し、2つの CLI とライセンス表示だけを取り出し、両方の版を確認してから切り替えます。配布元から独立した電子署名や Apple の公証はありません。
- 検査時に Rust、外部の `emela` コマンド、AI サービスは不要です。プロジェクトの依存は事前に用意してください。`--diff` には Git と比較元の履歴が必要です。

## 配布物を選ぶ

| v0.5.0 の配布物 | 内容 |
|---|---|
| [macOS arm64](https://github.com/Nyanziba/emela-lint/releases/download/v0.5.0/emela-lint-0.5.0-macos-arm64.tar.gz) ・ [macOS x86_64](https://github.com/Nyanziba/emela-lint/releases/download/v0.5.0/emela-lint-0.5.0-macos-x86_64.tar.gz) | 両解析器、ソース、サンプル、汎用 VSIX。arm64 版には CLI 同梱 VSIX も入っています |
| [Linux arm64](https://github.com/Nyanziba/emela-lint/releases/download/v0.5.0/emela-lint-0.5.0-linux-arm64.tar.gz) ・ [Linux x86_64](https://github.com/Nyanziba/emela-lint/releases/download/v0.5.0/emela-lint-0.5.0-linux-x86_64.tar.gz) | 両解析器、ソース、サンプル、汎用 VSIX。CLI は musl を使用 |
| [汎用 VSIX](https://github.com/Nyanziba/emela-lint/releases/download/v0.5.0/emela-lint-0.5.0-universal.vsix) ・ [macOS arm64 同梱 VSIX](https://github.com/Nyanziba/emela-lint/releases/download/v0.5.0/emela-lint-0.5.0-darwin-arm64.vsix) | [VS Code 拡張](../editors/vscode/README.md) |
| [ソース](https://github.com/Nyanziba/emela-lint/releases/download/v0.5.0/emela-lint-0.5.0-source.tar.gz) ・ [検査例](https://github.com/Nyanziba/emela-lint/releases/download/v0.5.0/emela-cases-0.5.0.zip) | ソース一式、または検査例だけを試すための ZIP |
| [SHA256SUMS](https://github.com/Nyanziba/emela-lint/releases/download/v0.5.0/SHA256SUMS) ・ [install.sh](https://github.com/Nyanziba/emela-lint/releases/download/v0.5.0/install.sh) | インストーラーを含む9ファイルの SHA-256 と版固定のインストーラー |

アーカイブを手動で使う場合は、`shasum -a 256 ファイル名` または `sha256sum ファイル名` の結果を同じ Release の `SHA256SUMS` と照合し、展開後の `dist/` から起動します。`emela-lint` は開発版、`emela-lint-0.29` は安定版です。CLI と一緒に `THIRD-PARTY-NOTICES.txt` を保管してください。

## 更新と削除

同じ導入先で再実行すると、確認済みの版へ共通のリンク `.emela-lint/current` を切り替えます。更新に失敗しても、切り替え前の CLI はそのまま使えます。以前の版のデータは `.emela-lint/` 内に残ります。対応する版の `install.sh` を再度実行すると、その版に戻せます。0.4.0 は手動で導入する版です。

- 手動で置いた同名ファイルや異なるリンクがある場合、上書きせず停止します。別の導入先を指定できます。
- 同じ場所で並行実行するとロックで停止します。異常終了で `.emela-lint.install.lock` が残った場合は、インストールが実行中でないことと空のディレクトリであることを確認してから `rmdir` で削除します。
- 削除するには、導入先の `emela-lint` と `emela-lint-0.29` がそれぞれ `.emela-lint/current/` 内の同名ファイルを指していることを確認し、その2つのリンクを削除します。`.emela-lint/owner` が `Nyanziba/emela-lint installer v1` であることを確認してから、不要な版を含む専用ディレクトリ `.emela-lint/` を削除します。
