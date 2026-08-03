# `quartors` アーキテクチャ初期仕様

- 文書状態: Draft 0.1
- 対象リリース: `quartors 0.1.0`

## 1. 目的

`quartors` は Quarto のゲーム処理を Rust で実装し、Python パッケージとして配布する。強化学習リポジトリは `quartors` を通常の Python 依存として利用する。

```text
quartors repository
    Rust: game / search / self-play / arena / data
    PyO3: Python bindings
    Python package: quartors
              │
              │ pip install / import
              ▼
separate RL repository
    neural network
    learner
    replay buffer
    experiment management
    optional framework adapters
```

Python パッケージが主成果物である。ただし、ゲーム規則、探索、自己対戦、Arena、データ処理は Python から独立した Rust クレートとして成立させる。

## 2. 設計上の決定

初期版では次を固定する。

1. リポジトリ、PyPI 配布、import 名は `quartors`
2. 中核実装は Rust
3. Python 連携は PyO3
4. 必須の中核クレートは `core / search / selfplay / arena / data`
5. PyO3 バインディングの完成を `0.1.0` の完了条件に含める
6. PettingZoo、Gymnasium、OpenSpiel は依存関係へ入れない
7. 強化学習モデルと学習器は別リポジトリに置く
8. Rust から Python へのノード単位コールバックを禁止する
9. 外部ニューラルネット推論はバッチ要求・応答プロトコルで接続する
10. Python 公開 API を第一の互換性契約とする

## 3. リポジトリ構成

```text
quartors/
├── Cargo.toml
├── Cargo.lock
├── pyproject.toml
├── README.md
├── LICENSE
│
├── crates/
│   ├── quartors-core/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── encoding.rs
│   │       ├── error.rs
│   │       ├── observation.rs
│   │       ├── property_tests.rs
│   │       ├── rules.rs
│   │       ├── state.rs
│   │       ├── symmetry.rs
│   │       └── types.rs
│   │
│   ├── quartors-search/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── config.rs
│   │       ├── evaluation.rs
│   │       ├── inference.rs
│   │       ├── machine.rs
│   │       ├── selection.rs
│   │       └── mcts/
│   │           ├── mod.rs
│   │           ├── node.rs
│   │           └── tree.rs
│   │
│   ├── quartors-data/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── format_v1.rs
│   │       ├── sample.rs
│   │       └── storage/
│   │           ├── mod.rs
│   │           ├── batch.rs
│   │           ├── reader.rs
│   │           └── writer.rs
│   │
│   ├── quartors-selfplay/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── config.rs
│   │       ├── error.rs
│   │       ├── runner.rs
│   │       ├── scheduler.rs
│   │       ├── session.rs
│   │       ├── summary.rs
│   │       └── trajectory.rs
│   │
│   └── quartors-arena/
│       ├── Cargo.toml
│       └── src/
│           ├── lib.rs
│           ├── agent.rs
│           ├── config.rs
│           ├── error.rs
│           ├── result.rs
│           ├── runner.rs
│           ├── scheduler.rs
│           └── session.rs
│
├── bindings/
│   └── quartors-python/
│       ├── Cargo.toml
│       └── src/
│           ├── lib.rs
│           ├── arena.rs
│           ├── core.rs
│           ├── data.rs
│           ├── error.rs
│           ├── inference.rs
│           ├── prelude.rs
│           ├── search.rs
│           └── selfplay.rs
│
├── python/
│   └── quartors/
│       ├── __init__.py
│       ├── _common.py
│       ├── core.py
│       ├── search.py
│       ├── inference.py
│       ├── selfplay.py
│       ├── arena.py
│       ├── data.py
│       ├── _native.pyi
│       └── py.typed
│
├── AGENTS.md
│
├── spec/
│   └── initial/
│       ├── README.md
│       ├── rules.md
│       ├── api.md
│       ├── architecture.md
│       └── roadmap.md
│
├── tests/
│   └── python/
│       ├── test_core.py
│       ├── test_search.py
│       ├── test_selfplay.py
│       ├── test_arena.py
│       ├── test_data.py
│       └── test_consumer_smoke.py
│
├── benches/
└── .github/workflows/
```

