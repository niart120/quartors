# quartors への貢献

## 前提環境

- Rust stable。workspace の最小対応版は Rust 1.87
- uv 0.11.21 以上
- CPython 3.13 または 3.14

repository root で lock 済み環境を作成します。

```powershell
uv sync --locked --dev
uv run maturin develop --locked
```

## 変更手順

1. [`AGENTS.md`](AGENTS.md) と変更対象に対応する [`spec/initial`](spec/initial/README.md) の正本を読む。
2. 対応する `spec/wip/unit_*` に対象範囲、対象外、TDD Test List、検証を記録する。
3. 失敗するテストまたは再現手順を確認し、最小範囲で実装する。
4. green 後の構造変更を振る舞い変更と分ける。
5. 対応する品質ゲートを実行し、work unit に結果を記録する。

仕様と実装が異なる場合は、既存実装を暗黙の正解にせず、優先順位に従って仕様または実装を先に修正します。

## 必須ゲート

Rust:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --all-features --locked
cargo build --workspace --all-features --locked
```

Python と native package:

```powershell
uv lock --check
uv run ruff format --check .
uv run ruff check .
uv run ty check --no-progress
uv run maturin develop --locked
uv run python -m pytest tests/python
uv run maturin build --locked
```

変更していない層の高コストなゲートは省略できます。省略したコマンドと理由を work unit と PR 本文へ記録してください。Python 公開 API、PyO3、wheel に触れた変更では Python/native package のゲートを省略できません。

## ベンチマークと fuzzing

- benchmark の配置と記録方法は [`benches/README.md`](benches/README.md) に従う。
- fuzz target の配置と smoke 実行境界は [`fuzz/README.md`](fuzz/README.md) に従う。
- 測定結果なしに unsafe、複雑なキャッシュ、低水準最適化を追加しない。

## Pull Request

PR 本文には変更理由、関連する work unit、論理変更単位、実行したコマンドと結果、未実行理由、残る制約を記載します。無関係な整形や名称変更を機能変更へ混ぜないでください。
