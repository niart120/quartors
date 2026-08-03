# M2 `quartors-search` 仕様書

## 1. 概要

### 1.1 目的

PUCT に基づく単一所有者の MCTS、組み込み評価器、外部バッチ評価を待つ探索状態機械を `quartors-search` に実装する。Quarto 固有の actor 遷移を値の backup に反映し、同じ seed で再現できる探索結果を Rust と Python の公開 API から利用可能にする。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| user request | roadmap の M2 を Agentic SDD に沿って実施し、論理単位で commit 後に PR merge/cleanup する | current thread |
| roadmap | M2 の MCTS、評価器、外部評価状態機械、試験、Python 増分 binding、benchmark、出口条件 | `spec/initial/roadmap.md` M2 |
| API | 値の視点、`MctsConfig`、組み込み評価器、`Mcts`、`SearchResult`、Rust evaluator 境界 | `spec/initial/api.md` Search API / Rust API |
| architecture | search crate の責務、PUCT、連続 node arena、外部評価状態機械、root noise と温度 | `spec/initial/architecture.md` search 節 |
| rules | SELECT/PLACE の actor 遷移、合法手、終局値 | `spec/initial/rules.md` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| Rust 利用 crate | 非終局 `State`、設定、評価器、seed | 合法手だけを探索した訪問回数、方策、root actor 視点値を得る | search は selfplay/arena/data/PyO3 に依存しない |
| 組み込み評価器利用者 | 状態 batch | 合法手 prior と actor 視点の有限な値を得る | rollout は合法手だけを選び seed で再現する |
| 外部推論 scheduler | 未評価 leaf と request ID | request を取得し、検証済み評価を submit して探索を再開できる | Rust trait から Python callback を呼ばない |
| Python 利用者 | top-level `Mcts` と built-in evaluator | GIL を解放して探索し、所有権を分離した NumPy 結果を得る | `_native` を直接使わない |
| 保守者 | fixed seed の回帰局面・回帰対局 | actor 視点、決定性、node 上限、強さの退行を検出できる | 固定勝率を公開契約にしない |

## 2. 対象範囲

- `Evaluation`、`EvaluationError`、`BatchEvaluator`、`UniformEvaluator`、`RolloutEvaluator`
- `MctsConfig` と設定検証、PUCT selection/expansion/terminal evaluation/backup
- node ごとの `Box` を使わない連続 node arena と node 上限
- masked softmax、root visit counts、policy、root actor 視点値
- 温度付き行動選択、seed による tie-break、任意 root Dirichlet noise
- 未評価 leaf の request/submit/完了を管理する外部評価用 `SearchMachine`
- terminal leaf 非送信、request ID、件数、有限値、value 範囲、policy logits の検証
- rollout、MCTS、node allocation、branching factor の benchmark
- seed 固定の小規模 Rust 回帰対局で Rollout MCTS が Random より多く勝つこと
- Python の `MctsConfig`、`UniformEvaluator`、`RolloutEvaluator`、`Mcts`、`SearchResult` と NumPy 配列契約
- wheel から top-level API だけで built-in search を実行する試験

## 3. 対象外

