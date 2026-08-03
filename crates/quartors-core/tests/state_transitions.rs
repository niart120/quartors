use quartors_core::{Action, IllegalAction, Phase, Piece, Player, State};

fn action(id: u8) -> Action {
    Action::try_from(id).unwrap()
}

#[test]
fn select_changes_actor_and_enters_place_without_mutating_the_source() {
    let initial = State::initial(Player::P0);
    let selected = initial.apply(action(3)).unwrap();

    assert_eq!(initial, State::initial(Player::P0));
    assert_eq!(selected.actor(), Some(Player::P1));
    assert_eq!(selected.phase(), Some(Phase::Place));
    assert_eq!(selected.selected_piece(), Some(Piece::try_from(3).unwrap()));
    assert_eq!(selected.remaining_mask(), !(1 << 3));
    assert_eq!(selected.legal_mask_bits(), u16::MAX);
    assert_eq!(selected.ply(), 1);
}

#[test]
fn place_keeps_actor_and_returns_to_select() {
    let placing = State::initial(Player::P0).apply(action(3)).unwrap();
    let placed = placing.apply(action(5)).unwrap();

    assert_eq!(placing.board(), [None; 16]);
    assert_eq!(placed.actor(), Some(Player::P1));
    assert_eq!(placed.phase(), Some(Phase::Select));
    assert_eq!(placed.selected_piece(), None);
    assert_eq!(placed.board()[5], Some(Piece::try_from(3).unwrap()));
    assert_eq!(placed.remaining_mask(), !(1 << 3));
    assert_eq!(placed.legal_mask_bits(), !(1 << 3));
    assert_eq!(placed.ply(), 2);
    assert_eq!(placed.placement_count(), 1);
}

#[test]
fn selected_pieces_and_occupied_positions_are_rejected_with_context() {
    let after_first_place = State::initial(Player::P0)
        .apply(action(3))
        .unwrap()
        .apply(action(5))
        .unwrap();

    assert_eq!(
        after_first_place.apply(action(3)),
        Err(IllegalAction::NotLegal {
            action: action(3),
            phase: Phase::Select,
        })
    );

    let second_place = after_first_place.apply(action(4)).unwrap();
    assert_eq!(
        second_place.apply(action(5)),
        Err(IllegalAction::NotLegal {
            action: action(5),
            phase: Phase::Place,
        })
    );
}
