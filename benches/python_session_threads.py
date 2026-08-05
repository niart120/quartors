"""Compare sequential and threaded progress of independent inference sessions."""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import platform
import statistics
import sys
import threading
import time
from dataclasses import asdict, dataclass
from typing import Literal

import numpy as np

import quartors

SessionKind = Literal["selfplay", "arena"]
ArrayAccess = Literal["public-arrays", "session-core"]


@dataclass(frozen=True, slots=True)
class Workload:
    """Fixed work assigned to each independent session."""

    session: SessionKind
    array_access: ArrayAccess
    games_per_worker: int
    concurrent_games: int
    simulations: int
    max_batch_size: int
    seed: int


@dataclass(frozen=True, slots=True)
class WorkerResult:
    """Semantic and timing result for one completed session."""

    worker: int
    seconds: float
    inference_calls: int
    inference_rows: int
    max_inference_rows: int
    games_completed: int
    samples_generated: int
    first_wins: int
    second_wins: int
    draws: int

    def semantic_signature(self) -> tuple[int, ...]:
        """Return deterministic fields that must match across execution modes."""
        return (
            self.inference_calls,
            self.inference_rows,
            self.max_inference_rows,
            self.games_completed,
            self.samples_generated,
            self.first_wins,
            self.second_wins,
            self.draws,
        )


@dataclass(frozen=True, slots=True)
class RunResult:
    """Wall time and per-worker results for one execution mode."""

    seconds: float
    workers: tuple[WorkerResult, ...]


def _create_session(
    workload: Workload, worker: int
) -> quartors.SelfPlaySession | quartors.ArenaSession:
    """Create one deterministic cooperative session for the selected workload."""
    mcts = quartors.MctsConfig(simulations=workload.simulations)
    if workload.session == "selfplay":
        return quartors.SelfPlaySession(
            quartors.SelfPlayConfig(
                games=workload.games_per_worker,
                concurrent_games=workload.concurrent_games,
                mcts=mcts,
                seed=workload.seed + worker,
                model_version=1,
                max_buffered_samples=workload.games_per_worker * quartors.MAX_PLIES,
            )
        )
    return quartors.ArenaSession(
        quartors.ArenaConfig(
            games=workload.games_per_worker,
            concurrent_games=workload.concurrent_games,
            seed=workload.seed + worker,
            paired_roles=True,
        ),
        quartors.AgentSpec.external_mcts(0, mcts),
        quartors.AgentSpec.external_mcts(1, mcts),
    )


def _read_public_arrays(request: quartors.InferenceBatch, rows: int) -> None:
    """Read the three arrays consumed by a real external inference loop."""
    observations = request.observations
    action_masks = request.action_masks
    model_slots = request.model_slots
    if observations.shape != (rows, *quartors.OBSERVATION_SHAPE):
        error = RuntimeError("observation row count changed while reading an inference batch")
        raise error
    if action_masks.shape != (rows, quartors.ACTION_SIZE):
        error = RuntimeError("action-mask row count changed while reading an inference batch")
        raise error
    if model_slots.shape != (rows,):
        error = RuntimeError("model-slot row count changed while reading an inference batch")
        raise error


def _finish_session(
    session: quartors.SelfPlaySession | quartors.ArenaSession,
) -> tuple[int, int, int, int, int]:
    """Normalize deterministic completion counters across both session APIs."""
    if isinstance(session, quartors.SelfPlaySession):
        summary = session.finish()
        return (
            summary.games_completed,
            summary.samples_generated,
            summary.p0_wins,
            summary.p1_wins,
            summary.draws,
        )
    result = session.finish()
    return (
        result.games,
        0,
        result.agent_a_wins,
        result.agent_b_wins,
        result.draws,
    )


