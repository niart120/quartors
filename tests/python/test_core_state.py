from __future__ import annotations

from typing import TYPE_CHECKING, Any, cast

import pytest

import quartors

if TYPE_CHECKING:
    from collections.abc import Iterable


DRAW_BOARD = (0, 6, 10, 1, 12, 2, 3, 13, 11, 4, 5, 14, 8, 15, 7, 9)


def play_placements(pieces: Iterable[int], positions: Iterable[int]) -> quartors.State:
    pieces = tuple(pieces)
    positions = tuple(positions)
    state = quartors.State.initial().apply(quartors.Action.give_only(pieces[0]))
    for index, position in enumerate(positions):
        action = (
            quartors.Action.place_only(position)
            if index + 1 == len(pieces)
            else quartors.Action.place_and_give(position, pieces[index + 1])
        )
        state = state.apply(action)
    return state


def test_core_constants_match_the_versioned_contract() -> None:
    assert quartors.ACTION_AXIS_SIZE == 17
    assert quartors.ACTION_NONE_INDEX == 16
    assert quartors.ACTION_SHAPE == (17, 17)
    assert quartors.ACTION_SIZE == 289
    assert quartors.BOARD_SIZE == 4
    assert quartors.MAX_PLIES == 17
    assert quartors.OBSERVATION_SHAPE == (26, 4, 4)
    assert quartors.OBSERVATION_VERSION == 2
    assert quartors.ACTION_ENCODING_VERSION == 2
    assert quartors.STATE_ENCODING_VERSION == 2
    assert quartors.DATASET_FORMAT_VERSION == 2
    assert quartors.Player.P0 == 0
    assert quartors.Player.P1 == 1
    assert quartors.Outcome.DRAW.value_for(quartors.Player.P0) == 0.0
    assert quartors.Outcome.P0_WIN.value_for(quartors.Player.P1) == -1.0


def test_all_action_values_round_trip_and_are_immutable() -> None:
    give = quartors.Action.give_only(5)
    place = quartors.Action.place_only(6)
    compound = quartors.Action.place_and_give(6, 10)

    assert (give.kind, give.position, give.give_piece, give.index) == (
        "give_only",
        None,
        5,
        16 * 17 + 5,
    )
    assert (place.kind, place.position, place.give_piece, place.index) == (
        "place_only",
        6,
        None,
        6 * 17 + 16,
    )
    assert (compound.kind, compound.position, compound.give_piece, compound.index) == (
        "place_and_give",
        6,
        10,
        6 * 17 + 10,
    )
    assert quartors.Action.from_index(compound.index) == compound
    assert len({give, quartors.Action.give_only(5), place, compound}) == 3
    assert repr(compound) == "Action.place_and_give(6, 10)"

    valid = [quartors.Action.from_index(index) for index in range(288)]
    assert len({action.index for action in valid}) == 288
    with pytest.raises(ValueError, match="288"):
        quartors.Action.from_index(288)
    for invalid in (-1, 16, "3", True):
        with pytest.raises(ValueError, match=str(invalid)):
            quartors.Action.give_only(cast("Any", invalid))
    action_attribute = "index"
    with pytest.raises(AttributeError):
        setattr(compound, action_attribute, 1)
    with pytest.raises(TypeError, match="classmethods"):
        quartors.Action()  # type: ignore[call-arg]


def test_state_is_immutable_and_compound_transitions_swap_actor() -> None:
    initial = quartors.State.initial(quartors.Player.P1)

    assert initial.actor is quartors.Player.P1
    assert initial.ply == 0
    assert initial.board == (-1,) * 16
    assert initial.legal_actions() == tuple(quartors.Action.give_only(piece) for piece in range(16))

    placing = initial.apply(quartors.Action.give_only(5))
    assert initial.selected_piece is None
    assert placing.actor is quartors.Player.P0
    assert placing.selected_piece == 5
    assert placing.remaining_mask == 0xFFFF & ~(1 << 5)
    assert len(placing.legal_actions()) == 240

    continued = placing.apply(quartors.Action.place_and_give(6, 10))
    assert continued.actor is quartors.Player.P1
    assert continued.selected_piece == 10
    assert continued.board[6] == 5
    assert continued.ply == 2
    assert continued.placement_count == 1
    assert continued.returns == (0.0, 0.0)
    state_attribute = "ply"
    with pytest.raises(AttributeError):
        setattr(continued, state_attribute, 9)


def test_state_rejects_wrong_types_and_illegal_action_variants() -> None:
    initial = quartors.State.initial()
    for invalid in (-1, "action", True):
        with pytest.raises(TypeError, match="Action"):
            initial.apply(cast("Any", invalid))

    illegal = quartors.Action.place_only(0)
    with pytest.raises(quartors.IllegalActionError, match=r"PlaceOnly\(0\)"):
        initial.apply(illegal)

    placing = initial.apply(quartors.Action.give_only(3))
    with pytest.raises(quartors.IllegalActionError):
        placing.apply(quartors.Action.give_only(4))
    with pytest.raises(quartors.IllegalActionError):
        placing.apply(quartors.Action.place_and_give(0, 3))

    assert issubclass(quartors.IllegalActionError, quartors.QuartorsError)
    assert issubclass(quartors.TerminalStateError, quartors.QuartorsError)


def test_python_can_play_a_full_draw_and_reject_actions_after_game_end() -> None:
    state = play_placements(DRAW_BOARD, range(16))

    assert state.is_terminal
    assert state.actor is None
    assert state.outcome is quartors.Outcome.DRAW
    assert state.returns == (0.0, 0.0)
    assert state.ply == quartors.MAX_PLIES
    assert state.legal_actions() == ()
    assert len(state.render().splitlines()) == 5
    with pytest.raises(quartors.IllegalActionError):
        state.apply(quartors.Action.give_only(0))