- 複数ゲーム scheduler、trajectory、学習 sample、dataset I/O
- Arena の公開 API、役割交換、長期勝率集計
- Python callback、単独局面向け外部 `SearchSession`、複数 outstanding request
- shared-tree MCTS、virtual loss、transposition graph、perfect solver
- PyTorch、JAX、ONNX、Candle、外部推論 framework への依存
- M3 以降の Python 公開型
- 絶対的な性能目標値。M2 では再実行可能な基準測定を保存する

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/rules.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| configuration | simulation、PUCT係数、node上限、evaluator設定 | 有効値だけを受け入れ、不正値と原因を型付き error で返す | panic や黙った補正なし |
| evaluation | 非終局 state batch | 合法手だけに有限 prior、actor 視点 `[-1,1]` の値 | 出力件数を検証する |
| rollout | state、rollout数・上限・seed | 合法手だけで終局し、平均値を leaf actor 視点で返す | 同じ seed で再現 |
| PUCT search | 非終局 state、config、evaluator、seed | simulation数と一致する root visit、非合法手0、有限な方策とroot値 | terminal root は明示拒否 |
| value backup | SELECT→PLACE / PLACE→SELECT / terminal child | actor が変わる辺だけ符号反転し、終局値は親 actor 視点から開始 | 専用 regression test を保持 |
| result selection | visit counts、temperature、seed | 0なら最大訪問手、正なら温度分布で合法手を再現可能に選ぶ | 1合法手なら必ずその手 |
| root noise | 有効な Dirichlet 設定 | root の合法 prior だけへseed付きnoiseを混ぜる | Arena相当の既定はnoiseなし |
| capacity | 必要 node 数が `max_nodes` を超える | 部分的な成功結果を返さず明示 error | arena は連続領域 |
| external state machine | advance、leaf request、evaluation submit | request IDを照合し、terminal leafを送らず、全simulation後に結果を返す | outstanding requestは1個 |
| invalid external evaluation | 未知/重複ID、件数不一致、NaN/Inf、範囲外value | 状態を進めず具体的 error を返す | policy logits のshapeは固定16 |
| Python search | top-level API、非終局 State | GILを解放して検索し、shape/dtype/C連続/独立所有の配列を返す | callbackなし |
| strength/performance | fixed seed回帰対局とbenchmark | Rollout MCTSがRandomより多く勝ち、基準測定を保存できる | 絶対勝率は非契約 |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-skipped | 設定、評価結果、masked softmax が有効値を受け入れ、不正設定・非有限値・範囲外値を具体的に拒否し、UniformEvaluator が合法手へ一様 prior と値0を返す | new / edge | unit | red は search API 未実装の compile failure。green は設定境界、評価値、有限 softmax、合法 mask、一様評価、batch/terminal error の6 tests。共有検証境界が小さく責務重複がないため追加 refactor なし |
| refactor-skipped | RolloutEvaluator が合法手だけで終局し、leaf actor 視点 `[-1,1]` の平均値を同じ seed で再現する | new | unit | red は rollout API 未実装の compile failure。green は設定拒否、再現性、seed差、cutoff、batch/terminal error の5 tests。completion auditでforced SELECT loss=-1/次のPLACE actor=+1を直接固定する回帰testを追加し計6 tests |
| refactor-done | 連続 node arena の PUCT が規定 simulation 数、非合法手0、terminal非評価、即時勝利、forced loss、1合法手、node上限を正しく処理する | new / edge | integration | red は Mcts/SearchError 未実装の compile failure。green は訪問数・mask、terminal root/leaf、即時勝利、forced loss、1合法手、node上限の7 tests。simulation経路を固定長配列へ変え、hot pathの経路確保と結果構築のpanic経路を除去して再確認 |
| refactor-done | SELECT→PLACE は符号反転し PLACE→SELECT は維持する backup を人工木で固定し、root value を root actor 視点で返す | regression | unit | red は専用 perspective helper 未実装の compile failure。green は直接変換とactor相違/同一の人工木3 tests。selectionとbackupの符号変換を同じhelperへ集約し、MCTS回帰7 testsも再確認 |
| refactor-done | SearchResult が方策を正規化し、temperature 0/正値とtie-breakを同じ seedで再現し、root noiseの有無も決定的に扱う | new / edge | unit | red は選択/root noise API 未実装の compile failure。green は方策/mask/最大訪問、正温度、温度error、noise設定error、noise再現性とfraction 0同値の5 tests。self-reviewで極小alphaのGamma underflowによるpanicを再現し、log標本正規化へ修正した回帰testを追加 |
| refactor-skipped | SearchMachine が request ID付き未評価leafを発行し、検証済みsubmit後に再開して完走し、terminal leaf、未知・重複ID、件数・数値不正を正しく扱う | new / edge | integration | red はstate machine API未実装のcompile failure。green はdummy loop/組み込み同値、pending、ID/件数/重複、未知ID、NaN/Inf/有限範囲外value、terminal root/leafの6 tests。blocking/cooperative経路が同じprivate tree操作を共有しており追加refactorなし |
| refactor-done | fixed seed の回帰対局で Rollout MCTS が Random より多く勝ち、MCTS・rollout・node arena・branching factor benchmarkを実行できる | regression / new | integration | red はsearch benchmarkのCriterion未接続compile failure。green は役割交代24対局でMCTS 24勝/Random 0勝/draw 0。self-reviewでsimulation/node増加の診断不足を検出し、Rust node_countと16/64/256 scaling benchmarkを追加 |
| refactor-done | Python top-level search API がRustと同じ設定・error・決定性を公開し、NumPy visit_counts/policyのshape・dtype・連続性・所有権とGIL解放をwheelでも満たす | new / package | package | red はtop-level MctsConfig欠落のAttributeError。green は設定/不変性、Uniform配列/所有権、error、Rollout/noise再現性、GIL解放の5 testsと隔離wheel smoke。boundary reviewで同一Mctsの同時呼出し漏れを検出し、ProtocolError回帰testを追加して計6 tests |

