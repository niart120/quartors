use quartors_core::{Action, BoardSymmetry, Piece, Player, Position, State, transform_action};

const SYMMETRIES: [BoardSymmetry; 8] = [
    BoardSymmetry::Identity,
    BoardSymmetry::Rotate90,
    BoardSymmetry::Rotate180,
    BoardSymmetry::Rotate270,
    BoardSymmetry::FlipHorizontal,
    BoardSymmetry::FlipVertical,
    BoardSymmetry::FlipMainDiagonal,
    BoardSymmetry::FlipAntiDiagonal,
];

fn piece(id: u8) -> Piece {
    Piece::try_from(id).unwrap()
}

fn position(id: u8) -> Position {
    Position::try_from(id).unwrap()
}

fn expected_position(id: u8, symmetry: BoardSymmetry) -> u8 {
    let (row, column) = (id / 4, id % 4);
    let (new_row, new_column) = match symmetry {
        BoardSymmetry::Identity => (row, column),
        BoardSymmetry::Rotate90 => (column, 3 - row),
        BoardSymmetry::Rotate180 => (3 - row, 3 - column),
        BoardSymmetry::Rotate270 => (3 - column, row),
        BoardSymmetry::FlipHorizontal => (3 - row, column),
        BoardSymmetry::FlipVertical => (row, 3 - column),
        BoardSymmetry::FlipMainDiagonal => (column, row),
        BoardSymmetry::FlipAntiDiagonal => (3 - column, 3 - row),
    };
    new_row * 4 + new_column
}

fn asymmetric_state() -> State {
    State::initial(Player::P1)
        .apply(Action::GiveOnly(piece(2)))
        .unwrap()
        .apply(Action::PlaceAndGive {
            position: position(1),
            give_piece: piece(9),
        })
        .unwrap()
        .apply(Action::PlaceAndGive {
            position: position(6),
            give_piece: piece(15),
        })
        .unwrap()
        .apply(Action::PlaceAndGive {
            position: position(14),
            give_piece: piece(4),
        })
        .unwrap()
}

#[test]
fn all_position_transforms_follow_the_normative_coordinate_formulas() {
    for symmetry in SYMMETRIES {
        for id in 0..16 {
            assert_eq!(
                position(id).transform(symmetry).id(),
                expected_position(id, symmetry)
            );
        }
    }
}

#[test]
fn state_transform_round_trips_with_each_inverse() {
    let state = asymmetric_state();
    for symmetry in SYMMETRIES {
        assert_eq!(
            state.transform(symmetry).transform(symmetry.inverse()),
            state
        );
    }
}

#[test]
fn action_transform_changes_only_the_place_axis_and_preserves_legality() {
    let give_only = Action::GiveOnly(piece(7));
    for symmetry in SYMMETRIES {
        assert_eq!(transform_action(give_only, symmetry), give_only);
    }

    let state = asymmetric_state();
    for symmetry in SYMMETRIES {
        let transformed = state.transform(symmetry);
        for action in state.legal_actions() {
            let mapped = transform_action(action, symmetry);
            assert!(transformed.legal_actions().contains(mapped));
            assert_eq!(mapped.give_piece(), action.give_piece());
            assert_eq!(
                mapped.position().map(Position::id),
                action
                    .position()
                    .map(|position| expected_position(position.id(), symmetry))
            );
        }
    }
}
