//! Cooperative self-play protocol for external batched inference.

use std::collections::VecDeque;

use quartors_core::MAX_PLIES;
use quartors_data::{SampleBatch, TrainingSample};
use quartors_search::{Evaluation, InferenceBatch};

use crate::{
    SelfPlayConfig, SelfPlaySummary, SessionError, scheduler::ActiveGame,
    summary::SummaryAccumulator,
};

/// Observable cooperative-session counters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SelfPlayProgress {
    games_started: u64,
    games_completed: u64,
    active_games: usize,
    buffered_samples: usize,
    waiting_for_inference: usize,
    has_outstanding_batch: bool,
}

impl SelfPlayProgress {
    /// Return the number of allocated stable game IDs.
    #[must_use]
    pub const fn games_started(self) -> u64 {
        self.games_started
    }

    /// Return the number of terminal games.
    #[must_use]
    pub const fn games_completed(self) -> u64 {
        self.games_completed
    }

    /// Return the number of games currently holding state.
    #[must_use]
    pub const fn active_games(self) -> usize {
        self.active_games
    }

    /// Return finalized samples awaiting drain.
    #[must_use]
    pub const fn buffered_samples(self) -> usize {
        self.buffered_samples
    }

    /// Return active searches waiting for an external evaluation.
    #[must_use]
    pub const fn waiting_for_inference(self) -> usize {
        self.waiting_for_inference
    }

    /// Return whether a returned batch must be submitted.
    #[must_use]
    pub const fn has_outstanding_batch(self) -> bool {
        self.has_outstanding_batch
    }
}

#[derive(Clone, Debug)]
struct OutstandingBatch {
    id: u64,
    rows: Vec<(u64, u64)>,
}

/// Single-owner cooperative self-play state machine for external batched inference.
pub struct SelfPlaySession {
    config: SelfPlayConfig,
    games_started: u64,
    active: Vec<ActiveGame>,
    buffered: VecDeque<TrainingSample>,
    summary: SummaryAccumulator,
    next_batch_id: u64,
    outstanding: Option<OutstandingBatch>,
    last_submitted_batch: Option<u64>,
    failed: Option<SessionError>,
}

impl SelfPlaySession {
    /// Create a session without starting games or invoking external code.
    #[must_use]
    pub fn new(config: SelfPlayConfig) -> Self {
        Self {
            config,
            games_started: 0,
            active: Vec::with_capacity(config.concurrent_games()),
            buffered: VecDeque::new(),
            summary: SummaryAccumulator::default(),
            next_batch_id: 1,
            outstanding: None,
            last_submitted_batch: None,
            failed: None,
        }
    }

