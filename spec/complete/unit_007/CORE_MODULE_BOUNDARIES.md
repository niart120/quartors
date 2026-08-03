# `quartors-core` モジュール境界整理 仕様書

## 1. 概要

### 1.1 目的

Issue #12 の最初の PR として、`quartors-core` の実装を責務別モジュールへ分割する。公開 Rust/Python API、ゲーム規則、state/action/observation の符号化版、ヒープ確保のない hot path を変えない。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| GitHub Issue #12 | crate root を説明・mod 宣言・再エクスポートへ限定し、core を責務別に分割する | https://github.com/niart120/quartors/issues/12 |
| rules | State の規則、不変条件、行動と符号化の意味 | `spec/initial/rules.md` |
| architecture | core の責務と依存方向 | `spec/initial/architecture.md` |
| API | Rust と Python の公開契約 | `spec/initial/api.md` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| workspace 利用 crate | 既存の `quartors_core` public import | 型・関数・可視性が同じまま compile/test できる | `apply_unchecked` は crate 内のまま |
| Python binding | core API を使う既存 top-level package | Python の行動、例外、配列契約が変わらない | PyO3 は core へ入れない |
| hot path | legal action 列挙・状態遷移・観測符号化 | heap allocation と `State` サイズの契約を維持する | 動的 dispatch を追加しない |

## 2. 対象範囲

- `crates/quartors-core/src/lib.rs` を crate root のみにする。
- `types.rs`、`error.rs`、`state.rs`、`rules.rs`、`observation.rs`、`encoding.rs`、`symmetry.rs` へ既存実装を責務別に移す。
- `property_tests.rs` の crate-private 参照を分割後の境界へ合わせる。
- `spec/initial/architecture.md` の core 構成例を実装へ合わせる。

## 3. 対象外

- Rust/Python 公開 API、例外分類、ゲーム規則の変更。
- encoding / observation / action の版変更。
- 新しい依存、PyO3、性能最適化、crate 間の責務移動。
- Issue #12 の search 以降、bindings/package の分割。

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/rules.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/complete/unit_002/M1_QUARTORS_CORE.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| crate public surface | 既存の public Rust import | 同じ名前・型・可視性が利用可能 | 移動だけで API を変えない |
| safe state transition | 既存の合法/不正 action | 現行の state / error / terminal 観測結果を維持 | rules test と property test で回帰確認 |
| encoding and symmetry | v1 bytes、action、state | 既存の decode、observation、変換結果を維持 | version は全て不変 |
| performance boundary | `State`、legal/apply/observation | 値型サイズと allocation-free 契約を維持 | benchmark の比較は対象外、既存 smoke を実行 |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-done | existing public core integration tests が同じ `quartors_core` import と rules/encoding/symmetry 結果を維持する | regression | integration | `lib.rs` を private module 宣言と既存 public re-export に限定し、core 23件と workspace 全 target test を確認 |
| refactor-done | property test と fuzz-safe API が分割後も不変条件、32 ply 上限、panic-free を維持する | regression | unit | property test 2件、`State` サイズ、crate-private `apply_unchecked` の回帰が成功。fuzz target 自体は変更なし |
| refactor-done | workspace users と Python package が変更なしで core public surface を利用できる | regression | package | workspace build/test、Python 28件、Arena/Data/Self-play の隔離 wheel smoke が成功 |
| refactor-done | crate root と architecture の構成説明が実装のモジュール責務と一致する | regression | docs | `lib.rs`、7責務ファイル、`architecture.md` の構成例を照合 |

## 7. 設計メモ

Tidy decision:

- classification: structure
- action: after-green
- reason: Issue #12 は観測可能な振る舞いを変えない責務分割を要求する。既存の integration/property/package test を green baseline とし、移動後に同じ観測を確認する。
- verification: core test、workspace gate、Python/package gate、dependency inspection。

`State` の fields は外部には非公開のまま `pub(crate)` に限定し、rules/encoding/observation/symmetry からだけ参照する。bounded ID と `LegalActions` の内部値も同じ crate 限定可視性に留める。crate root は modules と public re-export のみとする。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `crates/quartors-core/src/lib.rs` | modify | crate docs、module 宣言、public re-export |
| `crates/quartors-core/src/{types,error,state,rules,observation,encoding,symmetry}.rs` | new | 既存実装の責務別移動 |
| `crates/quartors-core/src/property_tests.rs` | unchanged | 既存 property test を分割後もそのまま回帰 gate として使用 |
| `spec/initial/architecture.md` | modify | core の実装構成を同期 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo test -p quartors-core --locked` | passed | 23 passed、ignored benchmark 1件 |
| `cargo test --workspace --all-targets --all-features --locked` | passed | 全 crate の unit/integration test と既存 benchmark smoke が成功 |
| `cargo fmt --all -- --check` | passed | 差分なし |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | warning なし |
| `cargo test --doc --workspace --locked` | passed | 中核5 crate が成功。`quartors-python` は cdylib のため対象外 warning |
| `cargo build --workspace --all-features --locked` | passed | workspace build 成功 |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | MSRV gate 成功 |
| `cargo tree -p quartors-core --edges normal --locked` | passed | core の通常依存は自身だけで PyO3/NumPy なし |
| `uv run ruff format --check .` | passed | 18 files formatted |
| `uv run ruff check .` | passed | issue なし |
| `uv run ty check --no-progress` | passed | issue なし |
| `uv run maturin develop --locked` | passed | CPython 3.13 editable install 成功 |
| `uv run python -m pytest tests/python` | passed | 28 passed。リポジトリ規約どおり sandbox 外で実行 |
| `uv run maturin build --locked` | passed | CPython 3.13 wheel 生成 |
| isolated wheel consumer smoke | passed | 通常ユーザー環境の隔離 venv で Arena/Data/Self-play を public API のみから完走 |

## 10. 先送り事項

- Issue #12 の search、data、selfplay、arena、bindings/package 分割は後続 PR とする。

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を更新した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
