# `quartors` API 仕様

- 文書状態: Version 2
- 対象リリース: `quartors 0.2.0` とM8後のRust拡張
- 主契約: Python 公開 API
- 補助契約: Rust ワークスペース内 API

ゲーム規則とActionの意味は [`rules.md`](rules.md) に従う。

## 1. API設計方針

1. PyPI配布名、import名、リポジトリ名を `quartors` に統一する。
2. Python公開APIを利用者との主契約とする。
3. ネイティブ拡張 `quartors._native` は非公開とし、直接importさせない。
4. `State` と `Action` は不変オブジェクトとし、`State.apply()` は新しい状態を返す。
5. 方策はplace/giveの2軸を持つ `(17,17)` 配列とする。
6. 評価値は評価対象状態のactorから見た期待結果とする。
7. RustからPythonを探索ノード単位で呼ばない。外部推論はNumPyバッチ要求・応答方式とする。
8. PettingZoo、Gymnasium、OpenSpielの型を公開APIへ持ち込まない。
9. Python API は CPython 3.13以上を対象とし、PyPyとfree-threaded Pythonは対象外とする。

## 2. パッケージと公開シンボル

利用者は `import quartors` を使う。主要型・関数・例外・定数はトップレベルから再公開する。

```python
from quartors import (
    Action,
    AgentSpec,
    ArenaConfig,
    ArenaResult,
    ArenaSession,
    BoardSymmetry,
    Dataset,
    DatasetWriter,
    InferenceBatch,
    Mcts,
    MctsConfig,
    Outcome,
    Player,
    RolloutEvaluator,
    SampleBatch,
    SearchResult,
    SelfPlayConfig,
    SelfPlayProgress,
    SelfPlaySession,
    SelfPlaySummary,
    State,
    UniformEvaluator,
    encode_states,
    run_arena,
    selfplay_to_dataset,
    transform_action,
)
```

`Phase` はversion 2の公開APIに含めない。

## 3. 共通定数と版

```python
quartors.ACTION_AXIS_SIZE == 17
quartors.ACTION_NONE_INDEX == 16
quartors.ACTION_SHAPE == (17, 17)
quartors.ACTION_SIZE == 289
quartors.BOARD_SIZE == 4
quartors.MAX_PLIES == 17
quartors.OBSERVATION_SHAPE == (26, 4, 4)
quartors.OBSERVATION_VERSION == 2
quartors.ACTION_ENCODING_VERSION == 2
quartors.STATE_ENCODING_VERSION == 2
quartors.DATASET_FORMAT_VERSION == 2
```

形が同じでも意味が変わる変更では対応する版番号を上げる。version 1のモデル、方策target、datasetはversion 2へ変換できないため拒否し、v1読取APIは提供しない。

```python
@dataclasses.dataclass(frozen=True, slots=True)
class BuildInfo:
    package_version: str
    target_arch: str
    target_os: str


def build_info() -> BuildInfo: ...
```

`package_version` は `quartors.__version__ == "0.2.0"` と一致する。targetはRust compile targetから取得する。

## 4. 共通値型

### 4.1 `Player`

```python
class Player(enum.IntEnum):
    P0 = 0
    P1 = 1
```

### 4.2 `Outcome`

```python
class Outcome(enum.IntEnum):
    DRAW = 0
    P0_WIN = 1
    P1_WIN = 2

    def value_for(self, player: Player) -> float: ...
```

### 4.3 `BoardSymmetry`

```python
class BoardSymmetry(enum.IntEnum):
    IDENTITY = 0
    ROTATE_90 = 1
    ROTATE_180 = 2
    ROTATE_270 = 3
    FLIP_HORIZONTAL = 4
    FLIP_VERTICAL = 5
    FLIP_MAIN_DIAGONAL = 6
    FLIP_ANTI_DIAGONAL = 7
```

### 4.4 `Action`

```python
class Action:
    @classmethod
    def give_only(cls, piece: int) -> "Action": ...

    @classmethod
    def place_only(cls, position: int) -> "Action": ...

    @classmethod
    def place_and_give(cls, position: int, give_piece: int) -> "Action": ...

    @classmethod
    def from_index(cls, index: int) -> "Action": ...

    @property
    def kind(self) -> typing.Literal["give_only", "place_only", "place_and_give"]: ...

    @property
    def position(self) -> int | None: ...

    @property
    def give_piece(self) -> int | None: ...

    @property
    def index(self) -> int: ...
```