`quartors-cli` は初期必須クレートにしない。必要な手動検証は Rust examples、benchmarks、Python スクリプトで行い、CLI は実需が発生した時点で追加する。

## 4. 依存グラフ

依存方向は次で固定する。

```text
quartors-search   ──► quartors-core
quartors-data     ──► quartors-core
quartors-selfplay ──► quartors-core
quartors-selfplay ──► quartors-search
quartors-selfplay ──► quartors-data
quartors-arena    ──► quartors-core
quartors-arena    ──► quartors-search

quartors-python   ──► quartors-core
quartors-python   ──► quartors-search
quartors-python   ──► quartors-selfplay
quartors-python   ──► quartors-arena
quartors-python   ──► quartors-data
```

矢印の始点が依存する crate、終点が依存先である。禁止する依存は次である。

```text
quartors-core     ─X→ search / selfplay / arena / data / PyO3
quartors-search   ─X→ selfplay / arena / PyO3
quartors-data     ─X→ selfplay / arena / PyO3
quartors-selfplay ─X→ arena / PyO3
quartors-arena    ─X→ selfplay / data / PyO3
```

`quartors-python` は依存グラフの末端に置く。PyO3、Python 例外、NumPy 配列、GIL の概念は中核5クレートへ漏らさない。

## 5. `quartors-core`

### 5.1 責務

- Quarto の状態表現
- 駒、位置、プレイヤー、フェーズ、行動の型
- 合法手判定
- 状態遷移
- 勝利・引き分け判定
- 観測符号化
- 盤面対称変換
- 状態不変条件の検証

含めないものは次である。

- MCTS
- 報酬整形
- 自己対戦の温度やノイズ
- ファイル I/O
- Python 型
- 強化学習フレームワーク固有の観測空間

### 5.2 状態表現

概念上の状態は次である。

```rust
pub struct State {
    board: [u8; 16],
    remaining_mask: u16,
    selected_piece: Option<Piece>,
    actor: Player,
    phase: Phase,
    ply: u8,
    outcome: Option<Outcome>,
}
```

実際のフィールド配置は性能測定後に変更してよい。公開型のフィールドは全て非公開とする。

目標とする性質は次である。

- `State: Clone + Copy + Eq + Hash + Send + Sync`
- サイズ32バイト以下を目標とする
- `legal_actions()` でヒープ確保しない
- `apply_unchecked()` でヒープ確保しない
- 状態複製は単純コピーで済む
- 不正状態を safe public API から作れない

盤面の空きは内部 sentinel 値で表してよい。Python API へは `-1` として変換する。

### 5.3 行動型

Rust 内部では生の `u8` を直接扱わず、範囲を保証する newtype を使う。

```rust
#[repr(transparent)]
pub struct Action(u8);
```

`Action` は `0..15` だけを保持できる。SELECT と PLACE の意味分けは `State.phase()` が担う。

合法手集合は `u16` マスクを内包する値型とする。

```rust
pub struct LegalActions(u16);
```

反復子はビット走査で生成し、`Vec<Action>` を必須にしない。

### 5.4 状態遷移

公開経路は検証付きとする。

```rust
pub fn apply(&self, action: Action) -> Result<State, IllegalAction>;
```

探索内部には検証済み専用の経路を用意する。

```rust
pub(crate) fn apply_unchecked(&self, action: Action) -> State;
```

`unsafe` は不要である。`unchecked` は合法性再検査を省くという意味に限定する。

### 5.5 観測

`ObservationV1` は固定長 `[f32; 160]` または同等の固定配列として表す。チャネルの意味は [`api.md`](api.md) に従う。

観測符号化は状態からの純粋関数とし、NumPy を参照しない。

```rust
pub fn encode_observation_v1(
    state: &State,
    out: &mut ObservationV1,
) -> Result<(), TerminalState>;
```

バッチ変換は `quartors-python` で状態配列を走査して連続 NumPy バッファへ書き込む。将来必要になれば core 側にバッチ専用関数を追加する。

### 5.6 対称性

盤面の8対称変換を core で実装する。状態、PLACE 行動、観測、訪問回数を同じ変換規則で扱えるようにする。

駒属性の置換・反転は状態空間削減に有効だが、行動ヘッドの駒ID対応も変えるため初期版では実装しない。

## 6. `quartors-search`

### 6.1 責務

