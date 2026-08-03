# M6 Python API と bindings 完成仕様書

## 1. 概要

### 1.1 目的

M1 から M5 で増分実装した PyO3 binding と Python package を、`quartors 0.1.0` の公開 API 契約へ揃える。公開 import、型情報、NumPy 配列、例外、診断情報、GIL、同時呼び出し、wheel 上の実行可能性を一つの境界として検証する。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| user request | roadmap M6 を Agentic SDD で完了し、PR merge/cleanup まで進める | user request |
| roadmap | Python API、bindings、型情報、docstring、build information、GIL、error、panic containment | `spec/initial/roadmap.md` M6 |
| API | Python 公開名、型、配列、例外、スレッド契約 | `spec/initial/api.md` |
| architecture | PyO3 の末端配置、NumPy 所有権、GIL、型情報、wheel | `spec/initial/architecture.md` 10章、12章、13.6節 |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| Python consumer | `import quartors` | M6 の全公開 API、定数、例外、版・build 情報へ到達できる | `_native` を直接 import しない |
| 型検査利用者 | 公開 API だけを使う consumer source | `State.actor`、NumPy 配列、optional batch、`PathLike[str]` が契約どおり推論される | private native 型を要求しない |
| session 利用者 | 同じ session/MCTS への重複駆動 | 競合する呼び出しが `ProtocolError` になる | 待機やデッドロックにしない |
| package consumer | clean environment に wheel を install | public package の tests と consumer smoke が通る | repository path や `_native` を参照しない |

## 2. 対象範囲

- `quartors` top-level の公開 API、共通定数、例外階層。
- 公開設定型・状態・結果・進捗の型情報、docstring、`repr()`。
- `quartors._native` と Python wrapper 間の Rust error、GIL、panic containment。
- NumPy 配列の shape、dtype、C 連続性、読み取り専用または独立所有。
- `_native.pyi`、`py.typed`、公開 consumer fixture の静的型検査。
- wheel build と、wheel だけを install した環境での公開 API 検証。

## 3. 対象外

- M7 の release matrix、性能基準、PyPI 公開、公開後 consumer 検証。
- API、観測、state encoding、dataset format の意味や版番号の変更。
- 強化学習モデル、学習 loop、外部 framework 接続。
- 中核5 crate のアルゴリズム変更。

## 4. 関連 docs

- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`
- `spec/initial/rules.md`
- `AGENTS.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| public surface | top-level import | roadmap M6 の全型・関数、API の全共通定数・例外を取得できる | `DATASET_FORMAT_VERSION == 1` を含む |
| build information | `quartors.build_info()` | package version、target OS、target architecture を持つ不変の `BuildInfo` を返す | 実行環境に依存する値を import 時に推測しない |
| public typing | consumer fixture を `ty` で検査 | optional、NumPy、`PathLike[str]` の契約が private 型なしで成立する | `py.typed` と stub を wheel に含める |
| diagnostics | 公開設定・進捗・結果・session の `repr()` | 主要設定または進捗を表示し、native 内部型名に依存しない | 大きな配列や全状態を表示しない |
| concurrency | MCTS/session の同時駆動 | 競合呼び出しを `ProtocolError` で拒否する | session は単一論理所有者 |
| panic containment | Python 境界内の Rust panic | unwind を FFI 境界外へ出さず Python 側の致命的 binding error に変換する | 通常の入力エラーには使用しない |
| wheel consumer | wheel のみを install した clean environment | public import、型 marker、主要 API smoke が成功する | private module の直接利用なし |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-skipped | top-level から全必須 API、共通定数、例外、`BuildInfo` / `build_info()` を取得でき、版情報が一致する | new / regression | package | red は `BuildInfo` / `build_info()` の不足。green は native compile target、版一致、不変性、全必須名を確認。追加の構造変更なし |
| refactor-skipped | 公開 consumer fixture が optional、NumPy 配列、`PathLike[str]` を含め `ty` を通る | new | package | red は frozen property への代入を含む runtime test が静的検査で失敗。green は private import なしの `tests/typing/m6_public_api.py` と全 source/test の `ty` 成功。追加の構造変更なし |
| refactor-done | 公開オブジェクトの docstring と `repr()` が shape/dtype、主要設定、進捗を診断可能に示す | new / regression | integration | red は配列 docstring の shape/dtype 不足と session の既定 object repr。green は全16 accessor と主要 session/agent/batch を確認。repr は既存 config/progress/native batch から生成し、表示用状態の重複を避けた |
| refactor-done | `Mcts`、`SelfPlaySession`、`ArenaSession` が同時駆動を `ProtocolError` で拒否し、Rust panic が FFI 外へ unwind しない | regression / edge | PyO3 integration | red は SelfPlay の drain/finish だけが共通lockを通らない失敗。green は全駆動メソッドの競合拒否と PyO3 `PanicException` containment。SelfPlay のlock取得・解放を他メソッドと同じ形へ統一 |
| refactor-done | wheel に `py.typed` / `_native.pyi` が含まれ、wheel のみを install した clean environment で公開 API test と private-free consumer smoke が通る | new / regression | package | red は既存wheelで新M6 surface 4 testsが失敗し、再build後は公開例外のprivate module名をconsumerが検出。green は型2ファイル/native extension、clean venv 34 tests、public/selfplay/data/Arena smoke。CI も同じ検証器を再利用 |

