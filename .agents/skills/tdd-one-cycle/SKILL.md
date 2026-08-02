---
name: tdd-one-cycle
description: "この Rust/Python 混成 repo の TDD Test List から1項目だけを選び、red、green、必要な refactor まで進める skill。ユーザが TDD の1 cycle、Rust/Python test 1項目、red/green/refactor を求めるときに使う。"
---

# TDD One Cycle

## Preconditions

- 対象 item、観測面、non-goals が1つに絞られている。
- 関連 spec と既存実装を読んでいる。
- branch と worktree 状態を確認している。

## Cycle

1. 対象契約を最小 layer の test または再現 command で red にする。
2. 失敗理由が欠けている振る舞いと一致することを確認する。
3. 最小の実装で同じ test を green にする。
4. 変更層に応じた静的 gate を実行する。
5. 必要なら `refactor-after-green` を使い、同じ test で振る舞い不変を確認する。
6. work unit の status、command、結果、未実行理由を更新する。
7. test、実装、spec 更新を1つの論理 commit にする。

## Gate examples

- Rust: 対象 `cargo test -p <crate>`、rustfmt、Clippy。
- Python: 対象 pytest、Ruff、ty。
- PyO3/package: Rust/Python 双方、Maturin develop、必要な wheel smoke。
- metadata/docs: Cargo metadata、lock check、relative link、validator など対象を直接検査する command。
