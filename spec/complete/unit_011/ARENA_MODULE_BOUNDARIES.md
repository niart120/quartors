# `quartors-arena` モジュール境界整理 仕様書

## 1. 概要

### 1.1 目的

Issue #12 の第5 PR として、`quartors-arena` の agent、設定、エラー、結果集計、役割 schedule、blocking runner、external session を責務別モジュールへ分割する。公開 API、paired role schedule、seed、model slot routing、request protocol、failed session の終端性を変えない。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| GitHub Issue #12 | arena を agent/config/error/result/scheduler/runner/session に分割する | https://github.com/niart120/quartors/issues/12 |
| API | AgentSpec、ArenaConfig、run_arena、ArenaSession、ArenaResult | `spec/initial/api.md` Arena API |
| architecture | paired roles、model slot、external inference protocol | `spec/initial/architecture.md` Arena 節 |
| M5 完了仕様 | 実装済み runner/session/result contract | `spec/complete/unit_006/M5_ARENA.md` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| blocking consumer | config、built-in agents | 同じ対局 schedule、勝敗、role 別集計を得る | external agent は開始前に拒否 |
| external inference consumer | next/submit/finish | 同じ model slot、request、error、終端状態を得る | outstanding batch 1個 |
| Python binding | 既存 top-level Arena API | 同じ型、例外、配列 contract を使える | PyO3 を crate に入れない |

## 2. 対象範囲

- `AgentSpec` と agent kind を `agent.rs`、`ArenaConfig` を `config.rs` へ移す。
- public error を `error.rs`、結果と accumulator を `result.rs` へ移す。
- role assignment と seed 導出を `scheduler.rs` へ移す。
- blocking execution を `runner.rs`、external protocol を `session.rs` へ移す。
- `lib.rs` を crate docs、private module 宣言、既存 public re-export に限定する。
- `spec/initial/architecture.md` の arena 構成例を実装へ合わせる。

## 3. 対象外

- Arena behavior、MCTS、seed、role schedule、model routing、protocol の変更。
- Rust/Python 公開 API、error variant、依存の変更。
- selfplay との共通 runtime crate、新機能、性能最適化。
- Issue #12 の PyO3 bindings / Python package 分割。

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`
- `spec/complete/unit_006/M5_ARENA.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| crate public surface | 既存 public Rust import | 同じ型、関数、error が top-level から利用できる | private module は公開しない |
| blocking execution | fixed agents/config/seed | 同じ schedule と結果を返す | root noise なし、temperature 0 |
| external session | inference/error sequence | slot routing、request 保持、failed/finished semantics を維持 | invalid submit で request を失わない |
| package consumer | Python ArenaSession/run_arena | 同じ arrays と結果を得る | wheel smoke で確認 |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| green | config/agent/schedule unit test が同じ top-level import と paired role contract を維持する | regression | unit | 分割前後 `cargo test -p quartors-arena --locked` 成功 |
| green | blocking runner が random/rollout/external rejection と集計 contract を維持する | regression | integration | blocking 3件成功 |
| green | external session が slot routing、request protocol、failed termination を維持する | regression | integration | session 4件成功 |
| green | search/Python bindings が変更なしで arena public surface を利用できる | regression | workspace/package | workspace、Python 28 tests、wheel consumer smoke 成功 |
| refactor-done | crate root、内部 module、architecture の責務説明が一致する | regression | docs | `lib.rs` は private module と既存 re-export のみ。構成例、依存グラフを照合済み |

## 7. 設計メモ

Tidy decision:

- classification: structure
- action: after-green
- reason: 既存 green test を characterization とし、blocking/cooperative の観測可能な behavior を変えず責務を移動する。
- verification: arena unit/integration test、workspace gate、dependency graph、Python/package gate。

blocking runner と external session は `scheduler.rs` の assignment/seed と `result.rs` の completed game/accumulator を共有する。共通化のための新 crate や trait は追加せず、module 間の可視性を `pub(crate)` に限定する。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `crates/quartors-arena/src/lib.rs` | modify | crate root と既存 public re-export |
| `crates/quartors-arena/src/{agent,config,error,result,runner,scheduler,session}.rs` | new | 既存責務を module へ移動 |
| `spec/initial/architecture.md` | modify | arena の構成例を同期 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo test -p quartors-arena --locked` | passed | 分割前後とも unit/integration/doc test 全9件成功 |
| `cargo fmt --all -- --check` | passed | 差分の整形を確認 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | warning なし |
| `cargo test --workspace --all-targets --all-features --locked` | passed | workspace 全 target 成功。明示的 benchmark baseline 1件のみ ignored |
| `cargo test --doc --workspace --locked` | passed | Rust doc test 成功。cdylib は対象外 |
| `cargo build --workspace --all-features --locked` | passed | 全 feature build 成功 |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | MSRV check 成功 |
| `cargo tree -p quartors-arena --edges normal --locked` | passed | core/search/rand の既存依存のみ。selfplay/data/PyO3/NumPy の流入なし |
| `uv run ruff format --check .` / `uv run ruff check .` / `uv run ty check --no-progress` | passed | Python 静的 gate 成功 |
| `uv run maturin develop --locked` / `uv run python -m pytest tests/python` | passed | binding 再構築後 28件成功 |
| `uv run maturin build --locked` | passed | CPython 3.13 wheel を生成 |
| isolated wheel consumer smoke | passed | 新規 venv で arena/data/selfplay smoke 成功 |

## 10. レビュー結果

- Rust public API、error variant、paired role schedule、seed 導出、model slot routing、依存、`unsafe` は変更していない。
- crate root の re-export は分割前と一致し、内部 module は公開していない。
- Python API、型情報、package metadata、版番号への影響はない。
- 構造変更のみであり、対局処理やデータ配置は変更していないため、性能差の計測は不要と判断した。
- Rust API 境界、docs、self-review で未解決の指摘はない。

## 11. 先送り事項

- Issue #12 の PyO3 bindings / Python package 分割は後続 work unit とする。

## 12. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を更新した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
