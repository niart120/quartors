# `0.2.0` compound Action / observation v2 benchmark

この測定は、17×17 Action、26-plane観測、dataset v2を実装した `unit_018` の保持値である。絶対値をCIの合否閾値には使わない。

## 実行条件

- source: commit `3cd5ab8` と、それ以前の `unit_018` 実装commit
- date: 2026-08-07
- OS: Windows 11 build 26200、x86_64
- CPU: AMD64 Family 26 Model 68 Stepping 0（AMD Ryzen 9 9950X3D）
- Rust: rustc 1.96.1 (`31fca3adb`)、LLVM 22.1.2、`x86_64-pc-windows-msvc`
- Python: CPython 3.13.5
- profile: Criterion release / Maturin development extension
- fixed sizes: inference input 1,954 byte/row、inference response 1,160 byte/row、dataset record 1,200 byte
- invariants: Stateは32 byte以下、StateV2 encodingは24 byte

## Criterion結果

次の4コマンドをCore、Search、Self-play、Dataの順に`--noplot`付きで実行した。値はCriterionの推定区間である。

```powershell
cargo bench -p quartors-core --bench core --locked -- --noplot
cargo bench -p quartors-search --bench search --locked -- --noplot
cargo bench -p quartors-selfplay --bench selfplay --locked -- --noplot
cargo bench -p quartors-data --bench data --locked -- --noplot
```

| surface | benchmark | time / throughput |
|---|---|---|
| Core | `state/legal_actions_initial` | 32.942–33.256 ns |
| Core | `state/legal_actions_maximum_branching` | 807.10–821.66 ns |
| Core | `state/apply_legal` | 10.169–10.198 ns |
| Core | `state/winning_placement` | 16.371–16.467 ns |
| Core | `state/observation_v2` | 21.543–22.188 ns |
| Search | `mcts_uniform_100_simulations_node_arena` | 1.0839–1.0934 ms |
| Search | `simulation_scaling/64_simulations_13937_nodes` | 597.49–603.39 µs |
| Search | `branching_factor/sixteen_initial` | 596.96–601.00 µs |
| Search | `branching_factor/two_hundred_forty` | 583.59–588.35 µs |
| Search | `branching_factor/one` | 2.0141–2.0367 µs |
| Search | `rollout_evaluator_32_leaf_rollouts` | 189.15–191.39 µs |
| Self-play | `blocking_uniform_games/concurrent_1` | 5.6429–5.6724 ms / 8 games |
| Self-play | `blocking_uniform_games/concurrent_4` | 1.8340–1.8387 ms / 8 games |
| Self-play | `external_uniform_session/max_batch_1` | 6.1691–6.2297 ms / 8 games |
| Self-play | `external_uniform_session/max_batch_32` | 6.1338–6.1745 ms / 8 games |
| Data | `dataset_write_v2/256_samples_4_shards` | 13.220–13.511 ms、18.947–19.365 Ksample/s |
| Data | `dataset_read_v2/open_iter_256_samples` | 1.1821–1.1896 ms、215.20–216.57 Ksample/s |
| Data | `dataset_read_v2/deep_validate_256_samples` | 654.10–661.04 µs、387.27–391.38 Ksample/s |

## `0.1.0` baselineとの差

v1とv2では1 Actionの意味、探索木の深さ・分岐、配列幅、record幅が異なる。同名benchmarkでも同じ仕事量ではないため、次の倍率は変更量の把握にだけ使う。

- 26-plane観測はv1の10-planeに対して出力要素数が2.6倍、時間は約2.1倍だった。
- checked applyは初手で約1.6倍、勝利配置で約1.9倍だった。最大240手の合法手列挙はv2で追加した測定であり、v1の対応値はない。
- 64 simulationsは993 nodesから13,937 nodesへ約14.0倍、時間は約26倍になった。100 simulationsのMCTSは約30倍、32 rollout評価は約8.8倍だった。
- 8局self-playは1並列で約10.5倍、4並列で約6.3倍、external batch 32で約12.3倍だった。
- dataset v2はrecordが112 byteから1,200 byteへ約10.7倍になった。sample/sは書込約26%減、読込約51%減、deep validation約81%減だが、概算byte/sはそれぞれ約7.9倍、5.3倍、2.0倍になった。

SearchとSelf-playの差は主に、展開時の子数と各nodeが保持する289要素方策に由来する。`c_puct`、simulation数、Dirichlet alpha、温度はこのwork unitでは変更していない。modelを含む強さ・実運用throughputの評価と設定調整は後続作業とする。

## benchmarkで検出したv2内のrefactor

最初のv2測定では、checked `State.apply()`が対象Actionの検証時に全合法手を再構築していた。対象position、piece、終局性だけを検証する実装へ変更し、同じv2 benchmarkで次を確認した。

| benchmark | refactor前 | refactor後 | 変化 |
|---|---:|---:|---:|
| `state/winning_placement` | 195.80–198.14 ns | 16.371–16.467 ns | 約91.8%短縮 |
| `mcts_uniform_100_simulations_node_arena` | 6.9763–7.0608 ms | 1.0839–1.0934 ms | 約84.3%短縮 |
| `blocking_uniform_games/concurrent_1` | 24.469–24.761 ms | 5.6429–5.6724 ms | 約77.0%短縮 |

全Core/Search試験とclippyをrefactor後に再実行し、合法手、状態遷移、visit、seed、actor視点の結果が不変であることを確認した。

## Python batch property測定

```powershell
uv run python benches/python_transfer.py --rows 32 --iterations 10000
```

| rows | iterations | elapsed | batches/s | property reads/s |
|---:|---:|---:|---:|---:|
| 32 | 10,000 | 0.0036489 s | 2,740,552 | 8,221,656 |

この値は準備済み1 batchのread-only observation、action mask、model slot propertyを取得する速度だけを測る。InferenceBatch生成とsubmitは`external_uniform_session`が含む。model inference、Python側のpolicy/value生成、GPU転送はどちらにも含まない。
