# `quartors-search` 数値境界の overflow-safe 化 仕様書

## 1. 概要

### 1.1 目的

GitHub Issue #13 で確認された、公開APIの受理範囲内にある数値境界での `f32` overflow と既定 node capacity の `usize` overflow を修正する。通常の探索結果、行動選択アルゴリズム、seed による再現性、公開型とエラー型は変更しない。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| GitHub Issue #13 | 極小の正温度の逆数と既定 node capacity の `+ 1` を overflow-safe にする | https://github.com/niart120/quartors/issues/13 |
| API | `SearchResult.select_action()` の温度選択、`MctsConfig`、公開API不変条件 | `spec/initial/api.md` Search API |
| architecture | 温度を訪問回数からの行動選択へ適用し、MCTSを連続 node arena で保持する契約 | `spec/initial/architecture.md` search 節 |
| roadmap | search の温度選択、node上限、決定性、境界テスト | `spec/initial/roadmap.md` M2 |
| existing implementation | `SearchResult` と既定容量計算の現状、既存回帰テスト | `crates/quartors-search/src/selection.rs`, `crates/quartors-search/src/mcts/mod.rs`, `crates/quartors-search/tests/` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| `SearchResult` 利用者 | 正の最小 subnormal `f32` 温度、訪問済み行動を含む結果 | `select_action()` が成功し、返却行動が訪問済み集合に含まれる | 温度APIの値域と公開エラー型を変えない |
| `SearchResult` 利用者 | 温度0、通常の正温度、負値、NaN、正負infinity、seed | greedy選択、seed tie-break、正温度選択、入力拒否が既存どおり観測できる | 不正入力を補正しない |
| MCTS arena | `simulations == u32::MAX` の未指定 `max_nodes` | 既定capacityの算術がpanicせず、対象pointer widthに応じた飽和結果になる | `max_nodes` の意味と割当上限は変えない |

## 2. 対象範囲

- `SearchResult::select_action()` の逆温度と対数重み計算を `f64` で開始する。
- `quartors-search` の既定 node capacity 計算を小さな pure helper に分離し、変換失敗と加算を飽和扱いにする。
- 最小正温度、複数の訪問済み行動、温度入力境界、既定capacityの回帰テストを追加または更新する。
- TDD結果、検証コマンド、未検証範囲を本 work-unit に記録する。

## 3. 対象外

- 温度APIの値域、`ActionSelectionError`、`MctsConfig`、`SearchError` の公開契約変更。
- 行動選択アルゴリズム、seed、訪問回数、policy、root value の意味の変更。
- `max_nodes` の検索契約、node arena の割当戦略、探索木の構造変更。
- `quartors-core`、selfplay、arena、data、PyO3、Python package、wheel、データ形式。
- 新しい依存、unsafe、性能最適化。

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`
- `spec/complete/unit_003/M2_QUARTORS_SEARCH.md`
- `spec/complete/unit_008/SEARCH_MODULE_BOUNDARIES.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| 極小正温度 | 訪問済み行動を1つ以上含む `SearchResult`、`temperature = f32::from_bits(1)` | `select_action()` が `Ok(Action)` を返し、選択行動のvisit countが正 | 逆温度と対数重みを `f64` で計算する |
| 複数訪問行動 | 訪問済み行動が複数ある結果、極小正温度、任意seed | 返却行動が訪問済み集合に含まれる | `NaN` 重みや `NoVisitedActions` に変換しない |
| 既存の温度0 | 同率最大visit、温度0、同じseed | 同じgreedy tie-break結果を返す | 既存の決定性を維持する |
| 既存の通常正温度 | 通常の有限正温度、同じseed | 同じseedで同じ訪問済み行動を返す | 数値型の変更以外の挙動変更をしない |
| 不正温度 | 負値、NaN、正infinity、負infinity | `InvalidTemperature` を返す | 公開エラー型を変更しない |
| 既定capacity | `max_nodes == None`、`simulations == u32::MAX` | conversion失敗または `+1` がoverflowせず、`usize::MAX`を超えない | 64-bitでは表現可能な `u32::MAX + 1`、狭いtargetでは飽和値 |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| green | 正の最小subnormal温度でも、訪問済み行動が1つある検索結果から行動を選択できる | edge / regression | integration | redでは `NoVisitedActions`。逆温度を `f64` で計算してgreen。 |
| green | 正の最小subnormal温度で訪問済み行動が複数ある場合も、返却行動が訪問済み集合に含まれる | edge / regression | integration | 32 simulationの結果で複数visitを確認し、未訪問行動を選ばないことを固定した |
| green | 温度0・通常正温度のseed決定性と、負値・NaN・正負infinityの拒否が維持される | regression / edge | integration | 既存のgreedy/seedテストを維持し、4種類の不正温度を検査した |
| green | `u32::MAX` simulations の既定capacity計算がtarget pointer widthに依存せずoverflowしない | edge | unit | pure helperで通常値、`Some(usize::MAX)`、conversion failureを直接検査した |
| green | 既存のquartors-search探索benchmarkに有意な退行がなく、`select_action()`の変更が数値変換だけであることを確認する | regression | benchmark | 同じbenchmarkを2回実行。再測定では100 simulation/64 simulation/rolloutがno change、16/256 simulationとbranching 16/15が改善、branching 1はnoise threshold内で、持続的な退行なし |

