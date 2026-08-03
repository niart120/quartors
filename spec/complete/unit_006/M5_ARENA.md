# M5 `quartors-arena` 仕様書

## 1. 概要

### 1.1 目的

`quartors-arena` に、Random、組み込み Rollout MCTS、外部 MCTS の2エージェントを公平な役割交換で対局させる blocking runner と協調型 session を実装する。Arena 固有の root noise 無効、temperature 0、model slot routing、勝敗と役割別統計を Rust と Python の公開境界で一致させる。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| user request | roadmap の M5 を Agentic SDD に沿って実施し、論理単位で commit 後に PR merge/cleanup する | current thread |
| roadmap | M5 の agents、paired scheduler、blocking runner、external session、Python 増分 binding、出口条件 | `spec/initial/roadmap.md` M5 |
| API | `AgentSpec`、`ArenaConfig`、`run_arena`、`ArenaSession`、`ArenaResult` | `spec/initial/api.md` Arena API |
| architecture | Arena crate 責務、公平な役割交換、model slot、共通 inference protocol | `spec/initial/architecture.md` Arena 節 |
| rules | actor、P0/P1、phase、outcome、最大32 ply | `spec/initial/rules.md` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| Rust evaluator | built-in AgentSpec 2体と ArenaConfig | 指定ゲーム数を完走し、A/B と role 別の結果を返す | Rust 内で完結し、illegal action は error |
| Python model loop | external agent を含む ArenaSession | model slot ごとの NumPy batch を評価して全対局を完走できる | callback なし、outstanding batch は1個 |
| evaluator comparison | paired roles の対局ペア | A/B が P0/P1 を同数担当する | games は偶数、seed は pair と role から導出 |
| result consumer | 完了した全対局 | wins、draws、role 別 wins、平均手数が矛盾なく集計される | Elo/Glicko は含めない |

## 2. 対象範囲

- `AgentSpec` の Random、Rollout MCTS、External MCTS と入力検証
- `ArenaConfig` の game 数、並行数、paired roles、seed の検証
- paired role scheduler と pair/role 由来の決定的 seed
- root noise なし、temperature 0 の組み込み MCTS 対局
- `ArenaResult` の A/B、P0/P1、draw、平均手数の集計
- built-in agent のみを受け付ける blocking `run_arena`
- 1体または2体の external agent を駆動する `ArenaSession`
- inference batch の model slot 0..255、batch ID、行数、有限値、value 範囲の検証
- Python `AgentSpec`、`ArenaConfig`、`ArenaResult`、`run_arena()`、`ArenaSession`
- NumPy batch の既存 `InferenceBatch` 契約の再利用

## 3. 対象外

- M6 の Python API 全体の最終監査と、M7 の wheel/release 作業
- 学習サンプル生成、dataset、self-play crate との依存
- root Dirichlet noise、温度付き行動サンプリング
- Elo、Glicko、候補モデル昇格判定とその永続化
- Python callback、複数 outstanding inference batch、非同期 API
- 強化学習モデル、PyTorch/JAX、PettingZoo/Gymnasium/OpenSpiel 接続

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/rules.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| config / agents | 境界値と不正値 | 有効設定を保持し、不正値を具体的な error で拒否する | external slot は `0..=255` |
| paired schedule | 偶数 games と pair index | A/B が P0/P1 を各 games/2 回担当し、各 game seed が pair と role から決まる | 実行順や worker 番号に依存しない |
| blocking Random | Random 対 Random | 指定数が終局し、合計と平均手数が整合する | action は legal set から seeded 選択 |
| blocking Rollout | Rollout MCTS 対 Random | 固定回帰設定で Rollout MCTS がより多く勝つ | root noise なし、temperature 0 |
| external session | external 対 built-in / external | 要求・応答を反復して全対局を完了できる | terminal state を batch に含めない |
| model routing | external slot 0 対 slot 1 | batch の各行が手番 agent の slot を持つ | 同一 batch への slot 混在を許可 |
| protocol | next/submit/finish の不正呼出と不正評価 | SelfPlaySession と同等の ID/shape/finite/value error を返す | 値を黙って補正しない |
| illegal action | agent/search が非合法 action を返す | 対局全体を即時 error で終了する | 通常の敗北へ変換しない |
| Python API | top-level `quartors` のみを利用 | blocking と協調 session の両方を駆動できる | native module を直接使わない |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-skipped | config と AgentSpec が境界を検証し、paired scheduler が A/B の role 件数と pair/role seed を決定的に割り当てる | new / edge | unit | red は Arena API 未定義の compile failure。green は設定境界、rollout 0件拒否、role 同数、pair/role seed の unit test。型と schedule の責務が分離されており追加 refactor なし |
| refactor-skipped | Random 対 Random の blocking Arena が指定数を完走し、勝敗合計、role 別合計、平均手数を整合させる | new | integration | red は `run_arena` 未定義の compile failure。green は12 game、4 concurrency、同一seed再現、全体/role別合計、平均手数の integration test。runner/accumulatorが分離済みで追加 refactor なし |
| refactor-done | Rollout MCTS が Random より固定回帰対局で多く勝ち、外部 agent を blocking 経路が拒否する | new / regression | integration | red は Rollout が `InvalidAgentAction` で失敗。green は40 game/64 simulations/2 rolloutsの固定回帰とexternal拒否。Randomの既存乱数列を維持してruntimeを分離し、大きいMCTS variantをBox化 |
| refactor-skipped | external A 対 built-in B の ArenaSession が dummy evaluation で完走し、terminal state を batch に含めない | new | integration | red は `ArenaSession` 未定義の compile failure。green は4 game/2 concurrency/batch上限3、uniform評価、slot 7、terminal除外、最終集計。schedule/accumulatorを共有し駆動方式は分離済みで追加refactorなし |
| refactor-done | external A/B が slot 0/1 を手番どおりに付け、batch ID、行数、finite、value range、finish 違反を拒否する | edge / regression | integration | paired 4 gameの混在slotとslot別固定出力で完走。outstanding/ID/行数/NaN/Inf/value/finish/failed固定を確認。Arena searchがno-noise machineと一致し、temperature 0で最大visitを選ぶunit testを追加 |
| refactor-done | Python top-level API が config/agents/result を公開し、blocking と slot 別 dummy model の session を NumPy batch で完走する | new / package | package | red はtop-level Arena API欠落。green は公開config/agents/result、blocking、slot別float64 dummy model、readonly配列、shape/NaN error、GIL解放の3件。NumPy変換を共有し全駆動操作へlock適用 |