## 7. 設計メモ

- `BuildInfo` は Python の frozen/slots dataclass とし、native extension が返す compile-target の値を wrapper で型付けする。
- panic containment は PyO3 の FFI guard を前提とし、通常の入力検証へ panic を導入しない。規範文書の例外種別が PyO3 の実際の境界動作と異なる場合は、実装を偽装せず規範文書を同期する。
- M7 の公開・性能作業は混ぜない。M6 の wheel 検証はローカル成果物を clean environment へ install するところまでとする。
- 既存の action、observation、state encoding、dataset format の意味と版番号は変更しない。公開 API への追加は `DATASET_FORMAT_VERSION` と `BuildInfo` / `build_info()` である。
- 探索・自己対戦・Arena・データ処理のアルゴリズムは変更しない。実行時の追加処理は、診断時の `repr()` 構築と `SelfPlaySession.drain_samples()` / `finish()` の非待機 lock 検査に限定する。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `spec/complete/unit_014/M6_PYTHON_API.md` | new | M6 作業単位と証拠 |
| `spec/initial/api.md` | modify | build information と panic containment の公開契約 |
| `spec/initial/architecture.md` | modify | Python 境界の実装可能な panic 契約 |
| `bindings/quartors-python/src/lib.rs` | modify | native build information |
| `python/quartors/*.py` | modify | public surface、typing、docstring、repr |
| `python/quartors/_native.pyi` | modify | native build information の型 |
| `tests/python/` | modify | M6 binding/package regression tests |
| `tests/typing/` | new | private-free typed consumer fixture |
| `.github/workflows/ci.yml` | modify | build 済み wheel の clean install 検証 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo fmt --all -- --check` | passed | final Rust formatting gate |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | final Rust lint gate |
| `cargo test --workspace --all-targets --all-features --locked` | passed | 全 workspace test、examples、bench harness。1件の明示 ignored baseline 以外成功 |
| `cargo build --workspace --all-features --locked` | passed | final workspace build gate |
| `cargo tree --workspace -i pyo3` / `cargo tree --workspace -i numpy` | passed | 両依存とも `quartors-python` のみから到達 |
| `cargo test -p quartors-python --locked` | passed | native binding crate build/test |
| `cargo metadata --locked --no-deps --format-version 1` | passed | workspace graph と6 packageを確認 |
| `uv run ruff format --check .` | passed | 28 files |
| `uv run ruff check .` | passed | final Python lint gate |
| `uv run ty check --no-progress` | passed | public source、runtime tests、private-free typed consumer fixture |
| `uv run maturin develop --locked` | passed | build information を含む editable native package を再構築 |
| `uv run python -m pytest tests/python/test_package.py -q` | passed | 3 tests、M6 public surface と build information |
| `uv run ruff format --check python/quartors/_common.py python/quartors/__init__.py tests/python/test_package.py` | passed | item 1 formatting |
| `uv run ruff check python/quartors/_common.py python/quartors/__init__.py tests/python/test_package.py` | passed | item 1 lint |
| `uv run ruff format --check tests/typing/m6_public_api.py tests/python/test_package.py` | passed | item 2 formatting |
| `uv run ruff check tests/typing/m6_public_api.py tests/python/test_package.py` | passed | item 2 lint |
| `uv run ruff format --check python/quartors tests/python/test_package.py` | passed | item 3 formatting |
| `uv run ruff check python/quartors tests/python/test_package.py` | passed | item 3 lint |
| `uv run python -m pytest tests/python/test_package.py tests/python/test_core_arrays.py tests/python/test_search.py tests/python/test_data.py tests/python/test_selfplay.py tests/python/test_arena.py -q` | passed | 28 tests、docstring/repr と責務別 Python 回帰 |
| `uv run python -m pytest tests/python/test_search.py tests/python/test_selfplay.py tests/python/test_arena.py -q` | passed | 17 tests、MCTS/self-play/Arena の競合と回帰 |
| `cargo test -p quartors-python --locked` | passed | 1 test、PyO3 FFI panic containment |
| `uv run python -m pytest tests/python` | passed | 34 tests |
| `uv run maturin build --locked` | passed | CPython 3.13 Windows wheel を再構築 |
| `uv run python tests/python/verify_wheel.py` | passed | wheel内容、clean venv install、34 tests、4 public-only consumer smokes |
| CI YAML parse | passed | `.github/workflows/ci.yml` を PyYAML で構文解析 |

## 10. 先送り事項

- M7 の release matrix、性能基準、PyPI 公開、公開後 consumer 検証。

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を更新した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
