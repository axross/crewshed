//! the executable as a real process: it starts, takes the lock and the channel,
//! answers a client, and stops. every run is given a test root of its own, which
//! moves the lock, the channel, the log and the configuration there and stands an
//! in-memory store in for the token store. a release build takes no test root, so
//! these tests are a debug build's.
#![cfg(debug_assertions)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crewshed_client::connection::{CallError, ConnectError, Connection, connect};
use crewshed_client::error::ReasonCode;
use crewshed_client::params::ClientInfo;
use crewshed_client::places::Places;
#[cfg(windows)]
use crewshed_client::rights::refuse_administrator;
use crewshed_core::agent::connect_raw;
use crewshed_core::instance::roots::Roots;
#[cfg(windows)]
use crewshed_core::instance::windows::control_pipe_options;
#[cfg(windows)]
use interprocess::os::windows::named_pipe::pipe_mode;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// how long a core may take to do what a test waits for.
const WITHIN: Duration = Duration::from_secs(60);

const PLANTED: &str = "ghp_plantedplantedplantedplantedplanted";

/// a folder that is removed when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let number = MADE.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("csp-{}-{number}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        // a socket's path must be the real one, which on macOS has a link in it
        let path = if cfg!(windows) {
            path
        } else {
            path.canonicalize().unwrap()
        };
        Self(path)
    }

    /// every file under the folder that can be read, as text.
    fn contents(&self) -> String {
        fn read(folder: &Path, into: &mut String) {
            for entry in std::fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    read(&path, into);
                } else if let Ok(bytes) = std::fs::read(&path) {
                    into.push_str(&String::from_utf8_lossy(&bytes));
                }
            }
        }
        let mut text = String::new();
        read(&self.0, &mut text);
        text
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn client() -> ClientInfo {
    ClientInfo {
        kind: "command_line".to_string(),
        name: "test".to_string(),
        version: "1".to_string(),
    }
}

/// that the core has no administrator rights, unless `more` answers that itself.
fn elevated(more: &[&str]) -> &'static [&'static str] {
    if more.contains(&"--test-elevated") {
        &[]
    } else {
        &["--test-elevated", "no"]
    }
}

/// a core that a test started; it is killed when dropped, if it still runs.
struct Core(Child);

impl Core {
    fn start(root: &Path, more: &[&str]) -> Self {
        // the runners of CI on Windows are elevated
        Self::start_as_given(root, &[elevated(more), more].concat())
    }

    /// a core that is given `args` and no other answer in place of the system's.
    fn start_as_given(root: &Path, args: &[&str]) -> Self {
        let child = Command::new(env!("CARGO_BIN_EXE_crewshed-core"))
            .arg("--test-root")
            .arg(root)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        Self(child)
    }

