---
name: agentic-sdd
description: "この Rust/Python 混成 repo の Agentic Spec-Driven Development を開始・継続する入口 skill。ユーザが roadmap の次の作業単位、spec/initial からの実装、spec/wip の TDD、Intent Delta、品質 gate を含む進行を求めるときに使う。"
---

# Agentic SDD

`AGENTS.md`、関連する `spec/initial/*.md`、対象の `spec/wip` を Constitution として読み、ロードマップ上の作業単位を1つだけ選ぶ。

## Bootstrap

1. `AGENTS.md` と関連する `spec/initial/*.md` を読む。
2. `spec/wip/unit_*` と `spec/complete/unit_*` を確認する。
3. branch、`git status --short`、既存 test、実装済み境界を確認する。
4. ユーザ入力から Intent Delta を抽出する。追加指示がなければ `none` とする。
5. `spec/initial/roadmap.md` の最初の未完了項目から、次の work unit を1つ選ぶ。
6. 対象 crate、Python module、PyO3 境界、non-goals、必要な gate を明示する。

開始時は次を短く提示する。

```text
Agentic SDD bootstrap:
- Constitution:
- Git context:
- Intent delta:
- Selected work:
- Non-goals:
- Gates:
```

## Implementation loop

1. 作業仕様がなければ `spec-format` で `spec/wip` に作る。
2. 観測可能な振る舞いを `tdd-test-list` で分割し、`tdd-workflow` で1項目ずつ進める。
3. red の失敗理由が対象契約と一致することを確認する。
4. green 後の構造変更だけを `tidy-first` と `refactor-after-green` で分ける。
5. Rust 公開 API は `rust-api-boundary-review`、PyO3/Python/stub を跨ぐ変更は `mixed-api-boundary-review` を使う。
6. 文書を変更した場合は `docs-quality-review` を使う。
7. 終了前に `agentic-self-review` で仕様、diff、実行済み gate、未検証範囲を照合する。

## Gate selection

- Rust だけ: rustfmt、Clippy、対象 test、workspace build。
- Python だけ: Ruff format/lint、ty、対象 pytest。
- PyO3、Python 公開 API、package metadata: Rust と Python の両 gate、Maturin develop、wheel build。
- crate graph: Cargo metadata と対象 crate の dependency inspection。
- release: M7 の runbook と `pypi-release`。現在の turn の明示承認なしに公開しない。

未選択の work unit、強化学習モデル、外部 framework 接続を同じ変更へ混ぜない。

