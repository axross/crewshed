//! a connection to a core that runs: it reaches the channel, on Windows checks
//! before it sends a byte that the server runs as the current user, does the
//! handshake, sends requests, pings, and reads the notifications. finding and starting
//! a core are [`crate::find`]'s.

#[cfg(unix)]
pub(crate) mod unix;
#[cfg(windows)]
pub(crate) mod windows;

use std::collections::HashMap;
use std::fmt;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep_until, timeout};

use crate::VERSION;
use crate::envelope::{Id, JsonRpc, Notification, Outcome, Request, Response};
use crate::error::{RpcError, code};
use crate::event;
use crate::params::{ClientInfo, HelloParams, NoParams};
use crate::places::Places;
use crate::result::Hello;

#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

/// how long a connection attempt waits for a channel that is there to take it. where
/// there is no channel, the attempt fails at once.
const CONNECT_WITHIN: Duration = Duration::from_secs(2);

/// how long a core may take to answer the handshake.
pub const HELLO_WITHIN: Duration = Duration::from_secs(10);

/// the time from one ping to the next, the first being counted from the handshake's
/// request, so that a slow answer does not take it over the protocol's 30 seconds.
pub const PING_EVERY: Duration = Duration::from_secs(25);

/// how long a ping may wait for its answer before the connection is dead.
pub const PING_WITHIN: Duration = Duration::from_secs(10);

/// the most bytes of a message to the core, its line break included.
pub const MAX_REQUEST_BYTES: usize = 4 * 1024 * 1024;

/// the most bytes of a message from the core, its line break included.
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// why there is no connection.
#[derive(Debug)]
pub enum ConnectError {
    /// nothing listens on the channel.
    NoCore,
    /// the server of the pipe does not run as the current user, or its user could
    /// not be read. nothing was sent to it.
    ServerNotThisUser,
    /// the channel is there, and the core did not take the connection or answer the
    /// handshake in time. the process that serves the channel is named where the
    /// system tells it.
    NotAnswering { pid: Option<u32> },
    /// the agent of the current GUI serves the channel: a build of the Crewshed app
    /// runs.
    CurrentGui,
    /// the core refused the handshake.
    Refused(Box<RpcError>),
    /// what answered does not speak this protocol.
    NotProtocol,
    /// the system refused the connection, in its words.
    Failed(String),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCore => f.write_str("no core is running"),
            Self::ServerNotThisUser => {
                f.write_str("the server of the channel does not run as the current user")
            }
            Self::NotAnswering { .. } => f.write_str("the core does not answer"),
            Self::CurrentGui => f.write_str("the agent of the Crewshed app serves the channel"),
            Self::Refused(error) => write!(f, "the core refused: {}", error.message),
            Self::NotProtocol => f.write_str("what answers on the channel is not a core"),
            Self::Failed(why) => write!(f, "the channel cannot be reached: {why}"),
        }
    }
}

impl std::error::Error for ConnectError {}

/// what a connect that the system did not make means. a peer that goes away at that
/// moment shows as one of several errors, from system to system: Linux resets a
/// connection that still waits when its listener closes. that is no core to reach,
/// and no refusal of access. a read and a write take any error as the connection's
/// end.
fn not_connected(error: &io::Error) -> ConnectError {
    use io::ErrorKind as Kind;
    match error.kind() {
        Kind::NotFound
        | Kind::ConnectionRefused
        | Kind::ConnectionReset
        | Kind::ConnectionAborted
        | Kind::BrokenPipe => ConnectError::NoCore,
        _ => ConnectError::Failed(error.to_string()),
    }
}

/// why a request has no result.
#[derive(Debug)]
pub enum CallError {
    /// the core answered with an error.
    Core(Box<RpcError>),
    /// the connection ended before the answer, which says nothing about the request.
    Closed,
    /// the core did not answer a ping, so the connection is dead.
    Silent,
    /// the request is longer than the core reads; nothing was sent.
    TooLong,
    /// the parameters cannot be written as JSON; nothing was sent.
    Unwritable,
    /// the answer is not what the method answers.
    BadAnswer,
}

