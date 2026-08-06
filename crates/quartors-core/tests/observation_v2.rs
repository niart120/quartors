use quartors_core::{
    ACTION_ENCODING_VERSION, Action, OBSERVATION_PLANES, OBSERVATION_SIZE, OBSERVATION_VERSION,
    Piece, Player, Position, State,
};

fn piece(id: u8) -> Piece {
    Piece::try_from(id).unwrap()
}

fn position(id: u8) -> Position {
    Position::try_from(id).unwrap()
}

fn plane_range(plane: usize) -> std::ops::Range<usize> {
    plane * 16..(plane + 1) * 16
}

#[test]
fn initial_give_and_compound_states_have_the_normative_26_planes() {
    assert_eq!(OBSERVATION_VERSION, 2);
    assert_eq!(ACTION_ENCODING_VERSION, 2);
    assert_eq!(OBSERVATION_PLANES, 26);
    assert_eq!(OBSERVATION_SIZE, 416);

    let initial = State::initial(Player::P0);
    let initial_observation = initial.observation_v2_array().unwrap();
    assert_eq!(&initial_observation[plane_range(0)], &[0.0; 16]);
    for plane in 1..10 {
        assert_eq!(&initial_observation[plane_range(plane)], &[0.0; 16]);
    }
    for plane in 10..26 {
        assert_eq!(&initial_observation[plane_range(plane)], &[1.0; 16]);
    }

    let given = initial.apply(Action::GiveOnly(piece(5))).unwrap();
    let given_observation = given.observation_v2_array().unwrap();
    assert_eq!(&given_observation[plane_range(5)], &[1.0; 16]);
    assert_eq!(&given_observation[plane_range(6)], &[0.0; 16]);
    assert_eq!(&given_observation[plane_range(7)], &[1.0; 16]);
    assert_eq!(&given_observation[plane_range(8)], &[0.0; 16]);
    assert_eq!(&given_observation[plane_range(9)], &[1.0; 16]);
    assert_eq!(&given_observation[plane_range(15)], &[0.0; 16]);

    let compound = given
        .apply(Action::PlaceAndGive {
            position: position(6),
            give_piece: piece(10),
        })
        .unwrap();
    let observation = compound.observation_v2_array().unwrap();
    assert!(observation.iter().all(|value| matches!(value, 0.0 | 1.0)));
    assert_eq!(observation[6], 1.0);
    for attribute in 0..4 {
        assert_eq!(
            observation[(attribute + 1) * 16 + 6],
            f32::from(5_u8 >> attribute & 1)
        );
        assert_eq!(
            &observation[plane_range(attribute + 5)],
            &[f32::from(10_u8 >> attribute & 1); 16]
        );
    }
    assert_eq!(&observation[plane_range(9)], &[1.0; 16]);
    assert_eq!(&observation[plane_range(15)], &[0.0; 16]);
    assert_eq!(&observation[plane_range(20)], &[0.0; 16]);
    for id in 0..16 {
        if !matches!(id, 5 | 10) {
            assert_eq!(&observation[plane_range(10 + id)], &[1.0; 16]);
        }
    }
}
