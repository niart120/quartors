# `quartors-search` モジュール境界整理 仕様書

## 1. 概要

### 1.1 目的

Issue #12 の第2 PR として、`quartors-search` の実装を責務別モジュールへ分割する。Rust/Python 公開 API、MCTS の探索結果、actor-relative backup、seed 再現性、連続 node arena を変えない。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| GitHub Issue #12 | crate root を公開入口へ限定し、search の設定、評価、推論、選択、協調状態機械、木操作を分離する | https://github.com/niart120/quartors/issues/12 |
| API | Search API、値の視点、seed、外部推論契約 | `spec/initial/api.md` |
| architecture | search の責務、依存方向、MCTS 構造 | `spec/initial/architecture.md` |
| roadmap | M2 の実装・試験・性能境界 | `spec/initial/roadmap.md` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| workspace 利用 crate | 既存の `quartors_search` public import | 同じ名前・型・可視性で compile/test できる | selfplay/arena からの公開経路を変えない |
| 組み込み探索 | 同じ状態、設定、評価器、seed | 同じ訪問回数、root value、選択結果を返す | actor-relative backup と node arena を維持 |
| 外部推論利用者 | `SearchMachine` の advance/submit | 同じ request ID、検証、失敗後状態を観測する | Python callback を追加しない |

## 2. 対象範囲

- `lib.rs` を crate docs、private module 宣言、既存 public re-export に限定する。
- 設定、評価器、推論バッチ、結果選択、協調状態機械を別モジュールへ移す。
- MCTS 内部を `mcts` module 配下へ置き、node と tree operation を凝集度が保てる範囲で分ける。
- `spec/initial/architecture.md` の search 構成例を実装へ合わせる。

## 3. 対象外

- MCTS アルゴリズム、探索木再利用、並列方式、transposition graph の変更。
- Rust/Python 公開 API、エラー分類、seed 規約、値の視点の変更。
- 新しい依存、性能最適化、crate 間の責務移動。
- Issue #12 の data、selfplay、arena、bindings/package 分割。

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`
- `spec/complete/unit_003/M2_QUARTORS_SEARCH.md`
- `spec/complete/unit_007/CORE_MODULE_BOUNDARIES.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| crate public surface | 既存の public Rust import | 同じ型・trait・関数・error が top-level から利用できる | module 移動を利用者へ露出しない |
| built-in MCTS | 固定 state/config/evaluator/seed | simulation、合法手 visit、root value、action selection が現状と一致 | benchmark と strength test を回帰 gate に含める |
| external search machine | advance/submit の正常系と異常系 | request ID、outstanding request、typed error、再現性を維持 | 失敗入力で request を消費しない |
| architecture boundary | crate tree と依存グラフ | 実装と構成例が一致し、search は core 以外へ依存しない | PyO3/NumPy を導入しない |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-done | existing public search integration tests が同じ `quartors_search` import と config/evaluation/inference/result contract を維持する | regression | integration | 分割前後の `cargo test -p quartors-search --locked` が同じ全 test で成功 |
| refactor-done | MCTS と SearchMachine が actor-relative backup、合法手、node limit、request protocol、seed 再現性を維持する | regression | unit/integration | search test と workspace 全 target test/benchmark smoke が成功 |
| refactor-done | selfplay/arena/Python bindings が変更なしで search public surface を利用できる | regression | workspace/package | workspace、Python 28件、隔離 wheel consumer smoke が成功 |
| refactor-done | crate root、内部 module、architecture の責務説明が一致する | regression | docs | `lib.rs`、8責務ファイル、`architecture.md` の構成例を照合 |

## 7. 設計メモ

Tidy decision:

- classification: structure
- action: after-green
- reason: Issue #12 は観測可能な振る舞いを変えない責務分割を要求する。既存 integration test を green baseline とし、公開型を責務別に移して同じ test を再実行する。
- verification: search test、workspace gate、依存グラフ、Python/package gate。

候補構成は `config.rs`、`evaluation.rs`、`inference.rs`、`selection.rs`、`machine.rs`、`mcts/` とする。MCTS の内部処理は node arena と tree operation の結合を保ち、単に行数を減らす目的では分割しない。module 間で必要な可視性は `pub(crate)` に限定する。

Rust API boundary review、docs quality review、agentic self-review の findings はない。top-level の公開名・署名・error variant は維持し、追加した可視性は sibling module 間の `pub(crate)` だけである。Cargo/Python metadata、依存、unsafe、符号化版、データ形式に差分はない。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `crates/quartors-search/src/lib.rs` | modify | crate docs、module 宣言、既存 public re-export |
| `crates/quartors-search/src/{config,evaluation,inference,selection,machine}.rs` | new | 既存公開型と境界検証を責務別に移動 |
| `crates/quartors-search/src/mcts/` | new | MCTS、node、tree operation を内部 module 化 |
| `crates/quartors-search/src/mcts.rs` | delete | 責務別 module へ移動 |
| `spec/initial/architecture.md` | modify | search の実装構成を同期 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo test -p quartors-search --locked` | passed | 分割前 baseline。全 unit/integration/doc test 成功 |
| `cargo fmt --all -- --check` | passed | 差分なし |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | warning なし |
| `cargo test --workspace --all-targets --all-features --locked` | passed | 全 crate の unit/integration test と既存 benchmark smoke が成功 |
| `cargo test --doc --workspace --locked` | passed | 中核5 crate が成功。`quartors-python` は cdylib のため対象外 warning |
| `cargo build --workspace --all-features --locked` | passed | workspace build 成功 |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | MSRV gate 成功 |
| `cargo tree -p quartors-search --edges normal --locked` | passed | core と既存 rand 系だけで PyO3/NumPy なし |
| `uv run ruff format --check .` | passed | 18 files already formatted |
| `uv run ruff check .` | passed | issue なし |
| `uv run ty check --no-progress` | passed | issue なし |
| `uv run maturin develop --locked` | passed | CPython 3.13 editable install 成功 |
| `uv run python -m pytest tests/python` | passed | 28 passed。リポジトリ規約どおり sandbox 外で実行 |
| `uv run maturin build --locked` | passed | CPython 3.13 wheel 生成 |
| isolated wheel consumer smoke | passed | 隔離 venv で Arena/Data/Self-play を public API のみから完走 |

## 10. 先送り事項

- Issue #12 の data、selfplay、arena、bindings/package 分割は後続 work unit とする。

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を更新した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