- PUCT MCTS
- 探索木とノード管理
- 組み込み評価器
- 外部評価を待つ探索状態機械
- ルート訪問回数、方策、値の生成
- 乱数源を明示した行動選択

含めないものは次である。

- 複数ゲームの進行
- 学習サンプルの終局値付与
- 対局の役割交換
- データセット書き込み
- Python コールバック

### 6.2 値の視点

評価器は非終局状態 `s` に対し、`s.actor()` から見た値を返す。

```rust
pub struct Evaluation {
    pub policy_logits: [f32; 16],
    pub value_for_actor: f32,
}
```

各ノードの統計も、そのノードの行動主体視点で保持する。

親子で行動主体が異なるときだけ値を反転する。

```rust
fn child_value_for_parent(
    child_value: f32,
    parent_actor: Player,
    child_actor: Player,
) -> f32 {
    if parent_actor == child_actor {
        child_value
    } else {
        -child_value
    }
}
```

Quarto 固有の重要なケースは次である。

```text
SELECT -> PLACE: actor changes     => negate
PLACE  -> SELECT: actor unchanged  => preserve
```

この規約は専用テストで固定する。一般的な「木を1段戻るたびに無条件で符号反転」は禁止する。

終局子状態には次の行動主体が存在しない。終局へ到達した simulation は外部評価へ送らず、`Outcome::value_for()` で、終局手を選んだ親ノードの行動主体に対する値を直接計算して backup を開始する。

### 6.3 PUCT

選択スコアは次の形を基準とする。

```text
score(a) = Q_parent(a)
         + c_puct * P(a) * sqrt(N_parent) / (1 + N(a))
```

- `P(a)` は合法手へ正規化した prior
- `Q_parent(a)` は親の行動主体視点へ変換した平均値
- 非合法手は候補にしない
- 未訪問手の `Q` は0
- tie-break はセッションに渡された乱数源で行う

細かな数値安定化は実装側で行ってよいが、同じ seed と同じ実行モードで結果を再現できるようにする。

### 6.4 木の表現

初期版はノードを連続 arena に保持する。

```rust
struct Node {
    parent: Option<NodeId>,
    action_from_parent: Option<Action>,
    actor: Player,
    prior: f32,
    visit_count: u32,
    value_sum: f32,
    first_child: NodeId,
    child_count: u8,
    flags: NodeFlags,
}
```

実際のレイアウトはベンチマークに合わせて変更できる。重要な制約は次である。

- ノードごとの `Box` を避ける
- 子集合を連続領域へ置く
- Python へ Node や NodeId を公開しない
- 初期版は transposition table を使わない
- 初期版は同じ木を複数スレッドで更新しない

### 6.5 組み込み評価器

`BatchEvaluator` を中核境界とする。

```rust
pub trait BatchEvaluator {
    fn evaluate_batch(
        &mut self,
        states: &[State],
        outputs: &mut [Evaluation],
    ) -> Result<(), EvaluationError>;
}
```

初期実装は次の2個である。

- `UniformEvaluator`
- `RolloutEvaluator`

`RolloutEvaluator` は random playout を Rust 内で完結させる。ニューラルネットライブラリへ依存しない。

### 6.6 外部評価用状態機械

Python モデルを使う場合、探索器は評価器 trait の内部から Python を呼ばない。代わりに未評価葉を上位へ返す。

```text
SearchMachine.advance()
    ├─ terminal leaf      -> backup and continue
    ├─ cached/evaluated   -> continue
    ├─ needs evaluation   -> emit LeafRequest
    └─ simulations done   -> SearchResult
```

`LeafRequest` は Rust 内部識別子と `State` を持つ。Python へは `quartors-python` が観測配列へ変換した `InferenceBatch` だけを公開する。

### 6.7 ルートノイズと温度

MCTS 自体はノイズを必須にしない。

- self-play: ルート prior に Dirichlet noise を混合
- Arena: ノイズなし
- 単体 search: 呼び出し引数で選択

温度は探索木の構築ではなく、訪問回数から実行行動を選ぶ段階へ適用する。

### 6.8 木の再利用

手を進めた後の部分木再利用は性能上有効だが、`0.1.0` の必須条件にはしない。初期版は各着手で新しい探索木を構築してよい。

