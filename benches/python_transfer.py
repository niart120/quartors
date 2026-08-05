"""Measure cached access to one prepared Python inference batch."""

from __future__ import annotations

import argparse
import json
import platform
import sys
import time

import quartors


def inference_batch(rows: int) -> quartors.InferenceBatch:
    """Create one external inference request with up to ``rows`` positions."""
    session = quartors.SelfPlaySession(
        quartors.SelfPlayConfig(
            games=rows,
            concurrent_games=rows,
            mcts=quartors.MctsConfig(simulations=1),
            seed=2026,
            max_buffered_samples=max(64, rows * quartors.MAX_PLIES),
        )
    )
    while not session.is_finished:
        request = session.next_inference_batch(rows)
        if request is not None:
            return request
        session.drain_samples()
    error = RuntimeError("self-play finished before producing an inference batch")
    raise error


def benchmark(rows: int, iterations: int) -> dict[str, float | int | str]:
    """Return property-access throughput for the three public request arrays."""
    request = inference_batch(rows)
    actual_rows = len(request)

    for _ in range(10):
        warmup = (request.observations, request.action_masks, request.model_slots)
        if len(warmup) != 3:
            error = RuntimeError("inference batch warmup did not read three arrays")
            raise error

    started = time.perf_counter()
    for _ in range(iterations):
        observations = request.observations
        masks = request.action_masks
        slots = request.model_slots
        if len(observations) + len(masks) + len(slots) != actual_rows * 3:
            error = RuntimeError("inference batch arrays changed row count")
            raise error
    seconds = time.perf_counter() - started
    return {
        "benchmark": "python_inference_batch_cached_array_access",
        "rows": actual_rows,
        "iterations": iterations,
        "seconds": seconds,
        "batches_per_second": iterations / seconds,
        "property_reads_per_second": iterations * 3 / seconds,
        "python": platform.python_version(),
        "platform": platform.platform(),
        "quartors": quartors.__version__,
    }


def parse_args() -> argparse.Namespace:
    """Parse repeatable benchmark dimensions."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rows", type=int, default=32)
    parser.add_argument("--iterations", type=int, default=5_000_000)
    return parser.parse_args()


def main() -> None:
    """Print one machine-readable benchmark result."""
    args = parse_args()
    if args.rows <= 0 or args.iterations <= 0:
        error = ValueError("rows and iterations must be positive")
        raise error
    result = benchmark(args.rows, args.iterations)
    sys.stdout.write(f"{json.dumps(result, indent=2, sort_keys=True)}\n")


if __name__ == "__main__":
    main()