impl fmt::Display for CallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Core(error) => f.write_str(&error.message),
            Self::Closed => f.write_str("the connection to the core ended"),
            Self::Silent => f.write_str("the core does not answer"),
            Self::TooLong => f.write_str("the request is longer than the core reads"),
            Self::Unwritable => f.write_str("the request's parameters cannot be written as JSON"),
            Self::BadAnswer => f.write_str("the core's answer cannot be read"),
        }
    }
}

impl std::error::Error for CallError {}

/// the requests that wait, and why the connection ended once it has.
#[derive(Default)]
struct Waiting {
    answers: HashMap<u64, oneshot::Sender<Outcome>>,
    silent: bool,
    closed: bool,
    /// an error that answered no request, which says why the core closes.
    unasked: Option<Box<RpcError>>,
    /// the line that answered was one of the current GUI's agent.
    agent: bool,
}

#[derive(Default)]
struct Shared {
    waiting: Mutex<Waiting>,
}

impl Shared {
    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// ends the connection: every waiting request fails, and no more are taken.
    fn close(&self, silent: bool) {
        let mut waiting = self.waiting();
        waiting.closed = true;
        waiting.silent |= silent;
        waiting.answers.clear();
    }

    fn ended(&self) -> CallError {
        if self.waiting().silent {
            CallError::Silent
        } else {
            CallError::Closed
        }
    }
}

/// what sends requests: the calls of a connection and its pings.
#[derive(Clone)]
struct Sender {
    shared: Arc<Shared>,
    lines: mpsc::UnboundedSender<Vec<u8>>,
    next_id: Arc<std::sync::atomic::AtomicU64>,
}

impl Sender {
    async fn call(&self, method: &str, params: Value) -> Result<Value, CallError> {
        let id = self
            .next_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let request = Request {
            jsonrpc: JsonRpc::V2,
            id: Some(Id::Number(id.into())),
            method: method.to_string(),
            params: Some(params),
        };
        let mut line = serde_json::to_vec(&request).map_err(|_| CallError::Unwritable)?;
        line.push(b'\n');
        if line.len() > MAX_REQUEST_BYTES {
            return Err(CallError::TooLong);
        }
        let (answer, answered) = oneshot::channel();
        {
            let mut waiting = self.shared.waiting();
            if waiting.closed {
                drop(waiting);
                return Err(self.shared.ended());
            }
            waiting.answers.insert(id, answer);
        }
        // a call that is dropped leaves no entry behind
        let _forget = Forget {
            shared: &self.shared,
            id,
        };
        if self.lines.send(line).is_err() {
            return Err(self.shared.ended());
        }
        match answered.await {
            Ok(Outcome::Result(result)) => Ok(result),
            Ok(Outcome::Error(error)) => Err(CallError::Core(error)),
            Err(_) => Err(self.shared.ended()),
        }
    }
}

struct Forget<'a> {
    shared: &'a Shared,
    id: u64,
}

impl Drop for Forget<'_> {
    fn drop(&mut self) {
        self.shared.waiting().answers.remove(&self.id);
    }
}

/// a connection that has done its handshake. it pings by itself; dropping it closes
/// it.
pub struct Connection {
    hello: Hello,
    sender: Sender,
    _tasks: Tasks,
}

impl fmt::Debug for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection")
            .field("run_id", &self.hello.run_id)
            .finish_non_exhaustive()
    }
}

// Own the stream halves even while a caller can cancel core.hello.
struct Tasks {
    writing: JoinHandle<()>,
    reading: JoinHandle<()>,
    pinging: Option<JoinHandle<()>>,
}

impl Drop for Tasks {
    fn drop(&mut self) {
        self.writing.abort();
        self.reading.abort();
        if let Some(pinging) = &self.pinging {
            pinging.abort();
        }
    }
}

impl Connection {
    /// what the core answered to the handshake.
    #[must_use]
    pub fn hello(&self) -> &Hello {
        &self.hello
    }

