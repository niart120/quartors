# `quartors` アーキテクチャ仕様

- 文書状態: Version 2
- 対象リリース: `quartors 0.2.0` とM8後のRust拡張

## 1. 目的と境界

`quartors` はQuartoのゲーム処理、探索、自己対戦、Arena、versioned datasetをRustで実装し、PyO3を介してPython packageとして配布する。強化学習モデル、learner、checkpoint、実験管理、framework adapterは別リポジトリの責務とする。

```text
quartors repository
    quartors-core
        ↑
        ├── quartors-search
        ├── quartors-solver
        ├── quartors-data
        ├── quartors-selfplay ──► quartors-search / quartors-data
        └── quartors-arena ─────► quartors-search
                    ↑
              quartors-python
                    ↑
              Python quartors
```

PyO3、NumPy、Python例外、GILの概念は `quartors-python` より内側へ漏らさない。中核5 crateと`quartors-solver`はPython toolchainなしでbuild/testできる状態を維持する。

## 2. 不変の設計判断

1. リポジトリ、PyPI配布、import名は `quartors`、native moduleは非公開の `quartors._native` とする。
2. 中核実装はRust、主な互換性契約はPython公開APIとする。
3. RustからPythonを探索ノード単位で呼ばない。外部推論はbatch要求・応答方式とする。
4. PettingZoo、Gymnasium、OpenSpiel、PyTorch、JAXへ直接依存しない。
5. Action/observation/state/datasetの意味変更は対応するversionを同時に上げる。
6. version 2はversion 1のモデル・datasetを変換せず、明示的に拒否する。

## 3. 依存方向とcrate責務

```text
quartors-search   ──► quartors-core
quartors-solver   ──► quartors-core
quartors-data     ──► quartors-core
quartors-selfplay ──► quartors-core / quartors-search / quartors-data
quartors-arena    ──► quartors-core / quartors-search
quartors-python   ──► all five core crates
```

逆方向の依存、selfplayとarenaの相互依存、中核crateからPyO3/NumPyへの依存は禁止する。

| crate | 責務 | 含めないもの |
|---|---|---|
| `quartors-core` | State、Action、合法手、勝敗、観測、対称性、state encoding | MCTS、I/O、Python型 |
| `quartors-search` | PUCT、評価器、探索木、外部評価状態機械、SearchResult | 複数ゲーム進行、dataset、Python callback |
| `quartors-solver` | 盤面・駒自己同型、actor相対正規化、代表状態列挙 | 勝敗値、tablebase I/O、Python型 |
| `quartors-selfplay` | game scheduler、MCTS着手、trajectory、batch session、backpressure | Arena集計、Python型 |
| `quartors-arena` | agent対局、役割交換、model slot、結果集計 | 学習sample、dataset、root noise |
| `quartors-data` | TrainingSample、manifest、format v2、reader/writer、検証 | 探索、対局進行、Python型 |
| `quartors-python` | PyO3変換、NumPy、例外、GIL、native module | ゲーム規則の再実装 |

## 4. `quartors-core`

### 4.1 状態表現

概念上のStateは次の情報を持つ。

```rust
pub struct State {
    board: [u8; 16],
    remaining_mask: u16,
    selected_piece: Option<Piece>,
    actor: Player,
    ply: u8,
    outcome: Option<Outcome>,
}
```

実際のfieldは非公開とし、次を維持する。

- `State: Clone + Copy + Eq + Hash + Send + Sync`
- size 32 byte以下。version 2実装の目標値は24 byte
- `legal_actions()` と `apply_unchecked()` でheap allocationしない
- safe public APIから不正状態を作れない
- `selected_piece == None` の非終局状態は初期状態だけ
- phase fieldを持たない

### 4.2 Actionと合法手bitset

RustのActionは意味を型に持つ。

```rust
pub enum Action {
    GiveOnly(Piece),
    PlaceOnly(Position),
    PlaceAndGive { position: Position, give_piece: Piece },
}
```

Actionは2 byte以下の値型を目標とし、全288 variantをindexと往復できる。配列index 288はinvalid slotであり、Action値を構築できない。

合法手集合は5個の `u64` に289 bitを保持する固定長値型とする。

