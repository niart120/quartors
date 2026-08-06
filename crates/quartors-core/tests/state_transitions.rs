use quartors_core::{Action, IllegalAction, Piece, Player, Position, State};

fn piece(id: u8) -> Piece {
    Piece::try_from(id).unwrap()
}

fn position(id: u8) -> Position {
    Position::try_from(id).unwrap()
}

#[test]
fn give_only_changes_actor_and_selects_the_first_piece_without_mutating_source() {
    let initial = State::initial(Player::P0);
    let selected = initial.apply(Action::GiveOnly(piece(3))).unwrap();

    assert_eq!(initial, State::initial(Player::P0));
    assert_eq!(selected.actor(), Some(Player::P1));
    assert_eq!(selected.selected_piece(), Some(piece(3)));
    assert_eq!(selected.remaining_mask(), !(1 << 3));
    assert_eq!(selected.legal_actions().len(), 240);
    assert_eq!(selected.ply(), 1);
    assert_eq!(selected.placement_count(), 0);
}

#[test]
fn place_and_give_places_the_current_piece_selects_the_next_and_changes_actor() {
    let placing = State::initial(Player::P0)
        .apply(Action::GiveOnly(piece(3)))
        .unwrap();
    let action = Action::PlaceAndGive {
        position: position(5),
        give_piece: piece(4),
    };
    let placed = placing.apply(action).unwrap();

    assert_eq!(placing.board(), [None; 16]);
    assert_eq!(placed.actor(), Some(Player::P0));
    assert_eq!(placed.selected_piece(), Some(piece(4)));
    assert_eq!(placed.board()[5], Some(piece(3)));
    assert_eq!(placed.remaining_mask(), !(1 << 3) & !(1 << 4));
    assert_eq!(placed.ply(), 2);
    assert_eq!(placed.placement_count(), 1);
    assert!(placed.validate().is_ok());
}

#[test]
fn used_pieces_and_occupied_positions_are_rejected_with_action_context() {
    let state = State::initial(Player::P0)
        .apply(Action::GiveOnly(piece(3)))
        .unwrap()
        .apply(Action::PlaceAndGive {
            position: position(5),
            give_piece: piece(4),
        })
        .unwrap();

    let used_piece = Action::PlaceAndGive {
        position: position(6),
        give_piece: piece(3),
    };
    assert_eq!(
        state.apply(used_piece),
        Err(IllegalAction::NotLegal { action: used_piece })
    );

    let occupied = Action::PlaceAndGive {
        position: position(5),
        give_piece: piece(6),
    };
    assert_eq!(
        state.apply(occupied),
        Err(IllegalAction::NotLegal { action: occupied })
    );
}