    /// waits for the process to end, and gives its status and what it wrote.
    fn ended(mut self) -> (ExitStatus, String, String) {
        let deadline = Instant::now() + WITHIN;
        let status = loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline, "the core did not end");
            std::thread::sleep(Duration::from_millis(20));
        };
        let (mut out, mut err) = (String::new(), String::new());
        let mut stdout = self.0.stdout.take().unwrap();
        stdout.read_to_string(&mut out).unwrap();
        let mut stderr = self.0.stderr.take().unwrap();
        stderr.read_to_string(&mut err).unwrap();
        (status, out, err)
    }

    /// a connection to the core, once it has opened its channel.
    async fn connected(&mut self, root: &Path) -> Connection {
        let places = Places::for_tests(root);
        let client = client();
        let deadline = Instant::now() + WITHIN;
        loop {
            match connect(&places, client.clone()).await {
                Ok((connection, _)) => return connection,
                Err(ConnectError::NoCore | ConnectError::Failed(_)) => {}
                Err(error) => panic!("the core refused: {error:?}"),
            }
            if let Some(status) = self.0.try_wait().unwrap() {
                let mut said = String::new();
                let _ = self.0.stderr.take().unwrap().read_to_string(&mut said);
                panic!("the core ended with {status}: {said}");
            }
            assert!(Instant::now() < deadline, "the core did not start");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

async fn call(connection: &Connection, method: &str, params: Value) -> Result<Value, CallError> {
    connection.call::<_, Value>(method, &params).await
}

async fn stop(connection: &Connection) {
    let stopped = call(connection, "core.stop", json!({})).await.unwrap();
    assert_eq!(stopped["operation"]["state"], "succeeded", "{stopped}");
}

#[tokio::test]
async fn a_token_repair_changes_both_the_list_and_the_state() {
    let root = Folder::new();
    let (host, vm) = if cfg!(target_os = "macos") {
        (
            r#"routing_label = "axmc"
[budget]
cpus = 8
memory_gb = 32
disk_gb = 300"#,
            r#"os = "linux"
disk_gb = 40"#,
        )
    } else {
        (
            r#"routing_label = "axpc"
image_name = "i""#,
            "",
        )
    };
    let config = format!(
        r#"schema_version = 1
{host}
[[pool]]
name = "repo"
repository = "o/r"
runners = 1
{vm}
"#
    );
    std::fs::write(root.0.join("config.toml"), config).unwrap();
    let mut core = Core::start(&root.0, &["--test-store", "unreadable"]);
    let connection = core.connected(&root.0).await;
    for repaired in [false, true] {
        if repaired {
            call(
                &connection,
                "tokens.set",
                json!({"repository":"o/r","token":PLANTED}),
            )
            .await
            .unwrap();
        }
        let state = call(&connection, "state.get", json!({})).await.unwrap();
        let list = call(&connection, "tokens.list", json!({})).await.unwrap();
        assert!(!state.to_string().contains(PLANTED) && !list.to_string().contains(PLANTED));
        let repo = &state["repositories"][0];
        assert_eq!(repo, &list["tokens"][0]);
        assert_eq!(repo["has_token"], true);
        if repaired {
            assert!(repo.get("token_error").is_none());
        } else {
            assert_eq!(repo["token_error"]["reason"], "token_unreadable");
            assert!(
                repo["token_error"]["next_step"]
                    .as_str()
                    .unwrap()
                    .contains("tokens set")
            );
        }
    }
    stop(&connection).await;
    assert_eq!(core.ended().0.code(), Some(0));
    assert!(!root.contents().contains(PLANTED));
}

#[tokio::test]
async fn the_core_starts_answers_and_stops() {
    let root = Folder::new();
    let mut core = Core::start(&root.0, &[]);
    let connection = core.connected(&root.0).await;
    assert_eq!(connection.hello().version, 3);
    assert_eq!(connection.hello().topics, ["state", "logs"]);
    let state = call(&connection, "state.get", json!({})).await.unwrap();
    assert_eq!(state["run_id"], json!(connection.hello().run_id));
    assert_eq!(state["configuration"]["status"], "missing");
    assert_eq!(state["runners"]["reason"]["code"], "no_configuration");
    assert_eq!(state["runners"]["running"], false);
    stop(&connection).await;
    let (status, out, err) = core.ended();
    assert_eq!(status.code(), Some(0), "{err}");
    assert_eq!((out.as_str(), err.as_str()), ("", ""));
    #[cfg(unix)]
    assert!(!Places::for_tests(&root.0).socket_path().exists());
    let log = root.contents();
    assert!(log.contains("The core is running."), "{log}");
    assert!(log.contains("The core has stopped."), "{log}");
}

/// a connection that reads nothing, and has asked for far more than a socket or a
/// pipe holds, keeps the stop open for the time that the core gives its last
/// messages. a client that connects then is told so.
#[tokio::test]
async fn a_client_that_connects_while_the_core_stops_is_told_that_it_is_stopping() {
    let root = Folder::new();
    let mut core = Core::start(&root.0, &[]);
    let connection = core.connected(&root.0).await;
    let stream = connect_raw(&Roots::for_tests(&root.0)).await.unwrap();
    let (mut unread, mut write) = tokio::io::split(stream);
    let asking = tokio::spawn(async move {
        let hello = json!({"jsonrpc": "2.0", "id": 0, "method": "core.hello",
            "params": {"versions": [3], "client": client()}});
        let mut lines = format!("{hello}\n");
        for id in 1..=5000 {
            let request = json!({"jsonrpc": "2.0", "id": id, "method": "state.get"});
            lines.push_str(&format!("{request}\n"));
        }
        // the core stops reading once its write waits, so this can wait too
        let _ = write.write_all(lines.as_bytes()).await;
        std::future::pending::<()>().await;
    });
    // once the core has begun to answer it, it has the connection that it waits for
    tokio::time::timeout(WITHIN, unread.read_u8())
        .await
        .unwrap()
        .unwrap();
    stop(&connection).await;

    let late = connect(&Places::for_tests(&root.0), client()).await;
    let Err(ConnectError::Refused(error)) = late else {
        panic!("expected a refusal: {late:?}");
    };
    assert_eq!(error.data.reason, ReasonCode::CoreStopping.into());
    assert_eq!(core.ended().0.code(), Some(0));
    asking.abort();
    drop(unread);
}

/// the channel's folder is the configuration's on macOS, so a core that refuses it
/// has not read the configuration, which can remove a leftover and write one.
#[cfg(unix)]
#[test]
fn a_core_that_refuses_the_folder_of_its_channel_writes_no_configuration() {
    use std::os::unix::fs::PermissionsExt;

    let root = Folder::new();
    let channel = root.0.join("channel");
    std::fs::create_dir(&channel).unwrap();
    std::fs::set_permissions(&channel, std::fs::Permissions::from_mode(0o755)).unwrap();
    let json = r#"{"imageName":"actions-runner:local","repositories":[{"owner":"o","repository":"r","name":"r","slots":1,"tokenPath":"/no-such.token","volumes":[]}]}"#;
    std::fs::write(root.0.join("config.json"), json).unwrap();
    let leftover = root.0.join(format!("config.toml.{}.tmp", "0".repeat(32)));
    std::fs::write(&leftover, "").unwrap();

    let (status, _, err) = Core::start(&root.0, &[]).ended();
    assert_eq!(status.code(), Some(1), "{err}");
    assert!(err.contains("the channel cannot be opened"), "{err}");
    assert!(!root.0.join("config.toml").exists());
    assert!(leftover.exists());
    let kept = std::fs::read_to_string(root.0.join("config.json")).unwrap();
    assert_eq!(kept, json);
    let log = root.contents();
    assert!(!log.contains("The core is running."), "{log}");
}

#[tokio::test]
async fn a_core_does_not_start_while_the_lock_is_held() {
    let root = Folder::new();
    let mut first = Core::start(&root.0, &[]);
    let connection = first.connected(&root.0).await;
    let (status, _, err) = Core::start(&root.0, &[]).ended();
    assert_eq!(status.code(), Some(6), "{err}");
    assert!(
        err.contains("the lock of this user's core is taken"),
        "{err}"
    );
    assert!(
        err.contains("\nTry again, and if it goes on, end the core's process.\n"),
        "{err}"
    );
    // the first one is not disturbed
    call(&connection, "core.ping", json!({})).await.unwrap();
    stop(&connection).await;
    assert_eq!(first.ended().0.code(), Some(0));
    // and its lock is free again
    let mut next = Core::start(&root.0, &[]);
    let connection = next.connected(&root.0).await;
    stop(&connection).await;
    assert_eq!(next.ended().0.code(), Some(0));
}

#[cfg(unix)]
#[test]
fn a_core_does_not_start_while_another_holds_the_computers_lock() {
    let root = Folder::new();
    let places = Places::for_tests(&root.0);
    let file = std::fs::File::create(places.lock_file()).unwrap();
    file.lock().unwrap();
    let (status, _, err) = Core::start(&root.0, &[]).ended();
    assert_eq!(status.code(), Some(6), "{err}");
    assert!(err.contains("the computer's lock is taken"), "{err}");
    assert!(
        err.contains(
            "\nEnd the program that holds it first: another user's core, or another Crewshed \
             program.\n"
        ),
        "{err}"
    );
    assert!(!places.log_directory().exists());
}

#[cfg(unix)]
#[test]
fn a_failure_before_the_log_is_open_sends_no_one_to_it() {
    let root = Folder::new();
    let places = Places::for_tests(&root.0);
    // the log cannot be opened, since a file is where its folder would be
    std::fs::write(places.log_directory(), "").unwrap();
    let (status, _, err) = Core::start(&root.0, &[]).ended();
    assert_eq!(status.code(), Some(1), "{err}");
    let told = "\nCorrect what the message names, then run `crewshed core start` again.\n";
    assert!(err.contains(told), "{err}");

    // the channel cannot be opened, which comes after the log
    std::fs::remove_file(places.log_directory()).unwrap();
    std::fs::create_dir(places.socket_path()).unwrap();
    let (status, _, err) = Core::start(&root.0, &[]).ended();
    assert_eq!(status.code(), Some(1), "{err}");
    let told = "\nRead the core's log, then run `crewshed core start` again.\n";
    assert!(err.contains(told), "{err}");
    assert!(places.log_directory().is_dir());
}

/// a pipe's name can be taken by any process, also one of another account.
#[cfg(windows)]
#[test]
fn a_core_whose_channels_name_is_taken_does_not_start() {
    let root = Folder::new();
    let (options, _) = control_pipe_options(&Roots::for_tests(&root.0)).unwrap();
    let _taken = options.create_duplex::<pipe_mode::Bytes>().unwrap();
    let (status, _, err) = Core::start(&root.0, &[]).ended();
    assert_eq!(status.code(), Some(6), "{err}");
    assert!(
        err.contains(
            "\nEnd the program that holds the channel's name, which can be another user's, \
             or restart the computer.\n"
        ),
        "{err}"
    );
}

#[test]
fn a_core_with_administrator_rights_does_not_start() {
    let root = Folder::new();
    let (status, _, err) = Core::start(&root.0, &["--test-elevated", "yes"]).ended();
    assert_eq!(status.code(), Some(6), "{err}");
    assert!(err.contains("administrator rights"), "{err}");
    assert!(
        err.contains("\nRun `crewshed core start` in an ordinary terminal.\n"),
        "{err}"
    );
    assert!(!Places::for_tests(&root.0).log_directory().exists());
}

#[cfg(windows)]
#[test]
#[ignore = "needs a process with administrator rights, as CI's Windows machines have"]
fn a_core_that_finds_administrator_rights_does_not_start() {
    let own = refuse_administrator(None).map_err(|refusal| refusal.reason);
    assert_eq!(
        own,
        Err(ReasonCode::CannotDropRights),
        "this test needs administrator rights"
    );
    let root = Folder::new();
    let (status, _, err) = Core::start_as_given(&root.0, &[]).ended();
    assert_eq!(status.code(), Some(6), "{err}");
    assert!(
        err.contains("administrator rights, which cannot be dropped"),
        "{err}"
    );
    assert!(
        err.contains("\nRun `crewshed core start` in an ordinary terminal.\n"),
        "{err}"
    );
    assert!(!Places::for_tests(&root.0).log_directory().exists());
}

#[test]
fn a_core_whose_token_store_cannot_be_used_does_not_start() {
    let root = Folder::new();
    let (status, _, err) = Core::start(&root.0, &["--test-store", "unusable"]).ended();
    assert_eq!(status.code(), Some(12), "{err}");
    assert!(err.contains("the token store cannot be used"), "{err}");
    assert!(
        err.contains("an entry without a secret cannot be stored"),
        "{err}"
    );
    let log = root.contents();
    assert!(log.contains("The core does not run"), "{log}");
    assert!(!log.contains("The core is running."), "{log}");
}

#[tokio::test]
async fn a_planted_token_is_in_no_answer_state_or_log() {
    let root = Folder::new();
    let config = format!(
        "schema_version = 1\nrouting_label = \"axpc\"\nimage_name = \"i\"\n{PLANTED} = 1\n\n\
         [[pool]]\nname = \"r\"\nrepository = \"o/r\"\nrunners = 1\n{PLANTED} = \"{PLANTED}\"\n"
    );
    std::fs::write(root.0.join("config.toml"), &config).unwrap();
    let mut core = Core::start(&root.0, &[]);
    let connection = core.connected(&root.0).await;
    let mut said = Vec::new();
    for (method, params) in [
        ("state.get", json!({})),
        ("core.status", json!({})),
        ("core.stop", json!({PLANTED: true})),
        ("core.stop", json!({"mode": PLANTED})),
        (PLANTED, json!({})),
        ("operations.get", json!({"operation": PLANTED})),
        ("events.unsubscribe", json!({"subscription": PLANTED})),
        (
            "tokens.set",
            json!({"repository":"o/r", "token":PLANTED, PLANTED:true}),
        ),
        ("tokens.set", json!({"repository":"o/r", "token":PLANTED})),
        ("tokens.list", json!({})),
        ("tokens.verify", json!({"repository":"o/r"})),
        ("tokens.verify", json!({PLANTED:true})),
        ("state.get", json!({})),
        ("tokens.remove", json!({"repository":"o/r", "preview":true})),
        ("tokens.remove", json!({"repository":"o/r", "accept":"any"})),
        ("core.stop", json!({})),
    ] {
        said.push(match call(&connection, method, params).await {
            Ok(result) => result.to_string(),
            Err(CallError::Core(error)) => serde_json::to_string(&error).unwrap(),
            Err(error) => panic!("{method}: {error:?}"),
        });
    }
    assert!(said[0].contains("unknown key"), "{}", said[0]);
    let (status, out, err) = core.ended();
    assert_eq!(status.code(), Some(0), "{err}");
    said.extend([out, err]);
    for text in &said {
        assert!(!text.contains(PLANTED), "{text}");
    }
    // the folder holds the configuration, which has the token, and the logs
    std::fs::remove_file(root.0.join("config.toml")).unwrap();
    let written = root.contents();
    assert!(written.contains("Configuration problem"), "{written}");
    assert!(!written.contains(PLANTED), "{written}");
}

/// the hidden modes in which the runtime starts its own executable again are served,
/// and take no lock.
#[test]
fn a_hidden_mode_is_not_the_core() {
    // the help of a mode's own parser, which the core's does not list
    let output = Command::new(env!("CARGO_BIN_EXE_crewshed-core"))
        .args(["export", "--help"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(said.contains("--pool"), "{said}");
}

/// the current GUI's sign-in entry is left as it is, although the configuration asks
/// for a start at login, which the app answers by writing the entry. a debug build's
/// entry is `CrewshedTest`: the test puts a value of its own there, so that both a
/// write and a removal would show, and puts back what was there. `Crewshed`, which a
/// developer's own app uses, is only read.
#[cfg(windows)]
#[tokio::test]
async fn the_core_does_not_touch_the_sign_in_entry() {
    const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str =
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const NAME: &str = "CrewshedTest";

    fn reg(args: &[&str]) -> std::process::Output {
        Command::new("reg").args(args).output().unwrap()
    }
    fn entries() -> Vec<(Option<i32>, Vec<u8>)> {
        ["Crewshed", NAME]
            .iter()
            .flat_map(|name| {
                [RUN, APPROVED].map(|key| {
                    let output = reg(&["query", key, "/v", name]);
                    (output.status.code(), output.stdout)
                })
            })
            .collect()
    }
    /// the type and data of the test's entry, when there is one.
    fn held() -> Option<(String, String)> {
        let said = String::from_utf8_lossy(&reg(&["query", RUN, "/v", NAME]).stdout).into_owned();
        said.lines().find_map(|line| {
            let rest = line.trim_start().strip_prefix(NAME)?.trim_start();
            let (kind, data) = rest.split_once("    ")?;
            Some((kind.to_string(), data.to_string()))
        })
    }
    fn hold(kind: &str, data: &str) {
        let added = reg(&["add", RUN, "/v", NAME, "/t", kind, "/d", data, "/f"]);
        assert!(added.status.success(), "{added:?}");
    }
    struct PutBack(Option<(String, String)>);
    impl Drop for PutBack {
        fn drop(&mut self) {
            match &self.0 {
                Some((kind, data)) => hold(kind, data),
                None => {
                    reg(&["delete", RUN, "/v", NAME, "/f"]);
                }
            }
        }
    }

    let root = Folder::new();
    let config = "schema_version = 1\nrouting_label = \"axpc\"\nimage_name = \"i\"\n\n\
                  [lifecycle]\nstart_at_login = true\n\n\
                  [[pool]]\nname = \"r\"\nrepository = \"o/r\"\nrunners = 1\n";
    std::fs::write(root.0.join("config.toml"), config).unwrap();
    let _back = PutBack(held());
    // a command that names no program, should a login meet it
    hold("REG_SZ", "crewshed-test-no-such-program");
    let before = entries();
    let mut core = Core::start(&root.0, &[]);
    let connection = core.connected(&root.0).await;
    let state = call(&connection, "state.get", json!({})).await.unwrap();
    assert_eq!(state["configuration"]["status"], "valid", "{state}");
    stop(&connection).await;
    assert_eq!(core.ended().0.code(), Some(0));
    assert_eq!(entries(), before);
}
