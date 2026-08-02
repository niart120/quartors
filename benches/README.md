# Benchmarks

このディレクトリは、複数 crate にまたがる benchmark の説明、実行条件、保持した baseline を置く場所です。

実行可能な Criterion target は対象 crate の `benches/` に置きます。M1 では `quartors-core` に状態サイズ、合法手列挙、状態遷移、勝利判定、観測符号化の baseline を追加します。M2 以降は探索、自己対戦、Python/Rust 間転送、dataset I/O を対応する crate または統合 harness で測定します。

結果を比較するときは、commit、toolchain、profile、OS、CPU、実行コマンド、変更前後の同一 benchmark を記録します。専用 runner がない段階では絶対時間を CI の pass/fail 条件にしません。

