"""Public Arena agents, configuration, results, runner, and session."""

from __future__ import annotations

import sys
import threading
from dataclasses import dataclass
from typing import TYPE_CHECKING, Self

import numpy as np

from ._common import (
    ACTION_SHAPE,
    _native,
    agent_spec_construction_error,
    arena_running_error,
    expected_type_error,
    positive_protocol_error,
    set_public_module,
    validate_unsigned,
)
from .inference import InferenceBatch, inference_array
from .search import MctsConfig

if TYPE_CHECKING:
    import numpy.typing as npt


class AgentSpec:
    """Opaque specification for one Arena agent implementation."""

    __slots__ = ("__description", "__value")
    __description: str
    __value: _native._AgentSpec

    def __init__(self) -> None:
        """Reject direct construction; use an agent classmethod."""
        raise agent_spec_construction_error()

    @classmethod
    def _from_native(cls, value: _native._AgentSpec, description: str) -> Self:
        instance = object.__new__(cls)
        instance.__value = value
        instance.__description = description
        return instance

    def __repr__(self) -> str:
        """Return the public constructor expression for this agent."""
        return self.__description

    @classmethod
    def random(cls) -> Self:
        """Create an agent that uniformly chooses one legal action."""
        return cls._from_native(_native._AgentSpec.random(), "AgentSpec.random()")

    @classmethod
    def rollout_mcts(cls, mcts: MctsConfig, *, rollouts_per_leaf: int = 1) -> Self:
        """Create a rollout-evaluated MCTS agent."""
        if not isinstance(mcts, MctsConfig):
            raise expected_type_error("mcts", "MctsConfig", mcts)
        validate_unsigned("rollouts_per_leaf", rollouts_per_leaf, 2**32 - 1)
        return cls._from_native(
            _native._AgentSpec.rollout_mcts(
                mcts.simulations,
                mcts.c_puct,
                mcts.max_nodes,
                rollouts_per_leaf,
            ),
            f"AgentSpec.rollout_mcts(mcts={mcts!r}, rollouts_per_leaf={rollouts_per_leaf})",
        )

    @classmethod
    def external_mcts(cls, model_slot: int, mcts: MctsConfig) -> Self:
        """Create an externally evaluated MCTS agent."""
        validate_unsigned("model_slot", model_slot, 2**8 - 1)
        if not isinstance(mcts, MctsConfig):
            raise expected_type_error("mcts", "MctsConfig", mcts)
        return cls._from_native(
            _native._AgentSpec.external_mcts(
                model_slot,
                mcts.simulations,
                mcts.c_puct,
                mcts.max_nodes,
            ),
            f"AgentSpec.external_mcts(model_slot={model_slot}, mcts={mcts!r})",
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
        validate_unsigned("games", self.games, 2**64 - 1)
        validate_unsigned("concurrent_games", self.concurrent_games, 2 * sys.maxsize + 1)
        validate_unsigned("seed", self.seed, 2**64 - 1)
        if not isinstance(self.paired_roles, bool):
            raise expected_type_error("paired_roles", "bool", self.paired_roles)
        _ = self._native_value

    @property
    def _native_value(self) -> _native._ArenaConfig:
        return _native._ArenaConfig(self.games, self.concurrent_games, self.seed, self.paired_roles)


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


class ArenaSession:
    """Single-owner cooperative Arena session for one or two external models."""

    __slots__ = ("__value", "_outstanding_rows", "_session_lock", "agent_a", "agent_b", "config")

    def __init__(self, config: ArenaConfig, agent_a: AgentSpec, agent_b: AgentSpec) -> None:
        """Create a session without invoking Python callbacks from Rust."""
        if not isinstance(config, ArenaConfig):
            raise expected_type_error("config", "ArenaConfig", config)
        if not isinstance(agent_a, AgentSpec):
            raise expected_type_error("agent_a", "AgentSpec", agent_a)
        if not isinstance(agent_b, AgentSpec):
            raise expected_type_error("agent_b", "AgentSpec", agent_b)
        self.config, self.agent_a, self.agent_b = config, agent_a, agent_b
        self._session_lock = threading.Lock()
        self._outstanding_rows: int | None = None
        self.__value = _native._ArenaSession(
            config._native_value,
            agent_a._native_value,
            agent_b._native_value,
        )

    def __repr__(self) -> str:
        """Return the configured game count, agents, and completion state."""
        return (
            f"ArenaSession(games={self.config.games}, agent_a={self.agent_a!r}, "
            f"agent_b={self.agent_b!r}, finished={self.is_finished})"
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
            raise positive_protocol_error("max_batch_size", max_batch_size)
        if not self._session_lock.acquire(blocking=False):
            raise arena_running_error()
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
        """Validate and submit logits and actor-perspective values."""
        validate_unsigned("batch_id", batch_id, 2**64 - 1)
        expected = self._outstanding_rows
        if expected is None:
            expected = policy_logits.shape[0] if isinstance(policy_logits, np.ndarray) else 0
        policy = inference_array(
            "policy_logits", policy_logits, (expected, *ACTION_SHAPE), clip_finite=True
        )
        value_array = inference_array("values", values, (expected,))
        if not self._session_lock.acquire(blocking=False):
            raise arena_running_error()
        try:
            self.__value.submit_inference(batch_id, policy, value_array)
            self._outstanding_rows = None
        finally:
            self._session_lock.release()

    def finish(self) -> ArenaResult:
        """Return final counters after every configured game completes."""
        if not self._session_lock.acquire(blocking=False):
            raise arena_running_error()
        try:
            return ArenaResult._from_native(self.__value.finish())
        finally:
            self._session_lock.release()


def run_arena(config: ArenaConfig, agent_a: AgentSpec, agent_b: AgentSpec) -> ArenaResult:
    """Run a complete Arena using built-in Rust agents."""
    if not isinstance(config, ArenaConfig):
        raise expected_type_error("config", "ArenaConfig", config)
    if not isinstance(agent_a, AgentSpec):
        raise expected_type_error("agent_a", "AgentSpec", agent_a)
    if not isinstance(agent_b, AgentSpec):
        raise expected_type_error("agent_b", "AgentSpec", agent_b)
    return ArenaResult._from_native(
        _native.run_arena(
            config._native_value,
            agent_a._native_value,
            agent_b._native_value,
        )
    )


set_public_module(AgentSpec, ArenaConfig, ArenaResult, ArenaSession, run_arena)
