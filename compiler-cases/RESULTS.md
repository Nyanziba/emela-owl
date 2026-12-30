# Emela コンパイラ検証記録

2026-12-30 に、[375ファイルの検査用コード](suite.tsv)を Emela の5コミット、各2ビルドで検証しました。既定の最適化では各版に対応する通常の実行例・診断例が全ビルドで一致しました。開発版 `01960e2` では最適化を切った場合も調べ、合計12通りを [MATRIX.tsv](MATRIX.tsv) に収録しています。

[使い方](README.md) · [初回の23件](ISSUES.md) · [追加の15件と生成検査](ROUND2.md)

## 検査範囲と結果

12通りで実施した延べ10,474段階のうち、8,556段階が期待どおり、1,918段階が不一致でした。環境エラーは0件です。前段の失敗で実施できなかった648段階は別に集計しています。

`stable` は 0.29.3、ほかの4つは 0.30.0-dev です。列名は測定時のラベルで、リンク先のコミットに固定しています。`dev` と `release` は Rust で CLI をビルドするプロファイルです。Emela の `--no-opt` は同じバイナリで `test`、`run`、`build` の最適化を切ります。

| 比較表の列 | コミット・ビルド | 最適化 | ファイル | 実施段階 | 一致 | 不一致 | 前段で停止 | 環境エラー | 成功テスト実行数 |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|
| stable-rel | [6368ef0](https://github.com/emela-lang/emela/commit/6368ef09328cc3ebc7cb4a86939706775e00f9fc) release | 既定 | 321 | 757 | 616 | 141 | 39 | 0 | 1714 |
| stable-dev | [6368ef0](https://github.com/emela-lang/emela/commit/6368ef09328cc3ebc7cb4a86939706775e00f9fc) dev | 既定 | 321 | 757 | 593 | 164 | 39 | 0 | 1691 |
| issue-rel | [79250b4](https://github.com/emela-lang/emela/commit/79250b446050a429e76f0cca95785b18ff278268) release | 既定 | 373 | 896 | 736 | 160 | 57 | 0 | 1934 |
| issue-dev | [79250b4](https://github.com/emela-lang/emela/commit/79250b446050a429e76f0cca95785b18ff278268) dev | 既定 | 373 | 896 | 723 | 173 | 57 | 0 | 1922 |
| main-rel | [22a7230](https://github.com/emela-lang/emela/commit/22a72302cb86450905a9000af1c5985b34936459) release | 既定 | 373 | 896 | 736 | 160 | 57 | 0 | 1934 |
| main-dev | [22a7230](https://github.com/emela-lang/emela/commit/22a72302cb86450905a9000af1c5985b34936459) dev | 既定 | 373 | 896 | 723 | 173 | 57 | 0 | 1922 |
| report-rel | [68d9b05](https://github.com/emela-lang/emela/commit/68d9b05c9e0d688a40bf697e95014f682ec5dd85) release | 既定 | 373 | 896 | 736 | 160 | 57 | 0 | 1934 |
| report-dev | [68d9b05](https://github.com/emela-lang/emela/commit/68d9b05c9e0d688a40bf697e95014f682ec5dd85) dev | 既定 | 373 | 896 | 723 | 173 | 57 | 0 | 1922 |
| next-rel | [01960e2](https://github.com/emela-lang/emela/commit/01960e200b05f4651d6c9420c2abb34d2f6a3e27) release | 既定 | 373 | 896 | 736 | 160 | 57 | 0 | 1934 |
| next-dev | [01960e2](https://github.com/emela-lang/emela/commit/01960e200b05f4651d6c9420c2abb34d2f6a3e27) dev | 既定 | 373 | 896 | 723 | 173 | 57 | 0 | 1922 |
| next-rel-plain | [01960e2](https://github.com/emela-lang/emela/commit/01960e200b05f4651d6c9420c2abb34d2f6a3e27) release | `--no-opt` | 373 | 896 | 758 | 138 | 57 | 0 | 1945 |
| next-dev-plain | [01960e2](https://github.com/emela-lang/emela/commit/01960e200b05f4651d6c9420c2abb34d2f6a3e27) dev | `--no-opt` | 373 | 896 | 753 | 143 | 57 | 0 | 1940 |

各ファイルの `check`、整形と再検査をまとめた `fmt`、2つの修正候補を検査する `suggest`、ターゲットごとの実行・ビルドをそれぞれ1段階と数えます。前段の失敗で停止した段階は実施数に含めません。複数の入力やターゲットで同じ問題が再現するため、不一致数は Issue 数と異なります。最後の列にはテストが全件成功した実行について、成功した `@test` の件数を足しています。

- **通常例と診断例**　既定の最適化で、開発版は121ファイル274段階、安定版は104ファイル224段階が一致しました。JS、Wasm、native のそれぞれで開発版は552テスト、安定版は498テストを実行しました。版によって利用できない入力は対象外です。
- **対照例**　既定の最適化で開発版は134ファイル385段階が一致しました。安定版の release では [#1512](https://github.com/emela-lang/emela/issues/1512)、[#1660](https://github.com/emela-lang/emela/issues/1660)、[#1171](https://github.com/emela-lang/emela/issues/1171)、[#1388](https://github.com/emela-lang/emela/issues/1388) で13段階、dev では [#1235](https://github.com/emela-lang/emela/issues/1235) と [#1335](https://github.com/emela-lang/emela/issues/1335) でさらに12段階の差がありました。
- **再現例**　開発版の既定の最適化では、118ファイルのうち release で114、dev で117ファイルに少なくとも1段階の不一致がありました。各列の全件実行は終了値1です。これは既知の問題を含めた結果です。
- **判定記号**　`ok` は期待と一致、`fail(n)` は不一致で括弧内が対象コマンドの終了値、`blocked` は前段で停止、`n/a` は対象バージョン外です。`check` は診断番号も併記します。エラーの必要な入力を無言で受理した場合は `fail(0)` です。修正候補を読み取れず再検査できなかった場合は `fail(no-edit)` と表示します。

通常の実行例だけを一時ディレクトリに複製し、release の `01960e2` と `6368ef0` で個別に2回ずつ整形しました。開発版51ファイル、安定版40ファイルとも元のソースと一致し、整形後の3ターゲットのテストもそれぞれ1,656回、1,494回すべて成功しました。

## 最適化で結果が変わる例

`01960e2` で同じ入力を使って最適化の有無を比べました。下の件数は、既定の結果に対して `--no-opt` を付けたときに変わる段階数です。

| ビルド | 不一致から一致へ | 一致から不一致へ | 変わらない不一致 |
|---|---:|---:|---:|
| release | 32 | 10 | 128 |
| dev | 34 | 4 | 139 |

- [#1666](https://github.com/emela-lang/emela/issues/1666) の[ループ内で配列を取り出す例](regressions/array_small.emel)は Wasm と native でコンパイラが停止します。`--no-opt` ではどちらも合計15を確認できます。[#1655](https://github.com/emela-lang/emela/issues/1655) の[状態の更新](regressions/eager_side.emel)は全ターゲットで0回から期待どおりの3回に変わりました。ほかに [#1634](https://github.com/emela-lang/emela/issues/1634)、[#1636](https://github.com/emela-lang/emela/issues/1636)、[#1637](https://github.com/emela-lang/emela/issues/1637)、[#1396](https://github.com/emela-lang/emela/issues/1396) でも一致する段階が増えました。
- 最適化を切ると [通常例](language/phantom_array.emel) と対照例の [`Holder[Clerk]`](controls/phantom.emel)・[`Item[Int]`](controls/phantom_nested_plain.emel) の native 出力に [#1660](https://github.com/emela-lang/emela/issues/1660) と同じ C の型不一致が現れます。JS では [#1678 の引数に副作用がある例](regressions/interrupt_arg.emel) が失敗します。release ではさらに [#1643](https://github.com/emela-lang/emela/issues/1643) の6段階に不一致があります。
- [#1678](https://github.com/emela-lang/emela/issues/1678) の [`x.send(x.get())`](regressions/interrupt_send.emel) では最適化にかかわらず、JS だけが中断後に値を書き込みます。[引数を先に束縛](controls/interrupt_named.emel)すると3ターゲットとも状態は変わりません。待機や中断に関する6ファイルを release で各条件5回ずつ再実行し、毎回同じ段階の失敗と終了値を確認しました。

## ビルドとバージョンの差

1. [#1634](https://github.com/emela-lang/emela/issues/1634) の[テスト](regressions/subject.emel)と[通常の関数](regressions/direct.emel)は全ビルドで `check` を通ります。安定版はその後も成功します。開発版の既定の最適化では dev は3ターゲットで終了値101、release は JS が成功し、Wasm と native が `expected Never, found Int` で終了値1です。[失敗を先に処理](controls/subject_recovered.emel)すると成功します。
2. 開発版の既定の最適化で dev だけが失敗する13段階の内訳は、[#1643](https://github.com/emela-lang/emela/issues/1643) が10、[#1634](https://github.com/emela-lang/emela/issues/1634) が2、[#1640](https://github.com/emela-lang/emela/issues/1640) が1です。両ビルドで失敗するうち11段階は release の終了値1が dev で101に変わります。
3. [旧ガード構文](controls/guard_upgrade.emel)で W1401 から E1406 への移行、[ensure](diagnostics/key_ensure_fun.emel)・[finally](diagnostics/key_finally_fun.emel)・[instead](diagnostics/key_instead_fun.emel) の関数名で W1001 から E1101 への移行を確認しました。移行中の診断は台帳に選択肢を記録しています。旧ガードは `fmt` で変換でき、再検査も再整形も成功しました。

## 実行環境と再現手順

macOS 26.6.2 arm64、Apple clang 21.0.0、Rust と Cargo 1.95.0、Python 3.9.6、Node.js 24.19.0、Wasmtime 52.0.0 を使用しました。この環境では `emela doctor` が native を利用不可と報告する [#1210](https://github.com/emela-lang/emela/issues/1210) も確認しました。表の native の各段階は実際にビルドまたはテストした結果です。

上表のコミットごとに Emela 本体を用意し、本体のリポジトリ直下で CLI をビルドします。`--offline` を使う場合は先に Cargo の依存物を取得してください。

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false cargo build --locked -p emela-cli
cargo build --locked --release -p emela-cli
```

次に、このコード集のディレクトリから実行します。`src` は各コミットのソースディレクトリ、`label` は順に `stable`、`issue`、`main`、`report`、`next` を指定します。全件実行で不一致を検出した場合にも次へ進み、環境エラーは伝えるようにしています。

```sh
src=/path/to/emela
label=next
for profile in release debug
do
    if [ "$profile" = release ]; then suffix=rel; else suffix=dev; fi
    python3 -B verify.py --emela "$src/target/$profile/emela" --targets all --jobs 3 \
        --json > "$label-$suffix.json" || [ "$?" -eq 1 ] || exit 2
    if [ "$label" = next ]; then
        python3 -B verify.py --emela "$src/target/$profile/emela" --targets all --jobs 3 \
            --no-opt --json > "$label-$suffix-plain.json" || [ "$?" -eq 1 ] || exit 2
    fi
done
```

1ビルドだけで調べる場合は `python3 -B tools/compare.py --column next-rel next-rel.json` で既存の結果と比較できます。`python3 -B tools/compare.py --column next-rel next-rel-plain.json` では最適化による差が表示され、新たな不一致が10段階あるため終了値1になります。

5コミットの結果から全体の比較表を再生成する場合は以下を使います。`cmp` は差がある場合に終了値1を返します。

```sh
python3 -B tools/matrix.py stable-rel.json stable-dev.json issue-rel.json issue-dev.json \
    main-rel.json main-dev.json report-rel.json report-dev.json next-rel.json next-dev.json \
    next-rel-plain.json next-dev-plain.json > measured.tsv
cmp MATRIX.tsv measured.tsv
```

別途、`python3 -B tools/check_labels.py "$src"` で同梱の API 仕様表と標準ライブラリの引数名を照合しました。0.29.3 では32モジュール312関数、0.30.0-dev では33モジュール324関数を比較できました。5コミットとも [#1656](https://github.com/emela-lang/emela/issues/1656) にある `Shape.pattern` と `Shape.format` の第2引数だけが不一致です。表に載っていない関数や型の一致は調べていません。

[生成したパターン・予約語・整形例](ROUND2.md)は上表のファイル数と段階数に含めていません。新しい仕様が採択された場合は、とくに [初回](ISSUES.md) と [追加調査](ROUND2.md) の期待値の注記、[台帳](suite.tsv) を確認してください。
