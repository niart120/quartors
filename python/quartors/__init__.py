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
    InvalidInferenceError,
    ProtocolError,
    QuartorsError,
    TerminalStateError,
    VersionMismatchError,
)
from ._native import __version__ as __version__

if TYPE_CHECKING:
    from collections.abc import Iterable, Iterator, Mapping, Sequence
    from types import TracebackType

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


def _invalid_inference_array_error(name: str, requirement: str, actual: object) -> Exception:
    return InvalidInferenceError(f"{name} {requirement}, got {actual}")


def _positive_protocol_error(name: str, value: object) -> Exception:
    return ProtocolError(f"{name} must be a positive integer, got {value!r}")


def _selfplay_running_error() -> Exception:
    return ProtocolError("self-play session is already being driven")


def _arena_running_error() -> Exception:
    return ProtocolError("Arena session is already being driven")


def _agent_spec_construction_error() -> TypeError:
    return TypeError("AgentSpec objects are created with AgentSpec classmethods")


def _metadata_serialization_error(error: Exception) -> Exception:
    return DatasetError(f"metadata must be a JSON object: {error}")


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


class AgentSpec:
    """Opaque specification for one Arena agent implementation."""

    __slots__ = ("__value",)
    __value: _native._AgentSpec

    def __init__(self) -> None:
        """Reject direct construction; use an agent classmethod."""
        raise _agent_spec_construction_error()

    @classmethod
    def _from_native(cls, value: _native._AgentSpec) -> Self:
        instance = object.__new__(cls)
        instance.__value = value
        return instance

    @classmethod
    def random(cls) -> Self:
        """Create an agent that uniformly chooses one legal action."""
        return cls._from_native(_native._AgentSpec.random())

    @classmethod
    def rollout_mcts(cls, mcts: MctsConfig, *, rollouts_per_leaf: int = 1) -> Self:
        """Create a rollout-evaluated MCTS agent."""
        if not isinstance(mcts, MctsConfig):
            raise _expected_type_error("mcts", "MctsConfig", mcts)
        _validate_unsigned("rollouts_per_leaf", rollouts_per_leaf, 2**32 - 1)
        return cls._from_native(
            _native._AgentSpec.rollout_mcts(
                mcts.simulations,
                mcts.c_puct,
                mcts.max_nodes,
                rollouts_per_leaf,
            )
        )

    @classmethod
    def external_mcts(cls, model_slot: int, mcts: MctsConfig) -> Self:
        """Create an externally evaluated MCTS agent routed to ``model_slot``."""
        _validate_unsigned("model_slot", model_slot, 2**8 - 1)
        if not isinstance(mcts, MctsConfig):
            raise _expected_type_error("mcts", "MctsConfig", mcts)
        return cls._from_native(
            _native._AgentSpec.external_mcts(
                model_slot,
                mcts.simulations,
                mcts.c_puct,
                mcts.max_nodes,
            )
        )

    @property
    def _native_value(self) -> _native._AgentSpec:
        return self.__value


@dataclass(frozen=True, slots=True)
class ArenaConfig:
    """Validated scheduling settings for blocking and cooperative Arena runs."""

    games: int
    concurrent_games: int = 32
    seed: int = 0
    paired_roles: bool = True

    def __post_init__(self) -> None:
        """Validate all values through the Rust Arena configuration."""
        _validate_unsigned("games", self.games, 2**64 - 1)
        _validate_unsigned("concurrent_games", self.concurrent_games, 2 * sys.maxsize + 1)
        _validate_unsigned("seed", self.seed, 2**64 - 1)
        if not isinstance(self.paired_roles, bool):
            raise _expected_type_error("paired_roles", "bool", self.paired_roles)
        _ = self._native_value

    @property
    def _native_value(self) -> _native._ArenaConfig:
        return _native._ArenaConfig(
            self.games,
            self.concurrent_games,
            self.seed,
            self.paired_roles,
        )


