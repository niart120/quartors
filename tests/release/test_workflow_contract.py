"""Mechanical contract for the M7 release workflow and runbook."""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path
from typing import cast

import pytest
import yaml

ROOT = Path(__file__).resolve().parents[2]
WORKFLOW = ROOT / ".github" / "workflows" / "release.yml"


def _action_refs(value: object) -> list[str]:
    """Collect action references from parsed workflow data."""
    if isinstance(value, dict):
        mapping = cast("dict[str, object]", value)
        action = mapping.get("uses")
        refs = [action] if isinstance(action, str) else []
        for nested in mapping.values():
            refs.extend(_action_refs(nested))
        return refs
    if isinstance(value, list):
        refs: list[str] = []
        for nested in value:
            refs.extend(_action_refs(nested))
        return refs
    return []


def _run_commands(workflow: object, job_name: str) -> list[str]:
    """Return run-step commands for one parsed workflow job."""
    root = cast("dict[str, object]", workflow)
    jobs = cast("dict[str, object]", root["jobs"])
    job = cast("dict[str, object]", jobs[job_name])
    steps = cast("list[object]", job["steps"])
    commands: list[str] = []
    for step in steps:
        if isinstance(step, dict):
            command = cast("dict[str, object]", step).get("run")
            if isinstance(command, str):
                commands.append(command)
    return commands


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

    matrix = jobs["build-wheels"]["strategy"]["matrix"]
    assert set(matrix["os"]) == {"ubuntu-latest", "macos-latest", "windows-latest"}
    assert set(matrix["python-version"]) == {"3.13", "3.14"}

    assert jobs["assemble"]["permissions"]["id-token"] == "write"
    assert jobs["publish-testpypi"]["environment"]["name"] == "testpypi"
    assert jobs["publish-testpypi"]["permissions"]["id-token"] == "write"
    assert jobs["publish-pypi"]["environment"]["name"] == "pypi"
    assert jobs["publish-pypi"]["permissions"]["id-token"] == "write"

    for job_name in ("publish-testpypi", "publish-pypi"):
        publish_step = next(
            step
            for step in jobs[job_name]["steps"]
            if step.get("name") == "Publish package distributions"
        )
        assert publish_step["uses"].startswith("pypa/gh-action-pypi-publish@")

    assert all("twine upload" not in command for command in _run_commands(workflow, "assemble"))


def test_release_workflow_actions_are_pinned_to_commits() -> None:
    """Reject mutable action tags in the publication boundary."""
    workflow = yaml.safe_load(WORKFLOW.read_text(encoding="utf-8"))
    action_refs = _action_refs(workflow)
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


def test_release_workflow_packages_the_current_v2_fixture() -> None:
    """Publish the v2 golden fixture instead of presenting v1 as current."""
    workflow = WORKFLOW.read_text(encoding="utf-8")
    assert "quartors-format-v2-fixture" in workflow
    assert "-C tests/fixtures dataset-v2" in workflow
    assert "quartors-format-v1-fixture" not in workflow


@pytest.mark.parametrize("tag", ["0.1.1", "v0.1.2", "v0.1.1rc1"])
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
