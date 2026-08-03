# `quartors` API 初期仕様

- 文書状態: Draft 0.1
- 対象リリース: `quartors 0.1.0`
- 主契約: Python 公開 API
- 補助契約: Rust ワークスペース内 API

この文書は `quartors` の初期公開 API を規定する。ゲーム規則と行動の意味は [`rules.md`](rules.md) に従う。

## 1. API 設計方針

1. PyPI 配布名、import 名、リポジトリ名を `quartors` に統一する
2. Python 公開 API を利用者との主契約とする
3. ネイティブ拡張 `quartors._native` は非公開とし、直接 import させない
4. `State` は不変オブジェクトとし、`apply()` は新しい状態を返す
5. 方策の行動次元は常に16とする
6. ニューラルネットの値は、評価対象状態の行動主体から見た期待結果とする
7. Rust から Python の関数を探索ノード単位で呼び出さない
8. 外部推論は、Rust がまとめた NumPy バッチを Python が取得して結果を返す方式とする
9. PettingZoo、Gymnasium、OpenSpiel の型を公開 API に持ち込まない
10. Python API は CPython を対象とし、初期版では PyPy と free-threaded Python を対象外とする

## 2. パッケージ構造

利用者が import する名前空間は次とする。

```python
import quartors
```

推奨する内部配置は次である。

```text
quartors/
├── __init__.py
├── core.py
├── search.py
├── selfplay.py
├── arena.py
├── data.py
├── py.typed
├── _native.pyi
└── _native.<platform-extension>
```

`quartors.__init__` は主要クラスを再公開する。

```python
from quartors import (
    State,
    Player,
    Phase,
    Outcome,
    BoardSymmetry,
    Mcts,
    MctsConfig,
    SearchResult,
    SelfPlayConfig,
    SelfPlaySession,
    ArenaConfig,
    ArenaSession,
    Dataset,
    DatasetWriter,
    SampleBatch,
)
```

## 3. 共通定数

```python
quartors.ACTION_SIZE == 16
quartors.BOARD_SIZE == 4
quartors.MAX_PLIES == 32
quartors.OBSERVATION_SHAPE == (10, 4, 4)
quartors.OBSERVATION_VERSION == 1
quartors.ACTION_ENCODING_VERSION == 1
quartors.STATE_ENCODING_VERSION == 1
quartors.DATASET_FORMAT_VERSION == 1
```

版番号は学習データとモデルの互換性判定に使う。形が同じでも意味が変わる変更では、必ず対応する版番号を上げる。

実際に読み込まれた native extension の版と compile target は、次の不変な値として取得できる。

```python
@dataclasses.dataclass(frozen=True, slots=True)
class BuildInfo:
    package_version: str
    target_arch: str
    target_os: str


def build_info() -> BuildInfo: ...
```

`package_version` は `quartors.__version__` と一致する。`target_arch` と `target_os` は native extension を compile した Rust target の `std::env::consts::ARCH` と `std::env::consts::OS` であり、Python 実行時の platform 文字列から推測しない。

## 4. 列挙型

### 4.1 `Player`

```python
from enum import IntEnum

class Player(IntEnum):
    P0 = 0
    P1 = 1
```

### 4.2 `Phase`

```python
class Phase(IntEnum):
    SELECT = 0
    PLACE = 1
```

終局状態では `State.actor` と `State.phase` は `None` を返す。

### 4.3 `Outcome`

```python
class Outcome(IntEnum):
    DRAW = 0
    P0_WIN = 1
    P1_WIN = 2

    def value_for(self, player: Player) -> float: ...
```

`value_for()` は勝利なら `+1.0`、敗北なら `-1.0`、引き分けなら `0.0` を返す。

### 4.4 `BoardSymmetry`

```python
class BoardSymmetry(IntEnum):
    IDENTITY = 0
    ROTATE_90 = 1
    ROTATE_180 = 2
    ROTATE_270 = 3
    FLIP_HORIZONTAL = 4
    FLIP_VERTICAL = 5
    FLIP_MAIN_DIAGONAL = 6
    FLIP_ANTI_DIAGONAL = 7
```

駒属性の置換はこの列挙型に含めない。

