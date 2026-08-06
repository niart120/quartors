use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use quartors_core::{Action, Piece, Player, Position, State};

fn piece(id: u8) -> Piece {
    Piece::try_from(id).unwrap()
}

fn position(id: u8) -> Position {
    Position::try_from(id).unwrap()
}

fn state_before_winning_placement() -> State {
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
}

fn benchmark_core(criterion: &mut Criterion) {
    assert!(std::mem::size_of::<State>() <= 32);
    let initial = State::initial(Player::P0);
    criterion.bench_function("state/legal_actions_initial", |bencher| {
        bencher.iter(|| black_box(initial).legal_actions().iter().count());
    });
    let maximum_branching = initial.apply(Action::GiveOnly(piece(0))).unwrap();
    criterion.bench_function("state/legal_actions_maximum_branching", |bencher| {
        bencher.iter(|| black_box(maximum_branching).legal_actions().iter().count());
    });
    criterion.bench_function("state/apply_legal", |bencher| {
        bencher.iter(|| {
            black_box(initial)
                .apply(black_box(Action::GiveOnly(piece(0))))
                .unwrap()
        });
    });

    let winning = state_before_winning_placement();
    criterion.bench_function("state/winning_placement", |bencher| {
        bencher.iter(|| {
            black_box(winning)
                .apply(black_box(Action::PlaceOnly(position(3))))
                .unwrap()
        });
    });
    criterion.bench_function("state/observation_v2", |bencher| {
        let mut observation = [0.0; quartors_core::OBSERVATION_SIZE];
        bencher.iter(|| {
            black_box(winning)
                .observation_v2(black_box(&mut observation))
                .unwrap();
        });
    });
}

criterion_group!(benches, benchmark_core);
criterion_main!(benches);
