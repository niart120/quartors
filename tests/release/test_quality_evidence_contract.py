"""M7 safety, dependency, and performance evidence contract."""

from __future__ import annotations

import re
import tomllib
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]


def test_data_and_python_inference_benchmarks_exist() -> None:
    """Cover the performance surfaces not supplied by earlier milestones."""
    data_manifest = tomllib.loads(
        (ROOT / "crates/quartors-data/Cargo.toml").read_text(encoding="utf-8")
    )
    bench_names = {bench["name"] for bench in data_manifest["bench"]}
    assert "data" in bench_names
    assert (ROOT / "crates/quartors-data/benches/data.rs").is_file()
    assert (ROOT / "benches/python_transfer.py").is_file()
    assert (ROOT / "benches/python_session_threads.py").is_file()


def test_release_baseline_and_license_policy_exist() -> None:
    """Require retained benchmark evidence and an explicit dependency policy."""
    baseline = ROOT / "benches" / "baseline-0.1.0.md"
    policy = ROOT / "deny.toml"
    assert baseline.is_file()
    assert policy.is_file()


def test_ci_runs_miri_and_dependency_license_policy() -> None:
    """Keep Miri and cargo-deny as repeatable remote gates."""
    workflow_path = ROOT / ".github/workflows/ci.yml"
    workflow = yaml.safe_load(workflow_path.read_text(encoding="utf-8"))
    jobs = workflow["jobs"]
    assert {"rust-miri", "dependency-policy"} <= jobs.keys()

    miri_steps = jobs["rust-miri"]["steps"]
    miri_setup = next(step for step in miri_steps if step["name"] == "Set up nightly Rust and Miri")
    miri_run = next(step for step in miri_steps if step["name"] == "Run Miri on core and data")
    assert miri_setup["with"]["toolchain"] == "nightly"
    assert miri_setup["with"]["components"] == "miri"
    assert "cargo +nightly miri test -p quartors-core" in miri_run["run"]
    assert "cargo +nightly miri test -p quartors-data" in miri_run["run"]

    dependency_steps = jobs["dependency-policy"]["steps"]
    license_step = next(
        step for step in dependency_steps if step["name"] == "Check dependency licenses"
    )
    assert license_step["uses"].startswith("EmbarkStudios/cargo-deny-action@")
    assert license_step["with"]["command"] == "check licenses"

    action_refs = []

    def collect_action_refs(value: object) -> None:
        if isinstance(value, dict):
            action = value.get("uses")
            if isinstance(action, str):
                action_refs.append(action)
            for nested in value.values():
                collect_action_refs(nested)
        elif isinstance(value, list):
            for nested in value:
                collect_action_refs(nested)

    collect_action_refs(workflow)
    assert all(re.search(r"@[0-9a-f]{40}$", action) for action in action_refs)
