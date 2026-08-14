# quartors

`quartors` は、Quarto のゲーム処理、探索、自己対戦、評価対局、学習データ処理を Rust で実装し、PyO3 を介して Python から利用するためのライブラリです。

Rust workspaceには、勝利線を保存する盤面自己同型、actor相対正規化、代表状態列挙を提供する`quartors-solver`も含まれます。このcrateは弱解決解析用のRust APIであり、Pythonパッケージには公開しません。

公開済みの Python パッケージと配布 workflow を収録しています。公開 API と初期リリースの完了条件は [`spec/initial/roadmap.md`](spec/initial/roadmap.md)、実際の TestPyPI/PyPI 公開操作は [公開手順](spec/publishing.md) を参照してください。

ゲーム状態、探索、自己対戦、評価対局、versioned dataset は、Python の top-level API から利用できます。release matrix は Python 3.13/3.14 と Linux、macOS、Windows を対象とします。wheel-only consumer acceptance、sdist 再 build、型情報、CycloneDX SBOM、format v2 fixture の検証を release workflow で行います。

```python
import quartors

state = quartors.State.initial()
state = state.apply(quartors.Action.give_only(5))
state = state.apply(quartors.Action.place_and_give(6, 10))
assert state.board[6] == 5
assert state.observation().shape == (26, 4, 4)
assert state.action_mask().shape == (17, 17)
```

## 仕様

- [ゲーム規則](spec/initial/rules.md)
- [公開 API](spec/initial/api.md)
- [アーキテクチャ](spec/initial/architecture.md)
- [実装ロードマップ](spec/initial/roadmap.md)
- [変更履歴](CHANGELOG.md)
- [公開手順](spec/publishing.md)

ライセンスは [MIT License](LICENSE) です。

## 開発環境

Rust stable と [uv](https://docs.astral.sh/uv/) を使用します。Python 3.13 のロック済み開発環境を作成し、ネイティブ拡張を導入する手順は次のとおりです。

```powershell
uv sync --locked --dev
uv run maturin develop --locked
uv run python -c "import quartors; print(quartors.__version__)"
```

品質ゲートと変更手順は [CONTRIBUTING.md](CONTRIBUTING.md) に記載しています。
