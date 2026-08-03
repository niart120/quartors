//! Completed search results, action selection, and root noise.

use std::{error::Error, fmt};

use quartors_core::{ACTION_SIZE, Action, LegalActions};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

/// A completed MCTS result in action-ID order.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchResult {
    pub(crate) visit_counts: [u32; ACTION_SIZE],
    pub(crate) policy: [f32; ACTION_SIZE],
    pub(crate) root_value: f32,
    pub(crate) simulations: u32,
    pub(crate) node_count: usize,
}

impl SearchResult {
    /// Return root visit counts in action-ID order.
    #[must_use]
    pub const fn visit_counts(&self) -> &[u32; ACTION_SIZE] {
        &self.visit_counts
    }

    /// Return visit counts normalized to sum to one.
    #[must_use]
    pub const fn policy(&self) -> &[f32; ACTION_SIZE] {
        &self.policy
    }

    /// Return the mean root value from the root actor's perspective.
    #[must_use]
    pub const fn root_value(&self) -> f32 {
        self.root_value
    }

    /// Return the number of completed simulations.
    #[must_use]
    pub const fn simulations(&self) -> u32 {
        self.simulations
    }

    /// Return the number of nodes retained in the contiguous arena.
    #[must_use]
    pub const fn node_count(&self) -> usize {
        self.node_count
    }

    /// Select an action from root visits using a seeded temperature distribution.
    ///
    /// # Errors
    ///
    /// Returns [`ActionSelectionError`] when temperature is negative or non-finite, or when the
    /// result contains no visited action.
    pub fn select_action(
        &self,
        temperature: f32,
        seed: u64,
    ) -> Result<Action, ActionSelectionError> {
        if !temperature.is_finite() || temperature < 0.0 {
            return Err(ActionSelectionError::InvalidTemperature);
        }
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        if temperature == 0.0 {
            let maximum = self
                .visit_counts
                .iter()
                .copied()
                .max()
                .ok_or(ActionSelectionError::NoVisitedActions)?;
            if maximum == 0 {
                return Err(ActionSelectionError::NoVisitedActions);
            }
            let mut choices = [0_usize; ACTION_SIZE];
            let mut choice_count = 0;
            for (action, visits) in self.visit_counts.iter().copied().enumerate() {
                if visits == maximum {
                    choices[choice_count] = action;
                    choice_count += 1;
                }
            }
            return action_from_index(choices[rng.random_range(0..choice_count)]);
        }

        let inverse_temperature = 1.0 / temperature;
        let maximum_log_weight = self
            .visit_counts
            .iter()
            .copied()
            .filter(|visits| *visits > 0)
            .map(|visits| (visits as f64).ln() * f64::from(inverse_temperature))
            .reduce(f64::max)
            .ok_or(ActionSelectionError::NoVisitedActions)?;
        let mut weights = [0.0_f64; ACTION_SIZE];
        let mut total = 0.0;
        for (weight, visits) in weights.iter_mut().zip(self.visit_counts) {
            if visits > 0 {
                *weight = ((visits as f64).ln() * f64::from(inverse_temperature)
                    - maximum_log_weight)
                    .exp();
                total += *weight;
            }
        }
        let mut target = rng.random::<f64>() * total;
        for (action, weight) in weights.iter().copied().enumerate() {
            target -= weight;
            if target <= 0.0 && weight > 0.0 {
                return action_from_index(action);
            }
        }
        let fallback = weights
            .iter()
            .rposition(|weight| *weight > 0.0)
            .ok_or(ActionSelectionError::NoVisitedActions)?;
        action_from_index(fallback)
    }
}

/// Invalid action-selection input or result state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionSelectionError {
    /// Temperature must be finite and non-negative.
    InvalidTemperature,
    /// No root action has a positive visit count.
    NoVisitedActions,
}

impl fmt::Display for ActionSelectionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTemperature => {
                formatter.write_str("temperature must be finite and non-negative")
            }
            Self::NoVisitedActions => formatter.write_str("search result has no visited action"),
        }
    }
}

impl Error for ActionSelectionError {}

