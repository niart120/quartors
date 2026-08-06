import json
import shutil
from pathlib import Path

import numpy as np
import pytest

import quartors

FIXTURE = Path(__file__).parents[1] / "fixtures" / "dataset-v2"
V1_FIXTURE = Path(__file__).parents[1] / "fixtures" / "dataset-v1"


def test_dataset_reads_checked_in_v2_fixture_as_readonly_batches() -> None:
    dataset = quartors.Dataset.open(FIXTURE)

    assert len(dataset) == 2
    assert dataset.metadata == {"fixture": "dataset-v2", "samples": 2}
    batches = list(dataset.iter_batches(1))
    assert [len(batch) for batch in batches] == [1, 1]

    first = batches[0]
    expected = {
        "observations": ((1, *quartors.OBSERVATION_SHAPE), np.float32),
        "action_masks": ((1, *quartors.ACTION_SHAPE), np.bool_),
        "visit_counts": ((1, *quartors.ACTION_SHAPE), np.uint32),
        "value_targets": ((1,), np.float32),
        "actors": ((1,), np.uint8),
        "plies": ((1,), np.uint8),
        "game_ids": ((1,), np.uint64),
        "model_versions": ((1,), np.uint64),
    }
    for name, (shape, dtype) in expected.items():
        array = getattr(first, name)
        assert array.shape == shape
        assert array.dtype == dtype
        assert array.flags.c_contiguous
        assert not array.flags.writeable
        with pytest.raises(ValueError, match="read-only"):
            array.flat[0] = 0

    assert first.visit_counts[0, quartors.ACTION_NONE_INDEX, 0] == 12
    assert first.value_targets.tolist() == [1.0]
    assert first.actors.tolist() == [int(quartors.Player.P0)]
    assert first.plies.tolist() == [0]
    assert first.game_ids.tolist() == [10]
    assert first.model_versions.tolist() == [7]
    assert not hasattr(first, "phases")


def test_policy_targets_normalize_both_action_axes_and_validate_temperature() -> None:
    batch = next(quartors.Dataset.open(FIXTURE).iter_batches(2))

    policy = batch.policy_targets(temperature=1.0)
    assert policy.shape == (2, *quartors.ACTION_SHAPE)
    assert policy.dtype == np.float32
    assert policy.flags.c_contiguous
    assert not policy.flags.writeable
    np.testing.assert_allclose(policy.sum(axis=(1, 2)), [1.0, 1.0])
    assert policy[0, quartors.ACTION_NONE_INDEX, 0] == 1.0
    assert policy[1, 2, 0] == 1.0

    cold_policy = batch.policy_targets(temperature=1e-9)
    assert cold_policy[0, quartors.ACTION_NONE_INDEX, 0] == 1.0
    assert cold_policy[1, 2, 0] == 1.0

    for invalid in (0.0, -1.0, float("inf"), float("nan")):
        with pytest.raises(quartors.InvalidConfigurationError):
            batch.policy_targets(temperature=invalid)


def test_dataset_rejects_v1_and_zero_batch_size() -> None:
    with pytest.raises(quartors.VersionMismatchError):
        quartors.Dataset.open(V1_FIXTURE)

    dataset = quartors.Dataset.open(FIXTURE)
    with pytest.raises(quartors.DatasetError, match="batch_size"):
        list(dataset.iter_batches(0))


def test_dataset_maps_unknown_version_and_corruption_errors(tmp_path: Path) -> None:
    unknown = tmp_path / "unknown"
    shutil.copytree(FIXTURE, unknown)
    manifest_path = unknown / "manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    manifest["dataset_format_version"] = 3
    manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
    with pytest.raises(quartors.VersionMismatchError):
        quartors.Dataset.open(unknown)

    corrupt = tmp_path / "corrupt"
    shutil.copytree(FIXTURE, corrupt)
    shard = corrupt / "shards" / "000000.qds"
    data = bytearray(shard.read_bytes())
    data[60] ^= 1
    shard.write_bytes(data)
    dataset = quartors.Dataset.open(corrupt)
    with pytest.raises(quartors.CorruptDatasetError, match="checksum"):
        dataset.validate(deep=True)
