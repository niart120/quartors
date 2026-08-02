from __future__ import annotations

from typing import TYPE_CHECKING, Any, cast

import pytest

import quartors

if TYPE_CHECKING:
    from collections.abc import Iterable


DRAW_BOARD = (0, 6, 10, 1, 12, 2, 3, 13, 11, 4, 5, 14, 8, 15, 7, 9)


def play_placements(pieces: Iterable[int], positions: Iterable[int]) -> quartors.State:
    state = quartors.State.initial()
    for piece, position in zip(pieces, positions, strict=True):
        state = state.apply(piece).apply(position)
    return state


def test_core_constants_and_integer_enums_match_the_versioned_contract() -> None:
    assert quartors.ACTION_SIZE == 16
    assert quartors.BOARD_SIZE == 4
    assert quartors.MAX_PLIES == 32
    assert quartors.OBSERVATION_SHAPE == (10, 4, 4)
    assert quartors.OBSERVATION_VERSION == 1
    assert quartors.ACTION_ENCODING_VERSION == 1
    assert quartors.STATE_ENCODING_VERSION == 1
    assert quartors.Player.P0 == 0
    assert quartors.Player.P1 == 1
    assert quartors.Phase.SELECT == 0
    assert quartors.Phase.PLACE == 1
    assert quartors.Outcome.DRAW.value_for(quartors.Player.P0) == 0.0
    assert quartors.Outcome.P0_WIN.value_for(quartors.Player.P1) == -1.0


def test_state_is_immutable_and_select_place_transitions_match_rust_ids() -> None:
    initial = quartors.State.initial(quartors.Player.P1)

    assert initial.actor is quartors.Player.P1
    assert initial.phase is quartors.Phase.SELECT
    assert initial.ply == 0
    assert initial.board == (-1,) * 16
    assert initial.legal_actions() == tuple(range(16))

    placing = initial.apply(5)
    assert initial.selected_piece is None
    assert placing.actor is quartors.Player.P0
    assert placing.phase is quartors.Phase.PLACE
    assert placing.selected_piece == 5
    assert placing.remaining_mask == 0xFFFF & ~(1 << 5)

    selecting = placing.apply(6)
    assert selecting.actor is quartors.Player.P0
    assert selecting.phase is quartors.Phase.SELECT
    assert selecting.board[6] == 5
    assert selecting.ply == 2
    assert selecting.placement_count == 1
    assert selecting.returns == (0.0, 0.0)
    attribute_name = "ply"
    with pytest.raises(AttributeError):
        setattr(selecting, attribute_name, 9)


def test_illegal_actions_raise_public_quartors_errors_with_the_value() -> None:
    state = quartors.State.initial().apply(3).apply(5)

    for invalid in (-1, 16, "3", True):
        with pytest.raises(quartors.IllegalActionError, match=str(invalid)):
            state.apply(cast("Any", invalid))
    with pytest.raises(quartors.IllegalActionError, match="3"):
        state.apply(3)

    assert issubclass(quartors.IllegalActionError, quartors.QuartorsError)
    assert issubclass(quartors.TerminalStateError, quartors.QuartorsError)


def test_python_can_play_a_full_draw_and_reject_actions_after_game_end() -> None:
    state = play_placements(DRAW_BOARD, range(16))

    assert state.is_terminal
    assert state.actor is None
    assert state.phase is None
    assert state.outcome is quartors.Outcome.DRAW
    assert state.returns == (0.0, 0.0)
    assert state.ply == quartors.MAX_PLIES
    assert state.legal_actions() == ()
    assert len(state.render().splitlines()) == 5
    with pytest.raises(quartors.IllegalActionError, match="0"):
        state.apply(0)