fn action_from_index(index: usize) -> Result<Action, ActionSelectionError> {
    u8::try_from(index)
        .ok()
        .and_then(|raw| Action::try_from(raw).ok())
        .ok_or(ActionSelectionError::NoVisitedActions)
}

/// Validated root Dirichlet-noise parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RootNoise {
    alpha: f32,
    fraction: f32,
}

impl RootNoise {
    /// Construct root-noise parameters.
    ///
    /// # Errors
    ///
    /// Returns [`RootNoiseError`] when alpha is not finite and positive, or fraction is not
    /// finite and within `[0, 1]`.
    pub fn new(alpha: f32, fraction: f32) -> Result<Self, RootNoiseError> {
        if !alpha.is_finite() || alpha <= 0.0 {
            return Err(RootNoiseError::InvalidAlpha);
        }
        if !fraction.is_finite() || !(0.0..=1.0).contains(&fraction) {
            return Err(RootNoiseError::InvalidFraction);
        }
        Ok(Self { alpha, fraction })
    }

    /// Return the symmetric Dirichlet concentration.
    #[must_use]
    pub const fn alpha(self) -> f32 {
        self.alpha
    }

    /// Return the fraction of root prior replaced by noise.
    #[must_use]
    pub const fn fraction(self) -> f32 {
        self.fraction
    }
}

/// Invalid root-noise parameters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RootNoiseError {
    /// Alpha must be finite and positive.
    InvalidAlpha,
    /// Fraction must be finite and within `[0, 1]`.
    InvalidFraction,
}

impl fmt::Display for RootNoiseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAlpha => {
                formatter.write_str("dirichlet alpha must be finite and greater than 0")
            }
            Self::InvalidFraction => {
                formatter.write_str("root noise fraction must be finite and within [0, 1]")
            }
        }
    }
}

impl Error for RootNoiseError {}

pub(crate) fn apply_root_noise(
    priors: &mut [f32; ACTION_SIZE],
    legal_actions: LegalActions,
    noise: RootNoise,
    rng: &mut ChaCha8Rng,
) {
    if noise.fraction == 0.0 {
        return;
    }
    let mut log_samples = [f64::NEG_INFINITY; ACTION_SIZE];
    let mut maximum = f64::NEG_INFINITY;
    for action in legal_actions {
        let log_sample = sample_log_gamma(f64::from(noise.alpha), rng);
        log_samples[usize::from(action.id())] = log_sample;
        maximum = maximum.max(log_sample);
    }
    let mut samples = [0.0_f64; ACTION_SIZE];
    let mut total = 0.0;
    for action in legal_actions {
        let sample = (log_samples[usize::from(action.id())] - maximum).exp();
        samples[usize::from(action.id())] = sample;
        total += sample;
    }
    for action in legal_actions {
        let action = usize::from(action.id());
        let dirichlet = (samples[action] / total) as f32;
        priors[action] = (1.0 - noise.fraction) * priors[action] + noise.fraction * dirichlet;
    }
}

fn sample_log_gamma(alpha: f64, rng: &mut ChaCha8Rng) -> f64 {
    if alpha < 1.0 {
        let unit = rng.random::<f64>().max(f64::MIN_POSITIVE);
        return sample_log_gamma(alpha + 1.0, rng) + unit.ln() / alpha;
    }
    let d = alpha - 1.0 / 3.0;
    let c = (9.0 * d).sqrt().recip();
    loop {
        let normal = sample_standard_normal(rng);
        let base = 1.0 + c * normal;
        if base <= 0.0 {
            continue;
        }
        let candidate = base * base * base;
        let unit = rng.random::<f64>();
        if unit < 1.0 - 0.0331 * normal.powi(4)
            || unit.ln() < 0.5 * normal * normal + d * (1.0 - candidate + candidate.ln())
        {
            return d.ln() + candidate.ln();
        }
    }
}

fn sample_standard_normal(rng: &mut ChaCha8Rng) -> f64 {
    let first = rng.random::<f64>().max(f64::MIN_POSITIVE);
    let second = rng.random::<f64>();
    (-2.0 * first.ln()).sqrt() * (std::f64::consts::TAU * second).cos()
}
