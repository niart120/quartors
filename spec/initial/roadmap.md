# `quartors` 初期実装ロードマップ

- 文書状態: Draft 0.1
- 完了対象: `quartors 0.1.0`

## 1. 完了の定義

`quartors 0.1.0` は、次の全てを満たした時点で完了とする。

1. `quartors-core` がルール仕様どおりの状態遷移を提供する
2. `quartors-search` が PUCT MCTS と組み込み評価器を提供する
3. `quartors-selfplay` が組み込み評価器と外部バッチ推論の両方で自己対戦できる
4. `quartors-arena` が役割交換を含む評価対局を実行できる
5. `quartors-data` が versioned dataset を保存・読出・検証できる
6. PyO3 バインディングが中核5クレートを Python API として公開する
7. `pip install quartors` 後、別リポジトリから private module を使わず利用できる
8. wheel をクリーン環境へインストールする統合試験が通る
9. API、アーキテクチャ、ルール、データ版番号が文書と一致する
10. PettingZoo、Gymnasium、OpenSpiel、PyTorch、JAX に直接依存しない

実装が Rust 内だけで動いても、Python 配布と consumer 統合が完成していなければ `0.1.0` は未完了である。

## 2. 実装方針

- 正しさを先に固定し、並列化と低水準最適化は測定後に行う
- 各マイルストーンを独立にテスト可能な状態で終える
- Python binding は最後に一括実装せず、各クレート完成時に薄い smoke binding を追加する
- Python 公開 API の凍結は中核5クレートの統合後に行う
- 乱数を使う API は seed を明示する
- 学習モデルを実装しなくても、rollout evaluator で全経路を検証できるようにする
- 外部推論経路はダミーモデルで end-to-end テストする

## 3. マイルストーン一覧

| 段階 | 成果物 | 主な出口条件 |
|---|---|---|
| M0 | リポジトリ基盤と仕様固定 | workspace、CI、文書、package skeleton |
| M1 | `quartors-core` | ルール、状態、観測、対称性、property test |
| M2 | `quartors-search` | PUCT MCTS、rollout evaluator、外部評価状態機械 |
| M3 | `quartors-data` | manifest、shard、reader/writer、検証 |
| M4 | `quartors-selfplay` | blocking runner、外部推論 session、サンプル生成 |
| M5 | `quartors-arena` | Random/MCTS/外部モデル対局、役割交換 |
| M6 | Python API 完成 | PyO3、NumPy、型情報、全公開 API |
| M7 | 統合・配布 | wheel、consumer test、性能基準、`0.1.0` |

依存関係により M1 は先行必須、M2 と M3 は M1 後に並行可能、M4 は M2/M3 後、M5 は M2 後に進められる。M6 は各段階で増分実装し、M4/M5 完了後に公開 API を確定する。

---

## M0: リポジトリ基盤と仕様固定

### 実装内容

- Cargo workspace 作成
- 5個の中核 crate 作成
- `bindings/quartors-python` 作成
- mixed Rust/Python package 構成作成
- `pyproject.toml` 作成
- `python/quartors` package skeleton 作成
- formatting、lint、test 用 CI 作成
- benchmark と fuzzing の配置作成
- 本仕様文書をリポジトリへ格納

### 最初から固定する名前

```text
Repository:          quartors
PyPI distribution:  quartors
Python import:       quartors
Native module:       quartors._native
Rust crates:
  quartors-core
  quartors-search
  quartors-selfplay
  quartors-arena
  quartors-data
Binding crate:
  quartors-python
```