再利用を追加する場合も、公開 Python API は変更せず内部最適化として行う。

## 7. `quartors-selfplay`

### 7.1 責務

- 複数自己対戦ゲームの進行
- 各着手の MCTS 実行
- ルートノイズと温度スケジュール
- 軌跡収集
- 終局結果の value target 付与
- game ID、model version、seed の付与
- 組み込み評価器による blocking runner
- 外部推論向け協調 session
- 完了サンプルのバッファリングとバックプレッシャー

### 7.2 軌跡

着手時には最終結果が不明なので、未確定サンプルを保持する。

```rust
struct PendingSample {
    state: State,
    visit_counts: [u32; 16],
    actor: Player,
    ply: u8,
    game_id: u64,
    model_version: u64,
}
```

終局後に `Outcome::value_for(actor)` で値を付ける。

```rust
struct TrainingSample {
    state: State,
    visit_counts: [u32; 16],
    value_for_actor: f32,
    game_id: u64,
    model_version: u64,
}
```

盤面観測はサンプル保存時に固定 float 配列として重複保存せず、`State` から読み出し時に生成する。これにより、データサイズを抑え、同じ raw state から別観測版を生成できる余地を残す。

### 7.3 モデル版と seed

外部推論を使う1個の SelfPlaySession は、1個の `model_version` に対応する。Python 側が実際のモデル重みを差し替えたかどうかを Rust から検証することはできないため、呼び出し側の契約としてセッション中の重みを固定する。モデル更新はセッション境界で行う。

ゲームごとの seed は、基準 seed と game ID だけから決める。

```text
game_seed = deterministic_mix(base_seed, game_id)
```

スレッド番号や実行順序を seed に含めない。これにより、ゲーム単位ではスレッド数変更の影響を受けにくくする。

完全なビット一致再現性は次の場合に保証する。

- 同じ `quartors` バージョン
- 同じ設定
- 同じ seed
- 組み込み評価器
- 単一スレッドまたは決定的スケジューラモード

外部ニューラルネット、異なる BLAS/GPU、並列実行順序を含む場合は、ゲーム単位 seed の再現を保証対象とし、浮動小数点結果のビット一致までは保証しない。

### 7.4 blocking runner

組み込み評価器を使う経路は Rust 内で完結する。

```text
Python call
   │
   ▼
selfplay_to_dataset(...)
   ├─ game workers
   ├─ MCTS
   ├─ rollout evaluator
   ├─ trajectory finalize
   └─ dataset writer
   │
   ▼
summary returned to Python
```

ゲーム単位の並列化を優先する。1本の探索木を複数スレッドで更新する方式は初期版で採用しない。

### 7.5 外部推論 session

外部推論では協調型の状態機械を採用する。Rust から Python を呼ばず、Python が明示的に要求を取得する。

```text
Python                         Rust SelfPlaySession
  │                                  │
  ├── next_inference_batch() ───────►│
  │                                  ├─ active games advance
  │                                  ├─ MCTS leaves collected
  │◄──── observations/masks ─────────┤
  │                                  │
  ├─ neural inference                │
  │                                  │
  ├── submit_inference() ───────────►│
  │                                  ├─ validate results
  │                                  ├─ expand and backup
  │                                  └─ continue scheduler
  │
  ├── drain_samples() ──────────────►│
  │◄──── completed samples ──────────┤
```

初期版の規則は次である。

- 1セッションにつき outstanding batch は1個
- Python コールバックなし
- バッチの行順で応答を対応付ける
- batch ID の一致を検証
- shape、dtype、有限値、value 範囲を検証
- Rust は submit 後に NumPy 配列への参照を保持しない
- セッションは単一 Python スレッドから駆動する

協調型を選ぶ理由は、GIL、Python 再入、Rust worker の待機、例外伝搬を単純化するためである。CPU と GPU の完全な重ね合わせは後続版で複数 outstanding batch を導入してから検討する。

### 7.6 バックプレッシャー

`max_buffered_samples` は少なくとも `32 * concurrent_games` とする。各 active game が最大32サンプルを生成する前提で容量を予約し、`buffered_samples + reserved_for_active_games` が上限を超える場合は新しいゲームを開始しない。

