//! the region that leads every tab's list: the one message that says what the agent is
//! doing, then one item for each problem of the host as a whole.

use serde::Serialize;

use crate::banner::{Banner, Tone, host_problems, state_message};
use crate::state::Context;

/// the region's heading, which assistive technology reads.
const HEADING: &str = "Messages";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Region {
    pub heading: String,
    /// what the agent is doing or why it is stopped.
    pub state: Option<Banner>,
    /// the problems of the host as a whole: error, then warning, then neutral, and in
    /// the order of their kinds within a tone.
    pub items: Vec<Banner>,
}

/// how soon an item of `tone` comes: errors first.
fn rank(tone: Tone) -> u8 {
    match tone {
        Tone::Error => 0,
        Tone::Warning => 1,
        Tone::Neutral => 2,
    }
}

impl Region {
    pub(crate) fn of(context: &Context<'_>) -> Self {
        let mut items = host_problems(context);
        // the sort is stable, so the order of the kinds holds within a tone
        items.sort_by_key(|item| rank(item.tone));
        Self {
            heading: HEADING.to_string(),
            state: state_message(context),
            items,
        }
    }

    /// the state message, then the items, in the order the page draws them.
    pub fn messages(&self) -> impl Iterator<Item = &Banner> {
        self.state.iter().chain(&self.items)
    }
}
