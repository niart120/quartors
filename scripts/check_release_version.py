"""Reject a release tag that disagrees with Python and Rust package metadata."""

from __future__ import annotations

import argparse
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
QUARTORS_PACKAGES = {
    "quartors-arena",
    "quartors-core",
    "quartors-data",
    "quartors-python",
    "quartors-search",
    "quartors-selfplay",
    "quartors-solver",
}


def release_error(message: str) -> RuntimeError:
    """Return a release metadata diagnostic."""
    return RuntimeError(message)


def metadata_version() -> str:
    """Return the one version shared by Python metadata and Rust packages."""
    pyproject = tomllib.loads((ROOT / "pyproject.toml").read_text(encoding="utf-8"))
    cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    python_version = str(pyproject["project"]["version"])
    workspace_version = str(cargo["workspace"]["package"]["version"])
    if python_version != workspace_version:
        error = release_error(
            f"Python version {python_version} does not match Rust workspace {workspace_version}"
        )
        raise error

    locked = {
        str(package["name"]): str(package["version"])
        for package in lock["package"]
        if package["name"] in QUARTORS_PACKAGES
    }
    if set(locked) != QUARTORS_PACKAGES:
        missing = sorted(QUARTORS_PACKAGES - set(locked))
        error = release_error(f"Cargo.lock is missing workspace packages: {missing}")
        raise error
    mismatched = {name: version for name, version in locked.items() if version != python_version}
    if mismatched:
        error = release_error(
            f"Cargo.lock package versions do not match {python_version}: {mismatched}"
        )
        raise error
    return python_version


def validate_tag(tag: str, version: str) -> None:
    """Require an exact stable ``v<version>`` tag."""
    if re.fullmatch(r"v\d+\.\d+\.\d+", tag) is None:
        error = release_error(f"release tag must be stable vMAJOR.MINOR.PATCH, got {tag!r}")
        raise error
    if tag != f"v{version}":
        error = release_error(f"release tag {tag!r} does not match package version {version!r}")
        raise error


def parse_args() -> argparse.Namespace:
    """Parse tag validation or version-printing mode."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag")
    parser.add_argument("--print-version", action="store_true")
    return parser.parse_args()


def main() -> None:
    """Validate aligned metadata and the requested tag."""
    args = parse_args()
    version = metadata_version()
    if args.tag is not None:
        validate_tag(args.tag, version)
    if args.print_version:
        sys.stdout.write(f"{version}\n")


if __name__ == "__main__":
    main()
