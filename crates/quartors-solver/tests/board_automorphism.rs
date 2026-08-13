use std::collections::HashSet;

use quartors_core::{BoardSymmetry, Position};
use quartors_solver::{BOARD_AUTOMORPHISM_COUNT, BoardAutomorphism};

const WINNING_LINES: [[u8; 4]; 10] = [
    [0, 1, 2, 3],
    [4, 5, 6, 7],
    [8, 9, 10, 11],
    [12, 13, 14, 15],
    [0, 4, 8, 12],
    [1, 5, 9, 13],
    [2, 6, 10, 14],
    [3, 7, 11, 15],
    [0, 5, 10, 15],
    [3, 6, 9, 12],
];

const BOARD_SYMMETRIES: [BoardSymmetry; 8] = [
    BoardSymmetry::Identity,
    BoardSymmetry::Rotate90,
    BoardSymmetry::Rotate180,
    BoardSymmetry::Rotate270,
    BoardSymmetry::FlipHorizontal,
    BoardSymmetry::FlipVertical,
    BoardSymmetry::FlipMainDiagonal,
    BoardSymmetry::FlipAntiDiagonal,
];

fn position(id: u8) -> Position {
    Position::try_from(id).unwrap()
}

fn mapping(automorphism: BoardAutomorphism) -> [u8; 16] {
    std::array::from_fn(|id| automorphism.transform_position(position(id as u8)).id())
}

fn sorted_line(line: [u8; 4]) -> [u8; 4] {
    let mut sorted = line;
    sorted.sort_unstable();
    sorted
}

#[test]
fn all_board_automorphisms_are_unique_bijections_preserving_winning_lines() {
    assert_eq!(BoardAutomorphism::ALL.len(), BOARD_AUTOMORPHISM_COUNT);

    let mappings = BoardAutomorphism::ALL
        .into_iter()
        .map(mapping)
        .collect::<HashSet<_>>();
    assert_eq!(mappings.len(), BOARD_AUTOMORPHISM_COUNT);

    let winning_lines = WINNING_LINES
        .map(sorted_line)
        .into_iter()
        .collect::<HashSet<_>>();
    for automorphism in BoardAutomorphism::ALL {
        let transformed_positions = mapping(automorphism).into_iter().collect::<HashSet<_>>();
        assert_eq!(transformed_positions.len(), 16);
        assert_eq!(transformed_positions, HashSet::from_iter(0..16));

        let transformed_lines = WINNING_LINES
            .map(|line| {
                sorted_line(line.map(|id| automorphism.transform_position(position(id)).id()))
            })
            .into_iter()
            .collect::<HashSet<_>>();
        assert_eq!(transformed_lines, winning_lines);
    }
}

#[test]
fn composition_and_inverse_form_a_group_with_the_documented_order() {
    for left in BoardAutomorphism::ALL {
        assert_eq!(left.compose(BoardAutomorphism::IDENTITY), left);
        assert_eq!(BoardAutomorphism::IDENTITY.compose(left), left);
        assert_eq!(left.compose(left.inverse()), BoardAutomorphism::IDENTITY);
        assert_eq!(left.inverse().compose(left), BoardAutomorphism::IDENTITY);

        for right in BoardAutomorphism::ALL {
            let composed = left.compose(right);
            assert!(BoardAutomorphism::ALL.contains(&composed));
            for id in 0..16 {
                let original = position(id);
                assert_eq!(
                    composed.transform_position(original),
                    left.transform_position(right.transform_position(original))
                );
            }
        }
    }
}

#[test]
fn existing_square_symmetries_are_a_subset_of_board_automorphisms() {
    for symmetry in BOARD_SYMMETRIES {
        let expected =
            std::array::from_fn::<_, 16, _>(|id| position(id as u8).transform(symmetry).id());
        assert!(
            BoardAutomorphism::ALL
                .into_iter()
                .any(|automorphism| mapping(automorphism) == expected)
        );
    }
}
