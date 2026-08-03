"""Public game state, rule enums, symmetry, and observation helpers."""

from __future__ import annotations

from typing import TYPE_CHECKING, Self

from ._common import (
    STATE_CONSTRUCTION_ERROR,
    STATE_IMMUTABLE_ERROR,
    Outcome,
    Phase,
    Player,
    _native,
    set_public_module,
)

if TYPE_CHECKING:
    from collections.abc import Iterable, Sequence

    import numpy as np
    import numpy.typing as npt

    from ._common import BoardSymmetry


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
        """Return an empty board with ``first_selector`` acting in SELECT."""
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
        """Apply one legal action and return a new state."""
        return self._from_native(self.__value.apply(action))

    def apply_many(self, actions: Iterable[int]) -> Self:
        """Apply actions in order and return the final state."""
        state = self
        for action in actions:
            state = state.apply(action)
        return state

    def action_mask(self) -> npt.NDArray[np.bool_]:
        """Return an independent C-contiguous mask with shape ``(16,)`` and dtype ``bool``."""
        return self.__value.action_mask()

    def observation(self) -> npt.NDArray[np.float32]:
        """Return an independent C-contiguous observation.

        The array has shape ``(10, 4, 4)`` and dtype ``float32``.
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
    """Return ``(N, 10, 4, 4)`` float32 observations and ``(N, 16)`` bool masks."""
    return _native.encode_states([state._native_value for state in states])


set_public_module(State, transform_action, encode_states)