```rust
pub struct LegalActions([u64; 5]);
```

- bit `Action::index()` が合法性を表す。
- index 288は常に0である。
- iteratorはbit走査でActionを返す。
- 最大要素数240を `u8` で数えられる。
- `Vec<Action>` をcore hot pathの必須表現にしない。

### 4.3 状態遷移

`State::apply()` は合法性を検証し、探索内部の `apply_unchecked()` は検証済みActionだけを受ける。`unsafe` は使わない。

- 初期状態では `GiveOnly` だけを適用する。
- 配置を含むActionでは、位置ごとに終局判定して `PlaceOnly` と `PlaceAndGive` のどちらが合法かを決める。
- 非終局Action後はactorを交代する。
- terminal Actionではoutcomeを設定し、公開actorを `None` とする。
- `ply` はAction数、`placement_count` は盤面上の駒数とする。

### 4.4 ObservationV2

```rust
pub type ObservationV2 = [f32; 416];
```

coreはNumPyを参照せず、Stateから固定配列へ純粋関数として書き込む。planeの意味は [`api.md`](api.md) 5.1節を正本とする。終局Stateは符号化しない。

### 4.5 StateV2

State encodingは24 byte、little-endianとする。

| offset | size | 内容 |
|---:|---:|---|
| 0 | 16 | row-major board。駒ID `0..15`、空き `0xFF` |
| 16 | 2 | remaining piece mask |
| 18 | 1 | selected piece。なし `0xFF` |
| 19 | 1 | actor。P0=`0`、P1=`1`、終局=`0xFF` |
| 20 | 1 | reserved、0 |
| 21 | 1 | ply `0..17` |
| 22 | 1 | outcome。ongoing=`0`、draw=`1`、P0 win=`2`、P1 win=`3` |
| 23 | 1 | reserved、0 |

decodeは長さ、reserved、範囲、駒集合、ply、actor、outcome、終局条件を検証する。v1のphase byteを推測して受け入れない。

### 4.6 対称性

盤面の8対称変換をcoreで実装する。Action変換はplace軸だけを変換し、give軸を変えない。同じ規則でState、Action、観測、visit countを変換できるようにする。駒属性の置換・反転は対象外とする。

## 5. `quartors-solver`

`quartors-solver`は弱解決解析のRust専用基盤であり、`quartors-core`の公開safe APIだけから合法状態を生成する。

- `BoardAutomorphism`は10本の勝利線集合を保存する32個の盤面置換とする。
- 駒自己同型は4属性の置換24通りと属性値反転16通りからなる384個とし、crate内に閉じる。
- `CanonicalPositionKey`は盤面と配置待ち駒を両自己同型群で正規化し、P0/P1の名前を同一視する。
- 代表状態列挙は`State::legal_actions()`と`State::apply()`で到達した非終局状態だけを保持する。
- 正規化キーの内部表現は永続形式ではなく、dataset versionやstate encoding versionの対象にしない。

通常依存は`quartors-core`だけに限定する。PyO3、NumPy、MCTS、データI/Oを導入しない。

## 6. `quartors-search`

### 6.1 方策と値

```rust
pub struct Evaluation {
    pub policy_logits: [f32; 289],
    pub value_for_actor: f32,
}
```

masked softmaxはLegalActionsの要素だけを正規化し、invalid slotを含む非合法要素を0にする。合法ロジットのNaN/Inf、有限な正規化値を作れない入力、範囲外valueを拒否する。非合法ロジットは参照しない。

各nodeの値はそのnodeのactor視点で保持する。backupは親子actorを比較し、異なるときだけ符号を反転する。version 2の全非終局辺ではactorが異なるが、比較処理自体は残す。terminal childは外部評価へ送らず、terminal Actionを選んだ親actorへの `Outcome::value_for()` からbackupを開始する。

### 6.2 探索木

nodeは連続arenaに置き、子集合も連続範囲で保持する。最大分岐240は `u8` のchild countに収まる。nodeごとの `Box`、Python object、transposition graph、shared-tree parallel MCTSは使わない。

