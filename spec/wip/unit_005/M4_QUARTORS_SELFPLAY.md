# M4 `quartors-selfplay` 仕様書

## 1. 概要

### 1.1 目的

`quartors-selfplay` に、組み込み評価器で dataset を直接生成する blocking runner と、Python が NumPy batch を明示的に評価する協調型 session を実装する。いずれの経路も game ID、model version、温度、root noise、actor 視点の value target を同じ契約で扱い、完了 sample の上限を backpressure で制御する。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| user request | roadmap の M4 を Agentic SDD に沿って実施し、論理単位で commit 後に PR merge/cleanup する | current thread |
| roadmap | M4 の scheduler、trajectory、blocking runner、external session、sample buffer、Python 統合、出口条件 | `spec/initial/roadmap.md` M4 |
| API | `InferenceBatch`、`SelfPlayConfig`、`SelfPlaySession`、`SelfPlaySummary`、`DatasetWriter` | `spec/initial/api.md` External inference / Self-play / Data API |
| architecture | crate 責務、game seed、trajectory、state machine、backpressure | `spec/initial/architecture.md` selfplay 節 |
| rules | actor、phase、outcome、最大32 ply | `spec/initial/rules.md` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| Rust/Python producer | 組み込み evaluator、設定、出力 path | 指定ゲーム数を完走し、完成 dataset と summary を返す | Rust 内で完結し、Python 呼出中は GIL を解放する |
| Python model loop | session から inference batch を取得し logits/value を submit | 複数 active game が進行し、全 sample と summary を回収できる | callback なし、outstanding batch は1個 |
| training consumer | 完了 sample を drain して writer へ append | game/model ID と actor 視点 value を失わず保存できる | 1 sample ごとの Python object を生成しない |
| 長時間実行 | buffer 上限付近の session | active game の完走領域を予約し、新規 game だけを停止・再開する | 無制限な sample/inference queue を作らない |

## 2. 対象範囲

- `SelfPlayConfig` の検証、game ID と game seed の導出、温度 schedule、root noise
- trajectory の収集と final outcome による `TrainingSample` 確定
- 組み込み `UniformEvaluator` / `RolloutEvaluator` の blocking self-play
- game 単位の並列実行と `DatasetWriter` への直接出力
- `SelfPlaySession`、`InferenceBatch`、要求・応答 state machine
- batch ID、行数、有限値、value 範囲の検証
- 完了 sample の bounded buffer と active game の予約を含む backpressure
- Python `SelfPlayConfig`、`SelfPlayProgress`、`SelfPlaySummary`、`InferenceBatch`、`SelfPlaySession`
- Python `DatasetWriter.create()` / `append()` と `selfplay_to_dataset()`
- NumPy batch の shape、dtype、C-contiguous、read-only、所有権

## 3. 対象外