    /// Return whether all configured games reached terminal states.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.summary.games_completed == self.config.games()
            && self.active.is_empty()
            && self.outstanding.is_none()
    }

    /// Return current scheduler, inference, and buffer counters.
    #[must_use]
    pub fn progress(&self) -> SelfPlayProgress {
        SelfPlayProgress {
            games_started: self.games_started,
            games_completed: self.summary.games_completed,
            active_games: self.active.len(),
            buffered_samples: self.buffered.len(),
            waiting_for_inference: self
                .active
                .iter()
                .filter(|game| game.waiting.is_some())
                .count(),
            has_outstanding_batch: self.outstanding.is_some(),
        }
    }

    /// Advance games and return at most `max_batch_size` non-terminal search leaves.
    pub fn next_inference_batch(
        &mut self,
        max_batch_size: usize,
    ) -> Result<Option<InferenceBatch>, SessionError> {
        self.ensure_operational()?;
        if max_batch_size == 0 {
            return Err(SessionError::ZeroMaxBatchSize);
        }
        if let Some(batch) = &self.outstanding {
            return Err(SessionError::BatchOutstanding { batch_id: batch.id });
        }

        loop {
            if let Err(error) = self.start_games() {
                return Err(self.fail(error));
            }
            let mut completed_any = false;
            let mut index = 0;
            while index < self.active.len() {
                match self.active[index].advance(self.config) {
                    Ok(Some(game)) => {
                        if self.summary.record(&game).is_err() {
                            return Err(self.fail(SessionError::CounterOverflow));
                        }
                        self.buffered.extend(game.samples);
                        self.active.remove(index);
                        completed_any = true;
                    }
                    Ok(None) => index += 1,
                    Err(error) => return Err(self.fail(error)),
                }
            }
            if completed_any {
                continue;
            }
            break;
        }

        let rows = self
            .active
            .iter()
            .filter_map(|game| {
                game.waiting
                    .map(|request| (game.game_id, request.request_id(), request.state()))
            })
            .take(max_batch_size)
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return Ok(None);
        }
        let id = self.next_batch_id;
        self.next_batch_id = self
            .next_batch_id
            .checked_add(1)
            .ok_or(SessionError::CounterOverflow)?;
        self.outstanding = Some(OutstandingBatch {
            id,
            rows: rows.iter().map(|row| (row.0, row.1)).collect(),
        });
        InferenceBatch::from_rows(id, rows.into_iter().map(|row| (row.2, 0)))
            .map(Some)
            .map_err(SessionError::InferenceBatch)
    }

    /// Submit one validated evaluation for every outstanding batch row.
    pub fn submit_inference(
        &mut self,
        batch_id: u64,
        evaluations: &[Evaluation],
    ) -> Result<(), SessionError> {
        self.ensure_operational()?;
        let outstanding = match self.outstanding.as_ref() {
            Some(outstanding) => outstanding,
            None if self.last_submitted_batch == Some(batch_id) => {
                return Err(SessionError::BatchAlreadySubmitted { batch_id });
            }
            None => return Err(SessionError::UnknownBatch { batch_id }),
        };
        if outstanding.id != batch_id {
            return Err(SessionError::BatchIdMismatch {
                expected: outstanding.id,
                received: batch_id,
            });
        }
        if evaluations.len() != outstanding.rows.len() {
            return Err(SessionError::EvaluationCountMismatch {
                expected: outstanding.rows.len(),
                received: evaluations.len(),
            });
        }
        for (index, ((game_id, _), evaluation)) in
            outstanding.rows.iter().zip(evaluations).enumerate()
        {
            let game = self
                .active
                .iter()
                .find(|game| game.game_id == *game_id)
                .ok_or(SessionError::InvalidSearchAction)?;
            let state = game
                .waiting
                .ok_or(SessionError::InvalidSearchAction)?
                .state();
            evaluation
                .validate_for(&state, index)
                .map_err(SessionError::InvalidEvaluation)?;
        }
        let rows = outstanding.rows.clone();
        for ((game_id, request_id), evaluation) in rows.into_iter().zip(evaluations) {
            let game = self
                .active
                .iter_mut()
                .find(|game| game.game_id == game_id)
                .ok_or(SessionError::InvalidSearchAction)?;
            let submitted = game
                .search
                .as_mut()
                .ok_or(SessionError::InvalidSearchAction)?
                .submit_evaluations(request_id, std::slice::from_ref(evaluation))
                .map_err(SessionError::Search);
            if let Err(error) = submitted {
                return Err(self.fail(error));
            }
            game.waiting = None;
        }
        self.outstanding = None;
        self.last_submitted_batch = Some(batch_id);
        Ok(())
    }

    /// Remove up to `max_samples` finalized samples from the bounded buffer.
    pub fn drain_samples(
        &mut self,
        max_samples: Option<usize>,
    ) -> Result<Option<SampleBatch>, SessionError> {
        self.ensure_operational()?;
        let count = max_samples
            .unwrap_or(self.buffered.len())
            .min(self.buffered.len());
        if count == 0 {
            return Ok(None);
        }
        Ok(Some(SampleBatch::from_samples(
            self.buffered.drain(..count).collect(),
        )))
    }

    /// Return the final summary after every configured game completes.
    pub fn finish(&self) -> Result<SelfPlaySummary, SessionError> {
        self.ensure_operational()?;
        if !self.is_finished() {
            return Err(SessionError::NotFinished);
        }
        self.summary
            .finish()
            .map_err(|_| SessionError::CounterOverflow)
    }

    fn start_games(&mut self) -> Result<(), SessionError> {
        while self.games_started < self.config.games()
            && self.active.len() < self.config.concurrent_games()
        {
            let reserved = self
                .active
                .len()
                .checked_add(1)
                .and_then(|games| games.checked_mul(usize::from(MAX_PLIES)))
                .and_then(|samples| samples.checked_add(self.buffered.len()))
                .ok_or(SessionError::CounterOverflow)?;
            if reserved > self.config.max_buffered_samples() {
                break;
            }
            let game_id = self.games_started;
            self.games_started = self
                .games_started
                .checked_add(1)
                .ok_or(SessionError::CounterOverflow)?;
            self.active.push(ActiveGame::new(self.config, game_id));
        }
        Ok(())
    }

    fn ensure_operational(&self) -> Result<(), SessionError> {
        if self.failed.is_some() {
            Err(SessionError::SessionFailed)
        } else {
            Ok(())
        }
    }

    fn fail(&mut self, error: SessionError) -> SessionError {
        self.failed = Some(error);
        error
    }
}
