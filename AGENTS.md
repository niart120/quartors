# AGENTS.md

この文書は、`quartors` リポジトリで作業するコーディングエージェントと自動化ツール向けの実装規約である。リポジトリ全体に適用する。

## 1. プロジェクトの目的

`quartors` は、ボードゲーム Quarto のゲーム処理、探索、自己対戦、評価対局、学習データ処理を Rust で実装し、PyO3 を介して Python パッケージ `quartors` として配布する。

M8後のRust拡張として、`quartors-solver`が盤面・駒自己同型、actor相対正規化、代表状態列挙、後続の弱解決処理を担当する。solver APIはPythonパッケージへ公開しない。

現在の互換性境界である `0.2.0` の必須範囲は次である。

- `quartors-core`
- `quartors-search`
- `quartors-selfplay`
- `quartors-arena`
- `quartors-data`
- `quartors-python` と Python パッケージ `quartors`
- wheel の生成と、別リポジトリ相当の consumer からの利用確認

強化学習モデル、学習ループ、実験管理、PettingZoo、Gymnasium、OpenSpiel との接続は本リポジトリのスコープ範囲外である。

## 2. 仕様の優先順位

実装判断は次の順序で行う。

1. [`spec/initial/rules.md`](spec/initial/rules.md): ゲーム規則、状態遷移、行動の意味
2. [`spec/initial/api.md`](spec/initial/api.md): Python 公開 API と Rust API の契約
3. [`spec/initial/architecture.md`](spec/initial/architecture.md): crate 責務、依存方向、並列性、データ境界
4. [`spec/initial/roadmap.md`](spec/initial/roadmap.md): 実装順序、試験、完了条件
5. この `AGENTS.md`: 作業手順と変更規約

仕様書間に矛盾がある場合、推測で実装しない。矛盾を明示し、規範文書を先に修正する。ゲーム規則に関する衝突では `rules.md` を優先する。

## 3. 変更前の確認事項

作業対象に応じて、最低限次を読む。

| 作業対象 | 必読文書 |
|---|---|
| 状態、ルール、観測、対称性 | `rules.md`, `api.md` Core節, `architecture.md` core節 |
| 盤面自己同型、正規化、代表列挙、弱解決 | `rules.md`, `api.md` Solver節, `architecture.md` solver節, `roadmap.md` M9以降 |
| MCTS、評価器 | `api.md` Search節, `architecture.md` search節 |
| 自己対戦 | `api.md` Self-play節, `architecture.md` selfplay節 |
| Arena | `api.md` Arena節, `architecture.md` arena節 |
| データ形式 | `api.md` Data節, `architecture.md` data節 |
| PyO3、NumPy、wheel | `api.md` Python API全般, `architecture.md` python節 |
| リリース条件 | `roadmap.md` M6、M7 |

既存コードが仕様と異なる場合、既存コードを暗黙の正解とみなさない。差分を特定し、仕様または実装のどちらを変更するか明示する。

## 4. 不変の設計判断

次は明示的な仕様変更なしに変更してはならない。

- PyPI 配布名、import 名、リポジトリ名は `quartors`
- ネイティブ拡張は非公開の `quartors._native`
- Rust から Python を探索ノード単位で呼ばない
- 外部推論はバッチ要求・応答方式で行う
- PyO3、Python、NumPy の型を中核となる5 crateへ漏らさない
- PettingZoo、Gymnasium、OpenSpiel、PyTorch、JAXへ直接依存しない

これらを変更する場合は、実装より先に仕様書、版番号、移行方法、互換性試験を更新する。

## 5. crate の責務と依存方向

### `quartors-core`

担当:

- ゲーム状態
- 駒、位置、複合Action、プレイヤー、結果
- 合法手
- 状態遷移
- 勝利・引き分け判定
- 観測符号化
- 盤面対称変換
- 状態不変条件

禁止:

