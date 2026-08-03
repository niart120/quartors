"""Public Python package for quartors."""

from __future__ import annotations

import json
import math
import os
import sys
import threading
from dataclasses import dataclass
from enum import IntEnum
from types import MappingProxyType
from typing import TYPE_CHECKING, Final, Self

import numpy as np

from . import _native
from ._native import (
    CorruptDatasetError,
    DatasetError,
    IllegalActionError,
    InvalidConfigurationError,
    ProtocolError,
    QuartorsError,
    TerminalStateError,
    VersionMismatchError,
)
from ._native import __version__ as __version__

if TYPE_CHECKING:
    from collections.abc import Iterable, Iterator, Mapping, Sequence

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
_UNIFORM_EVALUATOR = 0
_ROLLOUT_EVALUATOR = 1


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


def _validate_unsigned(name: str, value: int, maximum: int) -> None:
    if isinstance(value, bool) or not isinstance(value, int) or not 0 <= value <= maximum:
        raise _unsigned_error(name, value, maximum)


def _unsigned_error(name: str, value: object, maximum: int) -> InvalidConfigurationError:
    return InvalidConfigurationError(f"{name} must be an integer in 0..{maximum}, got {value!r}")


def _expected_type_error(name: str, expected: str, value: object) -> TypeError:
    return TypeError(f"{name} must be {expected}, got {type(value).__name__}")


def _search_running_error() -> ProtocolError:
    return ProtocolError("search is already running on this Mcts instance")


def _temperature_error(value: object) -> InvalidConfigurationError:
    return InvalidConfigurationError(f"temperature must be a positive finite number, got {value!r}")


def _empty_policy_error() -> DatasetError:
    return DatasetError("visit counts cannot produce finite non-empty policy targets")


def _metadata_error() -> CorruptDatasetError:
    return CorruptDatasetError("dataset metadata must be a JSON object")


def _batch_size_error(value: object) -> DatasetError:
    return DatasetError(f"batch_size must be a positive integer, got {value!r}")


@dataclass(frozen=True, slots=True)
class MctsConfig:
    """Validated PUCT search configuration."""

    simulations: int = 800
    c_puct: float = 1.5
    max_nodes: int | None = None

    def __post_init__(self) -> None:
        """Validate values through the Rust search configuration."""
        _validate_unsigned("simulations", self.simulations, 2**32 - 1)
        if self.max_nodes is not None:
            _validate_unsigned("max_nodes", self.max_nodes, 2 * sys.maxsize + 1)
        _native.validate_mcts_config(self.simulations, self.c_puct, self.max_nodes)


@dataclass(frozen=True, slots=True)
class UniformEvaluator:
    """Evaluator returning uniform legal priors and value zero."""


@dataclass(frozen=True, slots=True)
class RolloutEvaluator:
    """Seeded uniformly random playout evaluator implemented in Rust."""

    rollouts_per_leaf: int = 1
    rollout_limit: int = 32

    def __post_init__(self) -> None:
        """Validate bounded rollout work."""
        _validate_unsigned("rollouts_per_leaf", self.rollouts_per_leaf, 2**32 - 1)
        _validate_unsigned("rollout_limit", self.rollout_limit, 2**8 - 1)
        _native.validate_rollout_config(self.rollouts_per_leaf, self.rollout_limit)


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


