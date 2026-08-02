---
name: agentic-self-review
description: "この Rust/Python 混成 repo の仕様変更、実装、TDD cycle、PR 前に品質 gate、crate/PyO3/Python 境界、未実行テスト、未検証リスクを整理する self-review skill。作業完了前、handoff、PR 本文、gate 結果報告で使う。"
---

# Agentic Self Review

完了宣言ではなく、何が確認済みで何が未検証かを判断できる証拠へ圧縮する。

## Process

1. 対象 `spec/wip`、Intent Delta、non-goals、完了条件を確認する。
2. diff と `spec/initial` の明示要件を項目ごとに照合する。
3. 変更した crate、Python module、PyO3、metadata、docs、skills を分類する。
4. 実行 command と結果を evidence として記録する。未実行は `not run`、対象外は `not applicable` とする。
5. 公開文書は `docs-quality-review`、混成 API は `mixed-api-boundary-review` の findings と採否を確認する。
6. 問題がある場合は findings を先に出す。問題がなくても残る test gap を書く。

## Gates

| gate | evidence |
|---|---|
| Requirements | `AGENTS.md`、`spec/initial`、対象 work unit との照合 |
| Scope | 対象範囲、対象外、先送り、余計な変更の有無 |
| Rust | rustfmt、Clippy、対象 test、workspace build、dependency graph |
| Python | Ruff、ty、pytest、公開 import、stub、typed marker |
| Mixed package | Maturin develop/build、wheel contents、必要な consumer smoke |
| Documentation | 正本、relative links、API/metadata と説明の一致 |
| Skills | validator、他 project 固有語、実在しない command の有無 |
| Remote | CI、PR、release、公開先。対象外または未実行を区別 |

docs/skill だけの変更では製品 test を省略できるが、変更対象の link/validator/residue check は実行する。PyO3、Python 公開 API、package metadata に触れた場合は Rust/Python 双方の gate を狭い crate test で代用しない。