- MCTS
- 自己対戦設定
- ファイル I/O
- PyO3、NumPy、Python例外
- 外部フレームワーク型

### `quartors-search`

担当:

- PUCT MCTS
- 木とノード管理
- 組み込み評価器
- 外部バッチ評価の状態機械
- root visit count、方策ターゲット、root value

禁止:

- 自己対戦のゲームスケジューリング
- データセットの保存
- PyO3

### `quartors-solver`

担当:

- 勝利線を保存する盤面自己同型
- 駒属性の置換・反転
- actor相対の状態正規化
- 代表状態の増分列挙
- 弱解決とtablebaseの中核処理

禁止:

- ゲーム規則の再実装
- PyO3、NumPy、Python例外
- Python公開API
- MCTS、自己対戦、Arena
- dataset形式を流用したtablebase保存

### `quartors-selfplay`

担当:

- 複数ゲームの進行
- MCTSによる行動選択
- 軌跡と学習サンプル生成
- 組み込み評価器による blocking 実行
- 外部推論セッション
- seed、model version、バックプレッシャー管理

禁止:

- Arena の勝率判定
- Python型

### `quartors-arena`

担当:

- エージェント間の評価対局
- 役割交換
- 結果集計
- 組み込みエージェントと外部モデルセッション

禁止:

- 学習サンプル生成
- リプレイバッファ

### `quartors-data`

担当:

- versioned dataset
- manifest
- shard reader/writer
- レコード検証
- 原子的な書き込み

禁止:

- 探索
- 対局スケジューリング
- PyO3

### `quartors-python`

担当:

- PyO3による変換
- Python例外への変換
- NumPy入出力
- GIL解放
- Python公開APIの下層実装

`quartors-python` は依存グラフの末端である。中核crateから参照してはならない。

## 6. 実装原則

### 6.1 ふるまいの正しさを先に固定する

ルール処理、値の視点、データの意味を、性能最適化より先にテストで固定する。ベンチマーク結果なしに複雑な低水準最適化を追加しない。

### 6.2 safe API から不正状態を作らせない

- 公開フィールドで状態を直接変更させない
- 範囲制約のある値は newtype で表す
- `apply()` は検証する
- `apply_unchecked()` は crate 内または明確に制限されたAPIにする
- `unsafe` は必要性、前提条件、安全性の根拠をコメントする

### 6.3 ヒープ確保を常態化しない

Quarto の状態と行動数は固定かつ小さい。探索のホットパスでは次を優先する。

- `State` の値コピー
- 5語の固定長合法手bitset
- 固定長配列
- 連続したノードarena
- 反復子によるビット走査

ただし、可読性を落とす最適化は benchmark で効果を確認してから採用する。

### 6.4 視点を名前に含める

`value` のような曖昧な名前を公開境界で使わない。必要に応じて次のように意味を表す。

- `value_for_actor`
- `value_for_player_zero`
- `outcome.value_for(player)`

MCTS内部で actor 視点を使う場合、親子の actor が同一かを見て backup する。

### 6.5 乱数を注入可能にする

再現性が必要な処理は seed を引数または設定として受け取る。隠れたグローバル乱数源を使用しない。

並列処理では、スレッド番号ではなく安定した game ID や stream ID から乱数列を導出する。並列数を変えたときの決定性要件は仕様に従う。

## 7. Python API の規約

Python API は本プロジェクトの主な互換性契約である。

- 利用者は `import quartors` を使う
- `quartors._native` は非公開
- 公開型と関数は `quartors.__init__` から再公開する
- `py.typed` と `_native.pyi` を配布する
- NumPy 配列の shape、dtype、連続性、所有権をAPI仕様どおりにする
- 戻り値配列の変更によってRust内部状態が変化してはならない
- 長時間のRust処理ではGILを解放する
- GILを保持したままRustのmutex、条件変数、worker完了を待たない
- Python例外には原因と不正値を含める
- Rust panicを通常のエラー処理として使わない

