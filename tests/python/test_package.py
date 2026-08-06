from dataclasses import FrozenInstanceError
from importlib.metadata import version

import pytest

import quartors
from quartors import arena, core, data, inference, search, selfplay


def test_public_package_exposes_distribution_version() -> None:
    assert quartors.__version__ == version("quartors") == "0.2.0"


def test_public_package_exposes_complete_m6_surface_and_build_information() -> None:
    required_names = {
        "State",
        "Action",
        "Player",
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
    assert quartors.DATASET_FORMAT_VERSION == 2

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
        core: ("Action", "State", "encode_states", "transform_action"),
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

    public_exceptions = (
        quartors.QuartorsError,
        quartors.IllegalActionError,
        quartors.TerminalStateError,
        quartors.InvalidConfigurationError,
        quartors.ProtocolError,
        quartors.InvalidInferenceError,
        quartors.DatasetError,
        quartors.VersionMismatchError,
        quartors.CorruptDatasetError,
    )
    assert all(error.__module__ == "quartors" for error in public_exceptions)


def test_public_sessions_agents_and_batches_have_diagnostic_repr() -> None:
    selfplay_config = quartors.SelfPlayConfig(games=1, concurrent_games=1)
    selfplay_session = quartors.SelfPlaySession(selfplay_config)
    random_agent = quartors.AgentSpec.random()
    arena_config = quartors.ArenaConfig(games=2, concurrent_games=1)
    arena_session = quartors.ArenaSession(arena_config, random_agent, random_agent)
    dataset = quartors.Dataset.open("tests/fixtures/dataset-v2")
    batch = next(dataset.iter_batches(1))

    assert "games=1" in repr(selfplay_session)
    assert "games_started=0" in repr(selfplay_session)
    assert repr(random_agent) == "AgentSpec.random()"
    assert "games=2" in repr(arena_session)
    assert "finished=False" in repr(arena_session)
    assert repr(batch) == "SampleBatch(samples=1)"
