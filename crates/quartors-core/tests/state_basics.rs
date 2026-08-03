use std::collections::HashSet;

use quartors_core::{ACTION_SIZE, Action, LegalActions, Phase, Piece, Player, Position, State};

fn assert_state_traits<T: Clone + Copy + Eq + std::hash::Hash + Send + Sync>() {}

#[test]
fn bounded_values_accept_only_action_space_ids() {
    for id in 0_u8..ACTION_SIZE as u8 {
        assert_eq!(Piece::try_from(id).unwrap().id(), id);
        assert_eq!(Position::try_from(id).unwrap().id(), id);
        assert_eq!(Action::try_from(id).unwrap().id(), id);
    }

    assert!(Piece::try_from(16).is_err());
    assert!(Position::try_from(16).is_err());
    assert!(Action::try_from(16).is_err());
}

#[test]
fn initial_state_uses_the_requested_first_selector() {
    assert_state_traits::<State>();

    for first_selector in [Player::P0, Player::P1] {
        let state = State::initial(first_selector);

        assert_eq!(state.actor(), Some(first_selector));
        assert_eq!(state.phase(), Some(Phase::Select));
        assert_eq!(state.ply(), 0);
        assert_eq!(state.placement_count(), 0);
        assert_eq!(state.board(), [None; ACTION_SIZE]);
        assert_eq!(state.selected_piece(), None);
        assert_eq!(state.remaining_mask(), u16::MAX);
        assert_eq!(state.outcome(), None);
        assert!(!state.is_terminal());
    }
}

#[test]
fn initial_legal_actions_are_all_sixteen_piece_ids_without_allocation_contract() {
    let legal = State::initial(Player::P0).legal_actions();

    assert_eq!(legal, LegalActions::from_mask(u16::MAX));
    assert_eq!(legal.mask(), u16::MAX);
    assert_eq!(legal.len(), ACTION_SIZE);
    assert!(!legal.is_empty());
    assert_eq!(
        legal.into_iter().map(Action::id).collect::<Vec<_>>(),
        (0..16).collect::<Vec<_>>()
    );

    let unique = legal.into_iter().collect::<HashSet<_>>();
    assert_eq!(unique.len(), ACTION_SIZE);
    for action in legal {
        assert!(legal.contains(action));
    }
}
