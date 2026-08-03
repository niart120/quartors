# quartors

`quartors` は、Quarto のゲーム処理、探索、自己対戦、評価対局、学習データ処理を Rust で実装し、PyO3 を介して Python から利用するためのライブラリです。

現在は `0.1.0` に向けた開発段階です。公開 API の実装状況は [`spec/initial/roadmap.md`](spec/initial/roadmap.md) を参照してください。

M1からM5のゲーム状態、探索、自己対戦、評価対局、versioned dataset は、Python の top-level API から利用できます。M6の公開API全体の最終監査とM7の配布準備は未完了です。

```python
import quartors

state = quartors.State.initial()
state = state.apply(5).apply(6)
assert state.board[6] == 5
assert state.observation().shape == quartors.OBSERVATION_SHAPE
```

## 仕様

- [ゲーム規則](spec/initial/rules.md)
- [公開 API](spec/initial/api.md)
- [アーキテクチャ](spec/initial/architecture.md)
- [実装ロードマップ](spec/initial/roadmap.md)

ライセンスは [MIT License](LICENSE) です。

## 開発環境

Rust stable と [uv](https://docs.astral.sh/uv/) を使用します。Python 3.13 のロック済み開発環境を作成し、ネイティブ拡張を導入する手順は次のとおりです。

```powershell
uv sync --locked --dev
uv run maturin develop --locked
uv run python -c "import quartors; print(quartors.__version__)"
```

品質ゲートと変更手順は [CONTRIBUTING.md](CONTRIBUTING.md) に記載しています。
