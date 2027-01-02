//! the checks as clients ask for them, against stand-ins for the programs of the
//! host.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};

use super::Tools;
use crate::image::contract::CONTRACT_VERSION;
use crate::image::runner::DECLARED_RUNNER_VERSION;
use crate::macos::name::{GOLDEN_MACOS_VM_VERSION, GoldenMacosName};
use crate::profile::Profile;
use crate::runtime::secret::Secret;
use crate::runtime::tart::names::{GOLDEN_VM_VERSION, GoldenVmName};
use crate::service::connection::Limits;
use crate::service::testing::{Core, Folder, Peer, TWO_POOLS, reason, stand_in};
use crate::token_store::{MemoryTokenStore, TokenKey, TokenStore};

const MAC_POOLS: &str = r#"schema_version = 1
routing_label = "axmc"
image_name = "actions-runner:local"

[budget]
cpus = 16
memory_gb = 64
disk_gb = 300

[[pool]]
name = "r"
repository = "o/r"
runners = 1
os = "linux"
disk_gb = 40

[[pool]]
name = "m"
repository = "o/d"
runners = 1
os = "macos"
disk_gb = 100
"#;

/// longer than any label that a detail line shows, and of no form that the
/// scrubbing of a program's text knows by itself.
const TOKEN: &str = "planted-held-0123456789abcdefghijklmnopqrstuv";

/// a Docker that answers `info`, and whose image has this release's contract.
fn docker(folder: &Path) {
    stand_in(
        folder,
        "docker",
        &format!(
            r#"case "$1 $2" in
  "image inspect") echo '["{CONTRACT_VERSION}","2020-01-01T00:00:00Z","9.9.9",""]' ;;
esac"#
        ),
    );
}

fn golden_linux() -> String {
    GoldenVmName {
        golden_version: GOLDEN_VM_VERSION,
        contract_version: CONTRACT_VERSION,
        runner_version: DECLARED_RUNNER_VERSION.to_string(),
        built_seconds: now(),
    }
    .to_string()
}

fn golden_macos() -> String {
    let version = GOLDEN_MACOS_VM_VERSION;
    GoldenMacosName::at(version, DECLARED_RUNNER_VERSION, SystemTime::now())
        .unwrap()
        .to_string()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

/// a Mac with Tart, Softnet and `vms`.
fn mac(folder: &Path, vms: &[&str]) {
    let listed: Vec<_> = vms
        .iter()
        .map(|name| json!({"Name": name, "State": "stopped", "Source": "local"}))
        .collect();
    let listed = Value::Array(listed);
    stand_in(
        folder,
        "tart",
        &format!(
            r#"case "$1" in
  --version) echo 2.41.1 ;;
  list) echo '{listed}' ;;
esac"#
        ),
    );
    stand_in(folder, "softnet", "echo 'softnet 0.25.0-abcdef0'");
    stand_in(folder, "sw_vers", "echo 99.0");
}

struct Rig {
    core: Core,
    tools: Folder,
    store: Arc<MemoryTokenStore>,
}

impl Rig {
    fn new(profile: Profile, config: Option<&str>, install: impl FnOnce(&Path)) -> Self {
        let tools = Folder::new();
        install(tools.path());
        let store = Arc::new(MemoryTokenStore::default());
        let under = Tools::under(tools.path());
        let core = Core::on(
            profile,
            Limits::default(),
            |hub| hub.use_tools(under),
            store.clone(),
            config,
        );
        Self { core, tools, store }
    }

    fn windows(config: Option<&str>) -> Self {
        Self::new(Profile::Axpc, config, docker)
    }
}

async fn state(peer: &mut Peer) -> Value {
    peer.ask("state.get", json!({})).await["result"].clone()
}

fn kinds(check: &Value) -> Vec<(&str, Option<&str>, &str)> {
    check["result"]["checks"]
        .as_array()
        .unwrap_or_else(|| panic!("{check}"))
        .iter()
        .map(|row| {
            (
                row["check"].as_str().unwrap(),
                row["name"].as_str(),
                row["outcome"].as_str().unwrap(),
            )
        })
        .collect()
}

fn presences(images: &Value) -> Vec<(&str, &str)> {
    images
        .as_array()
        .unwrap_or_else(|| panic!("{images}"))
        .iter()
        .map(|image| {
            (
                image["kind"].as_str().unwrap(),
                image["presence"].as_str().unwrap(),
            )
        })
        .collect()
}

/// each warning and failure names a next step, and nothing else does.
fn assert_next_steps(check: &Value) {
    for row in check["result"]["checks"].as_array().unwrap() {
        assert_eq!(
            row["next_step"].is_string(),
            row["outcome"] != "passed",
            "{row}"
        );
    }
}

