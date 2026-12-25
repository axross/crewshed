//! the channel with real pipes and sockets under a folder of the test's own, and
//! clients of the client library.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crewshed_client::connection::{ConnectError, Connection, connect};
use crewshed_client::params::{ClientInfo, NoParams};
use crewshed_client::places::Places;
use crewshed_client::result::{CoreStatus, Empty};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::*;
use crate::agent::connect_raw;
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

/// the answers asked for are far more than a socket or a pipe holds, so the core's
/// write to this client is still under way when the channel closes.
#[tokio::test]
async fn the_channel_closes_while_an_answer_waits_for_a_client_that_does_not_read() {
    const ASKED: usize = 5000;
    let opened = opened(Limits::default());
    let stream = connect_raw(&Roots::for_tests(opened._folder.path()))
        .await
        .unwrap();
    let (read, mut write) = tokio::io::split(stream);
    let asking = tokio::spawn(async move {
        let mut lines = format!(
            "{}\n",
            serde_json::json!({"jsonrpc": "2.0", "id": 0, "method": "core.hello", "params": {"versions": [3], "client": client()}})
        );
        for id in 1..=ASKED {
            lines.push_str(&format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"state.get\"}}\n"
            ));
        }
        // the core stops reading once its write waits, so this can wait too. the
        // write half stays open for as long as the task lives.
        let _ = write.write_all(lines.as_bytes()).await;
        std::future::pending::<()>().await;
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(opened.channel.counts.open.load(Ordering::SeqCst), 1);

    let started = Instant::now();
    opened.channel.close(Duration::from_millis(200)).await;
    assert!(started.elapsed() < Duration::from_secs(5));

    // the close did not wait for the rest of the answers
    let mut lines = BufReader::new(read).lines();
    let mut answered = 0;
    while let Ok(Some(_)) = lines.next_line().await {
        answered += 1;
    }
    assert!(answered > 0 && answered <= ASKED, "{answered}");
    asking.abort();
}

/// how long a wait of the tests below may take before it fails.
const PATIENCE: Duration = Duration::from_secs(20);

async fn within<F: Future>(what: &str, future: F) -> F::Output {
    tokio::time::timeout(PATIENCE, future).await.expect(what)
}

#[test]
fn clients_that_never_read_are_closed_at_the_limit_and_hold_no_thread() {
    const SERVED: usize = 3;
    // a runtime of the test's own, to see at its end what is left of it
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let silent = runtime.block_on(async {
        let opened = opened(Limits {
            write: Duration::from_secs(2),
            connections: SERVED,
            ..Limits::default()
        });
        let roots = Roots::for_tests(opened._folder.path());
        let counts = &opened.channel.counts;
        let counted = || {
            (
                counts.open.load(Ordering::SeqCst),
                counts.refused.load(Ordering::SeqCst),
            )
        };
        let reach = async |wanted: (usize, usize)| {
            while counted() != wanted {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        // each is told why it is closed, the last that there are too many, and none
        // reads that
        let mut silent = Vec::new();
        for _ in 0..=SERVED {
            let mut stream = within("no channel", connect_raw(&roots)).await.unwrap();
            within("not written", stream.write_all(b"no request\n"))
                .await
                .unwrap();
            silent.push(stream);
        }
        within("not all are held", reach((SERVED, 1))).await;
        within("not all are closed", reach((0, 0))).await;
        within("no new connection", connected(&opened.places))
            .await
            .unwrap();
        silent
    });
    // a runtime waits for its blocking threads, which it cannot cancel
    let started = std::time::Instant::now();
    runtime.shutdown_timeout(PATIENCE);
    assert!(
        started.elapsed() < PATIENCE / 2,
        "a thread waits for a client that does not read"
    );
    drop(silent);
}

/// the last message comes after more answers than a socket or a pipe holds, and a
/// client that begins to read late, but in time, gets all of it.
#[tokio::test]
async fn a_client_that_reads_in_time_gets_everything_up_to_the_last_message() {
    const ASKED: usize = 200;
    let opened = opened(Limits::default());
    let roots = Roots::for_tests(opened._folder.path());
    let stream = within("no channel", connect_raw(&roots)).await.unwrap();
    let (read, mut write) = tokio::io::split(stream);
    let mut asked = format!(
        "{}\n",
        serde_json::json!({"jsonrpc": "2.0", "id": 0, "method": "core.hello", "params": {"versions": [3], "client": client()}})
    );
    for id in 1..=ASKED {
        asked.push_str(&format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"state.get\"}}\n"
        ));
    }
    asked
        .push_str("{\"jsonrpc\":\"2.0\",\"id\":\"stop\",\"method\":\"core.stop\",\"params\":{}}\n");
    let reading = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let mut lines = BufReader::new(read).lines();
        let mut said = Vec::new();
        loop {
            let line = lines.next_line().await.unwrap().expect("closed too early");
            let message: serde_json::Value = serde_json::from_str(&line).unwrap();
            let last = message["method"] == "core.ending";
            said.push(message);
            if last {
                return said;
            }
        }
    };
    let (written, said) = within("not all was read", async {
        tokio::join!(write.write_all(asked.as_bytes()), reading)
    })
    .await;
    written.unwrap();
    assert_eq!(said.len(), ASKED + 3);
}

#[test]
fn past_32_served_and_32_being_refused_a_connection_gets_no_place() {
    let counts = Arc::new(Counts::default());
    let most = Limits::default().connections;
    let take = || Place::take(&counts, most);
    let mut served: Vec<Place> = (0..32).map_while(|_| take()).collect();
    assert!(served.len() == 32 && served.iter().all(Place::served));
    let mut refused: Vec<Place> = (0..32).map_while(|_| take()).collect();
    assert!(refused.len() == 32 && !refused.iter().any(Place::served));
    assert!(take().is_none());

    // a place that is given back is taken again, in its own count
    refused.pop();
    refused.extend(take());
    assert!(refused.len() == 32 && !refused.iter().any(Place::served));
    served.pop();
    served.extend(take());
    assert!(served.len() == 32 && served.iter().all(Place::served));
    assert!(take().is_none());
}
