//! what the configuration methods need besides the agent's state: the problems as
//! fields, the editable values of the file, the edits a client asks for, and the
//! effect of a new configuration on the pools of the one in use.

mod answer;
mod edits;
mod effects;
mod problem;

pub use answer::{ConfigChange, ConfigRead, PoolEffect};
pub use crewshed_config::view::editable;
pub use edits::{EditsError, read_edits};
pub(crate) use effects::released;
pub use effects::{Change, Effect, effects};
pub use problem::{Problem, problem};