完了サンプルが上限へ達した場合、セッションは新規ゲームの開始を止める。Python 側が `drain_samples()` した後に再開する。active game が終局できる予約領域は確保済みなので、バックプレッシャーによって進行中ゲームを不自然に停止させない。

推論要求、探索木、完了サンプルの各キューに上限を設け、設定ミスでメモリが無制限に増えないようにする。

## 8. `quartors-arena`

### 8.1 責務

- 2エージェントの対局スケジュール
- P0/P1 役割交換
- Random、組み込み MCTS、外部 MCTS エージェント
- 外部モデル用 model slot
- 勝敗、役割別勝敗、平均手数の集計
- 自己対戦とは異なる評価用 MCTS 設定

含めないものは次である。

- 学習サンプル生成
- root Dirichlet noise
- 温度付き行動サンプリング
- Elo/Glicko の長期保存
- 候補モデル昇格ポリシー

### 8.2 公平な役割交換

`paired_roles` の場合、同じ対局ペアで A/B の役割を交換する。

```text
Pair k, game 0: A=P0, B=P1
Pair k, game 1: A=P1, B=P0
```

MCTS の tie-break seed も対局ペアから決定し、役割差と乱数差を分離しやすくする。

### 8.3 外部モデル

外部 MCTS エージェントには `model_slot` を割り当てる。`InferenceBatch` の各行は slot を持ち、Python 側が対応するモデルで推論する。

```python
for slot in np.unique(batch.model_slots):
    rows = batch.model_slots == slot
    logits[rows], values[rows] = models[int(slot)](
        batch.observations[rows]
    )
```

ArenaSession は SelfPlaySession と同じ要求・応答規約を使う。共通の内部バッチ型は `quartors-search` に置き、Python 公開型への変換は `quartors-python` が行う。

## 9. `quartors-data`

### 9.1 責務

- 学習サンプルの型
- データセット manifest
- シャード書き込み
- シャード読み出し
- 浅い検証と深い検証
- Python 向け連続 `SampleBatch` の構築

### 9.2 データセット配置

初期版はディレクトリ形式とする。

```text
selfplay-0007/
├── manifest.json
└── shards/
    ├── 000000.qds
    ├── 000001.qds
    └── 000002.qds
```

`.qds` は `quartors dataset shard` を表す内部形式である。初期版では利用者が直接解析することを契約しない。Python からは `quartors.Dataset` を使う。

### 9.3 manifest

manifest には最低限次を含める。

```json
{
  "dataset_format_version": 1,
  "engine_version": "0.1.0",
  "action_encoding_version": 1,
  "observation_version": 1,
  "state_encoding_version": 1,
  "complete": true,
  "sample_count": 250000,
  "game_count": 10000,
  "metadata": {},
  "shards": [
    {
      "path": "shards/000000.qds",
      "sample_count": 100000,
      "sha256": "..."
    }
  ]
}
```

`created_at` などの診断情報を追加してよいが、再現性を乱す値をゲーム結果の計算へ使わない。

### 9.4 シャード内容

シャードは32バイトの versioned header と、固定長112バイトの `SampleRecordV1` 列を持つ。複数バイト整数は little-endian とする。

#### ShardHeaderV1

| offset | size | 内容 |
|---:|---:|---|
| 0 | 8 | magic ASCII `QRTSQDS1` |
| 8 | 2 | dataset format version、値1 |
| 10 | 2 | state encoding version、値1 |
| 12 | 2 | action encoding version、値1 |
| 14 | 2 | reserved、0 |
| 16 | 4 | record size、値112 |
| 20 | 8 | sample count |
| 28 | 4 | header size、値32 |

#### StateV1

`SampleRecordV1` の先頭24バイトは次の状態表現とする。

| offset | size | 内容 |
|---:|---:|---|
| 0 | 16 | row-major board。駒ID `0..15`、空き `0xFF` |
| 16 | 2 | remaining piece mask |
| 18 | 1 | selected piece。なし `0xFF` |
| 19 | 1 | actor。P0=`0`、P1=`1`、終局=`0xFF` |
| 20 | 1 | phase。SELECT=`0`、PLACE=`1`、終局=`0xFF` |
| 21 | 1 | ply `0..32` |
| 22 | 1 | outcome。ongoing=`0`、draw=`1`、P0 win=`2`、P1 win=`3` |
| 23 | 1 | reserved、0 |

