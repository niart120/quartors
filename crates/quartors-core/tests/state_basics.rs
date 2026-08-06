use std::collections::HashSet;

use quartors_core::{
    ACTION_NONE_INDEX, ACTION_SIZE, Action, BOARD_CELLS, Piece, Player, Position, State,
};

fn assert_state_traits<T: Clone + Copy + Eq + std::hash::Hash + Send + Sync>() {}

#[test]
fn bounded_piece_and_position_values_accept_only_board_ids() {
    for id in 0_u8..BOARD_CELLS as u8 {
        assert_eq!(Piece::try_from(id).unwrap().id(), id);
        assert_eq!(Position::try_from(id).unwrap().id(), id);
    }

    assert!(Piece::try_from(16).is_err());
    assert!(Position::try_from(16).is_err());
}

#[test]
fn initial_state_uses_the_requested_first_selector() {
    assert_state_traits::<State>();

    for first_selector in [Player::P0, Player::P1] {
        let state = State::initial(first_selector);

        assert_eq!(state.actor(), Some(first_selector));
        assert_eq!(state.ply(), 0);
        assert_eq!(state.placement_count(), 0);
        assert_eq!(state.board(), [None; BOARD_CELLS]);
        assert_eq!(state.selected_piece(), None);
        assert_eq!(state.remaining_mask(), u16::MAX);
        assert_eq!(state.outcome(), None);
        assert!(!state.is_terminal());
        assert!(state.validate().is_ok());
    }
}

#[test]
fn initial_legal_actions_are_all_sixteen_give_only_values() {
    let legal = State::initial(Player::P0).legal_actions();

    assert_eq!(legal.len(), BOARD_CELLS);
    assert!(!legal.is_empty());
    assert_eq!(
        legal.into_iter().map(Action::index).collect::<Vec<_>>(),
        (0..16)
            .map(|piece| ACTION_NONE_INDEX * 17 + piece)
            .collect::<Vec<_>>()
    );

    let unique = legal.into_iter().collect::<HashSet<_>>();
    assert_eq!(unique.len(), BOARD_CELLS);
    for action in legal {
        assert!(legal.contains(action));
        assert!(matches!(action, Action::GiveOnly(_)));
    }
    assert!(!State::initial(Player::P0).action_mask()[ACTION_SIZE - 1]);
}
