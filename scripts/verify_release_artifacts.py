"""Verify wheel/sdist metadata, v2 fixtures, SBOM, and sdist rebuild."""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile
from email import policy
from email.parser import BytesParser
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from email.message import Message

ROOT = Path(__file__).resolve().parents[1]


def require(condition: bool, message: str) -> None:
    """Raise a release diagnostic when an artifact contract is not satisfied."""
    if not condition:
        raise RuntimeError(message)


def missing_maturin_error() -> RuntimeError:
    """Return the diagnostic for a missing sdist build dependency."""
    return RuntimeError("maturin executable is required for sdist rebuild")


def project_version() -> str:
    """Return the release version from Python package metadata."""
    pyproject = tomllib.loads((ROOT / "pyproject.toml").read_text(encoding="utf-8"))
    return str(pyproject["project"]["version"])


def wheel_metadata(archive: zipfile.ZipFile) -> Message:
    """Read the one Core Metadata document from a wheel."""
    metadata_files = [name for name in archive.namelist() if name.endswith(".dist-info/METADATA")]
    require(
        len(metadata_files) == 1, f"expected one wheel METADATA file, found {len(metadata_files)}"
    )
    return BytesParser(policy=policy.default).parsebytes(archive.read(metadata_files[0]))


def verify_wheel(wheel: Path, version: str) -> None:
    """Verify metadata and mandatory typed/native/license/SBOM wheel entries."""
    require(wheel.is_file(), f"wheel does not exist: {wheel}")
    with zipfile.ZipFile(wheel) as archive:
        names = set(archive.namelist())
        metadata = wheel_metadata(archive)
        require(metadata["Name"] == "quartors", f"unexpected wheel name: {metadata['Name']}")
        require(metadata["Version"] == version, f"unexpected wheel version: {metadata['Version']}")
        require(metadata["Requires-Python"] == ">=3.13", "wheel Requires-Python must be >=3.13")
        require(metadata["License-Expression"] == "MIT", "wheel license must be MIT")
        require("quartors/py.typed" in names, "wheel is missing quartors/py.typed")
        require("quartors/_native.pyi" in names, "wheel is missing quartors/_native.pyi")
        require(
            any(
                name.startswith("quartors/_native.") and name != "quartors/_native.pyi"
                for name in names
            ),
            "wheel is missing the native extension",
        )
        require(
            any(name.endswith(".dist-info/licenses/LICENSE") for name in names),
            "wheel is missing LICENSE",
        )
        sboms = [
            name
            for name in names
            if name.endswith(".dist-info/sboms/quartors-python.cyclonedx.json")
        ]
        require(len(sboms) == 1, f"expected one CycloneDX SBOM, found {len(sboms)}")
        sbom = json.loads(archive.read(sboms[0]))
        require(sbom.get("bomFormat") == "CycloneDX", "wheel SBOM is not CycloneDX")


def verify_sdist(sdist: Path, version: str) -> str:
    """Verify source metadata and compatibility artifacts, returning its root name."""
    require(sdist.is_file(), f"sdist does not exist: {sdist}")
    root = f"quartors-{version}"
    required = {
        f"{root}/Cargo.lock",
        f"{root}/Cargo.toml",
        f"{root}/pyproject.toml",
        f"{root}/LICENSE",
        f"{root}/README.md",
        f"{root}/CHANGELOG.md",
        f"{root}/spec/initial/api.md",
        f"{root}/tests/fixtures/dataset-v1/manifest.json",
        f"{root}/tests/fixtures/dataset-v1/shards/000000.qds",
        f"{root}/tests/fixtures/dataset-v1/shards/000001.qds",
        f"{root}/tests/fixtures/dataset-v2/manifest.json",
        f"{root}/tests/fixtures/dataset-v2/shards/000000.qds",
        f"{root}/tests/fixtures/dataset-v2/shards/000001.qds",
    }
    with tarfile.open(sdist, "r:gz") as archive:
        names = set(archive.getnames())
    missing = sorted(required - names)
    require(not missing, f"sdist is missing required files: {missing}")
    return root


def rebuild_sdist(sdist: Path, root_name: str, output: Path) -> Path:
    """Build a wheel from only the extracted sdist source tree."""
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    maturin = shutil.which("maturin")
    if maturin is None:
        raise missing_maturin_error()
    with tempfile.TemporaryDirectory(prefix="quartors-sdist-") as temporary:
        extracted = Path(temporary)
        with tarfile.open(sdist, "r:gz") as archive:
            archive.extractall(extracted, filter="data")
        source = extracted / root_name
        subprocess.run(  # noqa: S603
            [maturin, "build", "--release", "--locked", "--out", str(output)],
            cwd=source,
            check=True,
        )
    interpreter_tag = f"cp{sys.version_info.major}{sys.version_info.minor}"
    candidates = sorted(output.glob(f"quartors-*-{interpreter_tag}-{interpreter_tag}-*.whl"))
    require(
        len(candidates) == 1,
        f"expected one rebuilt {interpreter_tag} wheel, found {len(candidates)}",
    )
    return candidates[0]


def parse_args() -> argparse.Namespace:
    """Parse explicit artifact paths."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wheel", type=Path, required=True)
    parser.add_argument("--sdist", type=Path, required=True)
    parser.add_argument("--rebuilt-wheel-dir", type=Path, required=True)
    return parser.parse_args()


def main() -> None:
    """Verify release artifacts and a wheel rebuilt from only the sdist."""
    args = parse_args()
    version = project_version()
    verify_wheel(args.wheel, version)
    root_name = verify_sdist(args.sdist, version)
    args.rebuilt_wheel_dir.mkdir(parents=True, exist_ok=True)
    rebuilt = rebuild_sdist(args.sdist, root_name, args.rebuilt_wheel_dir)
    verify_wheel(rebuilt, version)


if __name__ == "__main__":
    main()