学習サンプルに保存する状態は必ず非終局なので、offset 19/20 は `0` または `1`、offset 22 は `0` となる。

#### SampleRecordV1

| offset | size | 内容 |
|---:|---:|---|
| 0 | 24 | `StateV1` |
| 24 | 64 | `visit_counts[16]`、各 `uint32` |
| 88 | 8 | game ID、`uint64` |
| 96 | 8 | model version、`uint64` |
| 104 | 1 | final outcome。draw=`1`、P0 win=`2`、P1 win=`3` |
| 105 | 7 | reserved、全て0 |

合法手マスク、行動主体、フェーズ、ply、value target は状態と最終結果から再計算できる。読み出し時に再計算し、深い検証で次を確認する。

- board、remaining mask、selected piece の整合
- 非終局状態であること
- 非合法手の visit count が0であること
- final outcome から actor 視点 value target を再現できること
- reserved byte が0であること

将来フィールドを追加する場合、reserved byte の意味を黙って変更せず dataset format version を上げる。`format_v1` モジュール以外から byte offset を直接参照しない。

### 9.5 書き込み

1. 一時ファイルへシャードを書き込む
2. flush と sync を行う
3. チェックサムを計算する
4. 最終ファイル名へ rename する
5. manifest を一時ファイルへ書く
6. 全シャード確定後に `complete: true` の manifest を atomic rename する

途中失敗したデータセットは完成扱いにしない。初期版では未完成データセットへの追記再開を行わない。

### 9.6 読み出し

初期版は保存順の逐次読み出しを提供する。ランダムアクセスやシャッフルは強化学習側のリプレイバッファへ任せる。

データセットを開く時点で版番号を確認する。未知の新しい版を推測して読まない。

## 10. `quartors-python`

### 10.1 位置づけ

`quartors-python` は単なるデバッグ用バインディングではない。PyPI パッケージ `quartors` を成立させる主コンポーネントである。

ただし、依存方向を守るため PyO3 固有処理はこの crate へ限定する。

### 10.2 Python 層とネイティブ層

```text
Python user
   │
   ▼
quartors public modules
   │  re-export / validation / typing
   ▼
quartors._native
   │  PyO3 conversion
   ▼
Rust crates
```

初期版では性能上問題がなければ、`#[pyclass]` をトップレベルから再公開する。Python ラッパーを置く場合も、1着手ごとに不要な二重オブジェクトを作らない。

### 10.3 NumPy 境界

次のデータは NumPy 連続配列で渡す。

- 観測
- 合法手マスク
- policy logits
- values
- visit counts
- value targets
- sample metadata arrays

小さな診断情報だけを tuple、int、str で返す。

Rust 側の内部 `State` メモリを NumPy へ直接貸し出さない。観測配列は Python 所有の連続バッファへ書き込む。これにより Rust オブジェクト寿命と NumPy view の結合を避ける。

### 10.4 GIL

次の処理では GIL を解放する。

- MCTS
- random rollout
- blocking self-play
- blocking Arena
- dataset checksum と深い検証
- session の Rust 側 advance

Python オブジェクトを操作する区間だけ GIL を取得する。Rust の mutex やチャネルを待ちながら GIL を保持しない。

### 10.5 例外変換

Rust のドメインエラーを Python の具体的例外へ変換する。

```text
IllegalAction       -> IllegalActionError
TerminalState       -> TerminalStateError
InvalidConfig       -> InvalidConfigurationError
InvalidInference    -> InvalidInferenceError
SessionProtocol     -> ProtocolError
DatasetIo           -> DatasetError
VersionMismatch     -> VersionMismatchError
CorruptData         -> CorruptDatasetError
```

panic を例外制御に利用しない。Python 境界では PyO3 の FFI guard により panic を `PanicException` へ変換し、unwind を FFI 境界外へ出さない。`PanicException` は `BaseException` の派生であり、通常の入力エラーとして回復させず CI でバグとして検出する。

### 10.6 型情報

配布物へ次を含める。

- `py.typed`
- `_native.pyi`
- 公開 Python モジュールの型注釈

NumPy shape までは標準型検査だけで完全には保証できないため、実行時検査を必須とする。