## 5. Core API

### 5.1 `State`

規範シグネチャは次とする。

```python
class State:
    @classmethod
    def initial(
        cls,
        first_selector: Player = Player.P0,
    ) -> "State": ...

    @property
    def actor(self) -> Player | None: ...

    @property
    def phase(self) -> Phase | None: ...

    @property
    def ply(self) -> int: ...

    @property
    def placement_count(self) -> int: ...

    @property
    def board(self) -> tuple[int, ...]: ...

    @property
    def selected_piece(self) -> int | None: ...

    @property
    def remaining_mask(self) -> int: ...

    @property
    def legal_mask_bits(self) -> int: ...

    @property
    def is_terminal(self) -> bool: ...

    @property
    def outcome(self) -> Outcome | None: ...

    @property
    def returns(self) -> tuple[float, float]: ...

    def legal_actions(self) -> tuple[int, ...]: ...

    def action_mask(self) -> numpy.ndarray: ...

    def apply(self, action: int) -> "State": ...

    def apply_many(self, actions: collections.abc.Iterable[int]) -> "State": ...

    def observation(self) -> numpy.ndarray: ...

    def transform(self, symmetry: BoardSymmetry) -> "State": ...

    def render(self) -> str: ...
```

#### `board`

長さ16のタプルを返す。各要素は駒ID `0..15` または空きマスを表す `-1` である。盤面順序は行優先とする。

#### `legal_mask_bits`

下位16ビットを合法手マスクとして返す。ビット `i` が1なら行動 `i` は合法である。終局状態では0である。

#### `action_mask()`

次の配列を返す。

```text
shape: (16,)
dtype: numpy.bool_
order: C contiguous
```

返却配列は Python 側が所有する。配列の書き換えは `State` に影響しない。

#### `apply()`

合法手を適用した新しい `State` を返す。元の状態は変更しない。

次の場合は `IllegalActionError` を送出する。

- 行動が整数でない
- 行動が `0..15` の範囲外
- 現在のフェーズで不正な駒または位置を指定した
- 終局状態へ行動を適用した

#### `observation()`

非終局状態を学習器へ渡す観測テンソルを返す。

```text
shape: (10, 4, 4)
dtype: numpy.float32
order: C contiguous
value range: 0.0 or 1.0
```

チャネルは次で固定する。

| チャネル | 内容 |
|---:|---|
| 0 | マスが使用済みなら1 |
| 1 | 盤上駒の属性ビット0 |
| 2 | 盤上駒の属性ビット1 |
| 3 | 盤上駒の属性ビット2 |
| 4 | 盤上駒の属性ビット3 |
| 5 | 選択中の駒の属性ビット0を全マスへ複製 |
| 6 | 選択中の駒の属性ビット1を全マスへ複製 |
| 7 | 選択中の駒の属性ビット2を全マスへ複製 |
| 8 | 選択中の駒の属性ビット3を全マスへ複製 |
| 9 | `PLACE` フェーズなら全マス1、`SELECT` なら0 |

`SELECT` フェーズではチャネル5から8を全て0とする。行動主体のIDは観測へ含めない。ゲーム規則がプレイヤーに対して対称であり、値を現在の行動主体視点で定義するためである。

終局状態に対する `observation()` は `TerminalStateError` を送出する。探索器は終局状態を外部評価へ渡してはならない。

#### `transform()`

盤面の8対称変換を適用した新しい状態を返す。`PLACE` 行動の対応付けも `quartors.transform_action()` で取得できる。

```python
def transform_action(
    action: int,
    phase: Phase,
    symmetry: BoardSymmetry,
) -> int: ...
```

`SELECT` 行動は駒IDなので変換しない。

### 5.2 バッチ符号化

多数の状態を1回のネイティブ呼び出しで符号化する。

```python
def encode_states(
    states: collections.abc.Sequence[State],
) -> tuple[numpy.ndarray, numpy.ndarray]: ...
```

返り値は `(observations, action_masks)` である。

```text
observations: shape (N, 10, 4, 4), dtype float32
action_masks: shape (N, 16), dtype bool
```

終局状態が含まれている場合は `TerminalStateError` を送出し、部分結果を返さない。

