//! Paired evaluation matches between quartors agents.

mod agent;
mod config;
mod error;
mod result;
mod runner;
mod scheduler;
mod session;

pub use agent::AgentSpec;
pub use config::ArenaConfig;
pub use error::{ArenaError, ConfigError, SessionError};
pub use result::ArenaResult;
pub use runner::run_arena;
pub use scheduler::{GameAssignment, RoleSchedule};
pub use session::ArenaSession;
