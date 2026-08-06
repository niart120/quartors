"""Public self-play configuration, session, progress, and dataset runner."""

from __future__ import annotations

import json
import os
import sys
import threading
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Self

import numpy as np

from ._common import (
    ACTION_SHAPE,
    ROLLOUT_EVALUATOR,
    UNIFORM_EVALUATOR,
    _native,
    batch_size_error,
    expected_type_error,
    metadata_serialization_error,
    positive_protocol_error,
    selfplay_running_error,
    set_public_module,
    validate_unsigned,
)
from .data import SampleBatch
from .inference import InferenceBatch, inference_array
from .search import MctsConfig, RolloutEvaluator, UniformEvaluator

if TYPE_CHECKING:
    from collections.abc import Mapping

    import numpy.typing as npt


@dataclass(frozen=True, slots=True)
class SelfPlayConfig:
    """Validated blocking and cooperative self-play configuration."""

    games: int
    concurrent_games: int = 32
    mcts: MctsConfig = field(default_factory=MctsConfig)
    temperature: float = 1.0
    temperature_until_ply: int = 12
    dirichlet_alpha: float = 0.3
    root_noise_fraction: float = 0.25
    seed: int = 0
    model_version: int = 0
    max_buffered_samples: int = 65_536

    def __post_init__(self) -> None:
        """Validate all values through their Rust configuration types."""
        validate_unsigned("games", self.games, 2**64 - 1)
        validate_unsigned("concurrent_games", self.concurrent_games, 2 * sys.maxsize + 1)
        if not isinstance(self.mcts, MctsConfig):
            raise expected_type_error("mcts", "MctsConfig", self.mcts)
        validate_unsigned("temperature_until_ply", self.temperature_until_ply, 2**8 - 1)
        validate_unsigned("seed", self.seed, 2**64 - 1)
        validate_unsigned("model_version", self.model_version, 2**64 - 1)
        validate_unsigned("max_buffered_samples", self.max_buffered_samples, 2 * sys.maxsize + 1)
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


class SelfPlaySession:
    """Single-owner cooperative self-play session for an external NumPy model."""

    __slots__ = ("__value", "_outstanding_rows", "_session_lock", "config")

    def __init__(self, config: SelfPlayConfig) -> None:
        """Create a session without invoking Python callbacks from Rust."""
        if not isinstance(config, SelfPlayConfig):
            raise expected_type_error("config", "SelfPlayConfig", config)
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

    def __repr__(self) -> str:
        """Return the configured game count and current scheduler progress."""
        progress = self.progress
        return (
            f"SelfPlaySession(games={self.config.games}, "
            f"games_started={progress.games_started}, "
            f"games_completed={progress.games_completed}, "
            f"buffered_samples={progress.buffered_samples})"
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
            raise positive_protocol_error("max_batch_size", max_batch_size)
        if not self._session_lock.acquire(blocking=False):
            raise selfplay_running_error()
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
            raise selfplay_running_error()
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
            raise positive_protocol_error("max_samples", max_samples)
        if not self._session_lock.acquire(blocking=False):
            raise selfplay_running_error()
        try:
            value = self.__value.drain_samples(max_samples)
            return None if value is None else SampleBatch(value)
        finally:
            self._session_lock.release()

    def finish(self) -> SelfPlaySummary:
        """Return final counters after every configured game completes."""
        if not self._session_lock.acquire(blocking=False):
            raise selfplay_running_error()
        try:
            return SelfPlaySummary._from_native(self.__value.finish())
        finally:
            self._session_lock.release()


def selfplay_to_dataset(
    output_path: os.PathLike[str] | str,
    config: SelfPlayConfig,
    evaluator: UniformEvaluator | RolloutEvaluator,
    *,
    shard_samples: int = 100_000,
    metadata: Mapping[str, object] | None = None,
) -> SelfPlaySummary:
    """Run built-in self-play and write samples directly to a dataset."""
    if not isinstance(config, SelfPlayConfig):
        raise expected_type_error("config", "SelfPlayConfig", config)
    if not isinstance(evaluator, (UniformEvaluator, RolloutEvaluator)):
        raise expected_type_error("evaluator", "UniformEvaluator or RolloutEvaluator", evaluator)
    if isinstance(shard_samples, bool) or not isinstance(shard_samples, int) or shard_samples <= 0:
        raise batch_size_error(shard_samples)
    metadata_value = {} if metadata is None else dict(metadata)
    try:
        metadata_json = json.dumps(metadata_value)
    except (TypeError, ValueError) as error:
        raise metadata_serialization_error(error) from error
    if isinstance(evaluator, UniformEvaluator):
        evaluator_kind, rollouts_per_leaf, rollout_limit = UNIFORM_EVALUATOR, 1, 17
    else:
        evaluator_kind = ROLLOUT_EVALUATOR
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


set_public_module(
    SelfPlayConfig, SelfPlayProgress, SelfPlaySummary, SelfPlaySession, selfplay_to_dataset
)
