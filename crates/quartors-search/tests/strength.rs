use quartors_core::{Action, MAX_PLIES, Outcome, Player, State};
use quartors_search::{Mcts, MctsConfig, RolloutEvaluator};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Agent {
    Mcts,
    Random,
}

fn random_action(state: State, rng: &mut ChaCha8Rng) -> Action {
    let legal = state.legal_actions();
    legal
        .into_iter()
        .nth(rng.random_range(0..legal.len()))
        .expect("a non-terminal state has a legal action")
}

#[test]
fn rollout_mcts_wins_more_fixed_seed_games_than_random() {
    let config = MctsConfig::new(96, 1.5, None).expect("valid search config");
    let evaluator = RolloutEvaluator::new(2, MAX_PLIES).expect("valid rollout config");
    let mut mcts = Mcts::new(config, evaluator);
    let mut mcts_wins = 0;
    let mut random_wins = 0;
    let mut draws = 0;

    for game_id in 0_u64..24 {
        let mcts_player = if game_id % 2 == 0 {
            Player::P0
        } else {
            Player::P1
        };
        let mut state = State::initial(Player::P0);
        let mut random_rng = ChaCha8Rng::seed_from_u64(0x1_0000 + game_id);
        while !state.is_terminal() {
            let actor = state.actor().expect("non-terminal actor");
            let agent = if actor == mcts_player {
                Agent::Mcts
            } else {
                Agent::Random
            };
            let action = match agent {
                Agent::Mcts => {
                    let search_seed = game_id * 1000 + u64::from(state.ply());
                    mcts.search(state, search_seed)
                        .expect("search succeeds")
                        .select_action(0.0, search_seed ^ 0x5eed)
                        .expect("search has visits")
                }
                Agent::Random => random_action(state, &mut random_rng),
            };
            state = state.apply(action).expect("agent selected a legal action");
        }

        match state.outcome().expect("terminal outcome") {
            Outcome::Draw => draws += 1,
            Outcome::P0Win if mcts_player == Player::P0 => mcts_wins += 1,
            Outcome::P1Win if mcts_player == Player::P1 => mcts_wins += 1,
            Outcome::P0Win | Outcome::P1Win => random_wins += 1,
        }
    }

    assert_eq!(mcts_wins + random_wins + draws, 24);
    eprintln!("fixed regression set: MCTS {mcts_wins}, Random {random_wins}, draws {draws}");
    assert!(
        mcts_wins > random_wins,
        "fixed regression set: MCTS {mcts_wins}, Random {random_wins}, draws {draws}"
    );
}
