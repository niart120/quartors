---
name: mixed-api-boundary-review
description: "この repo の Rust crate、PyO3 binding、Python package、NumPy、`.pyi`、`py.typed` を跨ぐ公開 API 境界をレビューする skill。ユーザが Python/Rust 公開 API、PyO3 変換、型情報、例外、GIL、配列 shape/dtype/所有権、native module の見直しを求めるときに使う。"
---

# Mixed API Boundary Review

Python 利用者が観測する契約から Rust へ逆向きに追跡し、型と責務が正しい層に置かれているかを確認する。

## Invariants

- 公開 import は `quartors`、native extension は非公開の `quartors._native`。
- PyO3、Python 例外、NumPy 型、GIL は `quartors-python` より内側へ漏らさない。
- `quartors-core`、`search`、`selfplay`、`arena`、`data` は Python toolchain なしで build/test できる。
- Rust panic を入力検証に使わない。原因と不正値を Python 例外へ変換する。
- 長時間の Rust 処理は GIL を解放し、GIL 保持中に worker/mutex/condition を待たない。
- ndarray の shape、dtype、C 連続性、所有権を検証する。返却配列の変更で Rust 内部状態を変えない。
- Python 公開 API、`_native.pyi`、`py.typed`、`spec/initial/api.md`、consumer test を同期する。

## Procedure

1. `spec/initial/api.md` と `architecture.md` の対象節を読む。
2. Python top-level re-export から `.pyi`、PyO3 関数、Rust API まで呼出経路を追う。
3. `cargo tree` と manifest で PyO3/NumPy の依存境界を確認する。
4. Rust 側で ownership、lifetime、error、Send/Sync、GIL 解放範囲を確認する。
5. Python 側で type、例外、配列契約、mutability、private module の露出を確認する。
6. unit、binding integration、wheel install、consumer のどの test が契約を証明するか整理する。
7. 変更後に Rust と Python の双方の gate を実行する。

## Required gates for boundary changes

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --all-features --locked
cargo build --workspace --all-features --locked
uv run ruff format --check .
uv run ruff check .
uv run ty check --no-progress
uv run maturin develop --locked
uv run python -m pytest tests/python
uv run maturin build --locked
```

未実行 gate は理由を記録し、狭い test だけで package 全体の互換性を確認済みにしない。

