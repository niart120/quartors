import threading
from pathlib import Path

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
        quartors.SelfPlayConfig(games=2, concurrent_games=2, max_buffered_samples=33)


def test_selfplay_session_rejects_every_concurrent_drive_method() -> None:
    session = quartors.SelfPlaySession(
        quartors.SelfPlayConfig(games=1, concurrent_games=1, max_buffered_samples=32)
    )
    policy = np.zeros((0, *quartors.ACTION_SHAPE), dtype=np.float32)
    values = np.zeros((0,), dtype=np.float32)

    assert session._session_lock.acquire(blocking=False)
    try:
        calls = (
            lambda: session.next_inference_batch(1),
            lambda: session.submit_inference(0, policy, values),
            session.drain_samples,
            session.finish,
        )
        for call in calls:
            with pytest.raises(quartors.ProtocolError, match="already being driven"):
                call()
    finally:
        session._session_lock.release()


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

        assert request.observations.shape == (len(request), *quartors.OBSERVATION_SHAPE)
        assert request.observations.dtype == np.float32
        assert request.action_masks.shape == (len(request), *quartors.ACTION_SHAPE)
        assert request.action_masks.dtype == np.bool_
        assert request.model_slots.shape == (len(request),)
        assert request.model_slots.dtype == np.uint8
        for array in (request.observations, request.action_masks, request.model_slots):
            assert array.flags.c_contiguous
            assert not array.flags.writeable

        dtype = np.float64 if not saw_float64_submit else np.float32
        logits = np.zeros((len(request), *quartors.ACTION_SHAPE), dtype=dtype)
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
            np.zeros((len(request), quartors.ACTION_SIZE), dtype=np.float32),
            np.zeros((len(request),), dtype=np.float32),
        )
    with pytest.raises(quartors.InvalidInferenceError, match="dtype"):
        session.submit_inference(
            request.id,
            np.zeros((len(request), *quartors.ACTION_SHAPE), dtype=np.int64),
            np.zeros((len(request),), dtype=np.float32),
        )
    values = np.zeros((len(request),), dtype=np.float32)
    values[0] = np.nan
    with pytest.raises(quartors.InvalidInferenceError, match="finite"):
        session.submit_inference(
            request.id,
            np.zeros((len(request), *quartors.ACTION_SHAPE), dtype=np.float32),
            values,
        )

    session.submit_inference(
        request.id,
        np.full((len(request), *quartors.ACTION_SHAPE), 1e300, dtype=np.float64),
        np.zeros((len(request),), dtype=np.float32),
    )


def test_dataset_writer_appends_drained_batches_and_reopens_them(tmp_path: Path) -> None:
    path = tmp_path / "external"
    session = quartors.SelfPlaySession(config())
    with quartors.DatasetWriter.create(
        path, shard_samples=13, metadata={"model_version": 11}
    ) as writer:
        while not session.is_finished:
            if (batch := session.drain_samples(max_samples=7)) is not None:
                writer.append(batch)
            request = session.next_inference_batch(3)
            if request is not None:
                writer_values = np.zeros((len(request),), dtype=np.float32)
                session.submit_inference(
                    request.id,
                    np.zeros((len(request), *quartors.ACTION_SHAPE), dtype=np.float32),
                    writer_values,
                )
        while (batch := session.drain_samples(max_samples=7)) is not None:
            writer.append(batch)

    dataset = quartors.Dataset.open(path)
    dataset.validate(deep=True)
    assert len(dataset) == session.finish().samples_generated
    assert dataset.metadata == {"model_version": 11}


def test_dataset_writer_context_failure_remains_incomplete(tmp_path: Path) -> None:
    path = tmp_path / "incomplete"
    with pytest.raises(RuntimeError, match="abort"), quartors.DatasetWriter.create(path):
        raise RuntimeError("abort")
    with pytest.raises(quartors.DatasetError, match="incomplete"):
        quartors.Dataset.open(path)


def test_blocking_selfplay_writes_dataset_while_releasing_the_gil(tmp_path: Path) -> None:
    path = tmp_path / "blocking"
    ready = threading.Event()
    go = threading.Event()
    stop = threading.Event()
    counter = 0

    def worker() -> None:
        nonlocal counter
        ready.set()
        go.wait()
        while not stop.is_set():
            counter += 1

    thread = threading.Thread(target=worker)
    thread.start()
    try:
        assert ready.wait(timeout=1.0)
        go.set()
        summary = quartors.selfplay_to_dataset(
            path,
            quartors.SelfPlayConfig(
                games=4,
                concurrent_games=2,
                mcts=quartors.MctsConfig(simulations=64),
                max_buffered_samples=64,
            ),
            quartors.RolloutEvaluator(rollouts_per_leaf=2),
            shard_samples=17,
        )
    finally:
        go.set()
        stop.set()
        thread.join(timeout=1.0)

    assert not thread.is_alive()
    assert counter > 0
    dataset = quartors.Dataset.open(path)
    dataset.validate(deep=True)
    assert len(dataset) == summary.samples_generated
    assert summary.games_completed == 4
