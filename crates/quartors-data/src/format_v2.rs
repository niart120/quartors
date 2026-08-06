use std::{error::Error, fmt};

use quartors_core::{
    ACTION_ENCODING_VERSION, ACTION_SIZE, STATE_ENCODING_SIZE, STATE_ENCODING_VERSION, State,
};

use crate::{
    TrainingSample,
    sample::{decode_outcome, encode_outcome},
};

pub(crate) const DATASET_FORMAT_VERSION: u16 = 2;
pub(crate) const HEADER_SIZE: usize = 32;
pub(crate) const RECORD_SIZE: usize = 1_200;
const MAGIC: &[u8; 8] = b"QRTSQDS2";
const VISIT_COUNTS_OFFSET: usize = STATE_ENCODING_SIZE;
const GAME_ID_OFFSET: usize = 1_180;
const MODEL_VERSION_OFFSET: usize = 1_188;
const FINAL_OUTCOME_OFFSET: usize = 1_196;
const RESERVED_OFFSET: usize = 1_197;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum FormatError {
    InvalidLength {
        section: &'static str,
        expected: usize,
        actual: usize,
    },
    InvalidMagic,
    VersionMismatch {
        field: &'static str,
        expected: u16,
        actual: u16,
    },
    InvalidField(&'static str),
    InvalidState,
}

impl fmt::Display for FormatError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength {
                section,
                expected,
                actual,
            } => write!(
                formatter,
                "{section} requires {expected} bytes, got {actual}"
            ),
            Self::InvalidMagic => formatter.write_str("invalid shard magic"),
            Self::VersionMismatch {
                field,
                expected,
                actual,
            } => write!(
                formatter,
                "unsupported {field} version {actual}; expected {expected}"
            ),
            Self::InvalidField(field) => write!(formatter, "invalid shard field: {field}"),
            Self::InvalidState => formatter.write_str("invalid encoded game state"),
        }
    }
}

impl Error for FormatError {}

pub(crate) fn encode_header(sample_count: u64) -> [u8; HEADER_SIZE] {
    let mut bytes = [0_u8; HEADER_SIZE];
    bytes[..8].copy_from_slice(MAGIC);
    bytes[8..10].copy_from_slice(&DATASET_FORMAT_VERSION.to_le_bytes());
    bytes[10..12].copy_from_slice(&STATE_ENCODING_VERSION.to_le_bytes());
    bytes[12..14].copy_from_slice(&ACTION_ENCODING_VERSION.to_le_bytes());
    bytes[16..20].copy_from_slice(&(RECORD_SIZE as u32).to_le_bytes());
    bytes[20..28].copy_from_slice(&sample_count.to_le_bytes());
    bytes[28..32].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
    bytes
}

pub(crate) fn decode_header(bytes: &[u8]) -> Result<u64, FormatError> {
    if bytes.len() != HEADER_SIZE {
        return Err(FormatError::InvalidLength {
            section: "shard header",
            expected: HEADER_SIZE,
            actual: bytes.len(),
        });
    }
    if &bytes[..8] != MAGIC {
        return Err(FormatError::InvalidMagic);
    }
    check_version("dataset format", &bytes[8..10], DATASET_FORMAT_VERSION)?;
    check_version("state encoding", &bytes[10..12], STATE_ENCODING_VERSION)?;
    check_version("action encoding", &bytes[12..14], ACTION_ENCODING_VERSION)?;
    if bytes[14..16] != [0, 0] {
        return Err(FormatError::InvalidField("header reserved bytes"));
    }
    if u32::from_le_bytes(bytes[16..20].try_into().unwrap()) != RECORD_SIZE as u32 {
        return Err(FormatError::InvalidField("record size"));
    }
    if u32::from_le_bytes(bytes[28..32].try_into().unwrap()) != HEADER_SIZE as u32 {
        return Err(FormatError::InvalidField("header size"));
    }
    Ok(u64::from_le_bytes(bytes[20..28].try_into().unwrap()))
}

fn check_version(field: &'static str, bytes: &[u8], expected: u16) -> Result<(), FormatError> {
    let actual = u16::from_le_bytes(bytes.try_into().unwrap());
    if actual == expected {
        Ok(())
    } else {
        Err(FormatError::VersionMismatch {
            field,
            expected,
            actual,
        })
    }
}

