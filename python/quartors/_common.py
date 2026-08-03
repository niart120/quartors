"""Shared private definitions for the public quartors modules."""

from __future__ import annotations

from dataclasses import dataclass
from enum import IntEnum
from typing import Final

from . import _native
from ._native import (
    CorruptDatasetError,
    DatasetError,
    IllegalActionError,
    InvalidConfigurationError,
    InvalidInferenceError,
    ProtocolError,
    QuartorsError,
    TerminalStateError,
    VersionMismatchError,
    __version__,
)

ACTION_SIZE: Final = 16
BOARD_SIZE: Final = 4
MAX_PLIES: Final = 32
OBSERVATION_SHAPE: Final = (10, 4, 4)
OBSERVATION_VERSION: Final = 1
ACTION_ENCODING_VERSION: Final = 1
STATE_ENCODING_VERSION: Final = 1
DATASET_FORMAT_VERSION: Final = 1
STATE_CONSTRUCTION_ERROR = "State objects are created with State.initial() or state transitions"
STATE_IMMUTABLE_ERROR = "State is immutable"
UNIFORM_EVALUATOR = 0
ROLLOUT_EVALUATOR = 1


class Player(IntEnum):
    """Player identifier."""

    P0 = 0
    P1 = 1


class Phase(IntEnum):
    """Meaning of an action in a non-terminal state."""

    SELECT = 0
    PLACE = 1


class Outcome(IntEnum):
    """Terminal game outcome."""

    DRAW = 0
    P0_WIN = 1
    P1_WIN = 2

    def value_for(self, player: Player) -> float:
        """Return this outcome's zero-sum value for ``player``."""
        if self is Outcome.DRAW:
            return 0.0
        winner = Player.P0 if self is Outcome.P0_WIN else Player.P1
        return 1.0 if player is winner else -1.0


class BoardSymmetry(IntEnum):
    """One of the eight symmetries of a square board."""

    IDENTITY = 0
    ROTATE_90 = 1
    ROTATE_180 = 2
    ROTATE_270 = 3
    FLIP_HORIZONTAL = 4
    FLIP_VERTICAL = 5
    FLIP_MAIN_DIAGONAL = 6
    FLIP_ANTI_DIAGONAL = 7


@dataclass(frozen=True, slots=True)
class BuildInfo:
    """Native extension version and compile target."""

    package_version: str
    target_arch: str
    target_os: str


def build_info() -> BuildInfo:
    """Return immutable information about the loaded native extension."""
    return BuildInfo(
        package_version=__version__,
        target_arch=_native._BUILD_TARGET_ARCH,
        target_os=_native._BUILD_TARGET_OS,
    )


def validate_unsigned(name: str, value: int, maximum: int) -> None:
    if isinstance(value, bool) or not isinstance(value, int) or not 0 <= value <= maximum:
        raise unsigned_error(name, value, maximum)


def unsigned_error(name: str, value: object, maximum: int) -> InvalidConfigurationError:
    return InvalidConfigurationError(f"{name} must be an integer in 0..{maximum}, got {value!r}")


def expected_type_error(name: str, expected: str, value: object) -> TypeError:
    return TypeError(f"{name} must be {expected}, got {type(value).__name__}")


def positive_protocol_error(name: str, value: object) -> Exception:
    return ProtocolError(f"{name} must be a positive integer, got {value!r}")


def invalid_inference_array_error(name: str, requirement: str, actual: object) -> Exception:
    return InvalidInferenceError(f"{name} {requirement}, got {actual}")


def search_running_error() -> ProtocolError:
    return ProtocolError("search is already running on this Mcts instance")


def temperature_error(value: object) -> InvalidConfigurationError:
    return InvalidConfigurationError(f"temperature must be a positive finite number, got {value!r}")


def empty_policy_error() -> DatasetError:
    return DatasetError("visit counts cannot produce finite non-empty policy targets")


def metadata_error() -> CorruptDatasetError:
    return CorruptDatasetError("dataset metadata must be a JSON object")


def batch_size_error(value: object) -> DatasetError:
    return DatasetError(f"batch_size must be a positive integer, got {value!r}")


def selfplay_running_error() -> ProtocolError:
    return ProtocolError("self-play session is already being driven")


def arena_running_error() -> ProtocolError:
    return ProtocolError("Arena session is already being driven")


def agent_spec_construction_error() -> TypeError:
    return TypeError("AgentSpec objects are created with AgentSpec classmethods")


def metadata_serialization_error(error: Exception) -> DatasetError:
    return DatasetError(f"metadata must be a JSON object: {error}")


def set_public_module(*objects: object) -> None:
    for value in objects:
        value.__module__ = "quartors"  # type: ignore[attr-defined]


set_public_module(
    Player,
    Phase,
    Outcome,
    BoardSymmetry,
    BuildInfo,
    QuartorsError,
    IllegalActionError,
    TerminalStateError,
    InvalidConfigurationError,
    ProtocolError,
    InvalidInferenceError,
    DatasetError,
    VersionMismatchError,
    CorruptDatasetError,
    build_info,
)

__all__ = [
    "ACTION_ENCODING_VERSION",
    "ACTION_SIZE",
    "BOARD_SIZE",
    "DATASET_FORMAT_VERSION",
    "MAX_PLIES",
    "OBSERVATION_SHAPE",
    "OBSERVATION_VERSION",
    "ROLLOUT_EVALUATOR",
    "STATE_CONSTRUCTION_ERROR",
    "STATE_ENCODING_VERSION",
    "STATE_IMMUTABLE_ERROR",
    "UNIFORM_EVALUATOR",
    "BoardSymmetry",
    "BuildInfo",
    "CorruptDatasetError",
    "DatasetError",
    "IllegalActionError",
    "InvalidConfigurationError",
    "InvalidInferenceError",
    "Outcome",
    "Phase",
    "Player",
    "ProtocolError",
    "QuartorsError",
    "TerminalStateError",
    "VersionMismatchError",
    "__version__",
    "_native",
    "agent_spec_construction_error",
    "arena_running_error",
    "batch_size_error",
    "build_info",
    "empty_policy_error",
    "expected_type_error",
    "invalid_inference_array_error",
    "metadata_error",
    "metadata_serialization_error",
    "positive_protocol_error",
    "search_running_error",
    "selfplay_running_error",
    "set_public_module",
    "temperature_error",
    "unsigned_error",
    "validate_unsigned",
]