### CI の最低構成

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python -m pytest tests/python
```

バインディングが未完成の段階では、Python test を import smoke test から開始する。

### 出口条件

- `cargo metadata` で循環依存がない
- `quartors-core` から PyO3 が依存グラフに入らない
- 空実装でも全 crate がビルド可能
- Python package skeleton から `quartors.__version__` を取得できる
- README から4仕様文書へ到達できる
- ライセンスと貢献方針が明示されている

---

## M1: `quartors-core`

### 実装内容

#### 型

- `Player`
- `Phase`
- `Piece`
- `Position`
- `Action`
- `Outcome`
- `LegalActions`
- `BoardSymmetry`
- `State`
- `IllegalAction`

#### ルール

- 初期状態
- SELECT 合法手
- PLACE 合法手
- actor 遷移
- 駒選択と未使用マスク更新
- 駒配置
- 10列の勝利判定
- 引き分け
- 終局後の行動拒否

#### 符号化

- observation v1
- action mask
- board tuple 相当の読出し
- 8個の盤面対称変換
- PLACE action の対称変換

#### 内部診断

- `State::validate()` を test/debug 用に用意
- 人間が読める盤面 render
- versioned な内部 state encoding v1

### 必須単体テスト

1. 初期状態は P0 SELECT、合法手16個
2. SELECT 後に actor が交代し PLACE になる
3. PLACE 後に actor を維持し SELECT になる
4. 選択済み駒を再選択できない
5. 使用済み位置へ配置できない
6. 全10勝利列を検出する
7. 各属性ビットの全0・全1を検出する
8. 共通属性がない4駒を勝利としない
9. 勝利配置後の合法手は0
10. 盤面満杯かつ非勝利なら引き分け
11. 最大 ply は32
12. 対称変換と逆変換で元状態へ戻る
13. SELECT action は盤面対称変換で変わらない
14. PLACE action は正しい位置へ変換される
15. observation の shape、チャネル、値を検証する

### property test

ランダムな合法行動列について、各適用後に次を確認する。

- 状態不変条件
- 駒重複なし
- legal mask と iterator の一致
- `apply()` と検証済み `apply_unchecked()` の結果一致
- 終局まで32 action 以下

### fuzz test

- 任意バイト列の state decode で panic しない
- 任意 action 列を safe API へ渡して panic しない

### 性能確認

- `size_of::<State>() <= 32`
- `legal_actions()` の heap allocation なし
- `apply_unchecked()` の heap allocation なし
- 勝利判定、状態遷移、観測符号化の criterion benchmark を保存

### Python 増分バインディング

M1 完了時点で次だけを Python から利用可能にする。

```python
import quartors

state = quartors.State.initial()
state.legal_actions()
state.action_mask()
state = state.apply(0)
state.observation()
state.render()
```

### 出口条件

- [`rules.md`](rules.md) の全規則を実装
- Rust test、property test、fuzz smoke が通る
- Python から1ゲームを終局まで進行できる
- Python と Rust の board/action ID が一致する
- core に search/data/PyO3 依存がない

---

## M2: `quartors-search`

### 実装内容

#### MCTS

- `MctsConfig`
- contiguous node arena
- selection
- expansion
- masked softmax
- terminal evaluation
- backup
- root visit counts
- root value
- temperature action selection
- optional root Dirichlet noise

#### 評価器

- `BatchEvaluator` trait
- `UniformEvaluator`
- `RolloutEvaluator`

#### 外部評価状態機械

- 未評価 leaf の request 生成
- request ID
- evaluation submit
- shape に依存しない Rust 内部結果検証
- 検索完了判定
- outstanding request の整合性

### 重要なテスト

#### 値の視点

次の2ケースを人工木で固定する。

```text
SELECT -> PLACE: actor changes    => backup sign flips
PLACE  -> SELECT: actor same      => backup sign preserved
```

このテストは MCTS 実装変更時も削除しない。

#### 探索の正当性

- 非合法手の visit count は0
- visit count 合計が規定 simulation 数と一致
- terminal leaf は evaluator へ送られない
- immediate winning action を scripted evaluator で選べる
- forced loss の値が正しい
- masked softmax が NaN を生まない
- 合法手1個の局面で必ずその手を選ぶ
- 同じ seed の単一スレッド探索は同じ結果
- max node 超過を明示エラーにする

#### rollout evaluator

- 終局まで合法手だけを選ぶ
- 値が `[-1, 1]`
- leaf actor 視点で結果を返す
- seed 固定で再現する

### Python 増分バインディング

```python
mcts = quartors.Mcts(
    quartors.MctsConfig(simulations=200),
    quartors.RolloutEvaluator(rollouts_per_leaf=1),
)
result = mcts.search(state, seed=42)
action = result.select_action(temperature=0.0, seed=43)
```

NumPy の `visit_counts` と `policy` を返す。

### ベンチマーク

- simulations/second
- node allocation 費用
- rollout throughput
- branching factor 別 search throughput
- `simulations` に対する時間・ノード数の増加

### 出口条件

- MCTS が Random agent より明らかに強いことを小規模 Arena 相当の test harness で確認
- 値の視点テストが通る
- Python から built-in evaluator で search できる
- search crate から selfplay/arena/data/PyO3 へ依存しない
- 外部評価状態機械を Rust test の dummy evaluator loop で完走できる

「明らかに強い」の release gate は固定勝率ではなく、seed 固定の回帰対局セットで Random より多く勝つこととする。絶対勝率はベンチマーク結果として記録する。

---

## M3: `quartors-data`

### 実装内容

- `TrainingSample`
- `SampleBatch`
- dataset manifest v1
- shard format v1
- shard writer
- shard reader
- dataset writer
- dataset reader
- shallow validation
- deep validation
- SHA-256 checksum
- atomic finalization
- 未完成データセット検出

### 形式上の決定

- データセットはディレクトリ
- manifest は JSON
- shard は内部 `.qds` バイナリ
- endian は little-endian
- raw state と visit counts を正本として保存
- observation は読み出し時に生成
- value target は最終 outcome と sample actor から生成・検証
- 直接 `.qds` を解析することを Python 公開契約にしない

### テスト

1. 1件、shard境界直前、境界直後の round-trip
2. 複数 shard の順序維持
3. manifest sample count 一致
4. checksum 一致
5. 1 byte 破損の検出
6. truncated file の検出
7. unknown format version の拒否
8. incomplete manifest の拒否
9. 非合法手に visit count があるサンプルの deep validation 失敗
10. value target の actor 視点検証
11. writer close 前のデータセットを完成扱いしない
12. 同一入力から同一論理サンプルを読める

### Python 増分バインディング

M3 では、Rust test fixture と Rust writer が生成したデータセットの読出しを先に公開する。`DatasetWriter.append()` と self-play 由来 `SampleBatch` の統合は M4 で完成させる。

```python
dataset = quartors.Dataset.open("tests/fixtures/dataset-v1")
for batch in dataset.iter_batches(1024):
    consume(batch)

