use proptest::prelude::*;
use std::{hint::black_box, time::Duration};

use crate::{ACTION_SIZE, Action, Player, STATE_ENCODING_SIZE, State};

proptest! {
    #[test]
    fn legal_action_sequences_preserve_invariants_and_end_by_32_plies(
        choices in prop::array::uniform32(any::<u8>()),
    ) {
        let mut state = State::initial(Player::P0);
        for choice in choices {
            if state.is_terminal() {
                break;
            }
            let legal = state.legal_actions();
            let action = legal.iter().nth(usize::from(choice) % legal.len()).unwrap();
            let checked = state.apply(action).unwrap();
            let unchecked = state.apply_unchecked(action);
            prop_assert_eq!(checked, unchecked);
            state = checked;
            prop_assert!(state.validate().is_ok());

            let mut seen = [false; ACTION_SIZE];
            for piece in state.board().into_iter().flatten() {
                prop_assert!(!seen[usize::from(piece.id())]);
                seen[usize::from(piece.id())] = true;
            }
            let iterated_mask = state
                .legal_actions()
                .iter()
                .fold(0_u16, |mask, action| mask | (1_u16 << action.id()));
            prop_assert_eq!(iterated_mask, state.legal_mask_bits());
        }
        prop_assert!(state.is_terminal());
        prop_assert!(state.ply() <= 32);
    }

    #[test]
    fn arbitrary_bytes_and_safe_actions_do_not_panic(
        bytes in prop::collection::vec(any::<u8>(), 0..=2 * STATE_ENCODING_SIZE),
        actions in prop::collection::vec(any::<u8>(), 0..=64),
    ) {
        let _ = State::decode_v1(&bytes);
        let mut state = State::initial(Player::P1);
        for raw_action in actions {
            let Ok(action) = Action::try_from(raw_action) else {
                continue;
            };
            if let Ok(next) = state.apply(action) {
                state = next;
            }
        }
        prop_assert!(state.validate().is_ok());
    }
}

#[test]
fn state_fits_the_fixed_value_type_budget() {
    assert!(std::mem::size_of::<State>() <= 32);
}

#[test]
#[ignore = "run explicitly as the apply_unchecked Criterion baseline"]
fn criterion_baseline_for_apply_unchecked() {
    let state = State::initial(Player::P0);
    let action = Action::try_from(0).unwrap();
    let mut criterion = criterion::Criterion::default()
        .without_plots()
        .sample_size(10)
        .warm_up_time(Duration::from_millis(100))
        .measurement_time(Duration::from_millis(200));
    criterion.bench_function("state/apply_unchecked", |bencher| {
        bencher.iter(|| black_box(state).apply_unchecked(black_box(action)));
    });
    criterion.final_summary();
}
