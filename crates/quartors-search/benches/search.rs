use criterion::{Criterion, criterion_group, criterion_main};
use quartors_core::{Player, State};
use quartors_search::{
    BatchEvaluator, Evaluation, Mcts, MctsConfig, RolloutEvaluator, UniformEvaluator,
};

fn selected_state() -> State {
    State::initial(Player::P0)
        .apply(0_u8.try_into().expect("action"))
        .expect("select")
}

fn one_action_state() -> State {
    let pieces: [u8; 16] = [0, 6, 10, 1, 12, 2, 3, 13, 11, 4, 5, 14, 8, 15, 7, 9];
    let mut state = State::initial(Player::P0);
    for (position, piece) in pieces.iter().copied().enumerate() {
        state = state
            .apply(piece.try_into().expect("piece action"))
            .expect("select");
        if position < 15 {
            state = state
                .apply(
                    u8::try_from(position)
                        .expect("position")
                        .try_into()
                        .expect("action"),
                )
                .expect("place");
        }
    }
    state
}

fn search_benchmarks(criterion: &mut Criterion) {
    criterion.bench_function("mcts_uniform_100_simulations_node_arena", |bencher| {
        let mut next_seed = 0;
        bencher.iter(|| {
            let mut mcts = Mcts::new(
                MctsConfig::new(100, 1.5, None).expect("config"),
                UniformEvaluator,
            );
            next_seed += 1;
            mcts.search(State::initial(Player::P0), next_seed)
                .expect("search")
        });
    });

    let mut scaling = criterion.benchmark_group("simulation_scaling");
    for simulations in [16, 64, 256] {
        let mut diagnostic_mcts = Mcts::new(
            MctsConfig::new(simulations, 1.5, None).expect("config"),
            UniformEvaluator,
        );
        let diagnostic_nodes = diagnostic_mcts
            .search(State::initial(Player::P0), 0)
            .expect("diagnostic search")
            .node_count();
        let benchmark_id = format!("{simulations}_simulations_{diagnostic_nodes}_nodes");
        scaling.bench_function(benchmark_id, |bencher| {
            let mut next_seed = 0;
            bencher.iter(|| {
                let mut mcts = Mcts::new(
                    MctsConfig::new(simulations, 1.5, None).expect("config"),
                    UniformEvaluator,
                );
                next_seed += 1;
                let result = mcts
                    .search(State::initial(Player::P0), next_seed)
                    .expect("search");
                std::hint::black_box((result.simulations(), result.node_count()))
            });
        });
    }
    scaling.finish();

    let mut branching = criterion.benchmark_group("branching_factor");
    for (name, state) in [
        ("sixteen", State::initial(Player::P0)),
        ("fifteen", selected_state()),
        ("one", one_action_state()),
    ] {
        branching.bench_function(name, |bencher| {
            let mut next_seed = 0;
            bencher.iter(|| {
                let mut mcts = Mcts::new(
                    MctsConfig::new(64, 1.5, None).expect("config"),
                    UniformEvaluator,
                );
                next_seed += 1;
                mcts.search(state, next_seed).expect("search")
            });
        });
    }
    branching.finish();

    criterion.bench_function("rollout_evaluator_32_leaf_rollouts", |bencher| {
        let state = State::initial(Player::P0);
        let mut evaluator = RolloutEvaluator::new(32, 32).expect("rollout config");
        let mut output = [Evaluation::uniform()];
        let mut next_seed = 0;
        bencher.iter(|| {
            next_seed += 1;
            evaluator.reseed(next_seed);
            evaluator
                .evaluate_batch(&[state], &mut output)
                .expect("rollout evaluation");
            output[0]
        });
    });
}

criterion_group!(benches, search_benchmarks);
criterion_main!(benches);
