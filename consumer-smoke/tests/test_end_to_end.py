"""End-to-end contract for an external quartors wheel consumer."""

from __future__ import annotations

from typing import TYPE_CHECKING

import numpy as np

import quartors

if TYPE_CHECKING:
    from pathlib import Path


def submit_zero_inference(
    session: quartors.SelfPlaySession | quartors.ArenaSession,
    request: quartors.InferenceBatch,
) -> None:
    """Submit a legal uniform policy and neutral value to an external session."""
    logits = np.zeros((len(request.model_slots), *quartors.ACTION_SHAPE), dtype=np.float32)
    values = np.zeros((len(request.model_slots),), dtype=np.float32)
    session.submit_inference(request.id, logits, values)


def test_release_acceptance_scenario(tmp_path: Path) -> None:
    """Exercise the version 2 API after a wheel-only installation."""
    dataset_path = tmp_path / "smoke-dataset"

    state = quartors.State.initial()
    assert state.legal_actions() == tuple(quartors.Action.give_only(piece) for piece in range(16))
    assert state.action_mask().shape == quartors.ACTION_SHAPE

    mcts = quartors.Mcts(
        quartors.MctsConfig(simulations=64),
        quartors.RolloutEvaluator(),
    )
    result = mcts.search(state, seed=1)
    state = state.apply(result.select_action(seed=2))
    assert state.ply == 1

    session = quartors.SelfPlaySession(
        quartors.SelfPlayConfig(
            games=8,
            concurrent_games=4,
            mcts=quartors.MctsConfig(simulations=16),
            seed=3,
            model_version=1,
            max_buffered_samples=512,
        )
    )

    with quartors.DatasetWriter.create(dataset_path) as writer:
        while not session.is_finished:
            if (batch := session.drain_samples()) is not None:
                writer.append(batch)
            if (request := session.next_inference_batch(32)) is not None:
                submit_zero_inference(session, request)

        if (batch := session.drain_samples()) is not None:
            writer.append(batch)

    summary = session.finish()
    assert summary.games_completed == 8

    dataset = quartors.Dataset.open(dataset_path)
    dataset.validate(deep=True)
    assert len(dataset) == summary.samples_generated > 0

    arena = quartors.ArenaSession(
        quartors.ArenaConfig(games=4, concurrent_games=4, paired_roles=True, seed=4),
        quartors.AgentSpec.external_mcts(0, quartors.MctsConfig(simulations=16)),
        quartors.AgentSpec.external_mcts(1, quartors.MctsConfig(simulations=16)),
    )

    while not arena.is_finished:
        if (request := arena.next_inference_batch(32)) is not None:
            submit_zero_inference(arena, request)

    arena_result = arena.finish()
    assert arena_result.games == 4
    assert arena_result.agent_a_wins + arena_result.agent_b_wins + arena_result.draws == 4
