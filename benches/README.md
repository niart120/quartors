# Benchmarks

このディレクトリは、複数 crate にまたがる benchmark の説明、実行条件、保持した baseline を置く場所です。

実行可能な Criterion target は対象 crate の `benches/` に置きます。`quartors-core` は状態サイズ、合法手列挙、状態遷移、勝利判定、観測符号化、`quartors-search` は MCTS と rollout、`quartors-selfplay` は blocking/外部 session、`quartors-data` は version 1 dataset I/O を測定します。`benches/python_session_threads.py` は、公開推論バッチの配列取得を含むSelf-play/Arena sessionを逐次実行とPythonスレッド並列で比較します。`benches/python_transfer.py` は、準備済みの1 batchから3個の公開配列を取得するPython propertyの速度だけを測定します。

結果を比較するときは、commit、toolchain、profile、OS、CPU、実行コマンド、変更前後の同一 benchmark を記録します。専用 runner がない段階では絶対時間を CI の pass/fail 条件にしません。

初期 release candidate の保持値は [`baseline-0.1.0.md`](baseline-0.1.0.md) に記録しています。
