# Fuzzing

このディレクトリは cargo-fuzz の targets、corpus、最小化した回帰入力を置く場所です。M0 では配置だけを固定し、実行可能な harness は M1 で safe API と state decode が実装された後に追加します。

初期 targets は次を対象にします。

- 任意 byte 列の state decode
- 任意 action 列の safe API への適用
- dataset header と record の読み出し

fuzz target は通常の Cargo workspace member に含めず、対応する core/data test と同じ不変条件を検査します。target を変更した作業では、使用した toolchain、実行時間、corpus、crash の有無を work unit に記録します。

