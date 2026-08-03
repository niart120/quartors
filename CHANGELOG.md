# Changelog

この文書には `quartors` の利用者から観測できる変更を記録する。

## 0.1.0 - 2026-08-03

- Quarto の状態遷移、合法手、勝敗判定、観測符号化、盤面対称変換を公開した。
- PUCT MCTS、組み込み評価器、外部 batch 推論プロトコルを公開した。
- blocking/外部推論 self-play と Arena、役割交換、決定的な seed 設定を公開した。
- format v1 の versioned dataset reader/writer と固定互換 fixture を追加した。
- Rust 実装を Python 3.13/3.14 向け `quartors` package として公開し、型情報と NumPy 配列契約を含めた。

初期版は CPython 3.13 以上を対象とし、`abi3`、強化学習モデル、学習 loop、PettingZoo、Gymnasium、OpenSpiel との接続を含まない。

