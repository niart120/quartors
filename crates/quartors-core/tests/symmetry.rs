use quartors_core::{Action, BoardSymmetry, Phase, Player, Position, State, transform_action};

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

fn action(id: u8) -> Action {
    Action::try_from(id).unwrap()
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

#[test]
fn all_position_transforms_follow_the_normative_coordinate_formulas() {
    for symmetry in SYMMETRIES {
        for id in 0..16 {
            let position = Position::try_from(id).unwrap();
            assert_eq!(
                position.transform(symmetry).id(),
                expected_position(id, symmetry)
            );
        }
    }
}

#[test]
fn state_transform_round_trips_with_each_inverse() {
    let state = State::initial(Player::P1)
        .apply(action(2))
        .unwrap()
        .apply(action(1))
        .unwrap()
        .apply(action(9))
        .unwrap()
        .apply(action(6))
        .unwrap()
        .apply(action(15))
        .unwrap()
        .apply(action(14))
        .unwrap()
        .apply(action(4))
        .unwrap();

    for symmetry in SYMMETRIES {
        assert_eq!(
            state.transform(symmetry).transform(symmetry.inverse()),
            state
        );
    }
}

#[test]
fn place_actions_and_legal_masks_follow_the_board_but_select_actions_do_not() {
    let select_state = State::initial(Player::P0);
    for symmetry in SYMMETRIES {
        for select_action in select_state.legal_actions() {
            assert_eq!(
                transform_action(select_action, Phase::Select, symmetry),
                select_action
            );
        }
    }

    let place_state = select_state
        .apply(action(2))
        .unwrap()
        .apply(action(1))
        .unwrap()
        .apply(action(9))
        .unwrap();
    for symmetry in SYMMETRIES {
        let transformed = place_state.transform(symmetry);
        for place_action in place_state.legal_actions() {
            let mapped = transform_action(place_action, Phase::Place, symmetry);
            assert!(transformed.legal_actions().contains(mapped));
            assert_eq!(mapped.id(), expected_position(place_action.id(), symmetry));
        }
    }
}
