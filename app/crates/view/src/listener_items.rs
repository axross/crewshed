//! the items about the on-demand listeners that are not listening for a cause: GitHub refused
//! the token, the token store failed, another listener holds the scale set, or GitHub rejected
//! the scale set. Each pool has at most one. A listener that is backing off, stopped or in a
//! state this reader does not know has no item, as it has no cause to give.
//!
//! An item says what the pool's card says of its listener, and adds the cause and what to do
//! about it; the card keeps its state and detail. The card's attention announcement is what
//! says it, so an item has no announcement of its own.

use crewshed_core::agent::snapshot::{OnDemandInfo, PoolInfo};
use crewshed_core::agent::tokens::{NO_TOKEN, STORED_UNREADABLE};
use crewshed_core::github_status::clean;

use crate::banner::{Banner, BannerKind, Tone, banner};
use crate::pools::listener_detail;
use crate::state::Context;
use crate::text::plain;
use crate::tokens::{pool_key, skip_cause, store_words};
use crate::update_row::with_full_stop;
use crate::view::{MessageLink, Tab};

/// the statuses `scaleset::transport` maps to a refusal of the token, the only ones of a
/// rejected listener that say so.
const TOKEN_REFUSED: [u16; 2] = [401, 403];

const SHOW_THE_TOKEN: &str = "Show the token";

/// why a listener is not listening.
enum Cause {
    TokenRefused,
    TokenStore,
    AnotherListener,
    ScaleSetRejected,
}

impl Cause {
    fn of(info: &OnDemandInfo) -> Option<Self> {
        let refused = info
            .status
            .is_some_and(|status| TOKEN_REFUSED.contains(&status));
        match info.state.as_str() {
            "rejected" if refused => Some(Self::TokenRefused),
            "rejected" => Some(Self::ScaleSetRejected),
            "store_error" => Some(Self::TokenStore),
            "another_listener" => Some(Self::AnotherListener),
            _ => None,
        }
    }

    /// whether the token's action on the Tokens tab is what resolves the cause.
    fn fixed_by_a_token(&self) -> bool {
        matches!(self, Self::TokenRefused | Self::TokenStore)
    }
}

/// the line of a listener whose token could not be read, by the agent's reason: the Tokens
/// row's words when the store failed or there is none, its own words for a token that is
/// missing or stored but unreadable, and for any other reason the store's kind and code as the
/// card gives them.
fn store_line(info: &OnDemandInfo) -> String {
    let reason = info.reason.as_deref();
    if let Some(words) = reason.and_then(store_words) {
        return format!("{words} Replace its token on Tokens.");
    }
    match reason.map(skip_cause) {
        Some(NO_TOKEN) => return "It has no token. Set it on Tokens.".to_string(),
        Some(STORED_UNREADABLE) => {
            return "Its token is stored but could not be read. Replace it on Tokens.".to_string();
        }
        _ => {}
    }
    let kind = info
        .store_error_kind
        .as_deref()
        .map(|kind| clean::name(&plain(kind)));
    let code = info.store_error_code.map(|code| format!("code {code}"));
    let parts: Vec<String> = kind.into_iter().chain(code).collect();
    let failed = if parts.is_empty() {
        "The token store failed.".to_string()
    } else {
        format!("The token store failed: {}.", parts.join(" · "))
    };
    format!("{failed} Replace its token on Tokens.")
}

/// the one line of the item for `cause`.
fn line(cause: &Cause, info: &OnDemandInfo) -> String {
    match cause {
        Cause::TokenRefused => "GitHub refused its token. Replace it on Tokens.".to_string(),
        Cause::TokenStore => store_line(info),
        Cause::AnotherListener => {
            "Another listener holds its scale set, for example Crewshed on another computer."
                .to_string()
        }
        Cause::ScaleSetRejected => match listener_detail(info) {
            // the card cuts a long detail with an ellipsis, which ends it
            Some(detail) if detail.ends_with('…') => {
                format!("GitHub rejected its scale set: {detail}")
            }
            Some(detail) => with_full_stop(format!("GitHub rejected its scale set: {detail}")),
            None => "GitHub rejected its scale set.".to_string(),
        },
    }
}

/// the item of `pool`, when its listener is not listening for a cause.
fn item(pool: &PoolInfo) -> Option<Banner> {
    let info = pool.on_demand.as_ref()?;
    let cause = Cause::of(info)?;
    let mut item = banner(
        BannerKind::NotListening,
        Tone::Warning,
        &format!("{} is not listening", plain(&pool.name)),
        vec![line(&cause, info)],
        String::new(),
    );
    item.key = Some(plain(&pool.name));
    if cause.fixed_by_a_token() {
        item.link = Some(MessageLink::jump(
            SHOW_THE_TOKEN,
            Tab::Tokens,
            &format!("row:{}:primary", pool_key(pool)),
        ));
    }
    Some(item)
}

/// the listener items, one for each pool in the pools' order.
pub(crate) fn items(context: &Context<'_>) -> Vec<Banner> {
    context.pools.iter().filter_map(item).collect()
}