@dataclass(frozen=True, slots=True)
class SelfPlayConfig:
    """Validated blocking and cooperative self-play configuration."""

    games: int
    concurrent_games: int = 32
    mcts: MctsConfig = MctsConfig()
    temperature: float = 1.0
    temperature_until_ply: int = 12
    dirichlet_alpha: float = 0.3
    root_noise_fraction: float = 0.25
    seed: int = 0
    model_version: int = 0
    max_buffered_samples: int = 65_536

    def __post_init__(self) -> None:
        """Validate all values through their Rust configuration types."""
        _validate_unsigned("games", self.games, 2**64 - 1)
        _validate_unsigned("concurrent_games", self.concurrent_games, 2 * sys.maxsize + 1)
        if not isinstance(self.mcts, MctsConfig):
            raise _expected_type_error("mcts", "MctsConfig", self.mcts)
        _validate_unsigned("temperature_until_ply", self.temperature_until_ply, 2**8 - 1)
        _validate_unsigned("seed", self.seed, 2**64 - 1)
        _validate_unsigned("model_version", self.model_version, 2**64 - 1)
        _validate_unsigned("max_buffered_samples", self.max_buffered_samples, 2 * sys.maxsize + 1)
        _native.validate_selfplay_config(
            self.games,
            self.concurrent_games,
            self.mcts.simulations,
            self.mcts.c_puct,
            self.mcts.max_nodes,
            self.temperature,
            self.temperature_until_ply,
            self.dirichlet_alpha,
            self.root_noise_fraction,
            self.seed,
            self.model_version,
            self.max_buffered_samples,
        )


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

    @property
    def _native_value(self) -> _native._SampleBatch:
        return self.__value


class InferenceBatch:
    """Read-only NumPy inputs for one external inference request."""

    __slots__ = ("__value",)

    def __init__(self, value: _native._InferenceBatch) -> None:
        """Wrap an owned native batch."""
        self.__value = value

    def __len__(self) -> int:
        """Return the number of inference rows."""
        return len(self.__value)

    @property
    def id(self) -> int:
        """Session-local batch identifier required by ``submit_inference``."""
        return self.__value.id

    @property
    def observations(self) -> npt.NDArray[np.float32]:
        """Read-only C-contiguous observations with shape ``(N, 10, 4, 4)``."""
        return self.__value.observations

    @property
    def action_masks(self) -> npt.NDArray[np.bool_]:
        """Read-only C-contiguous legal masks with shape ``(N, 16)``."""
        return self.__value.action_masks

    @property
    def model_slots(self) -> npt.NDArray[np.uint8]:
        """Read-only C-contiguous model slots with shape ``(N,)``."""
        return self.__value.model_slots


@dataclass(frozen=True, slots=True)
class SelfPlayProgress:
    """Snapshot of cooperative self-play scheduler state."""

    games_started: int
    games_completed: int
    active_games: int
    buffered_samples: int
    waiting_for_inference: int
    has_outstanding_batch: bool

    @classmethod
    def _from_native(cls, value: _native._SelfPlayProgress) -> Self:
        return cls(
            games_started=value.games_started,
            games_completed=value.games_completed,
            active_games=value.active_games,
            buffered_samples=value.buffered_samples,
            waiting_for_inference=value.waiting_for_inference,
            has_outstanding_batch=value.has_outstanding_batch,
        )


@dataclass(frozen=True, slots=True)
class SelfPlaySummary:
    """Aggregate terminal-game and training-sample counters."""

    games_completed: int
    samples_generated: int
    p0_wins: int
    p1_wins: int
    draws: int
    average_plies: float

    @classmethod
    def _from_native(cls, value: _native._SelfPlaySummary) -> Self:
        return cls(
            games_completed=value.games_completed,
            samples_generated=value.samples_generated,
            p0_wins=value.p0_wins,
            p1_wins=value.p1_wins,
            draws=value.draws,
            average_plies=value.average_plies,
        )


@dataclass(frozen=True, slots=True)
class ArenaResult:
    """Aggregate terminal-game counters for one Arena run."""

    games: int
    agent_a_wins: int
    agent_b_wins: int
    draws: int
    agent_a_as_p0_wins: int
    agent_a_as_p1_wins: int
    agent_b_as_p0_wins: int
    agent_b_as_p1_wins: int
    average_plies: float

    @classmethod
    def _from_native(cls, value: _native._ArenaResult) -> Self:
        return cls(
            games=value.games,
            agent_a_wins=value.agent_a_wins,
            agent_b_wins=value.agent_b_wins,
            draws=value.draws,
            agent_a_as_p0_wins=value.agent_a_as_p0_wins,
            agent_a_as_p1_wins=value.agent_a_as_p1_wins,
            agent_b_as_p0_wins=value.agent_b_as_p0_wins,
            agent_b_as_p1_wins=value.agent_b_as_p1_wins,
            average_plies=value.average_plies,
        )