dataset.validate(deep=True)
```

### 出口条件

- Rust で書いた dataset を Python から読める
- Rust 内部の fixture batch を writer/reader で round-trip できる
- Python から format v1 fixture の配列 shape/dtype を確認できる
- 破損と版不一致を区別した例外に変換できる
- data crate から selfplay/arena/PyO3 へ依存しない
- format v1 の fixture をリポジトリへ保存し、後方互換テストに使う

---

## M4: `quartors-selfplay`

### 実装内容

#### 共通

- `SelfPlayConfig`
- game scheduler
- trajectory
- final outcome の value target 付与
- `SelfPlaySummary`
- game ID
- model version
- temperature schedule
- root noise
- sample buffer
- backpressure

#### 組み込み評価器経路

- blocking self-play runner
- game 単位の並列化
- dataset writer への直接出力
- GIL を解放した Python 関数

#### 外部推論経路

- `SelfPlaySession`
- `InferenceBatch`
- `next_inference_batch()`
- `submit_inference()`
- `drain_samples()`
- `finish()`
- outstanding batch 1個の state machine
- NumPy shape/dtype/value 検証

### セッション状態

```text
CREATED
  │ first next_inference_batch
  ▼
RUNNING
  ├─► WAITING_FOR_INFERENCE
  │       │ submit_inference
  │       └──────────────► RUNNING
  ├─► BACKPRESSURED
  │       │ drain_samples
  │       └──────────────► RUNNING
  ├─► FINISHED
  └─► FAILED
```

不正な状態遷移は `ProtocolError` とする。FAILED 後は診断情報以外の操作を拒否する。

### テスト

#### blocking runner

- Uniform/rollout evaluator で指定ゲーム数を完走
- 指定 seed の単一スレッド結果が再現
- dataset sample count が trajectory 数と一致
- 各 sample の visit counts と合法手が整合
- final value が actor 視点
- game ID 重複なし

#### 外部 session

- ゼロ値・一様ロジットの dummy model で完走
- batch size 1、非割切り batch、十分大きい batch
- submit 前の次 batch 要求を拒否
- batch ID 不一致を拒否
- shape 不一致を拒否
- NaN/Inf を拒否
- `values < -1` または `values > 1` を拒否
- terminal state が inference batch に入らない
- active game ごとの最大32サンプルを予約し、buffer 上限を超えて新規ゲームを開始しない
- sample buffer 上限で新規ゲーム開始を停止
- drain 後に再開
- 完了後の全 sample を回収できる
- model version が全 sample へ伝播
- セッション中の model version 変更 API が存在しない

### Python 統合例

テスト用 consumer は NumPy だけで dummy model を実装する。

```python
def dummy_model(observations, action_masks):
    n = observations.shape[0]
    logits = np.zeros((n, 16), dtype=np.float32)
    values = np.zeros((n,), dtype=np.float32)
    return logits, values
