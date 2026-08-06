# quartors 初期仕様

- 文書状態: Version 2
- 作成日: 2026-08-03
- 更新日: 2026-08-07
- 対象リリース: `quartors 0.2.0`

`quartors` は、ボードゲーム Quarto のルール処理、探索、自己対戦、評価対局、学習データ生成を Rust で実装し、Python パッケージとして配布するプロジェクトである。

主成果物は PyPI パッケージ `quartors` とする。強化学習モデル、学習ループ、実験管理、PettingZoo/OpenSpiel 連携は別リポジトリから `import quartors` して実装する。

## 文書一覧

- [`AGENTS.md`](../../AGENTS.md): コーディングエージェント向けの実装規約、禁止事項、検証手順
- [`rules.md`](rules.md): 採用する Quarto ルール、状態、行動、終局条件の規範
- [`api.md`](api.md): Python 公開 API と Rust 内部 API の契約
- [`architecture.md`](architecture.md): クレート構成、依存方向、探索・自己対戦・データ・PyO3 境界
- [`roadmap.md`](roadmap.md): 完了済み基盤と、複合Action・Observation v2を含む`0.2.0`の受入条件

## 実装範囲

必須の Rust クレートは次の5つである。

1. `quartors-core`
2. `quartors-search`
3. `quartors-selfplay`
4. `quartors-arena`
5. `quartors-data`

これらに加え、PyO3 による Python バインディング `quartors-python` と、Python パッケージ `quartors` の wheel-only consumer 統合までを `0.2.0` の完了条件に含める。

## 対象外

- 強化学習モデルと学習器
- PyTorch、JAX、TensorFlow への直接依存
- PettingZoo、Gymnasium、OpenSpiel への直接依存
- GPU 推論ランタイム
- 分散自己対戦
- GUI、Web UI、対局サーバー
- 完全解析、完全表、厳密な最善手保証

外部推論器との接続は、Python からニューラルネットをノード単位で呼ぶ方式ではなく、Rust がまとめた推論要求を NumPy 配列で受け渡す方式とする。
