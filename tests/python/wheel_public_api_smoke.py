"""Private-module-free consumer smoke for the complete M6 public surface."""

from quartors import (
    ACTION_ENCODING_VERSION,
    ACTION_SIZE,
    BOARD_SIZE,
    DATASET_FORMAT_VERSION,
    MAX_PLIES,
    OBSERVATION_SHAPE,
    OBSERVATION_VERSION,
    STATE_ENCODING_VERSION,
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
    Phase,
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
        Phase,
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
    assert __version__ == build_info().package_version == "0.1.0"
    assert build_info().target_arch
    assert build_info().target_os
    assert (
        ACTION_SIZE,
        BOARD_SIZE,
        MAX_PLIES,
        OBSERVATION_SHAPE,
        OBSERVATION_VERSION,
        ACTION_ENCODING_VERSION,
        STATE_ENCODING_VERSION,
        DATASET_FORMAT_VERSION,
    ) == (16, 4, 32, (10, 4, 4), 1, 1, 1, 1)

    result = Mcts(MctsConfig(simulations=2), UniformEvaluator()).search(State.initial(), seed=1)
    assert isinstance(result, SearchResult)
    assert result.visit_counts.sum() == 2


if __name__ == "__main__":
    main()
