from __future__ import annotations

import numpy as np
import pytest

import quartors


def observation_state() -> quartors.State:
    return quartors.State.initial().apply_many((5, 6, 10))


def terminal_state() -> quartors.State:
    return quartors.State.initial().apply_many((0, 0, 3, 1, 5, 2, 6, 3))


def test_action_mask_is_an_independent_c_contiguous_boolean_array() -> None:
    state = observation_state()
    mask = state.action_mask()

    assert mask.shape == (quartors.ACTION_SIZE,)
    assert mask.dtype == np.bool_
    assert mask.flags.c_contiguous
    assert mask.sum() == 15
    assert not mask[6]

    mask[:] = False
    assert len(state.legal_actions()) == 15
    assert state.action_mask().sum() == 15


def test_observation_has_normative_shape_dtype_channels_and_independent_storage() -> None:
    state = observation_state()
    observation = state.observation()

    assert observation.shape == quartors.OBSERVATION_SHAPE
    assert observation.dtype == np.float32
    assert observation.flags.c_contiguous
    assert set(np.unique(observation)) <= {0.0, 1.0}
    assert observation[0, 1, 2] == 1.0
    assert observation[1, 1, 2] == 1.0
    assert observation[2, 1, 2] == 0.0
    assert observation[3, 1, 2] == 1.0
    assert observation[4, 1, 2] == 0.0
    assert np.all(observation[5] == 0.0)
    assert np.all(observation[6] == 1.0)
    assert np.all(observation[7] == 0.0)
    assert np.all(observation[8] == 1.0)
    assert np.all(observation[9] == 1.0)

    observation[:] = 0.0
    assert observation_state().observation().sum() > 0.0
    with pytest.raises(quartors.TerminalStateError):
        terminal_state().observation()


def test_state_and_place_actions_use_the_same_board_symmetry_mapping() -> None:
    state = observation_state()
    transformed = state.transform(quartors.BoardSymmetry.ROTATE_90)

    assert state.board[6] == 5
    assert transformed.board[10] == 5
    assert (
        quartors.transform_action(6, quartors.Phase.PLACE, quartors.BoardSymmetry.ROTATE_90) == 10
    )
    assert (
        quartors.transform_action(6, quartors.Phase.SELECT, quartors.BoardSymmetry.ROTATE_90) == 6
    )


def test_encode_states_returns_one_contiguous_batch_and_rejects_terminal_input() -> None:
    states = [quartors.State.initial(), observation_state()]
    observations, masks = quartors.encode_states(states)

    assert observations.shape == (2, *quartors.OBSERVATION_SHAPE)
    assert observations.dtype == np.float32
    assert observations.flags.c_contiguous
    assert masks.shape == (2, quartors.ACTION_SIZE)
    assert masks.dtype == np.bool_
    assert masks.flags.c_contiguous
    assert np.array_equal(observations[1], states[1].observation())
    assert np.array_equal(masks[1], states[1].action_mask())

    empty_observations, empty_masks = quartors.encode_states([])
    assert empty_observations.shape == (0, *quartors.OBSERVATION_SHAPE)
    assert empty_masks.shape == (0, quartors.ACTION_SIZE)

    with pytest.raises(quartors.TerminalStateError):
        quartors.encode_states([states[0], terminal_state()])
