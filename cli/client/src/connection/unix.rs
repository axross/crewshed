//! the socket of the channel. the client checks the directory before it connects, so
//! it does not talk to a socket that another user placed.

#[cfg(not(target_os = "macos"))]
use std::fs::{self, OpenOptions};
#[cfg(not(target_os = "macos"))]
use std::hash::{BuildHasher, RandomState};
use std::io;
#[cfg(not(target_os = "macos"))]
use std::os::unix::fs::MetadataExt;
#[cfg(not(target_os = "macos"))]
use std::os::unix::fs::OpenOptionsExt;

use tokio::net::UnixStream;

use super::ConnectError;
use crate::lock::require_private;
use crate::places::Places;

/// the process at the other end, where the system tells it.
pub(super) fn server_pid(stream: &UnixStream) -> Option<u32> {
    let pid = stream.peer_cred().ok()?.pid()?;
    u32::try_from(pid).ok()
}

pub(super) async fn connect(places: &Places) -> Result<UnixStream, ConnectError> {
    let uid = current_uid().map_err(|error| ConnectError::Failed(error.to_string()))?;
    require_private(places.channel_directory(), uid).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => ConnectError::NoCore,
        _ => ConnectError::Failed(error.to_string()),
    })?;
    UnixStream::connect(places.socket_path())
        .await
        .map_err(|error| super::not_connected(&error))
}

/// the current user's ID, from the account's entry.
#[cfg(target_os = "macos")]
pub(crate) fn current_uid() -> io::Result<u32> {
    crate::account::of_this_user().map(|account| account.uid)
}

/// the current user's ID, read as the owner of a file that this creates in the
/// temporary directory, as `std` has no call for it and `unsafe` is forbidden. the
/// name has a random part and is only ever created new. Linux, which is no supported
/// host, has no other way here.
#[cfg(not(target_os = "macos"))]
pub(crate) fn current_uid() -> io::Result<u32> {
    let directory = std::env::temp_dir();
    let unusable = |error: io::Error| {
        io::Error::new(
            error.kind(),
            format!(
                "the temporary folder {} cannot be used: {error}",
                directory.display()
            ),
        )
    };
    let mut last = io::Error::other("no name was tried");
    for attempt in 0..8_u32 {
        let path = directory.join(format!(
            ".crewshed-uid-{}-{:016x}",
            std::process::id(),
            RandomState::new().hash_one(attempt)
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(file) => {
                let uid = file.metadata().map(|metadata| metadata.uid());
                drop(file);
                let _ = fs::remove_file(&path);
                return uid;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => last = error,
            Err(error) => return Err(unusable(error)),
        }
    }
    Err(unusable(last))
}

// the folder a test gives the places is a debug build's
#[cfg(test)]
#[cfg(debug_assertions)]
mod tests {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;

    use super::*;

    #[tokio::test]
    async fn a_socket_in_a_directory_that_others_reach_is_not_connected_to() {
        let root = std::env::temp_dir().join(format!("crewshed-client-dir-{}", std::process::id()));
        let places = Places::for_tests(&root);
        fs::create_dir_all(places.channel_directory()).unwrap();
        fs::set_permissions(places.channel_directory(), Permissions::from_mode(0o700)).unwrap();
        let listener = UnixListener::bind(places.socket_path()).unwrap();
        listener.set_nonblocking(true).unwrap();
        connect(&places).await.unwrap();
        listener.accept().unwrap();

        fs::set_permissions(places.channel_directory(), Permissions::from_mode(0o750)).unwrap();
        let refused = connect(&places).await;
        let none = listener.accept();
        fs::remove_dir_all(&root).unwrap();
        assert!(
            matches!(refused, Err(ConnectError::Failed(_))),
            "{refused:?}"
        );
        assert!(none.is_err(), "the client connected");
    }
}
