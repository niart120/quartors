# 複合 Action・観測 v2 仕様書

## 1. 概要

### 1.1 目的

`quartors 0.2.0` で、SELECT/PLACE の二段階行動を、初手の駒渡しと「配置して次の駒を渡す」複合行動へ置き換える。Action、観測、state encoding、dataset を version 2 として同時に更新し、Rust、PyO3、Python、wheel consumer の全境界で同じ意味を使う。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| user request | 26-plane 観測、17×17 複合 Action、dataset v2 を単一 work unit で実装する | current turn |
| rules | ゲーム規則、状態遷移、Action の意味 | `spec/initial/rules.md` |
| API | Python/Rust 公開 API、NumPy shape、版番号 | `spec/initial/api.md` |
| architecture | crate 責務、固定長表現、推論・dataset 境界 | `spec/initial/architecture.md` |
| roadmap | `0.2.0` の実装順序と出口条件 | `spec/initial/roadmap.md` M8 |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| ゲーム利用者 | `GiveOnly`、`PlaceOnly`、`PlaceAndGive` | Action 自体が意味を持ち、phase なしで適用・変換できる | 不正 variant と `(16,16)` は拒否する |
| 学習器 | 非終局状態の batch | `(N,26,4,4)` float32 と `(N,17,17)` bool を受け取る | 平坦な policy 応答を受け付けない |
| MCTS/self-play/Arena | 最大分岐240の局面 | 289要素の方策を合法手だけへ適用し、1 action ごとに actor を交代する | Python callback、探索設定変更なし |
| dataset consumer | format v2 dataset | 1200 byte record を往復・検証できる | format v1 は変換せず版不一致として拒否する |
| wheel consumer | build 済み `quartors 0.2.0` wheel | top-level `Action` と全 v2 配列契約だけで一連の処理を完走する | `quartors._native` を直接使わない |

## 2. 対象範囲

- `GiveOnly(piece)`、`PlaceOnly(position)`、`PlaceAndGive(position, give_piece)` の Rust/Python 値型。
- `(17,17)` の action encoding、289要素の固定長合法手 bitset、place 軸だけの対称変換。
- phase を持たない複合状態遷移、最大17 ply、26-plane observation v2。
- Search、Self-play、Arena の 289 action・17 ply 移行。
- StateV2 24 byte、dataset format v2 の32 byte header・1200 byte record。
- PyO3、Python wrapper、stub、top-level re-export、README、consumer smoke の同期。
- workspace/package 版 `0.2.0`、action/observation/state/dataset version 2。
- `state_decode` と `safe_actions` fuzz target、および core/search/selfplay/data benchmark の v2 更新。

## 3. 対象外