## 6. Search API

初期版の探索は PUCT に基づく MCTS とする。完全解析や最善手保証は行わない。

### 6.1 値の規約

全ての評価値は、評価対象状態の `State.actor` から見た期待結果である。

```text
+1.0: 現在の行動主体が最終的に勝つ
 0.0: 引き分け
-1.0: 現在の行動主体が最終的に負ける
```

`SELECT` の後は行動主体が変わるためバックアップ時に符号を反転する。終局しなかった `PLACE` の後は同じ行動主体が `SELECT` を行うため符号を反転しない。

### 6.2 `MctsConfig`

```python
@dataclasses.dataclass(frozen=True, slots=True)
class MctsConfig:
    simulations: int = 800
    c_puct: float = 1.5
    max_nodes: int | None = None
```

制約は次とする。

- `simulations >= 1`
- `c_puct > 0`
- `max_nodes` を指定する場合は、少なくともルートと1回の展開を格納できる値

初期版では探索木の複数スレッド共有と transposition graph を実装しない。1ゲーム内の探索木は単一の論理所有者が更新する。

### 6.3 組み込み評価器

```python
class UniformEvaluator:
    def __init__(self) -> None: ...

class RolloutEvaluator:
    def __init__(
        self,
        rollouts_per_leaf: int = 1,
        rollout_limit: int = 32,
    ) -> None: ...
```

`UniformEvaluator` は合法手に一様 prior、値0を返す。テストと診断用途を主とする。

`RolloutEvaluator` は合法手に一様 prior を与え、ランダム終局ロールアウトの平均を値として返す。ロールアウト中は合法手だけを一様選択する。

### 6.4 `Mcts`

```python
class Mcts:
    def __init__(
        self,
        config: MctsConfig,
        evaluator: UniformEvaluator | RolloutEvaluator,
    ) -> None: ...

    def search(
        self,
        state: State,
        *,
        seed: int,
        add_root_noise: bool = False,
        dirichlet_alpha: float = 0.3,
        root_noise_fraction: float = 0.25,
    ) -> "SearchResult": ...
```

`state` は非終局でなければならない。`seed` は必須とし、暗黙のグローバル乱数を使わない。

`Mcts.search()` が直接受け取る評価器は初期版では Rust 組み込み評価器だけとする。Python ニューラルネットを使うノード単位 callback は受け付けない。外部モデルを使う探索は `SelfPlaySession` と `ArenaSession` の batched inference protocol から利用する。単独局面向け外部 `SearchSession` は `0.1.0` の対象外である。

### 6.5 `SearchResult`

```python
class SearchResult:
    @property
    def visit_counts(self) -> numpy.ndarray: ...

    @property
    def policy(self) -> numpy.ndarray: ...

    @property
    def root_value(self) -> float: ...

    @property
    def simulations(self) -> int: ...

    def select_action(
        self,
        *,
        temperature: float = 0.0,
        seed: int,
    ) -> int: ...
```

配列仕様は次である。

```text
visit_counts: shape (16,), dtype uint32
policy:       shape (16,), dtype float32
```

`policy` は訪問回数を合計1へ正規化した値である。非合法手の要素は0とする。

`temperature == 0.0` では最大訪問回数の行動を選ぶ。同率時は `seed` で決まる疑似乱数により選ぶ。`temperature > 0.0` では訪問回数へ温度を適用してサンプリングする。

## 7. 外部推論バッチ API

Python のニューラルネットを使う自己対戦と Arena は、共通の `InferenceBatch` を利用する。

### 7.1 `InferenceBatch`

```python
class InferenceBatch:
    @property
    def id(self) -> int: ...

    @property
    def observations(self) -> numpy.ndarray: ...

    @property
    def action_masks(self) -> numpy.ndarray: ...

    @property
    def model_slots(self) -> numpy.ndarray: ...
```

```text
observations: shape (N, 10, 4, 4), dtype float32
action_masks: shape (N, 16), dtype bool
model_slots:  shape (N,), dtype uint8
```

これらは C-contiguous な読み取り専用配列として返す。Python 側は推論入力として読み取り、内容を書き換えない。