def _drive_session(
    workload: Workload,
    worker: int,
    start_barrier: threading.Barrier | None = None,
) -> WorkerResult:
    """Complete one session with cached uniform inference result arrays."""
    session = _create_session(workload, worker)
    arrays_by_rows: dict[int, tuple[np.ndarray, np.ndarray]] = {}
    inference_calls = 0
    inference_rows = 0
    max_inference_rows = 0

    if start_barrier is not None:
        start_barrier.wait()
    started = time.perf_counter()
    while not session.is_finished:
        request = session.next_inference_batch(workload.max_batch_size)
        if request is None:
            if isinstance(session, quartors.SelfPlaySession):
                session.drain_samples()
            continue
        rows = len(request)
        if workload.array_access == "public-arrays":
            _read_public_arrays(request, rows)
        arrays = arrays_by_rows.get(rows)
        if arrays is None:
            arrays = (
                np.zeros((rows, quartors.ACTION_SIZE), dtype=np.float32),
                np.zeros((rows,), dtype=np.float32),
            )
            arrays_by_rows[rows] = arrays
        session.submit_inference(request.id, *arrays)
        inference_calls += 1
        inference_rows += rows
        max_inference_rows = max(max_inference_rows, rows)
    seconds = time.perf_counter() - started
    games_completed, samples_generated, first_wins, second_wins, draws = _finish_session(session)
    return WorkerResult(
        worker=worker,
        seconds=seconds,
        inference_calls=inference_calls,
        inference_rows=inference_rows,
        max_inference_rows=max_inference_rows,
        games_completed=games_completed,
        samples_generated=samples_generated,
        first_wins=first_wins,
        second_wins=second_wins,
        draws=draws,
    )


def _run_sequential(workload: Workload, workers: int) -> RunResult:
    """Run independent sessions one after another."""
    started = time.perf_counter()
    results = tuple(_drive_session(workload, worker) for worker in range(workers))
    return RunResult(seconds=time.perf_counter() - started, workers=results)


def _run_threaded(workload: Workload, workers: int) -> RunResult:
    """Start one independent session in each Python thread."""
    barrier = threading.Barrier(workers + 1)
    with concurrent.futures.ThreadPoolExecutor(
        max_workers=workers,
        thread_name_prefix=f"quartors-{workload.session}",
    ) as executor:
        futures = [
            executor.submit(_drive_session, workload, worker, barrier) for worker in range(workers)
        ]
        started = time.perf_counter()
        barrier.wait()
        results = tuple(future.result() for future in futures)
    return RunResult(seconds=time.perf_counter() - started, workers=results)


def _verify_equivalent(sequential: RunResult, threaded: RunResult) -> None:
    """Reject timing results produced by different semantic workloads."""
    if len(sequential.workers) != len(threaded.workers):
        error = RuntimeError("sequential and threaded worker counts differ")
        raise error
    for sequential_worker, threaded_worker in zip(
        sequential.workers, threaded.workers, strict=True
    ):
        if sequential_worker.worker != threaded_worker.worker:
            error = RuntimeError("sequential and threaded worker ordering differs")
            raise error
        if sequential_worker.semantic_signature() != threaded_worker.semantic_signature():
            error = RuntimeError(
                f"worker {sequential_worker.worker} produced different results between modes"
            )
            raise error


