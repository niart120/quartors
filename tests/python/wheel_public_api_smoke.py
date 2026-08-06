"""Private-module-free consumer smoke for the version 2 public surface."""

from quartors import (
    ACTION_AXIS_SIZE,
    ACTION_ENCODING_VERSION,
    ACTION_NONE_INDEX,
    ACTION_SHAPE,
    ACTION_SIZE,
    BOARD_SIZE,
    DATASET_FORMAT_VERSION,
    MAX_PLIES,
    OBSERVATION_SHAPE,
    OBSERVATION_VERSION,
    STATE_ENCODING_VERSION,
    Action,
    AgentSpec,
    ArenaConfig,
    ArenaResult,
    ArenaSession,
    BoardSymmetry,
    BuildInfo,
    CorruptDatasetError,
    Dataset,
    DatasetError,
    DatasetWriter,
    IllegalActionError,
    InferenceBatch,
    InvalidConfigurationError,
    InvalidInferenceError,
    Mcts,
    MctsConfig,
    Outcome,
    Player,
    ProtocolError,
    QuartorsError,
    RolloutEvaluator,
    SampleBatch,
    SearchResult,
    SelfPlayConfig,
    SelfPlayProgress,
    SelfPlaySession,
    SelfPlaySummary,
    State,
    TerminalStateError,
    UniformEvaluator,
    VersionMismatchError,
    __version__,
    build_info,
    encode_states,
    run_arena,
    selfplay_to_dataset,
    transform_action,
)


def main() -> None:
    """Exercise package metadata and one public search without private imports."""
    public_objects = (
        AgentSpec,
        Action,
        ArenaConfig,
        ArenaResult,
        ArenaSession,
        BoardSymmetry,
        BuildInfo,
        CorruptDatasetError,
        Dataset,
        DatasetError,
        DatasetWriter,
        IllegalActionError,
        InferenceBatch,
        InvalidConfigurationError,
        InvalidInferenceError,
        Mcts,
        MctsConfig,
        Outcome,
        Player,
        ProtocolError,
        QuartorsError,
        RolloutEvaluator,
        SampleBatch,
        SearchResult,
        SelfPlayConfig,
        SelfPlayProgress,
        SelfPlaySession,
        SelfPlaySummary,
        State,
        TerminalStateError,
        UniformEvaluator,
        VersionMismatchError,
        encode_states,
        run_arena,
        selfplay_to_dataset,
        transform_action,
    )
    assert all(value.__module__ == "quartors" for value in public_objects)
    assert __version__ == build_info().package_version == "0.2.0"
    assert build_info().target_arch
    assert build_info().target_os
    assert (
        ACTION_AXIS_SIZE,
        ACTION_NONE_INDEX,
        ACTION_SHAPE,
        ACTION_SIZE,
        BOARD_SIZE,
        MAX_PLIES,
        OBSERVATION_SHAPE,
        OBSERVATION_VERSION,
        ACTION_ENCODING_VERSION,
        STATE_ENCODING_VERSION,
        DATASET_FORMAT_VERSION,
    ) == (17, 16, (17, 17), 289, 4, 17, (26, 4, 4), 2, 2, 2, 2)

    result = Mcts(MctsConfig(simulations=2), UniformEvaluator()).search(State.initial(), seed=1)
    assert isinstance(result, SearchResult)
    assert result.visit_counts.sum() == 2
    assert isinstance(result.select_action(seed=2), Action)


if __name__ == "__main__":
    main()
