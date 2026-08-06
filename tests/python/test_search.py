from __future__ import annotations

import threading
import time

import numpy as np
import pytest

import quartors


def immediate_win_state() -> quartors.State:
    return quartors.State.initial().apply_many(
        (
            quartors.Action.give_only(0),
            quartors.Action.place_and_give(0, 3),
            quartors.Action.place_and_give(1, 5),
            quartors.Action.place_and_give(2, 6),
        )
    )


def terminal_state() -> quartors.State:
    return immediate_win_state().apply(quartors.Action.place_only(3))


def test_search_types_are_top_level_and_config_is_validated_and_frozen() -> None:
    config = quartors.MctsConfig(simulations=64, c_puct=1.25, max_nodes=1024)

    assert config.simulations == 64
    assert config.c_puct == 1.25
    assert config.max_nodes == 1024
    assert "simulations=64" in repr(config)
    attribute_name = "simulations"
    with pytest.raises((AttributeError, TypeError)):
        setattr(config, attribute_name, 2)
    with pytest.raises(quartors.InvalidConfigurationError, match="simulations"):
        quartors.MctsConfig(simulations=0)
    with pytest.raises(quartors.InvalidConfigurationError, match="c_puct"):
        quartors.MctsConfig(c_puct=float("nan"))
    with pytest.raises(quartors.InvalidConfigurationError, match="max_nodes"):
        quartors.MctsConfig(max_nodes=1)
    assert isinstance(quartors.UniformEvaluator(), quartors.UniformEvaluator)
    assert quartors.RolloutEvaluator().rollouts_per_leaf == 1


def test_uniform_search_is_seeded_and_returns_independent_numpy_arrays() -> None:
    mcts = quartors.Mcts(quartors.MctsConfig(simulations=128), quartors.UniformEvaluator())
    first = mcts.search(immediate_win_state(), seed=42)
    second = mcts.search(immediate_win_state(), seed=42)

    assert first.simulations == 128
    assert first.root_value > 0.0
    assert np.array_equal(first.visit_counts, second.visit_counts)
    assert np.array_equal(first.policy, second.policy)
    assert first.visit_counts.shape == quartors.ACTION_SHAPE
    assert first.visit_counts.dtype == np.uint32
    assert first.visit_counts.flags.c_contiguous
    assert first.policy.shape == quartors.ACTION_SHAPE
    assert first.policy.dtype == np.float32
    assert first.policy.flags.c_contiguous
    assert np.isclose(first.policy.sum(), 1.0)
    assert first.select_action(temperature=0.0, seed=7) == quartors.Action.place_only(3)

    visits = first.visit_counts
    policy = first.policy
    visits[:] = 0
    policy[:] = 0.0
    assert first.visit_counts.sum() == 128
    assert np.isclose(first.policy.sum(), 1.0)


def test_search_validates_terminal_state_temperature_and_root_noise() -> None:
    mcts = quartors.Mcts(quartors.MctsConfig(simulations=8), quartors.UniformEvaluator())

    with pytest.raises(quartors.TerminalStateError):
        mcts.search(terminal_state(), seed=1)
    result = mcts.search(quartors.State.initial(), seed=1)
    with pytest.raises(quartors.InvalidConfigurationError, match="temperature"):
        result.select_action(temperature=-1.0, seed=1)
    with pytest.raises(quartors.InvalidConfigurationError, match="dirichlet"):
        mcts.search(
            quartors.State.initial(),
            seed=1,
            add_root_noise=True,
            dirichlet_alpha=0.0,
        )
    with pytest.raises(quartors.InvalidConfigurationError, match="fraction"):
        mcts.search(
            quartors.State.initial(),
            seed=1,
            add_root_noise=True,
            root_noise_fraction=1.1,
        )


def test_rollout_search_and_root_noise_are_reproducible() -> None:
    config = quartors.MctsConfig(simulations=64)
    evaluator = quartors.RolloutEvaluator(rollouts_per_leaf=2, rollout_limit=quartors.MAX_PLIES)
    first = quartors.Mcts(config, evaluator).search(
        quartors.State.initial(),
        seed=99,
        add_root_noise=True,
        dirichlet_alpha=0.3,
        root_noise_fraction=0.25,
    )
    second = quartors.Mcts(config, evaluator).search(
        quartors.State.initial(),
        seed=99,
        add_root_noise=True,
        dirichlet_alpha=0.3,
        root_noise_fraction=0.25,
    )

    assert np.array_equal(first.visit_counts, second.visit_counts)
    assert first.root_value == second.root_value


def test_search_releases_the_gil() -> None:
    mcts = quartors.Mcts(
        quartors.MctsConfig(simulations=1_000),
        quartors.RolloutEvaluator(rollouts_per_leaf=1),
    )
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
        mcts.search(quartors.State.initial(), seed=123)
    finally:
        go.set()
        stop.set()
        thread.join(timeout=1.0)

    assert not thread.is_alive()
    assert counter > 0


def test_one_mcts_instance_rejects_concurrent_search_calls() -> None:
    mcts = quartors.Mcts(
        quartors.MctsConfig(simulations=1_000),
        quartors.RolloutEvaluator(rollouts_per_leaf=1),
    )
    failures: list[Exception] = []

    def first_search() -> None:
        try:
            mcts.search(quartors.State.initial(), seed=8080)
        except Exception as error:  # noqa: BLE001 - propagate worker failure to the test thread
            failures.append(error)

    thread = threading.Thread(target=first_search)
    thread.start()
    deadline = time.monotonic() + 1.0
    while not mcts._search_lock.locked() and time.monotonic() < deadline:
        time.sleep(0.001)
    assert mcts._search_lock.locked()

    with pytest.raises(quartors.ProtocolError, match="already running"):
        mcts.search(quartors.State.initial(), seed=8081)
    thread.join(timeout=10.0)

    assert not thread.is_alive()
    assert failures == []