def benchmark(workload: Workload, workers: int, repeats: int) -> dict[str, object]:
    """Return repeatable sequential/threaded timings and semantic evidence."""
    warmup_games = 2 if workload.session == "arena" else 1
    _drive_session(
        Workload(
            session=workload.session,
            array_access=workload.array_access,
            games_per_worker=warmup_games,
            concurrent_games=1,
            simulations=min(workload.simulations, 16),
            max_batch_size=1,
            seed=workload.seed,
        ),
        worker=0,
    )

    sequential_runs: list[RunResult] = []
    threaded_runs: list[RunResult] = []
    for repeat in range(repeats):
        if repeat % 2 == 0:
            sequential = _run_sequential(workload, workers)
            threaded = _run_threaded(workload, workers)
        else:
            threaded = _run_threaded(workload, workers)
            sequential = _run_sequential(workload, workers)
        _verify_equivalent(sequential, threaded)
        sequential_runs.append(sequential)
        threaded_runs.append(threaded)

    sequential_seconds = [run.seconds for run in sequential_runs]
    threaded_seconds = [run.seconds for run in threaded_runs]
    median_sequential = statistics.median(sequential_seconds)
    median_threaded = statistics.median(threaded_seconds)
    speedup = median_sequential / median_threaded
    return {
        "benchmark": "independent_inference_session_threads",
        "workload": asdict(workload),
        "workers": workers,
        "repeats": repeats,
        "sequential_seconds": sequential_seconds,
        "threaded_seconds": threaded_seconds,
        "median_sequential_seconds": median_sequential,
        "median_threaded_seconds": median_threaded,
        "speedup": speedup,
        "parallel_efficiency": speedup / workers,
        "worker_results": [asdict(result) for result in sequential_runs[-1].workers],
        "python": platform.python_version(),
        "platform": platform.platform(),
        "quartors": quartors.__version__,
    }


def parse_args() -> argparse.Namespace:
    """Parse benchmark workload and optional acceptance threshold."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--session", choices=("selfplay", "arena"), default="selfplay")
    parser.add_argument(
        "--array-access",
        choices=("public-arrays", "session-core"),
        default="public-arrays",
        help="read all public request arrays or isolate session state-machine work",
    )
    parser.add_argument("--workers", type=int, default=2)
    parser.add_argument("--games-per-worker", type=int, default=128)
    parser.add_argument("--concurrent-games", type=int, default=32)
    parser.add_argument("--simulations", type=int, default=200)
    parser.add_argument("--max-batch-size", type=int, default=32)
    parser.add_argument("--seed", type=int, default=2026)
    parser.add_argument("--repeats", type=int, default=5)
    parser.add_argument("--min-speedup", type=float)
    return parser.parse_args()


def _validate_args(args: argparse.Namespace) -> None:
    """Reject workloads that cannot construct equivalent sessions."""
    positive_values = {
        "workers": args.workers,
        "games_per_worker": args.games_per_worker,
        "concurrent_games": args.concurrent_games,
        "simulations": args.simulations,
        "max_batch_size": args.max_batch_size,
        "repeats": args.repeats,
    }
    invalid = [name for name, value in positive_values.items() if value <= 0]
    if invalid:
        error = ValueError(f"positive values required for: {', '.join(invalid)}")
        raise error
    if args.workers < 2:
        error = ValueError("workers must be at least 2")
        raise error
    if args.concurrent_games > args.games_per_worker:
        error = ValueError("concurrent_games must not exceed games_per_worker")
        raise error
    if args.session == "arena" and args.games_per_worker % 2 != 0:
        error = ValueError("arena games_per_worker must be even for paired roles")
        raise error
    if args.seed < 0:
        error = ValueError("seed must be non-negative")
        raise error
    if args.min_speedup is not None and args.min_speedup <= 0.0:
        error = ValueError("min_speedup must be positive")
        raise error


def main() -> None:
    """Run the benchmark, print JSON, and enforce an explicit threshold."""
    args = parse_args()
    _validate_args(args)
    workload = Workload(
        session=args.session,
        array_access=args.array_access,
        games_per_worker=args.games_per_worker,
        concurrent_games=args.concurrent_games,
        simulations=args.simulations,
        max_batch_size=args.max_batch_size,
        seed=args.seed,
    )
    result = benchmark(workload, args.workers, args.repeats)
    sys.stdout.write(f"{json.dumps(result, indent=2, sort_keys=True)}\n")
    speedup = result["speedup"]
    if not isinstance(speedup, float):
        error = RuntimeError("benchmark speedup has an unexpected type")
        raise error
    if args.min_speedup is not None and speedup < args.min_speedup:
        error = SystemExit(f"threaded speedup {speedup:.3f} is below {args.min_speedup:.3f}")
        raise error


if __name__ == "__main__":
    main()
