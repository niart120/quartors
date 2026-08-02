use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use quartors_core::{Action, Player, State};

fn action(id: u8) -> Action {
    Action::try_from(id).unwrap()
}

fn state_before_winning_placement() -> State {
    [0_u8, 3, 5]
        .into_iter()
        .zip([0_u8, 1, 2])
        .fold(State::initial(Player::P0), |state, (piece, position)| {
            state
                .apply(action(piece))
                .unwrap()
                .apply(action(position))
                .unwrap()
        })
        .apply(action(6))
        .unwrap()
}

fn benchmark_core(criterion: &mut Criterion) {
    assert!(std::mem::size_of::<State>() <= 32);
    let initial = State::initial(Player::P0);
    criterion.bench_function("state/legal_actions", |bencher| {
        bencher.iter(|| black_box(initial).legal_actions().iter().count());
    });
    criterion.bench_function("state/apply_legal", |bencher| {
        bencher.iter(|| black_box(initial).apply(black_box(action(0))).unwrap());
    });

    let winning = state_before_winning_placement();
    criterion.bench_function("state/winning_placement", |bencher| {
        bencher.iter(|| black_box(winning).apply(black_box(action(3))).unwrap());
    });
    criterion.bench_function("state/observation_v1", |bencher| {
        let mut observation = [0.0; quartors_core::OBSERVATION_SIZE];
        bencher.iter(|| {
            black_box(winning)
                .observation_v1(black_box(&mut observation))
                .unwrap();
        });
    });
}

criterion_group!(benches, benchmark_core);
criterion_main!(benches);
