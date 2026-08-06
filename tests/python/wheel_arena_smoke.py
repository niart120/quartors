import numpy as np

import quartors


def main() -> None:
    mcts = quartors.MctsConfig(simulations=2)
    session = quartors.ArenaSession(
        quartors.ArenaConfig(games=2, concurrent_games=2, paired_roles=True, seed=5),
        quartors.AgentSpec.external_mcts(0, mcts),
        quartors.AgentSpec.external_mcts(1, mcts),
    )
    while not session.is_finished:
        batch = session.next_inference_batch(8)
        if batch is None:
            continue
        session.submit_inference(
            batch.id,
            np.zeros((len(batch), *quartors.ACTION_SHAPE), dtype=np.float32),
            np.zeros((len(batch),), dtype=np.float32),
        )
    result = session.finish()
    assert result.games == 2
    assert result.agent_a_wins + result.agent_b_wins + result.draws == 2


if __name__ == "__main__":
    main()
