use quartors_core::{ACTION_SIZE, Player, State};
use quartors_search::{
    Evaluation, EvaluationError, Mcts, MctsConfig, SearchAdvance, SearchMachine,
    SearchMachineError, UniformEvaluator,
};

fn run_uniform_machine(seed: u64) -> quartors_search::SearchResult {
    let config = MctsConfig::new(48, 1.5, None).expect("valid config");
    let mut machine =
        SearchMachine::new(State::initial(Player::P0), config, seed).expect("valid root");
    let mut previous_request_id = 0;
    loop {
        match machine.advance().expect("valid state transition") {
            SearchAdvance::EvaluationRequired(request) => {
                assert!(!request.state().is_terminal());
                assert!(request.request_id() > previous_request_id);
                previous_request_id = request.request_id();
                machine
                    .submit_evaluations(request.request_id(), &[Evaluation::uniform()])
                    .expect("valid evaluation");
            }
            SearchAdvance::Complete(result) => return *result,
        }
    }
}

#[test]
fn dummy_external_evaluator_loop_completes_deterministically() {
    let first = run_uniform_machine(42);
    let second = run_uniform_machine(42);

    assert_eq!(first, second);
    assert_eq!(first.simulations(), 48);
    assert_eq!(first.visit_counts().iter().sum::<u32>(), 48);

    let mut built_in = Mcts::new(
        MctsConfig::new(48, 1.5, None).expect("valid config"),
        UniformEvaluator,
    );
    assert_eq!(
        first,
        built_in
            .search(State::initial(Player::P0), 42)
            .expect("built-in uniform search")
    );
}

#[test]
fn submission_without_an_outstanding_request_is_unknown() {
    let config = MctsConfig::new(2, 1.5, None).expect("valid config");
    let mut machine =
        SearchMachine::new(State::initial(Player::P0), config, 9).expect("valid root");

    assert_eq!(
        machine.submit_evaluations(99, &[Evaluation::uniform()]),
        Err(SearchMachineError::UnknownRequest { request_id: 99 })
    );
}

#[test]
fn advance_rejects_an_outstanding_request_until_it_is_submitted() {
    let config = MctsConfig::new(2, 1.5, None).expect("valid config");
    let mut machine =
        SearchMachine::new(State::initial(Player::P0), config, 1).expect("valid root");
    let request = match machine.advance().expect("first request") {
        SearchAdvance::EvaluationRequired(request) => request,
        SearchAdvance::Complete(_) => panic!("search cannot complete without root evaluation"),
    };

    assert_eq!(
        machine.advance(),
        Err(SearchMachineError::RequestPending {
            request_id: request.request_id(),
        })
    );
}

#[test]
fn request_id_and_count_errors_do_not_consume_the_request() {
    let config = MctsConfig::new(2, 1.5, None).expect("valid config");
    let mut machine =
        SearchMachine::new(State::initial(Player::P0), config, 2).expect("valid root");
    let request = match machine.advance().expect("first request") {
        SearchAdvance::EvaluationRequired(request) => request,
        SearchAdvance::Complete(_) => panic!("search cannot complete without root evaluation"),
    };

    assert_eq!(
        machine.submit_evaluations(request.request_id() + 1, &[Evaluation::uniform()]),
        Err(SearchMachineError::RequestIdMismatch {
            expected: request.request_id(),
            received: request.request_id() + 1,
        })
    );
    assert_eq!(
        machine.submit_evaluations(request.request_id(), &[]),
        Err(SearchMachineError::EvaluationCountMismatch {
            expected: 1,
            received: 0,
        })
    );
    machine
        .submit_evaluations(request.request_id(), &[Evaluation::uniform()])
        .expect("request remains active");
    assert_eq!(
        machine.submit_evaluations(request.request_id(), &[Evaluation::uniform()]),
        Err(SearchMachineError::RequestAlreadySubmitted {
            request_id: request.request_id(),
        })
    );
}

#[test]
fn invalid_evaluation_does_not_advance_the_machine() {
    let config = MctsConfig::new(2, 1.5, None).expect("valid config");
    let mut machine =
        SearchMachine::new(State::initial(Player::P0), config, 3).expect("valid root");
    let request = match machine.advance().expect("first request") {
        SearchAdvance::EvaluationRequired(request) => request,
        SearchAdvance::Complete(_) => panic!("search cannot complete without root evaluation"),
    };
    let mut invalid = Evaluation::uniform();
    let invalid_action = request.state().legal_actions().into_iter().next().unwrap();
    invalid.policy_logits[invalid_action.index()] = f32::NAN;

    assert_eq!(
        machine.submit_evaluations(request.request_id(), &[invalid]),
        Err(SearchMachineError::InvalidEvaluation(
            EvaluationError::NonFinitePolicyLogit {
                state_index: 0,
                action: invalid_action.index(),
            }
        ))
    );
    let invalid_value = Evaluation {
        policy_logits: [0.0; ACTION_SIZE],
        value_for_actor: f32::INFINITY,
    };
    assert_eq!(
        machine.submit_evaluations(request.request_id(), &[invalid_value]),
        Err(SearchMachineError::InvalidEvaluation(
            EvaluationError::NonFiniteValue { state_index: 0 }
        ))
    );
    let out_of_range = Evaluation {
        policy_logits: [0.0; ACTION_SIZE],
        value_for_actor: 1.01,
    };
    assert_eq!(
        machine.submit_evaluations(request.request_id(), &[out_of_range]),
        Err(SearchMachineError::InvalidEvaluation(
            EvaluationError::ValueOutOfRange { state_index: 0 }
        ))
    );
    assert_eq!(
        machine.advance(),
        Err(SearchMachineError::RequestPending {
            request_id: request.request_id(),
        })
    );
    machine
        .submit_evaluations(request.request_id(), &[Evaluation::uniform()])
        .expect("corrected evaluation is accepted");
}

#[test]
fn terminal_root_is_rejected_without_a_request() {
    let mut terminal = State::initial(Player::P0);
    while !terminal.is_terminal() {
        let action = terminal
            .legal_actions()
            .into_iter()
            .next()
            .expect("non-terminal state has an action");
        terminal = terminal.apply(action).expect("legal action");
    }
    assert!(matches!(
        SearchMachine::new(terminal, MctsConfig::default(), 4),
        Err(SearchMachineError::TerminalRoot)
    ));
}
