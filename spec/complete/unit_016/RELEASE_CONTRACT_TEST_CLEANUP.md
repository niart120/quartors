# M7 release 契約テスト整理仕様書

## 1. 概要

### 1.1 目的

Issue #24 で指摘された、README・Markdown・Python ソース・YAML 全文の特定文字列だけを確認する低価値な契約テストを整理する。実効性のある成果物検証、実行可能な consumer E2E、配列の実行時契約、YAML の構造検証は残す。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| user request | `niart120/quartors` Issue #24 の解消 | `https://github.com/niart120/quartors/issues/24` |
| M7 完了仕様 | wheel-only consumer、release artifact、品質 gate の受入面 | `spec/complete/unit_015/M7_INTEGRATION_RELEASE.md` |
| repository rule | 実効性のある振る舞いを優先し、変更対象に対応する gate を実行する | `AGENTS.md` |

Intent Delta は `none`。Issue の対象以外の製品機能、公開 API、release workflow の挙動は変更しない。

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| release maintainer | README の説明文を言い換える | 実行可能な Python 例が壊れていなければ契約テストは壊れない | 公開例の実行検証は維持する |
| consumer maintainer | standalone consumer の実際の import | `quartors._native` や repository private module の import だけを拒否する | コメント・文字列リテラルは解析対象にしない |
| release maintainer | release workflow の YAML | 必須 job、matrix、OIDC 環境、action pin、publication action を構造として検証する | YAML 全文の部分文字列検索を使わない |
| package maintainer | 公開 NumPy 配列 | shape、dtype、連続性、所有権を実行時テストで検証する | docstring の単語存在は契約にしない |

## 2. 対象範囲

- `tests/release/test_artifact_contract.py` のファイル存在・metadata 検証を残し、README・検証器ソースの固定文字列検査を削除する。
- `tests/release/test_consumer_contract.py` の standalone/private-free 検査を AST の import 検査へ置き換え、consumer E2E と README Python 例の実行を残す。
- `tests/release/test_quality_evidence_contract.py` のファイル存在検査を残し、baseline/license policy の prose 固定文字列を削除する。Miri/license の CI 契約は対象 job の steps を解析する。
- `tests/release/test_workflow_contract.py` の release workflow 契約を YAML の parsed structure に対する検証へ整理し、runbook・version guard のファイル存在と実行テストを残す。
- `tests/python/test_package.py` の docstring 単語検査を削除する。NumPy の shape、dtype、連続性、所有権は既存の実行時テストを正本とする。
- `spec/complete/unit_015/M7_INTEGRATION_RELEASE.md` の完了内容、README、workflow、製品コードは変更しない。

## 3. 対象外

- Rust crate、PyO3 binding、Python 公開 API、wheel の metadata・内容。
- `.github/workflows/ci.yml` と `.github/workflows/release.yml` の実行挙動。
- 既存の consumer E2E、artifact verifier、version guard、NumPy 配列実行時テスト。
- Issue #24 の GitHub コメント、ラベル、close 操作。

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/roadmap.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/complete/unit_015/M7_INTEGRATION_RELEASE.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| artifact contract | changelog と artifact verifier が存在する | 両ファイルの存在を検証する | README や verifier の特定行・関数名は検証しない |
| consumer private import contract | consumer test source の AST | private module の実際の import があれば失敗する | コメントや文字列リテラル中の語は無視する |
| consumer acceptance | wheel-only consumer を実行する | public API だけで M7 acceptance scenario が完走する | 既存 E2E を維持する |
| quality evidence contract | baseline、deny policy、CI parsed jobs | 必要なファイルと対象 job の step 設定が検証される | YAML 全文を検索しない |
| release workflow contract | parsed `release.yml` | job、OS/Python matrix、OIDC、environment、pinned action、publication action を検証する | `run` は対象 step の値としてだけ確認する |
| array contract | 公開 API が返す NumPy 配列 | 実際の shape、dtype、連続性、所有権が既存テストで検証される | docstring の `shape` / `dtype` 単語検査は削除する |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-skipped | artifact contract が必要ファイルの存在と metadata 整合性だけを検証し、説明文・関数名の変更で失敗しない | regression | package | `test_release_artifact_inputs_exist` の source string assertion を削除した |
| refactor-done | consumer private-free 検査が実際の import 構文だけを拒否し、public API の利用と README 例の実行を維持する | regression | package | AST の `Import` / `ImportFrom` へ置き換えた |
| refactor-done | quality evidence と CI の Miri/license 契約がファイル・parsed job・step 設定を検証する | regression | integration / docs | baseline/license prose と CI 全文検索を削除した |
| refactor-done | release workflow 契約が parsed YAML の job、matrix、OIDC、environment、action pin を検証する | regression | integration / docs | source-level action regex を parsed mapping の走査へ移した |
| refactor-skipped | 配列 shape/dtype 契約が docstring 単語ではなく既存の実行時テストにより維持される | regression | package | `tests/python/test_package.py` の低価値テストを削除した |

