# M0 リポジトリ基盤仕様書

## 1. 概要

### 1.1 目的

`quartors` の Rust workspace と Python package を、後続の M1 から M7 が同じ品質ゲートで増分開発できる状態にする。初期ファイルに残る別プロジェクト由来の設定を除き、crate、package、native module の名前と依存境界を固定する。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| user request | M0 の中途半端な既存作業を修正し、Rust/Python 混成構成と niart120 の既存リポジトリ由来の開発環境・skills を導入する | current thread |
| roadmap | workspace、6 crate、Python package、CI、bench/fuzz 配置と M0 出口条件 | `spec/initial/roadmap.md` M0 |
| architecture | crate 責務、依存方向、PyO3 を binding crate に限定する境界 | `spec/initial/architecture.md` |
| API | `quartors._native`、`quartors.__version__`、型情報の公開契約 | `spec/initial/api.md` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| Rust 開発者 | repository root で Cargo command を実行する | 6 crate を含む workspace を循環依存なしで build/test できる | 中核5 crate に PyO3 を入れない |
| Python 利用者 | 開発環境へ package を install して `import quartors` する | `quartors.__version__ == "0.1.0"` を取得できる | native module は `quartors._native` とする |
| contributor | README と CONTRIBUTING を読む | 仕様正本と実行すべき品質ゲートへ到達できる | 未実装機能を利用可能と説明しない |
| CI | pull request または main push | Rust と Python の format、lint、type、test、build を再現できる | Python 3.13/3.14 と主要3 OS を対象にする |
| coding agent | repository-local skills を選ぶ | Rust、Python、PyO3、文書、配布の境界に合う手順を使える | 他プロジェクト固有語を残さない |

## 2. 対象範囲

- Cargo workspace と中核5 crate、`bindings/quartors-python` の skeleton
- Maturin を build backend とする mixed Rust/Python package
- `python/quartors`、`py.typed`、`_native.pyi`、import smoke test
- Rust/Python の formatter、linter、type checker、test、CI
- benchmark と fuzz target の配置
- README、CONTRIBUTING、git/toolchain の基盤設定
- niart120 の既存 Rust/Python repositories を根拠にした repository-local skills の追加・テーラリング

## 3. 対象外

- M1 のゲーム状態、ルール、観測、対称変換
- M2 以降の探索、データ、自己対戦、Arena
- Python から公開する `State` などの本実装
- wheel release matrix、PyPI 公開、consumer repository 統合
- benchmark 数値や fuzz corpus の確立
- crates.io への個別 crate 公開

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/rules.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| workspace metadata | repository root の `Cargo.toml` | 固定名の6 crate が member で、循環依存がない | resolver 3、Rust 2024 |
| dependency boundary | `quartors-core` の dependency graph | PyO3、Python、NumPy が含まれない | binding crate だけが PyO3 を持つ |
| Rust skeleton | workspace build/test | 全 crate が warning なしで build/test できる | 機能 API は M1 以降 |
| Python import | Maturin が install した package | `quartors.__version__` が package version と一致する | `_native` は非公開実装 |
| static quality | repository root の品質ゲート | rustfmt、Clippy、Ruff、ty が成功する | warning を error として扱う |
| repository docs | README の仕様リンクと CONTRIBUTING の commands | 参照先が存在し、ローカル検証手順が現在の構成と一致する | 説明文の固定文字列は test しない |
| future test placement | `benches/` と `fuzz/` | M1 以降が置き場所と実行境界を判断できる | M0 では benchmark/fuzz 実装を要求しない |
| skill selection | `.agents/skills` | mixed project の仕様駆動、公開境界、文書、PyPI 配布を扱える | 各 skill validator が成功する |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-skipped | `cargo metadata` が固定名の6 crate と意図した依存方向を返し、全 workspace crate が build/test できる | new | package | red は root manifest 不在。green では6 members、仕様どおりの path dependencies、core の依存なし、全 crate build/test を確認。追加の構造変更はない |
| refactor-skipped | install 済み mixed package を `import quartors` すると版 `0.1.0` と型情報 marker を利用できる | new | integration | red は package source 不在による `ModuleNotFoundError`。green では Maturin install、公開 import、distribution version、wheel 内の `_native.pyi` / `py.typed` を確認。追加の構造変更はない |
| refactor-skipped | repository の Rust/Python formatter、linter、type checker、test が同じローカル設定で成功する | regression | package | red は Rust source の末尾空行と Ruff 0.16 が仕様書の code block を整形対象にしたこと。source/test に対象を限定して全 gate を green。追加の構造変更はない |
| refactor-skipped | CI が Rust gate と Python 3.13/3.14 の native package smoke を主要3 OSで実行する | new | package | red は workflow 不在。green では4 jobs と3 OS x 2 Python matrix、現行 Actions ref、ローカル同等 command、Rust 1.87 MSRV を確認。初回 remote run で Rust 専用 job の未使用 uv cache 保存が失敗したため、その2 job だけ cache を無効化し、再実行した全9 job が成功 |
| refactor-skipped | README の4仕様リンク、CONTRIBUTING、bench/fuzz 配置が存在し、参照先が解決できる | new | docs | red は CONTRIBUTING と配置の不在。green では README/CONTRIBUTING の relative links、4仕様、license、開発 commands、配置方針を確認。M1 前に実装可能な benchmark/fuzz harness はないため構造変更なし |
| refactor-done | 追加・更新した repository-local skills が quartors の混成境界を記述し validator を通る | regression | docs | Agentic SDD、文書品質、Rust/PyO3/Python 公開境界、PyPI 配布の4 skill を追加し、既存5 skill と UI metadata を混成構成へ更新。全17 skills の validator と他 project 固有語の残存確認が成功 |

