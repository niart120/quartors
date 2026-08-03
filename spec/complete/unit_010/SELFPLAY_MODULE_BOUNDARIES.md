# `quartors-selfplay` モジュール境界整理 仕様書

## 1. 概要

### 1.1 目的

Issue #12 の第4 PR として、`quartors-selfplay` の設定、エラー、軌跡、集計、blocking runner、game scheduler、external session を責務別モジュールへ分割する。公開 API、game ID 由来 seed、bounded buffering、failed session の終端性を変えない。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| GitHub Issue #12 | selfplay を config/error/trajectory/summary/runner/scheduler/session に分割する | https://github.com/niart120/quartors/issues/12 |
| API | Self-play API、温度、model version、外部推論 protocol | `spec/initial/api.md` |
| architecture | blocking/cooperative 経路、seed、backpressure | `spec/initial/architecture.md` |
| M4 完了仕様 | 実装済み runner/session/sample contract | `spec/complete/unit_005/M4_QUARTORS_SELFPLAY.md` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| blocking consumer | config/evaluator/seed | 同じゲーム、sample、summary、dataset を得る | game ID seed と保存順を維持 |
| external inference consumer | next/submit/drain/finish | 同じ request、buffer、error、終端状態を得る | outstanding batch 1個 |
| Python binding | 既存 top-level selfplay import | 同じ公開型・例外・配列 contract を使える | PyO3 を crate に入れない |

## 2. 対象範囲

- `SelfPlayConfig` と validation を `config.rs` へ移す。
- public error を `error.rs`、summary/output を `summary.rs` へ移す。
- pending sample / game result を `trajectory.rs` へ置く。
- blocking runner と dataset publication を `runner.rs` へ移す。
- active game と seed derivation を `scheduler.rs`、external protocol を `session.rs` へ移す。
- `lib.rs` を crate docs、private module 宣言、既存 public re-export に限定する。
- `spec/initial/architecture.md` の selfplay 構成例を実装へ合わせる。

## 3. 対象外

- self-play behavior、MCTS、temperature/noise、seed、buffering、protocol の変更。
- Rust/Python 公開 API、error variant、dataset format、依存の変更。
- arena との共通 runtime crate、新機能、性能最適化。
- Issue #12 の arena、bindings/package 分割。

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`
- `spec/complete/unit_005/M4_QUARTORS_SELFPLAY.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| crate public surface | 既存 public Rust import | 同じ型・関数・error が top-level から利用できる | private module は公開しない |
| blocking execution | fixed config/evaluator/seed | 同じ deterministic IDs、samples、summary を返す | dataset publication を維持 |
| external session | inference/drain/error sequence | request 保持、backpressure、failed/finished semantics を維持 | invalid submit で request を失わない |
| package consumer | Python SelfPlaySession/writer | 同じ arrays、model version、dataset を得る | wheel smoke で確認 |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| green | existing selfplay tests が同じ top-level import と config/runner/summary contract を維持する | regression | unit/integration | baseline `cargo test -p quartors-selfplay --locked` 成功 |
| green | external session が request protocol、partial batch、backpressure、failed termination を維持する | regression | integration | baseline の全 session test 成功 |
| green | data/search/Python bindings が変更なしで selfplay public surface を利用できる | regression | workspace/package | workspace、Python 28 tests、wheel consumer smoke 成功 |
| refactor-done | crate root、内部 module、architecture の責務説明が一致する | regression | docs | `lib.rs` は private module と既存 re-export のみ。構成例、依存グラフを照合済み |

## 7. 設計メモ

Tidy decision:

- classification: structure
- action: after-green
- reason: 既存 green test を characterization とし、blocking/cooperative の観測可能な behavior を変えず責務を移動する。
- verification: selfplay/session test、workspace gate、dependency graph、Python/package gate。

blocking runner と external session が共有する game state / seed derivation は `scheduler.rs`、完成 trajectory と集計は `trajectory.rs` / `summary.rs` に置く。共通化のための新 crate や trait は追加せず、module 間の可視性を `pub(crate)` に限定する。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `crates/quartors-selfplay/src/lib.rs` | modify | crate root と既存 public re-export |
| `crates/quartors-selfplay/src/{config,error,trajectory,summary,runner,scheduler,session}.rs` | new | 既存責務を module へ移動 |
| `spec/initial/architecture.md` | modify | selfplay の構成例を同期 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo test -p quartors-selfplay --locked` | passed | 分割前後とも unit/integration/doc test 全11件成功 |
| `cargo fmt --all -- --check` | passed | 差分の整形を確認 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | warning なし |
| `cargo test --workspace --all-targets --all-features --locked` | passed | workspace 全 target 成功。明示的 benchmark baseline 1件のみ ignored |
| `cargo test --doc --workspace --locked` | passed | Rust doc test 成功。cdylib は対象外 |
| `cargo build --workspace --all-features --locked` | passed | 全 feature build 成功 |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | MSRV check 成功 |
| `cargo tree -p quartors-selfplay --edges normal --locked` | passed | core/data/search の既存依存のみ。PyO3/NumPy の流入なし |
| `uv run ruff format --check .` / `uv run ruff check .` / `uv run ty check --no-progress` | passed | Python 静的 gate 成功 |
| `uv run maturin develop --locked` / `uv run python -m pytest tests/python` | passed | binding 再構築後 28件成功 |
| `uv run maturin build --locked` | passed | CPython 3.13 wheel を生成 |
| isolated wheel consumer smoke | passed | 新規 venv で arena/data/selfplay smoke 成功 |

## 10. レビュー結果

- Rust public API、error variant、seed 導出、dataset format、依存、`unsafe` は変更していない。
- crate root の re-export は分割前と一致し、内部 module は公開していない。
- Python API、型情報、package metadata、版番号への影響はない。
- 構造変更のみであり、benchmark 対象の処理やデータ配置は変更していないため、性能差の計測は不要と判断した。
- Rust API 境界、docs、self-review で未解決の指摘はない。

## 11. 先送り事項

- Issue #12 の arena、bindings/package 分割は後続 work unit とする。

## 12. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を更新した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