## 7. 設計メモ

- consumer の private-free 検査は Python `ast` で `Import` / `ImportFrom` を収集する。`from quartors import _native` も `quartors._native` として扱う。
- workflow の action pin は YAML parsed object を再帰走査して `uses` 値を集め、各 ref が 40 桁の commit SHA であることを確認する。
- CI の Miri/license 検査は `rust-miri` と `dependency-policy` の job を取得し、それぞれの `steps` 内の run/action/with を確認する。workflow 全文を対象にしない。
- 低価値なテスト削除により test case 数は減るが、実効性のある E2E、artifact、metadata、配列契約の検証能力は維持する。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `tests/release/test_artifact_contract.py` | modify | prose/source string assertions を削除 |
| `tests/release/test_consumer_contract.py` | modify | AST import 検査へ置換、重複する source-expression test を削除 |
| `tests/release/test_quality_evidence_contract.py` | modify | parsed CI step 検査とファイル存在検査へ整理 |
| `tests/release/test_workflow_contract.py` | modify | parsed YAML 構造検査へ整理、文字列存在検査を削除 |
| `tests/python/test_package.py` | modify | docstring 単語検査を削除 |
| `spec/wip/unit_016/RELEASE_CONTRACT_TEST_CLEANUP.md` | new | Issue #24 の作業仕様と検証記録 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `uv run python -m pytest` | passed | 47 tests。変更前の54 testsから、README文字列固定1件、consumer parameterized source-expression 5件、配列docstring 1件を削減した。README実行、consumer E2E、artifact、metadata、workflow、配列実行時契約は維持した |
| `uv run ruff format --check tests/release tests/python/test_package.py` | passed | 5 files |
| `uv run ruff check tests/release tests/python/test_package.py` | passed | 低価値な source string assertion を検出しない |
| `uv run ty check tests/release tests/python/test_package.py --no-progress` | passed | AST/YAML 構造走査を型検査した |
| `uv run python tests/python/verify_wheel.py`（再構築前） | failed（stale artifact） | 既存 `target/wheels` の CPython 3.13 wheel が `quartors/py.typed` を欠いていた。source の欠陥ではないことを確認し、現行 source から再構築した |
| `uv run maturin build --locked --out target/wheels` | passed | 現行 source から CPython 3.13 wheel を再構築した |
| `uv run python tests/python/verify_wheel.py` | passed | clean environment の package 33 tests、public API / self-play / data / arena smoke、consumer E2E を確認した |
| `uv run python scripts/verify_release_artifacts.py --wheel target/wheels/quartors-0.1.0-cp313-cp313-win_amd64.whl --sdist target/wheels/quartors-0.1.0.tar.gz --rebuilt-wheel-dir target/sdist-rebuilt-issue24` | passed | wheel、sdist、sdist-only wheel 再構築の metadata/content 契約を確認した |
| `git diff --check` | passed | whitespace errorなし |
| Rust gate | not applicable | Rust、PyO3、package metadata、workflow 実行挙動を変更しない |

## 10. 先送り事項

- none

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を作成した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