def _inference_array(
    name: str,
    value: object,
    shape: tuple[int, ...],
    *,
    clip_finite: bool = False,
) -> npt.NDArray[np.float32]:
    if not isinstance(value, np.ndarray):
        raise _invalid_inference_array_error(name, "must be a numpy.ndarray", type(value).__name__)
    if value.dtype not in (np.dtype(np.float32), np.dtype(np.float64)):
        raise _invalid_inference_array_error(name, "dtype must be float32 or float64", value.dtype)
    if value.shape != shape:
        raise _invalid_inference_array_error(name, f"shape must be {shape}", value.shape)
    if clip_finite and value.dtype == np.float64:
        limit = np.finfo(np.float32).max
        clipped = np.where(np.isfinite(value), np.clip(value, -limit, limit), value)
        return np.asarray(clipped, dtype=np.float32, order="C")
    with np.errstate(over="ignore", invalid="ignore"):
        return np.asarray(value, dtype=np.float32, order="C")


class SelfPlaySession:
    """Single-owner cooperative self-play session for an external NumPy model."""

    __slots__ = ("__value", "_outstanding_rows", "_session_lock", "config")

    def __init__(self, config: SelfPlayConfig) -> None:
        """Create a session without invoking Python callbacks from Rust."""
        if not isinstance(config, SelfPlayConfig):
            raise _expected_type_error("config", "SelfPlayConfig", config)
        self.config = config
        self._session_lock = threading.Lock()
        self._outstanding_rows: int | None = None
        self.__value = _native._SelfPlaySession(
            config.games,
            config.concurrent_games,
            config.mcts.simulations,
            config.mcts.c_puct,
            config.mcts.max_nodes,
            config.temperature,
            config.temperature_until_ply,
            config.dirichlet_alpha,
            config.root_noise_fraction,
            config.seed,
            config.model_version,
            config.max_buffered_samples,
        )

    @property
    def is_finished(self) -> bool:
        """Whether every configured game reached a terminal state."""
        return self.__value.is_finished

    @property
    def progress(self) -> SelfPlayProgress:
        """Return a scheduler and buffer snapshot."""
        return SelfPlayProgress._from_native(self.__value.progress)

    def next_inference_batch(self, max_batch_size: int) -> InferenceBatch | None:
        """Advance games and return the next external inference request."""
        if (
            isinstance(max_batch_size, bool)
            or not isinstance(max_batch_size, int)
            or max_batch_size <= 0
        ):
            raise _positive_protocol_error("max_batch_size", max_batch_size)
        if not self._session_lock.acquire(blocking=False):
            raise _selfplay_running_error()
        try:
            value = self.__value.next_inference_batch(max_batch_size)
            if value is None:
                return None
            result = InferenceBatch(value)
            self._outstanding_rows = len(result)
            return result
        finally:
            self._session_lock.release()

    def submit_inference(
        self,
        batch_id: int,
        policy_logits: npt.NDArray[np.float32] | npt.NDArray[np.float64],
        values: npt.NDArray[np.float32] | npt.NDArray[np.float64],
    ) -> None:
        """Validate and submit logits and actor-perspective values for one batch."""
        _validate_unsigned("batch_id", batch_id, 2**64 - 1)
        expected = self._outstanding_rows
        if expected is None:
            expected = policy_logits.shape[0] if isinstance(policy_logits, np.ndarray) else 0
        policy = _inference_array(
            "policy_logits", policy_logits, (expected, ACTION_SIZE), clip_finite=True
        )
        value_array = _inference_array("values", values, (expected,))
        if not self._session_lock.acquire(blocking=False):
            raise _selfplay_running_error()
        try:
            self.__value.submit_inference(batch_id, policy, value_array)
            self._outstanding_rows = None
        finally:
            self._session_lock.release()

    def drain_samples(self, max_samples: int | None = None) -> SampleBatch | None:
        """Remove finalized samples from the bounded session buffer."""
        if max_samples is not None and (
            isinstance(max_samples, bool) or not isinstance(max_samples, int) or max_samples <= 0
        ):
            raise _positive_protocol_error("max_samples", max_samples)
        value = self.__value.drain_samples(max_samples)
        return None if value is None else SampleBatch(value)

    def finish(self) -> SelfPlaySummary:
        """Return final counters after every configured game has completed."""
        return SelfPlaySummary._from_native(self.__value.finish())


