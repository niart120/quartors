# `quartors-data` モジュール境界整理 仕様書

## 1. 概要

### 1.1 目的

Issue #12 の第3 PR として、`quartors-data` の sample と storage 実装を変更理由別のモジュールへ分割する。Rust/Python 公開 API、format v1 bytes、manifest schema、原子的 publication、固定 fixture を変えない。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| GitHub Issue #12 | data の sample、format、batch、reader、writer を責務別に分割する | https://github.com/niart120/quartors/issues/12 |
| API | Data API、配列、例外、dataset format version | `spec/initial/api.md` |
| architecture | data の責務、format v1、原子的 publication | `spec/initial/architecture.md` |
| M3 完了仕様 | reader/writer、validation、fixture の実装済み契約 | `spec/complete/unit_004/M3_QUARTORS_DATA.md` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| Rust producer | 既存 `DatasetWriter` / `TrainingSample` | 同じ shard、manifest、error、順序を生成する | 既存 path を上書きしない |
| Rust/Python consumer | 完成 dataset / 固定 fixture | 同じ sample、batch、validation 結果を得る | format v1 bytes を変えない |
| workspace 利用 crate | 既存 `quartors_data` public import | 同じ名前・型・可視性で compile/test できる | selfplay/PyO3 の経路を変えない |

## 2. 対象範囲

- `TrainingSample` と `SampleError` を `sample.rs` へ移す。
- `storage.rs` を `storage/mod.rs`、`batch.rs`、`reader.rs`、`writer.rs` へ分割する。
- manifest、checksum、I/O error、version/path 検証の共有不変条件は `storage/mod.rs` に置く。
- `lib.rs` を crate docs、private module 宣言、既存 public re-export に限定する。
- `spec/initial/architecture.md` の data 構成例を実装へ合わせる。

## 3. 対象外

- dataset format、manifest schema、版番号、fixture bytes の変更。
- reader/writer のアルゴリズム、原子的 publication、validation semantics の変更。
- Rust/Python 公開 API、例外分類、新しい依存、性能最適化。
- Issue #12 の selfplay、arena、bindings/package 分割。

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`
- `spec/complete/unit_004/M3_QUARTORS_DATA.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| crate public surface | 既存 public Rust import | 同じ型・method・error が top-level から利用できる | private module は外部公開しない |
| format compatibility | checked-in dataset-v1 / writer bytes | 論理 sample、header、record、manifest を同じ意味で扱う | version は全て不変 |
| storage lifecycle | create/append/close/open/validate | 既存の原子的確定、破損検出、保存順を維持する | reader/writer 共通 helper を重複させない |
| package consumer | Python Dataset/SampleBatch | 同じ shape/dtype/readonly と error mapping を維持 | wheel smoke で確認 |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-done | existing data tests が同じ top-level import と TrainingSample/format/storage contract を維持する | regression | unit/integration | 分割前後の `cargo test -p quartors-data --locked` が同じ全 test で成功 |
| refactor-done | fixed format v1 fixture、corruption、shard boundary、atomic completion の結果が変わらない | regression | integration | fixture、round-trip、validation の全 data test が成功 |
| refactor-done | selfplay/Python bindings が変更なしで data public surface を利用できる | regression | workspace/package | workspace、Python 28件、隔離 wheel consumer smoke が成功 |
| refactor-done | crate root、storage module、architecture の責務説明が一致する | regression | docs | `lib.rs`、sample/format/storage 5責務ファイル、architecture を照合 |

## 7. 設計メモ

Tidy decision:

- classification: structure
- action: after-green
- reason: 観測可能な format/storage behavior を変えず、既存 green test を characterization として責務を移動する。
- verification: data/fixture test、workspace gate、dependency graph、Python/package gate。

`storage/mod.rs` は manifest 型、`DatasetError`、checksum、同期書込み、format error mapping を共有する。reader / writer / batch の変更理由だけを分け、manifest と shard publication を跨ぐ抽象化は追加しない。module 間の可視性は `pub(super)` / `pub(crate)` に限定する。

Rust API boundary review、docs quality review、agentic self-review の findings はない。top-level の公開名・署名・error variant は維持し、追加した可視性は storage module 内に限定した。Cargo/Python metadata、依存、unsafe、format/encoding version、fixture bytes に差分はない。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `crates/quartors-data/src/lib.rs` | modify | crate root と既存 public re-export |
| `crates/quartors-data/src/sample.rs` | new | TrainingSample / SampleError / outcome codec |
| `crates/quartors-data/src/format_v1.rs` | unchanged | format v1 contract をそのまま利用 |
| `crates/quartors-data/src/storage/` | new | shared invariant、batch、reader、writer |
| `crates/quartors-data/src/storage.rs` | delete | storage module 配下へ移動 |
| `spec/initial/architecture.md` | modify | data の構成例を同期 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo test -p quartors-data --locked` | passed | 分割前 baseline。全 unit/integration/doc test 成功 |
| `cargo fmt --all -- --check` | passed | 差分なし |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | warning なし |
| `cargo test --workspace --all-targets --all-features --locked` | passed | 全 crate の unit/integration test と既存 benchmark smoke が成功 |
| `cargo test --doc --workspace --locked` | passed | 中核5 crate が成功。`quartors-python` は cdylib のため対象外 warning |
| `cargo build --workspace --all-features --locked` | passed | workspace build 成功 |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | MSRV gate 成功 |
| `cargo tree -p quartors-data --edges normal --locked` | passed | core、serde、serde_json、sha2 のみで PyO3/NumPy なし |
| `uv run ruff format --check .` | passed | 18 files already formatted |
| `uv run ruff check .` | passed | issue なし |
| `uv run ty check --no-progress` | passed | issue なし |
| `uv run maturin develop --locked` | passed | CPython 3.13 editable install 成功 |
| `uv run python -m pytest tests/python` | passed | 28 passed。sandbox 外で実行 |
| `uv run maturin build --locked` | passed | CPython 3.13 wheel 生成 |
| isolated wheel consumer smoke | passed | 隔離 venv で Arena/Data/Self-play を public API のみから完走 |

## 10. 先送り事項

- Issue #12 の selfplay、arena、bindings/package 分割は後続 work unit とする。

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を更新した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