#[tokio::test]
async fn a_windows_check_gives_docker_and_the_image_which_the_state_then_holds() {
    let rig = Rig::windows(Some(TWO_POOLS));
    let mut peer = rig.core.peer().await;
    let before = state(&mut peer).await;
    assert_eq!(before["images"], json!([]));
    let path = before["configuration"]["path"]
        .as_str()
        .unwrap()
        .to_string();

    let checked = peer.ask("host.check", json!({})).await;
    assert_eq!(
        kinds(&checked),
        [
            ("docker", None, "passed"),
            ("image", Some("actions-runner:local"), "warning"),
        ]
    );
    assert_eq!(checked["result"]["passed"], true);
    assert_next_steps(&checked);

    let found = state(&mut peer).await;
    assert_eq!(presences(&found["images"]), [("runner_image", "present")]);
    let listed = peer.ask("images.list", json!({})).await;
    assert_eq!(listed["result"]["images"], found["images"]);
    let codes: Vec<_> = listed["result"]["images"][0]["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|warning| warning["code"].as_str().unwrap())
        .collect();
    assert!(codes.contains(&"runner_age_unknown"), "{listed}");
    assert!(
        listed["result"]["images"][0]["lines"]
            .as_array()
            .is_some_and(|lines| !lines.is_empty()),
        "{listed}"
    );
    assert_eq!(
        state(&mut peer).await["state_revision"],
        found["state_revision"],
        "a check that finds the same publishes nothing"
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), TWO_POOLS);
}

#[tokio::test]
async fn a_mac_check_gives_each_tool_and_each_golden_vm() {
    let linux = golden_linux();
    let rig = Rig::new(Profile::Axmc, Some(MAC_POOLS), |tools| {
        mac(tools, &[&linux]);
    });
    let mut peer = rig.core.peer().await;
    let checked = peer.ask("host.check", json!({})).await;
    // whether the ready VM warns about its runner's age depends on today
    let found: Vec<_> = kinds(&checked)
        .into_iter()
        .map(|(check, name, outcome)| (check, name, outcome == "failed"))
        .collect();
    assert_eq!(
        found,
        [
            ("tart", None, false),
            ("softnet", None, false),
            ("permissions", None, false),
            ("image", Some("actions-runner:local"), false),
            ("image", Some("golden macOS VM"), true),
        ]
    );
    assert_eq!(checked["result"]["passed"], false);
    assert_next_steps(&checked);
    let found = state(&mut peer).await;
    assert_eq!(
        presences(&found["images"]),
        [("golden_linux", "present"), ("golden_macos", "missing")]
    );

    mac(rig.tools.path(), &[&linux, &golden_macos()]);
    let listed = peer.ask("images.list", json!({})).await;
    assert_eq!(
        presences(&listed["result"]["images"]),
        [("golden_linux", "present"), ("golden_macos", "present")]
    );
    assert_eq!(state(&mut peer).await["images"], listed["result"]["images"]);
}

#[tokio::test]
async fn without_a_usable_configuration_the_tools_are_still_checked() {
    let invalid = TWO_POOLS.replace("runners = 2", "runners = -1");
    for (config, expected) in [
        (None, "no_configuration"),
        (Some("broken"), "config_unusable"),
        (Some(invalid.as_str()), "config_invalid"),
    ] {
        let rig = Rig::windows(config);
        let mut peer = rig.core.peer().await;
        let checked = peer.ask("host.check", json!({})).await;
        assert_eq!(
            kinds(&checked),
            [("docker", None, "passed"), ("image", None, "failed")],
            "{expected}"
        );
        assert_eq!(checked["result"]["passed"], false);
        assert_next_steps(&checked);
        let listed = peer.ask("images.list", json!({})).await;
        assert_eq!(reason(&listed), expected);
        assert_eq!(state(&mut peer).await["images"], json!([]));
    }
}

#[tokio::test]
async fn while_no_tool_answers_the_state_is_read_and_the_check_still_ends_in_time() {
    for profile in [Profile::Axpc, Profile::Axmc] {
        let config = match profile {
            Profile::Axpc => TWO_POOLS,
            Profile::Axmc => MAC_POOLS,
        };
        let rig = Rig::new(profile, Some(config), |tools| {
            for name in ["docker", "tart", "softnet", "sw_vers"] {
                stand_in(tools, name, "exec /bin/sleep 60");
            }
        });
        let mut peer = rig.core.peer().await;
        let mut reader = rig.core.peer().await;
        let started = Instant::now();
        let asked = peer.send("host.check", json!({})).await;
        tokio::time::timeout(Duration::from_secs(1), state(&mut reader))
            .await
            .expect("a state read waited for a check");
        let checked = tokio::time::timeout(Duration::from_secs(15), peer.read())
            .await
            .expect("the check took longer than 15 s");
        assert!(started.elapsed() < Duration::from_secs(15));
        assert_eq!(checked["id"], asked);
        assert_eq!(checked["result"]["passed"], false, "{checked}");
        assert_next_steps(&checked);
    }
}