Python公開APIを変更する際は、次を同時に更新する。

- Python実装
- `_native.pyi`
- `spec/initial/api.md`
- Pythonテスト
- consumer smoke test
- 必要な版番号

## 8. 外部推論セッション

外部ニューラルネットとの接続では、PythonコールバックをMCTSリーフごとに呼び出してはならない。

想定フローは次の通り。

```text
Python creates session
    -> Rust advances games and searches
    -> Rust returns one inference batch
    -> Python evaluates the batch
    -> Python submits policy/value results
    -> Rust resumes
```

必須事項:

- request ID を検証する
- observation、legal mask、結果配列の shape と dtype を検証する
- 非合法手の方策値を探索へ混入させない
- NaN、infinity、不正な batch size を拒否する
- submit の二重実行、未知request、期限切れrequestを拒否する
- 終局状態を外部評価へ送らない
- セッション状態遷移をテストする

初期版の未応答バッチ数やバックプレッシャー規約は `api.md` と `architecture.md` に従う。

## 9. データ形式の規約

データセットは学習リポジトリとの長期境界になる。内部実装以上に互換性を重視する。

- すべての永続形式に format version を持たせる
- observation、action、state、value の意味が変わる場合は対応版を上げる
- 固定長整数のエンディアンを仕様どおりに固定する
- 予約領域は書き込み時に0、読み込み時に検証する
- 一時ファイルへ書き、成功後に置換する
- 破損、途中書き込み、未知版、件数不一致を検出する
- 不明な将来版を推測して読まない
- Python側へ公開する配列は仕様の shape と dtype を守る

データ形式を変更する場合、reader/writerの往復試験だけでなく、固定fixtureまたはgolden fileとの互換性試験を追加する。

## 10. テスト要件

変更した責務に対応するテストを追加または更新する。最小限のhappy pathだけで完了扱いにしない。

### Core

- 全10勝利列
- 4属性それぞれの全0・全1
- 非勝利例
- 初手 `GiveOnly` と、配置後の `PlaceAndGive` / `PlaceOnly` の遷移
- 駒・位置の重複拒否
- 終局後の行動拒否
- 最大17 ply
- 対称変換と逆変換
- observation と action mask
- property test
- safe API の fuzz smoke

### Search

- 非合法手のvisit countが0
- simulation数とvisit countの整合
- terminal root
- 全非終局辺のactor交代と符号反転
- backupが親子actor比較を維持すること
- masked softmax
- NaN、不正評価値の拒否
- seedによる再現性

### Self-play

- 全ゲーム終局
- サンプル数と軌跡の整合
- value target の視点
- temperature切替
- model version固定
- 外部推論request/submit状態機械
- 中断、エラー、キャンセル時の後始末

### Arena

- agent A/B の役割交換
- 勝敗集計
- 同一seed規約
- 外部モデルセッション
- 不正設定の拒否

### Data

- 保存・読出の完全一致
- 複数shard
- 空データ
- 破損ヘッダ
- 未知version
- truncated file
- 原子的書き込み

### Python bindings

- 公開importだけで全主要機能へ到達可能
- `_native`を直接使わないconsumer test
- Rust例外からPython例外への変換
- NumPy shape、dtype、C連続性
- GIL解放を確認する並行smoke test
- wheelをクリーン環境へ入れる統合試験

## 11. 必須チェック

変更内容に応じて、PRまたは作業完了前に次を実行する。

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Python bindingsまたは公開APIに触れた場合:

```bash
maturin develop
python -m pytest tests/python
```

release buildや性能に関わる変更では:

```bash
maturin build --release
cargo bench
```

fuzz対象を変更した場合は、対応するfuzz smokeを実行する。

コマンドがまだリポジトリに実装されていない段階では、無言で省略せず、未整備の理由と代替検証を記録する。

### Codex からのコマンド実行