`model_slots` は Python 側がどのモデルへ行を渡すかを示す。自己対戦では通常全て0、Arena では対戦エージェントに応じて0または1となる。

初期版では1セッションにつき未応答バッチは1個だけ許可する。`submit_inference()` 前に次のバッチを要求すると `ProtocolError` になる。

### 7.2 推論結果

Python 側は次を返す。

```text
policy_logits: shape (N, 16), dtype float32 または float64
values:        shape (N,), dtype float32 または float64
```

規約は次である。

- `policy_logits` は確率ではなく未正規化ロジット
- Rust 側が合法手マスクを適用して softmax を計算する
- 非合法手のロジット値は無視する
- `values[i]` は対応状態の行動主体視点
- `values` は `[-1.0, 1.0]` の有限値
- NaN、無限大、形不一致、範囲外の値は `InvalidInferenceError`
- `submit_inference()` は入力配列を呼び出し中に読み取り、呼び出し後に参照を保持しない

## 8. Self-play API

### 8.1 `SelfPlayConfig`

```python
@dataclasses.dataclass(frozen=True, slots=True)
class SelfPlayConfig:
    games: int
    concurrent_games: int = 32
    mcts: MctsConfig = MctsConfig()
    temperature: float = 1.0
    temperature_until_ply: int = 12
    dirichlet_alpha: float = 0.3
    root_noise_fraction: float = 0.25
    seed: int = 0
    model_version: int = 0
    max_buffered_samples: int = 65536
```

`concurrent_games` は同時に進行状態を保持するゲーム数であり、必ずしも OS スレッド数を意味しない。

設定制約は次とする。

- `games >= 1`
- `1 <= concurrent_games <= games`
- `temperature >= 0.0`
- `0 <= temperature_until_ply <= 32`
- `dirichlet_alpha > 0.0`
- `0.0 <= root_noise_fraction <= 1.0`
- `model_version` は符号なし64ビット整数の範囲
- `max_buffered_samples >= 32 * concurrent_games`

行動選択温度は次とする。

```text
ply < temperature_until_ply なら temperature
それ以降は 0.0
```

自己対戦では各手のルート prior に Dirichlet noise を混ぜる。Arena では混ぜない。

`model_version` はセッション全体で固定する。外部推論を使う場合、呼び出し側はそのセッション中の全要求を同じ重みのモデルで評価する。モデルを更新する場合は現在のセッションを完了させ、新しい `model_version` で別セッションを作成する。初期版ではゲーム途中のモデル差し替えを扱わない。

### 8.2 組み込み評価器での一括生成

```python
def selfplay_to_dataset(
    output_path: os.PathLike[str] | str,
    config: SelfPlayConfig,
    evaluator: UniformEvaluator | RolloutEvaluator,
    *,
    shard_samples: int = 100_000,
) -> "SelfPlaySummary": ...
```

MCTS、対局進行、並列化、サンプル書き込みを Rust 内で完結させる。関数実行中は、Python の GIL を保持しない。

### 8.3 外部ニューラルネット用 `SelfPlaySession`

```python
class SelfPlayProgress:
    games_started: int
    games_completed: int
    active_games: int
    buffered_samples: int
    waiting_for_inference: int
    has_outstanding_batch: bool


class SelfPlaySession:
    def __init__(self, config: SelfPlayConfig) -> None: ...

    @property
    def is_finished(self) -> bool: ...

    @property
    def progress(self) -> "SelfPlayProgress": ...

    def next_inference_batch(
        self,
        max_batch_size: int,
    ) -> InferenceBatch | None: ...

    def submit_inference(
        self,
        batch_id: int,
        policy_logits: numpy.ndarray,
        values: numpy.ndarray,
    ) -> None: ...

    def drain_samples(
        self,
        max_samples: int | None = None,
    ) -> "SampleBatch | None": ...

    def finish(self) -> "SelfPlaySummary": ...
```

`next_inference_batch()` は Rust 内の複数ゲームと探索を、外部評価が必要になるまで進める。推論要求を返せない場合は `None` を返す。`None` の理由は、全ゲーム完了、または完了サンプルのバックプレッシャーである。呼び出し側は `is_finished` と `progress.buffered_samples` を確認し、未完了なら `drain_samples()` 後に再度呼び出す。

