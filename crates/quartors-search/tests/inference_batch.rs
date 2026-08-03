use quartors_core::{Player, State};
use quartors_search::{InferenceBatch, InferenceBatchError};

#[test]
fn shared_inference_batch_preserves_paired_rows_and_rejects_terminal_states() {
    let state = State::initial(Player::P0);
    let batch = InferenceBatch::from_rows(7, [(state, 0), (state, 255)]).unwrap();

    assert_eq!(batch.id(), 7);
    assert_eq!(batch.states(), &[state, state]);
    assert_eq!(batch.model_slots(), &[0, 255]);

    let mut terminal = state;
    while terminal.outcome().is_none() {
        let action = terminal.legal_actions().into_iter().next().unwrap();
        terminal = terminal.apply(action).unwrap();
    }
    assert_eq!(
        InferenceBatch::from_rows(8, [(state, 0), (terminal, 1)]),
        Err(InferenceBatchError::TerminalState { state_index: 1 })
    );
}
