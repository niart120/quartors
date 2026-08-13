use std::{collections::BTreeSet, time::Instant};

use quartors_solver::RepresentativeLayers;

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

fn permutations_of_four() -> Vec<[u8; 4]> {
    let mut current = [0, 1, 2, 3];
    let mut permutations = vec![current];
    while next_permutation(&mut current) {
        permutations.push(current);
    }
    permutations
}

fn next_permutation(values: &mut [u8; 4]) -> bool {
    let Some(pivot) = (0..values.len() - 1)
        .rev()
        .find(|index| values[*index] < values[*index + 1])
    else {
        return false;
    };
    let successor = (pivot + 1..values.len())
        .rev()
        .find(|index| values[*index] > values[pivot])
        .expect("a successor exists after a permutation pivot");
    values.swap(pivot, successor);
    values[pivot + 1..].reverse();
    true
}

fn sorted_line(mut line: [u8; 4]) -> [u8; 4] {
    line.sort_unstable();
    line
}

fn independent_board_group() -> Vec<[u8; 16]> {
    let permutations = permutations_of_four();
    let expected_lines = WINNING_LINES
        .map(sorted_line)
        .into_iter()
        .collect::<BTreeSet<_>>();
    let mut group = BTreeSet::new();
    for row_permutation in &permutations {
        for column_permutation in &permutations {
            for transpose in [false, true] {
                let mapping = std::array::from_fn(|position| {
                    let row = position as u8 / 4;
                    let column = position as u8 % 4;
                    let (source_row, source_column) = if transpose {
                        (column, row)
                    } else {
                        (row, column)
                    };
                    row_permutation[usize::from(source_row)] * 4
                        + column_permutation[usize::from(source_column)]
                });
                let transformed_lines = WINNING_LINES
                    .map(|line| sorted_line(line.map(|position| mapping[position as usize])))
                    .into_iter()
                    .collect::<BTreeSet<_>>();
                if transformed_lines == expected_lines {
                    group.insert(mapping);
                }
            }
        }
    }
    group.into_iter().collect()
}

fn independent_piece_group() -> Vec<[u8; 16]> {
    let mut group = Vec::with_capacity(384);
    for permutation in permutations_of_four() {
        for flip_mask in 0..16 {
            group.push(std::array::from_fn(|piece| {
                let mut transformed = 0;
                for (target_attribute, source_attribute) in permutation.into_iter().enumerate() {
                    transformed |= ((piece as u8 >> source_attribute) & 1) << target_attribute;
                }
                transformed ^ flip_mask
            }));
        }
    }
    group
}

fn cycle_counts<const N: usize>(mapping: &[u8; N]) -> [u8; 17] {
    let mut counts = [0; 17];
    let mut seen = [false; N];
    for start in 0..N {
        if seen[start] {
            continue;
        }
        let mut length = 0;
        let mut current = start;
        while !seen[current] {
            seen[current] = true;
            length += 1;
            current = usize::from(mapping[current]);
        }
        counts[length] += 1;
    }
    counts
}

fn choose(total: u64, selected: u64) -> u64 {
    if selected > total {
        return 0;
    }
    let selected = selected.min(total - selected);
    (0..selected).fold(1, |value, offset| value * (total - offset) / (offset + 1))
}

fn falling_factorial(total: u64, selected: u64) -> u64 {
    if selected > total {
        return 0;
    }
    (0..selected).fold(1, |value, offset| value * (total - offset))
}

fn fixed_raw_configurations(
    board_cycles: &[u8; 17],
    piece_cycles: &[u8; 17],
    placement_count: u8,
) -> u64 {
    let mut total = 0;
    for one_cycles in 0..=placement_count {
        for two_cycles in 0..=placement_count / 2 {
            for three_cycles in 0..=placement_count / 3 {
                for four_cycles in 0..=placement_count / 4 {
                    let occupied = one_cycles + 2 * two_cycles + 3 * three_cycles + 4 * four_cycles;
                    if occupied != placement_count {
                        continue;
                    }
                    let selected_fixed_points =
                        u64::from(piece_cycles[1]).saturating_sub(u64::from(one_cycles));
                    if selected_fixed_points == 0 {
                        continue;
                    }
                    let choices = [one_cycles, two_cycles, three_cycles, four_cycles];
                    let mut fixed = selected_fixed_points;
                    for (offset, selected_cycles) in choices.into_iter().enumerate() {
                        let length = offset + 1;
                        fixed *=
                            choose(u64::from(board_cycles[length]), u64::from(selected_cycles));
                        fixed *= falling_factorial(
                            u64::from(piece_cycles[length]),
                            u64::from(selected_cycles),
                        );
                        fixed *= (length as u64).pow(u32::from(selected_cycles));
                    }
                    total += fixed;
                }
            }
        }
    }
    total
}

