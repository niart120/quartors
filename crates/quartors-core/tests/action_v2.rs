use quartors_core::{
    ACTION_AXIS_SIZE, ACTION_NONE_INDEX, ACTION_SHAPE, ACTION_SIZE, Action, IllegalAction, Outcome,
    Piece, Player, Position, State,
};

fn piece(id: u8) -> Piece {
    Piece::try_from(id).unwrap()
}

fn position(id: u8) -> Position {
    Position::try_from(id).unwrap()
}

#[test]
fn all_288_actions_round_trip_through_the_normative_matrix_index() {
    assert_eq!(ACTION_AXIS_SIZE, 17);
    assert_eq!(ACTION_NONE_INDEX, 16);
    assert_eq!(ACTION_SHAPE, [17, 17]);
    assert_eq!(ACTION_SIZE, 289);

    let mut valid = 0;
    for place in 0..ACTION_AXIS_SIZE {
        for give in 0..ACTION_AXIS_SIZE {
            let index = place * ACTION_AXIS_SIZE + give;
            if place == ACTION_NONE_INDEX && give == ACTION_NONE_INDEX {
                assert!(Action::from_index(index).is_err());
                continue;
            }

            let action = Action::from_index(index).unwrap();
            assert_eq!(action.index(), index);
            match action {
                Action::GiveOnly(actual_piece) => {
                    assert_eq!(place, ACTION_NONE_INDEX);
                    assert_eq!(usize::from(actual_piece.id()), give);
                }
                Action::PlaceOnly(actual_position) => {
                    assert_eq!(usize::from(actual_position.id()), place);
                    assert_eq!(give, ACTION_NONE_INDEX);
                }
                Action::PlaceAndGive {
                    position: actual_position,
                    give_piece,
                } => {
                    assert_eq!(usize::from(actual_position.id()), place);
                    assert_eq!(usize::from(give_piece.id()), give);
                }
            }
            valid += 1;
        }
    }
    assert_eq!(valid, 288);
    assert!(Action::from_index(ACTION_SIZE).is_err());
}

#[test]
fn initial_and_maximum_branching_states_use_only_the_valid_variants() {
    let initial = State::initial(Player::P0);
    let initial_legal = initial.legal_actions();
    assert_eq!(initial_legal.len(), 16);
    assert!(
        initial_legal
            .into_iter()
            .all(|action| matches!(action, Action::GiveOnly(_)))
    );
    assert!(!initial.action_mask()[ACTION_SIZE - 1]);

    let placing = initial.apply(Action::GiveOnly(piece(0))).unwrap();
    let legal = placing.legal_actions();
    assert_eq!(legal.len(), 240);
    assert!(
        legal
            .into_iter()
            .all(|action| matches!(action, Action::PlaceAndGive { .. }))
    );
    assert!(!placing.action_mask()[ACTION_SIZE - 1]);
}

#[test]
fn terminal_positions_have_one_place_only_action_without_give_aliases() {
    let state = State::initial(Player::P0)
        .apply(Action::GiveOnly(piece(0)))
        .unwrap()
        .apply(Action::PlaceAndGive {
            position: position(0),
            give_piece: piece(3),
        })
        .unwrap()
        .apply(Action::PlaceAndGive {
            position: position(1),
            give_piece: piece(5),
        })
        .unwrap()
        .apply(Action::PlaceAndGive {
            position: position(2),
            give_piece: piece(6),
        })
        .unwrap();

    let winning = Action::PlaceOnly(position(3));
    assert!(state.legal_actions().contains(winning));
    for give_piece in state.remaining_mask().trailing_zeros()..16 {
        let give_piece = piece(give_piece as u8);
        assert!(!state.legal_actions().contains(Action::PlaceAndGive {
            position: position(3),
            give_piece,
        }));
    }
    assert!(
        !state
            .legal_actions()
            .contains(Action::PlaceOnly(position(4)))
    );

    let terminal = state.apply(winning).unwrap();
    assert_eq!(terminal.outcome(), Some(Outcome::P0Win));
    assert_eq!(terminal.ply(), 5);
    assert_eq!(terminal.placement_count(), 4);
    assert!(terminal.legal_actions().is_empty());
    assert_eq!(
        terminal.apply(Action::GiveOnly(piece(1))),
        Err(IllegalAction::Terminal {
            action: Action::GiveOnly(piece(1)),
        })
    );
}

#[test]
fn action_variants_are_rejected_outside_their_state_transition() {
    let initial = State::initial(Player::P0);
    let place = Action::PlaceAndGive {
        position: position(0),
        give_piece: piece(1),
    };
    assert_eq!(
        initial.apply(place),
        Err(IllegalAction::NotLegal { action: place })
    );

    let placing = initial.apply(Action::GiveOnly(piece(0))).unwrap();
    assert_eq!(
        placing.apply(Action::GiveOnly(piece(1))),
        Err(IllegalAction::NotLegal {
            action: Action::GiveOnly(piece(1)),
        })
    );
    assert_eq!(
        placing.apply(Action::PlaceOnly(position(0))),
        Err(IllegalAction::NotLegal {
            action: Action::PlaceOnly(position(0)),
        })
    );
}
