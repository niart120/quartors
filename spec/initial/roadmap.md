# `quartors` 実装ロードマップ

- 文書状態: Version 2
- 現在の完了対象: `quartors 0.2.0`
- 実装状態: M8 complete（[`unit_018`](../complete/unit_018/COMPOUND_ACTION_OBSERVATION_V2.md)）、M9 complete（[`unit_019`](../complete/unit_019/BOARD_AUTOMORPHISM_REPRESENTATIVES.md)）

## 1. 完了の定義

`quartors 0.2.0` は、次の全てを満たした時点で実装完了とする。

1. `quartors-core` が複合Action、17 ply状態遷移、26-plane観測を提供する。
2. `quartors-search` が289要素方策と最大240分岐を扱い、actor視点backupを維持する。
3. `quartors-selfplay` と `quartors-arena` が複合Actionとv2外部推論batchで完走する。
4. `quartors-data` がformat v2の保存・読出・深い検証を提供する。
5. Python top-level API、PyO3、stub、NumPy配列が同じv2契約を公開する。
6. workspaceとPython packageの版が `0.2.0`、action/observation/state/dataset版が2で一致する。
7. dataset-v2 golden fixtureとversion 1拒否試験がある。
8. wheel-only consumerがprivate moduleなしでCore、Search、Self-play、Data、Arenaを利用できる。
9. Rust、Python、Maturin、wheel、fuzz、benchmarkの選択したgateに結果を記録する。
10. 強化学習frameworkへ直接依存せず、Python callbackと複数outstanding batchを導入しない。

Rustコードだけが動く状態、editable installだけが動く状態、仕様とstubが古い状態は完了ではない。tag作成と公開はこの実装完了条件に含めず、明示承認を得たrelease workとして分離する。

## 2. 作業原則

- 規範仕様を先に更新し、失敗するtestで契約差を固定してから実装する。
- 作業単位は `unit_018/COMPOUND_ACTION_OBSERVATION_V2.md` だけとする。
- Core→Search→Self-play/Arena→Data→PyO3/Python/packageの依存順で進める。
- behavior changeと無関係な構造整理を混ぜない。必要な整理は各green後に限定する。
- seed、値の視点、合法手mask、GIL、crate依存方向を性能変更より優先する。
- version 1モデル・datasetを推測して変換しない。

## 3. 完了済み基盤

M0からM7は `quartors 0.1.0` の完了済み基盤であり、各詳細と証拠は `spec/complete/unit_001` から `unit_015` に保存する。

| 段階 | 成果物 | 状態 |
|---|---|---|
| M0 | workspace、CI、mixed package基盤 | complete |
| M1 | core v1 | complete |
| M2 | search v1 | complete |
| M3 | dataset format v1 | complete |
| M4 | self-play v1 | complete |
| M5 | Arena v1 | complete |
| M6 | Python API v1 | complete |
| M7 | wheel、consumer、release基盤 | complete |

M0–M7のv1 shapeやformatは履歴上の成果物であり、`0.2.0` の現行公開契約ではない。現行契約は [`rules.md`](rules.md)、[`api.md`](api.md)、[`architecture.md`](architecture.md)、M8に従う。

## 4. M8: 複合Action・Observation v2・`0.2.0`

### 4.1 仕様と版

- `GiveOnly`、`PlaceOnly`、`PlaceAndGive` と17×17 indexを規範化する。
- Phase、`State.phase`、`SampleBatch.phases`、`legal_mask_bits` を削除する。
- observation/action/state/dataset versionを2へ上げる。
- workspace、Python package、consumer pinを `0.2.0` へ揃える。
- version 1は変換不能としてreader/APIから拒否する。

出口条件:

- 4規範文書、AGENTS、README、stub、metadataが同じ版とshapeを示す。
- version 1を現行互換対象とする記述が残っていない。

### 4.2 Core

- 3 variantのActionと全288 index往復。
- `[u64;5]` のLegalActionsとinvalid slot常時0。
- 初手 `GiveOnly`、通常 `PlaceAndGive`、終局 `PlaceOnly` の状態遷移。
- 全非終局Action後のactor交代、最大17 ply、placement_count維持。
- StateV2 24 byte encode/decodeと不変条件検証。
- 26-plane ObservationV2。
- place軸だけのAction対称変換。

必須test:

- Action全288種、index 288、範囲外、variant不整合。
- 初手16手、最大分岐240手、終局PlaceOnly一意性。
- 全10勝利列、4属性の全0/全1、非勝利、draw、17 ply。
- property test、state round-trip、8対称変換と逆変換。
- 初期、GiveOnly後、PlaceAndGive後の26 planeを要素単位で検査。

出口条件:

- `size_of::<State>() <= 32`、core hot path heap allocationなし。
- core target test、property test、fuzz対象がv2でgreen。

### 4.3 Search

- `Evaluation`、prior、visit count、policyを289要素へ拡張する。
- 最大240子をnode arenaへ欠落なく展開する。
- masked softmax、root noise、温度Action選択をLegalActionsへ適用する。
- `State.apply()` と `SearchResult.select_action()` でAction値を渡す。
- backupは親子actor比較を維持し、全非終局辺で符号反転する。

必須test:

