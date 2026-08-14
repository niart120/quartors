#[cfg(test)]
pub(crate) const PIECE_AUTOMORPHISM_COUNT: usize = 384;

pub(crate) const ATTRIBUTE_PERMUTATIONS: [[u8; 4]; 24] = [
    [0, 1, 2, 3],
    [0, 1, 3, 2],
    [0, 2, 1, 3],
    [0, 2, 3, 1],
    [0, 3, 1, 2],
    [0, 3, 2, 1],
    [1, 0, 2, 3],
    [1, 0, 3, 2],
    [1, 2, 0, 3],
    [1, 2, 3, 0],
    [1, 3, 0, 2],
    [1, 3, 2, 0],
    [2, 0, 1, 3],
    [2, 0, 3, 1],
    [2, 1, 0, 3],
    [2, 1, 3, 0],
    [2, 3, 0, 1],
    [2, 3, 1, 0],
    [3, 0, 1, 2],
    [3, 0, 2, 1],
    [3, 1, 0, 2],
    [3, 1, 2, 0],
    [3, 2, 0, 1],
    [3, 2, 1, 0],
];

#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct PieceAutomorphism(u16);

#[cfg(test)]
impl PieceAutomorphism {
    pub(crate) const ALL: [Self; PIECE_AUTOMORPHISM_COUNT] = all_automorphisms();

    pub(crate) const fn transform_id(self, piece: u8) -> u8 {
        let permutation = ATTRIBUTE_PERMUTATIONS[(self.0 / 16) as usize];
        permute_attributes(piece, permutation) ^ (self.0 % 16) as u8
    }
}

pub(crate) const fn permute_attributes(piece: u8, permutation: [u8; 4]) -> u8 {
    let mut transformed = 0;
    let mut target_attribute = 0;
    while target_attribute < 4 {
        let source_attribute = permutation[target_attribute];
        transformed |= ((piece >> source_attribute) & 1) << target_attribute;
        target_attribute += 1;
    }
    transformed
}

#[cfg(test)]
const fn all_automorphisms() -> [PieceAutomorphism; PIECE_AUTOMORPHISM_COUNT] {
    let mut automorphisms = [PieceAutomorphism(0); PIECE_AUTOMORPHISM_COUNT];
    let mut index = 0;
    while index < PIECE_AUTOMORPHISM_COUNT {
        automorphisms[index] = PieceAutomorphism(index as u16);
        index += 1;
    }
    automorphisms
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{PIECE_AUTOMORPHISM_COUNT, PieceAutomorphism};

    fn has_common_attribute(pieces: [u8; 4]) -> bool {
        let all_one = pieces
            .into_iter()
            .fold(0b1111, |common, piece| common & piece);
        let all_zero = pieces
            .into_iter()
            .fold(0b1111, |common, piece| common & !piece)
            & 0b1111;
        all_one | all_zero != 0
    }

    #[test]
    fn all_piece_automorphisms_are_unique_bijections() {
        assert_eq!(PieceAutomorphism::ALL.len(), PIECE_AUTOMORPHISM_COUNT);
        let mappings = PieceAutomorphism::ALL
            .into_iter()
            .map(|automorphism| {
                std::array::from_fn::<_, 16, _>(|piece| automorphism.transform_id(piece as u8))
            })
            .collect::<HashSet<_>>();
        assert_eq!(mappings.len(), PIECE_AUTOMORPHISM_COUNT);
        for mapping in mappings {
            assert_eq!(mapping.into_iter().collect::<HashSet<_>>().len(), 16);
        }
    }

    #[test]
    fn every_piece_automorphism_preserves_quarto_for_all_four_piece_sets() {
        for first in 0..16 {
            for second in first + 1..16 {
                for third in second + 1..16 {
                    for fourth in third + 1..16 {
                        let pieces = [first, second, third, fourth];
                        let expected = has_common_attribute(pieces);
                        for automorphism in PieceAutomorphism::ALL {
                            assert_eq!(
                                has_common_attribute(
                                    pieces.map(|piece| { automorphism.transform_id(piece) })
                                ),
                                expected
                            );
                        }
                    }
                }
            }
        }
    }
}
