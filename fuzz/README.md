# Fuzzing

このディレクトリは cargo-fuzz の targets、corpus、最小化した回帰入力を置く場所です。M1 で `state_decode` と `safe_actions` の実行可能な harness を追加しました。

初期 targets は次を対象にします。

- 任意 byte 列の state decode
- 任意 action 列の safe API への適用
- dataset header と record の読み出し（M3で追加）

fuzz target は通常の Cargo workspace member に含めず、対応する core/data test と同じ不変条件を検査します。target を変更した作業では、使用した toolchain、実行時間、corpus、crash の有無を work unit に記録します。

短時間の回帰確認は次を実行します。

```bash
cargo +nightly fuzz run state_decode -- -runs=10000
cargo +nightly fuzz run safe_actions -- -runs=10000
```

Windows MSVC では LLVM sanitizer runtime が別途必要になる。`STATUS_DLL_NOT_FOUND (0xc0000135)` で終了した場合は、使用中のMSVC toolsetにある `Hostx64/x64/clang_rt.asan_dynamic-x86_64.dll` のディレクトリを、fuzz実行プロセスのDLL探索パスへ追加する。DLLをリポジトリへ複製しない。通常のCI smokeはUbuntuで実行し、Windowsでは同じ入力境界を`quartors-core`のproperty testでも検査する。
