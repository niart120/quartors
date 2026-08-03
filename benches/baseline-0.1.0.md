# `0.1.0` benchmark baseline

この baseline は M7 release candidate の相対比較用である。専用 runner の測定ではないため、絶対値を CI の pass/fail 閾値には使わない。

## 実行条件

- source: この baseline を追加する item 4 diff。親 commit `45acbb5`
- date: 2026-08-03
- OS: Windows 11 build 26200、x86_64
- CPU: AMD Ryzen 9 9950X3D 16-Core Processor
- Rust: rustc 1.96.1 (`31fca3adb`)、LLVM 22.1.2、`x86_64-pc-windows-msvc`
- Python: CPython 3.13.5
- profile: Criterion release / Maturin development extension

## コマンドと結果

Criterion は次の4コマンドを `--noplot` 付きで実行した。値は各測定の推定区間である。

| surface | benchmark | time / throughput |
|---|---|---|
| Core | `state/legal_actions` | 4.1833–4.4358 ns |
| Core | `state/apply_legal` | 6.1763–6.3117 ns |
| Core | `state/winning_placement` | 8.7117–8.7550 ns |
| Core | `state/observation_v1` | 10.115–10.525 ns |
| Search | `mcts_uniform_100_simulations_node_arena` | 35.960–36.473 µs |
| Search | `simulation_scaling/64_simulations_993_nodes` | 22.587–22.826 µs |
| Search | `rollout_evaluator_32_leaf_rollouts` | 21.505–21.576 µs |
| Self-play | `blocking_uniform_games/concurrent_1` | 538.05–542.52 µs / 8 games |
| Self-play | `blocking_uniform_games/concurrent_4` | 289.11–290.65 µs / 8 games |
| Self-play | `external_uniform_session/max_batch_32` | 497.26–499.25 µs / 8 games |
| Data | `dataset_write_v1/256_samples_4_shards` | 9.6203–10.124 ms、25.285–26.610 Ksample/s |
| Data | `dataset_read_v1/open_iter_256_samples` | 573.06–598.36 µs、427.84–446.73 Ksample/s |
| Data | `dataset_read_v1/deep_validate_256_samples` | 123.70–125.74 µs、2.0360–2.0696 Msample/s |

```powershell
cargo bench -p quartors-core --bench core --locked -- --noplot
cargo bench -p quartors-search --bench search --locked -- --noplot
cargo bench -p quartors-selfplay --bench selfplay --locked -- --noplot
cargo bench -p quartors-data --bench data --locked -- --noplot
```

Python/Rust transfer は次のコマンドで、32 row の `InferenceBatch` から observation、action mask、model slot の所有配列を各10,000回生成した。

```powershell
uv run python benches/python_transfer.py --rows 32 --iterations 10000
```

| rows | iterations | elapsed | calls/s | transferred MiB/s |
|---:|---:|---:|---:|---:|
| 32 | 10,000 | 0.0150405 s | 664,872 | 13,330.7 |

この値は小さい同一 batch の配列生成と Rust/Python 間コピーだけを測る。self-play の進行、model inference、Python 側の policy/value 生成は含まない。
