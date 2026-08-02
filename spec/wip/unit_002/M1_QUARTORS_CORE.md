# M1 `quartors-core` 仕様書

## 1. 概要

### 1.1 目的

Quarto の規則、状態遷移、観測、盤面対称性を `quartors-core` の安全な値型 API として実装し、同じ行動 ID と観測契約を Python から利用可能にする。合法な公開操作から不正状態を作れず、探索のホットパスが固定長データだけで動く境界を M1 で固定する。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| user request | roadmap の M1 を Agentic SDD に沿って実施し、適宜 commit する | current thread |
| roadmap | M1 の型、規則、符号化、診断、試験、性能、Python 増分 binding、出口条件 | `spec/initial/roadmap.md` M1 |
| rules | Quarto の行動主体、行動 ID、合法手、勝利、終局、不変条件、盤面対称性 | `spec/initial/rules.md` |
| API | Rust core API と Python `State`、配列、例外、版番号の公開契約 | `spec/initial/api.md` Core API |
| architecture | core の責務、固定長状態、newtype、依存方向、性能条件 | `spec/initial/architecture.md` core 節 |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| Rust 利用 crate | 初期状態と `Action` | 合法手だけを適用し、規則どおり次状態または具体的エラーを得る | core は Python、探索、I/O に依存しない |
| 探索実装 | 検証済み合法手 | 固定長状態を確保なしで複製・遷移・観測符号化できる | `State <= 32 bytes`、safe Rust |
| Python 利用者 | top-level `quartors.State` | 1ゲームを終局まで進め、状態、合法手、観測、render を取得できる | `_native` を直接使わない |
| データ・学習境界 | 状態、対称変換、版番号 | Rust/Python で action ID、board ID、observation v1 が一致する | 意味変更は版番号を上げる |
| 保守者 | 任意の合法列・任意 byte/action 入力 | 不変条件を維持し、safe API と decode が panic しない | 不正入力を黙って補正しない |

## 2. 対象範囲

- `Player`、`Phase`、`Piece`、`Position`、`Action`、`Outcome`、`LegalActions`、`BoardSymmetry`、`State` と domain error
- 初期状態、SELECT/PLACE 合法手、actor/phase 遷移、勝利・引き分け・終局
- `State::validate()`、board 読出し、人間向け render、固定長 state encoding v1
- observation v1、action mask、8盤面対称変換、PLACE action 変換
- property test、fuzz smoke、Criterion benchmark と `State` サイズ・確保なし境界
- M1 の Python `State`、enum、定数、例外、`transform_action()`、`encode_states()` と型 stub
- Maturin wheel から top-level API だけで1ゲームを完走する試験

## 3. 対象外