- 非合法visit 0、visit合計、invalid slot 0。
- maximum branching、max node不足、terminal root/leaf。
- NaN/Inf拒否、合法手1個、seed再現性。
- 全非終局辺の符号反転、即時勝利、forced loss。

出口条件:

- 終局Stateを外部評価へ送らない。
- `c_puct`、simulation数、Dirichlet alphaなど既定値を構造変更に合わせて調整しない。

### 4.4 Self-playとArena

- game進行、trajectory、sample上限、温度切替を複合Action単位へ移行する。
- active game予約を最大17sampleで計算する。
- inference observation/mask/policyをv2 shapeへ変更する。
- outstanding batch 1個、FAILED、model slot、seed、paired rolesを維持する。

必須test:

- blocking/external経路の全局完走と最大17samples/game。
- actor視点value、model version、temperature切替、backpressure/drain再開。
- `(N,17,17)` 受理、`(N,289)`・別shape・NaN/Inf拒否、FAILED後拒否。
- terminal state非送信、Arena役割交換、model slot、root noiseなし。

出口条件:

- Python callbackなし、中核crateへPyO3/NumPy依存なし。

### 4.5 Data v2

- StateV2を24 byteで維持し、旧phase byteをreserved 0へ戻す。
- magic `QRTSQDS2`、32 byte header、1200 byte recordを実装する。
- visit countsはoffset 24から289個、ID・outcome・reservedはarchitectureのoffsetへ固定する。
- dataset-v2 golden fixtureをwriterから生成して保存する。
- dataset-v1 fixtureは版不一致試験の入力だけに残す。

必須test:

- codec/golden bytes、1件と複数shard round-trip。
- v1・未知版拒否、reserved不正、checksum破損、truncated file、件数不一致。
- 非合法visit、invalid slot、state不変条件、outcome/valueのdeep validation。

出口条件:

- v1 reader APIを残さず、version mismatchとcorruptionを区別する。

### 4.6 PyO3、Python、package

- immutable Action wrapperとtop-level re-exportを追加する。
- `State.apply()`、`legal_actions()`、`transform_action()`、`SearchResult.select_action()` をAction型へ変更する。
- 全NumPy shapeを26×4×4と17×17へ同期する。
- `Phase`、`phases`、`legal_mask_bits` を実装、stub、export、testから削除する。
- wheel/sdist artifact契約をdataset-v2 fixtureと `0.2.0` へ更新する。

必須test:

- Action construction/value equality/hash/read-only property/type error。
- dtype、shape、C-contiguous、read-only/ownership。
- exception mapping、GIL、public import、typing fixture。
- wheel-only consumer end-to-end。

出口条件:

- `quartors._native` を公開例で使わず、clean environmentでwheelだけから成功する。

### 4.7 Fuzzとbenchmark

fuzz:

```powershell
cargo +nightly fuzz run state_decode -- -runs=10000
cargo +nightly fuzz run safe_actions -- -runs=10000
```

benchmarkは同一マシンで次の順に直列実行する。

1. Core: 最大分岐、Action適用、26-plane符号化
2. Search: 289-action MCTS
3. Self-play: games/second、v2 inference batch生成・submit
4. Data: 1200 byte record read/write

旧 `baseline-0.1.0` との差を記録するが、次元変更を含むため絶対値を合否閾値にしない。測定していない学習モデル/GPU層の性能を推測しない。

## 5. M8必須gate

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --all-features --locked
cargo build --workspace --all-features --locked
uv lock --check
uv run ruff format --check .
uv run ruff check .
uv run ty check --no-progress
uv run maturin develop --locked
uv run python -m pytest
uv run maturin build --locked
uv run python tests/python/verify_wheel.py
```

追加確認:

- `cargo metadata --locked --no-deps --format-version 1`
- `cargo tree --workspace -i pyo3 --locked` と `-i numpy`
- `cargo test --doc --workspace --all-features --locked`
- fuzz各10,000 runs
- core/search/selfplay/data benchmark

未実行commandは理由をwork unitへ記録する。pytestとwheel verifierはCodexのWindows環境では初回からsandbox外で実行する。

## 6. M9: BoardAutomorphismと代表状態列挙

M8後の最初のsolver基盤を[`unit_019`](../complete/unit_019/BOARD_AUTOMORPHISM_REPRESENTATIVES.md)として実装した。

- `quartors-solver -> quartors-core`のRust専用crate境界を追加する。
- 盤面32自己同型、駒384自己同型、actor相対正規化を実装する。
- `0+1`から一層ずつ進む代表状態列挙APIを公開する。
- 到達可能な`1+1`から`4+1`の代表数`8, 148, 3382, 91558`を検証する。
- 独立なBurnside計数で生の`8, 148, 3382, 91746`と勝利配置188軌道を確認する。

勝敗値の弱解決、tablebase、Python公開、`5+1`以降の件数保証は後続work unitへ分離する。

## 7. M9後の候補

- v2データを使う学習モデルとcheckpoint管理
- 探索ハイパーパラメータの測定・再調整
- MCTS部分木再利用、複数outstanding batch、CPU/GPU overlap
- dataset append/resume、random index、memory-mapped reader
- board/action symmetry augmentation
- framework adapter、強さ評価、弱解決/tablebase

これらは `unit_019` へ混ぜず、代表層の実測・利用側の要求が揃ってから別work unitにする。