- piece、position、give_pieceは `0..15` でなければ `ValueError` とする。
- `from_index()` は `0..288` 以外とindex 288を `ValueError` とする。
- `GiveOnly` の `position` は `None`、`PlaceOnly` の `give_piece` は `None` である。
- Actionは値で比較・hashでき、fieldを変更できない。
- index規約は [`rules.md`](rules.md) 4章の `place * 17 + give` とする。

## 5. Core API

### 5.1 `State`

```python
class State:
    @classmethod
    def initial(cls, first_selector: Player = Player.P0) -> "State": ...

    @property
    def actor(self) -> Player | None: ...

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
    def is_terminal(self) -> bool: ...

    @property
    def outcome(self) -> Outcome | None: ...

    @property
    def returns(self) -> tuple[float, float]: ...

    def legal_actions(self) -> tuple[Action, ...]: ...

    def action_mask(self) -> numpy.ndarray: ...

    def apply(self, action: Action) -> "State": ...

    def apply_many(self, actions: collections.abc.Iterable[Action]) -> "State": ...

    def observation(self) -> numpy.ndarray: ...

    def transform(self, symmetry: BoardSymmetry) -> "State": ...

    def render(self) -> str: ...
```

`board` は長さ16の行優先tupleで、駒ID `0..15` または空きを表す `-1` を返す。`selected_piece is None` の非終局状態は初期状態だけである。終局状態では `actor is None` とする。

`action_mask()` はshape `(17,17)`、dtype `numpy.bool_`、C-contiguousのPython所有配列を返す。返却配列の変更はStateへ影響しない。`legal_mask_bits` は公開しない。

`apply()` はActionだけを受け取る。別の型は `TypeError`、現在の状態で非合法なActionと終局後の適用は `IllegalActionError` とする。非合法Actionを別の合法Actionへ置換しない。

`observation()` は非終局状態についてshape `(26,4,4)`、dtype `numpy.float32`、C-contiguous、値域 `{0.0,1.0}` のPython所有配列を返す。

| plane | 内容 |
|---:|---|
| 0 | 占有マス |
| 1–4 | 盤上駒の属性bit 0–3 |
| 5–8 | 配置待ち駒の属性bit 0–3を全面複製 |
| 9 | 配置待ち駒が存在すれば全面1 |
| 10–25 | 駒ID 0–15が残り駒なら対応planeを全面1 |

終局状態の `observation()` は `TerminalStateError` とする。

```python
def transform_action(action: Action, symmetry: BoardSymmetry) -> Action: ...
```

place軸だけを変換する。Phase引数はない。

### 5.2 バッチ符号化

```python
def encode_states(
    states: collections.abc.Sequence[State],
) -> tuple[numpy.ndarray, numpy.ndarray]: ...
```

```text
observations: shape (N, 26, 4, 4), dtype float32
action_masks: shape (N, 17, 17), dtype bool
```

空入力は対応する0行配列を返す。終局状態を含む場合は `TerminalStateError` とし、部分結果を返さない。

## 6. Search API

全評価値は評価対象状態のactor視点である。version 2では全ての非終局Action後にactorが交代するため、親子間のbackupは全非終局辺で符号を反転する。実装は規則を固定値として仮定せず、親子actor比較を維持する。終局子状態は外部評価へ送らない。

```python
@dataclasses.dataclass(frozen=True, slots=True)
class MctsConfig:
    simulations: int = 800
    c_puct: float = 1.5
    max_nodes: int | None = None
```

`simulations >= 1`、`c_puct > 0` とする。最大分岐240を格納できない `max_nodes` は、必要になった時点で明示的な探索エラーとする。既定の探索値はversion 1から変更しない。

```python
class UniformEvaluator: ...

class RolloutEvaluator:
    def __init__(self, rollouts_per_leaf: int = 1, rollout_limit: int = 17) -> None: ...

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

    def select_action(self, *, temperature: float = 0.0, seed: int) -> Action: ...
```

`visit_counts` はshape `(17,17)`、dtype `uint32`、`policy` はshape `(17,17)`、dtype `float32` である。どちらもC-contiguousなPython所有配列とし、非合法要素と `(16,16)` は0にする。

