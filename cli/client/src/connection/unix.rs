//! the socket of the channel. the client checks the directory before it connects, so
//! it does not talk to a socket that another user placed.

use std::fs::{self, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

use tokio::net::UnixStream;

use super::ConnectError;
use crate::places::Places;

pub(super) async fn connect(places: &Places) -> Result<UnixStream, ConnectError> {
    let uid = current_uid().map_err(|error| ConnectError::Failed(error.to_string()))?;
    match fs::symlink_metadata(places.channel_directory()) {
        Ok(found) if found.is_dir() && found.uid() == uid && found.mode() & 0o7777 == 0o700 => {}
        Ok(_) => {
            return Err(ConnectError::Failed(format!(
                "{} is not a private directory of the current user",
                places.channel_directory().display()
            )));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(ConnectError::NoCore),
        Err(error) => return Err(ConnectError::Failed(error.to_string())),
    }
    UnixStream::connect(places.socket_path())
        .await
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => ConnectError::NoCore,
            _ => ConnectError::Failed(error.to_string()),
        })
}

/// the current user's ID, read as the owner of a file that this creates in the
/// temporary directory, as `std` has no call for it and `unsafe` is forbidden. the
/// name has a random part and is only ever created new.
fn current_uid() -> io::Result<u32> {
    let mut last = io::Error::other("no name was tried");
    for attempt in 0..8_u32 {
        let path = std::env::temp_dir().join(format!(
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
            Err(error) => return Err(error),
        }
    }
    Err(last)
}
