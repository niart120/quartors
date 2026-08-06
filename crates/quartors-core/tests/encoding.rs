use quartors_core::{
    Action, Outcome, Piece, Player, Position, STATE_ENCODING_SIZE, STATE_ENCODING_VERSION, State,
    TerminalState,
};

fn piece(id: u8) -> Piece {
    Piece::try_from(id).unwrap()
}

fn position(id: u8) -> Position {
    Position::try_from(id).unwrap()
}

fn observation_state() -> State {
    State::initial(Player::P0)
        .apply(Action::GiveOnly(piece(5)))
        .unwrap()
        .apply(Action::PlaceAndGive {
            position: position(6),
            give_piece: piece(10),
        })
        .unwrap()
}

fn terminal_state() -> State {
    State::initial(Player::P0)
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
        .unwrap()
        .apply(Action::PlaceOnly(position(3)))
        .unwrap()
}

#[test]
fn state_encoding_v2_round_trips_and_rejects_corruption() {
    assert_eq!(STATE_ENCODING_VERSION, 2);
    assert_eq!(STATE_ENCODING_SIZE, 24);
    let state = observation_state();
    let encoded = state.encode_v2();

    assert_eq!(State::decode_v2(&encoded).unwrap(), state);
    assert_eq!(encoded[16..18], state.remaining_mask().to_le_bytes());
    assert_eq!(encoded[18], 10);
    assert_eq!(encoded[19], Player::P0 as u8);
    assert_eq!(encoded[20], 0);
    assert_eq!(encoded[21], 2);
    assert_eq!(encoded[22], 0);
    assert_eq!(encoded[23], 0);

    assert!(State::decode_v2(&encoded[..23]).is_err());
    let mut invalid_piece = encoded;
    invalid_piece[0] = 16;
    assert!(State::decode_v2(&invalid_piece).is_err());
    let mut duplicate_piece = encoded;
    duplicate_piece[0] = 5;
    assert!(State::decode_v2(&duplicate_piece).is_err());
    for reserved in [20, 23] {
        let mut nonzero_reserved = encoded;
        nonzero_reserved[reserved] = 1;
        assert!(State::decode_v2(&nonzero_reserved).is_err());
    }
}

#[test]
fn terminal_state_encoding_is_canonical_and_observation_is_rejected() {
    let state = terminal_state();
    assert_eq!(state.outcome(), Some(Outcome::P0Win));
    let encoded = state.encode_v2();

    assert_eq!(encoded[18], u8::MAX);
    assert_eq!(encoded[19], u8::MAX);
    assert_eq!(encoded[20], 0);
    assert_eq!(encoded[22], 2);
    assert_eq!(State::decode_v2(&encoded).unwrap(), state);
    assert_eq!(
        state.observation_v2(&mut [0.0; quartors_core::OBSERVATION_SIZE]),
        Err(TerminalState)
    );
}

#[test]
fn render_is_a_four_row_human_readable_board_with_state_context() {
    let rendered = observation_state().render();
    let board_rows = rendered.lines().take(4).collect::<Vec<_>>();

    assert_eq!(board_rows.len(), 4);
    assert!(board_rows[1].contains("05"));
    assert!(rendered.contains("actor=P0"));
    assert!(rendered.contains("selected=10"));
    assert!(rendered.contains("ply=2"));
    assert!(!rendered.contains("phase="));
}
