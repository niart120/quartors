import numpy as np
import pytest

import quartors


def config() -> quartors.SelfPlayConfig:
    return quartors.SelfPlayConfig(
        games=5,
        concurrent_games=3,
        mcts=quartors.MctsConfig(simulations=2),
        seed=73,
        model_version=11,
        max_buffered_samples=96,
    )


def test_selfplay_config_is_validated_and_frozen() -> None:
    value = config()
    assert value.games == 5
    attribute_name = "games"
    with pytest.raises((AttributeError, TypeError)):
        setattr(value, attribute_name, 4)
    with pytest.raises(quartors.InvalidConfigurationError, match="games"):
        quartors.SelfPlayConfig(games=0)
    with pytest.raises(quartors.InvalidConfigurationError, match="max_buffered_samples"):
        quartors.SelfPlayConfig(games=2, concurrent_games=2, max_buffered_samples=63)


def test_external_session_returns_readonly_numpy_batches_and_all_samples() -> None:
    session = quartors.SelfPlaySession(config())
    samples: list[quartors.SampleBatch] = []
    saw_float64_submit = False

    while not session.is_finished:
        request = session.next_inference_batch(2)
        if request is None:
            batch = session.drain_samples(max_samples=7)
            if batch is not None:
                samples.append(batch)
            continue

        assert request.observations.shape == (len(request), 10, 4, 4)
        assert request.observations.dtype == np.float32
        assert request.action_masks.shape == (len(request), 16)
        assert request.action_masks.dtype == np.bool_
        assert request.model_slots.shape == (len(request),)
        assert request.model_slots.dtype == np.uint8
        for array in (request.observations, request.action_masks, request.model_slots):
            assert array.flags.c_contiguous
            assert not array.flags.writeable

        dtype = np.float64 if not saw_float64_submit else np.float32
        logits = np.zeros((len(request), 16), dtype=dtype)
        values = np.zeros((len(request),), dtype=dtype)
        session.submit_inference(request.id, logits, values)
        saw_float64_submit = True

    while (batch := session.drain_samples(max_samples=7)) is not None:
        samples.append(batch)
    summary = session.finish()

    assert saw_float64_submit
    assert summary.games_completed == 5
    assert summary.samples_generated == sum(map(len, samples))
    assert sum((summary.p0_wins, summary.p1_wins, summary.draws)) == 5
    assert all(np.all(batch.model_versions == 11) for batch in samples)


def test_python_inference_shape_dtype_and_value_errors_are_specific() -> None:
    session = quartors.SelfPlaySession(
        quartors.SelfPlayConfig(
            games=1,
            concurrent_games=1,
            mcts=quartors.MctsConfig(simulations=2),
            max_buffered_samples=32,
        )
    )
    request = session.next_inference_batch(4)
    assert request is not None

    with pytest.raises(quartors.InvalidInferenceError, match="policy_logits"):
        session.submit_inference(
            request.id,
            np.zeros((len(request), 15), dtype=np.float32),
            np.zeros((len(request),), dtype=np.float32),
        )
    with pytest.raises(quartors.InvalidInferenceError, match="dtype"):
        session.submit_inference(
            request.id,
            np.zeros((len(request), 16), dtype=np.int64),
            np.zeros((len(request),), dtype=np.float32),
        )
    values = np.zeros((len(request),), dtype=np.float32)
    values[0] = np.nan
    with pytest.raises(quartors.InvalidInferenceError, match="finite"):
        session.submit_inference(
            request.id,
            np.zeros((len(request), 16), dtype=np.float32),
            values,
        )

    session.submit_inference(
        request.id,
        np.zeros((len(request), 16), dtype=np.float32),
        np.zeros((len(request),), dtype=np.float32),
    )
