//! the connection against a core that the test plays on the other end of a stream,
//! with the runtime's clock paused.

use std::pin::Pin;
use std::task::{Context, Poll};

use serde_json::{Value, json};
use tokio::io::{DuplexStream, Lines, ReadBuf, ReadHalf, WriteHalf};
use tokio::time::{Instant, sleep};

use super::*;
use crate::result::Empty;

/// the other end: the lines the client sent, and what the test answers.
struct Core {
    lines: Lines<BufReader<ReadHalf<DuplexStream>>>,
    write: WriteHalf<DuplexStream>,
}

impl Core {
    fn new(stream: DuplexStream) -> Self {
        let (read, write) = tokio::io::split(stream);
        Self {
            lines: BufReader::new(read).lines(),
            write,
        }
    }

    async fn read(&mut self) -> Value {
        let line = self.lines.next_line().await.unwrap().unwrap();
        serde_json::from_str(&line).unwrap()
    }

    async fn send(&mut self, message: Value) {
        let mut line = serde_json::to_vec(&message).unwrap();
        line.push(b'\n');
        self.write.write_all(&line).await.unwrap();
    }

    async fn answer(&mut self, request: &Value, result: Value) {
        self.send(json!({"jsonrpc": "2.0", "id": request["id"], "result": result}))
            .await;
    }

    /// answers the handshake, and gives what the client said in it.
    async fn welcome(&mut self) -> Value {
        let hello = self.read().await;
        self.answer(
            &hello,
            json!({"version": 3, "core_version": "1.2.3", "run_id": "run", "methods": ["core.ping"], "topics": ["state"]}),
        )
        .await;
        hello
    }
}

fn client() -> ClientInfo {
    ClientInfo {
        kind: "command_line".to_string(),
        name: "test".to_string(),
        version: "0".to_string(),
    }
}

async fn connected() -> (Connection, mpsc::UnboundedReceiver<Notification>, Core) {
    let (near, far) = tokio::io::duplex(64 * 1024);
    let mut core = Core::new(far);
    let (connected, _) = tokio::join!(handshake(near, client(), HELLO_WITHIN), core.welcome());
    let (connection, notifications) = connected.unwrap();
    (connection, notifications, core)
}

fn refusal(reason: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32000, "message": "no", "data": {
        "category": "refused", "reason": reason, "retry": "later", "place": null, "next_step": null}}})
}

#[tokio::test(start_paused = true)]
async fn the_handshake_names_version_3_and_the_client() {
    let (near, far) = tokio::io::duplex(64 * 1024);
    let mut core = Core::new(far);
    let (connected, hello) = tokio::join!(handshake(near, client(), HELLO_WITHIN), core.welcome());
    assert_eq!(hello["method"], "core.hello");
    assert_eq!(hello["params"]["versions"], json!([3]));
    assert_eq!(hello["params"]["client"]["kind"], "command_line");
    let (connection, _) = connected.unwrap();
    assert_eq!(connection.hello().core_version, "1.2.3");
}

#[tokio::test(start_paused = true)]
async fn a_shorter_callers_deadline_closes_each_unanswered_handshake() {
    for _ in 0..3 {
        let (near, far) = tokio::io::duplex(4096);
        let mut core = Core::new(far);
        let attempt = timeout(
            Duration::from_millis(1300),
            handshake(near, client(), HELLO_WITHIN),
        );
        let (expired, request) = tokio::join!(attempt, core.read());
        assert!(expired.is_err());
        assert_eq!(request["method"], "core.hello");
        let closed = timeout(Duration::from_secs(1), core.lines.next_line()).await;
        assert!(matches!(closed, Ok(Ok(None))));
    }
}

