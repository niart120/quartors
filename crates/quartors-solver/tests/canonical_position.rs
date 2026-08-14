use quartors_core::{Action, Piece, Player, Position, State};
use quartors_solver::{BoardAutomorphism, CanonicalPositionError, CanonicalPositionKey};

fn piece(id: u8) -> Piece {
    Piece::try_from(id).unwrap()
}

fn position(id: u8) -> Position {
    Position::try_from(id).unwrap()
}

fn state_with_positions(first_selector: Player, positions: [u8; 3]) -> State {
    State::initial(first_selector)
        .apply(Action::give_only(piece(0)))
        .unwrap()
        .apply(Action::place_and_give(position(positions[0]), piece(1)))
        .unwrap()
        .apply(Action::place_and_give(position(positions[1]), piece(2)))
        .unwrap()
        .apply(Action::place_and_give(position(positions[2]), piece(4)))
        .unwrap()
}

fn transformed_piece(id: u8) -> Piece {
    // Swap attribute bits 0 and 2, then complement attributes 1 and 3.
    let permuted = ((id & 0b0001) << 2) | (id & 0b1010) | ((id & 0b0100) >> 2);
    piece(permuted ^ 0b1010)
}

fn transformed_state(automorphism: BoardAutomorphism) -> State {
    let positions = [0, 5, 10];
    State::initial(Player::P1)
        .apply(Action::give_only(transformed_piece(0)))
        .unwrap()
        .apply(Action::place_and_give(
            automorphism.transform_position(position(positions[0])),
            transformed_piece(1),
        ))
        .unwrap()
        .apply(Action::place_and_give(
            automorphism.transform_position(position(positions[1])),
            transformed_piece(2),
        ))
        .unwrap()
        .apply(Action::place_and_give(
            automorphism.transform_position(position(positions[2])),
            transformed_piece(4),
        ))
        .unwrap()
}

#[test]
fn canonical_key_identifies_actor_board_and_piece_automorphism_orbits() {
    let reference = state_with_positions(Player::P0, [0, 5, 10]);
    let reference_key = CanonicalPositionKey::try_from(&reference).unwrap();

    let other_actor = state_with_positions(Player::P1, [0, 5, 10]);
    assert_eq!(
        CanonicalPositionKey::try_from(&other_actor).unwrap(),
        reference_key
    );

    for automorphism in BoardAutomorphism::ALL {
        assert_eq!(
            CanonicalPositionKey::try_from(&transformed_state(automorphism)).unwrap(),
            reference_key
        );
    }
}

#[test]
fn canonical_key_distinguishes_different_winning_line_incidence() {
    let same_row = State::initial(Player::P0)
        .apply(Action::give_only(piece(0)))
        .unwrap()
        .apply(Action::place_and_give(position(0), piece(1)))
        .unwrap()
        .apply(Action::place_and_give(position(1), piece(2)))
        .unwrap();
    let no_shared_line = State::initial(Player::P0)
        .apply(Action::give_only(piece(0)))
        .unwrap()
        .apply(Action::place_and_give(position(0), piece(1)))
        .unwrap()
        .apply(Action::place_and_give(position(6), piece(2)))
        .unwrap();

    assert_ne!(
        CanonicalPositionKey::try_from(&same_row).unwrap(),
        CanonicalPositionKey::try_from(&no_shared_line).unwrap()
    );
}

#[test]
fn canonical_key_rejects_initial_and_terminal_states_separately() {
    assert_eq!(
        CanonicalPositionKey::try_from(&State::initial(Player::P0)),
        Err(CanonicalPositionError::InitialState)
    );

    let terminal = State::initial(Player::P0)
        .apply(Action::give_only(piece(0)))
        .unwrap()
        .apply(Action::place_and_give(position(0), piece(1)))
        .unwrap()
        .apply(Action::place_and_give(position(1), piece(2)))
        .unwrap()
        .apply(Action::place_and_give(position(2), piece(3)))
        .unwrap()
        .apply(Action::place_only(position(3)))
        .unwrap();
    assert_eq!(
        CanonicalPositionKey::try_from(&terminal),
        Err(CanonicalPositionError::TerminalState)
    );
}
