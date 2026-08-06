"""Source-level contract for M7 release artifacts."""

from __future__ import annotations

import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def test_release_metadata_versions_are_aligned() -> None:
    """Keep Python, workspace, and binding package versions identical."""
    pyproject = tomllib.loads((ROOT / "pyproject.toml").read_text(encoding="utf-8"))
    workspace = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    binding = tomllib.loads(
        (ROOT / "bindings/quartors-python/Cargo.toml").read_text(encoding="utf-8")
    )

    assert pyproject["project"]["version"] == workspace["workspace"]["package"]["version"]
    assert binding["package"]["version"]["workspace"] is True


def test_release_artifact_inputs_exist() -> None:
    """Require the version history and artifact verifier inputs."""
    changelog = ROOT / "CHANGELOG.md"
    verifier = ROOT / "scripts" / "verify_release_artifacts.py"

    assert changelog.is_file()
    assert verifier.is_file()
    for version in ("v1", "v2"):
        fixture = ROOT / "tests" / "fixtures" / f"dataset-{version}"
        assert (fixture / "manifest.json").is_file()
        assert sorted((fixture / "shards").glob("*.qds"))
