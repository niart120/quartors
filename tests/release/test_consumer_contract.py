"""M7 wheel-only consumer project contract."""

from __future__ import annotations

import re
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
CONSUMER = ROOT / "consumer-smoke"


def test_consumer_project_is_standalone_and_private_free() -> None:
    """Require the M7 consumer layout without repository-private imports."""
    pyproject = CONSUMER / "pyproject.toml"
    test_file = CONSUMER / "tests" / "test_end_to_end.py"

    assert pyproject.is_file()
    assert test_file.is_file()

    source = test_file.read_text(encoding="utf-8")
    forbidden = ("quartors._native", "tests.python", "crates/", "bindings/")
    assert all(value not in source for value in forbidden)
    assert "import quartors" in source
    assert "SelfPlaySession" in source
    assert "DatasetWriter" in source
    assert "ArenaSession" in source


def test_readme_python_examples_execute() -> None:
    """Execute every Python fenced block published in the README."""
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    snippets = re.findall(r"```python\n(.*?)```", readme, flags=re.DOTALL)
    assert snippets
    for snippet in snippets:
        exec(compile(snippet, "README.md", "exec"), {})  # noqa: S102


@pytest.mark.parametrize(
    "required_expression",
    [
        "quartors.State.initial()",
        "quartors.Mcts(",
        "quartors.SelfPlaySession(",
        "quartors.Dataset.open(",
        "quartors.ArenaSession(",
    ],
)
def test_consumer_covers_m7_acceptance_surfaces(required_expression: str) -> None:
    """Keep the standalone consumer aligned with the M7 acceptance scenario."""
    source = (CONSUMER / "tests" / "test_end_to_end.py").read_text(encoding="utf-8")
    assert required_expression in source
