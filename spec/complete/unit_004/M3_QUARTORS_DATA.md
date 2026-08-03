# M3 `quartors-data` 仕様書

## 1. 概要

### 1.1 目的

version 1 の manifest と固定長 shard を扱う `quartors-data` を実装する。Rust writer が原子的に確定した dataset を Rust と Python から保存順に読み出し、浅い検証と深い検証で未完成、版不一致、破損、状態・方策・結果の不整合を区別して拒否できるようにする。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| user request | roadmap の M3 を Agentic SDD に沿って実施し、論理単位で commit 後に PR merge/cleanup する | current thread |
| roadmap | M3 の data 型、manifest、shard、reader/writer、検証、Python 増分 binding、fixture、出口条件 | `spec/initial/roadmap.md` M3 |
| API | `SampleBatch`、`Dataset`、dataset 例外、Rust data API | `spec/initial/api.md` Data API / 例外 / Rust API |
| architecture | crate 責務、manifest v1、112 byte record、原子的確定、逐次読出し | `spec/initial/architecture.md` data 節 |
| rules | state encoding、actor、phase、合法手、outcome の意味 | `spec/initial/rules.md` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| Rust producer | 非終局 state、visit counts、game/model ID、最終 outcome | shard 境界を守り、完成 manifest を最後に原子的に確定する | 既存 path を上書きせず、0件 close を拒否する |
| Rust consumer | 完成 dataset path | 保存順の論理 sample を復元し、浅い・深い検証を選べる | data crate は core 以外の workspace crate や PyO3 に依存しない |
| Python consumer | `Dataset.open()`、`iter_batches()` | 読み取り専用で C-contiguous な規定 shape/dtype の `SampleBatch` を得る | `.qds` の直接解析を公開契約にしない |
| 保守者 | repository 内 format v1 fixture | reader の後方互換性と破損・版不一致の例外分類を検査できる | fixture の bytes を M3 後に黙って変更しない |

## 2. 対象範囲

- `TrainingSample` と連続 `SampleBatch`
- manifest v1、32 byte header、112 byte `SampleRecordV1` の符号化・復号
- shard writer/reader、SHA-256、shard sample count と manifest count
- dataset writer/reader、shard 分割、保存順の逐次 batch
- temporary shard/manifest の flush、sync、rename による原子的確定
- incomplete dataset、既存 path、空 dataset、unknown version、truncation、checksum、予約領域の拒否
- shallow validation と state/legality/final outcome を含む deep validation
- repository 内 format v1 fixture と後方互換試験
- Python `Dataset`、`SampleBatch`、規定配列、`DatasetError`、`VersionMismatchError`、`CorruptDatasetError`
- Rust writer fixture を Python top-level API だけで読む package test

## 3. 対象外

- Python `DatasetWriter` と `append()`、self-play の `SampleBatch` 統合。M4 で完成させる
- shuffle、random access、priority sampling、replay buffer、dataset resume
- `.qds` byte layout の Python 公開 API
- compression、memory mapping、remote/object storage
- M4 以降の selfplay/arena API と強化学習 framework

## 4. 関連 docs

