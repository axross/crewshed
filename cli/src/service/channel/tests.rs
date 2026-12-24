//! the channel with real pipes and sockets under a folder of the test's own, and
//! clients of the client library.

use std::sync::Arc;
use std::time::Duration;

use crewshed_client::connection::{ConnectError, Connection, connect};
use crewshed_client::params::{ClientInfo, NoParams};
use crewshed_client::places::Places;
use crewshed_client::result::{CoreStatus, Empty};

use super::*;
use crate::service::connection::Limits;
use crate::service::testing::{Core, Folder};

fn client() -> ClientInfo {
    ClientInfo {
        kind: "command_line".to_string(),
        name: "test".to_string(),
        version: "1".to_string(),
    }
}

/// a client's places are those where the core takes its lock and opens its channel.
#[test]
fn the_client_and_the_core_name_the_lock_and_the_channel_alike() {
    let folder = Folder::new();
    let pairs = [
        (
            Places::for_tests(folder.path()),
            Roots::for_tests(folder.path()),
        ),
        #[cfg(any(windows, target_os = "macos"))]
        (
            Places::of_this_host().unwrap(),
            Roots::of_this_host().unwrap(),
        ),
    ];
    for (places, roots) in pairs {
        #[cfg(unix)]
        {
            assert_eq!(places.lock_file(), roots.lock_file());
            assert_eq!(places.channel_directory(), roots.channel_directory());
            assert_eq!(places.socket_path(), roots.socket_path());
        }
        #[cfg(windows)]
        {
            assert_eq!(places.lock_pipe_name(), roots.lock_pipe_name());
            assert_eq!(
                places.control_pipe_name("S-1-5-21-1"),
                roots.control_pipe_name("S-1-5-21-1")
            );
        }
    }
}

/// a core with its channel open under a folder of its own.
struct Opened {
    core: Core,
    channel: Channel,
    places: Places,
    _lock: InstanceLock,
    _folder: Folder,
}

fn opened(limits: Limits) -> Opened {
    let folder = Folder::new();
    let roots = Roots::for_tests(folder.path());
    let lock = InstanceLock::acquire(&roots).unwrap();
    let core = Core::start(limits);
    let channel = Channel::open(&lock, &roots, Arc::clone(&core.shared)).unwrap();
    Opened {
        core,
        channel,
        places: Places::for_tests(folder.path()),
        _lock: lock,
        _folder: folder,
    }
}

async fn connected(places: &Places) -> Result<Connection, ConnectError> {
    connect(places, client())
        .await
        .map(|(connection, _)| connection)
}

#[tokio::test]
async fn a_client_of_the_library_is_served_over_the_channel() {
    let Opened {
        core,
        channel,
        places,
        _lock,
        _folder,
    } = opened(Limits::default());
    let (connection, mut notifications) = connect(&places, client()).await.unwrap();
    let _: Empty = connection.call("core.ping", &NoParams {}).await.unwrap();
    let status: CoreStatus = connection.call("core.status", &NoParams {}).await.unwrap();
    assert_eq!(status.run_id, connection.hello().run_id);
    let stopped: serde_json::Value = connection
        .call("core.stop", &serde_json::json!({}))
        .await
        .unwrap();
    assert_eq!(stopped["operation"]["state"], "succeeded");
    let ending = notifications.recv().await.unwrap();
    assert_eq!(ending.method, "core.ending");
    core.ended.await.unwrap();
    channel.close(Duration::from_secs(5)).await;
    assert!(matches!(
        connect(&places, client()).await,
        Err(ConnectError::NoCore)
    ));
}

#[tokio::test]
async fn the_core_serves_32_connections_and_tells_the_next_one() {
    let opened = opened(Limits::default());
    let mut held = Vec::new();
    for _ in 0..32 {
        held.push(connected(&opened.places).await.unwrap());
    }
    let Err(ConnectError::Refused(error)) = connected(&opened.places).await else {
        panic!("the 33rd connection was served");
    };
    assert_eq!(
        error.data.reason,
        crewshed_client::error::ReasonCode::TooManyConnections.into()
    );
    // one that goes makes room
    held.pop();
    let deadline = Instant::now() + Duration::from_secs(10);
    while connected(&opened.places).await.is_err() {
        assert!(Instant::now() < deadline, "the place was not given back");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// a client that reads nothing does not keep the core from closing its channel.
#[tokio::test]
async fn the_channel_closes_although_a_client_reads_nothing() {
    let opened = opened(Limits::default());
    let _held = connected(&opened.places).await.unwrap();
    let started = Instant::now();
    opened.channel.close(Duration::from_millis(200)).await;
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(connected(&opened.places).await.is_err());
}
