"""Mechanical contract for the M7 release workflow and runbook."""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

import pytest
import yaml

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "release.yml"


def test_release_workflow_has_required_jobs_and_matrix() -> None:
    """Require build, inspection, trusted publication, and release stages."""
    workflow = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    jobs = workflow["jobs"]

    assert {
        "validate",
        "build-wheels",
        "build-sdist",
        "assemble",
        "publish-testpypi",
        "publish-pypi",
        "github-release",
    } <= jobs.keys()

    source = WORKFLOW.read_text(encoding="utf-8")
    for value in ("ubuntu-latest", "macos-latest", "windows-latest", '"3.13"', '"3.14"'):
        assert value in source
    assert "id-token: write" in source
    assert "testpypi" in source
    assert "pypi" in source
    assert "twine upload" not in source


def test_release_workflow_actions_are_pinned_to_commits() -> None:
    """Reject mutable action tags in the publication boundary."""
    source = WORKFLOW.read_text(encoding="utf-8")
    action_refs = re.findall(r"uses:\s+([^\s#]+)", source)
    assert action_refs
    assert all(re.search(r"@[0-9a-f]{40}$", action) for action in action_refs)


def test_github_release_has_explicit_repository_context() -> None:
    """Allow gh to verify the tag even when the release job has no checkout."""
    workflow = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    release_steps = workflow["jobs"]["github-release"]["steps"]
    create_step = next(
        step for step in release_steps if step["name"] == "Create release with verified artifacts"
    )

    assert create_step["env"]["GH_REPO"] == "${{ github.repository }}"


def test_release_runbook_and_version_guard_exist() -> None:
    """Require a source of truth and executable tag/version guard."""
    runbook = ROOT / "spec" / "publishing.md"
    version_guard = ROOT / "scripts" / "check_release_version.py"
    assert runbook.is_file()
    assert version_guard.is_file()
    assert "Trusted Publisher" in runbook.read_text(encoding="utf-8")
    assert "def main()" in version_guard.read_text(encoding="utf-8")


@pytest.mark.parametrize("tag", ["0.1.0", "v0.1.1", "v0.1.0rc1"])
def test_release_version_guard_rejects_invalid_or_mismatched_tags(tag: str) -> None:
    """Prevent prerelease, unprefixed, or metadata-mismatched production tags."""
    completed = subprocess.run(  # noqa: S603
        [sys.executable, str(ROOT / "scripts/check_release_version.py"), "--tag", tag],
        cwd=ROOT,
        check=False,
        capture_output=True,
        text=True,
    )
    assert completed.returncode != 0
