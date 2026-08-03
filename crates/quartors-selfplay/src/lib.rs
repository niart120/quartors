//! Self-play scheduling and training sample generation for quartors.

mod config;
mod error;
mod runner;
mod scheduler;
mod session;
mod summary;
mod trajectory;

pub use config::SelfPlayConfig;
pub use error::{ConfigError, SelfPlayDatasetError, SelfPlayError, SessionError};
pub use quartors_search::InferenceBatch;
pub use runner::{run_blocking, selfplay_to_dataset};
pub use session::{SelfPlayProgress, SelfPlaySession};
pub use summary::{SelfPlayOutput, SelfPlaySummary};