/// whether `pid` still runs; one that ended and is not yet waited for does not.
fn running(pid: &str) -> bool {
    let state = Command::new("/bin/ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .unwrap();
    state.status.success()
        && !String::from_utf8_lossy(&state.stdout)
            .trim()
            .starts_with('Z')
}

#[tokio::test]
async fn a_caller_that_leaves_ends_the_programs_of_its_check_and_not_anothers() {
    let rig = Rig::new(Profile::Axpc, Some(TWO_POOLS), |tools| {
        stand_in(tools, "docker", "echo $$ >> \"$d/$1\"\nexec /bin/sleep 60");
    });
    let started = |file: &str| {
        std::fs::read_to_string(rig.tools.path().join(file))
            .map(|text| text.lines().map(str::to_string).collect::<Vec<_>>())
            .unwrap_or_default()
    };
    let mut leaving = rig.core.peer().await;
    leaving.send("host.check", json!({})).await;
    until(|| started("info").len() == 1 && started("image").len() == 1).await;
    let mut gone = started("info");
    gone.extend(started("image"));
    let mut staying = rig.core.peer().await;
    let asked = staying.send("host.check", json!({})).await;
    until(|| started("info").len() == 2 && started("image").len() == 2).await;
    let kept = started("info").pop().unwrap();

    let left = Instant::now();
    drop(leaving);
    until(|| !gone.iter().any(|pid| running(pid))).await;
    assert!(
        left.elapsed() < Duration::from_secs(2),
        "they ended with their budgets"
    );
    assert!(running(&kept), "another caller's check ended too");
    assert_eq!(staying.read().await["id"], asked);
}

async fn until(mut done: impl FnMut() -> bool) {
    let waited = Instant::now();
    while !done() {
        assert!(waited.elapsed() < Duration::from_secs(10), "never happened");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test]
async fn a_check_beyond_the_bound_is_busy() {
    let rig = Rig::new(Profile::Axpc, Some(TWO_POOLS), |tools| {
        stand_in(tools, "docker", "exec /bin/sleep 60");
    });
    let mut peer = rig.core.peer().await;
    for method in ["host.check", "images.list", "host.check", "images.list"] {
        peer.send(method, json!({})).await;
    }
    for method in ["host.check", "images.list"] {
        let mut other = rig.core.peer().await;
        let answer = other.ask(method, json!({})).await;
        assert_eq!(reason(&answer), "busy", "{method}");
    }
}

/// holds back the one read of the image that finds `hold`, which then finds no image.
fn held_image(folder: &Path) {
    stand_in(
        folder,
        "docker",
        &format!(
            r#"case "$1 $2" in
  "image inspect")
    if [ -e "$d/hold" ] && /bin/mkdir "$d/held" 2>/dev/null; then
      while [ ! -e "$d/release" ]; do /bin/sleep 0.02; done
      exit 1
    fi
    echo '["{CONTRACT_VERSION}","","",""]' ;;
esac"#
        ),
    );
}

#[tokio::test]
async fn a_check_that_began_earlier_does_not_replace_what_a_later_one_found() {
    let rig = Rig::new(Profile::Axpc, Some(TWO_POOLS), held_image);
    rig.tools.write("hold", "");
    let mut early = rig.core.peer().await;
    early.send("images.list", json!({})).await;
    until(|| rig.tools.path().join("held").exists()).await;
    let mut late = rig.core.peer().await;
    let found = late.ask("images.list", json!({})).await;
    assert_eq!(
        presences(&found["result"]["images"]),
        [("runner_image", "present")]
    );
    rig.tools.write("release", "");
    let older = early.read().await;
    assert_eq!(
        presences(&older["result"]["images"]),
        [("runner_image", "missing")]
    );
    assert_eq!(state(&mut late).await["images"], found["result"]["images"]);
}

#[tokio::test]
async fn a_new_configuration_drops_the_images_and_those_of_checks_that_began_before_it() {
    let rig = Rig::new(Profile::Axpc, Some(TWO_POOLS), held_image);
    let mut peer = rig.core.peer().await;
    peer.ask("images.list", json!({})).await;
    assert_ne!(state(&mut peer).await["images"], json!([]));
    rig.tools.write("hold", "");
    let mut early = rig.core.peer().await;
    early.send("images.list", json!({})).await;
    until(|| rig.tools.path().join("held").exists()).await;

    let read = peer.ask("config.read", json!({})).await;
    let edited = peer
        .ask(
            "config.edit",
            json!({
                "revision": read["result"]["revision"],
                "edits": [{"op": "set", "pool": "r", "key": "runners", "value": 3}],
            }),
        )
        .await;
    assert_eq!(
        edited["result"]["operation"]["state"], "succeeded",
        "{edited}"
    );
    assert_eq!(state(&mut peer).await["images"], json!([]));

    rig.tools.write("release", "");
    assert!(early.read().await["result"]["images"].is_array());
    assert_eq!(state(&mut peer).await["images"], json!([]));
}

/// every string that `value` holds.
fn strings<'a>(value: &'a Value, into: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => into.push(text),
        Value::Array(values) => values.iter().for_each(|value| strings(value, into)),
        Value::Object(fields) => fields.values().for_each(|value| strings(value, into)),
        _ => {}
    }
}