- 強化学習モデル、GPU 実装、checkpoint・dataset v1 の変換器。
- `c_puct`、simulation 数、Dirichlet alpha、温度既定値の調整。
- 複数 outstanding inference batch、Python callback、shared-tree MCTS。
- PettingZoo、Gymnasium、OpenSpiel、PyTorch、JAX への接続。
- tag 作成、GitHub Release、TestPyPI/PyPI 公開。

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/rules.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`
- `spec/complete/unit_015/M7_INTEGRATION_RELEASE.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| Action index | 3 variant の Action | `place * 17 + give` へ一意に対応し、全288 Actionを往復する | `none=16`、index 288 は不正 |
| 初手 | 初期状態 | 16個の `GiveOnly` だけが合法 | `selected_piece is None` の非終局状態は初期状態だけ |
| 通常手 | 配置しても非終局になる位置 | 残り駒ごとの `PlaceAndGive` が合法 | 最大分岐は16位置×15駒=240 |
| 終局手 | 勝利または盤面満杯になる位置 | その位置の `PlaceOnly` だけが合法 | give違いの終局別名を作らない |
| actor/ply | 合法な非終局 Action | actor を交代し、ply を1増やす | 最大 ply 17、配置数は別に保持 |
| 観測 | 非終局 State | 26 plane を0.0/1.0のfloat32で符号化する | 残り駒16 planeを含む |
| 推論応答 | policy logits | shape `(N,17,17)` のfloat32/float64だけを受理する | `(N,289)` は shape error |
| 永続化 | TrainingSample | magic `QRTSQDS2`、1200 byte recordとして保存する | v1 reader APIは残さない |
| 配布 | wheel-only consumer | top-level Action と v2 shape でCoreからArenaまで完走する | private module参照なし |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-skipped | 規範文書とversion定数が複合Action・26-plane・dataset v2の同じ契約を示す | regression | docs / metadata | rules/api/architecture/roadmap、Rust/Python定数、package版`0.2.0`を同期。v1は拒否fixtureと履歴だけに限定し追加refactorなし |
| refactor-skipped | Action全288種がindexとvariantを往復し、`(16,16)`と範囲外を拒否する | new / edge | core unit | redはAction enumとv2定数欠落のcompile failure。greenで全matrixを往復。Actionとbitsetの責務が分離済みのため追加refactorなし |
| refactor-done | 初手16、最大分岐240、終局PlaceOnly一意性、不正variant、17 ply不変条件を満たす | new / regression | core unit / property | 全10勝利列、4属性×2値、非勝利、draw、合法列propertyがgreen。benchmarkでchecked applyが全合法手を再構築するO(分岐数)検証を検出し、対象Actionだけのposition/piece/終局性検証へ変更。終局applyは196–198 nsから16.4 nsへ改善し同じtestsを再確認 |
| refactor-skipped | 対称変換がPlace軸だけを変換し、状態・Action・逆変換が整合する | regression | core integration | Phase引数を削除し、8変換でState往復・give軸不変・合法性を確認。追加refactorなし |
| refactor-skipped | 初期・GiveOnly後・PlaceAndGive後の26 planeを要素単位で符号化する | new / regression | core unit | redはObservationV2 API欠落。greenで値域0/1、`[f32;416]`、StateV2 24 byteを確認。追加refactorなし |
| refactor-done | MCTSが289方策、最大240子、非合法visit 0、全非終局辺の符号反転を扱う | regression / edge | search integration | redは旧Action `.id()` のcompile failure。greenでterminal非送信、即時勝利、240子、visit合計を確認。green後に巨大enumを避けるため完了時のSearchResultだけをBox化 |
| refactor-skipped | masked softmax/root noise/Action選択が有限値・seed・node limit契約を維持する | regression / edge | search unit / integration | legal logitsだけを検証しinvalid slotをmask。最大分岐のrequired nodes=241、seed再現、root noise、温度を確認。探索設定値は不変、追加refactorなし |
| refactor-skipped | Self-playが最大17 samples/game、actor視点value、model version、backpressureを維持する | regression | selfplay integration | redは16要素trajectoryの型不一致。greenで複合plyによる温度切替、gameごとのsample上限17、固定seed、model version、17件単位のbuffer予約を確認。追加refactorなし |
| refactor-skipped | Self-play/Arena外部sessionがv2 batchを返し、不正応答を再送可能なまま拒否し、回復不能な探索errorでFAILEDへ遷移する | regression / edge | session integration | Rustで合法logitのNaN/Inf、value範囲、batch ID/countをoutstanding requestを失わず拒否し、二重submit・未知batchも拒否。node limitによる探索継続失敗ではFAILED後の全操作を拒否。Pythonでflat`(N,289)`、dtype、value非有限を拒否し、float32/64の`(N,17,17)`を受理。追加refactorなし |
| refactor-skipped | Arenaが複合Actionで完走し、役割交換・model slot・seed規約を維持する | regression | arena integration | redは旧Action IDとboxed SearchResultの型不一致。greenでrandom/rollout/external、役割交換、model slot混在、seed再現を確認。root noiseなし・温度0を維持し追加refactorなし |
| refactor-skipped | StateV2 24 byteとdataset v2 1200 byte recordをgolden fixtureで往復し、v1を版不一致として拒否する | new / regression / edge | data unit / integration | redは旧State APIによるcompile failureとv2 fixture欠落。greenで`QRTSQDS2`、32 byte header、1200 byte record、固定offset、reserved、checksum、truncated、v1拒否を確認。formatモジュール名とoffset定数が責務を表すため追加refactorなし |
| refactor-done | Python公開Action、全NumPy shape/dtype/C連続性/所有権、stub、top-level importが一致する | new / regression | PyO3 / Python integration | redはPhase/旧observation APIによる13件のcompile failure。greenでAction値比較・hash・readonly property、全v2 shape/dtype/連続性/所有権、stub、top-level、Phase/phases不在を確認。3次元visitのpolicy正規化軸を両action軸へ整理 |
| refactor-done | wheel-only consumerがv2 Core/Search/Self-play/Data/Arenaをprivate moduleなしで完走する | regression | package | 旧版wheelが同じ出力先に残ると検証器が3件を誤選択するredを確認。`pyproject.toml`の現在版とCPython tagで`0.2.0`を1件だけ選ぶよう修正し、一時venvでPython 34件、公開4 smoke、consumer 1件がgreen |
| refactor-done | v2 fuzz各10,000 runsと直列benchmarkを実行し、baselineとの差と測定対象を記録する | regression | fuzz / benchmark | 両fuzz targetがcrashなし。直列CriterionとPython batch propertyを`benches/baseline-0.2.0.md`へ保持。初回測定でchecked applyのO(分岐数)検証を検出し、対象Actionだけの直接検証へ変更して再測定。絶対値は合否閾値にしない |
| refactor-skipped | workspace/Python/Maturin/wheelの全gateとcrate依存境界が成功する | regression | workspace / package | 必須12 command、doc test、metadata、依存逆引き、release版照合が成功。PyO3/NumPyは`quartors-python`だけから参照。追加refactorなし |