- MCTS、評価器、探索木、訪問回数変換
- dataset reader/writer、自己対戦、Arena
- 強化学習モデル、外部 framework、Python callback
- 盤面以外の駒属性対称性
- M2 以降の Python 公開型
- 性能目標値の設定。M1 では再実行可能な基準測定を保存する

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/rules.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| bounded value types | `0..15` または範囲外整数 | 有効値だけ `Piece`、`Position`、`Action` を構築できる | 生の整数を状態遷移へ渡さない |
| initial/legal state | first selector | 指定 actor の SELECT、16合法手、空盤面、ply 0 | P0 が既定の Python 値 |
| phase transition | 合法な SELECT/PLACE | SELECT だけ actor が交代し、PLACE 後は同 actor が SELECT | 元状態は不変 |
| illegal action | 再選択、使用位置、終局、範囲外 | 状態を変更せず原因と action を含む error | panic や代替手なし |
| terminal outcome | 10勝利列または満杯非勝利盤面 | 配置 actor の勝利または draw、合法手0 | 最大32 action |
| observation v1 | 非終局 state | 固定長160値を10チャネル契約どおり符号化 | 終局は `TerminalState` |
| symmetry | state/action と8変換 | 盤面と PLACE 位置を同じ座標規則で変換し逆変換で復元 | SELECT action は不変 |
| state encoding v1 | valid state または任意 byte列 | 24 byte の規定形式で往復し、不正値を明示拒否 | panic しない |
| Python State | top-level public API | tuple/NumPy の shape、dtype、所有権を契約どおり返す | native module は非公開 |
| batch encoding | 非終局 State 列 | `(N,10,4,4)` float32 と `(N,16)` bool | terminal 混在時は部分結果なし |
| diagnostics/performance | valid state | validate と render を提供し、State 32 byte以下、hot path無確保 | benchmark を保存 |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-skipped | 範囲制約型と初期状態が固定 ID、指定 first selector、16個の SELECT 合法手を公開する | new | unit | red は未実装 import の compile failure。green は3 tests。`LegalActions` は `u16` bit iterator、`State` は固定長値型で責務重複がないため追加 refactor なし |
| refactor-skipped | SELECT/PLACE の合法適用が actor、phase、selected piece、remaining mask、board、ply を規則どおり遷移し、不正手を具体的に拒否する | new | unit | red は未実装 API の compile failure。green は公開3 testsとchecked/unchecked一致の内部test。phase別処理が小さく独立しており追加refactorなし |
| refactor-skipped | 全10列・4属性の0/1で勝利し、非勝利列を除外し、満杯非勝利を draw、終局後を合法手0にする | new | unit | red は`returns`未実装のcompile failure。green は10列 x 4属性 x 2値、非勝利、draw、視点値の4 tests。勝利判定は1 pure helperで重複がなく追加refactorなし |
| refactor-skipped | 8盤面対称変換が状態と PLACE action を同じ規則で写し、逆変換で復元し、SELECT action は変えない | new | unit | red は変換API未実装のcompile failure。green は全16位置、状態往復、合法手写像の3 tests。座標変換を`Position`へ集約済みで追加refactorなし |
| refactor-done | observation v1、action mask、board、render、24 byte state encoding v1 が規定の値と版契約を満たす | new | unit | red は符号化API未実装のcompile failure。green はchannel、対称写像、24 byte往復・破損拒否、terminal、renderの6 tests。self-reviewでRust規範シグネチャとの差を検出し、caller-owned出力buffer方式へ修正して同じtestsを再確認 |
| refactor-skipped | 任意の合法行動列が不変条件と32 action上限を保ち、任意 byte/action 入力が panic せず、core benchmark を実行できる | new | integration | red は`proptest`未導入のcompile failure。green は1000 property cases、State 32 byte以下、4 benchmark、2 fuzz targets。固定長実装で重複がなく追加refactorなし。Windows fuzz実行はsanitizer DLL不足のためUbuntu CI smokeを追加 |
| refactor-skipped | Python top-level `State` と enum/定数/例外が Rust と同じ ID・遷移を公開し、1ゲームを終局まで進められる | new | integration | red はtop-level `State`欠落のcollection error。green は定数/IntEnum、不変State、例外、32 ply drawの4 tests。private native値とpublic enum変換の責務が分離済みで追加refactorなし |
| refactor-done | Python の observation、action mask、対称変換、batch encode が shape/dtype/contiguous/terminal error 契約を満たし wheel でも動く | new | package | red はNumPy runtime依存欠落のcollection error。green は配列所有権、shape/dtype/C連続、対称変換、batch/terminalの4 testsと隔離wheel smoke。PyO3 batch戻り型をaliasへ分離して同じtestsを再確認 |

## 7. 設計メモ

