use serde_json::{Value, json};

use super::super::config::Configured;
use super::super::testing::{Folder, Lines, TWO_POOLS, configured, configured_with, run};
use super::*;
use crate::runtime::secret::Secret;
use crate::token_store::{MemoryTokenStore, StoreError, StoreErrorKind, TokenStore};

/// a planted token that no answer, state or log may hold.
const PLANTED: &str = "ghp_plantedplantedplantedplantedplanted";

fn built(configured: &Configured) -> Value {
    serde_json::to_value(state(&run(), configured, 1, Vec::new())).unwrap()
}

fn with_file(name: &str, text: &str) -> (Folder, Value, String) {
    let folder = Folder::new();
    folder.write(name, text);
    let log = Lines::default();
    let state = built(&configured_with(
        &folder,
        &MemoryTokenStore::default(),
        &log,
    ));
    (folder, state, log.text())
}

#[test]
fn every_pool_of_the_configuration_is_stopped() {
    let folder = Folder::new();
    folder.write("config.toml", TWO_POOLS);
    let tokens = MemoryTokenStore::default();
    tokens
        .set(&TokenKey::of("o", "r"), &Secret::new(PLANTED.to_string()))
        .unwrap();
    let log = Lines::default();
    let state = built(&configured_with(&folder, &tokens, &log));
    assert_eq!(state["configuration"]["status"], "valid");
    assert_eq!(state["configuration"]["in_use"]["source"], "file");
    assert_eq!(state["configuration"]["problems"], json!([]));
    assert_eq!(state["runners"]["slots"], 3);
    assert_eq!(state["runners"]["running"], false);
    assert_eq!(state["runners"]["wanted"], false);
    assert_eq!(state["runners"]["reason"]["code"], "by_you");
    assert_eq!(state["activity"]["word"], "none");
    assert_eq!(state["activity"]["since"], "2023-11-14T22:13:20.000Z");
    let pools = state["pools"].as_array().unwrap();
    assert_eq!(pools.len(), 2);
    assert_eq!(pools[0]["name"], "r");
    assert_eq!(pools[0]["repository"], "o/r");
    assert_eq!(pools[0]["state"], "stopped");
    assert_eq!(pools[0]["has_token"], true);
    assert_eq!(pools[0]["runners_up"], 0);
    assert_eq!(pools[0]["runners"].as_array().unwrap().len(), 2);
    assert_eq!(pools[0]["runners"][1]["slot"], 2);
    assert_eq!(pools[0]["runners"][1]["state"], "stopped");
    assert_eq!(pools[1]["has_token"], false);
    assert_eq!(
        state["repositories"],
        json!([
            {"repository": "o/d", "has_token": false, "pools": ["d"]},
            {"repository": "o/r", "has_token": true, "pools": ["r"]},
        ])
    );
    assert_eq!(state["organizations"], json!([]));
    assert_eq!(state["leftovers"], json!([]));
    assert!(!state.to_string().contains(PLANTED));
    assert!(!log.text().contains(PLANTED));
}

#[test]
fn one_unreadable_token_is_said_in_the_state_with_its_fix() {
    let folder = Folder::new();
    folder.write("config.toml", TWO_POOLS);
    let tokens = MemoryTokenStore::default();
    tokens.fail_with_error(Some(StoreError::new("another build stored it")));
    let log = Lines::default();
    let state = built(&configured_with(&folder, &tokens, &log));
    for entry in state["repositories"].as_array().unwrap() {
        assert_eq!(
            entry["token_error"]["reason"], "token_unreadable",
            "{entry}"
        );
        assert!(
            entry["token_error"]["next_step"]
                .as_str()
                .unwrap()
                .contains("tokens set"),
            "{entry}"
        );
        assert_eq!(entry["has_token"], true);
    }
    assert!(
        log.text().contains("another build stored it"),
        "{}",
        log.text()
    );
    assert!(log.text().contains("tokens set"), "{}", log.text());
}

#[test]
fn an_on_demand_pool_gives_the_kind_and_code_of_its_token_s_failure() {
    let folder = Folder::new();
    folder.write(
        "config.toml",
        &TWO_POOLS.replace("runners = 2", "runners = 2\nscale_set = \"axpc-linux\""),
    );
    let tokens = MemoryTokenStore::default();
    tokens.fail_with_error(Some(StoreError::with(
        StoreErrorKind::NeedsUser,
        Some(-25308),
        "locked",
    )));
    let state = built(&configured_with(&folder, &tokens, &Lines::default()));
    assert_eq!(state["configuration"]["status"], "valid", "{state}");
    let listener = &state["pools"][0]["on_demand"];
    assert_eq!(listener["state"], "store_error", "{listener}");
    assert_eq!(listener["store_error_kind"], "needs_user");
    assert_eq!(listener["store_error_code"], -25308);
}