## 7. 外部推論バッチ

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
observations: shape (N, 26, 4, 4), dtype float32
action_masks: shape (N, 17, 17), dtype bool
model_slots:  shape (N,), dtype uint8
```

公開配列はC-contiguousかつ読み取り専用である。1セッションにつき未応答batchは1個だけ許可する。

Python側の応答は次とする。

```text
policy_logits: shape (N, 17, 17), dtype float32 または float64
values:        shape (N,), dtype float32 または float64
```

平坦な `(N,289)` は受理しない。Rust側が合法手maskを適用してsoftmaxを計算する。NaN、infinity、shape不一致、`values` の `[-1,1]` 範囲外は `InvalidInferenceError`、batch ID・件数の不一致、二重submit、未知batchは `ProtocolError` とする。これらの入力・protocol errorでは未応答batchを消費せず、同じrequestへ修正した応答を再送できる。評価値を受理した後の探索継続や状態遷移が失敗し、同じsessionを安全に再開できない場合だけFAILEDへ遷移する。FAILED後は診断以外の操作を拒否する。入力配列への参照は呼出後に保持しない。

## 8. Self-play API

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

- `games >= 1`、`1 <= concurrent_games <= games`
- `temperature >= 0.0`
- `0 <= temperature_until_ply <= 17`
- `dirichlet_alpha > 0.0`
- `0.0 <= root_noise_fraction <= 1.0`
- `max_buffered_samples >= 17 * concurrent_games`

温度既定値と切替値12は変更せず、version 2の複合plyへ適用する。active game 1局あたり最大17sampleを予約する。

```python
def selfplay_to_dataset(
    output_path: os.PathLike[str] | str,
    config: SelfPlayConfig,
    evaluator: UniformEvaluator | RolloutEvaluator,
    *,
    shard_samples: int = 100_000,
) -> "SelfPlaySummary": ...
```

blocking処理中はGILを解放する。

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
    def progress(self) -> SelfPlayProgress: ...
    def next_inference_batch(self, max_batch_size: int) -> InferenceBatch | None: ...
    def submit_inference(
        self,
        batch_id: int,
        policy_logits: numpy.ndarray,
        values: numpy.ndarray,
    ) -> None: ...
    def drain_samples(self, max_samples: int | None = None) -> "SampleBatch | None": ...
    def finish(self) -> "SelfPlaySummary": ...
```

`model_version` はセッション中固定する。terminal stateは推論batchへ入れない。`finish()` は完了後だけ許可する。

## 9. Arena API

`AgentSpec`、`ArenaConfig`、`run_arena()`、`ArenaSession`、`ArenaResult` の公開名と設定値はversion 1から維持する。内部Actionと推論shapeだけをversion 2へ移行する。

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
    def external_mcts(cls, model_slot: int, mcts: MctsConfig) -> "AgentSpec": ...

@dataclasses.dataclass(frozen=True, slots=True)
class ArenaConfig:
    games: int
    concurrent_games: int = 32
    seed: int = 0
    paired_roles: bool = True
```

Arenaはroot noiseを使わず、温度0でActionを選ぶ。paired rolesではP0/P1を交換し、model slotとseedの既存規約を維持する。

## 10. Data API

1sampleはMCTSを実行した非終局Stateに対応し、StateV2、289個のvisit count、final outcome、game ID、model versionを正本とする。phaseは保存・公開しない。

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
    def plies(self) -> numpy.ndarray: ...
    @property
    def game_ids(self) -> numpy.ndarray: ...
    @property
    def model_versions(self) -> numpy.ndarray: ...
    def policy_targets(self, temperature: float = 1.0) -> numpy.ndarray: ...
```

| 名前 | shape | dtype |
|---|---|---|
| `observations` | `(N,26,4,4)` | `float32` |
| `action_masks` | `(N,17,17)` | `bool` |
| `visit_counts` | `(N,17,17)` | `uint32` |
| `policy_targets` | `(N,17,17)` | `float32` |
| `value_targets` | `(N,)` | `float32` |
| `actors` | `(N,)` | `uint8` |
| `plies` | `(N,)` | `uint8` |
| `game_ids` | `(N,)` | `uint64` |
| `model_versions` | `(N,)` | `uint64` |

全公開配列はC-contiguousかつ読み取り専用である。`phases` propertyは存在しない。

`DatasetWriter` と `Dataset` の公開操作はversion 1から維持する。writerは既存pathを上書きせず、一時ファイルとatomic renameで完成datasetだけを公開する。readerはformat/action/observation/stateの版をopen時に照合し、v1と未知版を `VersionMismatchError` で拒否する。deep validationはchecksum、state不変条件、非合法visit、outcome/value、件数、reserved byteを検証する。

## 11. 例外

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

Rust panicを入力検証へ使わない。Python例外には不正値とexpected/actual shapeまたはversionを含める。

## 12. スレッド、GIL、所有権

- `State` と `Action` は共有読み取り可能である。
- `Mcts`、`SelfPlaySession`、`ArenaSession` は同時呼出し不可である。
- 長時間のRust探索、self-play、Arena、dataset検証、session advanceではGILを解放する。
- Rust workerからPython callbackを呼ばない。
- GIL保持中にRustのmutex、条件変数、worker完了を待たない。
- Rust内部StateメモリをNumPy viewとして貸し出さない。

