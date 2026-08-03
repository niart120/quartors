# PyO3 bindings / Python package モジュール境界整理 仕様書

## 1. 概要

### 1.1 目的

Issue #12 の最終 PR として、PyO3 binding と公開 Python package を core/search/inference/data/selfplay/arena の責務別モジュールへ分割する。`quartors._native` の非公開性、top-level API、`__module__`、例外分類、型注釈、NumPy shape/dtype/連続性/readonly/ownership、GIL 解放範囲を変えない。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| GitHub Issue #12 | PyO3 bindings と公開 Python package を責務別に分割する | https://github.com/niart120/quartors/issues/12 |
| API | Python 公開 API、NumPy、例外、外部推論、dataset | `spec/initial/api.md` |
| architecture | quartors-python を依存グラフ末端とし、module 登録と公開 façade を分離する | `spec/initial/architecture.md` Python 節 |
| M1-M5 完了仕様 | 実装済み core/search/data/selfplay/arena の binding contract | `spec/complete/unit_002` から `unit_006` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| Python consumer | `import quartors` | 従来と同じ `__all__`、型、関数、例外を利用できる | `_native` を直接使わない |
| native binding | Rust result/error/array | 従来と同じ Python object/error/NumPy array を返す | 中核 crate へ PyO3/NumPy を漏らさない |
| package tooling | stub、wheel、consumer smoke | 型検査と隔離導入が従来どおり成功する | `_native.pyi` と `py.typed` を維持 |

## 2. 対象範囲

- PyO3 の core/search/inference/data/selfplay/arena 実装を同名 module へ移す。
- Python exception 登録を `error.rs`、共有 Rust import を private `prelude.rs` へ置く。
- `bindings/quartors-python/src/lib.rs` を module 登録だけに限定する。
- Python の core/search/inference/data/selfplay/arena 実装を同名 module へ移す。
- Python 内部の定数、enum、検証 helper、native exception import を `_common.py` へ置く。
- `python/quartors/__init__.py` を公開再エクスポートと `__all__` だけに限定する。
- architecture の構成例を実装へ合わせる。

## 3. 対象外

- Rust/Python 公開 API、native symbol、stub signature、例外階層の変更。
- NumPy 配列の shape、dtype、C連続性、readonly、ownership の変更。
- GIL 解放範囲、lock、session protocol、dataset format の変更。
- version、package metadata、依存、release 設定の変更。

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`
- `python/quartors/_native.pyi`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| top-level surface | `quartors.__all__` と公開 import | 分割前と同じ名前を返す | 実装 module は追加してよい |
| object identity metadata | 公開 class/function | `__module__ == "quartors"` を維持する | native exception の既存 module も維持 |
| native registration | `import quartors._native` を package 内で実行 | 従来と同じ class/function/exception を登録する | 利用例には公開しない |
| arrays/errors/GIL | 全 Python tests | shape/dtype/readonly/error/concurrency contract を維持する | 29件で回帰確認 |
| installed wheel | fresh venv | top-level API だけで arena/data/selfplay smoke が成功する | source tree へ依存しない |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| green | PyO3 crate が責務別 module から従来 native symbol を登録する | regression | binding | `cargo check -p quartors-python --all-targets --locked` 成功 |
| green | Python top-level API が分割後も全 29 tests を通す | regression | package | binding 再構築後 pytest 成功 |
| green | ruff/ty が新 module と既存 stub の整合を確認する | regression | static | format/lint/type 成功 |
| green | workspace/MSRV と wheel consumer が分割後も成功する | regression | workspace/package | Rust 全 gate、Rust 1.87、隔離 wheel smoke 成功 |
| refactor-done | architecture、crate root、package root の責務説明が一致する | regression | docs | root を登録・再エクスポートに限定し architecture と同期 |

## 7. 設計メモ

Tidy decision:

- classification: structure
- action: after-green
- reason: 既存 Rust/Python tests を characterization とし、公開境界を変えず実装だけを移動する。
- verification: binding check、Python tests、workspace/MSRV、stub/static、wheel consumer smoke。

Python の公開 object は実装 module へ移るが、`set_public_module()` で `__module__ = "quartors"` を明示する。PyO3 class は引き続き `module = "quartors._native"` とする。`_native.pyi` の signature は変更しない。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `bindings/quartors-python/src/lib.rs` | modify | module 登録のみ |
| `bindings/quartors-python/src/{core,search,inference,data,selfplay,arena,error,prelude}.rs` | new | native binding 責務 |
| `python/quartors/__init__.py` | modify | 公開再エクスポートと `__all__` |
| `python/quartors/{core,search,inference,data,selfplay,arena,_common}.py` | new | 公開実装と private 共通定義 |
| `spec/initial/architecture.md` | modify | binding/package 構成例を同期 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo check -p quartors-python --all-targets --locked` | passed | 分割後 native binding compile 成功 |
| `uv run ruff format --check .` / `uv run ruff check .` / `uv run ty check --no-progress` | passed | 新規 Python module と既存 stub の静的 gate 成功 |
| `uv run maturin develop --locked` / `uv run python -m pytest tests/python` | passed | 分割後 binding で29件成功。責務別 module と top-level の object identity も確認 |
| `cargo fmt --all -- --check` | passed | Rust formatting 成功 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | warning なし |
| `cargo test --workspace --all-targets --all-features --locked` | passed | workspace 全 target 成功。既存 ignored benchmark baseline 1件のみ |
| `cargo test --doc --workspace --locked` | passed | 中核5 crate 成功。`cdylib` は Cargo の仕様により doc test 対象外 |
| `cargo build --workspace --all-features --locked` | passed | workspace build 成功 |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | MSRV 成功 |
| `cargo tree -p quartors-python --edges normal --locked` | passed | PyO3/NumPy は依存グラフ末端の `quartors-python` に限定 |
| `uv run maturin build --locked` | passed | CPython 3.13 wheel を生成。責務別 module、`_native.pyi`、`py.typed` の同梱を確認 |
| fresh venv wheel consumer smoke | passed | Arena、Data fixture、Self-play dataset の3 smoke 成功 |

公開 API、native symbol、例外階層、stub、package metadata、依存、version、dataset format、action/observation/state encoding は変更していない。NumPy の配列契約、GIL 解放範囲、session protocol は既存回帰試験で維持を確認した。構造変更のみで hot path の処理は変えておらず、性能への影響はない。

## 10. 先送り事項

- none

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を更新した
- [x] 検証結果または未実行理由を記録した
- [x] package / public API に触れる gate を記録した