#[test]
fn a_token_that_one_read_misses_counts_as_stored() {
    let folder = Folder::new();
    folder.write("config.toml", TWO_POOLS);
    let tokens = MemoryTokenStore::default();
    let key = TokenKey::of("o", "r");
    tokens.set(&key, &Secret::new("fake".to_string())).unwrap();
    tokens.script_reads(&key, &[crate::token_store::MISS]);
    let state = built(&configured_with(&folder, &tokens, &Lines::default()));
    assert_eq!(state["pools"][0]["has_token"], true);
    assert_eq!(tokens.reads_of(&key), 2);
}

#[test]
fn a_missing_configuration_is_said_in_the_state() {
    let folder = Folder::new();
    let state = built(&configured(&folder));
    assert_eq!(state["configuration"]["status"], "missing");
    assert_eq!(state["configuration"].get("in_use"), None);
    assert_eq!(state["runners"]["reason"]["code"], "no_configuration");
    assert_eq!(state["runners"]["slots"], 0);
    assert_eq!(state["pools"], json!([]));
    let path = folder.path().join("config.toml");
    assert_eq!(state["configuration"]["path"], path.display().to_string());
}

/// an unknown key gives the table it is in and its line, and nothing of the key.
#[test]
fn an_unknown_key_of_config_toml_gives_its_table_and_line_and_not_its_text() {
    let text = format!("{TWO_POOLS}{PLANTED} = 1\n\n[pool.volumes]\n\"{PLANTED}\" = \"x\"\n");
    let (_folder, state, log) = with_file("config.toml", &text);
    assert_eq!(state["configuration"]["status"], "invalid");
    assert_eq!(state["runners"]["reason"]["code"], "invalid_configuration");
    let problems = state["configuration"]["problems"].as_array().unwrap();
    let unknown: Vec<&Value> = problems
        .iter()
        .filter(|problem| problem["message"] == "unknown key")
        .collect();
    assert_eq!(unknown.len(), 1, "{problems:?}");
    assert_eq!(unknown[0]["path"], "pool[1]");
    assert_eq!(unknown[0]["line"], 14);
    assert!(!state.to_string().contains(PLANTED), "{state}");
    assert!(log.contains("line 14: pool[1]: unknown key"), "{log}");
    assert!(!log.contains(PLANTED), "{log}");
}

#[test]
fn an_unknown_key_at_the_root_has_no_path() {
    let text = format!("{PLANTED} = 1\n{TWO_POOLS}");
    let (_folder, state, log) = with_file("config.toml", &text);
    let problem = &state["configuration"]["problems"][0];
    assert_eq!(problem.get("path"), None, "{problem}");
    assert_eq!(problem["line"], 1);
    assert_eq!(problem["message"], "unknown key");
    assert!(!state.to_string().contains(PLANTED));
    assert!(!log.contains(PLANTED), "{log}");
}

#[test]
fn a_file_that_is_not_toml_is_said_without_its_text() {
    for text in [
        format!("{PLANTED}\n"),
        format!("a = \"{PLANTED}\n"),
        format!("[{PLANTED}]\n[{PLANTED}]\n"),
        format!("{PLANTED} = 1\n{PLANTED} = 2\n"),
    ] {
        let (_folder, state, log) = with_file("config.toml", &text);
        assert_eq!(state["configuration"]["status"], "unreadable");
        let problem = &state["configuration"]["problems"][0];
        assert!(problem["line"].is_u64(), "{problem}");
        assert!(!state.to_string().contains(PLANTED), "{state}");
        assert!(!log.contains(PLANTED), "{log}");
    }
}

