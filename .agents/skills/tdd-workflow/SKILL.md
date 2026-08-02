---
name: tdd-workflow
description: "この Rust/Python 混成 repo の spec/wip、spec/initial、TDD Test List から Canon TDD を進める orchestration skill。ユーザが TDD、テストリスト、red/green/refactor、仕様から Rust/Python 実装への進行を求めるときに使う。"
---

# TDD Workflow

`spec-format`、`tdd-test-list`、`tdd-one-cycle`、`refactor-after-green` を接続する。

## Git context

- 変更前に branch と `git status --short` を確認する。
- default branch への直接 commit は明示指示がある場合を除き避ける。
- dirty worktree の既存変更を破棄しない。

## Workflow

1. 関連する `spec/initial/*.md` と既存 work unit を読む。
2. 作業仕様がなければ `spec-format` で作る。
3. `tdd-test-list` で Rust、Python、PyO3、package の観測面を小さい item に分ける。
4. 次の item を1つだけ選び、`tdd-one-cycle` で red/green/refactor を進める。
5. 別の振る舞いは list に追加し、現在の item に混ぜない。
6. item の test、実装、必要な refactor、work unit 更新を1つの論理 commit にする。
7. 全 item と仕様の完了条件を満たしたら `agentic-self-review` で gate と未検証範囲を監査する。
8. remote と required checks が整っている場合だけ `pr-merge-cleanup` へ進む。

## Rules

- formatter/linter の実行だけを refactor と呼ばない。
- Cargo metadata は workspace build と graph inspection、Python metadata は lock と package build を検査する。
- PyO3、Python 公開 API、stub、wheel に触れた item は Rust test だけで green にしない。
- docs item は変更対象を直接検査する機械的契約だけを test にする。
- item を完了扱いにするのは対応する検証と論理 commit が完了した後だけとする。