## 7. 設計メモ

- Python package は Maturin の推奨 mixed layout に合わせて `python/quartors` に置き、native module を `quartors._native` とする。
- 0.1.0 の対応 Python は仕様と初期 metadata に合わせて 3.13 以上とする。CI は 3.13 と 3.14 を直接検査する。
- 中核 crate は Python toolchain なしでも個別に build/test できる依存境界を保つ。workspace 全体の binding build では Python 開発環境を必要とする。
- niart120 の既存 repositories は採用候補の根拠であり、quartors の仕様と Maturin 構成を優先してテーラリングする。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `Cargo.toml` | new | workspace metadata と共通依存 |
| `crates/quartors-*/` | new | 中核5 crate skeleton |
| `bindings/quartors-python/` | new | PyO3 binding crate skeleton |
| `python/quartors/` | new | Python package、stub、typed marker |
| `pyproject.toml` | modify | uv_build 由来設定を Maturin mixed package へ変更 |
| `tests/python/` | new | import/package smoke |
| `.github/workflows/ci.yml` | new | Rust/Python CI |
| `README.md`, `CONTRIBUTING.md` | new | 利用・開発入口 |
| `.gitignore`, `.gitattributes`, `.python-version`, `rust-toolchain.toml` | new | 再現可能な開発環境 |
| `benches/`, `fuzz/` | new | M1 以降の配置契約 |
| `.agents/skills/` | modify | mixed project 向け skills |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo metadata --format-version 1` | passed | 6 workspace members と循環のない resolve graph を確認した。初回だけ crates.io 取得に外部 network を使用 |
| `cargo tree -p quartors-core --locked` | passed | 出力は `quartors-core v0.1.0` のみで PyO3 を含まない |
| `cargo build --workspace --all-features --locked` | passed | 6 crate の dev build 成功 |
| `cargo test --workspace --all-targets --all-features --locked` | passed | 6 crate、0 tests、全て成功。M0 は skeleton のため unit test なし |
| `cargo fmt --all -- --check` | passed | 初回は末尾空行を検出して red、`cargo fmt --all` 後に成功 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | 全6 crate、warning なし |
| `uv lock --check` | passed | CPython 3.13.5、27 packages を lock どおり解決 |
| `uv run ruff format --check .` | passed | `spec` と `.agents` を対象外にし、Python source/test 9 files を確認 |
| `uv run ruff check .` | passed | no findings |
| `uv run ty check --no-progress` | passed | no findings |
| `uv sync --locked --dev` | passed | CPython 3.14.6 の `.venv` へ mixed project と lock 済み dev dependencies を install |
| `uv run python -c "import quartors; print(quartors.__version__)"` | passed | `0.1.0` を出力 |
| `uv run pytest tests/python` | passed | 1 passed |
| `uv run maturin build --locked` | passed | CPython 3.13 Windows wheel を生成 |
| wheel member inspection | passed | `quartors/__init__.py`、native extension、`_native.pyi`、`py.typed`、license、SBOM を確認 |
| `codex execpolicy check` | passed | Cargo fmt/Clippy と Ruff lint が allow、`maturin publish` が unmatched であることを確認 |
| CI YAML inspection | passed | PyYAML で4 jobs と `3 OS x Python 3.13/3.14` matrix を取得 |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | workspace の宣言 MSRV で全6 crate を確認 |
| `uv run maturin develop --locked` | passed | CPython 3.13.5 へ editable native package を install |
| `uv run python -m pytest tests/python` | passed | CPython 3.13.5、1 passed |
| `uv run --isolated --python 3.14 python -m pytest tests/python` | passed | CPython 3.14.6、1 passed |
| `uv run --isolated --python 3.14 maturin build --locked` | passed | CPython 3.14 Windows wheel を生成 |
| GitHub Actions run `30760747076` | passed | Rust stable、Rust 1.87 MSRV、Python static checks、Python 3.13/3.14 の Linux/macOS/Windows、全9 job が成功 |
| README / CONTRIBUTING relative link inspection | passed | README、CONTRIBUTING、bench/fuzz README の相対リンク参照先が全て存在 |
| placeholder search | passed | README、CONTRIBUTING、bench/fuzz README、unit_001 に仮テキスト用の予約語はない |
| `cargo bench` | not run | M0 は配置だけを固定し、測定対象となる core API は M1 で実装するため |
| fuzz smoke | not run | M0 は配置だけを固定し、safe API と state decode target は M1 で実装するため |
| skill validator | passed | repository-local 17 skills を `quick_validate.py` で検査し、17/17 valid |
| skill/config residue search | passed | `.agents`、`.codex`、CI、package/docs から `swbt`、`bumble`、`demi`、`ponkan` など他 project 固有語と生成時の仮テキストを除去 |
| M0 exit criteria self-review | passed | roadmap の6出口条件、対象範囲、依存境界、package、文書、実行済み gate を照合し、未解決 finding なし |

## 10. 先送り事項

- M1 で `quartors-core` の Criterion benchmark と cargo-fuzz target を実装する。M0 は配置と実行方針だけを固定する。
- M7 で wheel の OS/architecture matrix、Trusted Publisher、consumer smoke、PyPI 公開手順を完成させる。

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を更新した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
