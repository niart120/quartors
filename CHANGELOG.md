# Changelog

この文書には `quartors` の利用者から観測できる変更を記録する。

## Unreleased

- Rust専用の`quartors-solver` crateに、勝利線を保存する32個の盤面自己同型、actor相対の状態正規化、代表状態の増分列挙を追加する。
- `1+1`から`4+1`の代表数を到達可能状態の列挙と独立なBurnside計数で検証する。

Python公開APIとAction、Observation、State、Datasetの各符号化版は変更しない。

## 0.2.0 - 2026-08-07

- `GiveOnly`、`PlaceOnly`、`PlaceAndGive` の3種類からなる公開 `Action` 値型を追加し、状態遷移、探索、自己対戦、Arenaを複合Action単位へ変更した。
- action policyと合法手maskを17×17へ拡張し、観測を残り駒planeを含む26×4×4のversion 2へ変更した。
- State encodingをversion 2、datasetをmagic `QRTSQDS2`・1,200 byte recordのformat version 2へ更新した。
- Python APIから`Phase`、`State.phase`、`legal_mask_bits`、`SampleBatch.phases`を削除し、推論応答のshapeを`(N,17,17)`に固定した。

16行動のmodel policyとdataset v1は複合Actionの同時方策へ変換できないため、互換readerや自動変換は提供しない。dataset v1はversion mismatchとして拒否する。

## 0.1.1 - 2026-08-05

- 独立した `SelfPlaySession` と `ArenaSession` の Rust 処理中に GIL を解放し、複数の Python スレッドから別々の session を並行して進められるようにした。
- 推論バッチの observation、合法手マスク、model slot を GIL 解放中に一度だけ準備し、公開配列の取得を含む並列 session 処理を短縮した。
- GitHub Release 作成時に対象 repository を明示し、検証済み release artifact の自動公開が失敗しないようにした。

公開 API、推論プロトコル、データ形式、observation/action encoding の版は変更していない。

## 0.1.0 - 2026-08-03

- Quarto の状態遷移、合法手、勝敗判定、観測符号化、盤面対称変換を公開した。
- PUCT MCTS、組み込み評価器、外部 batch 推論プロトコルを公開した。
- blocking/外部推論 self-play と Arena、役割交換、決定的な seed 設定を公開した。
- format v1 の versioned dataset reader/writer と固定互換 fixture を追加した。
- Rust 実装を Python 3.13/3.14 向け `quartors` package として公開し、型情報と NumPy 配列契約を含めた。

初期版は CPython 3.13 以上を対象とし、`abi3`、強化学習モデル、学習 loop、PettingZoo、Gymnasium、OpenSpiel との接続を含まない。
