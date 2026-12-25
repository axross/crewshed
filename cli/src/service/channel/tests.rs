//! the channel with real pipes and sockets under a folder of the test's own, and
//! clients of the client library.

use std::future::poll_fn;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crewshed_client::connection::{ConnectError, Connection, connect};
use crewshed_client::params::{ClientInfo, NoParams};
use crewshed_client::places::Places;
use crewshed_client::result::{CoreStatus, Empty};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

use super::*;
use crate::agent::server::Abandon;
use crate::agent::{RawStream, connect_raw};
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

/// the empty write that says whether a write is still under way waits for no peer of
/// its own, and waits for a write that does not fit a pipe until it is read.
#[tokio::test]
async fn a_write_half_is_settled_once_nothing_that_it_wrote_is_under_way() {
    let folder = Folder::new();
    let roots = Roots::for_tests(folder.path());
    let _lock = InstanceLock::acquire(&roots).unwrap();
    let mut listener = Listener::open(&roots).unwrap();
    let (client, accepted) = within("no connection", async {
        tokio::join!(connect_raw(&roots), listener.accept())
    })
    .await;
    let mut client = client.unwrap();
    let (_read, mut write) = split(accepted.unwrap());

    within("not taken", write.write_all(b"small\n"))
        .await
        .unwrap();
    // the second waits for the empty write of the first, with nothing read
    for _ in 0..2 {
        within("not settled", poll_fn(|cx| write.poll_settled(cx))).await;
    }

    // only a pipe takes a write that it has no room for
    if cfg!(windows) {
        let large = vec![b'x'; 64 * 1024];
        within("not taken", write.write_all(&large)).await.unwrap();
        let settled = poll_fn(|cx| write.poll_settled(cx));
        let early = tokio::time::timeout(Duration::from_millis(500), settled).await;
        assert!(early.is_err(), "settled with nothing read");

        // a reader of a pipe can be given an empty write as a read of nothing, which
        // is not the end here
        let mut left = b"small\n".len() + large.len();
        within("not read", async {
            let mut read = vec![0; 8 * 1024];
            while left > 0 {
                left = left.saturating_sub(client.read(&mut read).await.unwrap());
            }
        })
        .await;
        within("not settled", poll_fn(|cx| write.poll_settled(cx))).await;
    }
    write.abandon();
}

/// a client that asks for more than a socket or a pipe holds, and reads none of it;
/// none where the core has closed it before the connection could be checked.
async fn unread_client(roots: &Roots) -> Option<RawStream> {
    let mut asked = format!(
        "{}\n",
        serde_json::json!({"jsonrpc": "2.0", "id": 0, "method": "core.hello", "params": {"versions": [3], "client": client()}})
    );
    for id in 1..=60 {
        asked.push_str(&format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"state.get\"}}\n"
        ));
    }
    let mut stream = within("no channel", connect_raw(roots)).await.ok()?;
    // a connection past both limits is closed at once, and may not take it
    let _ = within("not written", stream.write_all(asked.as_bytes())).await;
    Some(stream)
}

/// closes the ends of clients at once.
fn close(clients: Vec<RawStream>) {
    // on Windows the pipe crate otherwise keeps an end open until the core has read
    // all that was written to it
    #[cfg(windows)]
    {
        for stream in &clients {
            stream.assume_flushed();
        }
    }
    drop(clients);
}

/// clients that read nothing of more than a socket or a pipe holds never have more
/// than the places there are. on Windows they keep them until they close, since the
/// write that waits for them keeps the pipe; elsewhere the time limit ends them.
#[tokio::test]
async fn clients_that_never_read_never_pass_32_places_and_32_refusals() {
    let most = Limits::default().connections;
    let opened = opened(Limits {
        write: Duration::from_secs(1),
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
    let mut silent = Vec::new();
    for _ in 0..2 * most + 8 {
        silent.extend(unread_client(&roots).await);
        let (open, refused) = counted();
        assert!(open <= most && refused <= most, "{open} {refused}");
    }
    // past the limit and the time for a last word
    tokio::time::sleep(Duration::from_secs(4)).await;
    let held = if cfg!(windows) { most } else { 0 };
    within("not the places that are held", async {
        while counted() != (held, 0) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    if cfg!(windows) {
        let refused = within("no answer", connected(&opened.places)).await;
        assert!(
            matches!(refused, Err(ConnectError::Refused(_))),
            "{refused:?}"
        );
    }
    close(silent);
    within("places not given back", async {
        while counted() != (0, 0) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    within("no new connection", connected(&opened.places))
        .await
        .unwrap();
}

#[test]
fn a_stop_ends_while_a_client_that_never_reads_is_held() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let silent = runtime.block_on(async {
        let opened = opened(Limits {
            write: Duration::from_secs(1),
            ..Limits::default()
        });
        let silent = unread_client(&Roots::for_tests(opened._folder.path()))
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_secs(4)).await;
        let held = usize::from(cfg!(windows));
        assert_eq!(opened.channel.counts.open.load(Ordering::SeqCst), held);
        let closing = opened.channel.close(Duration::from_millis(500));
        within("the channel did not close", closing).await;
        silent
    });
    let started = std::time::Instant::now();
    runtime.shutdown_timeout(PATIENCE);
    assert!(
        started.elapsed() < PATIENCE / 2,
        "the runtime waits for a client that does not read"
    );
    close(vec![silent]);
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
