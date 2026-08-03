"""M7 safety, dependency, and performance evidence contract."""

from __future__ import annotations

import re
import tomllib
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]


def test_data_and_python_transfer_benchmarks_exist() -> None:
    """Cover the performance surfaces not supplied by earlier milestones."""
    data_manifest = tomllib.loads(
        (ROOT / "crates/quartors-data/Cargo.toml").read_text(encoding="utf-8")
    )
    bench_names = {bench["name"] for bench in data_manifest["bench"]}
    assert "data" in bench_names
    assert (ROOT / "crates/quartors-data/benches/data.rs").is_file()
    assert (ROOT / "benches/python_transfer.py").is_file()


def test_release_baseline_and_license_policy_exist() -> None:
    """Require retained benchmark evidence and an explicit dependency policy."""
    baseline = ROOT / "benches" / "baseline-0.1.0.md"
    policy = ROOT / "deny.toml"
    assert baseline.is_file()
    assert policy.is_file()
    assert "cargo bench" in baseline.read_text(encoding="utf-8")
    assert "[licenses]" in policy.read_text(encoding="utf-8")


def test_ci_runs_miri_and_dependency_license_policy() -> None:
    """Keep Miri and cargo-deny as repeatable remote gates."""
    workflow_path = ROOT / ".github/workflows/ci.yml"
    source = workflow_path.read_text(encoding="utf-8")
    workflow = yaml.safe_load(source)
    jobs = workflow["jobs"]
    assert {"rust-miri", "dependency-policy"} <= jobs.keys()
    assert "cargo +nightly miri test -p quartors-core" in source
    assert "cargo +nightly miri test -p quartors-data" in source
    assert "command: check licenses" in source

    action_refs = re.findall(r"uses:\s+([^\s#]+)", source)
    assert all(re.search(r"@[0-9a-f]{40}$", action) for action in action_refs)