native extension の版と compile target は、`quartors.build_info()` が不変な `BuildInfo` として公開する。target architecture と OS は Rust compile target の定数を使い、Python 実行環境から推測しない。

### 10.7 ABI と wheel

初期版は通常の CPython バージョン別 wheel を作る。`abi3` は初期完了条件に含めない。理由は、開発初期の PyO3/NumPy API 制約を増やさず、問題切り分けを容易にするためである。

配布対象 OS と Python バージョンは CI の release matrix で明示する。source distribution だけに依存せず、少なくとも主要開発環境向け wheel を提供する。

### 10.8 Python build 設定

build backend は Maturin とし、mixed Rust/Python package を構成する。初期基準は CPython 3.13 以上とする。

```toml
[build-system]
requires = ["maturin>=1,<2"]
build-backend = "maturin"

[project]
name = "quartors"
requires-python = ">=3.13"

[tool.maturin]
manifest-path = "bindings/quartors-python/Cargo.toml"
python-source = "python"
module-name = "quartors._native"
```

実際の runtime dependency と wheel matrix は `pyproject.toml` と release CI を正本とする。NumPy は公開配列 API に必要な runtime dependency とする。

## 11. 外部強化学習リポジトリとの境界

想定する利用形態は次である。

```text
projects/
├── quartors/       # engine repository
└── quarto-rl/      # separate consumer repository
```

`quarto-rl` 側の責務は次である。

- PyTorch/JAX モデル
- optimizer と学習ループ
- replay buffer
- checkpoint
- model version 管理
- 実験設定
- ログ、グラフ
- PettingZoo/OpenSpiel アダプターが必要ならその実装

`quartors` 側の責務は次である。

- 正しいゲーム状態
- 合法手
- MCTS
- 自己対戦の進行
- batched inference request
- 訪問回数と終局値のサンプル
- Arena 対局
- versioned dataset

消費側の統合テストでは、公開 wheel だけをインストールし、Rust ワークスペースのパスや private module を参照しない。

## 12. 並列性

### 12.1 優先順位

初期最適化の順序は次とする。

1. 多数ゲームを独立に進める
2. 推論要求をまとめる
3. 状態・ノードの確保を減らす
4. 必要なら組み込み評価器のゲーム並列化
5. 最後に1本の探索木の並列化を検討する

最初から shared-tree MCTS、virtual loss、細粒度ロックを導入しない。

### 12.2 セッションのスレッド安全性

- `State` は共有読み取り可能
- `Mcts` は単一所有者
- `SelfPlaySession` と `ArenaSession` は単一所有者
- Python セッションメソッドの同時呼び出しは `ProtocolError`
- blocking runner の内部ワーカー数は設定または実装判断で決める

### 12.3 決定性モード

CI とバグ再現用に単一スレッドの決定性モードを用意する。性能モードとは設定で切り替え、同じコードパスをできる限り共有する。

## 13. テスト戦略

### 13.1 core

- 全10勝利列
- 4属性×0/1の共通条件
- 勝利しない近似盤面
- SELECT/PLACE の actor 遷移
- 駒重複防止
- 32 ply の引き分け経路
- 盤面対称変換の往復
- 任意の合法行動列で不変条件が維持される property test
- serialize/deserialize の内部 round-trip

### 13.2 search

- 非合法手の visit count は常に0
- ルート訪問数の合計
- 即時勝利手の選択
- SELECT->PLACE で符号反転
- PLACE->SELECT で符号維持
- terminal leaf を外部評価へ送らない
- 同じ seed の決定性
- max node 制限時の明示エラー

### 13.3 selfplay

- Random/Rollout 自己対戦が指定ゲーム数を完走
- 全着手が合法
- value target が actor 視点と一致
- game ID と model version の伝播
- outstanding batch 規約
- shape/NaN/value range の拒否
- sample buffer のバックプレッシャー
- 最後のサンプル drain 漏れがない

### 13.4 arena

- A/B の勝敗集計
- P0/P1 役割別集計
- paired roles の件数
- root noise が無効
- model slot の割り当て
- Random 対 Random の完走
- 外部対外部の混在バッチ

### 13.5 data

