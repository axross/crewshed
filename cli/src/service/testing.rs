//! what the tests of the core service share: a folder of the test's own, a
//! configuration read from one, and a client on the other end of a connection.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use crewshed_client::state::State;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, ReadHalf, WriteHalf};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::profile::Profile;
use crate::runtime::log::{Log, Masks};
use crate::token_store::{MemoryTokenStore, TokenStore};

use super::config::{self, Configured};
use super::connection::{self, Limits, Shared};
use super::hub::{Call, Hub, ToHub};
use super::view::Run;

/// a configuration of two pools of two repositories.
pub(super) const TWO_POOLS: &str = r#"schema_version = 1
routing_label = "axpc"
image_name = "actions-runner:local"

[[pool]]
name = "r"
repository = "o/r"
runners = 2

[[pool]]
name = "d"
repository = "o/d"
runners = 1
"#;

pub(super) const RUN_ID: &str = "0123456789abcdef";

/// a folder that is removed when dropped.
pub(super) struct Folder(PathBuf);

impl Folder {
    pub(super) fn new() -> Self {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let number = MADE.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("cs-{}-{number}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        // a socket's path must be the real one, which on macOS has a link in it
        let path = if cfg!(windows) {
            path
        } else {
            path.canonicalize().unwrap()
        };
        Self(path)
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }

    pub(super) fn write(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// writes a program that runs `script`, where `$d` is its folder. a child process
/// writes it, so that no process that another test forks holds it open for writing
/// when it runs.
#[cfg(unix)]
pub(super) fn stand_in(folder: &Path, name: &str, script: &str) {
    use std::io::Write as _;
    use std::process::{Command, Stdio};

    let path = folder.join(name);
    let mut writer = Command::new("/bin/sh")
        .args(["-c", "/bin/cat > \"$0\" && /bin/chmod 755 \"$0\""])
        .arg(&path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let text = format!("#!/bin/sh\nd=${{0%/*}}\n{script}\n");
    let mut input = writer.stdin.take().unwrap();
    input.write_all(text.as_bytes()).unwrap();
    drop(input);
    assert!(writer.wait().unwrap().success());
}

/// a log that keeps its lines.
#[derive(Default)]
pub(super) struct Lines(Mutex<Vec<String>>, Masks);

impl Lines {
    pub(super) fn text(&self) -> String {
        self.0.lock().unwrap().join("\n")
    }
}

impl Log for Lines {
    fn info(&self, line: &str) {
        self.0.lock().unwrap().push(format!("info {line}"));
    }

    fn warn(&self, line: &str) {
        self.0.lock().unwrap().push(format!("warn {line}"));
    }

    fn masks(&self) -> &Masks {
        &self.1
    }
}

pub(super) fn run() -> Run {
    Run {
        run_id: RUN_ID.to_string(),
        core_version: "9.9.9".to_string(),
        since: UNIX_EPOCH + Duration::from_secs(1_700_000_000),
    }
}

/// the configuration of `folder`, with an empty store.
pub(super) fn configured(folder: &Folder) -> Configured {
    configured_with(folder, &MemoryTokenStore::default(), &Lines::default())
}

pub(super) fn configured_with(folder: &Folder, tokens: &dyn TokenStore, log: &Lines) -> Configured {
    config::read(folder.path(), Profile::Axpc, tokens, Duration::ZERO, log)
}

/// the state of a core whose folder holds `config`.
pub(super) fn state_of(config: Option<&str>) -> State {
    let folder = Folder::new();
    if let Some(config) = config {
        folder.write("config.toml", config);
    }
    super::view::state(&run(), &configured(&folder), 1, Vec::new())
}

/// the client's end of a connection that the core serves.
pub(super) struct Peer {
    lines: tokio::io::Lines<BufReader<ReadHalf<DuplexStream>>>,
    pub(super) write: WriteHalf<DuplexStream>,
    pub(super) served: JoinHandle<()>,
    next: u64,
}

impl Peer {
    /// a connection whose stream holds `buffer` bytes that are not read yet.
    pub(super) fn connect(shared: &Arc<Shared>, buffer: usize) -> Self {
        let (near, far) = tokio::io::duplex(buffer);
        let (read, write) = tokio::io::split(far);
        let served = tokio::spawn(connection::serve(read, write, Arc::clone(shared)));
        let (read, write) = tokio::io::split(near);
        Self {
            lines: BufReader::new(read).lines(),
            write,
            served,
            next: 0,
        }
    }

    pub(super) async fn send_line(&mut self, line: &str) {
        self.write.write_all(line.as_bytes()).await.unwrap();
        self.write.write_all(b"\n").await.unwrap();
    }

    /// sends a request and gives its id.
    pub(super) async fn send(&mut self, method: &str, params: Value) -> u64 {
        self.next += 1;
        let request =
            json!({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params});
        self.send_line(&request.to_string()).await;
        self.next
    }

    /// the next message; none once the core has closed the connection.
    pub(super) async fn next(&mut self) -> Option<Value> {
        let line = self.lines.next_line().await.ok().flatten()?;
        Some(serde_json::from_str(&line).unwrap_or(Value::String(line)))
    }

    pub(super) async fn read(&mut self) -> Value {
        self.next().await.expect("the core closed the connection")
    }

    /// sends a request and gives its answer.
    pub(super) async fn ask(&mut self, method: &str, params: Value) -> Value {
        let id = self.send(method, params).await;
        let answer = self.read().await;
        assert_eq!(answer["id"], id, "{answer}");
        answer
    }

    pub(super) async fn hello(&mut self) -> Value {
        self.hello_with(&[3]).await
    }

    pub(super) async fn hello_with(&mut self, versions: &[u32]) -> Value {
        let client = json!({"kind": "command_line", "name": "test", "version": "1"});
        self.ask(
            "core.hello",
            json!({"versions": versions, "client": client}),
        )
        .await
    }
}

/// the reason of an answer's error.
pub(super) fn reason(answer: &Value) -> &str {
    answer["error"]["data"]["reason"]
        .as_str()
        .unwrap_or_else(|| panic!("no error: {answer}"))
}

/// a core without a channel: the hub on its own task, and what connections share
/// with it.
pub(super) struct Core {
    pub(super) shared: Arc<Shared>,
    pub(super) ended: JoinHandle<()>,
    _folder: Folder,
}

impl Core {
    pub(super) fn start(limits: Limits) -> Self {
        Self::start_with(limits, |_| {})
    }

    /// a core whose hub `prepare` changes before it takes requests.
    pub(super) fn start_with(limits: Limits, prepare: impl FnOnce(&mut Hub)) -> Self {
        Self::with_store(limits, prepare, Arc::new(MemoryTokenStore::default()))
    }

    pub(super) fn with_store(
        limits: Limits,
        prepare: impl FnOnce(&mut Hub),
        store: Arc<dyn TokenStore>,
    ) -> Self {
        Self::with_config(limits, prepare, store, TWO_POOLS)
    }

    pub(super) fn with_config(
        limits: Limits,
        prepare: impl FnOnce(&mut Hub),
        store: Arc<dyn TokenStore>,
        text: &str,
    ) -> Self {
        Self::on(Profile::Axpc, limits, prepare, store, Some(text))
    }

    /// a core of `profile`, whose folder holds `text` as its configuration, if any.
    pub(super) fn on(
        profile: Profile,
        limits: Limits,
        prepare: impl FnOnce(&mut Hub),
        store: Arc<dyn TokenStore>,
        text: Option<&str>,
    ) -> Self {
        let folder = Folder::new();
        if let Some(text) = text {
            folder.write("config.toml", text);
        }
        let (calls, requests) = mpsc::unbounded_channel::<ToHub>();
        let (ending, ends) = watch::channel(None);
        let (tokens, log) = (MemoryTokenStore::default(), Lines::default());
        let read = config::read(folder.path(), profile, &tokens, Duration::ZERO, &log);
        let mut hub = Hub::new(run(), read);
        prepare(&mut hub);
        let shared = Arc::new(Shared {
            calls,
            state: hub.state(),
            ending: ends,
            limits,
            run_id: RUN_ID.to_string(),
            core_version: "9.9.9".to_string(),
        });
        let ended = tokio::spawn(async move {
            hub.run(requests, store, profile, std::future::pending(), ())
                .await;
            ending.send_replace(Some(super::hub::STOPPED));
        });
        Self {
            shared,
            ended,
            _folder: folder,
        }
    }

    /// a connection that has said `core.hello`.
    pub(super) async fn peer(&self) -> Peer {
        let mut peer = Peer::connect(&self.shared, 64 * 1024);
        peer.hello().await;
        peer
    }
}

/// what connections share with a core whose state the test sets itself.
pub(super) struct Driven {
    pub(super) shared: Arc<Shared>,
    pub(super) state: watch::Sender<Arc<State>>,
    pub(super) ending: watch::Sender<Option<&'static str>>,
    pub(super) calls: mpsc::UnboundedReceiver<ToHub>,
}

impl Driven {
    pub(super) fn new(limits: Limits) -> Self {
        let (calls, requests) = mpsc::unbounded_channel();
        let (ending, ends) = watch::channel(None);
        let (state, states) = watch::channel(Arc::new(state_of(Some(TWO_POOLS))));
        Self {
            shared: Arc::new(Shared {
                calls,
                state: states,
                ending: ends,
                limits,
                run_id: RUN_ID.to_string(),
                core_version: "9.9.9".to_string(),
            }),
            state,
            ending,
            calls: requests,
        }
    }

    /// the next request that reaches the hub.
    pub(super) async fn call(&mut self) -> Call {
        match self.calls.recv().await {
            Some(ToHub::Call(call)) => *call,
            _ => panic!("no request reached the hub"),
        }
    }

    /// publishes a change under the next revision.
    pub(super) fn change(&self, change: impl FnOnce(&mut State)) {
        self.state.send_modify(|state| {
            let state = Arc::make_mut(state);
            state.state_revision += 1;
            change(state);
        });
    }
}
