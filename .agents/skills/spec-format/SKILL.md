---
name: spec-format
description: "この Rust/Python 混成 repo の作業仕様を spec/wip/unit_* または spec/complete/unit_* に作成、更新、完了移動する skill。ユーザが仕様、設計書、work unit、TDD Test List、spec/initial に基づく実装単位の整理を求めるとき、または spec/ 配下を扱うときに使う。"
---

# 仕様書構成様式

作業仕様を `spec/wip` / `spec/complete` で管理し、対象範囲、TDD 状態、検証、先送りを1 work unit に束ねる。

## Placement

| 状態 | path |
|---|---|
| 着手中 | `spec/wip/unit_NNN/FEATURE_NAME.md` |
| 完了済み | `spec/complete/unit_NNN/FEATURE_NAME.md` |

- `FEATURE_NAME.md` は UPPER_SNAKE_CASE にする。
- `spec/wip` と `spec/complete` の両方を確認して次の連番を選ぶ。
- 完了時は directory ごと `spec/complete` へ移す。
- `spec/initial` は初期設計の正本であり、作業完了記録に使わない。

新規作成時は `references/template.md` を完全に読み、guide comment を成果物へ残さない。

## Rules

- source、use case、対象範囲、対象外を分ける。
- 事実、推論、未検証仮説を分ける。
- TDD item は観測可能な振る舞いで書く。
- 検証には command、結果、未実行理由を残す。
- Rust、Python、PyO3、package、docs のうち変更した層に対応する gate を選ぶ。
- `pyproject.toml`、binding、Python 公開 API、wheel に触れた場合は Maturin と Python test を含める。
- Cargo metadata、CI、release workflow に触れた場合は workspace build と必要な package/release gate を含める。
- 先送り事項がなければ `none` と書く。ある場合は後続 work unit の起点になる粒度にする。

## Workflow

1. `AGENTS.md` と関連する `spec/initial/*.md` を読む。
2. 既存 work unit と実装/test を確認する。
3. 新規、更新、完了移動のどれかを決める。
4. TDD 対象は `tdd-test-list` と接続する。
5. 実装後に検証結果と checklist を更新する。
6. 全項目の証拠が揃った場合だけ `spec/complete` へ移す。
