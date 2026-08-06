"""Install the current-interpreter wheel and verify the version 2 package boundary."""

from __future__ import annotations

import importlib.metadata
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WHEEL_DIR = ROOT / "target" / "wheels"


def wheel_count_error(version: str, interpreter_tag: str, count: int) -> RuntimeError:
    """Return a diagnostic for an ambiguous wheel selection."""
    return RuntimeError(
        f"expected one quartors {version} {interpreter_tag} wheel in {WHEEL_DIR}, found {count}"
    )


def missing_uv_error() -> RuntimeError:
    """Return the missing verifier dependency diagnostic."""
    return RuntimeError("uv executable is required for wheel verification")


def current_wheel() -> Path:
    """Return the current project wheel matching the running CPython version."""
    with (ROOT / "pyproject.toml").open("rb") as pyproject_file:
        version = str(tomllib.load(pyproject_file)["project"]["version"])
    interpreter_tag = f"cp{sys.version_info.major}{sys.version_info.minor}"
    candidates = sorted(
        WHEEL_DIR.glob(f"quartors-{version}-{interpreter_tag}-{interpreter_tag}-*.whl")
    )
    if len(candidates) != 1:
        raise wheel_count_error(version, interpreter_tag, len(candidates))
    return candidates[0]


def assert_typed_wheel(wheel: Path) -> None:
    """Check the typed marker, native stub, and compiled extension entries."""
    with zipfile.ZipFile(wheel) as archive:
        members = set(archive.namelist())
    assert "quartors/py.typed" in members
    assert "quartors/_native.pyi" in members
    assert any(
        member.startswith("quartors/_native.") and member != "quartors/_native.pyi"
        for member in members
    )


def venv_python(venv: Path) -> Path:
    """Return the platform-specific interpreter inside ``venv``."""
    return venv / ("Scripts/python.exe" if sys.platform == "win32" else "bin/python")


def run_checked(command: list[str], *, cwd: Path = ROOT) -> None:
    """Run one wheel verification command and fail with its exit status."""
    subprocess.run(command, cwd=cwd, check=True)  # noqa: S603


def main() -> None:
    """Verify wheel contents, installed tests, and private-free consumers."""
    wheel = current_wheel()
    assert_typed_wheel(wheel)
    uv = shutil.which("uv")
    if uv is None:
        raise missing_uv_error()

    with tempfile.TemporaryDirectory(prefix="quartors-wheel-") as temporary:
        temp = Path(temporary)
        venv = temp / "venv"
        run_checked([uv, "venv", "--python", sys.executable, str(venv)])
        python = venv_python(venv)
        pytest_version = importlib.metadata.version("pytest")
        run_checked(
            [
                uv,
                "pip",
                "install",
                "--python",
                str(python),
                str(wheel),
                f"pytest=={pytest_version}",
            ]
        )
        run_checked([str(python), "-I", "-m", "pytest", "tests/python", "-q"])
        run_checked([str(python), "-I", str(ROOT / "tests/python/wheel_public_api_smoke.py")])
        run_checked(
            [
                str(python),
                "-I",
                str(ROOT / "tests/python/wheel_selfplay_smoke.py"),
                str(temp / "selfplay-dataset"),
            ]
        )
        run_checked(
            [
                str(python),
                "-I",
                str(ROOT / "tests/python/wheel_data_smoke.py"),
                str(ROOT / "tests/fixtures/dataset-v2"),
            ]
        )
        run_checked([str(python), "-I", str(ROOT / "tests/python/wheel_arena_smoke.py")])
        run_checked(
            [
                str(python),
                "-I",
                "-m",
                "pytest",
                str(ROOT / "consumer-smoke/tests"),
                "-q",
                "--basetemp",
                str(temp / "consumer-pytest"),
            ]
        )


if __name__ == "__main__":
    main()
