#![no_main]

use libfuzzer_sys::fuzz_target;
use quartors_core::State;

fuzz_target!(|bytes: &[u8]| {
    let _ = State::decode_v2(bytes);
});
