# Emela Owl の導入と更新

[GitHub Releases](https://github.com/Nyanziba/emela-owl/releases) からインストーラーまたは OS 別のアーカイブを選べます。どちらにも2つの解析器が入ります。検査時に Rust、外部の `emela` コマンド、AI サービスは不要です。Pome の依存は事前に用意してください。`--diff` には Git と比較元の履歴が必要です。

Emela 0.30.0 正式版と `--selfhost` を使うには[このリポジトリのソースからビルド](../README.md#ソースからビルドする)してください。配布済みの Owl v0.6.0 の既定版は Emela 0.30.0-dev です。`emela-owl --version` で組み込んだ Emela の版を確認できます。

| 使う Emela | コマンド | 移行用の旧名 | `--official` で表示する警告 |
|---|---|---|---|
| 0.30.0 | `emela-owl` | `emela-lint` | 公式 `lint` |
| 0.29.3 | `emela-owl-0.29` | `emela-lint-0.29` | 公式 `check` |

公式の `emela lint` は従来どおり使えます。Emela Owl の実行ファイルには Windows で `.exe` が付きます。

## Windows x64

Windows 11 の Windows PowerShell 5.1 で確認した手順です。管理者権限は不要です。オンライン導入には `curl.exe` を使います。

```powershell
$url = 'https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0'
$installer = Join-Path $env:TEMP "emela-owl-$([guid]::NewGuid()).ps1"
curl.exe -qfsSL --proto '=https' --proto-redir '=https' "$url/install.ps1" -o $installer
if ($LASTEXITCODE -ne 0) { throw 'Download failed' }
Get-Content -LiteralPath $installer
```

取得したスクリプトを確認して、同じウィンドウで実行します。最新版を使う場合は `$url` を `https://github.com/Nyanziba/emela-owl/releases/latest/download` に変更します。

```powershell
& $installer
$bin = Join-Path $env:LOCALAPPDATA 'Programs\Emela Owl\bin'
$env:Path = "$bin;$env:Path"
emela-owl --version
emela-owl-0.29 --version
'fn pending() { todo() }' | emela-owl --review --json -
$LASTEXITCODE
```

最後の例は仮実装の EL001 を返し、終了値は1です。PATH の変更は現在のウィンドウだけに有効です。次回からも使う場合はユーザー環境変数の Path に上の `$bin` を追加します。インストーラーは PATH や PowerShell の実行ポリシーを変更しません。

### 日本語を含むソースをパイプで渡す

Windows PowerShell 5.1 でソースを標準入力から渡すときや JSON を読み取るときは、パイプの文字コードを UTF-8 にそろえます。次の例では `todo()` の先頭が UTF-8 で何バイト目にあるかを確認できます。先頭を0として結果は24です。

```powershell
$OutputEncoding = [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$source = '# 送料' + [char]10 + 'fn pending() { todo() }'
$report = $source | emela-owl --review --json - | ConvertFrom-Json
$report.diagnostics[0].location.start.byte
```

ファイルのパスをコマンドに渡す場合は、CLI が直接ファイルを読みます。日本語や空白を含むフォルダーも利用できます。Emela のモジュール名には `simplify.emel` のような小文字のスネークケースを使います。

### ZIP で使う・導入先を選ぶ

[Windows x64 ZIP](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/emela-owl-0.6.0-windows-x86_64.zip) と [install.ps1](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/install.ps1) を同じ版で保存しておけば、次の手順でネットワークなしで導入できます。`-InstallDir` を省略すると `EMELA_OWL_INSTALL_DIR`、続いて既定の場所が使われます。空または新規の専用フォルダーを指定してください。

```powershell
$zip = '.\emela-owl-0.6.0-windows-x86_64.zip'
Get-FileHash -Algorithm SHA256 -LiteralPath $zip
.\install.ps1 -ArchivePath $zip -InstallDir '.\tools\Emela Owl\bin'
& '.\tools\Emela Owl\bin\emela-owl.exe' --version
```

スクリプトを実行できない環境では ZIP だけで使えます。ハッシュを [SHA256SUMS](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/SHA256SUMS) と照合してから、短いパスに展開してください。サンプルの実行例です。

```powershell
Expand-Archive -LiteralPath .\emela-owl-0.6.0-windows-x86_64.zip -DestinationPath .\owl
Set-Location .\owl\emela-owl-0.6.0
.\dist\emela-owl-0.29.exe --review .\examples\before
.\dist\emela-owl-0.29.exe --deny-review .\examples\after
```

最初は警告6件、要確認4件で終了値1、修正後は0件で終了値0です。CLI と一緒に `dist\THIRD-PARTY-NOTICES.txt` を保管してください。

### Windows での更新と削除

同じ導入先でインストーラーを再実行します。先に CLI と言語サーバーを終了してください。インストーラーは ZIP の SHA-256 と4つのコマンドの版を確認し、同じ親フォルダー内で入れ替えます。前のフォルダーを退避した後、新しいフォルダーを移動できなければ復元を試みます。中断などで `.emela-owl-previous-` から始まるフォルダーが残った場合は内容を確認してください。

- 管理対象外のファイル、変更済みの実行ファイルやライセンス表示、別の導入処理がある場合は停止します。手動展開したフォルダーとは導入先を分けてください。
- 削除時は `.emela-owl.json` の `owner` が `Nyanziba/emela-owl Windows installer v1` であることを確かめます。4つの実行ファイル、`THIRD-PARTY-NOTICES.txt`、管理ファイルだけの専用フォルダーを削除し、自分で追加した Path の項目を取り除きます。

## macOS・Linux

arm64 と x86_64 に対応しています。Apple Silicon で Rosetta から起動した場合は arm64 を選びます。POSIX sh、curl、gzip 圧縮を扱える tar、`shasum` または `sha256sum`、`mktemp`、`cmp`、`readlink`、`mv` などを使います。Linux では `mv -T` が必要です。

```sh
curl -qfsSL --proto '=https' --proto-redir '=https' https://github.com/Nyanziba/emela-owl/releases/latest/download/install.sh | sh
export PATH="$HOME/.local/bin:$PATH"
emela-owl --version
emela-owl-0.29 --version
```

既定では `$HOME/.local/bin` にインストールします。sudo を使わず、シェル設定も変更しません。上の例では最新の公開版のスクリプトをダウンロードしてそのまま実行します。CI で版を固定し、取得失敗時にも確実に停止するには、内容を確認したスクリプトを使い、取得と実行を分けてください。

```sh
set -eu
url=https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0
curl -qfsSL --proto '=https' --proto-redir '=https' "$url/install.sh" -o install.sh
EMELA_OWL_INSTALL_DIR="$PWD/.tools/bin" sh install.sh
"$PWD/.tools/bin/emela-owl" --version
"$PWD/.tools/bin/emela-owl-0.29" --version
```

アーカイブを手動で使う場合は、`shasum -a 256 ファイル名` または `sha256sum ファイル名` の結果を同じ Release の `SHA256SUMS` と照合します。展開後の `dist/` から起動し、CLI と一緒に `THIRD-PARTY-NOTICES.txt` を保管してください。

### macOS・Linux での移行と削除

- v0.5.0 の `install.sh` を使った環境では、同じ場所で新版を実行すると4つのコマンドがそろいます。旧変数 `EMELA_LINT_INSTALL_DIR` も使えます。両方を指定すると `EMELA_OWL_INSTALL_DIR` が優先されます。手動で置いた同名ファイルや別のリンクがあると上書きせず停止します。
- 4つのコマンドは共通のリンク `.emela-lint/current` を参照します。アーカイブの SHA-256 と両方の版の確認後に切り替えます。過去の版も `.emela-lint/` に残ります。[v0.5.0 のスクリプト](https://github.com/Nyanziba/emela-owl/releases/download/v0.5.0/install.sh)を再実行すると旧版に戻せます。v0.4.0 は手動導入です。
- ロックで停止した場合は、他の導入処理が終了していることを確認します。異常終了で `.emela-lint.install.lock` が残った場合は、空のディレクトリであることを確認してから `rmdir` で削除します。
- 削除時は、新旧4つのリンク先が `.emela-lint/current/emela-lint` または `.emela-lint/current/emela-lint-0.29` であることを確認し、そのリンクを削除します。`.emela-lint/owner` が `Nyanziba/emela-lint installer v1` であることを確認してから、不要になった専用ディレクトリ `.emela-lint/` を削除します。

## v0.6.0 の配布物

| 配布物 | 内容 |
|---|---|
| [Windows x64](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/emela-owl-0.6.0-windows-x86_64.zip) | ZIP。両解析器、旧名の実行ファイル、ソース、サンプル、汎用・Windows 用 VSIX |
| [macOS arm64](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/emela-owl-0.6.0-macos-arm64.tar.gz) ・ [macOS x86_64](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/emela-owl-0.6.0-macos-x86_64.tar.gz) | 両解析器、旧名のリンク、ソース、サンプル、汎用 VSIX。arm64 版には CLI 同梱 VSIX も入っています |
| [Linux arm64](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/emela-owl-0.6.0-linux-arm64.tar.gz) ・ [Linux x86_64](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/emela-owl-0.6.0-linux-x86_64.tar.gz) | 両解析器、旧名のリンク、ソース、サンプル、汎用 VSIX。CLI は musl を使用 |
| [汎用 VSIX](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/emela-owl-0.6.0-universal.vsix) ・ [Windows x64 同梱版](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/emela-owl-0.6.0-win32-x64.vsix) ・ [macOS arm64 同梱版](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/emela-owl-0.6.0-darwin-arm64.vsix) | [VS Code 拡張](../editors/vscode/README.md) |
| [ソース](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/emela-owl-0.6.0-source.tar.gz) ・ [検査例](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/emela-owl-cases-0.6.0.zip) | ソース一式、検査例だけの ZIP |
| [SHA256SUMS](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/SHA256SUMS) ・ [install.ps1](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/install.ps1) ・ [install.sh](https://github.com/Nyanziba/emela-owl/releases/download/v0.6.0/install.sh) | インストーラーを含む12ファイルの SHA-256 と版固定のインストーラー |

インストーラーは配布元と取得経路を信頼する必要があります。SHA-256 はダウンロードしたアーカイブとスクリプト内の値が一致することを確認します。配布元から独立した電子署名、Windows のコード署名、Apple の公証はありません。
