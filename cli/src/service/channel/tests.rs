//! the channel with real pipes and sockets under a folder of the test's own, and
//! clients of the client library.

use std::future::poll_fn;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crewshed_client::connection::{ConnectError, Connection, connect};
use crewshed_client::params::{ClientInfo, NoParams};
use crewshed_client::places::Places;
use crewshed_client::result::{CoreStatus, Empty};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};

use super::*;
use crate::agent::connect_raw;
use crate::agent::server::Abandon;
use crate::service::connection::Limits;
use crate::service::testing::{Core, Folder};

fn client() -> ClientInfo {
    ClientInfo {
        kind: "command_line".to_string(),
        name: "test".to_string(),
        version: "1".to_string(),
    }
}

/// a client's places are those where the core takes its lock, opens its channel,
/// works and writes its log.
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
    #[cfg(target_os = "macos")]
    assert_eq!(
        Places::of_this_host().unwrap().folder(),
        Roots::of_this_host().unwrap().config_directory()
    );
    for (places, roots) in pairs {
        // on a test root of unix the folder is the channel's, where on a host the
        // configuration's folder is that too
        if cfg!(windows) {
            assert_eq!(places.folder(), roots.config_directory());
        }
        assert_eq!(places.log_directory(), roots.log_directory());
        #[cfg(unix)]
        {
            assert_eq!(places.lock_file(), roots.lock_file());
            assert_eq!(places.folder(), roots.channel_directory());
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
    let channel = Channel::open(&lock, &roots)
        .unwrap()
        .serve(Arc::clone(&core.shared));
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

/// as while the core reads its configuration: a client is not told that there is no
/// core, and is served once the core accepts.
#[tokio::test]
async fn a_client_that_connects_before_the_core_serves_waits_and_is_served() {
    let folder = Folder::new();
    let roots = Roots::for_tests(folder.path());
    let lock = InstanceLock::acquire(&roots).unwrap();
    let unserved = Channel::open(&lock, &roots).unwrap();
    let core = Core::start(Limits::default());
    let places = Places::for_tests(folder.path());
    // on Windows the pipe has one instance until the core accepts, so the second
    // client waits for another
    let mut both = pin!(async { tokio::join!(connected(&places), connected(&places)) });
    let early = tokio::time::timeout(Duration::from_millis(100), &mut both).await;
    assert!(early.is_err(), "answered before the core served");

    let _channel = unserved.serve(Arc::clone(&core.shared));
    let (first, second) = within("not served", both).await;
    first.unwrap();
    second.unwrap();
}

#[tokio::test]
async fn a_channel_that_is_dropped_before_it_is_served_is_closed() {
    let folder = Folder::new();
    let roots = Roots::for_tests(folder.path());
    let lock = InstanceLock::acquire(&roots).unwrap();
    drop(Channel::open(&lock, &roots).unwrap());
    let places = Places::for_tests(folder.path());
    assert!(matches!(
        within("no answer", connected(&places)).await,
        Err(ConnectError::NoCore)
    ));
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

/// the answers asked for are far more than a socket or a pipe holds, so the core
/// cannot have written them all when the channel closes.
#[tokio::test]
async fn the_channel_closes_while_an_answer_waits_for_a_client_that_does_not_read() {
    let opened = opened(Limits::default());
    let roots = Roots::for_tests(opened._folder.path());
    let Unread { read, asking } = unread_client(&roots).await.expect("no place");
    assert_eq!(opened.channel.counts.open.load(Ordering::SeqCst), 1);

    let started = Instant::now();
    let closing = opened.channel.close(Duration::from_millis(200));
    within("the channel did not close", closing).await;
    assert!(started.elapsed() < Duration::from_secs(5));

    // the close did not wait for the rest of the answers
    let mut lines = BufReader::new(read).lines();
    let mut answered = 0;
    within("not all that was written came", async {
        while let Ok(Some(_)) = lines.next_line().await {
            answered += 1;
        }
    })
    .await;
    assert!(answered > 0 && answered <= TOO_MANY, "{answered}");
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
        // all are seen held within this, on a loaded machine too
        let opened = opened(Limits {
            write: Duration::from_secs(5),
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
    // answers of some 1.4 MB
    const ASKED: usize = 1000;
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

/// how many times a client that does not read asks for the state: answers of some
/// 7 MB, more than any socket or pipe holds.
const TOO_MANY: usize = 5000;

/// a client that reads no more than the test does.
struct Unread<R, W> {
    read: R,
    /// writes the requests, which the core takes only as it can, and then gives the
    /// write half back.
    asking: JoinHandle<W>,
}

/// a client that asks `TOO_MANY` times, once the core has begun to answer it, which
/// says that it has a place; none where the core gives it no place.
async fn unread_client(
    roots: &Roots,
) -> Option<Unread<impl AsyncRead + Unpin + use<>, impl Send + 'static + use<>>> {
    let mut asked = format!(
        "{}\n",
        serde_json::json!({"jsonrpc": "2.0", "id": 0, "method": "core.hello", "params": {"versions": [3], "client": client()}})
    );
    for id in 1..=TOO_MANY {
        asked.push_str(&format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"state.get\"}}\n"
        ));
    }
    // on Windows a connection that is closed at once can fail here
    let stream = within("no channel", connect_raw(roots)).await.ok()?;
    let (mut read, mut write) = split(stream);
    let asking = tokio::spawn(async move {
        let _ = write.write_all(asked.as_bytes()).await;
        // so that a drop does not wait on Windows for the core to read
        write.abandon();
        write
    });
    within("nothing was said", read.read_u8()).await.ok()?;
    Some(Unread { read, asking })
}

/// closes both ends of the clients.
async fn close<R, W>(clients: Vec<Unread<R, W>>) {
    for Unread { read, asking } in clients {
        asking.abort();
        let _ = asking.await;
        drop(read);
    }
}

/// waits until `true_now` says so.
async fn until(what: &str, mut true_now: impl FnMut() -> bool) {
    within(what, async {
        while !true_now() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
}

/// clients that read nothing have no more than the 32 places and the 32 refusals, and
/// give them back when they close. on Windows a write that is under way keeps its
/// place past the time limit; elsewhere the limit here is longer than the test, so
/// that each stays where it is.
#[tokio::test]
async fn clients_that_never_read_never_pass_32_places_and_32_refusals() {
    let most = Limits::default().connections;
    let opened = opened(Limits {
        write: Duration::from_secs(if cfg!(windows) { 1 } else { 600 }),
        ..Limits::default()
    });
    let roots = Roots::for_tests(opened._folder.path());
    // a session holds the core's shared part until it ends
    let unused = Arc::strong_count(&opened.core.shared);
    let counts = &opened.channel.counts;
    let counted = || {
        (
            counts.open.load(Ordering::SeqCst),
            counts.refused.load(Ordering::SeqCst),
        )
    };
    let mut silent = Vec::new();
    for _ in 0..most {
        silent.extend(unread_client(&roots).await);
    }
    assert_eq!((silent.len(), counted()), (most, (most, 0)));
    for _ in 0..most + 8 {
        silent.extend(unread_client(&roots).await);
        let (open, refused) = counted();
        assert!(open == most && refused <= most, "{open} {refused}");
    }
    if cfg!(windows) {
        until("not all are past the limit", || {
            Arc::strong_count(&opened.core.shared) == unused && counted() == (most, 0)
        })
        .await;
        let refused = within("no answer", connected(&opened.places)).await;
        assert!(
            matches!(refused, Err(ConnectError::Refused(_))),
            "{refused:?}"
        );
    } else {
        assert_eq!((silent.len(), counted()), (2 * most, (most, most)));
    }
    close(silent).await;
    until("places not given back", || counted() == (0, 0)).await;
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
        let unused = Arc::strong_count(&opened.core.shared);
        let roots = Roots::for_tests(opened._folder.path());
        let silent = unread_client(&roots).await.expect("no place");
        // the session ends at the limit. on Windows the place stays with the write
        until("no end at the limit", || {
            Arc::strong_count(&opened.core.shared) == unused
        })
        .await;
        let open = || opened.channel.counts.open.load(Ordering::SeqCst);
        if cfg!(windows) {
            assert_eq!(open(), 1);
        } else {
            until("the place was not given back", || open() == 0).await;
        }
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
    drop(silent);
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