探索pathの固定配列はrootを含めて `MAX_PLIES + 1 == 18` 要素とする。max node不足は明示errorにし、子を黙って切り捨てない。

### 6.3 評価器と外部状態機械

`UniformEvaluator`、`RolloutEvaluator`、`BatchEvaluator` はRustだけで完結する。外部モデルでは未評価leafを `InferenceRequest` として上位へ返し、`quartors-python` がまとめてNumPyへ変換する。terminal leafをrequestへ含めない。

root noise、temperature、seedの既定契約はversion 1から維持し、Action配列だけを289要素へ広げる。

## 7. `quartors-selfplay`

trajectoryは複合Actionの直前Stateごとに1sampleを持つ。

```rust
struct PendingSample {
    state: State,
    visit_counts: [u32; 289],
    actor: Player,
    ply: u8,
    game_id: u64,
    model_version: u64,
}
```

終局後に `Outcome::value_for(actor)` でvalue targetを付ける。1局のsample数は最大17である。observationとmaskは保存せずStateから生成する。

game seedはbase seedとstable game IDから導出し、thread番号・実行順序を含めない。温度切替は複合plyで判定し、既定値12を維持する。

`max_buffered_samples` は最低 `17 * concurrent_games` とする。active gameごとに最大17sampleを予約し、`buffered + reserved` が上限を超える新規gameを開始しない。outstanding inference batchは1個、sessionは単一所有者とする。shape、dtype、有限値、batch ID、件数など応答境界の検証失敗ではoutstanding batchを保持して再送を許す。評価値受理後の探索継続や状態遷移で回復不能なerrorが発生した場合だけFAILEDへ遷移し、以後は診断以外の操作を拒否する。

## 8. `quartors-arena`

Arenaは同じAction、SearchMachine、InferenceBatchを使う。root noiseなし、temperature 0、P0/P1のpaired role交換、model slot、seed規約を維持する。学習sampleとdatasetへ依存しない。

初期 `GiveOnly` のactorも通常のagent割当てに従う。Actionが常にactor交代を伴うため、P0/P1は「最初に渡す側」「最初に置く側」の役割を引き続き区別する。

## 9. `quartors-data`

### 9.1 manifest v2

```json
{
  "dataset_format_version": 2,
  "engine_version": "0.2.0",
  "action_encoding_version": 2,
  "observation_version": 2,
  "state_encoding_version": 2,
  "complete": true,
  "sample_count": 1,
  "game_count": 1,
  "metadata": {},
  "shards": [
    {
      "path": "shards/000000.qds",
      "sample_count": 1,
      "sha256": "..."
    }
  ]
}
```

readerはmanifestを開いた時点で全versionを照合する。version 1と未知の将来版を推測して読まない。

### 9.2 ShardHeaderV2

headerは32 byte、複数byte整数はlittle-endianとする。

| offset | size | 内容 |
|---:|---:|---|
| 0 | 8 | magic ASCII `QRTSQDS2` |
| 8 | 2 | dataset format version、2 |
| 10 | 2 | state encoding version、2 |
| 12 | 2 | action encoding version、2 |
| 14 | 2 | reserved、0 |
| 16 | 4 | record size、1200 |
| 20 | 8 | sample count |
| 28 | 4 | header size、32 |

### 9.3 SampleRecordV2

| offset | size | 内容 |
|---:|---:|---|
| 0 | 24 | StateV2 |
| 24 | 1156 | `visit_counts[289]`、各 `uint32` |
| 1180 | 8 | game ID、`uint64` |
| 1188 | 8 | model version、`uint64` |
| 1196 | 1 | final outcome。draw=`1`、P0 win=`2`、P1 win=`3` |
| 1197 | 3 | reserved、全て0 |

record sizeは1200 byteである。mask、actor、ply、value targetはStateとfinal outcomeから再計算する。deep validationは非合法visitとinvalid slotのvisitが0であることも検証する。

format offsetは `format_v2` moduleへ閉じ込める。writerはtemporary fileへのwrite、flush、sync、checksum、atomic renameの順で確定する。readerは破損、truncated file、件数不一致、reserved不正を区別して拒否する。

