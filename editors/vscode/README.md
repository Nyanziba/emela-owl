# Emela Owl for VS Code

Emela のテストや実装に残った仮実装、重複、条件の矛盾、検証漏れなどを編集中に表示します。Emela の構文解析と型検査はローカルで動きます。AI サービスへの送信、依存のダウンロード、プロジェクトのコード実行は行いません。

## インストール

1. [GitHub Release](https://github.com/Nyanziba/emela-owl/releases/latest) から 実行環境に合う VSIX を選びます。Windows x64 用の `win32-x64.vsix` と Apple Silicon 用の `darwin-arm64.vsix` には解析器が同梱されます。公開済みの Owl 0.6.0 は Emela 0.30.0 開発版と 0.29.3 に対応しています。このソースからビルドした版は Emela 0.30.0 正式版と 0.29.3 に対応しています。外部 CLI を使う場合は `universal.vsix` を選びます。汎用版では[導入手順](https://github.com/Nyanziba/emela-owl/blob/main/docs/INSTALL.md)に従って対象マシンに CLI を用意します。PATH から見つからない場合は、ユーザー設定の `emelaLint.serverPath` に絶対パスを指定します。
2. コマンドパレットで **Extensions: Install from VSIX...** を選び、VSIX を開きます。VS Code 1.85 以降が対象です。
3. 信頼済みのワークスペースで `.emel` または `.emelx` を開きます。Pome では先にプロジェクトが必要とする依存を準備してください。開いているファイルの未保存の内容も検査します。
4. **問題** パネルで `emela-owl` を確認します。ステータスバーに解析器の版が出ます。クリックすると出力を開けます。

以前の Emela Lint と同じ拡張 ID `emela-lint.emela-lint` を使います。更新時もユーザー設定 `emelaLint.*` やコマンド ID を引き継ぎます。旧 CLI を `emelaLint.serverPath` で明示している場合は、その指定が同梱版より優先されます。

公式の Emela 拡張と併用できます。こちらは構文色分けや整形を登録しません。制限モードと仮想ワークスペースでは無効です。リモート接続では、ワークスペースが動くマシンに合った CLI とそのマシンのユーザー設定を使います。

## 診断と修正

```emela
fn ready(active: Bool) { if active { True } else { False } }
```

この例では EL619 が表示されます。クイックフィックスを選ぶと `fn ready(active: Bool) { active }` にできます。候補は EL207 の末尾の一時変数、EL309 の一部の `Option.map`、EL619 の真偽値の冗長な式です。編集バッファで再検査した変更だけを提示し、適用と保存はエディタに任せます。保存時に自動修正を実行する設定は追加しません。

## 設定

| キー | 初期値 | 内容 |
|---|---|---|
| `emelaLint.enabled` | `true` | エディタの検査を有効化 |
| `emelaLint.review` | `true` | 要確認を情報として表示。無効にすると既定の警告が中心になります |
| `emelaLint.frontend` | `0.30.0` | `0.29.3` に切り替え可能。ユーザー設定で指定 |
| `emelaLint.serverPath` | 空 | ユーザー指定の実行ファイルを優先。空の場合は同梱版、次に PATH の `emela-owl` または `emela-owl-0.29` を検索。同じ版の新名が見つからない場合は旧名も検索 |
| `emelaLint.configPath` | 空 | TOML の絶対パス。全フォルダーに同じ設定を適用。ユーザー設定で指定 |
| `emelaLint.official` | `false` | 開発版で公式 lint、0.29.3 で公式 check の警告を表示 |
| `emelaLint.compilerDiagnostics` | `auto` | 公式拡張を検出するとコンパイラの個別エラーの重複を避けます。`show` と `hide` でも選択可能 |

公式警告の診断元は `emela`、独自の診断元は `emela-owl` です。旧名の CLI から起動したときは `emela-lint` と表示します。公式拡張でも同じ警告を表示している場合は `emelaLint.official` を無効のままにしてください。`compilerDiagnostics` は個別エラーの表示だけを制御します。Git 比較と検査除外の監査は CLI で実行します。

実行ファイルと規約ファイルのパスはリポジトリ内の設定から読みません。`serverPath` を指定した場合はその実行ファイルが使う版で固定されます。リポジトリごとに方針が異なる場合はウィンドウを分けるか、CLI の `--config` で指定してください。

## 困ったとき

- **Emela Owl: Show Output** でサーバーの版と起動エラーを確認できます。変更後に **Emela Owl: Restart Language Server** で再起動できます。
- `LINT_INCOMPLETE` が出た場合は、コンパイラエラー、依存、ファイルの同期状態を確認してください。正しい版で `emela check` を実行し、必要ならファイルを開き直します。
- Git 比較や基準ファイルとの比較は CLI で行います。`emela-owl --review --diff HEAD --new-only .` はコミット前の確認に使えます。

## ソースからの検証

Node.js 24.19.0 と npm 11 で検証しました。このディレクトリで `npm ci --ignore-scripts`、`npm test`、`npm run build` を実行します。`npm run package` は VSIX を生成します。`bin/` を空にすると外部 CLI を利用する汎用版です。CLI 同梱版は `bin/` に `emela-owl`、`emela-owl-0.29`（Windows では両方に `.exe` を付与）、`THIRD-PARTY-NOTICES.txt` を用意して `npm run package -- --target win32-x64` または `npm run package -- --target darwin-arm64` を実行します。

実エディタでのテストは `VSCODE_EXECUTABLE` に本体実行ファイル、`EMELA_LINT_BIN` に対象の CLI、`EMELA_LINT_FRONTEND` に `0.29.3` または `0.30.0` を指定して `npm run test:host` を実行します。使い捨てのプロファイルとサンプルに限定して、未保存の変更、診断、修正提案、取り消し、再起動を試します。