class ArenaSession:
    """Single-owner cooperative Arena session for one or two external models."""

    __slots__ = (
        "__value",
        "_outstanding_rows",
        "_session_lock",
        "agent_a",
        "agent_b",
        "config",
    )

    def __init__(self, config: ArenaConfig, agent_a: AgentSpec, agent_b: AgentSpec) -> None:
        """Create a session without invoking Python callbacks from Rust."""
        if not isinstance(config, ArenaConfig):
            raise _expected_type_error("config", "ArenaConfig", config)
        if not isinstance(agent_a, AgentSpec):
            raise _expected_type_error("agent_a", "AgentSpec", agent_a)
        if not isinstance(agent_b, AgentSpec):
            raise _expected_type_error("agent_b", "AgentSpec", agent_b)
        self.config = config
        self.agent_a = agent_a
        self.agent_b = agent_b
        self._session_lock = threading.Lock()
        self._outstanding_rows: int | None = None
        self.__value = _native._ArenaSession(
            config._native_value,
            agent_a._native_value,
            agent_b._native_value,
        )

    @property
    def is_finished(self) -> bool:
        """Whether every configured game reached a terminal state."""
        return self.__value.is_finished

    def next_inference_batch(self, max_batch_size: int) -> InferenceBatch | None:
        """Advance games and return the next external inference request."""
        if (
            isinstance(max_batch_size, bool)
            or not isinstance(max_batch_size, int)
            or max_batch_size <= 0
        ):
            raise _positive_protocol_error("max_batch_size", max_batch_size)
        if not self._session_lock.acquire(blocking=False):
            raise _arena_running_error()
        try:
            value = self.__value.next_inference_batch(max_batch_size)
            if value is None:
                return None
            result = InferenceBatch(value)
            self._outstanding_rows = len(result)
            return result
        finally:
            self._session_lock.release()

    def submit_inference(
        self,
        batch_id: int,
        policy_logits: npt.NDArray[np.float32] | npt.NDArray[np.float64],
        values: npt.NDArray[np.float32] | npt.NDArray[np.float64],
    ) -> None:
        """Validate and submit logits and actor-perspective values for one batch."""
        _validate_unsigned("batch_id", batch_id, 2**64 - 1)
        expected = self._outstanding_rows
        if expected is None:
            expected = policy_logits.shape[0] if isinstance(policy_logits, np.ndarray) else 0
        policy = _inference_array(
            "policy_logits", policy_logits, (expected, ACTION_SIZE), clip_finite=True
        )
        value_array = _inference_array("values", values, (expected,))
        if not self._session_lock.acquire(blocking=False):
            raise _arena_running_error()
        try:
            self.__value.submit_inference(batch_id, policy, value_array)
            self._outstanding_rows = None
        finally:
            self._session_lock.release()

    def finish(self) -> ArenaResult:
        """Return final counters after every configured game has completed."""
        if not self._session_lock.acquire(blocking=False):
            raise _arena_running_error()
        try:
            return ArenaResult._from_native(self.__value.finish())
        finally:
            self._session_lock.release()


class DatasetWriter:
    """Single-owner writer for one new versioned dataset directory."""

    __slots__ = ("__value",)

    def __init__(self, value: _native._DatasetWriter) -> None:
        """Wrap one native writer created through ``create``."""
        self.__value = value

    @classmethod
    def create(
        cls,
        path: os.PathLike[str] | str,
        *,
        shard_samples: int = 100_000,
        metadata: Mapping[str, object] | None = None,
    ) -> Self:
        """Create a new incomplete dataset without replacing an existing path."""
        if (
            isinstance(shard_samples, bool)
            or not isinstance(shard_samples, int)
            or shard_samples <= 0
        ):
            raise _batch_size_error(shard_samples)
        metadata_value = {} if metadata is None else dict(metadata)
        try:
            metadata_json = json.dumps(metadata_value)
        except (TypeError, ValueError) as error:
            raise _metadata_serialization_error(error) from error
        return cls(_native._DatasetWriter.create(os.fspath(path), shard_samples, metadata_json))

    def __enter__(self) -> Self:
        """Return this open writer."""
        return self

    def __exit__(
        self,
        exception_type: type[BaseException] | None,
        _exception: BaseException | None,
        _traceback: TracebackType | None,
    ) -> bool:
        """Publish only when the managed block exits successfully."""
        if exception_type is None:
            self.close()
        return False

    def append(self, batch: SampleBatch) -> None:
        """Append one immutable native sample batch in row order."""
        if not isinstance(batch, SampleBatch):
            raise _expected_type_error("batch", "SampleBatch", batch)
        self.__value.append(batch._native_value)

    def close(self) -> None:
        """Flush shards and atomically publish the complete manifest."""
        self.__value.close()