- 空データセットを拒否するか許可するかを実装時に固定し、テストする
- shard 境界を跨ぐ読み出し
- manifest 件数
- checksum 破損検出
- 未完成 manifest の拒否
- version mismatch
- deep validation
- Python からの batch dtype/shape

初期仕様では、完成済みデータセットの sample count を1以上とする。サンプル0件の writer close は `DatasetError` とする。

### 13.6 Python binding

- clean environment へ wheel をインストール
- `import quartors`
- `State.initial()` から終局まで
- NumPy dtype/shape
- Rust 例外の変換
- GIL を解放した長時間処理中に別 Python thread が動けること
- type stub の静的検査
- `_native` を使わない consumer smoke test

### 13.7 Fuzzing

少なくとも core の次を fuzz 対象にする。

- 任意 byte 列の状態デコード
- 任意 action 列の安全な適用
- データシャード header/record 読み出し

fuzz input で panic、未定義動作、範囲外アクセスを起こさない。

## 14. ベンチマークと性能条件

絶対的な速度目標は基準マシン測定後に設定する。`0.1.0` までに次のベンチマークを保存する。

- `State::legal_actions`
- `State::apply_unchecked`
- 勝利判定
- observation v1 符号化
- random game throughput
- rollout evaluator throughput
- MCTS simulations/second
- self-play games/second
- Python `State.apply` 呼び出し費用
- `encode_states` のバッチサイズ別 throughput
- inference batch の生成・submit 費用
- dataset write/read throughput

初期アーキテクチャの性能条件は次である。

- core のホットパスで heap allocation を行わない
- Python/Rust 境界を探索ノードごとに越えない
- サンプルを Python object のリストで返さない
- 観測とターゲットを連続 NumPy 配列で返す
- MCTS ノードを連続 arena へ置く
- 大規模 self-play で全サンプルをメモリ保持しなくてよい

## 15. ログと診断

中核クレートは標準出力へ直接ログしない。必要な診断は構造化した統計として返すか、Rust の logging facade を通す。

自己対戦と Arena の summary には最低限次を含める。

- 完了ゲーム数
- 勝敗数
- サンプル数
- 平均 ply
- 実行時間
- MCTS simulation 数
- 外部推論バッチ数
- 平均推論バッチサイズ
- 最大 buffered sample 数

Python パッケージは利用者の logging 設定を勝手に変更しない。

## 16. 安全性と入力検証

Python から渡される値は信頼しない。

- 整数範囲
- 配列 shape
- dtype
- C-contiguous でない配列の扱い
- NaN/Inf
- value 範囲
- batch ID
- session 状態
- dataset path
- manifest version
- shard length

C-contiguous でない推論結果は、初期版では明示的に contiguous copy して受け入れてよい。コピー発生は診断統計で確認できるようにする。将来 strict mode を追加できる。

Rust の `unsafe` は PyO3/NumPy 境界または十分に根拠がある局所最適化に限定し、安全性コメントとテストを必須とする。

## 17. 初期版の非目標

`0.1.0` では次を実装しない。

- 強化学習の optimizer
- ニューラルネット定義
- CUDA/Metal を直接使う Rust 推論器
- PettingZoo/Gymnasium/OpenSpiel adapter
- 複数マシン分散
- remote inference server
- 途中セッションの checkpoint/resume
- shared-tree parallel MCTS
- transposition graph
- perfect solver/tablebase
- 駒属性対称性の完全利用
- GUI/CLI の正式製品化
- Elo/Glicko の永続 rating service
- PyPy、WebAssembly、free-threaded Python 対応

## 18. 将来拡張の接続点

外部フレームワークは別リポジトリで Python API をラップする。

```text
quartors.State
    ├─ future PettingZoo AEC adapter
    ├─ future Gymnasium single-agent adapter
    └─ future OpenSpiel adapter
```

Rust 内推論器を追加する場合は `BatchEvaluator` を実装する。

```text
BatchEvaluator
    ├─ UniformEvaluator
    ├─ RolloutEvaluator
    ├─ future ONNX evaluator
    ├─ future Candle evaluator
    └─ future remote evaluator
```

外部推論の複数 outstanding batch、非同期 I/O、分散 actor は、現在の `InferenceBatch` 規約を拡張して実装する。初期版の batch ID と model slot はそのための予約ではなく、すでに必要な整合性情報として扱う。
