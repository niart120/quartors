#![no_main]

use libfuzzer_sys::fuzz_target;
use quartors_core::{Action, Player, State};

fuzz_target!(|actions: &[u8]| {
    let mut state = State::initial(Player::P0);
    for raw_action in actions.chunks(2) {
        let index = match raw_action {
            [low, high] => usize::from(u16::from_le_bytes([*low, *high])),
            [low] => usize::from(*low),
            _ => unreachable!(),
        };
        let Ok(action) = Action::from_index(index) else {
            continue;
        };
        if let Ok(next) = state.apply(action) {
            state = next;
        }
    }
    let _ = state.validate();
});
