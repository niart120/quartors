# BoardAutomorphism と代表状態列挙 仕様書

## 1. 概要

### 1.1 目的

弱解決解析の基盤として、勝利線を保存する盤面の32自己同型と駒属性の384自己同型を使い、actor名を除いた非終局状態を正規化する。`0+1` から一層ずつ進む公開Rust APIで代表状態を列挙し、`1+1`から`4+1`までの既知の代表数を独立な数え上げと照合する。

### 1.2 起点 / source

| source | 内容 | path |
|---|---|---|
| user request | `BoardAutomorphism`、代表状態列挙、代表数の検証 | conversation |
| talk | Quartoの盤面自己同型32、駒自己同型384、序盤の代表数 | <https://wouterkoolen.info/Talks/2026-01-20.pdf> |
| solver notes | 代表数と弱解決解析 | <https://doi.org/10.5281/zenodo.20425802> |
| roadmap | M8後候補のsolver/tablebase | `spec/initial/roadmap.md` |

### 1.3 use case

| actor / boundary | 入力または状態 | 期待する観測結果 | 制約 |
|---|---|---|---|
| Rust利用者 | `Position`と`BoardAutomorphism` | 勝利線を保つ32変換を適用、合成、逆変換できる | coreの8種類の`BoardSymmetry`を変更しない |
| Rust利用者 | 配置待ち駒を持つ非終局`State` | 盤面32×駒384の作用に共通するactor相対キーを得る | キーの内部符号化を永続形式にしない |
| solver実装 | 最大配置数 | `0+1`から指定層まで決定的な代表状態を一層ずつ得る | `unit_019`の件数・性能保証は`0..=4` |
| 検証者 | `1+1`から`4+1` | 到達可能代表数`8, 148, 3382, 91558`を確認できる | 生の`4+1`との差188を独立計数する |

## 2. 対象範囲

- `publish = false`の`quartors-solver` crateと`quartors-solver -> quartors-core`の依存を追加する。
- 32個の`BoardAutomorphism`、位置変換、合成、逆変換を公開する。
- crate内で4属性の置換24通りと属性値反転16通りから384個の駒自己同型を扱う。
- actor名を同一視する`CanonicalPositionKey`と増分代表層列挙APIを公開する。
- Burnsideの補題による生の代表数と、4駒勝利配置188軌道を製品側の正規化・列挙とは独立に検証する。
- Cargo workspace、版同期検査、API・architecture・roadmap・agent規約を新crateへ同期する。

## 3. 対象外

- 勝敗値の弱解決、後退解析、tablebaseの保存と読出。
- `5+1`以降の代表数、実行時間、メモリ量の保証。
- `BoardSymmetry`の32要素化、既存のState/Action/観測対称変換の変更。
- `PieceAutomorphism`自体の公開。
- PyO3、Python top-level API、stub、wheelへのsolver API公開。
- Action、Observation、State、Datasetの符号化版変更。

## 4. 関連 docs

- `spec/initial/rules.md`
- `spec/initial/api.md`
- `spec/initial/architecture.md`
- `spec/initial/roadmap.md`
- `AGENTS.md`

## 5. 振る舞い仕様

| 振る舞い | 入力・状態 | 期待結果 | 備考 |
|---|---|---|---|
| 盤面自己同型 | `BoardAutomorphism::ALL` | 32個の異なる全単射で、10本の勝利線集合を保存する | 既存D4の8変換を部分集合として含む |
| 群演算 | 任意の自己同型2個 | 合成が閉じ、恒等元と逆元を持つ | `a.compose(b)`は`b`の後に`a` |
| 駒自己同型 | 4属性の置換と0/1反転 | 384個の異なる全単射で、Quarto成立性を保存する | crate内実装 |
| actor相対正規化 | 選択駒を持つ非終局`State` | 32×384作用の辞書順最小キーを返す | P0/P1、ply、remaining maskを独立には含めない |
| 正規化拒否 | 初期状態または終局状態 | 状態種別を区別する`CanonicalPositionError` | panicしない |
| 層列挙 | `RepresentativeLayers::through(max)` | `0+1`から`max+1`までキー順の層を返す | `max`は`0..=15` |
| 終局除外 | 次の配置が勝利または盤面満杯 | `PlaceOnly`の子を次の`n+1`層へ入れない | `State::legal_actions`と`apply`を使用 |
| 代表数 | `1+1`から`4+1` | `8, 148, 3382, 91558` | `4+1`全列挙はrelease ignored test |
| 独立照合 | 群の循環構造 | 生の`8, 148, 3382, 91746`と勝利配置188軌道 | 製品正規化器を呼ばない |