- `AGENTS.md`
- `spec/initial/rules.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| sample construction | 非終局 state、16 visits、IDs、最終 outcome | actor 視点 value target と合法 mask を再生成できる | final outcome は draw/win のみ |
| format v1 codec | sample 列 | little-endian の32 byte headerと112 byte recordsを往復する | offset は `format_v1` に閉じ込める |
| writer | 1件、境界直前/直後、複数 shard | 保存順と件数を維持し、checksum付き manifest を最後に確定する | close前と失敗後は完成扱いにしない |
| reader | 完成 dataset | manifest順で sample/batchを読み、件数と構造を検証する | sample count 1以上 |
| shallow validation | manifest/header/files | version、complete、path、size、件数、checksumを検証する | record意味の検査はdeepへ分離 |
| deep validation | 全 records | state不変条件、非終局、非合法visit、reserved、value再現を検証する | 1 byte破損・truncationを検出する |
| Python batch | `iter_batches(batch_size)` | observations `(N,10,4,4)` float32 など仕様の全配列をreadonly/C-contiguousで返す | 保存順、最後の短いbatchを維持 |
| error mapping | 不明版、破損、I/O・未完成 | 版不一致と破損を個別例外へ変換する | panicや黙った補正なし |
| compatibility fixture | checked-in dataset-v1 | Rust/Python reader が論理 sample と配列契約を再現する | writer生成物を固定する |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-skipped | `TrainingSample` と format v1 codec が state、visits、IDs、final outcome を112 byteで往復し、未知版・不正header/record/reservedを分類して拒否する | new / edge | unit | red は公開 sample API 欠落の compile failure。green は sample 3件、codec 4件。codec offset は専用moduleに閉じており追加refactorなし |
| refactor-done | dataset writer/reader が1件、shard境界直前/直後、複数shardを保存順で往復し、close前・空・既存pathを完成扱いにしない | new / edge | integration | red は Dataset API 欠落の compile failure。green は境界1/2/3件と複数shard 7件、incomplete、empty/existing path の3 tests。不要なclose状態flagを除去して同じtestを再確認 |
| refactor-done | shallow/deep validation がchecksum、1 byte破損、truncation、unknown version、incomplete、非合法visit、状態不変条件を区別して検出する | edge / regression | integration | red は完成manifestとincomplete marker併存、self-reviewではgame count不一致と通常readerからの未検証終局sample露出。green はmarker、checksum、truncation/count、unknown/incomplete、非合法visit、終局sampleの7 tests。deep集計とreader返却前検証を追加 |
| refactor-skipped | checked-in format v1 fixture をRustで読み、同一論理sample、件数、checksumを後方互換契約として固定する | regression | integration | red はfixture manifest不在。writer生成の2 samples/2 shardsを保存し、deep validation、actor/phase/visits/IDs/outcome/valueを固定。専用generatorとtestの責務が明確なため追加refactorなし |
| refactor-done | Python `Dataset` / `SampleBatch` が保存順と全配列のshape/dtype/read-only/C-contiguous、温度付きpolicyを満たし、版不一致と破損を個別例外にする | new / package | package | red はtop-level Dataset欠落。green は配列、policy、batch size、error分類の4 testsと隔離wheel smoke。boundary reviewで極小温度のpower overflowを検出しlog-space正規化へ変更、metadata mappingとRust error拡張境界も固定 |

## 7. 設計メモ

- `TrainingSample` は raw `State` と visit counts を正本として保持し、observation/action mask/value target は読出し時に生成する。
- format byte offset は private `format_v1` module だけが知る。manifest は serde でversioned schemaを扱い、SHA-256 は標準的な digest 実装を使う。
- writer は新規 dataset directory に incomplete manifest を置き、shardを一時名から確定後、最後に complete manifest を置換する。drop は完成処理を行わない。
- Python M3 は reader のみを公開し、producer API は M4 まで公開しない。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `crates/quartors-data/Cargo.toml` | modify | JSON、SHA-256 と test 依存 |
| `crates/quartors-data/src/` | modify/new | sample、format、manifest、writer、reader、validation |
| `crates/quartors-data/tests/` | new | round-trip、corruption、fixture compatibility |
| `tests/fixtures/dataset-v1/` | new | format v1 後方互換 fixture |
| `bindings/quartors-python/` | modify | Dataset/SampleBatch binding と例外変換 |
| `python/quartors/` | modify | top-level reader API と stub |
| `tests/python/` | modify/new | M3 array/error/package tests |
| `spec/complete/unit_004/` | new | 完了したM3作業記録 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `cargo fmt --all -- --check` | passed | workspace全体に差分なし |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | data、PyO3/NumPy、全targetを含めwarningなし |
| `cargo test --workspace --all-targets --all-features --locked` | passed | data unit/integration 18件、core/search回帰、benchmark harnessを確認。core明示benchmark 1件だけignore |
| `cargo test --doc --workspace --locked` | passed | 中核5 crate。cdylibはdoc test対象外のwarningのみ |
| `cargo build --workspace --all-features --locked` | passed | 6 workspace crateのdev build成功 |
| `cargo tree -p quartors-data --edges normal --locked` | passed | normal依存はcore、serde、serde_json、sha2だけ。selfplay/arena/PyO3なし |
| `uv run ruff format --check .` / `uv run ruff check .` / `uv run ty check --no-progress` | passed | data API、stub、Python testsを含む |
| `uv run maturin develop --locked` | passed | CPython 3.13へM3 native bindingをeditable install |
| `uv run python -m pytest tests/python` | passed | core/search/data/package 計19 tests。CIで顕在化した親directory必須のbasetemp設定をroot直下へ修正後、既定commandで確認 |
| `uv run maturin build --release --locked` / `uv run --isolated --python 3.14 maturin build --release --locked` | passed | CPython 3.13/3.14 release wheel生成 |
| isolated CPython 3.13/3.14 wheel data smoke | passed | top-level Dataset/SampleBatch、deep validation、shape/dtype/read-only/policyをfixtureで確認 |
| `cargo test -p quartors-data` | passed | sample 3件、format v1 codec 4件 |
| `cargo clippy -p quartors-data --all-targets -- -D warnings` | passed | 最初のRust cycle |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | self-reviewで検出した未対応let-chainを修正後、宣言MSRVで全target成功 |

## 10. 先送り事項

- Python `DatasetWriter`、`append()`、self-play由来 `SampleBatch` の統合は M4 で実施する。

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test List を作成した
- [x] 検証結果または未実行理由を記録した
- [x] package / public API に触れる gate を記録した