`max_buffered_samples` に達した場合、セッションは `drain_samples()` が呼ばれるまで新しいゲームを進めない。これにより無制限なメモリ増加を防ぐ。

`finish()` はセッション完了後だけ呼べる。未完了の場合は `ProtocolError` を送出する。

### 8.4 標準ループ

```python
import numpy as np
import quartors

session = quartors.SelfPlaySession(
    quartors.SelfPlayConfig(
        games=10_000,
        concurrent_games=64,
        mcts=quartors.MctsConfig(simulations=800),
        seed=42,
        model_version=7,
    )
)

writer = quartors.DatasetWriter.create(
    "data/selfplay-0007",
    metadata={"model_version": 7},
)

with writer:
    while True:
        samples = session.drain_samples(max_samples=8192)
        if samples is not None:
            writer.append(samples)

        if session.is_finished:
            break

        request = session.next_inference_batch(max_batch_size=256)
        if request is None:
            # バックプレッシャーで推論要求がない。次の反復で sample を drain する。
            continue

        logits, values = model_inference(
            request.observations,
            request.action_masks,
        )
        session.submit_inference(request.id, logits, values)

    remaining = session.drain_samples()
    if remaining is not None:
        writer.append(remaining)

summary = session.finish()
```

Python モデルの実体と学習ループは `quartors` の責務外である。

### 8.5 `SelfPlaySummary`

```python
class SelfPlaySummary:
    games_completed: int
    samples_generated: int
    p0_wins: int
    p1_wins: int
    draws: int
    average_plies: float
```

## 9. Arena API

Arena はエージェントの強さを対局で比較する。学習データ生成とは分離する。

### 9.1 `AgentSpec`

```python
class AgentSpec:
    @classmethod
    def random(cls) -> "AgentSpec": ...

    @classmethod
    def rollout_mcts(
        cls,
        mcts: MctsConfig,
        *,
        rollouts_per_leaf: int = 1,
    ) -> "AgentSpec": ...

    @classmethod
    def external_mcts(
        cls,
        model_slot: int,
        mcts: MctsConfig,
    ) -> "AgentSpec": ...
```

`model_slot` は `0..255` の整数である。初期版の標準用途は0と1である。

### 9.2 `ArenaConfig`

```python
@dataclasses.dataclass(frozen=True, slots=True)
class ArenaConfig:
    games: int
    concurrent_games: int = 32
    seed: int = 0
    paired_roles: bool = True
```

`games >= 1`、`1 <= concurrent_games <= games` とする。`paired_roles=True` の場合、ゲーム数は偶数でなければならない。同じ対局ペアで、Agent A と Agent B の役割を交換する。

役割は次を区別する。

- `P0`: 最初に駒を選ぶ側
- `P1`: 最初に駒を置く側

Arena ではルートノイズを使わず、行動選択温度は0とする。

### 9.3 組み込みエージェントの Arena

```python
def run_arena(
    config: ArenaConfig,
    agent_a: AgentSpec,
    agent_b: AgentSpec,
) -> "ArenaResult": ...
```

両エージェントが `random` または `rollout_mcts` の場合、全処理を Rust 内で完結させる。どちらかが `external_mcts` の場合は `ArenaSession` を使う。

### 9.4 `ArenaSession`

```python
class ArenaSession:
    def __init__(
        self,
        config: ArenaConfig,
        agent_a: AgentSpec,
        agent_b: AgentSpec,
    ) -> None: ...

    @property
    def is_finished(self) -> bool: ...

    def next_inference_batch(
        self,
        max_batch_size: int,
    ) -> InferenceBatch | None: ...

    def submit_inference(
        self,
        batch_id: int,
        policy_logits: numpy.ndarray,
        values: numpy.ndarray,
    ) -> None: ...

    def finish(self) -> "ArenaResult": ...
```

Python 側は `InferenceBatch.model_slots` でモデルを振り分ける。

### 9.5 `ArenaResult`

