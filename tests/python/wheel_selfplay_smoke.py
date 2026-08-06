"""Consumer smoke for the built wheel's public self-play API."""

from __future__ import annotations

import sys
from pathlib import Path

import numpy as np

import quartors


def main() -> None:
    """Complete external self-play and persist its batches through public APIs."""
    output = Path(sys.argv[1])
    config = quartors.SelfPlayConfig(
        games=2,
        concurrent_games=2,
        mcts=quartors.MctsConfig(simulations=2),
        model_version=31,
        max_buffered_samples=64,
    )
    session = quartors.SelfPlaySession(config)
    with quartors.DatasetWriter.create(output, shard_samples=7) as writer:
        while not session.is_finished:
            if (samples := session.drain_samples(max_samples=5)) is not None:
                writer.append(samples)
            request = session.next_inference_batch(3)
            if request is not None:
                session.submit_inference(
                    request.id,
                    np.zeros((len(request), *quartors.ACTION_SHAPE), dtype=np.float32),
                    np.zeros((len(request),), dtype=np.float32),
                )
        while (samples := session.drain_samples(max_samples=5)) is not None:
            writer.append(samples)

    summary = session.finish()
    dataset = quartors.Dataset.open(output)
    dataset.validate(deep=True)
    assert summary.games_completed == 2
    assert len(dataset) == summary.samples_generated
    assert all(np.all(batch.model_versions == 31) for batch in dataset.iter_batches(11))


if __name__ == "__main__":
    main()
