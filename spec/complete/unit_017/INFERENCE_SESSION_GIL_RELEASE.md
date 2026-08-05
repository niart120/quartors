# 推論session GIL解放 仕様書

## 1. 概要

### 1.1 目的

外部推論を使う独立した `SelfPlaySession` または `ArenaSession` を複数の Python スレッドからそれぞれ駆動したとき、公開推論バッチの配列取得を含むループを並行実行できるようにする。修正前後を同一条件で比較できるベンチを保存し、公開 API、推論プロトコル、データ・符号化版を変えずに PyO3 境界の GIL 保持区間を短くする。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| GitHub Issue #26 | `SelfPlaySession.next_inference_batch()` の Rust advance 中に GIL を解放する | https://github.com/niart120/quartors/issues/26 |
| API | session は単一所有者、長時間の Rust 処理は GIL を解放する | `spec/initial/api.md` 8.3節、12章 |
| architecture | session の Rust 側 advance は GIL 解放対象 | `spec/initial/architecture.md` 7.5節、10.4節、12章 |
| roadmap | external self-play の Rust advance 時間と GIL 解放を検証する | `spec/initial/roadmap.md` M4、M6、4.5節 |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| 学習処理 | 独立した session を所有する複数の Python worker | `next_inference_batch()` の Rust advance が worker 間で並行する | 同一 session の同時駆動は許可しない |
| 性能検証者 | 同じ session 設定、seed、推論値による逐次・並列実行 | 完了結果を照合し、速度向上率を機械判定できる | 専用 runner がない CI の絶対 gate にはしない |
| wheel consumer | 修正版 wheel と既存Self-play/Arena loop | 公開 import、引数、戻り値、例外、配列契約が変わらない | `_native` を直接利用しない |
| Arena利用者 | 独立した複数の `ArenaSession` | Self-playと同じ公開配列取得込みの条件で並列実行が逐次実行より速い | agent間のbatch統合は行わない |

## 2. 対象範囲

- 独立した2個以上の `SelfPlaySession` または `ArenaSession` を逐次・Pythonスレッド並列で完走させる再現ベンチ。
- `observations`、`action_masks`、`model_slots` を各requestで取得する公開推論ループを既定の測定対象にする。
- 配列取得を除いたsession状態機械だけの診断モードを残す。
- 固定 seed と一様推論値による逐次・並列結果の照合。
- 逐次時間、並列時間、速度向上率の JSON 出力と明示閾値による終了状態。
- `PySelfPlaySession` と `PyArenaSession` のRust advanceおよび推論バッチ符号化区間のGIL解放。
- 1回だけ符号化したRust所有配列から読み取り専用NumPy配列を構築する、bindings内の共通推論バッチ変換。
- NumPy 配列を Rust 所有の評価値へ変換した後の `submit_inference()` 区間の GIL 解放。
- Rust、Python、wheel、Self-play/Arena protocol の回帰検証。

## 3. 対象外