/// a `config.json` that breaks the rules is not converted; its problems have no line.
#[test]
fn an_unknown_key_of_config_json_is_not_repeated() {
    for text in [
        format!(r#"{{"{PLANTED}": 1}}"#),
        format!(r#"{{"imageName": "i", "repositories": [{{"{PLANTED}": 1}}]}}"#),
        format!(r#"{{"{PLANTED}": 1, "{}": 2}}"#, PLANTED.to_uppercase()),
    ] {
        let (folder, state, log) = with_file("config.json", &text);
        assert!(!folder.path().join("config.toml").exists());
        assert_eq!(state["configuration"]["status"], "missing");
        assert_eq!(state["configuration"]["migration"]["state"], "failed");
        assert_eq!(state["runners"]["reason"]["code"], "invalid_configuration");
        let problems = state["configuration"]["problems"].as_array().unwrap();
        assert!(!problems.is_empty());
        let lower = state.to_string().to_lowercase();
        assert!(!lower.contains(&PLANTED.to_lowercase()), "{state}");
        assert!(
            !log.to_lowercase().contains(&PLANTED.to_lowercase()),
            "{log}"
        );
    }
    let text = format!(r#"{{"imageName": "i", "repositories": [{{"{PLANTED}": 1}}]}}"#);
    let (_folder, state, _log) = with_file("config.json", &text);
    let problems = state["configuration"]["problems"].as_array().unwrap();
    assert!(
        problems.iter().any(|problem| {
            problem["path"] == "repositories[0]" && problem["message"] == "unknown field"
        }),
        "{problems:?}"
    );
}

#[test]
fn a_problem_that_names_a_value_keeps_it_in_the_state_and_not_in_the_log() {
    let text = TWO_POOLS.replace(
        "runners = 1",
        &format!("runners = 1\nlabels = [\"{PLANTED}\", \"{PLANTED}\"]"),
    );
    let (_folder, state, log) = with_file("config.toml", &text);
    let problems = state["configuration"]["problems"].to_string();
    assert!(problems.contains(PLANTED), "{problems}");
    assert!(log.contains("(left out)"), "{log}");
    assert!(!log.contains(PLANTED), "{log}");
}

#[test]
fn a_config_json_that_passes_is_converted_as_the_app_does() {
    let json = r#"{"imageName":"actions-runner:local","repositories":[
        {"owner":"o","repository":"r","name":"r","slots":1,"tokenPath":"C:\\no-such.token","volumes":[]}]}"#;
    let (folder, state, log) = with_file("config.json", json);
    assert!(folder.path().join("config.toml").exists());
    assert_eq!(state["configuration"]["status"], "valid", "{state}");
    assert_eq!(state["configuration"]["migration"]["state"], "migrated");
    assert!(state["configuration"]["migration"]["at"].is_string());
    assert_eq!(state["pools"][0]["name"], "r");
    assert!(log.contains("Migrated config.json"), "{log}");
}

#[test]
fn no_more_than_100_problems_are_listed_and_the_rest_are_counted() {
    let keys: String = (0..150).map(|number| format!("k{number} = 1\n")).collect();
    let (_folder, state, _log) = with_file("config.toml", &format!("{keys}{TWO_POOLS}"));
    let problems = state["configuration"]["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 100);
    assert_eq!(state["configuration"]["problems_omitted"], 50);
}

#[test]
fn rejected_json_keeps_only_the_bounded_prefix_through_migration_and_state() {
    let folder = Folder::new();
    let pool = r#"{"owner":"o","repository":"r","name":"r","slots":1,"tokenPath":"C:\\no-such.token","volumes":[]}"#;
    let pools = vec![pool; 500].join(",");
    folder.write(
        "config.json",
        &format!(r#"{{"imageName":"actions-runner:local","repositories":[{pools}]}}"#),
    );
    let log = Lines::default();
    let loaded = configured_with(&folder, &MemoryTokenStore::default(), &log);
    let Migration::Failed(crate::host_config::MigrationFailure::JsonRejected(lines)) =
        &loaded.loaded.migration
    else {
        panic!("expected a rejected JSON migration");
    };
    assert_eq!(lines.len(), 100);
    assert_eq!(loaded.problems.len(), 100);
    assert_eq!(loaded.problems_omitted, 500 * 499 - 100);
    assert_eq!(log.text().matches("Configuration problem:").count(), 100);
    let state = built(&loaded);
    assert_eq!(state["configuration"]["problems_omitted"], 500 * 499 - 100);
    assert!(!folder.path().join("config.toml").exists());
}

#[test]
fn launch_and_token_listing_keep_only_the_same_prefix_before_serializing() {
    let folder = Folder::new();
    let keys: String = (0..101)
        .map(|number| format!("{PLANTED}{number} = 1\n"))
        .collect();
    folder.write("config.toml", &format!("{keys}{TWO_POOLS}"));
    let launch = configured(&folder);
    let listing = super::super::config::for_list(
        folder.path(),
        crate::profile::Profile::Axpc,
        &MemoryTokenStore::default(),
    );
    for read in [&launch, &listing] {
        assert_eq!(read.loaded.problems.len(), 100);
        assert!(!read.loaded.problems.join(" ").contains(PLANTED));
        assert_eq!(read.problems.len(), 100);
        assert_eq!(read.problems_omitted, 1);
        let error = super::super::tokens::configuration_error(read);
        assert_eq!(error.data.problems_omitted, Some(1));
        assert_eq!(error.data.problems.unwrap().len(), 100);
    }
    assert_eq!(launch.problems, listing.problems);
}
