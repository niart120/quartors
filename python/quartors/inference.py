"""Public external-inference batch and array validation."""

from __future__ import annotations

from typing import TYPE_CHECKING

import numpy as np

from ._common import invalid_inference_array_error, set_public_module

if TYPE_CHECKING:
    import numpy.typing as npt

    from . import _native


class InferenceBatch:
    """Read-only NumPy inputs for one external inference request."""

    __slots__ = ("__value",)

    def __init__(self, value: _native._InferenceBatch) -> None:
        """Wrap an owned native batch."""
        self.__value = value

    def __len__(self) -> int:
        """Return the number of inference rows."""
        return len(self.__value)

    @property
    def id(self) -> int:
        """Return the session-local batch identifier."""
        return self.__value.id

    @property
    def observations(self) -> npt.NDArray[np.float32]:
        """Return read-only observations with shape ``(N, 10, 4, 4)`` and dtype ``float32``."""
        return self.__value.observations

    @property
    def action_masks(self) -> npt.NDArray[np.bool_]:
        """Return read-only masks with shape ``(N, 16)`` and dtype ``bool``."""
        return self.__value.action_masks

    @property
    def model_slots(self) -> npt.NDArray[np.uint8]:
        """Return read-only model slots with shape ``(N,)`` and dtype ``uint8``."""
        return self.__value.model_slots


def inference_array(
    name: str,
    value: object,
    shape: tuple[int, ...],
    *,
    clip_finite: bool = False,
) -> npt.NDArray[np.float32]:
    """Validate and normalize one external-inference array."""
    if not isinstance(value, np.ndarray):
        raise invalid_inference_array_error(name, "must be a numpy.ndarray", type(value).__name__)
    if value.dtype not in (np.dtype(np.float32), np.dtype(np.float64)):
        raise invalid_inference_array_error(name, "dtype must be float32 or float64", value.dtype)
    if value.shape != shape:
        raise invalid_inference_array_error(name, f"shape must be {shape}", value.shape)
    if clip_finite and value.dtype == np.float64:
        limit = np.finfo(np.float32).max
        clipped = np.where(np.isfinite(value), np.clip(value, -limit, limit), value)
        return np.asarray(clipped, dtype=np.float32, order="C")
    with np.errstate(over="ignore", invalid="ignore"):
        return np.asarray(value, dtype=np.float32, order="C")


set_public_module(InferenceBatch)
