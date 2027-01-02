//! the client library of the Crewshed core service: the messages of protocol
//! version 3 and their schemas, which `docs/core/protocol-v3.md` describes, and how
//! a client finds a core, starts one outside itself, and reaches it. nothing here
//! serves a core.
//!
//! direction matters. what the core reads is a [`params::Params`] type, read with
//! [`params::decode`], which refuses a name or a word it does not know and never
//! repeats one. what a client reads is deserialized with serde as it is, which
//! ignores a field it does not know.

// macOS's and Windows's; the tests run the reading of macOS's entry on other Unix too
#[cfg(any(target_os = "macos", windows, all(test, unix)))]
#[cfg_attr(
    all(unix, not(target_os = "macos")),
    allow(dead_code, reason = "only macOS calls it")
)]
mod account;
pub mod attempt;
pub mod catalogue;
pub mod connection;
pub mod envelope;
pub mod error;
pub mod event;
pub mod find;
pub mod github;
mod limits;
pub mod lock;
pub mod logs;
pub mod loss;
pub mod operation;
pub mod params;
pub mod places;
pub mod result;
pub mod rights;
pub mod sandbox;
pub mod settings;
pub mod start;
pub mod state;
pub mod stop;
mod strict;
pub mod token;
// launchd's, the sandbox check's and the account's on macOS; the tests run it on other
// Unix too
#[cfg(any(target_os = "macos", all(test, unix)))]
#[cfg_attr(
    not(target_os = "macos"),
    allow(dead_code, reason = "only macOS calls it")
)]
mod tool;
pub mod version;

/// the names of the options of the tests that the command line and the core both
/// take; a debug build only.
#[cfg(debug_assertions)]
pub mod test_option {
    pub const ROOT: &str = "test-root";
    pub const SANDBOX: &str = "test-sandbox";
    pub const ELEVATED: &str = "test-elevated";
}

/// the protocol version these messages belong to.
pub const VERSION: u32 = 3;
