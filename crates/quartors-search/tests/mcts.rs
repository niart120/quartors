use std::cell::Cell;
use std::rc::Rc;

use quartors_core::{Action, Piece, Player, Position, State};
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

fn terminal_state() -> State {
    state_before_winning_placement()
        .apply(Action::PlaceOnly(position(3)))
        .unwrap()
}

fn one_action_draw_state() -> State {
    let pieces = [0, 6, 10, 1, 12, 2, 3, 13, 11, 4, 5, 14, 8, 15, 7, 9];
    let mut state = State::initial(Player::P0)
        .apply(Action::GiveOnly(piece(pieces[0])))
        .unwrap();
    for position_id in 0..15 {
        state = state
            .apply(Action::PlaceAndGive {
                position: position(position_id),
                give_piece: piece(pieces[usize::from(position_id) + 1]),
            })
            .unwrap();
    }
    state
}

#[test]
fn search_runs_the_requested_simulations_and_never_visits_illegal_actions() {
    let state = State::initial(Player::P0)
        .apply(Action::GiveOnly(piece(0)))
        .unwrap()
        .apply(Action::PlaceAndGive {
            position: position(0),
            give_piece: piece(1),
        })
        .unwrap();
    let config = MctsConfig::new(48, 1.5, None).expect("valid config");
    let mut mcts = Mcts::new(config, UniformEvaluator);

    let result = mcts.search(state, 42).expect("search succeeds");

    assert_eq!(result.simulations(), 48);
    assert_eq!(result.visit_counts().iter().sum::<u32>(), 48);
    assert!(result.node_count() >= 211);
    let occupied = Action::PlaceAndGive {
        position: position(0),
        give_piece: piece(2),
    };
    assert_eq!(result.visit_counts()[occupied.index()], 0);
    assert_eq!(result.visit_counts()[quartors_core::ACTION_SIZE - 1], 0);
    assert!(result.root_value().is_finite());
    assert!((-1.0..=1.0).contains(&result.root_value()));
}

#[test]
fn terminal_root_is_rejected_before_evaluation() {
    let evaluated_states = Rc::new(Cell::new(0));
    let evaluator = CountingEvaluator {
        evaluated_states: Rc::clone(&evaluated_states),
    };
    let mut mcts = Mcts::new(MctsConfig::default(), evaluator);

    assert_eq!(
        mcts.search(terminal_state(), 1),
        Err(SearchError::TerminalRoot)
    );
    assert_eq!(evaluated_states.get(), 0);
}

#[test]
fn terminal_children_are_backed_up_without_evaluator_calls() {
    let state = state_before_winning_placement();
    let winning = Action::PlaceOnly(position(3));
    let evaluated_states = Rc::new(Cell::new(0));
    let evaluator = CountingEvaluator {
        evaluated_states: Rc::clone(&evaluated_states),
    };
    let config = MctsConfig::new(256, 1.5, None).expect("valid config");
    let mut mcts = Mcts::new(config, evaluator);

    let result = mcts.search(state, 7).expect("search succeeds");

    assert!(result.visit_counts()[winning.index()] > 0);
    assert!(evaluated_states.get() < 257);
}

#[test]
fn an_immediate_winning_action_receives_the_most_visits() {
    let state = state_before_winning_placement();
    let winning = Action::PlaceOnly(position(3));
    let config = MctsConfig::new(768, 1.25, None).expect("valid config");
    let mut mcts = Mcts::new(config, UniformEvaluator);

    let result = mcts.search(state, 11).expect("search succeeds");
    let winning_visits = result.visit_counts()[winning.index()];

    assert!(winning_visits > 0);
    assert!(
        result
            .visit_counts()
            .iter()
            .enumerate()
            .all(|(action, visits)| action == winning.index() || winning_visits > *visits)
    );
    assert!(result.root_value() > 0.0);
}

#[test]
fn a_position_with_one_legal_action_always_visits_that_action() {
    let state = one_action_draw_state();
    let only_action = Action::PlaceOnly(position(15));
    assert_eq!(state.legal_actions().len(), 1);
    assert_eq!(state.legal_actions().iter().next(), Some(only_action));

    let config = MctsConfig::new(12, 1.5, None).expect("valid config");
    let mut mcts = Mcts::new(config, UniformEvaluator);
    let result = mcts.search(state, 99).expect("search succeeds");

    assert_eq!(result.visit_counts()[only_action.index()], 12);
    assert_eq!(result.visit_counts().iter().sum::<u32>(), 12);
}

#[test]
fn maximum_branching_node_limit_is_a_typed_error_not_a_partial_result() {
    let state = State::initial(Player::P0)
        .apply(Action::GiveOnly(piece(0)))
        .unwrap();
    assert_eq!(state.legal_actions().len(), 240);
    let config = MctsConfig::new(1, 1.5, Some(2)).expect("valid config");
    let mut mcts = Mcts::new(config, UniformEvaluator);

    assert_eq!(
        mcts.search(state, 5),
        Err(SearchError::NodeLimitExceeded {
            max_nodes: 2,
            required_nodes: 241,
        })
    );
}
