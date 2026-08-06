"""Public compound actions, game state, symmetry, and observation helpers."""

from __future__ import annotations

from typing import TYPE_CHECKING, Literal, Self, cast

from ._common import (
    ACTION_CONSTRUCTION_ERROR,
    ACTION_IMMUTABLE_ERROR,
    STATE_CONSTRUCTION_ERROR,
    STATE_IMMUTABLE_ERROR,
    Outcome,
    Player,
    _native,
    action_component_error,
    action_index_error,
    expected_type_error,
    set_public_module,
)

if TYPE_CHECKING:
    from collections.abc import Iterable, Sequence

    import numpy as np
    import numpy.typing as npt

    from ._common import BoardSymmetry


def _action_component(name: str, value: object) -> int:
    if isinstance(value, bool) or not isinstance(value, int) or not 0 <= value <= 15:
        raise action_component_error(name, value)
    return value


class Action:
    """Immutable compound action with a stable 17 by 17 matrix index."""

    __slots__ = ("__value",)
    __value: _native._Action

    def __new__(cls, *_args: object, **_kwargs: object) -> Self:
        """Reject direct construction; use an Action classmethod."""
        raise TypeError(ACTION_CONSTRUCTION_ERROR)

    @classmethod
    def _from_native(cls, value: _native._Action) -> Self:
        instance = object.__new__(cls)
        object.__setattr__(instance, "_Action__value", value)
        return instance

    @classmethod
    def give_only(cls, piece: int) -> Self:
        """Give the first piece before any placement."""
        return cls._from_native(_native._Action.give_only(_action_component("piece", piece)))

    @classmethod
    def place_only(cls, position: int) -> Self:
        """Place the selected piece and end the game."""
        return cls._from_native(_native._Action.place_only(_action_component("position", position)))

    @classmethod
    def place_and_give(cls, position: int, give_piece: int) -> Self:
        """Place the selected piece and give the opponent a remaining piece."""
        return cls._from_native(
            _native._Action.place_and_give(
                _action_component("position", position),
                _action_component("give_piece", give_piece),
            )
        )

    @classmethod
    def from_index(cls, index: int) -> Self:
        """Decode one valid action from its row-major matrix index."""
        if isinstance(index, bool) or not isinstance(index, int) or not 0 <= index <= 288:
            raise action_index_error(index)
        return cls._from_native(_native._Action.from_index(index))

    def __setattr__(self, _name: str, _value: object) -> None:
        """Reject mutation after construction."""
        raise AttributeError(ACTION_IMMUTABLE_ERROR)

    def __eq__(self, other: object) -> bool:
        """Compare action variant and payload by value."""
        if not isinstance(other, Action):
            return NotImplemented
        return bool(self.__value == other.__value)

    def __hash__(self) -> int:
        """Hash the immutable action value."""
        return hash(self.__value)

    def __repr__(self) -> str:
        """Return a public constructor expression."""
        if self.kind == "give_only":
            return f"Action.give_only({self.give_piece})"
        if self.kind == "place_only":
            return f"Action.place_only({self.position})"
        return f"Action.place_and_give({self.position}, {self.give_piece})"

    @property
    def kind(self) -> Literal["give_only", "place_only", "place_and_give"]:
        """Return the action variant name."""
        return cast('Literal["give_only", "place_only", "place_and_give"]', self.__value.kind)

    @property
    def position(self) -> int | None:
        """Return the placement position, if present."""
        return self.__value.position

    @property
    def give_piece(self) -> int | None:
        """Return the piece given to the next actor, if present."""
        return self.__value.give_piece

    @property
    def index(self) -> int:
        """Return the row-major index ``place * 17 + give``."""
        return self.__value.index

    @property
    def _native_value(self) -> _native._Action:
        return self.__value