```

PyTorch を test dependency にしない。

### 性能確認

- concurrent games 別 throughput
- inference batch size 分布
- Rust advance 時間
- observation encode 時間
- sample buffer memory
- Python submit の copy 費用

### 出口条件

- blocking runner が直接 dataset を生成できる
- external session が dummy model で end-to-end 完走する
- Python callback を Rust から呼んでいない
- 1件ずつの Python object ではなく NumPy batch を返す
- backpressure でメモリ上限を制御できる
- selfplay crate から PyO3 へ依存しない

---

## M5: `quartors-arena`

### 実装内容

- `AgentSpec`
- Random agent
- Rollout MCTS agent
- External MCTS agent
- `ArenaConfig`
- paired role scheduler
- `ArenaResult`
- blocking Arena
- `ArenaSession`
- model slot routing

### 対局規約

- root noise 無効
- temperature 0
- P0/P1 の両役割を集計
- paired roles では偶数ゲーム必須
- seed は対局ペアと role から決定
- illegal action は agent bug として対局を即時失敗させ、通常の敗北へ黙って変換しない

### テスト

1. Random 対 Random が指定ゲーム数を完走
2. A/B 勝敗と role 別勝敗の合計が games と一致
3. paired roles で A/B が各 role を同数担当
4. Rollout MCTS が Random より回帰対局セットで多く勝つ
5. external A 対 built-in B が完走
6. external A 対 external B が model slot 0/1 を正しく付与
7. Arena の inference batch に root noise が混入しない
8. temperature 0 で最大 visit action を選ぶ
9. batch ID/shape/value 検証は SelfPlaySession と一致

### Python 増分バインディング

```python
session = quartors.ArenaSession(
    quartors.ArenaConfig(games=200, paired_roles=True, seed=42),
    quartors.AgentSpec.external_mcts(0, quartors.MctsConfig(simulations=400)),
    quartors.AgentSpec.external_mcts(1, quartors.MctsConfig(simulations=400)),
)
```

Python 側のテストモデルは slot ごとに異なる固定出力を返し、routing を検証する。

### 出口条件

- built-in agents だけなら Rust 内で Arena が完結
- external agent が1体または2体でも協調 session が完走
- role 交換と role 別統計が正しい
- arena crate から selfplay/data/PyO3 へ依存しない

---

## M6: Python API と bindings の完成

M1からM5で増分実装した binding を、[`api.md`](api.md) の公開契約へ揃える。

### 実装内容

- `quartors._native` PyO3 module
- トップレベル re-export
- Python 例外階層
- dataclass 互換の設定型、または同等の Python API
- NumPy 入出力
- `py.typed`
- `.pyi` stub
- docstring
- `__version__`
- build information
- GIL 解放
- Rust error 変換
- panic containment

### 公開 API の確認

最低限、次を全て top-level import できる。

```python
from quartors import (
    State,
    Player,
    Phase,
    Outcome,
    BoardSymmetry,
    Mcts,
    MctsConfig,
    UniformEvaluator,
    RolloutEvaluator,
    SearchResult,
    InferenceBatch,
    SelfPlayConfig,
    SelfPlayProgress,
    SelfPlaySession,
    SelfPlaySummary,
    AgentSpec,
    ArenaConfig,
    ArenaSession,
    ArenaResult,
    SampleBatch,
    DatasetWriter,
    Dataset,
    encode_states,
    transform_action,
    selfplay_to_dataset,
    run_arena,
)
```

共通定数と公開例外も top-level から参照可能にする。

### API 品質条件

- `quartors._native` を README 例に出さない
- Python 例外に Rust の内部型名だけを表示しない
- `repr()` に主要設定と進捗を表示する
- ndarray の shape/dtype を docstring と test で一致させる
- 返却配列の所有権を明確にする
- session の同時呼び出しを検出する
- state object は Python から内部変更できない
- enum は Python の整数列挙として比較できる

### 型検査

公開 examples と consumer fixture に静的型検査を実行する。

- `State.actor` が `Player | None`
- `InferenceBatch` 配列が `numpy.ndarray`
- `drain_samples()` が `SampleBatch | None`
- `PathLike[str]` を受け入れる

### 出口条件

- [`api.md`](api.md) の全必須 API が存在
- private native module なしで全例が動く
- Python test suite が wheel install 後に通る
- type stub test が通る
- 長時間 Rust 処理で GIL を解放する test が通る
- PyO3 依存が `quartors-python` 以外にない

---

## M7: 統合、配布、`0.1.0`

### 7.1 consumer fixture

別リポジトリ利用を模した最小 consumer project を test fixture として用意する。

```text
consumer-smoke/
├── pyproject.toml
└── tests/
    └── test_end_to_end.py