## 13. 互換性

`quartors 0.2.x` では、次をversion 2契約として維持する。

- `Action` の3 variantと17×17 index規約
- 26-plane observationの意味
- actor視点value
- StateV2とdataset format v2
- Python公開名、shape、dtype、例外分類

`quartors 0.1.x` の16行動、Phase、ObservationV1、StateV1、dataset v1との互換読取・自動変換は提供しない。利用者はversion 2モデルとdatasetを新規生成する。

## 14. Rustワークスペース内API

### 14.1 `quartors-core`

```rust
pub enum Action {
    GiveOnly(Piece),
    PlaceOnly(Position),
    PlaceAndGive { position: Position, give_piece: Piece },
}

pub struct LegalActions([u64; 5]);
pub type ObservationV2 = [f32; 416];

impl State {
    pub fn initial(first_selector: Player) -> Self;
    pub fn actor(&self) -> Option<Player>;
    pub fn legal_actions(&self) -> LegalActions;
    pub fn apply(&self, action: Action) -> Result<Self, IllegalAction>;
    pub(crate) fn apply_unchecked(&self, action: Action) -> Self;
    pub fn outcome(&self) -> Option<Outcome>;
    pub fn observation_v2(
        &self,
        out: &mut ObservationV2,
    ) -> Result<(), TerminalState>;
}
```

`State: Clone + Copy + Eq + Hash + Send + Sync`、size 32 byte以下、core hot pathのheap allocationなしを維持する。

### 14.2 `quartors-solver`

`quartors-solver`はPythonへ再公開しないRust専用の補助契約である。

```rust
pub const BOARD_AUTOMORPHISM_COUNT: usize = 32;

pub struct BoardAutomorphism(/* private */);

impl BoardAutomorphism {
    pub const ALL: [Self; BOARD_AUTOMORPHISM_COUNT];
    pub const IDENTITY: Self;
    pub fn transform_position(self, position: Position) -> Position;
    pub fn inverse(self) -> Self;
    pub fn compose(self, rhs: Self) -> Self;
}

pub struct CanonicalPositionKey(/* private */);

impl TryFrom<&State> for CanonicalPositionKey {
    type Error = CanonicalPositionError;
}

#[non_exhaustive]
pub enum CanonicalPositionError {
    InitialState,
    TerminalState,
}

pub struct RepresentativeState(/* private */);

impl RepresentativeState {
    pub const fn key(&self) -> CanonicalPositionKey;
    pub const fn state(&self) -> State;
}

pub struct RepresentativeLayer(/* private */);

impl RepresentativeLayer {
    pub const fn placement_count(&self) -> u8;
    pub const fn len(&self) -> usize;
    pub const fn is_empty(&self) -> bool;
    pub fn representatives(&self) -> &[RepresentativeState];
}

pub struct RepresentativeLayers(/* private */);

impl RepresentativeLayers {
    pub fn through(
        max_placements: u8,
    ) -> Result<Self, RepresentativeEnumerationError>;
}

impl Iterator for RepresentativeLayers {
    type Item = Result<RepresentativeLayer, RepresentativeEnumerationError>;
}

#[non_exhaustive]
pub enum RepresentativeEnumerationError {
    MaximumPlacementsOutOfRange { requested: u8, maximum: u8 },
    UnexpectedIllegalAction(IllegalAction),
    CanonicalPosition(CanonicalPositionError),
}
```

`CanonicalPositionKey`は盤面と配置待ち駒を盤面32×駒384の作用で正規化する。actorのP0/P1名はキーへ含めない。初期状態と終局状態は別の`CanonicalPositionError` variantで拒否する。キーの整数表現やbytesは公開せず、永続互換性を持たせない。

`RepresentativeLayers::through(max_placements)`は`0..=15`を受理し、`0+1`から指定配置数までを一層ずつ返す。各層はキー順で、各要素がキーと合法遷移で到達した証人`State`を提供する。代表数と性能の保証範囲は`0..=4`とする。

### 14.3 `quartors-search`

```rust
pub struct Evaluation {
    pub policy_logits: [f32; 289],
    pub value_for_actor: f32,
}
```

`BatchEvaluator` と外部探索状態機械はPythonを参照しない。

### 14.4 crate境界

`quartors-core`、`solver`、`search`、`selfplay`、`arena`、`data` にPyO3、NumPy、Python例外を導入しない。`quartors-python` だけがそれらを変換する。`quartors-python`は`quartors-solver`へ依存せず、solver APIをPythonへ公開しない。
