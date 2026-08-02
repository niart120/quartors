---
name: tdd-test-list
description: "この Rust/Python 混成 repo の仕様、use case、Rust/Python 公開 API、PyO3、Cargo/Python package behavior から振る舞いベースの TDD Test List を作成・更新する skill。ユーザがテストリスト、TDD item、red/green/refactor 候補を求めるときに使う。"
---

# TDD Test List

実装前に、外部から観測できる入力、状態、結果を小さい test item に分ける。

## Inputs

- `AGENTS.md`
- 関連する `spec/initial/*.md`
- 対象 work unit
- 既存 Rust/Python test と実装

## Rules

- 実装ファイル名や内部 helper だけを item にしない。
- Rust API、Python API、PyO3 変換、package metadata、error、配列契約は観測面を明示する。
- crate unit、Rust integration、Python binding、wheel/consumer のうち最小で十分な layer を選ぶ。
- docs item は relative link、frontmatter、構文、schema、生成物、doctest、実行可能な API 契約に限る。
- prose の固定文字列、見出し順、checkbox、状態語を green 条件にしない。
- 別の振る舞いを見つけたら現在の cycle に混ぜず list へ追加する。

## Status

`todo`、`red`、`green`、`refactor-done`、`refactor-skipped`、`deferred` を使う。

## Priority

1. rules と architecture の prerequisite。
2. safe API と unit test で固定できる振る舞い。
3. PyO3/Python 公開境界と package smoke。
4. Cargo/Python metadata、CI、release behavior。