pub(crate) fn encode_record(sample: &TrainingSample) -> [u8; RECORD_SIZE] {
    let mut bytes = [0_u8; RECORD_SIZE];
    bytes[..STATE_ENCODING_SIZE].copy_from_slice(&sample.state().encode_v2());
    for (index, count) in sample.visit_counts().iter().enumerate() {
        let offset = VISIT_COUNTS_OFFSET + index * 4;
        bytes[offset..offset + 4].copy_from_slice(&count.to_le_bytes());
    }
    bytes[GAME_ID_OFFSET..MODEL_VERSION_OFFSET].copy_from_slice(&sample.game_id().to_le_bytes());
    bytes[MODEL_VERSION_OFFSET..FINAL_OUTCOME_OFFSET]
        .copy_from_slice(&sample.model_version().to_le_bytes());
    bytes[FINAL_OUTCOME_OFFSET] = encode_outcome(sample.final_outcome());
    bytes
}

pub(crate) fn decode_record(bytes: &[u8]) -> Result<TrainingSample, FormatError> {
    if bytes.len() != RECORD_SIZE {
        return Err(FormatError::InvalidLength {
            section: "sample record",
            expected: RECORD_SIZE,
            actual: bytes.len(),
        });
    }
    if bytes[RESERVED_OFFSET..].iter().any(|&byte| byte != 0) {
        return Err(FormatError::InvalidField("record reserved bytes"));
    }
    let state =
        State::decode_v2(&bytes[..STATE_ENCODING_SIZE]).map_err(|_| FormatError::InvalidState)?;
    let mut visit_counts = [0_u32; ACTION_SIZE];
    for (index, count) in visit_counts.iter_mut().enumerate() {
        let offset = VISIT_COUNTS_OFFSET + index * 4;
        *count = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
    }
    Ok(TrainingSample::from_record_parts(
        state,
        visit_counts,
        u64::from_le_bytes(
            bytes[GAME_ID_OFFSET..MODEL_VERSION_OFFSET]
                .try_into()
                .unwrap(),
        ),
        u64::from_le_bytes(
            bytes[MODEL_VERSION_OFFSET..FINAL_OUTCOME_OFFSET]
                .try_into()
                .unwrap(),
        ),
        decode_outcome(bytes[FINAL_OUTCOME_OFFSET])?,
    ))
}

#[cfg(test)]
mod tests {
    use quartors_core::{Action, Outcome, Piece, Player, Position, State};

    use super::*;

    fn sample() -> TrainingSample {
        let state = State::initial(Player::P0)
            .apply(Action::GiveOnly(Piece::try_from(3).unwrap()))
            .unwrap();
        let mut visits = [0; ACTION_SIZE];
        visits[Action::place_and_give(
            Position::try_from(0).unwrap(),
            Piece::try_from(0).unwrap(),
        )
        .index()] = 11;
        visits[Action::place_and_give(
            Position::try_from(15).unwrap(),
            Piece::try_from(15).unwrap(),
        )
        .index()] = 2;
        TrainingSample::new(state, visits, 17, 5, Outcome::P1Win).unwrap()
    }

    #[test]
    fn header_is_fixed_little_endian_and_round_trips() {
        let bytes = encode_header(0x0102_0304_0506_0708);
        assert_eq!(&bytes[..8], b"QRTSQDS2");
        assert_eq!(&bytes[20..28], &[8, 7, 6, 5, 4, 3, 2, 1]);
        assert_eq!(decode_header(&bytes), Ok(0x0102_0304_0506_0708));
    }

    #[test]
    fn record_is_fixed_length_and_round_trips() {
        let sample = sample();
        let bytes = encode_record(&sample);
        assert_eq!(bytes.len(), RECORD_SIZE);
        assert_eq!(decode_record(&bytes), Ok(sample));
    }

    #[test]
    fn header_rejects_unknown_version_and_reserved_bytes() {
        let mut unknown = encode_header(1);
        unknown[8..10].copy_from_slice(&3_u16.to_le_bytes());
        assert!(matches!(
            decode_header(&unknown),
            Err(FormatError::VersionMismatch {
                field: "dataset format",
                expected: 2,
                actual: 3
            })
        ));

        let mut reserved = encode_header(1);
        reserved[14] = 1;
        assert_eq!(
            decode_header(&reserved),
            Err(FormatError::InvalidField("header reserved bytes"))
        );
    }

    #[test]
    fn record_rejects_invalid_state_outcome_and_reserved_bytes() {
        let encoded = encode_record(&sample());

        let mut invalid_state = encoded;
        invalid_state[18] = 99;
        assert_eq!(
            decode_record(&invalid_state),
            Err(FormatError::InvalidState)
        );

        let mut invalid_outcome = encoded;
        invalid_outcome[FINAL_OUTCOME_OFFSET] = 0;
        assert_eq!(
            decode_record(&invalid_outcome),
            Err(FormatError::InvalidField("final outcome"))
        );

        let mut reserved = encoded;
        reserved[RECORD_SIZE - 1] = 1;
        assert_eq!(
            decode_record(&reserved),
            Err(FormatError::InvalidField("record reserved bytes"))
        );
    }
}
