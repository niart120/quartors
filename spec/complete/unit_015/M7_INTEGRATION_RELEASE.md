# M7 統合・配布仕様書

## 1. 概要

### 1.1 目的

`quartors 0.1.0` を、リポジトリ外の Python consumer が build 済み wheel だけから利用できる状態にする。release artifact、品質証拠、公開手順を再現可能にし、production 公開直前までの M7 契約を固定する。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| user request | M7 を Agentic SDD で実施し、論理単位で commit して PR merge/cleanup まで完了する | current turn |
| roadmap | consumer fixture、release artifacts、品質 gate、受入シナリオ、出口条件 | `spec/initial/roadmap.md` M7 |
| architecture | CPython 3.13 以上の OS 別 wheel、private-free consumer、PyO3 末端配置 | `spec/initial/architecture.md` 10章、11章、13.6節 |
| M6 | 公開 API、型情報、wheel clean-install の完了境界 | `spec/complete/unit_014/M6_PYTHON_API.md` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| external consumer | build 済み wheel | Core、探索、外部 self-play、dataset、外部 Arena の一連の利用が成功する | workspace path、`quartors._native`、repo test helper、未公開 crate を参照しない |
| release maintainer | `v0.1.0` candidate | Linux/macOS/Windows、CPython 3.13/3.14 の wheel、sdist、checksum、docs、fixture を生成できる | Trusted Publisher を使い、local credential upload はしない |
| reviewer | source tree と release candidate | metadata、license、format fixture、README example、性能 baseline、safety gate の証拠を再実行できる | 未実行の公開結果を成功と記録しない |

## 2. 対象範囲

- 独立した `consumer-smoke` project と wheel-only end-to-end test。
- README の公開例を consumer test と同じ実行可能コードへ揃える。
- wheel、sdist、sdist 再 build、package contents、metadata、license の検証。
- Linux、macOS、Windows と CPython 3.13/3.14 の release wheel matrix。
- checksum、changelog、API docs、format v1 fixture を含む release artifact workflow。
- Miri または sanitizer、fuzz smoke、dependency license、benchmark baseline の再現手順と証拠。
- `spec/publishing.md` を正本とする TestPyPI/PyPI Trusted Publisher runbook。

## 3. 対象外

- 強化学習モデル、学習 loop、外部 framework 接続。
- `abi3` wheel、CPython 3.12 以下、PyPy。
- 公開 API、dataset format、observation/action encoding の変更。
- 現在の turn で明示承認されていない production tag 作成と PyPI 公開。
- 専用 benchmark runner がない状態での絶対性能値による CI fail 判定。

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/roadmap.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/complete/unit_014/M6_PYTHON_API.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| wheel-only consumer | clean environment と current-interpreter wheel | M7 acceptance scenario が public import だけで完走する | dataset は consumer の temporary path に書く |
| source artifact | repository checkout | sdist を生成し、その sdist から wheel を再構築できる | repository-local build output に依存しない |
| release bundle | version tag candidate | platform wheel、sdist、checksum、changelog、API docs、format fixture を artifact として取得できる | version/tag mismatch を拒否する |
| package contract | wheel/sdist metadata | name/version/Python/license/typed marker/native extension が正しい | `quartors 0.1.0`, Python `>=3.13`, MIT |
| safety and dependency gate | core/data と locked dependencies | Miri または sanitizer、fuzz smoke、license policy が成功する | 適用不能範囲は理由を記録する |
| performance evidence | release candidate commit | core/search/selfplay/data/Python-Rust transfer の baseline と実行条件を保存する | 絶対値を CI threshold にしない |
| publication | approved production tag | Trusted Publisher workflow だけが PyPI を更新する | 明示承認まで未実行 |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-skipped | 独立 consumer project が wheel だけから M7 acceptance scenario を完走する | new | package | red は fixture 不在で6件失敗。green は独立 fixture、README example、wheel-only clean venv acceptance。既存 M6 verifierへ接続し、追加の構造変更なし |
| refactor-done | wheel、sdist、sdist 再 build と package metadata/content 契約を検証できる | new / edge | package | red は changelog/verifier 不在。green は release wheel、拡張 sdist、sdist-only release rebuild。相対出力先を絶対化し検証器を自己完結化 |
| refactor-skipped | release workflow が全 OS/Python wheel と release bundle を生成し、版不一致と未承認公開を防ぐ | new | integration / docs | red は workflow/runbook/version guard 不在で3件失敗。green は6 wheel matrix、sdist/extras/checksum/provenance、OIDC publish、版 guard。追加の構造変更なし |
| refactor-done | safety、fuzz、dependency license、benchmark baseline の M7 証拠を再現できる | new | integration / docs | red はdata/Python transfer benchmark、baseline、Miri/license CI不在。green は対象追加と実測。Miriはproperty/fuzzと固定入力を分離し、dataの未対応Windows OS I/Oを除外 |
| refactor-skipped | 全 local gate と release acceptance を通し、M7 work unit の検証記録が完結する | regression | integration | README stale state を red で検出。local gate と GitHub CI 12ジョブが green。検証記録の更新だけで、追加の構造変更なし |