class SearchResult:
    """Immutable search statistics backed by an owned Rust result."""

    __slots__ = ("__value",)

    def __init__(self, value: _native._SearchResult) -> None:
        """Wrap an owned native search result."""
        self.__value = value

    def __repr__(self) -> str:
        """Return the simulation count and root value for diagnostics."""
        return f"SearchResult(simulations={self.simulations}, root_value={self.root_value!r})"

    @property
    def visit_counts(self) -> npt.NDArray[np.uint32]:
        """Return an independent C-contiguous ``uint32`` array of shape ``(16,)``."""
        return self.__value.visit_counts

    @property
    def policy(self) -> npt.NDArray[np.float32]:
        """Return normalized visits as an independent C-contiguous ``float32`` array."""
        return self.__value.policy

    @property
    def root_value(self) -> float:
        """Mean result from the root actor's perspective."""
        return self.__value.root_value

    @property
    def simulations(self) -> int:
        """Number of completed simulations."""
        return self.__value.simulations

    def select_action(self, *, temperature: float = 0.0, seed: int) -> int:
        """Select an action from visit counts with explicit temperature and seed.

        Raises:
            InvalidConfigurationError: If temperature is negative or non-finite.
        """
        _validate_unsigned("seed", seed, 2**64 - 1)
        return self.__value.select_action(temperature, seed)


class SampleBatch:
    """Immutable training arrays decoded from one dataset batch."""

    __slots__ = ("__value",)

    def __init__(self, value: _native._SampleBatch) -> None:
        """Wrap one native immutable batch."""
        self.__value = value

    def __len__(self) -> int:
        """Return the sample count."""
        return len(self.__value)

    @property
    def observations(self) -> npt.NDArray[np.float32]:
        """Read-only C-contiguous observations with shape ``(N, 10, 4, 4)``."""
        return self.__value.observations

    @property
    def action_masks(self) -> npt.NDArray[np.bool_]:
        """Read-only C-contiguous legal masks with shape ``(N, 16)``."""
        return self.__value.action_masks

    @property
    def visit_counts(self) -> npt.NDArray[np.uint32]:
        """Read-only C-contiguous root visits with shape ``(N, 16)``."""
        return self.__value.visit_counts

    @property
    def value_targets(self) -> npt.NDArray[np.float32]:
        """Read-only actor-perspective values with shape ``(N,)``."""
        return self.__value.value_targets

    @property
    def actors(self) -> npt.NDArray[np.uint8]:
        """Read-only actor identifiers with shape ``(N,)``."""
        return self.__value.actors

    @property
    def phases(self) -> npt.NDArray[np.uint8]:
        """Read-only phase identifiers with shape ``(N,)``."""
        return self.__value.phases

    @property
    def plies(self) -> npt.NDArray[np.uint8]:
        """Read-only ply counts with shape ``(N,)``."""
        return self.__value.plies

    @property
    def game_ids(self) -> npt.NDArray[np.uint64]:
        """Read-only stable game identifiers with shape ``(N,)``."""
        return self.__value.game_ids

    @property
    def model_versions(self) -> npt.NDArray[np.uint64]:
        """Read-only source model versions with shape ``(N,)``."""
        return self.__value.model_versions

    def policy_targets(self, temperature: float = 1.0) -> npt.NDArray[np.float32]:
        """Normalize temperature-adjusted root visits row by row."""
        if isinstance(temperature, bool) or not isinstance(temperature, (int, float)):
            raise _temperature_error(temperature)
        temperature = float(temperature)
        if not math.isfinite(temperature) or temperature <= 0.0:
            raise _temperature_error(temperature)
        visits = self.visit_counts.astype(np.float64, copy=True)
        if np.any(visits.sum(axis=1) == 0.0):
            raise _empty_policy_error()
        logits = np.full_like(visits, -np.inf)
        np.log(visits, out=logits, where=visits > 0.0)
        logits /= temperature
        logits -= logits.max(axis=1, keepdims=True)
        adjusted = np.exp(logits)
        totals = adjusted.sum(axis=1, keepdims=True)
        policy = np.asarray(adjusted / totals, dtype=np.float32, order="C")
        policy.setflags(write=False)
        return policy


