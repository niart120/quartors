from dataclasses import FrozenInstanceError
from importlib.metadata import version

import pytest

import quartors
from quartors import arena, core, data, inference, search, selfplay


def test_public_package_exposes_distribution_version() -> None:
    assert quartors.__version__ == version("quartors") == "0.1.0"


def test_public_package_exposes_complete_m6_surface_and_build_information() -> None:
    required_names = {
        "State",
        "Player",
        "Phase",
        "Outcome",
        "BoardSymmetry",
        "Mcts",
        "MctsConfig",
        "UniformEvaluator",
        "RolloutEvaluator",
        "SearchResult",
        "InferenceBatch",
        "SelfPlayConfig",
        "SelfPlayProgress",
        "SelfPlaySession",
        "SelfPlaySummary",
        "AgentSpec",
        "ArenaConfig",
        "ArenaSession",
        "ArenaResult",
        "SampleBatch",
        "DatasetWriter",
        "Dataset",
        "encode_states",
        "transform_action",
        "selfplay_to_dataset",
        "run_arena",
        "BuildInfo",
        "build_info",
    }

    assert required_names <= set(quartors.__all__)
    assert quartors.DATASET_FORMAT_VERSION == 1

    build = quartors.build_info()
    assert isinstance(build, quartors.BuildInfo)
    assert build.package_version == quartors.__version__
    assert build.target_arch
    assert build.target_os
    with pytest.raises(FrozenInstanceError):
        type(build).__setattr__(build, "package_version", "modified")


def test_responsibility_modules_preserve_top_level_identity_and_module_metadata() -> None:
    module_exports = {
        arena: ("AgentSpec", "ArenaConfig", "ArenaResult", "ArenaSession", "run_arena"),
        core: ("State", "encode_states", "transform_action"),
        data: ("Dataset", "DatasetWriter", "SampleBatch"),
        inference: ("InferenceBatch",),
        search: ("Mcts", "MctsConfig", "RolloutEvaluator", "SearchResult", "UniformEvaluator"),
        selfplay: (
            "SelfPlayConfig",
            "SelfPlayProgress",
            "SelfPlaySession",
            "SelfPlaySummary",
            "selfplay_to_dataset",
        ),
    }

    for module, names in module_exports.items():
        for name in names:
            exported = getattr(module, name)
            assert exported is getattr(quartors, name)
            assert exported.__module__ == "quartors"
