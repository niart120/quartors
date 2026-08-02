from importlib.metadata import version

import quartors


def test_public_package_exposes_distribution_version() -> None:
    assert quartors.__version__ == version("quartors") == "0.1.0"