    /// sends `method` with `params` and reads its result. it waits as long as the
    /// core takes: a core that stops answering pings ends the connection, and the
    /// call with it.
    ///
    /// # Errors
    ///
    /// the core's error, a connection that ended, or an answer that cannot be read.
    pub async fn call<P: Serialize, R: DeserializeOwned>(
        &self,
        method: &str,
        params: &P,
    ) -> Result<R, CallError> {
        // the serializer's own words can repeat the parameters, so they are dropped
        let params = serde_json::to_value(params).map_err(|_| CallError::Unwritable)?;
        let result = self.sender.call(method, params).await?;
        serde_json::from_value(result).map_err(|_| CallError::BadAnswer)
    }
}

/// connects to the core at `places` and does the handshake as `client`. the second
/// value gives the notifications, and ends when the connection does.
///
/// # Errors
///
/// no core to reach, a server of another user, or a handshake that fails.
pub async fn connect(
    places: &Places,
    client: ClientInfo,
) -> Result<(Connection, mpsc::UnboundedReceiver<Notification>), ConnectError> {
    connect_within(places, client, CONNECT_WITHIN + HELLO_WITHIN).await
}

/// [`connect`] by a caller that may have less time than a core may take to answer:
/// the connect and the handshake are over within `within`, taken together.
pub(crate) async fn connect_within(
    places: &Places,
    client: ClientInfo,
    within: Duration,
) -> Result<(Connection, mpsc::UnboundedReceiver<Notification>), ConnectError> {
    greet(
        platform::connect(places),
        platform::server_pid,
        client,
        within,
    )
    .await
}

/// does the handshake on the stream that `connecting` gives, both by one deadline,
/// `within` from now. neither takes longer than it may by itself.
async fn greet<S>(
    connecting: impl Future<Output = Result<S, ConnectError>>,
    server_pid: fn(&S) -> Option<u32>,
    client: ClientInfo,
    within: Duration,
) -> Result<(Connection, mpsc::UnboundedReceiver<Notification>), ConnectError>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let until = Instant::now() + within;
    let stream = timeout(CONNECT_WITHIN.min(within), connecting)
        .await
        .map_err(|_| ConnectError::NotAnswering { pid: None })??;
    let pid = server_pid(&stream);
    let within = until
        .saturating_duration_since(Instant::now())
        .min(HELLO_WITHIN);
    handshake(stream, client, within)
        .await
        .map_err(|error| match error {
            ConnectError::NotAnswering { .. } => ConnectError::NotAnswering { pid },
            other => other,
        })
}

async fn handshake<S>(
    stream: S,
    client: ClientInfo,
    within: Duration,
) -> Result<(Connection, mpsc::UnboundedReceiver<Notification>), ConnectError>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (read, write) = tokio::io::split(stream);
    let shared = Arc::new(Shared::default());
    let (lines, queued) = mpsc::unbounded_channel();
    let (notifications, receiver) = mpsc::unbounded_channel();
    let (open, ended) = oneshot::channel();
    let writing = tokio::spawn(write_lines(write, queued, ended));
    let reading = tokio::spawn(read_messages(
        BufReader::new(read),
        Arc::clone(&shared),
        notifications,
        open,
    ));
    let mut tasks = Tasks {
        writing,
        reading,
        pinging: None,
    };
    let sender = Sender {
        shared: Arc::clone(&shared),
        lines,
        next_id: Arc::new(std::sync::atomic::AtomicU64::new(1)),
    };
    let params = HelloParams {
        versions: vec![VERSION],
        client,
    };
    let params = serde_json::to_value(&params).unwrap_or_default();
    let asked = Instant::now();
    let answered = timeout(within, sender.call("core.hello", params)).await;
    let (unasked, agent) = {
        let mut waiting = shared.waiting();
        (waiting.unasked.take(), waiting.agent)
    };
    let hello = match answered {
        _ if agent => Err(ConnectError::CurrentGui),
        Err(_) => Err(ConnectError::NotAnswering { pid: None }),
        Ok(Err(CallError::Core(error))) => Err(ConnectError::Refused(error)),
        Ok(Err(_)) => Err(unasked.map_or(ConnectError::NotProtocol, ConnectError::Refused)),
        Ok(Ok(result)) => {
            serde_json::from_value::<Hello>(result).map_err(|_| ConnectError::NotProtocol)
        }
    }?;
    tasks.pinging = Some(tokio::spawn(ping(
        sender.clone(),
        asked + PING_EVERY,
        tasks.writing.abort_handle(),
        tasks.reading.abort_handle(),
    )));
    let connection = Connection {
        hello,
        sender,
        _tasks: tasks,
    };
    Ok((connection, receiver))
}