fn burnside_raw_counts() -> [u64; 4] {
    let board_group = independent_board_group();
    let piece_group = independent_piece_group();
    assert_eq!(board_group.len(), 32);
    assert_eq!(piece_group.len(), 384);
    let board_cycles = board_group.iter().map(cycle_counts).collect::<Vec<_>>();
    let piece_cycles = piece_group.iter().map(cycle_counts).collect::<Vec<_>>();
    std::array::from_fn(|offset| {
        let placement_count = offset as u8 + 1;
        let fixed_sum = board_cycles
            .iter()
            .flat_map(|board| {
                piece_cycles
                    .iter()
                    .map(move |pieces| fixed_raw_configurations(board, pieces, placement_count))
            })
            .sum::<u64>();
        let group_order = (board_group.len() * piece_group.len()) as u64;
        assert_eq!(fixed_sum % group_order, 0);
        fixed_sum / group_order
    })
}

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

fn winning_piece_assignments() -> Vec<[u8; 4]> {
    let mut assignments = Vec::new();
    for first in 0..16 {
        for second in 0..16 {
            for third in 0..16 {
                for fourth in 0..16 {
                    let pieces = [first, second, third, fourth];
                    if pieces.into_iter().collect::<BTreeSet<_>>().len() == 4
                        && has_common_attribute(pieces)
                    {
                        assignments.push(pieces);
                    }
                }
            }
        }
    }
    assignments
}

fn line_cycle_type(mapping: &[u8; 16], line: [u8; 4]) -> Option<usize> {
    if !line
        .into_iter()
        .all(|position| line.contains(&mapping[position as usize]))
    {
        return None;
    }
    let restricted: [u8; 4] = std::array::from_fn(|index| {
        line.iter()
            .position(|position| *position == mapping[line[index] as usize])
            .expect("an invariant line maps into itself") as u8
    });
    let cycles = cycle_counts(&restricted);
    match (cycles[1], cycles[2], cycles[4]) {
        (4, 0, 0) => Some(0),
        (2, 1, 0) => Some(1),
        (0, 2, 0) => Some(2),
        (0, 0, 1) => Some(3),
        _ => panic!("unexpected cycle structure on an invariant winning line"),
    }
}

fn fixed_winning_assignments(
    piece_mapping: &[u8; 16],
    line_cycle_type: usize,
    assignments: &[[u8; 4]],
) -> u64 {
    const LINE_PERMUTATIONS: [[usize; 4]; 4] =
        [[0, 1, 2, 3], [1, 0, 2, 3], [1, 0, 3, 2], [1, 2, 3, 0]];
    let line_mapping = LINE_PERMUTATIONS[line_cycle_type];
    let fixed_points = (0..16)
        .filter(|piece| piece_mapping[*piece] as usize == *piece)
        .count();
    assignments
        .iter()
        .filter_map(|pieces| {
            let equivariant = (0..4)
                .all(|index| pieces[line_mapping[index]] == piece_mapping[pieces[index] as usize]);
            if !equivariant {
                return None;
            }
            let used_fixed_points = pieces
                .iter()
                .filter(|piece| piece_mapping[**piece as usize] == **piece)
                .count();
            Some((fixed_points - used_fixed_points) as u64)
        })
        .sum()
}

fn burnside_winning_four_count() -> u64 {
    let board_group = independent_board_group();
    let piece_group = independent_piece_group();
    let assignments = winning_piece_assignments();
    assert_eq!(assignments.len(), 12_864);

    let piece_fixed_counts = piece_group
        .iter()
        .map(|mapping| {
            std::array::from_fn(|cycle_type| {
                fixed_winning_assignments(mapping, cycle_type, &assignments)
            })
        })
        .collect::<Vec<[u64; 4]>>();
    let fixed_sum = board_group
        .iter()
        .map(|mapping| {
            let mut profile = [0_u64; 4];
            for line in WINNING_LINES {
                if let Some(cycle_type) = line_cycle_type(mapping, line) {
                    profile[cycle_type] += 1;
                }
            }
            piece_fixed_counts
                .iter()
                .map(|counts| {
                    profile
                        .iter()
                        .zip(counts)
                        .map(|(line_count, assignment_count)| line_count * assignment_count)
                        .sum::<u64>()
                })
                .sum::<u64>()
        })
        .sum::<u64>();
    let group_order = (board_group.len() * piece_group.len()) as u64;
    assert_eq!(fixed_sum % group_order, 0);
    fixed_sum / group_order
}

#[test]
fn independent_burnside_counts_raw_orbits_and_winning_four_orbits() {
    let raw_counts = burnside_raw_counts();
    let winning_four_count = burnside_winning_four_count();
    assert_eq!(raw_counts, [8, 148, 3382, 91746]);
    assert_eq!(winning_four_count, 188);
    assert_eq!(raw_counts[3] - winning_four_count, 91558);
}

#[test]
#[ignore = "release-only exhaustive representative enumeration"]
fn full_representative_counts_through_four() {
    let started = Instant::now();
    let layers = RepresentativeLayers::through(4)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let counts = layers.iter().map(|layer| layer.len()).collect::<Vec<_>>();
    println!(
        "representative counts {counts:?} in {:?}",
        started.elapsed()
    );
    assert_eq!(counts, [1, 8, 148, 3382, 91558]);
}
