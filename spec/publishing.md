# `quartors` 公開手順

この文書は TestPyPI、PyPI、GitHub Release を公開する際の正本である。対象 workflow は [`.github/workflows/release.yml`](../.github/workflows/release.yml)、`0.2.0` の受入条件は [`spec/initial/roadmap.md`](initial/roadmap.md) M8 とする。

## 公開境界

- TestPyPI は `Release` workflow の手動実行だけを受け付ける。
- PyPI は `vMAJOR.MINOR.PATCH` tag の push だけを受け付ける。
- upload は PyPI の Trusted Publisher と GitHub OIDC を使う。local の token、password、`twine upload` は使わない。
- GitHub environments は `testpypi` と `pypi` とし、production の `pypi` には required reviewer を設定する。
- Trusted Publisher は owner `niart120`、repository `quartors`、workflow `release.yml`、対応 environment を登録する。

## release candidate の確認

作業 branch 上で次を完了し、通常の PR と required checks を通して `main` へ merge する。

```powershell
uv lock --check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --all-features --locked
cargo test --doc --workspace --all-features --locked
uv run ruff format --check .
uv run ruff check .
uv run ty check --no-progress
uv run maturin develop --locked
uv run python -m pytest
uv run maturin build --release --locked
uv run maturin sdist --out target/wheels
```

`scripts/check_release_version.py --tag v0.2.0` で tag、`pyproject.toml`、Cargo workspace、`Cargo.lock` の版を照合する。`scripts/verify_release_artifacts.py` で wheel/sdist metadata、MIT license、型情報、native extension、dataset-v2 fixture、CycloneDX SBOM、sdist-only rebuild を確認する。

## TestPyPI

1. `main` の `Release` workflow を `version=0.2.0` で手動実行する。
2. `testpypi` environment の承認内容と Trusted Publisher 設定を確認する。
3. 全 OS/Python wheel、sdist、checksum、API docs、changelog、format v2 fixture の artifact を確認する。
4. `https://test.pypi.org/pypi/quartors/0.2.0/json` で version、files、yanked 状態を確認する。
5. repository path を含まない clean environment へ `quartors==0.2.0` を入れ、`consumer-smoke/tests/test_end_to_end.py` を実行する。

TestPyPI は依存 package が不足する場合がある。その場合も `quartors` wheel は TestPyPI から取得し、runtime dependency は PyPI から明示的に解決する。local wheel へ置き換えて公開済みと判断しない。

## PyPI と GitHub Release

production 操作には、その turn で tag 作成と PyPI 公開の明示承認が必要である。承認後に同期済みの `main` merge commit へ annotated tag を作成する。

```powershell
git switch main
git pull --ff-only origin main
git tag -a v0.2.0 -m "quartors 0.2.0"
git push origin v0.2.0
```

tag push により workflow は artifact を再構築し、`pypi` environment 承認後に Trusted Publisher で公開する。成功後、同じ workflow が checksum と補助 artifact を含む GitHub Release を作成する。失敗時に tag を別 commit へ暗黙に移動しない。

公開後は次を確認する。

- `https://pypi.org/pypi/quartors/0.2.0/json` の version、files、SHA-256、`yanked=false`
- GitHub Release `v0.2.0` が draft/prerelease ではなく、tag が承認済み merge commit を指すこと
- Linux、macOS、Windows と CPython 3.13/3.14 の wheel、sdist、`SHA256SUMS`、API docs、changelog、format v2 fixture
- clean environment の version-pinned install と独立 consumer acceptance
- `quartors.build_info().package_version == quartors.__version__ == "0.2.0"`
