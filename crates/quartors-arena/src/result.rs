//! Completed game records and Arena result aggregation.

use quartors_core::{Outcome, Player};

use crate::{ArenaError, GameAssignment};

/// Aggregate counters for one completed Arena run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArenaResult {
    games: u64,
    agent_a_wins: u64,
    agent_b_wins: u64,
    draws: u64,
    agent_a_as_p0_wins: u64,
    agent_a_as_p1_wins: u64,
    agent_b_as_p0_wins: u64,
    agent_b_as_p1_wins: u64,
    average_plies: f64,
}

impl ArenaResult {
    /// Return the number of completed games.
    #[must_use]
    pub const fn games(self) -> u64 {
        self.games
    }
    /// Return games won by agent A.
    #[must_use]
    pub const fn agent_a_wins(self) -> u64 {
        self.agent_a_wins
    }
    /// Return games won by agent B.
    #[must_use]
    pub const fn agent_b_wins(self) -> u64 {
        self.agent_b_wins
    }
    /// Return drawn games.
    #[must_use]
    pub const fn draws(self) -> u64 {
        self.draws
    }
    /// Return games agent A won while assigned player zero.
    #[must_use]
    pub const fn agent_a_as_p0_wins(self) -> u64 {
        self.agent_a_as_p0_wins
    }
    /// Return games agent A won while assigned player one.
    #[must_use]
    pub const fn agent_a_as_p1_wins(self) -> u64 {
        self.agent_a_as_p1_wins
    }
    /// Return games agent B won while assigned player zero.
    #[must_use]
    pub const fn agent_b_as_p0_wins(self) -> u64 {
        self.agent_b_as_p0_wins
    }
    /// Return games agent B won while assigned player one.
    #[must_use]
    pub const fn agent_b_as_p1_wins(self) -> u64 {
        self.agent_b_as_p1_wins
    }
    /// Return the arithmetic mean terminal ply.
    #[must_use]
    pub const fn average_plies(self) -> f64 {
        self.average_plies
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CompletedGame {
    pub(crate) assignment: GameAssignment,
    pub(crate) outcome: Outcome,
    pub(crate) terminal_ply: u8,
}

#[derive(Default)]
pub(crate) struct ResultAccumulator {
    pub(crate) games: u64,
    agent_a_wins: u64,
    agent_b_wins: u64,
    draws: u64,
    agent_a_as_p0_wins: u64,
    agent_a_as_p1_wins: u64,
    agent_b_as_p0_wins: u64,
    agent_b_as_p1_wins: u64,
    total_plies: u128,
}

impl ResultAccumulator {
    pub(crate) fn record(&mut self, game: CompletedGame) -> Result<(), ArenaError> {
        self.games = self
            .games
            .checked_add(1)
            .ok_or(ArenaError::CounterOverflow)?;
        self.total_plies = self
            .total_plies
            .checked_add(u128::from(game.terminal_ply))
            .ok_or(ArenaError::CounterOverflow)?;
        let agent_a_won = match game.outcome {
            Outcome::Draw => {
                self.draws = self
                    .draws
                    .checked_add(1)
                    .ok_or(ArenaError::CounterOverflow)?;
                return Ok(());
            }
            Outcome::P0Win => game.assignment.agent_a_role() == Player::P0,
            Outcome::P1Win => game.assignment.agent_a_role() == Player::P1,
        };
        if agent_a_won {
            self.agent_a_wins = self
                .agent_a_wins
                .checked_add(1)
                .ok_or(ArenaError::CounterOverflow)?;
            let role_count = if game.assignment.agent_a_role() == Player::P0 {
                &mut self.agent_a_as_p0_wins
            } else {
                &mut self.agent_a_as_p1_wins
            };
            *role_count = role_count
                .checked_add(1)
                .ok_or(ArenaError::CounterOverflow)?;
        } else {
            self.agent_b_wins = self
                .agent_b_wins
                .checked_add(1)
                .ok_or(ArenaError::CounterOverflow)?;
            let role_count = if game.assignment.agent_a_role() == Player::P0 {
                &mut self.agent_b_as_p1_wins
            } else {
                &mut self.agent_b_as_p0_wins
            };
            *role_count = role_count
                .checked_add(1)
                .ok_or(ArenaError::CounterOverflow)?;
        }
        Ok(())
    }

    pub(crate) fn finish(&self) -> Result<ArenaResult, ArenaError> {
        if self.games == 0 {
            return Err(ArenaError::CounterOverflow);
        }
        Ok(ArenaResult {
            games: self.games,
            agent_a_wins: self.agent_a_wins,
            agent_b_wins: self.agent_b_wins,
            draws: self.draws,
            agent_a_as_p0_wins: self.agent_a_as_p0_wins,
            agent_a_as_p1_wins: self.agent_a_as_p1_wins,
            agent_b_as_p0_wins: self.agent_b_as_p0_wins,
            agent_b_as_p1_wins: self.agent_b_as_p1_wins,
            average_plies: self.total_plies as f64 / self.games as f64,
        })
    }
}