#[tokio::test(start_paused = true)]
async fn the_time_that_the_connect_takes_is_not_the_handshakes_again() {
    const CONNECTS_AFTER: Duration = Duration::from_millis(1500);
    for (within, over_after) in [
        (Duration::from_secs(2), Duration::from_secs(2)),
        // the handshake has no more than its own time, however much is left
        (Duration::from_secs(30), CONNECTS_AFTER + HELLO_WITHIN),
    ] {
        // the other end stays open and says nothing
        let (near, _far) = tokio::io::duplex(64 * 1024);
        let connecting = async {
            sleep(CONNECTS_AFTER).await;
            Ok(near)
        };
        let began = Instant::now();
        let ended = greet(connecting, |_| Some(7), client(), within).await;
        assert!(
            matches!(ended, Err(ConnectError::NotAnswering { pid: Some(7) })),
            "{ended:?}"
        );
        assert_eq!(began.elapsed(), over_after, "{within:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn an_error_that_answers_no_request_is_the_refusal_of_the_connection() {
    let (near, far) = tokio::io::duplex(64 * 1024);
    let mut core = Core::new(far);
    let refused = async move {
        core.send(refusal("too_many_connections")).await;
        drop(core);
    };
    let (connected, ()) = tokio::join!(handshake(near, client(), HELLO_WITHIN), refused);
    let Err(ConnectError::Refused(error)) = connected else {
        panic!("expected a refusal");
    };
    assert_eq!(error.data.category, crate::error::Category::Refused);
}

#[tokio::test(start_paused = true)]
async fn a_server_that_says_nothing_or_something_else_is_no_core() {
    let (near, _far) = tokio::io::duplex(64 * 1024);
    let started = Instant::now();
    let silent = handshake(near, client(), HELLO_WITHIN).await;
    assert!(matches!(silent, Err(ConnectError::NotAnswering { .. })));
    assert_eq!(started.elapsed(), HELLO_WITHIN);

    // the current GUI's agent answers the handshake with a line of its own protocol
    let (near, far) = tokio::io::duplex(64 * 1024);
    let mut core = Core::new(far);
    let version_2 = async move {
        core.read().await;
        core.send(json!({"type": "error", "error": {"code": "unsupported_protocol"}}))
            .await;
        drop(core);
    };
    let (agent, ()) = tokio::join!(handshake(near, client(), HELLO_WITHIN), version_2);
    assert!(matches!(agent, Err(ConnectError::CurrentGui)));

    let (near, far) = tokio::io::duplex(64 * 1024);
    let mut core = Core::new(far);
    let something = async move {
        core.read().await;
        core.send(json!({"type": 7})).await;
        drop(core);
    };
    let (other, ()) = tokio::join!(handshake(near, client(), HELLO_WITHIN), something);
    assert!(matches!(other, Err(ConnectError::NotProtocol)));
}

#[tokio::test(start_paused = true)]
async fn answers_in_another_order_reach_their_requests_and_notifications_are_read() {
    let (connection, mut notifications, mut core) = connected().await;
    let served = async {
        let first = core.read().await;
        let second = core.read().await;
        core.send(
            json!({"jsonrpc": "2.0", "method": "events.ended", "params": {"subscription": "s1", "reason": "too_large"}}),
        )
        .await;
        core.answer(&second, json!({"n": second["params"]["n"]}))
            .await;
        core.answer(&first, json!({"n": first["params"]["n"]}))
            .await;
    };
    let (n1, n2) = (json!({"n": 1}), json!({"n": 2}));
    let (one, two, ()) = tokio::join!(
        connection.call::<_, Value>("a", &n1),
        connection.call::<_, Value>("b", &n2),
        served
    );
    assert_eq!(one.unwrap()["n"], 1);
    assert_eq!(two.unwrap()["n"], 2);
    assert_eq!(notifications.recv().await.unwrap().method, "events.ended");
}

/// the core keeps a connection that it ends until the client has closed it, so the
/// client closes as soon as it has read the message after which the core does.
#[tokio::test(start_paused = true)]
async fn the_client_closes_after_the_cores_last_message() {
    let ending =
        json!({"jsonrpc": "2.0", "method": "core.ending", "params": {"reason": "stopped"}});
    for last in [ending, refusal("too_slow")] {
        let (connection, mut notifications, mut core) = connected().await;
        core.send(last.clone()).await;
        let closed = timeout(Duration::from_secs(1), core.lines.next_line()).await;
        assert!(matches!(closed, Ok(Ok(None))), "{last}: {closed:?}");
        if last["method"] == "core.ending" {
            assert_eq!(notifications.recv().await.unwrap().method, "core.ending");
        }
        assert!(notifications.recv().await.is_none(), "{last}");
        let after = connection.call::<_, Value>("core.ping", &NoParams {}).await;
        assert!(matches!(after, Err(CallError::Closed)), "{after:?}");
    }

    // before the handshake is answered, every error is the last
    let (near, far) = tokio::io::duplex(64 * 1024);
    let mut core = Core::new(far);
    let mut refused = refusal("invalid_message");
    refused["error"]["code"] = json!(-32600);
    let refusing = async {
        core.read().await;
        core.send(refused).await;
        core.lines.next_line().await
    };
    let started = Instant::now();
    let (connected, closed) = tokio::join!(handshake(near, client(), HELLO_WITHIN), refusing);
    assert!(matches!(connected, Err(ConnectError::Refused(_))));
    assert!(matches!(closed, Ok(None)), "{closed:?}");
    assert_eq!(started.elapsed(), Duration::ZERO);
}

#[tokio::test(start_paused = true)]
async fn an_error_for_a_line_that_the_core_cannot_read_ends_nothing() {
    let (connection, _notifications, mut core) = connected().await;
    for code in [-32700, -32600] {
        let mut unread = refusal("invalid_message");
        unread["error"]["code"] = json!(code);
        core.send(unread).await;
    }
    let (answered, ()) = tokio::join!(
        connection.call::<_, Empty>("core.ping", &NoParams {}),
        async {
            let ping = core.read().await;
            core.answer(&ping, json!({})).await;
        }
    );
    answered.unwrap();
}

#[tokio::test(start_paused = true)]
async fn the_connection_pings_within_every_30_seconds_and_goes_on_when_answered() {
    let (connection, _notifications, mut core) = connected().await;
    let mut last = Instant::now();
    for _ in 0..3 {
        let ping = core.read().await;
        assert_eq!(ping["method"], "core.ping");
        assert!(
            last.elapsed() <= Duration::from_secs(30),
            "{:?}",
            last.elapsed()
        );
        last = Instant::now();
        core.answer(&ping, json!({})).await;
    }
    let (answered, ()) = tokio::join!(
        connection.call::<_, Empty>("core.ping", &NoParams {}),
        async {
            let ping = core.read().await;
            core.answer(&ping, json!({})).await;
        }
    );
    answered.unwrap();
}

#[tokio::test(start_paused = true)]
async fn pings_stay_within_30_seconds_of_each_other_when_the_answers_are_slow() {
    let slow = Duration::from_secs(9);
    let (near, far) = tokio::io::duplex(64 * 1024);
    let mut core = Core::new(far);
    let mut last = Instant::now();
    let (connected, _) = tokio::join!(handshake(near, client(), HELLO_WITHIN), async {
        sleep(slow).await;
        core.welcome().await
    });
    let _connection = connected.unwrap();
    for _ in 0..3 {
        let ping = core.read().await;
        assert!(
            last.elapsed() <= Duration::from_secs(30),
            "{:?}",
            last.elapsed()
        );
        last = Instant::now();
        sleep(slow).await;
        core.answer(&ping, json!({})).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_ping_with_no_answer_in_10_seconds_ends_the_connection() {
    let (connection, mut notifications, mut core) = connected().await;
    let none = json!({});
    let waiting = connection.call::<_, Value>("operations.wait", &none);
    let silent = async {
        core.read().await;
        let ping = core.read().await;
        assert_eq!(ping["method"], "core.ping");
        Instant::now()
    };
    let (waited, pinged) = tokio::join!(waiting, silent);
    assert!(matches!(waited, Err(CallError::Silent)), "{waited:?}");
    assert_eq!(pinged.elapsed(), PING_WITHIN);
    assert!(notifications.recv().await.is_none());
    let after = connection.call::<_, Value>("core.ping", &NoParams {}).await;
    assert!(matches!(after, Err(CallError::Silent)), "{after:?}");
}

#[tokio::test(start_paused = true)]
async fn a_closed_connection_ends_the_calls_that_wait() {
    let (connection, mut notifications, mut core) = connected().await;
    let (waited, ()) = tokio::join!(
        connection.call::<_, Value>("state.get", &NoParams {}),
        async move {
            core.read().await;
            drop(core);
        }
    );
    assert!(matches!(waited, Err(CallError::Closed)), "{waited:?}");
    assert!(notifications.recv().await.is_none());
}

#[tokio::test(start_paused = true)]
async fn a_request_longer_than_the_core_reads_is_not_sent() {
    let (connection, _notifications, mut core) = connected().await;
    let too_long = json!({"text": "x".repeat(MAX_REQUEST_BYTES)});
    let refused = connection.call::<_, Value>("a", &too_long).await;
    assert!(matches!(refused, Err(CallError::TooLong)));
    let (answered, sent) = tokio::join!(connection.call::<_, Value>("b", &NoParams {}), async {
        let request = core.read().await;
        core.answer(&request, json!(1)).await;
        request
    });
    assert_eq!(sent["method"], "b");
    assert_eq!(answered.unwrap(), 1);
}

/// parameters that refuse to be written, in words that repeat what they hold.
struct Unwritable;

impl Serialize for Unwritable {
    fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("ghp_planted cannot be written"))
    }
}

#[tokio::test(start_paused = true)]
async fn parameters_that_cannot_be_written_are_not_sent_and_not_repeated() {
    let (connection, _notifications, mut core) = connected().await;
    let refused = connection.call::<_, Value>("a", &Unwritable).await;
    let Err(error) = refused else {
        panic!("expected an error: {refused:?}");
    };
    assert!(matches!(error, CallError::Unwritable), "{error:?}");
    let said = format!("{error} {error:?}");
    assert!(!said.contains("ghp_planted"), "{said}");
    let (answered, sent) = tokio::join!(connection.call::<_, Value>("b", &NoParams {}), async {
        let request = core.read().await;
        core.answer(&request, json!(1)).await;
        request
    });
    assert_eq!(sent["method"], "b");
    assert_eq!(answered.unwrap(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_dropped_call_leaves_no_entry_behind() {
    let (connection, _notifications, _core) = connected().await;
    let dropped = timeout(
        Duration::from_secs(1),
        connection.call::<_, Value>("a", &NoParams {}),
    )
    .await;
    assert!(dropped.is_err());
    assert!(connection.sender.shared.waiting().answers.is_empty());
}

/// a core of another version answers the handshake with its own, and the caller
/// decides what to ask of it.
#[tokio::test(start_paused = true)]
async fn a_core_of_another_version_is_connected_to_and_says_its_version() {
    let (near, far) = tokio::io::duplex(64 * 1024);
    let mut core = Core::new(far);
    let newer = async {
        let hello = core.read().await;
        core.answer(
            &hello,
            json!({"version": 4, "core_version": "9", "run_id": "run", "methods": [], "topics": []}),
        )
        .await;
        core
    };
    let (connected, _core) = tokio::join!(handshake(near, client(), HELLO_WITHIN), newer);
    assert_eq!(connected.unwrap().0.hello().version, 4);
}

/// what a peer that goes away shows as, from system to system.
const GONE: [io::ErrorKind; 3] = [
    io::ErrorKind::ConnectionReset,
    io::ErrorKind::ConnectionAborted,
    io::ErrorKind::BrokenPipe,
];

#[test]
fn a_connect_whose_peer_goes_away_is_no_core_and_a_refusal_of_access_stays_one() {
    let nothing = [io::ErrorKind::NotFound, io::ErrorKind::ConnectionRefused];
    for kind in GONE.into_iter().chain(nothing) {
        let found = not_connected(&kind.into());
        assert!(matches!(found, ConnectError::NoCore), "{kind:?}: {found:?}");
    }
    let refused = not_connected(&io::ErrorKind::PermissionDenied.into());
    assert!(matches!(refused, ConnectError::Failed(_)), "{refused:?}");
}

/// a stream whose every read and write finds the peer gone.
struct Gone(io::ErrorKind);

impl AsyncRead for Gone {
    fn poll_read(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        _: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Poll::Ready(Err(self.0.into()))
    }
}

impl AsyncWrite for Gone {
    fn poll_write(self: Pin<&mut Self>, _: &mut Context<'_>, _: &[u8]) -> Poll<io::Result<usize>> {
        Poll::Ready(Err(self.0.into()))
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Err(self.0.into()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Err(self.0.into()))
    }
}

#[tokio::test(start_paused = true)]
async fn a_read_and_a_write_that_find_the_peer_gone_end_the_connection() {
    for kind in GONE {
        let ended = handshake(Gone(kind), client(), HELLO_WITHIN).await;
        assert!(matches!(ended, Err(ConnectError::NotProtocol)), "{kind:?}");
    }
}
