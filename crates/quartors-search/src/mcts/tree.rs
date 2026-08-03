//! Cohesive tree expansion, selection, and backup operations.

use quartors_core::{ACTION_SIZE, MAX_PLIES, Player, State};
use rand::Rng;
use rand_chacha::ChaCha8Rng;

use crate::{
    BatchEvaluator, Evaluation, MctsConfig, SearchResult, masked_softmax, mcts::SearchError,
};

use super::node::Node;

pub(crate) fn evaluate_one<E: BatchEvaluator>(
    evaluator: &mut E,
    state: State,
) -> Result<Evaluation, SearchError> {
    let mut output = [Evaluation::uniform()];
    evaluator.evaluate_batch(&[state], &mut output)?;
    output[0].validate_for(&state, 0)?;
    Ok(output[0])
}

pub(crate) fn expand_node(
    arena: &mut Vec<Node>,
    node_index: usize,
    evaluation: &Evaluation,
    max_nodes: Option<usize>,
) -> Result<(), SearchError> {
    let state = arena[node_index].state;
    let legal_actions = state.legal_actions();
    let probabilities = masked_softmax(&evaluation.policy_logits, legal_actions)?;
    expand_node_with_priors(arena, node_index, &probabilities, max_nodes)
}

pub(crate) fn expand_node_with_priors(
    arena: &mut Vec<Node>,
    node_index: usize,
    probabilities: &[f32; ACTION_SIZE],
    max_nodes: Option<usize>,
) -> Result<(), SearchError> {
    let state = arena[node_index].state;
    let parent_perspective = arena[node_index].perspective;
    let legal_actions = state.legal_actions();
    let required_nodes = arena.len() + legal_actions.len();
    if let Some(max_nodes) = max_nodes {
        if required_nodes > max_nodes {
            return Err(SearchError::NodeLimitExceeded {
                max_nodes,
                required_nodes,
            });
        }
    }

    let first_child = arena.len();
    for action in legal_actions {
        let child_state = state
            .apply(action)
            .map_err(|_| SearchError::TreeInvariant)?;
        let child_perspective = child_state.actor().unwrap_or(parent_perspective);
        arena.push(Node::new(
            child_state,
            child_perspective,
            Some(action),
            probabilities[usize::from(action.id())],
        ));
    }
    let node = &mut arena[node_index];
    node.first_child = first_child;
    node.child_count = u8::try_from(legal_actions.len()).map_err(|_| SearchError::TreeInvariant)?;
    node.expanded = true;
    Ok(())
}

pub(crate) fn run_simulation<E: BatchEvaluator>(
    arena: &mut Vec<Node>,
    evaluator: &mut E,
    config: MctsConfig,
    rng: &mut ChaCha8Rng,
) -> Result<(), SearchError> {
    let mut path = [0; MAX_PLIES as usize + 1];
    let mut path_len = 1;
    let mut node_index = 0;
    let (leaf_value, leaf_perspective) = loop {
        let child_index = select_child(arena, node_index, config.c_puct(), rng)?;
        if path_len == path.len() {
            return Err(SearchError::TreeInvariant);
        }
        path[path_len] = child_index;
        path_len += 1;
        let child = &arena[child_index];
        if let Some(outcome) = child.state.outcome() {
            break (outcome.value_for(child.perspective), child.perspective);
        }
        if !child.expanded {
            let state = child.state;
            let perspective = child.perspective;
            let evaluation = evaluate_one(evaluator, state)?;
            expand_node(arena, child_index, &evaluation, config.max_nodes())?;
            break (evaluation.value_for_actor, perspective);
        }
        node_index = child_index;
    };
    backup(arena, &path[..path_len], leaf_value, leaf_perspective);
    Ok(())
}