fn assert_safe(message: &Value) {
    let mut found = Vec::new();
    strings(message, &mut found);
    for text in found {
        assert!(!text.contains("planted-held"), "{text:?}");
        assert!(
            !text.chars().any(|c| c.is_control() && c != '\n'
                || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')),
            "{text:?}"
        );
    }
}

#[tokio::test]
async fn a_detail_line_shows_no_held_secret_that_is_short_enough_for_it() {
    let short = "planted-held-short";
    let rig = Rig::new(Profile::Axpc, Some(TWO_POOLS), |tools| {
        stand_in(
            tools,
            "docker",
            &format!(r#"[ "$1 $2" = "image inspect" ] && echo '["{short}","","",""]'"#),
        );
    });
    rig.store
        .set(&TokenKey::of("o", "d"), &Secret::new(short.into()))
        .unwrap();
    let mut peer = rig.core.peer().await;
    let listed = peer.ask("images.list", json!({})).await;
    assert!(listed.to_string().contains("mismatch (image "), "{listed}");
    assert_safe(&listed);
    assert_safe(&state(&mut peer).await);
}

/// text that a terminal would act on, then the token; `before` puts the token
/// across the place where a program's text is cut.
fn hostile(before: usize) -> String {
    let pad = "x".repeat(before);
    format!("printf '%s \\033[31m \\342\\200\\256 %s printed-last\\n' '{pad}' '{TOKEN}'")
}

#[tokio::test]
async fn a_held_token_and_control_characters_that_a_tool_prints_reach_no_message() {
    for before in [0, 470] {
        let scripts = [
            (
                Profile::Axpc,
                "docker",
                format!(
                    r#"case "$1 $2" in
  "info "*) {said} >&2; exit 1 ;;
  "image inspect") printf '%s\n' '["{CONTRACT_VERSION}","\u001b[31m","\u001b9.9\u202e",""]' ;;
esac"#,
                    said = hostile(before)
                ),
            ),
            (
                Profile::Axmc,
                "tart",
                format!(
                    r#"case "$1" in
  --version) {said} ;;
  list) {said} >&2; exit 1 ;;
esac"#,
                    said = hostile(before)
                ),
            ),
            (Profile::Axmc, "softnet", hostile(before)),
            // a version that cannot be read as one counts as too old, and is quoted
            (Profile::Axmc, "sw_vers", hostile(before)),
        ];
        for (profile, name, script) in scripts {
            let config = match profile {
                Profile::Axpc => TWO_POOLS,
                Profile::Axmc => MAC_POOLS,
            };
            let rig = Rig::new(profile, Some(config), |tools| {
                if profile == Profile::Axmc {
                    mac(tools, &[]);
                }
                stand_in(tools, name, &script);
            });
            // stored after the core read its configuration, so no runner has used it
            rig.store
                .set(&TokenKey::of("o", "d"), &Secret::new(TOKEN.into()))
                .unwrap();
            let mut peer = rig.core.peer().await;
            let checked = peer.ask("host.check", json!({})).await;
            // the tool's text is quoted, with the token masked or cut off
            let quoted = if before == 0 {
                "printed-last"
            } else {
                "xxxxxxxx"
            };
            assert!(checked.to_string().contains(quoted), "{checked}");
            assert_safe(&checked);
            assert_safe(&peer.ask("images.list", json!({})).await);
            assert_safe(&state(&mut peer).await);
        }
    }
}