class Dataset:
    """Completed versioned training dataset opened through the public API."""

    __slots__ = ("__metadata", "__value")

    def __init__(self, value: _native._Dataset) -> None:
        """Wrap a validated native dataset."""
        self.__value = value
        metadata = json.loads(value.metadata_json)
        if not isinstance(metadata, dict):
            raise _metadata_error()
        self.__metadata = MappingProxyType(metadata)

    @classmethod
    def open(cls, path: os.PathLike[str] | str) -> Self:
        """Open a completed dataset and validate its structure."""
        return cls(_native._Dataset.open(os.fspath(path)))

    def __len__(self) -> int:
        """Return the manifest sample count."""
        return len(self.__value)

    @property
    def metadata(self) -> Mapping[str, object]:
        """Read-only top-level mapping from the versioned manifest."""
        return self.__metadata

    def iter_batches(self, batch_size: int) -> Iterator[SampleBatch]:
        """Yield saved samples in deterministic order."""
        if isinstance(batch_size, bool) or not isinstance(batch_size, int) or batch_size <= 0:
            raise _batch_size_error(batch_size)
        return (SampleBatch(batch) for batch in self.__value.read_batches(batch_size))

    def validate(self, *, deep: bool = False) -> None:
        """Validate structure and optionally checksums and sample semantics."""
        self.__value.validate(deep=deep)


class Mcts:
    """Single-owner PUCT search using a built-in Rust evaluator."""

    __slots__ = ("_search_lock", "config", "evaluator")

    def __init__(
        self,
        config: MctsConfig,
        evaluator: UniformEvaluator | RolloutEvaluator,
    ) -> None:
        """Store a validated configuration and built-in evaluator."""
        if not isinstance(config, MctsConfig):
            raise _expected_type_error("config", "MctsConfig", config)
        if not isinstance(evaluator, (UniformEvaluator, RolloutEvaluator)):
            raise _expected_type_error(
                "evaluator", "UniformEvaluator or RolloutEvaluator", evaluator
            )
        self.config = config
        self.evaluator = evaluator
        self._search_lock = threading.Lock()

    def __repr__(self) -> str:
        """Return the built-in evaluator and search configuration."""
        return f"Mcts(config={self.config!r}, evaluator={self.evaluator!r})"

    def search(
        self,
        state: State,
        *,
        seed: int,
        add_root_noise: bool = False,
        dirichlet_alpha: float = 0.3,
        root_noise_fraction: float = 0.25,
    ) -> SearchResult:
        """Search a non-terminal state while releasing the GIL.

        Raises:
            TerminalStateError: If ``state`` is terminal.
            InvalidConfigurationError: If search or root-noise values are invalid.
        """
        if not isinstance(state, State):
            raise _expected_type_error("state", "State", state)
        _validate_unsigned("seed", seed, 2**64 - 1)
        if isinstance(self.evaluator, UniformEvaluator):
            evaluator_kind = _UNIFORM_EVALUATOR
            rollouts_per_leaf = 1
            rollout_limit = 32
        else:
            evaluator_kind = _ROLLOUT_EVALUATOR
            rollouts_per_leaf = self.evaluator.rollouts_per_leaf
            rollout_limit = self.evaluator.rollout_limit
        if not self._search_lock.acquire(blocking=False):
            raise _search_running_error()
        try:
            native_result = _native.search(
                state._native_value,
                self.config.simulations,
                self.config.c_puct,
                self.config.max_nodes,
                evaluator_kind,
                rollouts_per_leaf,
                rollout_limit,
                seed,
                add_root_noise,
                dirichlet_alpha,
                root_noise_fraction,
            )
            return SearchResult(native_result)
        finally:
            self._search_lock.release()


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
    "CorruptDatasetError",
    "Dataset",
    "DatasetError",
    "IllegalActionError",
    "InvalidConfigurationError",
    "Mcts",
    "MctsConfig",
    "Outcome",
    "Phase",
    "Player",
    "ProtocolError",
    "QuartorsError",
    "RolloutEvaluator",
    "SampleBatch",
    "SearchResult",
    "State",
    "TerminalStateError",
    "UniformEvaluator",
    "VersionMismatchError",
    "__version__",
    "encode_states",
    "transform_action",
]
