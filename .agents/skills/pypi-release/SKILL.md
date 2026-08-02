---
name: pypi-release
description: "quartors の PyPI/TestPyPI release を計画・実行する workflow skill。ユーザが Python package の版更新、wheel/sdist、release PR、v* tag、Trusted Publisher、公開後 consumer smoke、PyPI 公開を求めるときに使う。"
---

# PyPI Release

`spec/publishing.md` を release runbook の正本とし、`spec/initial/roadmap.md` M7 の完了条件を満たす場合だけ進める。

## Preconditions

1. `spec/publishing.md`、publish workflow、`pyproject.toml`、`Cargo.toml`、`Cargo.lock`、`uv.lock` を読む。
2. candidate version が Python distribution、binding crate、tag、stub/build information と一致することを確認する。
3. required CI、主要 OS/Python wheel、sdist、license、SBOM、consumer smoke の証拠を確認する。
4. TestPyPI/PyPI の Trusted Publisher と対象 workflow environment を確認する。
5. `agentic-self-review` で未実行 gate と既知の制約を整理する。

## Stop conditions

- `spec/publishing.md` または publish workflow がない。
- M7 の wheel/consumer gate が未完了。
- worktree が dirty、default branch と remote が同期していない、required CI が失敗している。
- candidate version/tag が既存 release と衝突する。
- 現在の turn で production tag または PyPI 公開の明示承認がない。

local `twine upload` や手元の credential で停止条件を迂回しない。公開書込みは Trusted Publisher workflow を使う。

## Execution

1. release branch/PR を通常の `pr-merge-cleanup` で取り込む。
2. merge commit と candidate version を再確認する。
3. 明示承認後に release tag と publish workflow を実行する。
4. PyPI の version、files、checksums、yanked 状態を確認する。
5. clean environment の別 consumer で `quartors._native` を直接使わず smoke test を実行する。
6. tag、GitHub Release、workflow run、PyPI URL、consumer result、残る platform gap を報告する。

