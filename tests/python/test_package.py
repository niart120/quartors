from importlib.metadata import version

import quartors
from quartors import arena, core, data, inference, search, selfplay


def test_public_package_exposes_distribution_version() -> None:
    assert quartors.__version__ == version("quartors") == "0.1.0"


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