- M5 `quartors-arena`
- 強化学習モデル、学習 loop、PyTorch/JAX 依存
- 複数 outstanding inference batch、Python callback、session の同時駆動
- 1本の探索木を共有する並列 MCTS、部分木再利用
- dataset append/resume、既存 dataset の上書き
- セッション途中の model version 変更

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/rules.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| config | M4 の境界値と不正値 | 有効設定を保持し、不正値を具体的な error で拒否する | buffer は `32 * concurrent_games` 以上 |
| trajectory | 各 root の state/visits と terminal outcome | 全着手を保存順に sample 化し actor 視点 value を付ける | game/model ID を全 sample へ伝播 |
| blocking runner | games、seed、組み込み evaluator | 全ゲームを終局させ、summary と完成 dataset を返す | 単一 worker は同設定で再現可能 |
| scheduler | concurrent games と game ID | ID を重複させず、seed を base seed と ID だけから導出する | thread 番号に依存させない |
| external session | next/submit/drain/finish | CREATED から FINISHED まで明示的に遷移する | 不正遷移は protocol error |
| inference batch | 非終局 leaf 群 | 最大 batch size まで observations/masks/slot 0 を返す | terminal state を含めない |
| inference submit | batch ID、logits、values | 行順で探索へ応答し、探索を再開する | shape、finite、range を補正せず拒否 |
| backpressure | buffer と active game の予約 | 上限超過となる新規 game を開始せず、drain 後に再開する | active game は停止させない |
| Python writer | `SampleBatch` 列 | Rust dataset と同じ format v1 を完成させる | context manager の失敗時は完成扱いにしない |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-skipped | config と温度 schedule が境界を検証し、M4 の全設定を不正状態なしで保持する | new / edge | unit | red は `SelfPlayConfig` 未定義の compile failure。green は境界・既定値・builder/accessor 1 test。設定型だけで責務が閉じており追加 refactor なし |
| refactor-done | blocking runner が Uniform/Rollout evaluator で指定ゲーム数を完走し、trajectory の actor 視点 value、単一 worker の seed 再現、合法 visits、重複しない game ID、summary を満たす | new / integration | integration | red は `run_blocking` 未定義の compile failure。green は Uniform/Rollout 2 tests。worker 数を利用可能な並列数へ制限し、同じ test で結果不変を確認 |
| refactor-done | blocking runner が trajectory 数と一致する format v1 dataset を直接確定し、失敗時に完成 dataset を残さない | new / integration | integration | red は API 未定義の compile failure。green は deep validation/count/metadata と既存 path 失敗の2 tests。green後に bounded channel と逐次 append へ変更し、全ゲーム sample の一括保持を除去 |
| refactor-skipped | external session が zero/uniform dummy evaluation で batch size 1、端数、大 batch を完走し、terminal state を要求へ含めない | new | integration | red は `SelfPlaySession` 未定義の compile failure。green は batch 1/2/128 の3 tests。session scheduler、active game、batch row の責務が分かれており追加 refactor なし |
| refactor-done | outstanding batch、ID、行数、NaN/Inf、value 範囲、finish 時期の違反を拒否し、訂正可能な入力では request を維持する | edge / regression | integration | red は duplicate/unknown batch variant 欠落。green は protocol/value error と訂正 submit。self-reviewで非回復search error後の操作継続を検出し、FAILED固定と全操作拒否testを追加 |
| refactor-skipped | active game へ最大32 sample を予約し、buffer 上限で新規 game を停止して drain 後に再開し、最後の sample を全回収できる | edge | integration | 20 games、concurrency 2、buffer 64で停止・上限・再開・完走を1 testで確認。予約式が単一箇所に閉じており追加 refactor なし |
| refactor-done | Python external session が readonly/C-contiguous の NumPy batch を返し、dummy model で top-level API のみから完走する | new / package | package | red は top-level `SelfPlayConfig` 欠落。green は config、batch/完走、shape/dtype/value error の3 tests。float32/64をPython境界で一括C-contiguous変換し、session lockとoutstanding行数をwrapperへ集約 |
| refactor-done | Python `DatasetWriter.append()` と `selfplay_to_dataset()` が sample を保存し、blocking 呼出中に GIL を解放する | new / package | package | red は top-level API 欠落。green は append/reopen、異常context incomplete、blocking/GILの3件。writerの所有権をnative `Option`、context確定判断をPythonへ分離 |

## 7. 設計メモ

