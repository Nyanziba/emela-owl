# Emela コンパイラ検証記録

2026-12-30 に、[227ファイルの検査用コード](suite.tsv)を3コミットの dev と release で検証しました。バージョンに対応する通常の実行例と診断例は6ビルドすべてで期待どおりです。0.30.0-dev では対照例もすべて通り、不一致は[新規23件と既存2件の再現例](ISSUES.md)に限られました。

## 検査範囲と結果

| [比較表](MATRIX.tsv)の列 | Emela | 対象ファイル | 実施した段階 | 一致 | 不一致 | 前段で停止 | 環境エラー | 成功を確認したテスト実行数 |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| stable-rel | 0.29.3 [6368ef0](https://github.com/emela-lang/emela/commit/6368ef09328cc3ebc7cb4a86939706775e00f9fc) release | 219 | 543 | 442 | 101 | 24 | 0 | 951 |
| stable-dev | 0.29.3 [6368ef0](https://github.com/emela-lang/emela/commit/6368ef09328cc3ebc7cb4a86939706775e00f9fc) dev | 219 | 543 | 419 | 124 | 24 | 0 | 928 |
| issue-rel | 0.30.0-dev [79250b4](https://github.com/emela-lang/emela/commit/79250b446050a429e76f0cca95785b18ff278268) release | 225 | 567 | 470 | 97 | 24 | 0 | 987 |
| issue-dev | 0.30.0-dev [79250b4](https://github.com/emela-lang/emela/commit/79250b446050a429e76f0cca95785b18ff278268) dev | 225 | 567 | 457 | 110 | 24 | 0 | 975 |
| main-rel | 0.30.0-dev [22a7230](https://github.com/emela-lang/emela/commit/22a72302cb86450905a9000af1c5985b34936459) release | 225 | 567 | 470 | 97 | 24 | 0 | 987 |
| main-dev | 0.30.0-dev [22a7230](https://github.com/emela-lang/emela/commit/22a72302cb86450905a9000af1c5985b34936459) dev | 225 | 567 | 457 | 110 | 24 | 0 | 975 |

`check` はファイルごとに1段階、`fmt` は再整形と再検査を合わせて1段階、実行・ビルドはターゲットごとに1段階です。同じ原因が異なる入力やターゲットで再現されるため、不一致の段階数と Issue 数は異なります。最後の列は全テスト成功を確認した実行の `@test` 件数を合計しています。

- **通常の実行例と診断例**　0.30.0-dev は89ファイル179段階が一致し、275テストを各3ターゲットで実行しました。0.29.3 は84ファイル159段階が一致し、266テストを各3ターゲットで実行しました。診断例59件はどちらの版もすべて対象です。
- **対照例**　0.30.0-dev では74ファイル238段階が一致しました。0.29.3 では [#1512](https://github.com/emela-lang/emela/issues/1512) と [#1660](https://github.com/emela-lang/emela/issues/1660) で11段階、dev に限り [#1235](https://github.com/emela-lang/emela/issues/1235) と [#1335](https://github.com/emela-lang/emela/issues/1335) でさらに12段階の差がありました。
- **再現例**　0.30.0-dev の dev で62ファイル、release で59ファイルに少なくとも1段階の不一致がありました。全件実行ではどのビルドも終了値1です。`check` に失敗した8ファイルは、後続の各3ターゲットを実行していません。
- **判定記号**　[比較表](MATRIX.tsv) で `ok` は期待と一致、`fail(n)` は不一致で括弧内が対象コマンドの終了値、`blocked` は前段で停止、`n/a` はバージョン対象外です。`check` が出した診断番号を併記しました。例えば診断が必要なコードを無言で受理すると `fail(0)` になります。

## 差を切り分けた例

1. [#1634](https://github.com/emela-lang/emela/issues/1634) の[テスト](regressions/subject.emel)と[通常の関数](regressions/direct.emel)は、全6ビルドで `check` を通ります。0.29.3 はその後も成功します。0.30.0-dev の dev は3ターゲットで panic し終了値101、release は JS が成功し、Wasm と native が `expected Never, found Int` で終了値1になります。[先に失敗を処理](controls/subject_recovered.emel)すると全環境で成功します。
2. [#1655](https://github.com/emela-lang/emela/issues/1655) は [先に束縛した式](regressions/eager_side.emel)に含まれる状態の更新が、0.30.0-dev の全ターゲットで3回から0回になります。0.29.3 には別の State API があるため、このファイルを対象外とし、[失敗の伝播](regressions/eager_and.emel)で同じ現象を確認しました。
3. [#1660](https://github.com/emela-lang/emela/issues/1660) の[入れ子のレコード](regressions/phantom_nested.emel)は、JS と Wasm では実行でき、native は生成された C の型が一致せず E9103 になります。[フィールドが型引数を使う例](controls/phantom_inner_param.emel)も比較できます。
4. 0.30.0-dev で dev だけが失敗する13段階の内訳は、[#1643](https://github.com/emela-lang/emela/issues/1643) が10、[#1634](https://github.com/emela-lang/emela/issues/1634) が2、[#1640](https://github.com/emela-lang/emela/issues/1640) が1です。同じソースを2つのプロファイルで比較すると、デバッグ時の検査で判明する問題も確認できます。
5. 2つの 0.30.0-dev の間では、[旧ガード構文](controls/guard_upgrade.emel)の診断が W1401 から E1406 に変わりました。両方とも `fmt` で変換でき、整形後の再検査と再整形が成功しました。判定の一致・不一致に変化はありません。

## 実行環境と再現手順

macOS 26.6.2 arm64、Apple clang 21.0.0、Rust と Cargo 1.95.0、Python 3.9.6、Node.js 24.19.0、Wasmtime 52.0.0 を使用しました。この環境では `emela doctor` が native を利用不可と報告する [#1210](https://github.com/emela-lang/emela/issues/1210) も確認しました。表の native の各段階は実際にビルドまたはテストした結果です。

上表のコミットごとに Emela 本体を用意し、本体のリポジトリ直下で CLI をビルドします。`--offline` を使う場合は先に Cargo の依存物を取得してください。

```sh
CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_DEV_INCREMENTAL=false cargo build --locked -p emela-cli
cargo build --locked --release -p emela-cli
```

次に、このコード集のディレクトリから実行します。`src` には選んだコミットのソースディレクトリ、`label` には表の `stable`、`issue`、`main` のいずれかを指定します。全件実行で不一致があっても、環境エラーがなければ次のビルドを検査できます。

```sh
src=/path/to/emela
label=main
for profile in release debug
do
    if [ "$profile" = release ]; then suffix=rel; else suffix=dev; fi
    python3 -B verify.py --emela "$src/target/$profile/emela" --targets all --jobs 3 \
        --json > "$label-$suffix.json" || [ "$?" -eq 1 ] || exit 2
done
```

3コミットの結果がそろったら、以下のコマンドで比較表を作ります。`cmp` は差異がある場合に終了値1を返します。

```sh
python3 -B tools/matrix.py stable-rel.json stable-dev.json issue-rel.json issue-dev.json \
    main-rel.json main-dev.json > measured.tsv
cmp MATRIX.tsv measured.tsv
```

別途、`python3 -B tools/check_labels.py "$src"` で同梱の API 仕様表と標準ライブラリの引数名を照合しました。0.29.3 では32モジュール312関数、0.30.0-dev では33モジュール324関数を比較できました。3コミットとも [#1656](https://github.com/emela-lang/emela/issues/1656) にある `Shape.pattern` と `Shape.format` の第2引数だけが不一致です。照合できたシグネチャが対象で、表に載っていない関数や型の一致は調べていません。

検査用コードは構文、型、実行順序、境界値の代表例です。新しい仕様が採択された場合は、とくに [Issue 一覧の期待値の注記](ISSUES.md) と [台帳](suite.tsv) を確認してください。