class State:
    """Immutable Quarto game state backed by Rust."""

    __slots__ = ("__value",)
    __value: _native._State

    def __new__(cls, *_args: object, **_kwargs: object) -> Self:
        """Reject direct construction without a validated native state."""
        raise TypeError(STATE_CONSTRUCTION_ERROR)

    @classmethod
    def _from_native(cls, value: _native._State) -> Self:
        instance = object.__new__(cls)
        object.__setattr__(instance, "_State__value", value)
        return instance

    @classmethod
    def initial(cls, first_selector: Player = Player.P0) -> Self:
        """Return an empty board before the first piece is given."""
        return cls._from_native(_native._State.initial(int(first_selector)))

    def __setattr__(self, _name: str, _value: object) -> None:
        """Reject mutation after construction."""
        raise AttributeError(STATE_IMMUTABLE_ERROR)

    def __eq__(self, other: object) -> bool:
        """Compare the complete native game state."""
        if not isinstance(other, State):
            return NotImplemented
        return bool(self.__value == other.__value)

    def __hash__(self) -> int:
        """Hash the complete immutable native game state."""
        return hash(self.__value)

    def __repr__(self) -> str:
        """Return concise turn context for diagnostics."""
        return f"State(actor={self.actor!r}, ply={self.ply})"

    @property
    def actor(self) -> Player | None:
        """Current actor, or ``None`` after game end."""
        return None if self.__value.actor is None else Player(self.__value.actor)

    @property
    def ply(self) -> int:
        """Number of compound actions already applied."""
        return self.__value.ply

    @property
    def placement_count(self) -> int:
        """Number of pieces placed on the board."""
        return self.__value.placement_count

    @property
    def board(self) -> tuple[int, ...]:
        """Row-major board with ``-1`` for empty cells."""
        return tuple(self.__value.board)

    @property
    def selected_piece(self) -> int | None:
        """Piece waiting to be placed."""
        return self.__value.selected_piece

    @property
    def remaining_mask(self) -> int:
        """Bit mask of pieces that remain available to give."""
        return self.__value.remaining_mask

    @property
    def is_terminal(self) -> bool:
        """Whether the game has ended."""
        return self.__value.is_terminal

    @property
    def outcome(self) -> Outcome | None:
        """Terminal outcome, if any."""
        return None if self.__value.outcome is None else Outcome(self.__value.outcome)

    @property
    def returns(self) -> tuple[float, float]:
        """Zero-sum values in ``(P0, P1)`` order."""
        return self.__value.returns

    def legal_actions(self) -> tuple[Action, ...]:
        """Return legal compound actions in ascending matrix-index order."""
        return tuple(Action._from_native(value) for value in self.__value.legal_actions())

    def apply(self, action: Action) -> Self:
        """Apply one legal compound action and return a new state."""
        if not isinstance(action, Action):
            raise expected_type_error("action", "Action", action)
        return self._from_native(self.__value.apply(action._native_value))

    def apply_many(self, actions: Iterable[Action]) -> Self:
        """Apply compound actions in order and return the final state."""
        state = self
        for action in actions:
            state = state.apply(action)
        return state

    def action_mask(self) -> npt.NDArray[np.bool_]:
        """Return an independent C-contiguous ``(17,17)`` boolean mask."""
        return self.__value.action_mask()

    def observation(self) -> npt.NDArray[np.float32]:
        """Return an independent C-contiguous ``(26,4,4)`` float32 observation."""
        return self.__value.observation()

    def transform(self, symmetry: BoardSymmetry) -> Self:
        """Return this state transformed by a board symmetry."""
        return self._from_native(self.__value.transform(int(symmetry)))

    def render(self) -> str:
        """Return a human-readable board and turn context."""
        return self.__value.render()

    @property
    def _native_value(self) -> _native._State:
        return self.__value


def transform_action(action: Action, symmetry: BoardSymmetry) -> Action:
    """Transform only the placement axis of a compound action."""
    if not isinstance(action, Action):
        raise expected_type_error("action", "Action", action)
    return Action._from_native(_native.transform_action(action._native_value, int(symmetry)))


def encode_states(
    states: Sequence[State],
) -> tuple[npt.NDArray[np.float32], npt.NDArray[np.bool_]]:
    """Return ``(N,26,4,4)`` float32 observations and ``(N,17,17)`` bool masks."""
    return _native.encode_states([state._native_value for state in states])


set_public_module(Action, State, transform_action, encode_states)