```python
class ArenaResult:
    games: int
    agent_a_wins: int
    agent_b_wins: int
    draws: int
    agent_a_as_p0_wins: int
    agent_a_as_p1_wins: int
    agent_b_as_p0_wins: int
    agent_b_as_p1_wins: int
    average_plies: float
```

初期版では Elo、Glicko、統計的な昇格判定を公開 API に含めない。別リポジトリが結果から計算する。

## 10. Data API

### 10.1 学習サンプルの意味

1サンプルは、MCTS を実行した非終局状態に対応する。

- 状態
- 合法手マスク
- ルート訪問回数16個
- 最終結果から計算した value target
- 行動主体
- フェーズ
- ply
- game ID
- model version

方策ターゲットの正本は浮動小数点確率ではなく、MCTS の訪問回数とする。

### 10.2 `SampleBatch`

```python
class SampleBatch:
    def __len__(self) -> int: ...

    @property
    def observations(self) -> numpy.ndarray: ...

    @property
    def action_masks(self) -> numpy.ndarray: ...

    @property
    def visit_counts(self) -> numpy.ndarray: ...

    @property
    def value_targets(self) -> numpy.ndarray: ...

    @property
    def actors(self) -> numpy.ndarray: ...

    @property
    def phases(self) -> numpy.ndarray: ...

    @property
    def plies(self) -> numpy.ndarray: ...

    @property
    def game_ids(self) -> numpy.ndarray: ...

    @property
    def model_versions(self) -> numpy.ndarray: ...

    def policy_targets(
        self,
        temperature: float = 1.0,
    ) -> numpy.ndarray: ...
```

配列仕様は次とする。

| 名前 | shape | dtype |
|---|---|---|
| `observations` | `(N, 10, 4, 4)` | `float32` |
| `action_masks` | `(N, 16)` | `bool` |
| `visit_counts` | `(N, 16)` | `uint32` |
| `value_targets` | `(N,)` | `float32` |
| `actors` | `(N,)` | `uint8` |
| `phases` | `(N,)` | `uint8` |
| `plies` | `(N,)` | `uint8` |
| `game_ids` | `(N,)` | `uint64` |
| `model_versions` | `(N,)` | `uint64` |

`value_targets[i]` はサンプル状態の行動主体視点である。

`SampleBatch` は不変オブジェクトとし、公開配列は C-contiguous な読み取り専用配列とする。学習器が書き換え可能な配列を必要とする場合は明示的にコピーする。

`policy_targets(temperature)` は訪問回数へ温度を適用して行ごとに正規化する。`temperature > 0.0` とする。決定的な最大訪問手が必要な場合は `visit_counts` から強化学習側で作る。

### 10.3 `DatasetWriter`

```python
class DatasetWriter:
    @classmethod
    def create(
        cls,
        path: os.PathLike[str] | str,
        *,
        metadata: collections.abc.Mapping[str, object] | None = None,
        shard_samples: int = 100_000,
    ) -> "DatasetWriter": ...

    def append(self, batch: SampleBatch) -> None: ...

    def close(self) -> None: ...
```

`metadata` の値は JSON として直列化可能でなければならない。

コンテキストマネージャーを実装する。正常終了時に manifest を確定し、異常終了時は未完成データセットとして印を残す。

既存パスへの上書きは行わない。追記再開は初期版の対象外とする。

### 10.4 `Dataset`

```python
class Dataset:
    @classmethod
    def open(
        cls,
        path: os.PathLike[str] | str,
    ) -> "Dataset": ...

    def __len__(self) -> int: ...

    @property
    def metadata(self) -> collections.abc.Mapping[str, object]: ...

    def iter_batches(
        self,
        batch_size: int,
    ) -> collections.abc.Iterator[SampleBatch]: ...

    def validate(self, *, deep: bool = False) -> None: ...
```

初期版の `iter_batches()` は保存順の決定的な逐次読み出しだけを提供する。シャッフル、優先度付きサンプリング、リプレイバッファは強化学習リポジトリの責務とする。

`deep=True` では次を検証する。

- 全シャードのチェックサム
- 状態の不変条件
- 訪問回数が非合法手に付いていないこと
- value target と最終結果の整合
- manifest の件数と実データ件数の一致

## 11. 例外

全例外は `QuartorsError` を継承する。