pub(crate) fn select_child(
    arena: &[Node],
    parent_index: usize,
    c_puct: f32,
    rng: &mut ChaCha8Rng,
) -> Result<usize, SearchError> {
    let parent = &arena[parent_index];
    if parent.child_count == 0 {
        return Err(SearchError::TreeInvariant);
    }
    let exploration_scale = (parent.visit_count as f32).sqrt();
    let mut best_score = f32::NEG_INFINITY;
    let mut best_children = [0_usize; ACTION_SIZE];
    let mut best_count = 0;
    let children = &arena[parent.first_child..parent.first_child + usize::from(parent.child_count)];
    for (offset, child) in children.iter().enumerate() {
        let child_index = parent.first_child + offset;
        let value_for_parent =
            value_for_perspective(child.mean_value(), child.perspective, parent.perspective);
        let score = value_for_parent
            + c_puct * child.prior * exploration_scale / (1.0 + child.visit_count as f32);
        match score.total_cmp(&best_score) {
            std::cmp::Ordering::Greater => {
                best_score = score;
                best_children[0] = child_index;
                best_count = 1;
            }
            std::cmp::Ordering::Equal => {
                best_children[best_count] = child_index;
                best_count += 1;
            }
            std::cmp::Ordering::Less => {}
        }
    }
    let selected = rng.random_range(0..best_count);
    Ok(best_children[selected])
}

pub(crate) fn backup(
    arena: &mut [Node],
    path: &[usize],
    leaf_value: f32,
    leaf_perspective: Player,
) {
    let mut value = leaf_value;
    let mut perspective = leaf_perspective;
    for node_index in path.iter().rev().copied() {
        let node = &mut arena[node_index];
        value = value_for_perspective(value, perspective, node.perspective);
        node.visit_count += 1;
        node.value_sum += value;
        perspective = node.perspective;
    }
}

fn value_for_perspective(value: f32, source: Player, target: Player) -> f32 {
    if source == target { value } else { -value }
}

pub(crate) fn build_result(arena: &[Node], simulations: u32) -> SearchResult {
    let root = &arena[0];
    let mut visit_counts = [0; ACTION_SIZE];
    for child in &arena[root.first_child..root.first_child + usize::from(root.child_count)] {
        if let Some(action) = child.action_from_parent {
            visit_counts[usize::from(action.id())] = child.visit_count;
        }
    }
    let mut policy = [0.0; ACTION_SIZE];
    for (probability, visits) in policy.iter_mut().zip(visit_counts) {
        *probability = visits as f32 / simulations as f32;
    }
    SearchResult {
        visit_counts,
        policy,
        root_value: root.mean_value(),
        simulations,
        node_count: arena.len(),
    }
}

#[cfg(test)]
mod tests {
    use quartors_core::{Action, Player, State};

    use super::{Node, backup, value_for_perspective};

    fn action(raw: u8) -> Action {
        raw.try_into().expect("action ID in range")
    }

    #[test]
    fn actor_change_negates_and_same_actor_preserves_value() {
        assert_eq!(value_for_perspective(0.75, Player::P0, Player::P1), -0.75);
        assert_eq!(value_for_perspective(0.75, Player::P0, Player::P0), 0.75);
    }

    #[test]
    fn select_to_place_backup_flips_sign_in_an_artificial_tree() {
        let root_state = State::initial(Player::P0);
        let child_state = root_state.apply(action(0)).expect("select");
        let mut arena = [
            Node::new(root_state, Player::P0, None, 1.0),
            Node::new(child_state, Player::P1, Some(action(0)), 1.0),
        ];

        backup(&mut arena, &[0, 1], 1.0, Player::P1);

        assert_eq!(arena[1].mean_value(), 1.0);
        assert_eq!(arena[0].mean_value(), -1.0);
    }

    #[test]
    fn place_to_select_backup_preserves_sign_in_an_artificial_tree() {
        let root_state = State::initial(Player::P0).apply(action(0)).expect("select");
        let child_state = root_state.apply(action(0)).expect("place");
        let mut arena = [
            Node::new(root_state, Player::P1, None, 1.0),
            Node::new(child_state, Player::P1, Some(action(0)), 1.0),
        ];

        backup(&mut arena, &[0, 1], 1.0, Player::P1);

        assert_eq!(arena[1].mean_value(), 1.0);
        assert_eq!(arena[0].mean_value(), 1.0);
    }
}
