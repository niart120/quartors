---
name: docs-quality-review
description: "この repo の README、CONTRIBUTING、spec、Rust rustdoc、Python docstring/stub、PR 本文、AGENTS.md、skills をレビューする skill。ユーザが公開文書、仕様、API 説明、文言、agent guide の追加・更新・整合確認を求めるときに使う。"
---

# Docs Quality Review

文体の好みではなく、文書の役割、仕様の正本、観測可能な完了条件、検証事実、未検証事項が読み手へ正しく伝わるかを確認する。

## Document roles

| 対象 | 役割 |
|---|---|
| `README.md` | 利用開始と現在の実装範囲への短い入口。 |
| `CONTRIBUTING.md` | 開発環境、変更手順、品質 gate。 |
| `spec/initial` | rules、API、architecture、roadmap の規範。 |
| `spec/wip` / `spec/complete` | work unit の範囲、TDD 状態、検証、先送り。 |
| Rust rustdoc | Rust 公開 API の型、error、state、feature、使用例。 |
| Python docstring / `.pyi` | Python 公開 API の型、shape、dtype、例外、所有権。 |
| `AGENTS.md` / skills | agent 向けの恒常規則と反復 workflow。 |
| PR body | 変更理由、論理単位、実行 command、結果、残リスク。 |

## Review rules

- README に作業履歴や agent 運用を置かない。詳細は正本へリンクする。
- 事実、推論、提案、未検証を分ける。未実行 command を成功と書かない。
- public API 変更では Rust、PyO3、Python re-export、stub、spec、test の同期を確認する。
- NumPy の shape、dtype、連続性、所有権は prose だけでなく実行時 test と一致させる。
- `前回`、`今回`、`一旦` など会話依存の表現と、仮テキストを残さない。
- 自然言語の固定文字列や見出し順を test にしない。relative link、frontmatter、YAML/TOML、schema、doctest、実行可能な API 契約は機械検査してよい。
- docs site や release 公開は local build だけで完了にしない。対象なら remote workflow と公開先も確認する。

## Procedure

1. diff と対象 work unit を読み、変更文書と各正本を列挙する。
2. 文書の役割に合わない内容を移動または削除する。
3. API/package/version の説明を実装、metadata、stub、test と照合する。
4. relative link と構文を機械検査する。
5. prose を読み、誇張、曖昧な完了、未検証の断定を除く。
6. 確認した対象、command、未実行理由、残る不一致を報告する。

repo-local skill を変更した場合は、対象 skill ごとに skill validator を実行する。