/// pings at every interval, and ends the connection when an answer does not come.
async fn ping(
    sender: Sender,
    mut due: Instant,
    writing: tokio::task::AbortHandle,
    reading: tokio::task::AbortHandle,
) {
    let none = serde_json::to_value(NoParams {}).unwrap_or_default();
    loop {
        sleep_until(due).await;
        due = Instant::now() + PING_EVERY;
        match timeout(PING_WITHIN, sender.call("core.ping", none.clone())).await {
            // an error is an answer too
            Ok(Ok(_) | Err(CallError::Core(_))) => {}
            Ok(Err(_)) => return,
            Err(_) => {
                sender.shared.close(true);
                writing.abort();
                reading.abort();
                return;
            }
        }
    }
}

/// writes the lines until the reading ends. the stream closes when both halves are
/// gone, and after its last message the core waits for that.
async fn write_lines<W: AsyncWrite + Unpin>(
    mut writer: W,
    mut queued: mpsc::UnboundedReceiver<Vec<u8>>,
    reading_ended: oneshot::Receiver<()>,
) {
    let writing = async {
        while let Some(line) = queued.recv().await {
            // the reader sees the end of the connection, after what the core said last
            if writer.write_all(&line).await.is_err() {
                return;
            }
        }
    };
    tokio::select! {
        () = writing => {}
        _ = reading_ended => {}
    }
}

/// what a line from the core is.
fn read_line(line: &[u8]) -> Option<Message> {
    let value: Value = serde_json::from_slice(line).ok()?;
    // every message of the agent's protocol, version 2, is an object with a `type`,
    // which no message of this one has at its top
    if value.get("jsonrpc").is_none() && value.get("type").is_some_and(Value::is_string) {
        return Some(Message::Agent);
    }
    if value.get("method").is_some() {
        serde_json::from_value(value)
            .ok()
            .map(Message::Notification)
    } else {
        serde_json::from_value(value).ok().map(Message::Response)
    }
}

enum Message {
    Response(Response),
    Notification(Notification),
    /// a line of the current GUI's agent.
    Agent,
}

/// reads until the connection ends, or the message after which the core closes it.
async fn read_messages<R: AsyncRead + Unpin>(
    mut reader: BufReader<R>,
    shared: Arc<Shared>,
    notifications: mpsc::UnboundedSender<Notification>,
    // dropped when the reading ends, which ends the writing
    _open: oneshot::Sender<()>,
) {
    // whether a request has had its answer, the first being the handshake
    let mut greeted = false;
    loop {
        let mut line = Vec::new();
        let mut limited = (&mut reader).take(MAX_MESSAGE_BYTES as u64);
        match limited.read_until(b'\n', &mut line).await {
            Ok(_) if line.last() == Some(&b'\n') => {}
            _ => break,
        }
        match read_line(&line) {
            Some(Message::Agent) if !greeted => {
                shared.waiting().agent = true;
                break;
            }
            Some(Message::Response(Response {
                id: Some(Id::Number(id)),
                outcome,
                ..
            })) => {
                let answer = id
                    .as_u64()
                    .and_then(|id| shared.waiting().answers.remove(&id));
                if let Some(answer) = answer {
                    greeted = true;
                    let _ = answer.send(outcome);
                }
            }
            Some(Message::Notification(notification)) => {
                let last = notification.method == event::CORE_ENDING;
                let _ = notifications.send(notification);
                if last {
                    break;
                }
            }
            Some(Message::Response(Response {
                id: None,
                outcome: Outcome::Error(error),
                ..
            })) => {
                // after the handshake a line that the core cannot read is answered
                // so, and the connection goes on
                let goes_on =
                    greeted && matches!(error.code, code::PARSE_ERROR | code::INVALID_REQUEST);
                shared.waiting().unasked = Some(error);
                if !goes_on {
                    break;
                }
            }
            // a line that cannot be read is left out
            _ => {}
        }
    }
    shared.close(false);
}

#[cfg(test)]
mod tests;