- 同一 session の複数スレッド所有または同時駆動。
- `submit_inference()`、`drain_samples()`、`finish()` の公開契約変更。
- 複数 session の推論要求を1個の batch へ統合する scheduler。
- 1sessionで複数の未応答batchを許すプロトコル変更。
- `PySampleBatch` と `encode_states()` のGIL保持区間の変更。
- Rust の自己対戦、MCTS、seed、backpressure、データ生成アルゴリズムの変更。
- Python 公開 API、stub、データ形式、state/action/observation 符号化版の変更。
- CI の固定性能閾値、版更新、tag 作成、PyPI 公開。

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`
- `spec/complete/unit_005/M4_QUARTORS_SELFPLAY.md`
- `spec/complete/unit_014/M6_PYTHON_API.md`
- `spec/complete/unit_015/M7_INTEGRATION_RELEASE.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| 再現ベンチ | 固定 workload の独立 Self-play/Arena session 群 | 逐次・並列の両方が完走し、worker ごとの結果が一致する | 既定では公開3配列を取得する |
| 性能判定 | 複数回の逐次・並列実行 | 中央値から `sequential / parallel` を算出し、指定閾値未満なら非0終了する | 閾値は実行 command で明示する |
| GIL 解放 | native `next_inference_batch()` 呼出中 | Rust advance 中に別 session の Python thread が同じ処理を実行できる | Python object 変換前に GIL を再取得する |
| submit の GIL 解放 | NumPy 配列を Rust `Evaluation` へ変換済み | 検証、探索木の展開、backup 中に別 session を進められる | NumPy 参照を解放区間へ持ち込まない |
| 推論バッチ符号化 | Rust `InferenceBatch` をPythonへ返す | observation、mask、model slotをGIL解放中に1回だけRust所有配列へ変換する | PyO3/NumPy型はbindingsから中核crateへ漏らさない |
| session 所有権 | 同一 session への競合呼出 | 既存どおり `ProtocolError` で拒否する | session ごとの Python lock は維持する |
| 互換性 | 既存 public self-play loop | API、要求ID、配列、例外、sample/summary が変わらない | version 定数を変更しない |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-done | Self-playの公開3配列取得込みループで逐次・並列完走を比較し、結果一致と速度向上閾値を機械判定できる | regression | integration / benchmark | 128局/workerの修正前0.869倍、修正後2回は1.188倍と1.244倍。短い32局から既定workloadを延ばし、手動受入閾値を1.10倍とした |
| refactor-done | Arenaの公開3配列取得込みループをSelf-playと同じworkload次元で比較できる | regression | integration / benchmark | 共通scriptとJSON schemaで修正前0.634倍、修正後1.227倍 |
| refactor-done | 推論バッチをGIL解放中に1回だけ符号化し、Self-play/Arenaの公開配列取得込みベンチが速度向上閾値を満たす | regression | PyO3 integration | NumPy配列はGIL復帰後に構築し、safeな`make_nonwriteable()`でreadonly化する |
| refactor-skipped | 既存 Rust、Python、wheel consumer が公開 API と両session protocolを維持する | regression | workspace / package | workspace、Python 33件、release wheel 33件と公開4 smoke、consumer smokeが成功。stub、公開API、データ・符号化版に差分なし |

## 7. 設計メモ

確認済みの事実:

- 最初の実装はSelf-playの `next_inference_batch()` と `submit_inference()` のRust処理をGIL解放区間へ移した。
- 最初のベンチは公開3配列を取得せず、session状態機械だけを測定していた。
- 再開時の `PyInferenceBatch` getterは、状態の符号化、合法手マスク生成、NumPy配列生成をアクセスごとにGIL保持下で繰り返していた。
- 再開時のArenaは `next_inference_batch()` だけGILを解放し、Rust所有値へ変換後の `submit_inference()` はGILを保持していた。
- Rust `InferenceBatch` はSelf-playとArenaで共有されるが、PyO3/NumPy型を中核crateへ置かずbindings内で共通変換できる。
- 規範文書はsessionのRust側advanceをGIL解放対象としている。

未検証事項:

- Issue 本文にある PyTorch、GPU、500回の学習更新を含む512局のend-to-end学習は再実行していない。GPU構成のend-to-end検証は利用元で行う。本work unitのベンチはモデル推論と学習を除き、Self-play/Arenaの公開session境界を検証する。

ベンチは各requestの公開3配列を読み、一様な NumPy logits/value をsubmitする。結果配列は各 worker 内で行数ごとに再利用する。モデル推論時間やGPU batch統合を除外し、公開session protocolとRust/Python境界を測る。OS のスケジューリングと共有CPUの影響は残るため、複数回の中央値を採用する。専用 benchmark runner がない現状では閾値を CI に固定しない。手動受入では修正後に2回観測したSelf-playの1.188倍から余裕を取り、1.10倍を下限とする。`--array-access session-core` は配列取得を除く診断用であり、受入判定には使わない。

Tidy decision:

- classification: mixed
- action: after-green
- reason: 公開契約を維持した性能上の振る舞い変更に、bindings内の共通変換構造が必要。ベンチをredにした後で共通化する。
- verification: 修正前後ベンチ、Python self-play test、workspace/package gate。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `benches/python_session_threads.py` | rename / modify | Self-play/Arenaの独立sessionを公開配列取得込みで逐次・並列比較 |
| `bindings/quartors-python/src/inference.rs` | modify | bindings内の共通推論バッチ準備と読み取り専用NumPy配列保持 |
| `bindings/quartors-python/src/selfplay.rs` | modify | Rust advance、batch準備、Rust submit中のGIL解放 |
| `bindings/quartors-python/src/arena.rs` | modify | Rust advance、batch準備、Rust submit中のGIL解放 |
| `benches/python_transfer.py` | modify | キャッシュ後の実態に合わせ、転送量ではなくproperty取得速度を報告 |
| `benches/README.md` | modify | 2個のPython境界ベンチの測定範囲を区別 |
| `tests/release/test_quality_evidence_contract.py` | modify | 共通sessionベンチの存在契約を追加 |
| `spec/complete/unit_017/INFERENCE_SESSION_GIL_RELEASE.md` | rename / modify | 再開理由、範囲、TDD、実測、検証記録 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `uv run maturin develop --release --locked` | passed | 修正前と各プローブ、最終実装を同じrelease profileで再構築した |
| `uv run python benches/python_session_threads.py --session selfplay --min-speedup 1.10` | red / passed | 公開3配列込み。修正前は逐次0.731525秒、並列0.841641秒、0.869165倍。最終確認は逐次0.742150秒、並列0.616116秒、1.204561倍。修正前より並列中央値を26.8%短縮し、workerごとの結果が一致 |
| `uv run python benches/python_session_threads.py --session arena --min-speedup 1.10` | red / passed | 公開3配列込み。修正前は逐次0.809199秒、並列1.277022秒、0.633661倍。最終確認は逐次0.779895秒、並列0.632381秒、1.233266倍。修正前より並列中央値を50.5%短縮し、workerごとの結果が一致 |
| `uv run python benches/python_transfer.py` | passed | 準備済み32行batchの5,000,000反復を0.491441秒で実行。10,174,159 batches/s、30,522,478 property reads/s。バイト転送量ではなくキャッシュ済み参照取得だけを測定 |
| `cargo bench --workspace --all-features --locked -- --noplot` | failed / replaced | Criterion以外のlib harnessが`noplot`を拒否したため終了コード1。製品・benchmark失敗ではなく、共通引数を外した次行で代替 |
| `cargo bench --workspace --all-features --locked` | passed | 全Criterion targetが完走。bindings外の既存baseline比較は改善と約1.7〜5.4%の悪化判定が混在したが、今回該当crateのsource差分はなく、専用runnerでない相対値のため回帰gateとはしない |
| `cargo fmt --all -- --check` | passed | workspace Rust formatting差分なし |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | 全 target/feature warningなし |
| `cargo test --workspace --all-targets --all-features --locked` | passed | 全unit/integration/bench harness成功。coreの明示benchmark baseline 1件だけignored |
| `cargo build --workspace --all-features --locked` | passed | 6 workspace packageのbuild成功 |
| `cargo metadata --locked --no-deps --format-version 1` | passed | workspace 6 packageとtarget構成を確認 |
| `cargo tree --workspace -i pyo3 --locked` / `cargo tree --workspace -i numpy --locked` | passed | PyO3/NumPyは`quartors-python`だけから到達し、中核5 crateへ流入しない |
| `uv run ruff format --check .` / `uv run ruff check .` / `uv run ty check --no-progress` | passed | 39 Python filesのformat、lint、型検査が成功 |
| `uv run maturin develop --locked` | passed | 最終sourceのeditable debug bindingを構築。性能値にはrelease構成を使用 |
| `uv run python -m pytest tests/python` | passed | 最終editable bindingで33件成功 |
| `uv run maturin build --locked` / `uv run maturin build --release --locked` | passed | CPython 3.13 Windowsのdebug/release wheelを生成。consumer検証には最終release wheelを使用 |
| `uv run python tests/python/verify_wheel.py` | passed | clean venvへwheelだけをinstallし、Python 33件、public/selfplay/data/Arenaの4 smoke、独立consumer test 1件が成功 |

## 10. 先送り事項

- PyTorch/GPUを含むend-to-end性能とGPU利用率は、実際のモデル・CUDA・学習ループを持つ利用元で検証する。
- 複数sessionのbatch統合、複数未応答batch、session内部Rust並列化は、protocol、backpressure、決定性を変更する別work unitとする。
- `PySampleBatch` getterと`encode_states()`のGIL保持区間は、個別のベンチを先に用意する別work unit候補とする。
- Issue #26 が要求するパッチ版の公開は、実装・検証・PR取り込み後に `pypi-release` と明示承認を使って別途実施する。

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を作成した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public API に触れる場合の gate を記録した
