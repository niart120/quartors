"""M7 wheel-only consumer project contract."""

from __future__ import annotations

import ast
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CONSUMER = ROOT / "consumer-smoke"


def _imported_names(source: str) -> set[str]:
    """Return module names represented by Python import syntax."""
    tree = ast.parse(source, filename="consumer-smoke/tests/test_end_to_end.py")
    imported: set[str] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            imported.update(alias.name for alias in node.names)
        elif isinstance(node, ast.ImportFrom) and node.module is not None:
            imported.update(f"{node.module}.{alias.name}" for alias in node.names)
    return imported


def test_consumer_project_is_standalone_and_private_free() -> None:
    """Require the M7 consumer layout without repository-private imports."""
    pyproject = CONSUMER / "pyproject.toml"
    test_file = CONSUMER / "tests" / "test_end_to_end.py"

    assert pyproject.is_file()
    assert test_file.is_file()

    imported_names = _imported_names(test_file.read_text(encoding="utf-8"))
    forbidden_prefixes = ("quartors._native", "tests.python", "crates", "bindings")
    assert not any(
        imported == forbidden or imported.startswith(f"{forbidden}.")
        for imported in imported_names
        for forbidden in forbidden_prefixes
    )


def test_readme_python_examples_execute() -> None:
    """Execute every Python fenced block published in the README."""
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    snippets = re.findall(r"```python\n(.*?)```", readme, flags=re.DOTALL)
    assert snippets
    for snippet in snippets:
        exec(compile(snippet, "README.md", "exec"), {})  # noqa: S102
