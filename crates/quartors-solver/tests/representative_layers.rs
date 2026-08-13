use quartors_solver::{CanonicalPositionKey, RepresentativeEnumerationError, RepresentativeLayers};

#[test]
fn layers_through_three_have_known_counts_and_valid_sorted_witnesses() {
    let layers = RepresentativeLayers::through(3)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(
        layers
            .iter()
            .map(|layer| layer.placement_count())
            .collect::<Vec<_>>(),
        [0, 1, 2, 3]
    );
    assert_eq!(
        layers.iter().map(|layer| layer.len()).collect::<Vec<_>>(),
        [1, 8, 148, 3382]
    );

    for layer in &layers {
        assert!(!layer.is_empty());
        assert!(
            layer
                .representatives()
                .windows(2)
                .all(|pair| pair[0].key() < pair[1].key())
        );
        for representative in layer.representatives() {
            let state = representative.state();
            assert_eq!(state.placement_count(), layer.placement_count());
            assert!(!state.is_terminal());
            assert!(state.selected_piece().is_some());
            assert_eq!(state.validate(), Ok(()));
            assert_eq!(
                CanonicalPositionKey::try_from(&state).unwrap(),
                representative.key()
            );
        }
    }
}

#[test]
fn layer_iteration_is_deterministic_and_stops_at_the_requested_layer() {
    let first = RepresentativeLayers::through(2)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let second = RepresentativeLayers::through(2)
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(first.len(), 3);
    assert_eq!(
        first
            .iter()
            .flat_map(|layer| layer.representatives().iter().map(|state| state.key()))
            .collect::<Vec<_>>(),
        second
            .iter()
            .flat_map(|layer| layer.representatives().iter().map(|state| state.key()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn maximum_placement_count_rejects_a_layer_without_a_selected_piece() {
    assert_eq!(
        RepresentativeLayers::through(16).unwrap_err(),
        RepresentativeEnumerationError::MaximumPlacementsOutOfRange {
            requested: 16,
            maximum: 15,
        }
    );
}