## 7. 設計メモ

- `select_action()` は `f64::from(temperature)` を先に行い、`1.0_f64 / ...` で逆温度を計算する。温度0の分岐と入力検証は変更しない。
- 既定capacityは `usize::try_from(simulations).unwrap_or(usize::MAX).saturating_add(1)` 相当の pure helperに委譲する。root分の1を足す意味は維持する。
- pointer widthを実行環境へ依存させないため、helperは変換結果の `Option<usize>` を受ける内部関数もしくは同等の単純な境界に分け、`usize::MAX` と変換失敗を単体テストする。
- 追加の公開型、公開関数、feature、依存、データ版、観測版は作らない。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `crates/quartors-search/src/selection.rs` | modify | 逆温度の `f64` 計算 |
| `crates/quartors-search/src/mcts/mod.rs` | modify | 既定capacity pure helperと飽和加算、unit test |
| `crates/quartors-search/tests/search_result.rs` | modify | 極小温度と温度入力境界の回帰test |
| `spec/wip/unit_013/SEARCH_NUMERIC_BOUNDARIES.md` | new | Issue #13 の仕様、TDD、検証記録 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo test -p quartors-search --all-targets --locked` | passed | search crateのunit、integration、strength、benchmark harnessを実行 |
| `cargo test -p quartors-search --test search_result smallest_positive_temperature_selects_a_visited_action --locked` | passed | redでは `NoVisitedActions`、`f64` 計算後は1 passed |
| `cargo test -p quartors-search --test search_result --locked` | passed | 8 passed。極小温度2件、温度境界、既存の方策・seed・root noiseを含む |
| `cargo test -p quartors-search --lib --locked` | passed | helper追加前は未解決importでred、追加後は5 passed |
| `cargo fmt --all -- --check` | passed | Rustfmt差分なし。初回checkの3箇所はformat適用後に解消 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | warningなし |
| `cargo test --workspace --all-targets --all-features --locked` | passed | workspace全targetのtest、bench harnessを実行。coreの既存baseline 1件はignore |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | MSRV toolchainでcheck成功 |
| `cargo bench -p quartors-search --bench search --locked -- --warm-up-time 0.1 --measurement-time 0.2 --sample-size 10` | passed | 初回は短時間測定の環境差で一部退行表示が出たが、直後の同一条件再測定では持続的な退行なし。`select_action`自体は既存bench対象外で、変更はf64計算とcapacity helperのみ |

## 10. 先送り事項

- none

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を作成した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れないため、Rust search gateだけを選定した