- `State` の公開 field は持たず、board は `[u8; 16]` と空き sentinel で保持する。
- `Action` は phase 非依存の `0..15` newtype とし、`Piece` と `Position` も同じ範囲を独立に保証する。
- 終局時も内部診断と encoding のため最後の actor/phase は保持してよいが、公開 `actor()` / `phase()` は `None` を返す。
- `State::validate()` と state decode は不正状態の理由を返す。通常の遷移で panic を使わない。
- Python 配列は Python 所有の新規連続バッファとし、Rust State の内部メモリを貸し出さない。
- fuzz は通常 CI で再現可能な corpus smoke を必須とし、長時間 fuzz は補助 gate とする。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `crates/quartors-core/Cargo.toml` | modify | test、property、benchmark 依存と target |
| `crates/quartors-core/src/` | modify/new | 型、状態、規則、観測、対称性、encoding |
| `crates/quartors-core/tests/` | new | property と公開 API 統合試験 |
| `benches/` | modify/new | M1 core Criterion benchmark |
| `fuzz/` | modify/new | state decode と safe action sequence target |
| `bindings/quartors-python/` | modify | M1 PyO3/NumPy binding |
| `python/quartors/` | modify | top-level re-export、例外、stub |
| `tests/python/` | modify/new | M1 public API、array、wheel smoke |
| `spec/wip/unit_002/` | new | M1 作業記録 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo fmt --all -- --check` | passed | workspace全体に差分なし |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | core、benchmark、PyO3/NumPy bindingを含めwarningなし |
| `PROPTEST_CASES=1000 cargo test --workspace --all-targets --all-features --locked` | passed | core unit/integration 19件、property 2項目を各1000 cases、benchmark harness、他5 crateを確認。明示実行benchmark 1件だけignore |
| `cargo test --doc --workspace --locked` | passed | coreを含む5中核crate。cdylibはdoc test対象外のwarningのみ |
| `cargo build --workspace --all-features --locked` | passed | 6 workspace crateのdev build成功 |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | 宣言MSRVでNumPy、property、benchmarkを含む全target成功 |
| `cargo tree -p quartors-core --edges normal --locked` | passed | 出力は`quartors-core`だけでPyO3/NumPy/search/data依存なし |
| source inspection of `legal_actions` / `apply_unchecked` | passed | `u16`、固定配列、値copy、bit走査だけで構成し、heap確保APIを呼ばない。`State` 32 byte上限はconst assertionとtestで固定 |
| `cargo bench -p quartors-core --bench core --locked -- --warm-up-time 0.1 --measurement-time 0.2 --sample-size 10` | passed | Windows release基準: legal 3.93 ns、validated apply 6.43 ns、winning placement 7.38 ns、observation 21.57 ns。絶対値はgateにしない |
| `cargo test -p quartors-core --release criterion_baseline_for_apply_unchecked -- --ignored --nocapture` | passed | crate-private methodを公開せず直接測定し、Windows release基準4.87 ns |
| `cargo +nightly fuzz build state_decode` / `safe_actions` | passed | cargo-fuzz 0.13.2、nightly、Windows MSVCで2 targetのrelease build成功 |
| `cargo +nightly fuzz run state_decode -- -max_total_time=5` | environment blocked | WindowsにLLVM sanitizer DLLがなく`STATUS_DLL_NOT_FOUND`。`--sanitizer none`もMSVC coverage symbol未解決。target固有crashではない |
| Ubuntu CI `cargo +nightly fuzz run state_decode/safe_actions -- -runs=10000` | not run | CI jobとYAML構文は追加・検査済み。remote実行前のためM1 fuzz出口条件は未証明 |
| `uv lock --check` / `uv sync --locked --dev` | passed | NumPy 2.5.1を含むlock済み28 packages |
| `uv run ruff format --check .` / `uv run ruff check .` / `uv run ty check --no-progress` | passed | Python実装、stub、testの11 files、no findings |
| `uv run maturin develop --locked` | passed | CPython 3.13へ最終native bindingをeditable install |
| `uv run python -m pytest -p no:cacheprovider tests/python` | passed | State 4、NumPy/対称/batch 4、package 1の計9 tests |
| `uv run maturin build --release --locked` | passed | CPython 3.13 release wheel生成 |
| `uv run --isolated --python 3.14 maturin build --release --locked` | passed | CPython 3.14 release wheel生成 |
| CPython 3.13/3.14 isolated wheel smoke | passed | top-level State、apply_many、board ID、observation shape、bool mask、versionをprivate moduleなしで確認 |
| wheel member inspection | passed | `__init__.py`、native extension、`_native.pyi`、`py.typed`、METADATAを確認 |
| CI YAML inspection | passed | 既存4 jobsとUbuntu `rust-fuzz` job、計5 jobsをPyYAMLで読出し |

## 10. 未完了事項

- Ubuntu CI の `state_decode` と `safe_actions` を各10000 runs実行し、crashなしを確認する。ローカルWindowsではtarget buildまで成功したが、sanitizer runtime不足により実行結果を代替できない。

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を更新した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
