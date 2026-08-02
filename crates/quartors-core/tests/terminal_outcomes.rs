use quartors_core::{Action, IllegalAction, Outcome, Player, State};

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

fn action(id: u8) -> Action {
    Action::try_from(id).unwrap()
}

fn play_placements(pieces: &[u8], positions: &[u8]) -> State {
    pieces
        .iter()
        .zip(positions)
        .fold(State::initial(Player::P0), |state, (&piece, &position)| {
            state
                .apply(action(piece))
                .unwrap()
                .apply(action(position))
                .unwrap()
        })
}

fn pieces_with_only_attribute_in_common(attribute: u8, value: u8) -> [u8; 4] {
    [0_u8, 3, 5, 6].map(|pattern| {
        let mut piece = value << attribute;
        let mut source_bit = 0;
        for target_bit in 0..4 {
            if target_bit != attribute {
                piece |= ((pattern >> source_bit) & 1) << target_bit;
                source_bit += 1;
            }
        }
        piece
    })
}

#[test]
fn all_ten_lines_win_for_each_shared_attribute_value() {
    for line in WINNING_LINES {
        for attribute in 0..4 {
            for value in 0..=1 {
                let state = play_placements(
                    &pieces_with_only_attribute_in_common(attribute, value),
                    &line,
                );
                assert_eq!(state.outcome(), Some(Outcome::P0Win));
                assert_eq!(state.returns(), [1.0, -1.0]);
                assert!(state.is_terminal());
                assert_eq!(state.legal_mask_bits(), 0);
            }
        }
    }
}

#[test]
fn four_pieces_without_a_common_attribute_do_not_win() {
    let state = play_placements(&[0, 3, 5, 14], &WINNING_LINES[0]);

    assert_eq!(state.outcome(), None);
    assert!(!state.is_terminal());
    assert_eq!(state.ply(), 8);
}

#[test]
fn a_full_non_winning_board_is_a_draw_at_the_maximum_ply() {
    let draw_board = [0, 6, 10, 1, 12, 2, 3, 13, 11, 4, 5, 14, 8, 15, 7, 9];
    let positions = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let state = play_placements(&draw_board, &positions);

    assert_eq!(state.outcome(), Some(Outcome::Draw));
    assert_eq!(state.returns(), [0.0, 0.0]);
    assert_eq!(state.ply(), 32);
    assert_eq!(state.placement_count(), 16);
    assert_eq!(state.actor(), None);
    assert_eq!(state.phase(), None);
    assert!(state.legal_actions().is_empty());
    assert_eq!(
        state.apply(action(0)),
        Err(IllegalAction::Terminal { action: action(0) })
    );
}

#[test]
fn outcome_values_are_from_the_requested_player_perspective() {
    assert_eq!(Outcome::P0Win.value_for(Player::P0), 1.0);
    assert_eq!(Outcome::P0Win.value_for(Player::P1), -1.0);
    assert_eq!(Outcome::P1Win.value_for(Player::P0), -1.0);
    assert_eq!(Outcome::P1Win.value_for(Player::P1), 1.0);
    assert_eq!(Outcome::Draw.value_for(Player::P0), 0.0);
    assert_eq!(Outcome::Draw.value_for(Player::P1), 0.0);
}
