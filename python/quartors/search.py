"""Public search configuration, evaluators, results, and MCTS runner."""

from __future__ import annotations

import sys
import threading
from dataclasses import dataclass
from typing import TYPE_CHECKING

from ._common import (
    ROLLOUT_EVALUATOR,
    UNIFORM_EVALUATOR,
    _native,
    expected_type_error,
    search_running_error,
    set_public_module,
    validate_unsigned,
)
from .core import Action, State

if TYPE_CHECKING:
    import numpy as np
    import numpy.typing as npt


@dataclass(frozen=True, slots=True)
class MctsConfig:
    """Validated PUCT search configuration."""

    simulations: int = 800
    c_puct: float = 1.5
    max_nodes: int | None = None

    def __post_init__(self) -> None:
        """Validate values through the Rust search configuration."""
        validate_unsigned("simulations", self.simulations, 2**32 - 1)
        if self.max_nodes is not None:
            validate_unsigned("max_nodes", self.max_nodes, 2 * sys.maxsize + 1)
        _native.validate_mcts_config(self.simulations, self.c_puct, self.max_nodes)


@dataclass(frozen=True, slots=True)
class UniformEvaluator:
    """Evaluator returning uniform legal priors and value zero."""


@dataclass(frozen=True, slots=True)
class RolloutEvaluator:
    """Seeded uniformly random playout evaluator implemented in Rust."""

    rollouts_per_leaf: int = 1
    rollout_limit: int = 17

    def __post_init__(self) -> None:
        """Validate bounded rollout work."""
        validate_unsigned("rollouts_per_leaf", self.rollouts_per_leaf, 2**32 - 1)
        validate_unsigned("rollout_limit", self.rollout_limit, 2**8 - 1)
        _native.validate_rollout_config(self.rollouts_per_leaf, self.rollout_limit)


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
        """Return an owned array with shape ``(17,17)`` and dtype ``uint32``."""
        return self.__value.visit_counts

    @property
    def policy(self) -> npt.NDArray[np.float32]:
        """Return normalized root visits with shape ``(17,17)`` and dtype ``float32``."""
        return self.__value.policy

    @property
    def root_value(self) -> float:
        """Return the mean value for the root actor."""
        return self.__value.root_value

    @property
    def simulations(self) -> int:
        """Return the completed simulation count."""
        return self.__value.simulations

    def select_action(self, *, temperature: float = 0.0, seed: int) -> Action:
        """Select an action with explicit temperature and seed."""
        validate_unsigned("seed", seed, 2**64 - 1)
        return Action._from_native(self.__value.select_action(temperature, seed))


class Mcts:
    """Single-owner PUCT search using a built-in Rust evaluator."""

    __slots__ = ("_search_lock", "config", "evaluator")

    def __init__(self, config: MctsConfig, evaluator: UniformEvaluator | RolloutEvaluator) -> None:
        """Store a validated configuration and built-in evaluator."""
        if not isinstance(config, MctsConfig):
            raise expected_type_error("config", "MctsConfig", config)
        if not isinstance(evaluator, (UniformEvaluator, RolloutEvaluator)):
            raise expected_type_error(
                "evaluator", "UniformEvaluator or RolloutEvaluator", evaluator
            )
        self.config = config
        self.evaluator = evaluator
        self._search_lock = threading.Lock()

    def __repr__(self) -> str:
        """Return the evaluator and search configuration."""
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
        """Search a non-terminal state while releasing the GIL."""
        if not isinstance(state, State):
            raise expected_type_error("state", "State", state)
        validate_unsigned("seed", seed, 2**64 - 1)
        if isinstance(self.evaluator, UniformEvaluator):
            evaluator_kind = UNIFORM_EVALUATOR
            rollouts_per_leaf = 1
            rollout_limit = 17
        else:
            evaluator_kind = ROLLOUT_EVALUATOR
            rollouts_per_leaf = self.evaluator.rollouts_per_leaf
            rollout_limit = self.evaluator.rollout_limit
        if not self._search_lock.acquire(blocking=False):
            raise search_running_error()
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


set_public_module(MctsConfig, UniformEvaluator, RolloutEvaluator, SearchResult, Mcts)
