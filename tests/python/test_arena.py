import threading

import numpy as np
import pytest

import quartors


def test_arena_session_rejects_every_concurrent_drive_method() -> None:
    config = quartors.ArenaConfig(games=2, concurrent_games=1)
    external = quartors.AgentSpec.external_mcts(0, quartors.MctsConfig(simulations=1))
    session = quartors.ArenaSession(config, external, external)
    policy = np.zeros((0, *quartors.ACTION_SHAPE), dtype=np.float32)
    values = np.zeros((0,), dtype=np.float32)

    assert session._session_lock.acquire(blocking=False)
    try:
        calls = (
            lambda: session.next_inference_batch(1),
            lambda: session.submit_inference(0, policy, values),
            session.finish,
        )
        for call in calls:
            with pytest.raises(quartors.ProtocolError, match="already being driven"):
                call()
    finally:
        session._session_lock.release()


def test_arena_config_agents_and_blocking_results_are_public_and_validated() -> None:
    config = quartors.ArenaConfig(games=12, concurrent_games=4, paired_roles=True, seed=42)
    random = quartors.AgentSpec.random()

    result = quartors.run_arena(config, random, random)

    assert result.games == 12
    assert result.agent_a_wins + result.agent_b_wins + result.draws == 12
    assert result.agent_a_as_p0_wins + result.agent_a_as_p1_wins == result.agent_a_wins
    assert result.agent_b_as_p0_wins + result.agent_b_as_p1_wins == result.agent_b_wins
    assert 1.0 <= result.average_plies <= quartors.MAX_PLIES
    with pytest.raises(quartors.InvalidConfigurationError, match="even"):
        quartors.ArenaConfig(games=3, concurrent_games=1, paired_roles=True)
    with pytest.raises(quartors.InvalidConfigurationError, match="model_slot"):
        quartors.AgentSpec.external_mcts(256, quartors.MctsConfig(simulations=2))


def test_external_arena_routes_readonly_numpy_batches_by_model_slot() -> None:
    mcts = quartors.MctsConfig(simulations=4)
    session = quartors.ArenaSession(
        quartors.ArenaConfig(games=4, concurrent_games=4, paired_roles=True, seed=17),
        quartors.AgentSpec.external_mcts(0, mcts),
        quartors.AgentSpec.external_mcts(1, mcts),
    )
    saw_mixed_slots = False
    checked_recoverable_errors = False

    while not session.is_finished:
        request = session.next_inference_batch(16)
        if request is None:
            assert session.is_finished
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
        saw_mixed_slots |= 0 in request.model_slots and 1 in request.model_slots
        if not checked_recoverable_errors:
            with pytest.raises(quartors.InvalidInferenceError, match="policy_logits"):
                session.submit_inference(
                    request.id,
                    np.zeros((len(request), quartors.ACTION_SIZE), dtype=np.float32),
                    np.zeros((len(request),), dtype=np.float32),
                )
            invalid_values = np.zeros((len(request),), dtype=np.float32)
            invalid_values[0] = np.nan
            with pytest.raises(quartors.InvalidInferenceError, match="finite"):
                session.submit_inference(
                    request.id,
                    np.zeros((len(request), *quartors.ACTION_SHAPE), dtype=np.float32),
                    invalid_values,
                )
            checked_recoverable_errors = True
        logits = np.zeros((len(request), *quartors.ACTION_SHAPE), dtype=np.float64)
        flat_logits = logits.reshape(len(request), quartors.ACTION_SIZE)
        flat_masks = request.action_masks.reshape(len(request), quartors.ACTION_SIZE)
        for row, (slot, mask) in enumerate(zip(request.model_slots, flat_masks, strict=True)):
            legal_indices = np.flatnonzero(mask)
            preferred = legal_indices[0] if slot == 0 else legal_indices[-1]
            flat_logits[row, preferred] = 4.0
        values = np.where(request.model_slots == 0, 0.25, -0.25).astype(np.float64)
        session.submit_inference(request.id, logits, values)

    assert saw_mixed_slots
    assert checked_recoverable_errors
    assert session.finish().games == 4


def test_blocking_arena_releases_the_gil() -> None:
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
        result = quartors.run_arena(
            quartors.ArenaConfig(games=8, concurrent_games=2, paired_roles=True),
            quartors.AgentSpec.rollout_mcts(
                quartors.MctsConfig(simulations=64), rollouts_per_leaf=2
            ),
            quartors.AgentSpec.random(),
        )
    finally:
        go.set()
        stop.set()
        thread.join(timeout=1.0)

    assert result.games == 8
    assert not thread.is_alive()
    assert counter > 0