```

consumer は次だけを行う。

1. build 済み wheel を依存としてインストール
2. `import quartors`
3. `State` を進める
4. dummy model で SelfPlaySession を完走
5. `SampleBatch` を DatasetWriter へ保存
6. Dataset を再読込
7. slot 0/1 の dummy model で ArenaSession を完走

consumer から次を参照してはならない。

- Rust workspace path
- `quartors._native`
- リポジトリ内の test helper
- unpublished crate

### 7.2 release artifacts

- source distribution
- CI で宣言した各 CPython/OS 向け wheel
- checksums
- changelog
- API docs
- format v1 fixture

最低限、主要な Linux、macOS、Windows 開発環境向け wheel を release matrix に含める。サポート対象は `pyproject.toml` と README に一致させる。

### 7.3 品質ゲート

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --doc --workspace
python -m pytest
python -m build
# built wheel を clean venv へ install
# consumer smoke test
```

次も完了させる。

- sanitizer または Miri を適用可能な core/data 範囲で実行
- fuzz smoke corpus 実行
- benchmark baseline 保存
- dependency license 確認
- package metadata 確認
- sdist からの build 確認
- README の Python 例を doctest または実行 test 化

### 7.4 `0.1.0` release acceptance scenario

以下が全て実行できることを最終受入シナリオとする。

```python
import numpy as np
import quartors

# Core
state = quartors.State.initial()
assert state.phase == quartors.Phase.SELECT
assert state.action_mask().shape == (16,)

# Built-in search
mcts = quartors.Mcts(
    quartors.MctsConfig(simulations=64),
    quartors.RolloutEvaluator(),
)
result = mcts.search(state, seed=1)
state = state.apply(result.select_action(seed=2))

# External self-play
session = quartors.SelfPlaySession(
    quartors.SelfPlayConfig(
        games=8,
        concurrent_games=4,
        mcts=quartors.MctsConfig(simulations=16),
        seed=3,
    )
)

with quartors.DatasetWriter.create("smoke-dataset") as writer:
    while True:
        batch = session.drain_samples()
        if batch is not None:
            writer.append(batch)

        if session.is_finished:
            break

        req = session.next_inference_batch(32)
        if req is None:
            continue

        logits = np.zeros((len(req.model_slots), 16), dtype=np.float32)
        values = np.zeros((len(req.model_slots),), dtype=np.float32)
        session.submit_inference(req.id, logits, values)

    batch = session.drain_samples()
    if batch is not None:
        writer.append(batch)

summary = session.finish()
assert summary.games_completed == 8

# Data
dataset = quartors.Dataset.open("smoke-dataset")
dataset.validate(deep=True)
assert len(dataset) > 0

# Arena
arena = quartors.ArenaSession(
    quartors.ArenaConfig(games=4, paired_roles=True, seed=4),
    quartors.AgentSpec.external_mcts(
        0, quartors.MctsConfig(simulations=16)
    ),
    quartors.AgentSpec.external_mcts(
        1, quartors.MctsConfig(simulations=16)
    ),
)

while not arena.is_finished:
    req = arena.next_inference_batch(32)
    if req is None:
        break
    logits = np.zeros((len(req.model_slots), 16), dtype=np.float32)
    values = np.zeros((len(req.model_slots),), dtype=np.float32)
    arena.submit_inference(req.id, logits, values)

arena_result = arena.finish()
assert arena_result.games == 4
```

このシナリオが clean environment の wheel install 後に通ることを必須とする。

### 7.5 出口条件

