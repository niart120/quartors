use quartors_core::{
    ACTION_ENCODING_VERSION, Action, BoardSymmetry, OBSERVATION_SIZE, OBSERVATION_VERSION, Outcome,
    Phase, Player, STATE_ENCODING_SIZE, STATE_ENCODING_VERSION, State, TerminalState,
    encode_observation_v1,
};

fn action(id: u8) -> Action {
    Action::try_from(id).unwrap()
}

fn observation_index(channel: usize, position: usize) -> usize {
    channel * 16 + position
}

fn observation(state: &State) -> [f32; OBSERVATION_SIZE] {
    let mut output = [f32::NAN; OBSERVATION_SIZE];
    state.observation_v1(&mut output).unwrap();
    output
}

fn observation_state() -> State {
    State::initial(Player::P0)
        .apply(action(5))
        .unwrap()
        .apply(action(6))
        .unwrap()
        .apply(action(10))
        .unwrap()
}

#[test]
fn observation_v1_has_the_normative_channels_and_action_mask() {
    assert_eq!(OBSERVATION_VERSION, 1);
    assert_eq!(ACTION_ENCODING_VERSION, 1);
    assert_eq!(OBSERVATION_SIZE, 160);

    let state = observation_state();
    let mut observation = [f32::NAN; OBSERVATION_SIZE];
    encode_observation_v1(&state, &mut observation).unwrap();

    assert!(observation.iter().all(|value| matches!(value, 0.0 | 1.0)));
    for position in 0..16 {
        assert_eq!(
            observation[observation_index(0, position)],
            f32::from(position == 6)
        );
        assert_eq!(
            observation[observation_index(1, position)],
            f32::from(position == 6)
        );
        assert_eq!(observation[observation_index(2, position)], 0.0);
        assert_eq!(
            observation[observation_index(3, position)],
            f32::from(position == 6)
        );
        assert_eq!(observation[observation_index(4, position)], 0.0);
        assert_eq!(observation[observation_index(5, position)], 0.0);
        assert_eq!(observation[observation_index(6, position)], 1.0);
        assert_eq!(observation[observation_index(7, position)], 0.0);
        assert_eq!(observation[observation_index(8, position)], 1.0);
        assert_eq!(observation[observation_index(9, position)], 1.0);
    }

    let mask = state.action_mask();
    assert_eq!(mask.iter().filter(|&&legal| legal).count(), 15);
    assert!(!mask[6]);
}

#[test]
fn select_observation_has_no_selected_piece_or_place_planes() {
    let state = State::initial(Player::P0);
    let observation = observation(&state);
    assert_eq!(observation, [0.0; OBSERVATION_SIZE]);
}

#[test]
fn transformed_observation_moves_board_planes_only() {
    let state = observation_state();
    let original = observation(&state);
    let transformed = observation(&state.transform(BoardSymmetry::Rotate90));
    let mapped_position = 10;

    for channel in 0..5 {
        assert_eq!(
            transformed[observation_index(channel, mapped_position)],
            original[observation_index(channel, 6)]
        );
    }
    for channel in 5..10 {
        assert_eq!(
            &transformed[observation_index(channel, 0)..observation_index(channel + 1, 0)],
            &original[observation_index(channel, 0)..observation_index(channel + 1, 0)]
        );
    }
}

#[test]
fn state_encoding_v1_round_trips_and_rejects_corruption() {
    assert_eq!(STATE_ENCODING_VERSION, 1);
    assert_eq!(STATE_ENCODING_SIZE, 24);
    let state = observation_state();
    let encoded = state.encode_v1();

    assert_eq!(State::decode_v1(&encoded).unwrap(), state);
    assert_eq!(encoded[16..18], state.remaining_mask().to_le_bytes());
    assert_eq!(encoded[18], 10);
    assert_eq!(encoded[19], Player::P0 as u8);
    assert_eq!(encoded[20], Phase::Place as u8);
    assert_eq!(encoded[21], 3);
    assert_eq!(encoded[22], 0);
    assert_eq!(encoded[23], 0);

    assert!(State::decode_v1(&encoded[..23]).is_err());
    let mut invalid_piece = encoded;
    invalid_piece[0] = 16;
    assert!(State::decode_v1(&invalid_piece).is_err());
    let mut duplicate_piece = encoded;
    duplicate_piece[0] = 5;
    assert!(State::decode_v1(&duplicate_piece).is_err());
    let mut nonzero_reserved = encoded;
    nonzero_reserved[23] = 1;
    assert!(State::decode_v1(&nonzero_reserved).is_err());
}

#[test]
fn terminal_state_encoding_is_canonical_and_observation_is_rejected() {
    let state = [0_u8, 3, 5, 6].into_iter().zip([0_u8, 1, 2, 3]).fold(
        State::initial(Player::P0),
        |state, (piece, position)| {
            state
                .apply(action(piece))
                .unwrap()
                .apply(action(position))
                .unwrap()
        },
    );
    assert_eq!(state.outcome(), Some(Outcome::P0Win));
    let encoded = state.encode_v1();

    assert_eq!(encoded[19], u8::MAX);
    assert_eq!(encoded[20], u8::MAX);
    assert_eq!(encoded[22], 2);
    assert_eq!(State::decode_v1(&encoded).unwrap(), state);
    assert_eq!(
        state.observation_v1(&mut [0.0; OBSERVATION_SIZE]),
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
    assert!(rendered.contains("phase=Place"));
    assert!(rendered.contains("selected=10"));
}