def run_arena(config: ArenaConfig, agent_a: AgentSpec, agent_b: AgentSpec) -> ArenaResult:
    """Run a complete Arena using built-in Rust agents."""
    if not isinstance(config, ArenaConfig):
        raise _expected_type_error("config", "ArenaConfig", config)
    if not isinstance(agent_a, AgentSpec):
        raise _expected_type_error("agent_a", "AgentSpec", agent_a)
    if not isinstance(agent_b, AgentSpec):
        raise _expected_type_error("agent_b", "AgentSpec", agent_b)
    value = _native.run_arena(
        config._native_value,
        agent_a._native_value,
        agent_b._native_value,
    )
    return ArenaResult._from_native(value)


def selfplay_to_dataset(
    output_path: os.PathLike[str] | str,
    config: SelfPlayConfig,
    evaluator: UniformEvaluator | RolloutEvaluator,
    *,
    shard_samples: int = 100_000,
    metadata: Mapping[str, object] | None = None,
) -> SelfPlaySummary:
    """Run built-in self-play in Rust and write samples directly to a dataset."""
    if not isinstance(config, SelfPlayConfig):
        raise _expected_type_error("config", "SelfPlayConfig", config)
    if not isinstance(evaluator, (UniformEvaluator, RolloutEvaluator)):
        raise _expected_type_error("evaluator", "UniformEvaluator or RolloutEvaluator", evaluator)
    if isinstance(shard_samples, bool) or not isinstance(shard_samples, int) or shard_samples <= 0:
        raise _batch_size_error(shard_samples)
    metadata_value = {} if metadata is None else dict(metadata)
    try:
        metadata_json = json.dumps(metadata_value)
    except (TypeError, ValueError) as error:
        raise _metadata_serialization_error(error) from error
    if isinstance(evaluator, UniformEvaluator):
        evaluator_kind = _UNIFORM_EVALUATOR
        rollouts_per_leaf = 1
        rollout_limit = 32
    else:
        evaluator_kind = _ROLLOUT_EVALUATOR
        rollouts_per_leaf = evaluator.rollouts_per_leaf
        rollout_limit = evaluator.rollout_limit
    value = _native.selfplay_to_dataset(
        os.fspath(output_path),
        config.games,
        config.concurrent_games,
        config.mcts.simulations,
        config.mcts.c_puct,
        config.mcts.max_nodes,
        config.temperature,
        config.temperature_until_ply,
        config.dirichlet_alpha,
        config.root_noise_fraction,
        config.seed,
        config.model_version,
        config.max_buffered_samples,
        evaluator_kind,
        rollouts_per_leaf,
        rollout_limit,
        shard_samples,
        metadata_json,
    )
    return SelfPlaySummary._from_native(value)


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
    "AgentSpec",
    "ArenaConfig",
    "ArenaResult",
    "ArenaSession",
    "BoardSymmetry",
    "CorruptDatasetError",
    "Dataset",
    "DatasetError",
    "DatasetWriter",
    "IllegalActionError",
    "InferenceBatch",
    "InvalidConfigurationError",
    "InvalidInferenceError",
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
    "SelfPlayConfig",
    "SelfPlayProgress",
    "SelfPlaySession",
    "SelfPlaySummary",
    "State",
    "TerminalStateError",
    "UniformEvaluator",
    "VersionMismatchError",
    "__version__",
    "encode_states",
    "run_arena",
    "selfplay_to_dataset",
    "transform_action",
]