- scheduler は game ごとに `State`、trajectory、MCTS/SearchMachine、seed を所有する。中核 crate に Python/NumPy 型を入れない。
- game seed は安定した64 bit mixing functionで `base_seed` と `game_id` から導出する。
- blocking runner と external session は trajectory 確定と summary 集計を共有するが、評価器の駆動方式は分離する。
- external batch ID は session が発行し、各行を game と search request ID へ対応付ける。search crate の request ID を Python 公開 ID として直接流用しない。
- backpressure 判定では `buffered_samples + 32 * active_games` を予約済み容量として扱う。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `crates/quartors-selfplay/` | modify/new | config、trajectory、blocking runner、external session、test |
| `crates/quartors-selfplay/benches/selfplay.rs` | new | blocking並行数とexternal batch sizeのCriterion baseline |
| `crates/quartors-data/` | modify | writer へ batch append する公開境界の必要最小限の調整 |
| `bindings/quartors-python/` | modify | selfplay、inference、writer binding、GIL 解放、例外変換 |
| `python/quartors/` | modify | 公開 class/function と stub |
| `tests/python/` | modify/new | external/blocking/writer/package test |
| `spec/wip/unit_005/` | new | M4 の進捗、検証、完了記録 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo fmt --all -- --check` | not run | final Rust gate |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | not run | final Rust gate |
| `cargo test --workspace --all-targets --all-features --locked` | not run | final Rust gate |
| `cargo test --doc --workspace --locked` | not run | public Rust docs |
| `cargo build --workspace --all-features --locked` | not run | workspace build |
| `cargo tree -p quartors-selfplay --edges normal --locked` | not run | PyO3/NumPy と arena の非依存を確認 |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | not run | declared MSRV |
| `uv run ruff format --check .` / `uv run ruff check .` / `uv run ty check --no-progress` | not run | Python static gates |
| `uv run maturin develop --locked` | not run | native binding |
| `uv run python -m pytest tests/python` | not run | Python API |
| `uv run maturin build --release --locked` | not run | wheel build |
| isolated wheel selfplay smoke | not run | top-level consumer boundary |
| `cargo test -p quartors-selfplay --locked` | passed | config の境界・既定値・温度 schedule 1 test |
| `cargo clippy -p quartors-selfplay --all-targets --locked -- -D warnings` | passed | 最初の Rust cycle |
| `cargo test -p quartors-selfplay --locked` | passed | config 1件、blocking Uniform/Rollout 2件 |
| `cargo test -p quartors-selfplay --locked` | passed | dataset 完成/失敗2件を加えた計5件。逐次書込 refactor 後も通過 |
| `cargo test -p quartors-selfplay --locked` | passed | external dummy session 3件を加えた計8件 |
| `cargo test -p quartors-selfplay --locked` | passed | protocol/backpressure 2件を加えた計10件 |
| `uv run maturin develop --locked` | passed | CPython 3.13へM4 external session bindingをeditable install |
| `uv run python -m pytest tests/python/test_selfplay.py` | passed | config、NumPy batch/完走、inference errorの3件 |
| `uv run ruff check ...` / `uv run ty check --no-progress` | passed | Python公開型とstubを含む対象静的gate |
| `uv run python -m pytest tests/python/test_selfplay.py` | passed | DatasetWriter/blocking/GILを加えた計6件 |
| `cargo test -p quartors-selfplay --locked` | passed | FAILED状態回帰を加えた計11件 |
| `cargo bench -p quartors-selfplay --bench selfplay --locked -- --quick` | passed | rustc 1.96.1、Windows 10.0.26200、AMD64 Family 26 Model 68。8 games/8 simulationsの中央値: blocking concurrency 1 = 544.93 µs、4 = 302.58 µs、external max batch 1 = 640.49 µs、32 = 491.18 µs。専用runnerではないため絶対gateにしない |
| Python 256-row copy/encode micro measurements | passed | float64 logits/value のC-contiguous変換 8.57 µs、256 observations encode/owned NumPy生成 77.4 µs。`timeit` best of 5、絶対gateにしない |
| isolated CPython 3.13 wheel selfplay smoke | passed | top-level `SelfPlaySession`、NumPy dummy model、`DatasetWriter`、deep validationをprivate moduleなしで確認 |

## 10. 先送り事項

- none

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を作成した
- [ ] 検証結果または未実行理由を記録した
- [x] package / public API に触れる gate を記録した