## 7. 設計メモ

- Arena は game ごとに state、A/B の role、pair/role 由来 seed、必要なら `SearchMachine` を所有する。
- 公開 `AgentSpec` は非公開 kind を保持する struct とし、検証済み constructor 以外から rollout 0件などの不正状態を作れないようにする。
- Random は state の legal action を seeded に選ぶ。Rollout MCTS と external MCTS は `SearchResult::select_action(0.0, seed)` を使い、最大 visit action を選ぶ。
- 組み込み MCTS は `Mcts::search()`、外部 MCTS は root noise なしの `SearchMachine::new()` を使う。
- `InferenceBatch` と `Evaluation` は `quartors-search` の型を再利用し、Arena crate へ NumPy/PyO3 型を入れない。M4 で selfplay に置かれていた batch 型は、既存の re-export を維持したまま search へ移す。
- blocking と session は role schedule と result accumulator を共有する。external agent を含む blocking 呼出は明示的に拒否する。
- `quartors-arena` の通常依存は `quartors-core`、`quartors-search`、乱数実装だけに限定する。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `crates/quartors-arena/` | modify/new | config、agents、scheduler、blocking runner、external session、test |
| `bindings/quartors-python/` | modify | Arena native binding、GIL 解放、例外変換 |
| `python/quartors/` | modify | Python 公開 class/function と stub |
| `tests/python/` | modify/new | blocking/session/model slot/package test |
| `spec/complete/unit_006/` | new | M5 の範囲、TDD 状態、検証、完了記録 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo fmt --all -- --check` | passed | workspace全体に整形差分なし |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | Arena、既存crate、binding、全targetを含めwarningなし |
| `cargo test --workspace --all-targets --all-features --locked` | passed | Arena 9件と既存Rust回帰、benchmark harnessが成功。Coreの明示baseline 1件のみignore |
| `cargo test --doc --workspace --locked` | passed | 中核5 crate。cdylibはdoc test対象外のwarningのみ |
| `cargo build --workspace --all-features --locked` | passed | 6 workspace crateのdev build成功 |
| `cargo tree -p quartors-arena --edges normal --locked` | passed | core/search/rand/rand_chachaのみ。selfplay/data/PyO3/NumPyなし |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | 宣言MSRVで全target成功 |
| `uv run ruff format --check .` / `uv run ruff check .` / `uv run ty check --no-progress` | passed | Python公開API、stub、全test/smokeを含む |
| `uv run maturin develop --locked` | passed | CPython 3.13へ最終native bindingをeditable install |
| `uv run python -m pytest tests/python` | passed | core/search/data/selfplay/arena/package 計28件 |
| `uv run maturin build --locked` | passed | CPython 3.13 wheel生成 |
| isolated CPython 3.13 wheel Arena smoke | passed | top-level `ArenaSession`、slot 0/1 dummy model、最終集計をprivate moduleなしで確認 |

## 10. 先送り事項

- none

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を作成した
- [x] 検証結果または未実行理由を記録した
- [x] package / public API に触れる gate を記録した
