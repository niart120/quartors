"""Consumer smoke for the built wheel's public dataset API."""

from __future__ import annotations

import sys
from pathlib import Path

import numpy as np

import quartors


def main() -> None:
    """Read the versioned fixture without importing the private extension."""
    fixture = Path(sys.argv[1])
    dataset = quartors.Dataset.open(fixture)
    dataset.validate(deep=True)
    batch = next(dataset.iter_batches(2))
    assert len(dataset) == len(batch) == 2
    assert batch.observations.shape == (2, *quartors.OBSERVATION_SHAPE)
    assert batch.observations.dtype == np.float32
    assert batch.visit_counts.shape == (2, *quartors.ACTION_SHAPE)
    assert batch.visit_counts.dtype == np.uint32
    assert not batch.observations.flags.writeable
    assert not batch.visit_counts.flags.writeable
    assert batch.policy_targets().shape == (2, *quartors.ACTION_SHAPE)


if __name__ == "__main__":
    main()
