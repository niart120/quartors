#![no_main]

use libfuzzer_sys::fuzz_target;
use quartors_core::{Action, Player, State};

fuzz_target!(|actions: &[u8]| {
    let mut state = State::initial(Player::P0);
    for &raw_action in actions {
        let Ok(action) = Action::try_from(raw_action) else {
            continue;
        };
        if let Ok(next) = state.apply(action) {
            state = next;
        }
    }
    let _ = state.validate();
});
