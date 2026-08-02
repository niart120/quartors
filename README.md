# quartors

`quartors` は、Quarto のゲーム処理、探索、自己対戦、評価対局、学習データ処理を Rust で実装し、PyO3 を介して Python から利用するためのライブラリです。

現在は `0.1.0` に向けた開発初期段階です。公開 API の実装状況は [`spec/initial/roadmap.md`](spec/initial/roadmap.md) を参照してください。

M0 で提供する Python API は `quartors.__version__` だけです。ゲーム状態や探索の API は M1 以降で追加します。

## 仕様

- [ゲーム規則](spec/initial/rules.md)
- [公開 API](spec/initial/api.md)
- [アーキテクチャ](spec/initial/architecture.md)
- [実装ロードマップ](spec/initial/roadmap.md)

ライセンスは [MIT License](LICENSE) です。

## 開発環境

Rust stable と [uv](https://docs.astral.sh/uv/) を使用します。Python 3.13 の lock 済み開発環境を作成し、native extension を install する手順は次のとおりです。

```powershell
uv sync --locked --dev
uv run maturin develop --locked
uv run python -c "import quartors; print(quartors.__version__)"
```

品質ゲートと変更手順は [CONTRIBUTING.md](CONTRIBUTING.md) に記載しています。

