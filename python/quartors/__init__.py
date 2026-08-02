"""Public Python package for quartors."""

from __future__ import annotations

from enum import IntEnum
from typing import TYPE_CHECKING, Final, Self

from . import _native
from ._native import (
    IllegalActionError,
    QuartorsError,
    TerminalStateError,
)
from ._native import __version__ as __version__

if TYPE_CHECKING:
    from collections.abc import Iterable, Sequence

    import numpy as np
    import numpy.typing as npt

ACTION_SIZE: Final = 16
BOARD_SIZE: Final = 4
MAX_PLIES: Final = 32
OBSERVATION_SHAPE: Final = (10, 4, 4)
OBSERVATION_VERSION: Final = 1
ACTION_ENCODING_VERSION: Final = 1
STATE_ENCODING_VERSION: Final = 1
_STATE_CONSTRUCTION_ERROR = "State objects are created with State.initial() or state transitions"
_STATE_IMMUTABLE_ERROR = "State is immutable"


class Player(IntEnum):
    """Player identifier."""

    P0 = 0
    P1 = 1


class Phase(IntEnum):
    """Meaning of an action in a non-terminal state."""

    SELECT = 0
    PLACE = 1


class Outcome(IntEnum):
    """Terminal game outcome."""

    DRAW = 0
    P0_WIN = 1
    P1_WIN = 2

    def value_for(self, player: Player) -> float:
        """Return this outcome's zero-sum value for ``player``."""
        if self is Outcome.DRAW:
            return 0.0
        winner = Player.P0 if self is Outcome.P0_WIN else Player.P1
        return 1.0 if player is winner else -1.0


class BoardSymmetry(IntEnum):
    """One of the eight symmetries of a square board."""

    IDENTITY = 0
    ROTATE_90 = 1
    ROTATE_180 = 2
    ROTATE_270 = 3
    FLIP_HORIZONTAL = 4
    FLIP_VERTICAL = 5
    FLIP_MAIN_DIAGONAL = 6
    FLIP_ANTI_DIAGONAL = 7


class State:
    """Immutable Quarto game state backed by Rust."""

    __slots__ = ("__value",)
    __value: _native._State

    def __new__(cls, *_args: object, **_kwargs: object) -> Self:
        """Reject direct construction without a validated native state."""
        raise TypeError(_STATE_CONSTRUCTION_ERROR)

    @classmethod
    def _from_native(cls, value: _native._State) -> Self:
        instance = object.__new__(cls)
        object.__setattr__(instance, "_State__value", value)
        return instance

    @classmethod
    def initial(cls, first_selector: Player = Player.P0) -> Self:
        """Return an empty board with ``first_selector`` acting in SELECT."""
        return cls._from_native(_native._State.initial(int(first_selector)))

    def __setattr__(self, _name: str, _value: object) -> None:
        """Reject mutation after construction."""
        raise AttributeError(_STATE_IMMUTABLE_ERROR)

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
        return f"State(actor={self.actor!r}, phase={self.phase!r}, ply={self.ply})"

    @property
    def actor(self) -> Player | None:
        """Current actor, or ``None`` after game end."""
        return None if self.__value.actor is None else Player(self.__value.actor)

    @property
    def phase(self) -> Phase | None:
        """Current phase, or ``None`` after game end."""
        return None if self.__value.phase is None else Phase(self.__value.phase)

    @property
    def ply(self) -> int:
        """Number of actions already applied."""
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
        """Bit mask of pieces that have not been selected."""
        return self.__value.remaining_mask

    @property
    def legal_mask_bits(self) -> int:
        """Bit mask of legal actions."""
        return self.__value.legal_mask_bits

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

    def legal_actions(self) -> tuple[int, ...]:
        """Return legal action IDs in ascending order."""
        return tuple(self.__value.legal_actions())

    def apply(self, action: int) -> Self:
        """Apply one legal action and return a new state.

        Raises:
            IllegalActionError: If the value is not an integer in ``0..15``,
                is unavailable in the current phase, or the game has ended.
        """
        return self._from_native(self.__value.apply(action))

    def apply_many(self, actions: Iterable[int]) -> Self:
        """Apply actions in order and return the final state."""
        state = self
        for action in actions:
            state = state.apply(action)
        return state

    def action_mask(self) -> npt.NDArray[np.bool_]:
        """Return an independent C-contiguous ``bool`` array of shape ``(16,)``."""
        return self.__value.action_mask()

    def observation(self) -> npt.NDArray[np.float32]:
        """Return an independent C-contiguous ``float32`` array of shape ``(10, 4, 4)``.

        Raises:
            TerminalStateError: If the game has ended.
        """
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


def transform_action(action: int, phase: Phase, symmetry: BoardSymmetry) -> int:
    """Transform a PLACE position; SELECT piece IDs remain unchanged."""
    return _native.transform_action(action, int(phase), int(symmetry))


def encode_states(
    states: Sequence[State],
) -> tuple[npt.NDArray[np.float32], npt.NDArray[np.bool_]]:
    """Encode non-terminal states into one observation and action-mask batch.

    Returns:
        A C-contiguous ``float32`` array of shape ``(N, 10, 4, 4)`` and an
        independent C-contiguous ``bool`` array of shape ``(N, 16)``.

    Raises:
        TerminalStateError: If any input state has ended. No partial arrays are returned.
    """
    return _native.encode_states([state._native_value for state in states])


__all__ = [
    "ACTION_ENCODING_VERSION",
    "ACTION_SIZE",
    "BOARD_SIZE",
    "MAX_PLIES",
    "OBSERVATION_SHAPE",
    "OBSERVATION_VERSION",
    "STATE_ENCODING_VERSION",
    "BoardSymmetry",
    "IllegalActionError",
    "Outcome",
    "Phase",
    "Player",
    "QuartorsError",
    "State",
    "TerminalStateError",
    "__version__",
    "encode_states",
    "transform_action",
]
