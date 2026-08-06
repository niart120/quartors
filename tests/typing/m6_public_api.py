"""Static consumer contract for the public version 2 API."""

from collections.abc import Mapping
from pathlib import Path
from typing import Literal, assert_type

import numpy as np
import numpy.typing as npt

import quartors


def check_public_types(
    path: Path,
    state: quartors.State,
    request: quartors.InferenceBatch,
    session: quartors.SelfPlaySession,
) -> None:
    """Type-check representative consumer expressions without private imports."""
    assert_type(state.actor, quartors.Player | None)
    assert_type(state.legal_actions(), tuple[quartors.Action, ...])
    assert_type(state.observation(), npt.NDArray[np.float32])
    assert_type(state.action_mask(), npt.NDArray[np.bool_])

    assert_type(request.observations, npt.NDArray[np.float32])
    assert_type(request.action_masks, npt.NDArray[np.bool_])
    assert_type(request.model_slots, npt.NDArray[np.uint8])
    assert_type(session.next_inference_batch(32), quartors.InferenceBatch | None)
    assert_type(session.drain_samples(), quartors.SampleBatch | None)
    assert_type(
        quartors.Action.place_and_give(0, 1).kind,
        Literal["give_only", "place_only", "place_and_give"],
    )

    dataset = quartors.Dataset.open(path)
    writer = quartors.DatasetWriter.create(path, metadata={"source": "typed-consumer"})
    assert_type(dataset.metadata, Mapping[str, object])
    assert_type(writer, quartors.DatasetWriter)

    summary = quartors.selfplay_to_dataset(
        path,
        quartors.SelfPlayConfig(games=1, concurrent_games=1),
        quartors.UniformEvaluator(),
    )
    assert_type(summary, quartors.SelfPlaySummary)
    assert_type(quartors.build_info(), quartors.BuildInfo)