## 7. 設計メモ

- `State` は値コピーし、探索木は `Vec<Node>` と連続した子領域を使う。公開 API へ `NodeId` や node を出さない。
- 各 node の平均値はその node の actor 視点で保持する。親が子値を読むときだけ actor を比較する。
- 終局子状態は actor を持たないため evaluator request にせず、行動を選んだ親 actor への `Outcome::value_for()` を backup の起点にする。
- built-in evaluator と external state machine は同じ `Evaluation` 検証と探索木更新を共有する。
- `SearchMachine` の request は Rust 内部の状態と ID を返す。Python 向け batch 化は M4/M5 の scheduler と binding で行うため、M2 では Python の単独 external search API を追加しない。
- Python 配列は新規の Python 所有バッファへコピーし、Rust の結果メモリを貸し出さない。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `crates/quartors-search/Cargo.toml` | modify | RNG、test、benchmark依存とtarget |
| `crates/quartors-search/src/` | modify/new | evaluator、MCTS、result、external state machine |
| `crates/quartors-search/tests/` | new | 公開 API、探索正当性、回帰対局 |
| `crates/quartors-search/benches/` | new | MCTS、rollout、arena確保、branching factor benchmark |
| `bindings/quartors-python/` | modify | M2 PyO3/NumPy binding、GIL解放、error変換 |
| `python/quartors/` | modify | top-level re-exportとstub |
| `tests/python/` | modify/new | M2 public API、array、GIL、wheel smoke |
| `spec/complete/unit_003/` | new | 完了した M2 作業記録 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo fmt --all -- --check` | passed | workspace全体に差分なし |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | search、benchmark、PyO3/NumPy bindingを含めwarningなし |
| `PROPTEST_CASES=1000 cargo test --workspace --all-targets --all-features --locked` | passed | search 35 tests、core unit/integration/property、benchmark harness、他crateを確認。coreの明示benchmark 1件だけignore |
| `cargo test --doc --workspace --locked` | passed | 5中核crate。cdylibはdoc test対象外のwarningのみ |
| `cargo build --workspace --all-features --locked` | passed | 6 workspace crateのdev build成功 |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | 宣言MSRVでsearch、benchmark、PyO3/NumPyを含む全target成功 |
| `cargo tree -p quartors-search --edges normal --locked` | passed | normal依存はquartors-core、rand、rand_chachaだけでselfplay/arena/data/PyO3/NumPyなし |
| `RUSTDOCFLAGS="-D warnings" cargo doc -p quartors-search --no-deps --locked` | passed | 公開search APIのrustdoc warningなし |
| `cargo bench -p quartors-search --bench search --locked -- --warm-up-time 0.1 --measurement-time 0.2 --sample-size 10` | passed | Windows release基準: MCTS Uniform 100 simulations 40.31 µs、branching 16/15/1 は20.77 µs/21.98 µs/683.23 ns、32 rollout 25.43 µs。固定seed 0の16/64/256 simulationsは273/993/3873 nodes、5.55/20.55/87.40 µs。絶対値はgateにしない |
| `uv lock --check` / `uv sync --locked --dev` | passed | lock済み28 packages、開発環境14 packagesを確認 |
| `uv run ruff format --check .` / `uv run ruff check .` / `uv run ty check --no-progress` | passed | Python実装、stub、testの12 files、no findings |
| `uv run maturin develop --locked` | passed | CPython 3.13へM2 native bindingをeditable install |
| `uv run python -m pytest -p no:cacheprovider tests/python` | passed | core 9件とsearch 6件の計15 tests |
| `uv run maturin build --release --locked` / `uv run --isolated --python 3.14 maturin build --release --locked` | passed | CPython 3.13/3.14 release wheel生成 |
| CPython 3.13/3.14 isolated wheel smoke | passed | top-level MctsConfig/RolloutEvaluator/Mcts/SearchResult/ProtocolError、uint32/float32配列、32 simulationsをprivate moduleなしで確認 |
| wheel member inspection | passed | `__init__.py`、native extension、`_native.pyi`、`py.typed`、METADATA、license、SBOMを両wheelで確認 |
| GitHub required checks | passed | PR #4 の CI run #11 (`30776821546`) が成功 |

## 10. 先送り事項

- none

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を作成した
- [x] 検証結果または未実行理由を記録した
- [x] package / public API に触れる gate を記録した
