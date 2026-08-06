from __future__ import annotations

import numpy as np
import pytest

import quartors


def observation_state() -> quartors.State:
    return quartors.State.initial().apply_many(
        (
            quartors.Action.give_only(5),
            quartors.Action.place_and_give(6, 10),
        )
    )


def terminal_state() -> quartors.State:
    return quartors.State.initial().apply_many(
        (
            quartors.Action.give_only(0),
            quartors.Action.place_and_give(0, 3),
            quartors.Action.place_and_give(1, 5),
            quartors.Action.place_and_give(2, 6),
            quartors.Action.place_only(3),
        )
    )


def test_action_mask_is_an_independent_c_contiguous_boolean_matrix() -> None:
    state = observation_state()
    mask = state.action_mask()

    assert mask.shape == quartors.ACTION_SHAPE
    assert mask.dtype == np.bool_
    assert mask.flags.c_contiguous
    assert mask.sum() == 210
    assert not mask[6].any()
    assert not mask[:, 5].any()
    assert not mask[:, 10].any()
    assert not mask[quartors.ACTION_NONE_INDEX, quartors.ACTION_NONE_INDEX]

    mask[:] = False
    assert len(state.legal_actions()) == 210
    assert state.action_mask().sum() == 210


def test_observation_has_all_26_normative_planes_and_independent_storage() -> None:
    state = observation_state()
    observation = state.observation()

    assert observation.shape == quartors.OBSERVATION_SHAPE
    assert observation.dtype == np.float32
    assert observation.flags.c_contiguous
    assert set(np.unique(observation)) <= {0.0, 1.0}
    assert observation[0, 1, 2] == 1.0
    assert [observation[plane, 1, 2] for plane in range(1, 5)] == [1.0, 0.0, 1.0, 0.0]
    assert [observation[plane, 0, 0] for plane in range(5, 9)] == [0.0, 1.0, 0.0, 1.0]
    assert np.all(observation[9] == 1.0)
    for piece in range(16):
        expected = 0.0 if piece in (5, 10) else 1.0
        assert np.all(observation[10 + piece] == expected)

    observation[:] = 0.0
    assert observation_state().observation().sum() > 0.0
    with pytest.raises(quartors.TerminalStateError):
        terminal_state().observation()


def test_state_and_action_transform_share_the_place_axis_mapping() -> None:
    state = observation_state()
    transformed = state.transform(quartors.BoardSymmetry.ROTATE_90)

    assert state.board[6] == 5
    assert transformed.board[10] == 5
    action = quartors.Action.place_and_give(6, 3)
    transformed_action = quartors.transform_action(action, quartors.BoardSymmetry.ROTATE_90)
    assert transformed_action == quartors.Action.place_and_give(10, 3)
    assert quartors.transform_action(
        quartors.Action.give_only(3), quartors.BoardSymmetry.ROTATE_90
    ) == quartors.Action.give_only(3)


def test_encode_states_returns_contiguous_v2_batches_and_rejects_terminal_input() -> None:
    states = [quartors.State.initial(), observation_state()]
    observations, masks = quartors.encode_states(states)

    assert observations.shape == (2, *quartors.OBSERVATION_SHAPE)
    assert observations.dtype == np.float32
    assert observations.flags.c_contiguous
    assert masks.shape == (2, *quartors.ACTION_SHAPE)
    assert masks.dtype == np.bool_
    assert masks.flags.c_contiguous
    assert np.array_equal(observations[1], states[1].observation())
    assert np.array_equal(masks[1], states[1].action_mask())

    empty_observations, empty_masks = quartors.encode_states([])
    assert empty_observations.shape == (0, *quartors.OBSERVATION_SHAPE)
    assert empty_masks.shape == (0, *quartors.ACTION_SHAPE)

    with pytest.raises(quartors.TerminalStateError):
        quartors.encode_states([states[0], terminal_state()])
