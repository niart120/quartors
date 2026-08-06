use quartors_core::{Action, IllegalAction, Outcome, Piece, Player, Position, State};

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

fn piece(id: u8) -> Piece {
    Piece::try_from(id).unwrap()
}

fn position(id: u8) -> Position {
    Position::try_from(id).unwrap()
}

fn play_terminal_placements(pieces: &[u8], positions: &[u8]) -> State {
    assert_eq!(pieces.len(), positions.len());
    let mut state = State::initial(Player::P0)
        .apply(Action::GiveOnly(piece(pieces[0])))
        .unwrap();
    for index in 0..pieces.len() {
        let action = if index + 1 == pieces.len() {
            Action::PlaceOnly(position(positions[index]))
        } else {
            Action::PlaceAndGive {
                position: position(positions[index]),
                give_piece: piece(pieces[index + 1]),
            }
        };
        state = state.apply(action).unwrap();
    }
    state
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
                let state = play_terminal_placements(
                    &pieces_with_only_attribute_in_common(attribute, value),
                    &line,
                );
                assert_eq!(state.outcome(), Some(Outcome::P0Win));
                assert_eq!(state.returns(), [1.0, -1.0]);
                assert!(state.is_terminal());
                assert!(state.legal_actions().is_empty());
                assert!(state.validate().is_ok());
            }
        }
    }
}

#[test]
fn four_pieces_without_a_common_attribute_do_not_win() {
    let pieces = [0, 3, 5, 14];
    let positions = WINNING_LINES[0];
    let mut state = State::initial(Player::P0)
        .apply(Action::GiveOnly(piece(pieces[0])))
        .unwrap();
    for index in 0..pieces.len() {
        let give_piece = if index + 1 < pieces.len() {
            pieces[index + 1]
        } else {
            1
        };
        state = state
            .apply(Action::PlaceAndGive {
                position: position(positions[index]),
                give_piece: piece(give_piece),
            })
            .unwrap();
    }

    assert_eq!(state.outcome(), None);
    assert!(!state.is_terminal());
    assert_eq!(state.ply(), 5);
    assert_eq!(state.placement_count(), 4);
}

#[test]
fn a_full_non_winning_board_is_a_draw_at_the_maximum_ply() {
    let draw_board = [0, 6, 10, 1, 12, 2, 3, 13, 11, 4, 5, 14, 8, 15, 7, 9];
    let positions = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let state = play_terminal_placements(&draw_board, &positions);

    assert_eq!(state.outcome(), Some(Outcome::Draw));
    assert_eq!(state.returns(), [0.0, 0.0]);
    assert_eq!(state.ply(), 17);
    assert_eq!(state.placement_count(), 16);
    assert_eq!(state.actor(), None);
    assert!(state.legal_actions().is_empty());
    assert_eq!(
        state.apply(Action::GiveOnly(piece(0))),
        Err(IllegalAction::Terminal {
            action: Action::GiveOnly(piece(0)),
        })
    );
    assert!(state.validate().is_ok());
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
