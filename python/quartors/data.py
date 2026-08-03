"""Public dataset reader, writer, and immutable sample batches."""

from __future__ import annotations

import json
import math
import os
from types import MappingProxyType
from typing import TYPE_CHECKING, Self

import numpy as np

from ._common import (
    _native,
    batch_size_error,
    empty_policy_error,
    expected_type_error,
    metadata_error,
    metadata_serialization_error,
    set_public_module,
    temperature_error,
)

if TYPE_CHECKING:
    from collections.abc import Iterator, Mapping
    from types import TracebackType

    import numpy.typing as npt


class SampleBatch:
    """Immutable training arrays decoded from one dataset batch."""

    __slots__ = ("__value",)

    def __init__(self, value: _native._SampleBatch) -> None:
        """Wrap one native immutable batch."""
        self.__value = value

    def __len__(self) -> int:
        """Return the sample count."""
        return len(self.__value)

    def __repr__(self) -> str:
        """Return the number of immutable sample rows."""
        return f"SampleBatch(samples={len(self)})"

    @property
    def observations(self) -> npt.NDArray[np.float32]:
        """Return read-only rows with shape ``(N, 10, 4, 4)`` and dtype ``float32``."""
        return self.__value.observations

    @property
    def action_masks(self) -> npt.NDArray[np.bool_]:
        """Return read-only masks with shape ``(N, 16)`` and dtype ``bool``."""
        return self.__value.action_masks

    @property
    def visit_counts(self) -> npt.NDArray[np.uint32]:
        """Return read-only visits with shape ``(N, 16)`` and dtype ``uint32``."""
        return self.__value.visit_counts

    @property
    def value_targets(self) -> npt.NDArray[np.float32]:
        """Return read-only actor values with shape ``(N,)`` and dtype ``float32``."""
        return self.__value.value_targets

    @property
    def actors(self) -> npt.NDArray[np.uint8]:
        """Return read-only actor IDs with shape ``(N,)`` and dtype ``uint8``."""
        return self.__value.actors

    @property
    def phases(self) -> npt.NDArray[np.uint8]:
        """Return read-only phase IDs with shape ``(N,)`` and dtype ``uint8``."""
        return self.__value.phases

    @property
    def plies(self) -> npt.NDArray[np.uint8]:
        """Return read-only ply counts with shape ``(N,)`` and dtype ``uint8``."""
        return self.__value.plies

    @property
    def game_ids(self) -> npt.NDArray[np.uint64]:
        """Return read-only game IDs with shape ``(N,)`` and dtype ``uint64``."""
        return self.__value.game_ids

    @property
    def model_versions(self) -> npt.NDArray[np.uint64]:
        """Return read-only model versions with shape ``(N,)`` and dtype ``uint64``."""
        return self.__value.model_versions

    def policy_targets(self, temperature: float = 1.0) -> npt.NDArray[np.float32]:
        """Return normalized policies with shape ``(N, 16)`` and dtype ``float32``."""
        if isinstance(temperature, bool) or not isinstance(temperature, (int, float)):
            raise temperature_error(temperature)
        temperature = float(temperature)
        if not math.isfinite(temperature) or temperature <= 0.0:
            raise temperature_error(temperature)
        visits = self.visit_counts.astype(np.float64, copy=True)
        if np.any(visits.sum(axis=1) == 0.0):
            raise empty_policy_error()
        logits = np.full_like(visits, -np.inf)
        np.log(visits, out=logits, where=visits > 0.0)
        logits /= temperature
        logits -= logits.max(axis=1, keepdims=True)
        adjusted = np.exp(logits)
        policy = np.asarray(
            adjusted / adjusted.sum(axis=1, keepdims=True), dtype=np.float32, order="C"
        )
        policy.setflags(write=False)
        return policy

    @property
    def _native_value(self) -> _native._SampleBatch:
        return self.__value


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
            raise batch_size_error(shard_samples)
        metadata_value = {} if metadata is None else dict(metadata)
        try:
            metadata_json = json.dumps(metadata_value)
        except (TypeError, ValueError) as error:
            raise metadata_serialization_error(error) from error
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
            raise expected_type_error("batch", "SampleBatch", batch)
        self.__value.append(batch._native_value)

    def close(self) -> None:
        """Flush shards and atomically publish the complete manifest."""
        self.__value.close()


class Dataset:
    """Completed versioned training dataset opened through the public API."""

    __slots__ = ("__metadata", "__value")

    def __init__(self, value: _native._Dataset) -> None:
        """Wrap a validated native dataset."""
        self.__value = value
        metadata = json.loads(value.metadata_json)
        if not isinstance(metadata, dict):
            raise metadata_error()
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
        """Return the read-only top-level metadata mapping."""
        return self.__metadata

    def iter_batches(self, batch_size: int) -> Iterator[SampleBatch]:
        """Yield saved samples in deterministic order."""
        if isinstance(batch_size, bool) or not isinstance(batch_size, int) or batch_size <= 0:
            raise batch_size_error(batch_size)
        return (SampleBatch(batch) for batch in self.__value.read_batches(batch_size))

    def validate(self, *, deep: bool = False) -> None:
        """Validate structure and optionally sample semantics."""
        self.__value.validate(deep=deep)


set_public_module(SampleBatch, DatasetWriter, Dataset)
