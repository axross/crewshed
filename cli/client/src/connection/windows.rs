//! the pipe of the channel. a pipe of that name could be held by another account's
//! process, so the client compares the user of the pipe's server with its own before
//! it sends a byte.

use std::ffi::OsStr;
use std::io;

use interprocess::ConnectWaitMode;
use interprocess::os::windows::named_pipe::pipe_mode;
use interprocess::os::windows::named_pipe::tokio::DuplexPipeStream;
use winsafe::{self as w, co};

use super::{CONNECT_WITHIN, ConnectError};
use crate::places::Places;

type Stream = DuplexPipeStream<pipe_mode::Bytes>;

/// the process at the other end, where the system tells it.
pub(super) fn server_pid(stream: &Stream) -> Option<u32> {
    stream.server_process_id().ok()
}

pub(super) async fn connect(places: &Places) -> Result<Stream, ConnectError> {
    let sid = current_user_sid().map_err(|error| ConnectError::Failed(error.to_string()))?;
    let name = places.control_pipe_name(&sid);
    // the crate's plain connect waits for a free instance with no end, in a thread
    // that outlives a given-up attempt and holds up the drop of the runtime
    let wait = ConnectWaitMode::Timeout(CONNECT_WITHIN);
    match Stream::connect_by_path_with_wait_mode(OsStr::new(&name), wait).await {
        Ok(stream) => verified(stream, &sid),
        // the pipe is there, and each instance of it stayed taken
        Err(error) if error.kind() == io::ErrorKind::TimedOut => {
            Err(ConnectError::NotAnswering { pid: None })
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(ConnectError::NoCore),
        Err(error) => Err(ConnectError::Failed(error.to_string())),
    }
}

/// lets the connection through only when the process that serves it runs as `sid`.
/// any doubt is a refusal, and the stream is dropped before a byte is sent.
fn verified(stream: Stream, sid: &str) -> Result<Stream, ConnectError> {
    let server = stream.server_process_id().and_then(process_user_sid).ok();
    if same_user(server.as_deref(), sid) {
        Ok(stream)
    } else {
        Err(ConnectError::ServerNotThisUser)
    }
}

/// whether the server's user, when it could be read, is the current user.
fn same_user(server: Option<&str>, current: &str) -> bool {
    server.is_some_and(|server| server.eq_ignore_ascii_case(current))
}

fn failed(call: &str, error: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("{call} failed: {error}"))
}

pub(crate) fn current_user_sid() -> io::Result<String> {
    let token = w::HPROCESS::GetCurrentProcess()
        .OpenProcessToken(co::TOKEN::QUERY)
        .map_err(|error| failed("OpenProcessToken", error))?;
    token_user_sid(&token)
}

fn process_user_sid(pid: u32) -> io::Result<String> {
    let process = w::HPROCESS::OpenProcess(co::PROCESS::QUERY_LIMITED_INFORMATION, false, pid)
        .map_err(|error| failed("OpenProcess", error))?;
    let token = process
        .OpenProcessToken(co::TOKEN::QUERY)
        .map_err(|error| failed("OpenProcessToken", error))?;
    token_user_sid(&token)
}

fn token_user_sid(token: &w::HACCESSTOKEN) -> io::Result<String> {
    let information = token
        .GetTokenInformation(co::TOKEN_INFORMATION_CLASS::User)
        .map_err(|error| failed("GetTokenInformation", error))?;
    let w::TokenInfo::User(user) = information else {
        return Err(io::Error::other("the process token has no user"));
    };
    let sid = user
        .User
        .Sid()
        .ok_or_else(|| io::Error::other("the process token's user has no SID"))?;
    w::ConvertSidToStringSid(sid).map_err(|error| failed("ConvertSidToStringSid", error))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use interprocess::os::windows::named_pipe::PipeListenerOptions;
    use tokio::io::AsyncReadExt;

    use super::*;

    /// the server here runs as this user, so a client that runs as another, as this
    /// one is told it does, must send it nothing.
    #[tokio::test]
    async fn a_server_of_another_user_is_refused_and_sent_nothing() {
        let name = format!(r"\\.\pipe\crewshed-client-test-{}", std::process::id());
        let listener = PipeListenerOptions::new()
            .path(OsStr::new(&name))
            .create_tokio_duplex::<pipe_mode::Bytes>()
            .unwrap();
        let (served, connected) = tokio::join!(
            listener.accept(),
            Stream::connect_by_path(OsStr::new(&name))
        );
        let refused = verified(connected.unwrap(), "S-1-5-18");
        assert!(matches!(refused, Err(ConnectError::ServerNotThisUser)));
        // the client's end is gone, so the read ends, with or without an error
        let mut sent = Vec::new();
        let _ = served.unwrap().read_to_end(&mut sent).await;
        assert_eq!(sent, Vec::<u8>::new());
    }

    // the folder a test gives the places is a debug build's
    #[cfg(debug_assertions)]
    #[test]
    fn a_pipe_with_no_free_instance_is_a_core_that_does_not_answer() {
        const PATIENCE: Duration = Duration::from_secs(20);
        let root = format!("crewshed-client-busy-{}", std::process::id());
        let places = Places::for_tests(std::path::Path::new(&root));
        // a runtime of the test's own, to see at its end what is left of it
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let refused = runtime.block_on(async {
            let name = places.control_pipe_name(&current_user_sid().unwrap());
            let _listener = PipeListenerOptions::new()
                .path(OsStr::new(&name))
                .create_tokio_duplex::<pipe_mode::Bytes>()
                .unwrap();
            // takes the one instance, and the listener is never asked to make the next
            let free = Stream::connect_by_path(OsStr::new(&name));
            let _taking = tokio::time::timeout(PATIENCE, free).await.unwrap().unwrap();

            let client = crate::params::ClientInfo {
                kind: "command_line".to_string(),
                name: "test".to_string(),
                version: "0".to_string(),
            };
            let connecting = crate::connection::connect(&places, client);
            tokio::time::timeout(PATIENCE, connecting)
                .await
                .unwrap()
                .err()
        });
        // a runtime waits for its blocking threads, which it cannot cancel
        let started = std::time::Instant::now();
        runtime.shutdown_timeout(PATIENCE);
        assert!(
            started.elapsed() < PATIENCE / 2,
            "the wait for the pipe outlived the attempt"
        );
        assert!(
            matches!(refused, Some(ConnectError::NotAnswering { .. })),
            "{refused:?}"
        );
    }

    #[test]
    fn a_server_is_this_users_only_when_its_user_was_read_and_is_the_same() {
        assert!(same_user(Some("S-1-5-21-1"), "s-1-5-21-1"));
        assert!(!same_user(Some("S-1-5-21-2"), "S-1-5-21-1"));
        assert!(!same_user(None, "S-1-5-21-1"));
    }

    #[test]
    fn the_current_process_is_the_current_user() {
        assert_eq!(
            process_user_sid(std::process::id()).unwrap(),
            current_user_sid().unwrap()
        );
    }
}
