# SelfPlaySession GIL 解放 仕様書

## 1. 概要

### 1.1 目的

外部推論を使う独立した `SelfPlaySession` を複数の Python スレッドからそれぞれ駆動したとき、Rust 側の局面進行を並行実行できるようにする。修正前後を同一条件で比較できるベンチを保存し、公開 API、推論プロトコル、データ・符号化版を変えずに PyO3 境界の GIL 解放漏れを修正する。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| GitHub Issue #26 | `SelfPlaySession.next_inference_batch()` の Rust advance 中に GIL を解放する | https://github.com/niart120/quartors/issues/26 |
| API | session は単一所有者、長時間の Rust 処理は GIL を解放する | `spec/initial/api.md` 8.3節、12章 |
| architecture | session の Rust 側 advance は GIL 解放対象 | `spec/initial/architecture.md` 7.5節、10.4節、12章 |
| roadmap | external self-play の Rust advance 時間と GIL 解放を検証する | `spec/initial/roadmap.md` M4、M6、4.5節 |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| 学習処理 | 独立した session を所有する複数の Python worker | `next_inference_batch()` の Rust advance が worker 間で並行する | 同一 session の同時駆動は許可しない |
| 性能検証者 | 同じ session 設定、seed、推論値による逐次・並列実行 | 完了結果を照合し、速度向上率を機械判定できる | 専用 runner がない CI の絶対 gate にはしない |
| wheel consumer | 修正版 wheel と既存 self-play loop | 公開 import、引数、戻り値、例外、配列契約が変わらない | `_native` を直接利用しない |

## 2. 対象範囲

- 独立した2個以上の `SelfPlaySession` を逐次・Pythonスレッド並列で完走させる再現ベンチ。
- 固定 seed と一様推論値による逐次・並列結果の照合。
- 逐次時間、並列時間、速度向上率の JSON 出力と明示閾値による終了状態。
- `PySelfPlaySession.next_inference_batch()` の Rust advance 区間だけの GIL 解放。
- Rust、Python、wheel、self-play protocol の回帰検証。

## 3. 対象外

- 同一 session の複数スレッド所有または同時駆動。
- `submit_inference()`、`drain_samples()`、`finish()` の契約変更。
- 複数 session の推論要求を1個の batch へ統合する scheduler。
- Rust の自己対戦、MCTS、seed、backpressure、データ生成アルゴリズムの変更。
- Python 公開 API、stub、データ形式、state/action/observation 符号化版の変更。
- CI の固定性能閾値、版更新、tag 作成、PyPI 公開。

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`
- `spec/complete/unit_005/M4_QUARTORS_SELFPLAY.md`
- `spec/complete/unit_014/M6_PYTHON_API.md`
- `spec/complete/unit_015/M7_INTEGRATION_RELEASE.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| 再現ベンチ | 固定 workload の独立 session 群 | 逐次・並列の両方が完走し、worker ごとの結果が一致する | GPU、学習、worker 間 batch 統合は含めない |
| 性能判定 | 複数回の逐次・並列実行 | 中央値から `sequential / parallel` を算出し、指定閾値未満なら非0終了する | 閾値は実行 command で明示する |
| GIL 解放 | native `next_inference_batch()` 呼出中 | Rust advance 中に別 session の Python thread が同じ処理を実行できる | Python object 変換前に GIL を再取得する |
| session 所有権 | 同一 session への競合呼出 | 既存どおり `ProtocolError` で拒否する | session ごとの Python lock は維持する |
| 互換性 | 既存 public self-play loop | API、要求ID、配列、例外、sample/summary が変わらない | version 定数を変更しない |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| red | 独立 session の逐次・並列完走を同じ workload で比較し、結果一致と速度向上閾値を機械判定できる | new / characterization | integration / benchmark | 修正前は逐次0.290177秒、並列0.304652秒、0.952487倍。結果一致後、1.20倍閾値で終了コード1 |
| todo | `next_inference_batch()` の Rust advance 中に GIL を解放し、同じベンチが速度向上閾値を満たす | regression | PyO3 integration | Arena と同じ `Python::detach` 境界を使う |
| todo | 既存 Rust、Python、wheel consumer が公開 API と self-play protocol を維持する | regression | workspace / package | stub、データ・符号化版に差分がないことも確認する |

## 7. 設計メモ

確認済みの事実:

- `bindings/quartors-python/src/selfplay.rs` の `next_inference_batch()` は GIL を保持して Rust を呼ぶ。
- Arena の同名処理は `py.detach(...)` で Rust advance 中の GIL を解放する。
- 規範文書は session の Rust 側 advance を GIL 解放対象としている。

未検証仮説:

- SelfPlay binding の GIL 保持が、独立 session を駆動する Python worker の直列化の主因である。修正前後の同一ベンチで検証する。

ベンチは一様な NumPy logits/value を使い、各 worker 内で配列を行数ごとに再利用する。モデル推論時間やGPU batch統合を除外し、session protocol と Rust advance を中心に測る。OS のスケジューリングと共有CPUの影響は残るため、複数回の中央値を採用する。専用 benchmark runner がない現状では閾値を CI に固定しない。

Tidy decision:

- classification: behavior
- action: after-green
- reason: 既存 PyO3 method の GIL 境界だけを変える。事前の構造整理は不要。
- verification: 修正前後ベンチ、Python self-play test、workspace/package gate。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `benches/python_selfplay_threads.py` | new | 独立 session の逐次・並列比較と閾値判定 |
| `bindings/quartors-python/src/selfplay.rs` | modify | Rust advance 中の GIL 解放 |
| `spec/wip/unit_017/SELFPLAY_SESSION_GIL_RELEASE.md` | new | 範囲、TDD、実測、検証記録 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `uv run python benches/python_selfplay_threads.py --workers 2 --games-per-worker 8 --concurrent-games 8 --simulations 800 --max-batch-size 8 --repeats 5 --min-speedup 1.20` | red | 修正前の5回中央値は逐次0.290177秒、並列0.304652秒、速度向上率0.952487倍。workerごとの局数、sample、推論回数・行数、勝敗は逐次・並列で一致し、閾値未達により終了コード1 |
| `cargo fmt --all -- --check` | not run | Rust formatting gate |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | not run | 全 target/feature lint |
| `cargo test --workspace --all-targets --all-features --locked` | not run | Rust workspace 回帰 |
| `cargo build --workspace --all-features --locked` | not run | workspace build |
| `uv run ruff format --check .` / `uv run ruff check .` / `uv run ty check --no-progress` | not run | Python 静的 gate |
| `uv run maturin develop --locked` | not run | native binding 再構築 |
| `uv run python -m pytest tests/python` | not run | Python binding/package 回帰 |
| `uv run maturin build --locked` | not run | wheel build |
| `uv run python tests/python/verify_wheel.py` | not run | clean wheel consumer 回帰 |

## 10. 先送り事項

- Issue #26 が要求するパッチ版の公開は、実装・検証・PR取り込み後に `pypi-release` と明示承認を使って別途実施する。

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を作成した
- [ ] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
