//! the region that leads every tab's list: the one message that says what the agent is
//! doing, then one item for each problem of the host as a whole.

use serde::Serialize;

use crate::banner::{Banner, BannerKind, Tone, host_problems, state_message};
use crate::state::Context;
use crate::text::counted;

/// the region's heading.
const HEADING: &str = "Messages";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Region {
    pub heading: String,
    /// how many messages of each tone the region holds, errors first and a tone with none
    /// left out; none when it holds no message or only the setup list.
    pub count: Option<String>,
    /// what the agent is doing or why it is stopped.
    pub state: Option<Banner>,
    /// the problems of the host as a whole: error, then warning, then neutral, and in
    /// the order of their kinds within a tone.
    pub items: Vec<Banner>,
}

/// the singular and the plural noun of `tone` in the count.
fn nouns(tone: Tone) -> (&'static str, &'static str) {
    match tone {
        Tone::Error => ("error", "errors"),
        Tone::Warning => ("warning", "warnings"),
        Tone::Neutral => ("note", "notes"),
    }
}

/// how soon a message of `tone` comes, among the items and in the count: errors first.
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
        let state = state_message(context);
        Self {
            heading: HEADING.to_string(),
            // the setup list is a list of steps and not a problem, so the count leaves it out
            count: count(
                state
                    .iter()
                    .filter(|message| message.kind != BannerKind::SetUp)
                    .chain(&items),
            ),
            state,
            items,
        }
    }

    /// the state message, then the items, in the order the page draws them.
    pub fn messages(&self) -> impl Iterator<Item = &Banner> {
        self.state.iter().chain(&self.items)
    }
}

/// the count of `messages` by tone, in the order of `rank` and joined by " · ", or none when
/// there are no messages.
fn count<'a>(messages: impl Iterator<Item = &'a Banner>) -> Option<String> {
    let mut tones: Vec<Tone> = messages.map(|message| message.tone).collect();
    tones.sort_by_key(|&tone| rank(tone));
    let parts: Vec<String> = tones
        .chunk_by(|one, other| one == other)
        .filter_map(|run| {
            let (&tone, _) = run.split_first()?;
            let (singular, plural) = nouns(tone);
            Some(counted(
                u32::try_from(run.len()).unwrap_or(u32::MAX),
                singular,
                plural,
            ))
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::banner::banner;

    fn messages(tones: &[(Tone, usize)]) -> Vec<Banner> {
        tones
            .iter()
            .flat_map(|&(tone, number)| {
                (0..number).map(move |_| {
                    banner(
                        BannerKind::NoTokens,
                        tone,
                        "Heading",
                        Vec::new(),
                        String::new(),
                    )
                })
            })
            .collect()
    }

    fn counted_by(tones: &[(Tone, usize)]) -> Option<String> {
        count(messages(tones).iter())
    }

    #[test]
    fn nothing_counts_when_the_region_holds_no_message() {
        assert_eq!(counted_by(&[]), None);
    }

    #[test]
    fn one_message_of_a_tone_is_counted_in_the_singular() {
        assert_eq!(counted_by(&[(Tone::Error, 1)]).as_deref(), Some("1 error"));
        assert_eq!(
            counted_by(&[(Tone::Warning, 1)]).as_deref(),
            Some("1 warning")
        );
        assert_eq!(counted_by(&[(Tone::Neutral, 1)]).as_deref(), Some("1 note"));
    }

    #[test]
    fn several_messages_of_a_tone_are_counted_in_the_plural() {
        assert_eq!(counted_by(&[(Tone::Error, 2)]).as_deref(), Some("2 errors"));
        assert_eq!(
            counted_by(&[(Tone::Warning, 9)]).as_deref(),
            Some("9 warnings")
        );
        assert_eq!(
            counted_by(&[(Tone::Neutral, 3)]).as_deref(),
            Some("3 notes")
        );
    }

    #[test]
    fn a_tone_with_none_is_left_out() {
        assert_eq!(
            counted_by(&[(Tone::Error, 1), (Tone::Warning, 3)]).as_deref(),
            Some("1 error · 3 warnings")
        );
        assert_eq!(
            counted_by(&[(Tone::Error, 1), (Tone::Neutral, 2)]).as_deref(),
            Some("1 error · 2 notes")
        );
        assert_eq!(
            counted_by(&[(Tone::Warning, 1), (Tone::Neutral, 1)]).as_deref(),
            Some("1 warning · 1 note")
        );
    }

    #[test]
    fn the_tones_keep_the_order_errors_warnings_notes_whatever_the_order_of_the_messages() {
        let mut held = messages(&[(Tone::Neutral, 2), (Tone::Warning, 9), (Tone::Error, 2)]);
        held.reverse();
        assert_eq!(
            count(held.iter()).as_deref(),
            Some("2 errors · 9 warnings · 2 notes")
        );
    }
}