## 7. 設計メモ

- M6 の `tests/python/verify_wheel.py` は repository tests を clean venv で再利用する。M7 consumer はそれと分離し、独自の `pyproject.toml` と test だけを wheel へ向ける。
- release workflow は build と publish を分離する。pull request では artifact build/inspection、production publish は `v*` tag と GitHub environment approvalの両方を要求する。
- package version は `pyproject.toml`、Cargo workspace/binding、Python build info、tag を照合する。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `consumer-smoke/` | new | 独立 consumer project と end-to-end test |
| `tests/release/` | new | artifact、metadata、workflow、README 契約検証 |
| `scripts/` | new | release/consumer/benchmark の再現可能な検証器 |
| `.github/workflows/` | modify / new | CI の M7 gate と release artifact/publish workflow |
| `README.md`, `CHANGELOG.md`, `spec/publishing.md` | modify / new | 利用例、変更履歴、公開 runbook |
| `benches/` と対象 crate benchmark | modify | baseline と不足測定面 |
| `spec/complete/unit_015/` | new | scope、TDD、検証証拠 |

## 9. 検証

| command | result | notes |
|---|---|---|
| target tests per TDD item | passed | 各項目の red/green と refactor 判断を本表に記録済み |
| Rust/Python/package/release gates | passed | local gate と GitHub CI の結果を本表に集約済み |
| production tag / PyPI publish | not run | current-turn explicit approval がないため stop condition |
| `uv run python -m pytest tests/release/test_consumer_contract.py -q` | red | consumer fixture 不在により契約どおり6件失敗、README example 1件は成功 |
| `uv run python -m pytest tests/release/test_consumer_contract.py consumer-smoke/tests -q` | passed | 8 tests、公開 API acceptance を含む |
| `uv run ruff format --check tests/release/test_consumer_contract.py consumer-smoke/tests/test_end_to_end.py tests/python/verify_wheel.py` | passed | item 1 formatting |
| `uv run ruff check tests/release/test_consumer_contract.py consumer-smoke/tests/test_end_to_end.py tests/python/verify_wheel.py` | passed | item 1 lint |
| `uv run maturin build --locked` | passed | CPython 3.13 Windows wheel |
| `uv run python tests/python/verify_wheel.py` | passed | clean venv 34 package tests、4 M6 smoke、独立 M7 consumer acceptance |
| `uv run python -m pytest tests/release/test_artifact_contract.py -q` | red / passed | red は artifact inputs 不在で1件失敗。green は version alignment と inputs の2 tests |
| `uv run ruff format --check scripts/verify_release_artifacts.py tests/release/test_artifact_contract.py` | passed | item 2 formatting |
| `uv run ruff check scripts/verify_release_artifacts.py tests/release/test_artifact_contract.py` | passed | item 2 lint |
| `uv run ty check scripts/verify_release_artifacts.py tests/release/test_artifact_contract.py --no-progress` | passed | item 2 typing |
| `uv run maturin build --release --locked` | passed | release profile CPython 3.13 Windows wheel、CycloneDX SBOMを含む |
| `uv run maturin sdist --out target/wheels` | passed | changelog、API docs、format v1 fixtureを含む sdist |
| `uv run python scripts/verify_release_artifacts.py ...` | passed | metadata/license/typed/native/SBOMを検査し、sdistだけから release wheelを再構築 |
| `uv run python -m pytest tests/release/test_workflow_contract.py -q` | red / passed | red は workflow/runbook/version guard 不在で3件失敗。green は jobs/matrix/SHA pin/runbookと不正tagを検査する6 tests |
| `uv run ruff format --check scripts/check_release_version.py tests/release/test_workflow_contract.py` | passed | item 3 formatting |
| `uv run ruff check scripts/check_release_version.py tests/release/test_workflow_contract.py` | passed | item 3 lint |
| `uv run ty check scripts/check_release_version.py tests/release/test_workflow_contract.py --no-progress` | passed | item 3 typing |
| `uv run python scripts/check_release_version.py --tag v0.1.0 --print-version` | passed | Python/Cargo/Cargo.lock と candidate tag が0.1.0で一致 |
| workflow YAML parse | passed | `ci.yml` と `release.yml` を PyYAML safe loader で構文解析 |
| docs-quality-review | passed | runbook、workflow、roadmap、metadata の environment/tag/artifact/未公開境界を照合。relative links に不一致なし |
| `uv run python -m pytest tests/release/test_quality_evidence_contract.py -q` | red / passed | red は benchmark/policy/CI 不在で3件失敗。green は data/Python transfer、baseline/license、Miri/cargo-deny CI の3 tests |
| `cargo clippy -p quartors-data --all-targets --all-features --locked -- -D warnings` | passed | data benchmarkを含む |
| `cargo test -p quartors-data --all-targets --all-features --locked` | passed | unit/integration 18件と data benchmark harness |
| core selected Miri tests | passed | encoding/state/transitions/outcomes 16件、`-Zmiri-disable-isolation` |
| data selected Miri tests | passed | format v1 unit 4件と TrainingSample 3件、OS file I/OはWindows Miri未対応のため通常testへ分離 |
| `cargo +nightly fuzz run state_decode -- -runs=10000` | not run locally | target compile成功後、Windows LLVM sanitizer runtime不在で`STATUS_DLL_NOT_FOUND`。Ubuntu CI `Rust core fuzz smoke`で実行する |
| `C:/tmp/quartors-cargo-deny/bin/cargo-deny.exe check licenses` | passed | cargo-deny 0.19.7、`licenses ok` |
| 4 Criterion bench targets | passed | core/search/selfplay/data。実測値と条件は`benches/baseline-0.1.0.md` |
| `uv run python benches/python_transfer.py --rows 32 --iterations 10000` | passed | 32 rows、664,872 calls/s、13,330.7 MiB/s。model inferenceは測定外 |
| `cargo fmt --all -- --check` | passed | final Rust formatting |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | 6 workspace crates、全target/feature |
| `cargo test --workspace --all-targets --all-features --locked` | passed | 全 unit/integration/bench harness。coreの明示 ignored baseline 1件以外成功 |
| `cargo test --doc --workspace --all-features --locked` | passed | 中核5 crates。cdylibはdoc test対象外の既知warningのみ |
| `cargo build --workspace --all-features --locked` | passed | final workspace build |
| `cargo metadata --locked --no-deps --format-version 1` | passed | 6 packagesとdata bench targetを確認 |
| `cargo tree --workspace -i pyo3 --locked` / `-i numpy` | passed | PyO3/NumPyは`quartors-python`だけから到達 |
| `uv lock --check` | passed | Python lock同期 |
| `uv run ruff format --check .` | passed | 38 files |
| `uv run ruff check .` | passed | final Python lint |
| `uv run ty check --no-progress` | passed | package、release scripts、consumer/contract tests |
| `uv run maturin develop --locked` | passed | final editable native package |
| `uv run python -m pytest` | passed | Python 34 tests、release contract 19 tests、計53 tests |
| final release wheel/sdist/artifact verifier | passed | release build、sdist-only rebuild、metadata/license/SBOM/fixture |
| final `uv run python tests/python/verify_wheel.py` | passed | clean venv 34 tests、M6 smokes、独立M7 acceptance |
| GitHub CI run 30804655463 | passed | PR #22。Rust stable/MSRV、Miri、fuzz、dependency licenses、Python static、3 OS × Python 3.13/3.14 の計12ジョブ成功 |
| agentic-self-review | passed | scope/API/crate graph/docs/local/remote gatesを照合。product API、data/observation/action version変更なし。production公開だけを未実行として分離 |

## 10. 先送り事項

- production tag と PyPI 公開は、release PR merge 後に明示承認を得て `pypi-release` で行う。
- 専用 benchmark runner と回帰閾値は、安定した runner を用意した後の work unit とする。

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を更新した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