```python
class QuartorsError(Exception): ...
class IllegalActionError(QuartorsError): ...
class TerminalStateError(QuartorsError): ...
class InvalidConfigurationError(QuartorsError): ...
class InvalidInferenceError(QuartorsError): ...
class ProtocolError(QuartorsError): ...
class DatasetError(QuartorsError): ...
class VersionMismatchError(DatasetError): ...
class CorruptDatasetError(DatasetError): ...
```

Rust の panic を通常の入力エラーへ使わない。PyO3 の FFI guard は panic を Python の `PanicException` に変換し、unwind を FFI 境界外へ出さない。`PanicException` は `Exception` ではなく `BaseException` を継承する致命的な binding error であり、発生時はバグとして扱う。

## 12. スレッドと GIL

- `State` は不変で、複数 Python スレッドから読み取ってよい
- `Mcts`、`SelfPlaySession`、`ArenaSession` は同時呼び出し不可
- セッションのメソッドを再入可能にしない
- Rust 内で長時間動く処理は GIL を解放する
- Rust ワーカースレッドから Python コールバックを呼ばない
- `next_inference_batch()` と `submit_inference()` の協調プロトコルで Python 推論を利用する

初期版ではセッションオブジェクトを pickle できない。途中状態の保存と再開は対象外とする。

## 13. バージョンと互換性

`quartors 0.1.x` の間、次は互換性対象とする。

- 公開クラス・関数名
- 行動IDの意味
- 観測バージョン1のチャネル意味
- value の視点
- データセット形式バージョン1の読み取り

`0.x` 系で破壊的変更が必要な場合でも、意味変更を版番号なしで行わない。

Rust 各クレートの API は初期版ではワークスペース内部契約とする。crates.io への個別公開は `0.1.0` の完了条件に含めない。

## 14. Rust ワークスペース内 API

以下は実装の方向を固定するための契約であり、Python 公開 API より変更余地が大きい。

### 14.1 `quartors-core`

```rust
pub struct State { /* private fields */ }

impl State {
    pub fn initial(first_selector: Player) -> Self;
    pub fn actor(&self) -> Option<Player>;
    pub fn phase(&self) -> Option<Phase>;
    pub fn legal_actions(&self) -> LegalActions;
    pub fn apply(&self, action: Action) -> Result<Self, IllegalAction>;
    pub(crate) fn apply_unchecked(&self, action: Action) -> Self;
    pub fn outcome(&self) -> Option<Outcome>;
    pub fn observation_v1(&self, out: &mut ObservationV1)
        -> Result<(), TerminalState>;
}
```

`State` は `Clone + Copy + Eq + Hash + Send + Sync` を満たすことを目標とし、ホットパスの `legal_actions()` と `apply_unchecked()` でヒープ確保しない。

### 14.2 `quartors-search`

```rust
pub struct Evaluation {
    pub policy_logits: [f32; 16],
    pub value_for_actor: f32,
}

pub trait BatchEvaluator {
    fn evaluate_batch(
        &mut self,
        states: &[State],
        outputs: &mut [Evaluation],
    ) -> Result<(), EvaluationError>;
}
```

外部推論では trait object から Python を呼ばず、未評価葉を `InferenceRequest` として上位へ返す探索状態機械を用意する。

### 14.3 `quartors-selfplay`

- 組み込み `BatchEvaluator` を使う blocking runner
- 外部評価用の協調型 session
- 軌跡の確定と value target 付与
- game ID と seed の決定的割り当て
- サンプルバッファのバックプレッシャー

### 14.4 `quartors-arena`

- `Random`、組み込み MCTS、外部 MCTS のエージェント定義
- 役割交換を伴う対局スケジューラ
- 学習時ノイズを無効化した決定的評価
- model slot を含む外部推論要求

### 14.5 `quartors-data`

- versioned manifest
- opaque な固定版シャード形式
- writer の原子的確定
- sequential reader
- shallow/deep validation
- Python へ返す連続バッチの生成

### 14.6 `quartors-python`

`quartors-python` だけが PyO3 と NumPy バインディングへ依存する。中核5クレートから PyO3 型を参照してはならない。
