//! Completed self-play output and aggregate counters.

use quartors_core::Outcome;
use quartors_data::TrainingSample;

use crate::{SelfPlayError, trajectory::GameResult};

/// Aggregate counters for one completed self-play run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SelfPlaySummary {
    games_completed: u64,
    samples_generated: usize,
    p0_wins: u64,
    p1_wins: u64,
    draws: u64,
    average_plies: f32,
}

impl SelfPlaySummary {
    /// Return the number of terminal games.
    #[must_use]
    pub const fn games_completed(self) -> u64 {
        self.games_completed
    }

    /// Return the number of finalized training positions.
    #[must_use]
    pub const fn samples_generated(self) -> usize {
        self.samples_generated
    }

    /// Return games won by player zero.
    #[must_use]
    pub const fn p0_wins(self) -> u64 {
        self.p0_wins
    }

    /// Return games won by player one.
    #[must_use]
    pub const fn p1_wins(self) -> u64 {
        self.p1_wins
    }

    /// Return drawn games.
    #[must_use]
    pub const fn draws(self) -> u64 {
        self.draws
    }

    /// Return the arithmetic mean terminal ply.
    #[must_use]
    pub const fn average_plies(self) -> f32 {
        self.average_plies
    }
}

/// In-memory output of a blocking self-play run.
#[derive(Clone, Debug, PartialEq)]
pub struct SelfPlayOutput {
    pub(crate) samples: Vec<TrainingSample>,
    pub(crate) summary: SelfPlaySummary,
}

impl SelfPlayOutput {
    /// Borrow finalized samples in game-ID and trajectory order.
    #[must_use]
    pub fn samples(&self) -> &[TrainingSample] {
        &self.samples
    }

    /// Consume the output and return finalized samples.
    #[must_use]
    pub fn into_samples(self) -> Vec<TrainingSample> {
        self.samples
    }

    /// Return aggregate run counters.
    #[must_use]
    pub const fn summary(&self) -> SelfPlaySummary {
        self.summary
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct SummaryAccumulator {
    pub(crate) games_completed: u64,
    samples_generated: usize,
    p0_wins: u64,
    p1_wins: u64,
    draws: u64,
    total_plies: u64,
}

impl SummaryAccumulator {
    pub(crate) fn record(&mut self, game: &GameResult) -> Result<(), SelfPlayError> {
        self.games_completed = self
            .games_completed
            .checked_add(1)
            .ok_or(SelfPlayError::CounterOverflow)?;
        self.samples_generated = self
            .samples_generated
            .checked_add(game.samples.len())
            .ok_or(SelfPlayError::CounterOverflow)?;
        match game.outcome {
            Outcome::P0Win => self.p0_wins += 1,
            Outcome::P1Win => self.p1_wins += 1,
            Outcome::Draw => self.draws += 1,
        }
        self.total_plies = self
            .total_plies
            .checked_add(u64::from(game.terminal_ply))
            .ok_or(SelfPlayError::CounterOverflow)?;
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<SelfPlaySummary, SelfPlayError> {
        if self.games_completed == 0 {
            return Err(SelfPlayError::WorkerPanicked);
        }
        Ok(SelfPlaySummary {
            games_completed: self.games_completed,
            samples_generated: self.samples_generated,
            p0_wins: self.p0_wins,
            p1_wins: self.p1_wins,
            draws: self.draws,
            average_plies: self.total_plies as f32 / self.games_completed as f32,
        })
    }
}