repositoryにはwriterで生成したdataset-v2 golden fixtureを保存する。dataset-v1 fixtureはversion mismatch試験の入力としてだけ残し、v1 sampleの読出し結果を現行API契約にしない。

## 10. `quartors-python`

```text
Python user
    -> quartors public modules
    -> quartors._native
    -> Rust crates
```

- `Action`、`State`、`SearchResult` の値変換をbindingに限定する。
- observation、mask、policy、visit count、sample metadataは連続NumPy配列で返す。
- `InferenceBatch` と `SampleBatch` の公開配列は読み取り専用にする。
- `State.action_mask()`、`State.observation()`、`encode_states()` の返却配列はPython所有とし、書換えでRust内部を変えない。
- policy responseはrank 3 `(N,17,17)` だけを受理し、rank 2 `(N,289)` をcopy/reshapeして受け入れない。
- ndarray shape、dtype、有限値、C連続性を境界で検証する。非連続の入力は安全なcopyを許可するが、shapeは変えない。
- MCTS、blocking runner、Arena、dataset深い検証、session advance/submitのRust処理中はGILを解放する。
- `.pyi`、`py.typed`、top-level re-export、consumer testを実装と同期する。

## 11. 配布と版

workspace crate、Python distribution、native build infoを `0.2.0` へ揃える。release artifactにはAPI仕様、changelog、dataset-v2 fixtureを含める。dataset-v1 fixtureを含める場合は拒否互換試験用であることを明示する。

このwork unitではwheel/sdistをlocalにbuildしてconsumer testを行うが、tag作成と公開は行わない。

## 12. テスト戦略

### Core

- Action全288種、invalid slot、range error
- 初手16手、最大分岐240手、終局PlaceOnlyの一意性
- 全10勝利列、4属性の全0/全1、非勝利例、draw
- actor交代、最大17 ply、状態不変条件、encode/decode
- 8対称変換とActionのplace軸変換
- 初期/GiveOnly後/PlaceAndGive後の26-plane観測
- property testとsafe API fuzz

### Solver

- 盤面自己同型32個の一意性、全単射、勝利線保存、群演算
- 駒自己同型384個の一意性、全単射、Quarto成立性保存
- 正規化の素朴な全探索との一致
- 代表層`1+1`から`4+1`と独立なBurnside計数

### Search

- 非合法visit 0、simulation合計、terminal root/leaf
- 全非終局辺の符号反転、即時勝利、forced loss
- 最大240子、max node、masked softmax、NaN/Inf、seed再現

### Self-play/Arena

- 全局完走、最大17sample、actor視点value、model version
- 温度切替、backpressure予約、outstanding batch 1個
- v2 inference shape、flat shape拒否、FAILED状態、terminal非送信
- paired roles、model slot、seed、root noise無効

### Data/Python/package

- 1200 byte golden record、v2 round-trip、v1 mismatch
- checksum、reserved、corruption、truncation、atomic completion
- 全NumPy shape/dtype/C連続性/所有権
- public Actionの型・例外・stub・top-level import
- wheel-only consumer end-to-end

## 13. Fuzzingと性能

`state_decode` と `safe_actions` をversion 2へ更新し、各10,000 runsのsmokeを行う。data byte parserの既存fuzz/破損testも1200 byte recordへ同期する。

benchmarkはCore→Search→Self-play→Dataの順に直列実行し、次を含める。

- `State` size、合法手列挙、状態遷移、勝利判定
- 最大分岐と26-plane observation encode
- 289-action MCTS simulations/second
- self-play games/second
- InferenceBatch生成・submit
- dataset v2 read/write throughput

旧baselineと同一マシンの値を併記し、観測・Action次元増加を含むため絶対値を合否閾値にしない。固定量は推論入力1行1,954 byte、推論応答1行1,160 byte、dataset record 1件1,200 byteである。

## 14. 非目標

- 強化学習モデル、learner、checkpoint migration、dataset migration
- GPU/CUDA/Metal推論器
- framework adapter、分散処理、remote inference
- shared-tree parallel MCTS、transposition graph、勝敗値の弱解決、tablebase保存
- 探索ハイパーパラメータ調整、学習による強さ比較
- version 1 compatibility reader