## 7. 設計メモ

確認済みの事実:

- v1 の action head は phase によって同じ16 indexの意味が変わるため、複合方策へ意味を保って変換できない。
- v1 dataset の16 visit countsから17×17の同時方策targetは復元できない。
- `State` は現在24 byteであり、phase用byteを0予約へ戻してStateV2も24 byteにできる。
- 26-plane observationと17×17 maskを合わせた推論入力は1行1,954 byte、float32 policy応答とvalueは1行1,160 byte、dataset recordは1件1,200 byteである。

Tidy decision:

- classification: behavior
- action: after-green
- reason: 公開API・永続形式・状態遷移の破壊的変更であり、先行する無関係な構造整理は不要。各TDD itemがgreenになった後に、その項目内の重複だけを見直す。
- verification: item別target testと最終workspace/package gate。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `spec/initial/*.md`, `AGENTS.md`, `README.md`, `CHANGELOG.md` | modify | v2規範・利用例・変更履歴 |
| `crates/quartors-core/` | modify | Action、LegalActions、State、encoding、observation、symmetry、fuzz/bench |
| `crates/quartors-search/` | modify | 289方策、最大分岐、Action結果、backup |
| `crates/quartors-selfplay/`, `crates/quartors-arena/` | modify | 17 ply進行、trajectory、session、backpressure |
| `crates/quartors-data/` | modify / rename | format v2、record、fixture generator、bench |
| `bindings/quartors-python/`, `python/quartors/` | modify | PyO3 Action、NumPy v2 shape、wrapper、stub、re-export |
| `tests/`, `consumer-smoke/`, `scripts/` | modify / new | Python、release artifact、wheel consumer、golden fixture契約 |
| `Cargo.toml`, `Cargo.lock`, `pyproject.toml`, `uv.lock` | modify | version 0.2.0とv2 fixture artifact |

## 9. 検証