## 6. TDD Test List

| status | item | type | layer | notes |
|---|---|---|---|---|
| refactor-skipped | workspaceが`quartors-solver`を版同期対象として解決し、通常依存がcoreだけになる | new / regression | metadata | member欠落のredを確認。packageは`publish = false`、通常依存はcoreだけで追加refactorなし |
| refactor-skipped | 32個の盤面自己同型が全単射、勝利線保存、閉包、逆元、D4包含を満たす | new / edge | solver unit / integration | 未定義公開型のcompile redから3 integration testがgreen。責務が1 moduleに閉じており追加refactorなし |
| refactor-skipped | 384個の駒自己同型が一意な全単射でQuarto成立性を保存する | new / edge | solver unit | 未定義内部型のcompile redから、全1820駒集合を調べる2 testがgreen。正規化器導入までtest構成時だけ組み込み、追加refactorなし |
| refactor-done | 正規化キーが全12,288変換で一致し、素朴な全探索と一致し、不適用状態を区別して拒否する | new / edge | solver unit / integration | 公開型欠落のcompile redからunit 3件・integration 3件がgreen。占有形を先に絞り384全列挙を独立testへ分離 |
| refactor-skipped | 増分列挙が決定的な合法Stateを一層ずつ返し、`1+1`から`3+1`を通常testで再現する | new / regression | solver integration | 公開型欠落のcompile redから3件green。`BTreeMap`で重複排除と決定順を同時に満たし追加refactorなし |
| refactor-skipped | 独立Burnside計数が生の4件数と勝利配置188を再現する | new / regression | solver integration | 計数関数欠落のcompile redから0.39秒でgreen。製品正規化・列挙を参照せず追加refactorなし |
| refactor-skipped | release全列挙が`4+1 = 91558`を再現し、所要時間を記録する | new / performance | solver integration | `[1, 8, 148, 3382, 91558]`を1.49秒で再現。明示ignored gateのため追加refactorなし |
| refactor-done | 規範文書、Rust公開API、Cargo metadataが同じsolver境界を示す | regression | docs / metadata | API accessorと非網羅errorを実装へ同期。Pythonと各encoding版は不変 |

## 7. 設計メモ

確認済みの事実:

- 盤面自己同型群は、反転`[3, 2, 1, 0]`と可換な8個の行置換、列側の反転有無、転置有無の積で32要素になる。
- 駒自己同型群は4属性の置換24通りと属性値のXOR反転16通りの積で384要素になる。
- 正規化では盤面占有パターンを先に最小化し、最初の配置駒を0へ写す反転を固定すると、候補ごとの駒比較を属性置換24通りへ減らせる。小さい状態について素朴な12,288通りとの一致を必須にする。
- `4+1`の生の91746軌道から、4駒で勝利済みの188軌道を除いた91558軌道だけが現在の`State`から到達可能である。

Tidy decision:

- classification: behavior
- action: after-green
- reason: 新規crateとRust公開APIが主変更であり、先行する既存crateの構造整理は不要。各green後に群生成、正規化、列挙の責務分離だけを見直す。
- verification: item別solver testと最終workspace gate。

## 8. 対象ファイル

| path | change | 内容 |
|---|---|---|
| `crates/quartors-solver/` | new | 盤面・駒自己同型、正規化キー、代表層、test |
| `Cargo.toml`, `Cargo.lock`, `scripts/check_release_version.py` | modify | workspace、依存、版同期対象 |
| `spec/initial/api.md`, `spec/initial/architecture.md`, `spec/initial/roadmap.md` | modify | Rust API、crate責務、M8後work unit |
| `AGENTS.md`, `CHANGELOG.md` | modify | solver責務、検証規約、利用者向け変更履歴 |
| `tests/release/` | modify | 新workspace packageの版同期回帰 |

## 9. 検証

