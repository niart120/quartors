use std::cell::Cell;
use std::rc::Rc;

use quartors_core::{Player, State};
use quartors_search::{
    BatchEvaluator, Evaluation, EvaluationError, Mcts, MctsConfig, SearchError, UniformEvaluator,
};

#[derive(Clone)]
struct CountingEvaluator {
    evaluated_states: Rc<Cell<usize>>,
}

impl BatchEvaluator for CountingEvaluator {
    fn evaluate_batch(
        &mut self,
        states: &[State],
        outputs: &mut [Evaluation],
    ) -> Result<(), EvaluationError> {
        if states.len() != outputs.len() {
            return Err(EvaluationError::OutputLengthMismatch {
                states: states.len(),
                outputs: outputs.len(),
            });
        }
        assert!(states.iter().all(|state| !state.is_terminal()));
        self.evaluated_states
            .set(self.evaluated_states.get() + states.len());
        outputs.fill(Evaluation::uniform());
        Ok(())
    }
}

fn action(raw: u8) -> quartors_core::Action {
    raw.try_into().expect("action ID in range")
}

fn play(state: State, actions: &[u8]) -> State {
    actions.iter().fold(state, |state, raw| {
        state.apply(action(*raw)).expect("scripted legal action")
    })
}

#[test]
fn search_runs_the_requested_simulations_and_never_visits_illegal_actions() {
    let state = play(State::initial(Player::P0), &[0, 0]);
    let config = MctsConfig::new(48, 1.5, None).expect("valid config");
    let mut mcts = Mcts::new(config, UniformEvaluator);

    let result = mcts.search(state, 42).expect("search succeeds");

    assert_eq!(result.simulations(), 48);
    assert_eq!(result.visit_counts().iter().sum::<u32>(), 48);
    assert!(result.node_count() >= 17);
    assert_eq!(result.visit_counts()[0], 0);
    assert!(result.visit_counts()[1..].iter().any(|count| *count > 0));
    assert!(result.root_value().is_finite());
    assert!((-1.0..=1.0).contains(&result.root_value()));
}

#[test]
fn terminal_root_is_rejected_before_evaluation() {
    let terminal = play(State::initial(Player::P0), &[0, 4, 1, 5, 2, 6, 3, 7]);
    let evaluated_states = Rc::new(Cell::new(0));
    let evaluator = CountingEvaluator {
        evaluated_states: Rc::clone(&evaluated_states),
    };
    let mut mcts = Mcts::new(MctsConfig::default(), evaluator);

    assert_eq!(mcts.search(terminal, 1), Err(SearchError::TerminalRoot));
    assert_eq!(evaluated_states.get(), 0);
}

#[test]
fn terminal_children_are_backed_up_without_evaluator_calls() {
    let state = play(State::initial(Player::P0), &[0, 0, 1, 1, 2, 2, 3]);
    let evaluated_states = Rc::new(Cell::new(0));
    let evaluator = CountingEvaluator {
        evaluated_states: Rc::clone(&evaluated_states),
    };
    let config = MctsConfig::new(96, 1.5, None).expect("valid config");
    let mut mcts = Mcts::new(config, evaluator);

    let result = mcts.search(state, 7).expect("search succeeds");

    assert!(result.visit_counts()[3] > 0);
    assert!(evaluated_states.get() < 97);
}

#[test]
fn an_immediate_winning_action_receives_the_most_visits() {
    let state = play(State::initial(Player::P0), &[0, 0, 1, 1, 2, 2, 3]);
    let config = MctsConfig::new(128, 1.25, None).expect("valid config");
    let mut mcts = Mcts::new(config, UniformEvaluator);

    let result = mcts.search(state, 11).expect("search succeeds");
    let winning_visits = result.visit_counts()[3];

    assert!(winning_visits > 0);
    assert!(
        result
            .visit_counts()
            .iter()
            .enumerate()
            .all(|(action, visits)| action == 3 || winning_visits > *visits)
    );
    assert!(result.root_value() > 0.0);
}

#[test]
fn a_forced_selection_loss_has_negative_root_value() {
    let pieces: [u8; 16] = [0, 6, 10, 9, 12, 2, 3, 13, 11, 4, 5, 14, 8, 15, 7, 1];
    let mut actions = Vec::new();
    for (position, piece) in pieces.iter().copied().enumerate().take(15) {
        actions.push(piece);
        actions.push(u8::try_from(position).expect("board position"));
    }
    let state = play(State::initial(Player::P0), &actions);
    assert_eq!(state.legal_actions().len(), 1);
    assert_eq!(state.legal_actions().iter().next(), Some(action(1)));

    let config = MctsConfig::new(8, 1.5, None).expect("valid config");
    let mut mcts = Mcts::new(config, UniformEvaluator);
    let result = mcts.search(state, 17).expect("search succeeds");

    assert_eq!(result.visit_counts()[1], 8);
    assert!(result.root_value() < 0.0);
}

#[test]
fn a_position_with_one_legal_action_always_visits_that_action() {
    let pieces = [0, 6, 10, 1, 12, 2, 3, 13, 11, 4, 5, 14, 8, 15, 7, 9];
    let mut actions = Vec::new();
    for (position, piece) in pieces.iter().copied().enumerate() {
        actions.push(piece);
        if position < 15 {
            actions.push(u8::try_from(position).expect("board position"));
        }
    }
    let state = play(State::initial(Player::P0), &actions);
    assert_eq!(state.legal_actions().len(), 1);

    let config = MctsConfig::new(12, 1.5, None).expect("valid config");
    let mut mcts = Mcts::new(config, UniformEvaluator);
    let result = mcts.search(state, 99).expect("search succeeds");

    assert_eq!(result.visit_counts()[15], 12);
    assert_eq!(result.visit_counts().iter().sum::<u32>(), 12);
}

#[test]
fn node_limit_is_a_typed_error_instead_of_a_partial_result() {
    let config = MctsConfig::new(1, 1.5, Some(2)).expect("valid config");
    let mut mcts = Mcts::new(config, UniformEvaluator);

    assert_eq!(
        mcts.search(State::initial(Player::P0), 5),
        Err(SearchError::NodeLimitExceeded {
            max_nodes: 2,
            required_nodes: 17,
        })
    );
}