Windows の sandbox 内では、GitHub CLI の認証情報やネットワーク経路が通常ユーザーの実行環境と異なり、一時ディレクトリの ACL もテスト結果へ影響する。この環境差を認証失敗や製品コードの不具合と誤認しないため、Codex は次の規則に従う。

- `gh` コマンドは初回から sandbox 外で実行する。sandbox 内で失敗させてから再実行しない
- `uv run pytest` と `uv run python -m pytest` は初回から sandbox 外で実行する
- `gh` の sandbox 内での接続失敗を、認証期限切れと判定しない
- pytest の一時ディレクトリに対するアクセス拒否を、テスト対象コードの失敗と判定しない
- sandbox 外で実行しても、remote write、PR の作成・マージ、workflow dispatch、release 操作に必要な承認は省略しない

## 12. 性能変更

性能を理由に変更する場合、変更前後の同一benchmarkを示す。

最低限、次を監視する。

- `State` のサイズ
- 合法手列挙
- 状態遷移
- 勝利判定
- 観測符号化
- MCTS simulations/second
- self-play games/second
- Python/Rust間のバッチ転送
- dataset read/write throughput

性能向上と引き換えに次を壊してはならない。

- 決定性
- 値の視点
- 合法手マスク
- データ互換性
- safe API の不変条件

## 13. 依存関係

新しい依存を追加する前に次を確認する。

- 標準ライブラリや既存依存で代替できないか
- 中核crateへ入れる必要があるか
- featureで隔離できるか
- ライセンスは配布に適合するか
- build time、binary size、MSRVへの影響
- Python wheelの対象環境へ影響しないか

PyO3とNumPy関連依存は `quartors-python` に限定する。中核5 crateがPython toolchainなしでbuild/testできる状態を維持する。

`quartors-solver`もPython toolchainなしでbuild/testできる状態を維持し、通常依存は`quartors-core`だけに限定する。

## 14. 文書更新

実装と同時に文書を更新する。

| 変更 | 更新対象 |
|---|---|
| ゲーム規則、状態遷移 | `rules.md` |
| Python/Rust公開API | `api.md` |
| crate責務、依存、並列性 | `architecture.md` |
| マイルストーン、完了条件 | `roadmap.md` |
| 作業規約、検証コマンド | `AGENTS.md` |

コードだけを変更して仕様を後追いにしない。公開APIの例は実行可能な形を保つ。

## 15. 変更の進め方

1. 対象仕様と受入条件を特定する
2. 失敗するテストまたは再現手順を用意する
3. 最小の責務範囲で実装する
4. crate境界と公開APIへの影響を確認する
5. Rustテストを通す
6. bindingsに触れた場合はPythonテストを通す
7. 文書と型情報を同期する
8. 性能変更ならbenchmarkを比較する
9. 変更内容、検証結果、残課題を要約する

無関係な整形、名称変更、大規模リファクタリングを機能変更へ混ぜない。

## 16. 禁止事項

- 不正なpolicy/valueを黙って補正する
- 非合法手を選んだ場合にランダム合法手へ置換する
- 乱数seedを無視する
- データversion不一致を警告だけで読み進める
- Pythonから非公開 `_native` APIを公開例として使う
- Rust panicをPythonの入力検証に使う
- GILを保持したまま長時間探索する
- 中核crateにPyO3型を導入する
- 仕様と異なる挙動を「一時実装」として文書なしで残す
- benchmarkなしにunsafeや複雑なキャッシュを追加する

## 17. 完了報告

作業完了時は次を明示する。

- 変更したcrateとPythonモジュール
- 実装した仕様項目
- 追加・更新したテスト
- 実行した検証コマンドと結果
- API、データ版、観測版への影響
- 性能への影響
- 未完了事項または既知の制約

`0.2.0` の完了判断は [`spec/initial/roadmap.md`](spec/initial/roadmap.md) M8 の完了条件に従う。Rustコードが動作するだけでは完了ではなく、Pythonパッケージ、wheel、consumer統合まで成立している必要がある。
