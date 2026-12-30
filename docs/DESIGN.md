# Emela の AI 支援開発向け静的検査

2026-12-30　実装前の比較と提案

AI が変更を提出する前に、検証になっていないテストや書きかけの処理を見つけ、修正に必要な箇所を示す。著者の推定や品質点の算出はしない。コマンドは独立した `emela-lint` とし、既存の `emela check`、`emela lint`、LSP、言語仕様は変更しない。

## なぜこの検査が必要か

```emela
@test
fn rejects_invalid_input() {
  1 == 2
}
```

この比較は False になるが、関数は値を返して正常終了する。Emela の [`[cmd.test.outcome]`](https://github.com/emela-lang/emela/blob/705452537322d06b99d1714b9aeb0614c0b1860a/spec/tooling/test-runner.md#kinds-of-results-cmdtestoutcome) ではそれでテストは通る。意図した条件なら `assert` が必要になる。逆に、ヘルパーが失敗を送出するテストには直接の `assert` が要らない。[`[test.assert]` と `[test.constraints]`](https://github.com/emela-lang/emela/blob/705452537322d06b99d1714b9aeb0614c0b1860a/spec/language/13-testing.md) がこの区別の根拠になる。

手元の Emela 0.30.0-dev+00d9b51 で、比較を返すテスト、False を返すテスト、空のテスト、`assert True` のテストと、呼ばれない `todo()` の関数を同居させた。`check` と `lint` はともに終了 0、`test` は 4 件成功だった。これは例の再現確認であり、発生率の推定には使えない。

## 実装の参考にした検査機

| 言語 | 既存の仕組み | Emela での判断 |
|---|---|---|
| Rust | [Clippy の分類](https://doc.rust-lang.org/clippy/lints.html)と [assertions_on_constants](https://clippy.rust-lang.org/stable/index.html#assertions_on_constants)、[todo](https://clippy.rust-lang.org/stable/index.html#todo)、[redundant_closure](https://clippy.rust-lang.org/stable/index.html#redundant_closure)。[rustc の JSON](https://doc.rust-lang.org/rustc/json.html) は位置をバイトと行・列で持つ。 | 検査結果と要確認を分ける。組み込み関数は名前解決後の ID で調べる。修正の判断が必要な箇所はヒントに留める。 |
| Python | [Ruff](https://docs.astral.sh/ruff/linter/) はルール選択、修正の安全性、終了コードを区別する。[F631](https://docs.astral.sh/ruff/rules/assert-tuple/) は常に成功する検証、[S110](https://docs.astral.sh/ruff/rules/try-except-pass/) は握りつぶしを扱う。[Pylint R0801](https://pylint.readthedocs.io/en/latest/user_guide/messages/refactor/duplicate-code.html) は重複を検出し、[mypy](https://mypy.readthedocs.io/en/stable/error_code_list2.html#check-that-comparisons-are-overlapping-comparison-overlap) は型を用いた比較の検査を選択可能にする。 | 短い安定 ID を発行する。自己比較の判定には型を使い、正当なフォールバックの可能性がある `escape` は任意表示にする。 |
| C | [GCC の警告](https://gcc.gnu.org/onlinedocs/gcc/Warning-Options.html)には `-Wduplicated-branches` や `-Wduplicated-cond` がある。[GCC -fanalyzer](https://gcc.gnu.org/onlinedocs/gcc/Static-Analyzer-Options.html) と [Clang Static Analyzer](https://clang.llvm.org/docs/ClangStaticAnalyzer.html) は制御経路も調べる。 | 初版は構造や束縛から説明できるローカルな事実を扱う。経路をまたぐ到達性や効果の有無を推測して条件式の削除を勧めない。 |
| C++ | [clang-tidy の branch-clone](https://clang.llvm.org/extra/clang-tidy/checks/bugprone/branch-clone.html) は分岐の重複を検出し、条件の副作用にも注意を促す。[Clang の実験的な CloneChecker](https://clang.llvm.org/docs/analyzer/checkers.html#alpha-clone-clonechecker-c-c-objc) は変数名の違う例を示す。[Cppcheck](https://cppcheck.sourceforge.io/manual.html) は確定しない報告を区別する。 | 同じ処理の両方に位置を付ける。引数と局所変数は束縛ごとに対応させ、呼び出し先・値・演算順を保存する。意図的な重複を考慮して任意表示にする。 |

[AI 支援開発の検査例](https://github.com/WT-MM/slopguard)には仮実装、重複、例外の握りつぶしがある。[AI 生成テストの検証力を調べた研究](https://arxiv.org/abs/2612.22284)も、実行した行数から検証力を判断する難しさを報告している。今回の判定に推論モデルやネットワークは不要。通過した変更にも動作テストやレビューが要る。

## 方式の選択

- 正規表現による走査は文字列やコメント、同名の別定義、複数行の呼び出しを区別しにくい。構文木だけでは Float の自己比較と Int の自己比較を区別できない。
- 公式 [`[cmd.lint]`](https://github.com/emela-lang/emela/blob/705452537322d06b99d1714b9aeb0614c0b1860a/spec/tooling/commands.md#emela-lint-cmdlint) にはプロジェクト・テストルート、エラー時の抑止、修正と終了値の規約がある。公式 [実装](https://github.com/emela-lang/emela/blob/705452537322d06b99d1714b9aeb0614c0b1860a/crates/emela-driver/src/check/lints.rs) が扱う W3003 と W3102 は追加検査で重ねて出さない。独自の判定を公式警告として登録するには仕様提案が必要になる。
- **採用案**　Rust 製の独立した CLI から上流の `emela-driver` の `check` と `Typecheck` を一度呼ぶ。上流の Git リビジョン `705452537322d06b99d1714b9aeb0614c0b1860a` と依存をロックする。ビルド時間と依存の増加を許容し、名前解決済みの式、型、テスト一覧、元の構文木を共有する。外部の Emela 実行ファイル、バックエンド起動、対象プログラムの実行、ソース書き換えは不要。
- 入力は Pome ディレクトリ、単一ファイル、または標準入力 `-`（独立した仮想モジュール）。Pome の探索、実験機能、依存関係は公式の仕組みを使う。依存はローカル置換とキャッシュで解決し、取得が必要なら未検査を明示する。core、std、依存先には独自の指摘を出さない。コンパイルエラーがあれば独自検査は止め、公式エラーを返す。

## 初版で試す規則

既定の規則も仕様違反を意味しない。確認できた事実を示し、直す前に意図を確認できる文言にする。

| ID | 検出する形 | 除外と見直し方 |
|---|---|---|
| EL001 | Prelude の `todo()` を直接呼んでいる | 同名のローカル関数やコメントを除外。未実装経路の仕様と失敗時の動作を決める。 |
| EL002 | `assert True`、同一の整数・文字列・Bool リテラル同士、または同じ基本型の束縛自身を `==` で比較する検証 | 呼び出し、Float（NaN）、ユーザー定義の Eq、型変数は対象外。実際の結果と独立した期待値を比べる。 |
| EL003 | `@test` 本体が空、または `()` だけ | ヘルパー呼び出しや副作用のあるテストを除外。意味のある入力と観測可能な結果を用意する。 |
| EL004 | `@test` から Bool を返している | 正常に False を返してもテストは落ちない。結果で合否を決める意図なら検証する。 |
| EL005 | `if` と `else` の両ブロックが同形 | 元の構文木の節とトークンを比較。コメントと空白を無視し、文字列、改行で生じる文の違いを残す。条件の評価を保ち、分岐ごとの意図を確認する。 |
| EL101 | `escape` のワイルドカードが空ブロックか `()` を返す | 任意。個別エラーの処理、ログ出力、再送出、代替値は除外。失敗を黙って捨てる契約か確認する。 |
| EL102 | Prelude の `panic` に仮実装を明記した固定文言を渡す | 任意。前後の空白と大文字小文字を除き `TODO`、`not implemented`、`not yet implemented`、`unimplemented` などの完全一致に限る。 |
| EL103 | 別のトップレベル関数と、一定以上の大きさの実装が一致 | 任意。最初の定義と重複側を示し、将来も同じ契約で変更される場合だけ共通化を検討する。 |
| EL104 | 非公開の関数が引数をそのまま同じ順に別の関数に渡すだけ | 任意。公開 API、エントリ、テスト、外部連携、再帰、並べ替えや値の加工、型・効果の変換を除く。名前や境界に独立した役割があるなら残す。 |

重複（EL103）は同一プロジェクトのファイルをまたいで比較する。関数の型を照合し、引数の順と局所変数を束縛 ID から番号に変換する。読み出しは対応する番号で、関数などの外部名は解決先で比較する。リテラル、演算子、型、構造、引数順とラベルを保つ。まず単純な束縛、ブロック、式、分岐、直接呼び出しを扱い、正規化できない構文はその関数を見送る。初期の下限は演算・呼び出し・分岐・束縛の合計 3 個。テスト、エントリ、外部関数、単純な転送を除く。完全な構造をキーにして最初の位置を保持し、同じ形が N 件あれば N−1 件報告する。全関数の総当たりやハッシュ値だけの一致判定を避ける。

転送（EL104）は、少なくとも引数が 1 個あり、本体が単一の直接呼び出しで、各実引数が対応する仮引数そのものの場合だけ調べる。委譲先の定義を関連位置にする。意図した抽象化の可能性があるので自動修正はしない。

## AI と CI が受け取るもの

- 通常は人向けのテキスト。`--json` は標準出力に 1 個の文書を出し、スキーマ版、検査完了の有無、ファイル数、全体の件数、各指摘の ID・分類・根拠・修正ヒント・位置・関連位置を含める。ソース全文は含めない。パス・開始バイト・ID で順序を固定する。行と Unicode スカラー値で数えた列は 1 始まり、UTF-8 バイト位置は 0 始まり、終端は含まない。
- `--review` で EL1xx を表示。`--deny-review` で表示して失敗条件にも加える。`--only EL103,EL104` は指定した規則だけを有効にする。`--list-rules` で一覧、`--limit N` で表示件数を絞る。省略件数を示し、総数と終了値は変えない。
- 終了 0 は失敗条件なし、1 は対象の指摘あり、2 は引数・入力・依存・コンパイルの問題で検査不能。公式の警告だけでは失敗にしない。AI には期待値の変更、テスト削除、抑制で指摘を消さず、修正後に同じ検査とテストを実行するよう案内する。

## 検証の条件

1. 実装前に Claude がこの案をレビューし、採否と変更を記録する。その後にテストから実装する。
2. ID ごとに検出例と検出しない例を対にする。コメント、文字列、同名の別定義、Float、複数行、別モジュール、異なる型や束縛、引数入れ替え、意図のある委譲を含む。
3. CLI で入力の各形、エラー、依存除外、UTF-8 と CRLF の位置、並び、表示制限、終了値、ファイルが変わらないことを確認する。型検査に失敗した入力を「問題なし」と返さない。
4. 既存の Emela プロジェクトでも両モードを実行して具体的な指摘を読み、過検出の条件を調整する。実例と人工例は分けて記録する。統計的な精度、作者、機能の正しさは断定しない。

## 実装に進む前の改訂

Claude Opus 5.6 が上の初稿をレビューした。[指摘と対応](REVIEW.md) の B1〜B6 を受け、次の条件を初版の契約とする。実測した 4 言語と Emela の例は [調査記録](SURVEY.md) にある。

### 規則と判定の境界

- **EL006 を既定で追加する**。テストの中で `{ assert parse("x") == 1 } escape { _ -> () }` のように、失敗しうる式を含む検証を囲み、失敗を捨てる場合を指摘する。捨てる腕と、実行を完了できない可能性のある検証を結ぶ。検証自体の不成立による defect は escape で捕捉できない。対象の通常の失敗だけを扱う。個別エラー、検証を含まない経路、別の関数やラムダの内側を数えない。同じ腕への EL101 は重ねない。
- EL101 は `release` 内と失敗しない対象を除く。メッセージはフォールバックが妥当な場合もあると伝える。EL102 の文言集合は表に書いた 4 通りとする。
- EL002 は `assert False` を含めず、整数は値で比較する。match / escape の腕に置いた成功の目印も考慮する。EL004 は直接の検証があるテストを除く。EL005 は隣接する then / else のブロックを扱い、else-if 連鎖を横断した比較と match 腕の一致は対象外とする。両側が直接の `todo()` だけなら EL001 を優先する。
- EL103 は関数型、型パラメータと制約、fails・uses・suspend、局所型、内部の式の型、解決した定義とフィールド、型引数・集合引数、実引数と仮引数の対応まで比較する。隠れた束縛や変換を安全に扱えない場合、未解決の型変数が残る場合は見送る。件数を `skipped` に残す。下限 3 は検証対象とする。
- EL104 はプロジェクト内の通常の関数への直接呼び出し、パイプ、メソッド呼び出しについて、型検査後の引数順と元の呼び出しを確かめる。関数値として使われるもの、コンストラクタ、外部・組み込み・依存先、型引数の特殊化や契約の異なる転送を除外する。関連位置はプロジェクト内で完結する。

### 選択と失敗の契約

| 指定 | 有効な規則 | 指摘があるとき終了 1 にする規則 |
|---|---|---|
| 指定なし | EL0xx | EL0xx |
| `--review` | 全て | EL0xx |
| `--deny-review` | 全て | 全て |
| `--only EL103` | EL103 | なし |
| `--only EL103 --deny-review` | EL103 | EL103 |

`--only` は表示対象を明示し、`--deny-review` は選択中の EL1xx の扱いを変える。`--ignore` で意図した例外を規則単位で指定できる。無視した ID と該当数は残し、失敗条件からは除く。空・未知の ID、`--only` と `--ignore` の併用、無効な件数は終了 2。AI が自分の変更を通すために検査条件を弱めないよう、無視の方針は呼び出し側が管理する。

### 完了と再現性

- 入力探索には `with_tests`、`project_dependencies`（テスト依存込み、取得元なし）、`project_target`、`EMELA_LIB_DIR` を使う。単一ファイルで到達する隣接モジュールも含める。実験機能はマニフェストと `--experimental-<name>` を尊重する。空の Pome は検査できなかった理由を返す。エントリがなくてもモジュールがあれば検査する。
- `--json` の実行結果は引数エラーを含め 1 文書。スキーマ版、ツール版、固定した Emela のリビジョン、`complete`、終了値、ファイル数、表示前の件数、無視数、見送り数を記録する。終了 2 では `complete: false` とエラーを返す。コンパイラ診断と独自指摘を区別する。各指摘には `blocking` を付け、位置はパスと開始・終了（行、列、バイト）、関連位置には役割を持たせる。並びはパス・開始・終了・ID・関連位置で固定する。表示制限は集計後に適用する。
- 10,000 関数と深い式、非 ASCII と CRLF、異なる作業ディレクトリでの再現性を確認する。上の実行例は固定リビジョンのコンパイラでも確かめる。