| command | result | notes |
|---|---|---|
| item別 Rust/Python test | red / passed | 各TDD項目のred理由とgreen結果はTest Listおよび以下のcrate別行へ記録 |
| `cargo test -p quartors-core --test action_v2 --test observation_v2 --locked` | red / passed | redはv2定数、Action variant、ObservationV2欠落のcompile failure。実装後は全target gateへ統合 |
| `cargo test -p quartors-core --all-targets --all-features --locked` | passed | unit/property/integration 25件成功、明示benchmark baseline 1件ignored、bench harness 5件成功 |
| `cargo clippy -p quartors-core --all-targets --all-features --locked -- -D warnings` | passed | core全target warningなし |
| `cargo test -p quartors-search --all-targets --all-features --locked` | red / passed | redは旧Action APIによる10件のcompile error。greenはunit/integration 36件と固定seed強さ回帰、bench harness成功 |
| `cargo clippy -p quartors-search --all-targets --all-features --locked -- -D warnings` | passed | SearchResult Box化後、全target warningなし |
| `cargo test -p quartors-data --all-targets --all-features --locked` | red / passed | redは旧State APIのcompile failure、次に未生成v2 fixtureのみ失敗。generator実行後はunit/integration 19件、v1拒否、v2 golden、bench harness成功 |
| `cargo clippy -p quartors-data --all-targets --all-features --locked -- -D warnings` | passed | data全target warningなし |
| `cargo test -p quartors-selfplay -p quartors-arena --all-targets --all-features --locked` | red / passed | redは16要素trajectory、旧Action ID、boxed resultのcompile failure。greenはSelf-play 11件、Arena 9件、selfplay bench harness成功 |
| `cargo clippy -p quartors-selfplay --all-targets --all-features --locked -- -D warnings` | passed | selfplay全target warningなし |
| `cargo clippy -p quartors-arena --all-targets --all-features --locked -- -D warnings` | passed | arena全target warningなし |
| `cargo test -p quartors-python --all-targets --all-features --locked` | red / passed | redは旧Phase、Action ID、observation v1による13件のcompile failure。greenはPyO3 panic containment test成功 |
| `cargo clippy -p quartors-python --all-targets --all-features --locked -- -D warnings` | passed | binding全target warningなし |
| `uv run maturin develop --locked` | passed | CPython 3.13向けquartors 0.2.0 editable wheelをbuild/install |
| `uv run python -m pytest` | red / passed | 初回は旧error文字列と過大な探索timeoutの2件のみ失敗。契約に合わせて修正後、Python 34件とrelease契約15件の計49件成功 |
| `cargo fmt --all -- --check` | passed | workspace全体に未整形差分なし |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | 6 package、全target・feature、warningなし |
| `cargo test --workspace --all-targets --all-features --locked` | passed | 全unit/integration/bench harness成功。Coreの明示benchmark baseline 1件だけ意図どおりignored |
| `cargo build --workspace --all-features --locked` | passed | 6 packageのdevelopment build成功 |
| `uv lock --check` | passed | lockfileを変更せず28 packageを解決 |
| `uv run ruff format --check .` | passed | Python 40 filesが整形済み |
| `uv run ruff check .` | passed | lint errorなし |
| `uv run ty check --no-progress` | passed | 公開API typing fixtureを含め型errorなし |
| `uv run maturin develop --locked` | passed | CPython 3.13向けeditable `quartors 0.2.0`を再build/install |
| `uv run python -m pytest` | passed | sandbox外。Python 34件、release契約15件の計49件成功 |
| `uv run maturin build --locked` | passed | `quartors-0.2.0-cp313-cp313-win_amd64.whl`を生成 |
| `uv run python tests/python/verify_wheel.py` | red / passed | redは旧版を含むCPython 3.13 wheel 3件の誤選択。版指定修正後はsandbox外の一時venvへ0.2.0だけをinstallし、Python 34件、公開Core/Search/Self-play/Data/Arena smoke、consumer 1件が成功 |
| `cargo +nightly fuzz run state_decode -- -runs=10000 -verbosity=0` | passed | 10,000 runs、crashなし。WindowsではVisual Studioの`clang_rt.asan_dynamic-x86_64.dll`所在を実行プロセスの探索パスへ追加。sandbox内停止の原因は製品コードではなく`STATUS_DLL_NOT_FOUND (0xc0000135)`と切り分けた |
| `cargo +nightly fuzz run safe_actions -- -runs=10000 -verbosity=0` | passed | 10,000 runs、crashなし。同じASan runtime設定を使用 |
| core → search → selfplay → data benchmark | passed | 4 Criterion targetを同一マシンで`--noplot`付き直列実行し、Python batch propertyも測定。環境、測定範囲、v1との差、refactor前後を`benches/baseline-0.2.0.md`へ記録 |
| `cargo test --doc --workspace --all-features --locked` | passed | 中核5 crateはdoc test 0件で成功。cdylibはCargoの対象外 |
| `cargo metadata --locked --no-deps --format-version 1` | passed | 6 workspace packageと全targetがversion 0.2.0で解決 |
| `cargo tree --workspace -i pyo3 --locked` / `-i numpy` | passed | PyO3とNumPyの逆依存は`quartors-python`だけ |
| `uv run python scripts/check_release_version.py --tag v0.2.0 --print-version` | passed | Cargo workspace、Cargo.lock、Python metadata、候補tagが`0.2.0`で一致 |
| `mixed-api-boundary-review` | passed | Action、shape/dtype、C連続性、所有権、read-only batch、stub、例外、GIL解放、wheel再exportに不整合なし |
| `rust-api-boundary-review` | passed | safe APIは不正状態を生成せず、unchecked遷移はcrate内限定。固定長表現、actor視点error、依存方向に不整合なし |
| `docs-quality-review` | passed after fix | 現行文書の旧shape・仮文言なし。入力errorとFAILEDの区別、仕様索引のVersion 2表示を実装・回帰試験に合わせて修正 |
| changed Markdown relative-link check | passed | README、AGENTS、benchmark/fuzz、規範仕様、公開手順、unit 018の全相対リンク先が存在 |
| `agentic-self-review` | passed | scope、diff、版、全gate、非目標を照合。未追跡・未commit差分は完了記録だけ |
| remote CI / PR / tag / publication | not run | remote write、PR、tag、公開は依頼範囲外。ローカル実装完了条件には含めず、release workへ分離 |

## 10. 先送り事項

- 強化学習モデル、checkpoint、dataset v1の変換は、意味を復元できないため本work unitでは実装しない。
- 探索ハイパーパラメータの再調整と強さ比較は、v2 benchmarkと利用側の学習結果を得た後の別work unitとする。
- tag作成、GitHub Release、TestPyPI/PyPI公開は、実装・PR取込み後に明示承認を得て別途実施する。

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を作成した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