- M0からM6の出口条件を全て満たす
- release acceptance scenario が通る
- wheel と sdist を生成できる
- consumer fixture が通る
- format v1 fixture を読み続けられる
- known critical bug がない
- `0.1.0` tag と PyPI package version が一致する

---

## 4. 横断的な作業

### 4.1 文書と実装の同期

次の変更はコードだけで行わない。

- action encoding
- observation channels
- value perspective
- state transition
- dataset fields
- Python public names
- exception semantics

変更時は対応する仕様文書、version constant、fixture、consumer test を同じ変更セットで更新する。

### 4.2 API 破壊の検出

Python の公開シンボル一覧と主要 signature を snapshot test する。`0.1.x` の patch release で意図せず消えないようにする。

### 4.3 依存管理

- 中核 crate の依存を最小限にする
- PyO3/NumPy は binding crate だけ
- serialization crate の自動導出だけで永続形式を固定しない
- lockfile をリポジトリへ含める
- release 前に依存ライセンスを確認する

### 4.4 エラーメッセージ

テストでは例外型を主に検証し、文言完全一致へ過度に依存しない。ただし、次の診断情報は含める。

- illegal action ID
- current phase
- batch ID
- expected/actual shape
- dataset path
- expected/actual format version
- corrupt shard path

### 4.5 性能回帰

benchmark 数値を CI の絶対 gate にするのは、安定した専用 runner が用意できるまで避ける。代わりに次を code review gate とする。

- core hot path への新規 allocation
- per-node Python crossing
- Node ごとの heap object
- Sample ごとの Python object 生成
- 全 dataset の一括メモリ読込

専用 benchmark runner を導入した後、基準比で回帰閾値を設定する。

---

## 5. リスクと対策

| リスク | 影響 | 初期対策 |
|---|---|---|
| SELECT/PLACE で値の符号を誤る | 学習データとMCTSが静かに壊れる | 人工木の専用回帰テストを固定 |
| Python callback を細かく呼ぶ設計へ戻る | GPU batching不能、速度低下、GIL複雑化 | 協調型 `InferenceBatch` だけを公開 |
| external session が複雑化する | deadlock、メモリ増加 | outstanding batch 1個、単一所有者、backpressure |
| データ形式を早期に固定しすぎる | 後方互換負担 | `.qds` を opaque とし、versioned reader API を契約 |
| 観測の意味を暗黙変更する | 過去モデル・データが誤動作 | `OBSERVATION_VERSION` と fixture |
| Rust API と Python API が一対一になりすぎる | 内部最適化で公開APIが壊れる | `_native` 非公開、粗い Python API |
| wheel 配布で詰まる | 別リポジトリから使えない | M0から binding build、M6前にも wheel smoke |
| 並列化を先行する | 再現不能、デバッグ困難 | 決定性モードとゲーム単位並列を先行 |
| rollout baseline が弱い | MCTSの有効性を判断しにくい | scripted evaluator、即時勝利 test、Arena回帰セット |
| サンプルを貯めすぎる | 長時間self-playでOOM | bounded buffer と `drain_samples()` |

---

## 6. `0.1.0` 後の候補

優先順位はベンチマークと RL リポジトリの実需で決める。

### 近い候補

- MCTS 部分木再利用
- 単独・複数ルート向け外部 `SearchSession`
- 複数 outstanding inference batch
- external session の CPU/GPU overlap
- dataset append/resume
- dataset random index
- board symmetry を使った batch augmentation
- Arena の信頼区間と昇格判定補助
- heuristic evaluator
- depth-limited alpha-beta baseline

### 性能候補

- shared-tree parallel MCTS
- transposition table
- compact node layout
- SIMD observation encode
- memory-mapped dataset reader
- Rust 内 ONNX または別推論バックエンド

### 連携候補

これらは `quartors` 本体ではなく、原則として別リポジトリまたは別パッケージで実装する。

- PettingZoo adapter
- Gymnasium adapter
- OpenSpiel adapter
- PyTorch Dataset/DataPipe helper
- JAX input pipeline
- tournament dashboard

### 研究候補

- 駒属性の置換・反転対称性
- exact endgame solver
- tablebase
- perfect-play analysis
- policy/value calibration
- league self-play
- population-based opponent sampling

`0.1.0` では将来候補のために中核を抽象化しすぎない。公開済み Python API と `BatchEvaluator`、`InferenceBatch`、versioned data の接続点を維持し、実需が確定してから拡張する。