| command | result | notes |
|---|---|---|
| `uv run python -m pytest tests/release/test_artifact_contract.py -q` | red / passed | redはsolver member欠落。greenは3 passed |
| `cargo test -p quartors-solver --offline` | passed | Cargo.lock更新後、lib/doc test 0件でcrate skeleton成功 |
| `cargo test -p quartors-solver --test board_automorphism --locked` | red / passed | redは公開型と定数の未定義。greenは32全単射、勝利線保存、群演算、D4包含の3件成功 |
| `cargo clippy -p quartors-solver --all-targets --all-features --locked -- -D warnings` | passed | BoardAutomorphism追加時点でwarningなし |
| `cargo test -p quartors-solver --lib piece_automorphism --locked` | red / passed | redは内部型と定数の未定義。greenは384全単射と全1820駒集合のQuarto保存2件成功 |
| `cargo test -p quartors-solver --test canonical_position --locked` | red / passed | redは公開key/error欠落。greenはactor・自己同型同一視、incidence区別、初期/終局errorの3件成功 |
| `cargo test -p quartors-solver --lib canonical --locked` | passed | 最適化と素朴な12,288探索の一致、全変換不変性など3件成功 |
| `cargo test -p quartors-solver --all-targets --locked` | passed | 正規化追加時点でunit 5件、integration 6件成功 |
| `cargo test -p quartors-solver --test representative_layers --locked` | red / passed | redは公開列挙型の未定義。greenは既知件数、合法証人、決定順、入力上限の3件成功。`3+1`まで0.88秒 |
| `cargo test -p quartors-solver --all-targets --all-features --locked` | passed | unit 5件、integration 10件成功、release全列挙1件は意図どおりignored |
| `cargo test -p quartors-solver --test representative_counts --locked` | red / passed | redは独立計数関数欠落。greenはBurnside生件数と勝利188、0.39秒。全列挙1件は意図どおりignored |
| `cargo test -p quartors-solver --release --test representative_counts --locked full_representative_counts_through_four -- --ignored --nocapture` | passed | `[1, 8, 148, 3382, 91558]`、test本体1.49秒 |
| `cargo fmt --all -- --check` | passed | workspace全体に未整形差分なし |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | passed | 7 package、全target・feature、warningなし |
| `cargo test --workspace --all-targets --all-features --locked` | passed | 全unit/integration/bench harness成功。solver全列挙とcore基準測定の2件だけ意図どおりignored |
| `cargo build --workspace --all-features --locked` | passed | 7 packageのdevelopment build成功 |
| `cargo +1.87.0 check --workspace --all-targets --all-features --locked` | passed | MSRVで全workspace target成功 |
| `cargo test --doc --workspace --all-features --locked` | passed | solverの公開例1件成功。cdylibはCargoの対象外 |
| `cargo metadata --locked --no-deps --format-version 1` | passed | 7 workspace packageをversion 0.2.0で解決 |
| `cargo tree -p quartors-solver --edges normal --locked` | passed | 通常依存は`quartors-core`だけ |
| `cargo tree --workspace -i pyo3 --locked` / `-i numpy` | passed | PyO3とNumPyの逆依存は`quartors-python`だけ |
| `uv lock --check` | passed | 28 packageをlock変更なしで解決 |
| `uv run ruff format --check .` / `uv run ruff check .` | passed | Python 40 files整形済み、lint errorなし |
| `uv run python -m pytest tests/release -q` | passed | sandbox外、release契約16件成功 |
| `uv run python scripts/check_release_version.py --tag v0.2.0 --print-version` | passed | 7 workspace package、lock、Python metadata、tagが0.2.0で一致 |
| `rust-api-boundary-review` | passed after fix | errorを非網羅化し、5配置以降の性能非保証と実行可能doctestを追加。所有権、source、unsafeなしを確認 |
| `docs-quality-review` | passed after fix | Rust API accessor、M9後候補の参照、README/AGENTSのsolver境界を実装へ同期 |
| changed Markdown relative-link check | passed | README、AGENTS、規範仕様、unit 019の全相対リンク先が存在 |
| PyO3 / Python API / Maturin / wheel | not applicable | solverはRust専用でbinding、stub、Python package、artifact内容を変更していない |
| `agentic-self-review` | passed | requirements、scope、公開API、依存、全gate、非目標を照合し未解決findingなし |
| remote CI / PR | not run | remote writeとPRは依頼範囲外。ローカル完了条件へ含めない |

## 10. 先送り事項

- 勝敗値の後退解析とtablebase形式。
- `5+1`以降の代表数と列挙性能の保証。
- solver APIのPython公開。

## 11. チェックリスト

- [x] 対象範囲と対象外を確認した
- [x] TDD Test Listを作成した
- [x] 検証結果または未実行理由を記録した
- [x] package / release / public APIに触れる場合のgateを記録した
