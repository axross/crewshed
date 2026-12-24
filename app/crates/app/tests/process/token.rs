//! a token entered in the window reaches the agent in `token_set`, and the app keeps no
//! copy: the agent here is the library's own, on a scratch host with a token store in
//! memory.

use std::ffi::OsString;
use std::sync::Arc;
use std::time::Duration;

use crewshed_core::agent::{AgentOptions, Launch};
use crewshed_core::token_store::{MemoryTokenStore, TokenKey, TokenStore};

use crate::support::{FAKE_DOCKER, NoLauncher, ONE_POOL, Scratch, run_session};

/// plainly not credentials.
const TOKEN: &str = "not-a-real-token-0123456789";
const REFUSED: &str = "zq9-NOT-REAL-refused-xj8-vk7";

#[tokio::test(flavor = "current_thread")]
async fn a_token_entered_in_the_window_reaches_the_agents_store_and_nothing_else_holds_it() {
    let scratch = Scratch::new();
    scratch.write_config(ONE_POOL);
    let store = Arc::new(MemoryTokenStore::default());
    let agent = {
        let store = Arc::clone(&store);
        let root = scratch.path().to_path_buf();
        let engine = scratch.docker().into_os_string();
        std::thread::spawn(move || {
            let mut options = AgentOptions::new(Launch::Stopped);
            options.test_root = Some(&root);
            options.docker = Some(std::ffi::OsStr::new(FAKE_DOCKER));
            options.docker_environment = vec![(OsString::from("FAKE_DOCKER_DIR"), engine)];
            options.store = Some(store);
            crewshed_core::agent::run(options, &mut std::io::stderr())
        })
    };

    crate::support::wait_for_agent(&scratch).await;
    let running = run_session(scratch.roots(), Arc::new(NoLauncher));
    running
        .screens
        .until("the list of pools", Duration::from_secs(30), |shown| {
            shown.view.list().is_some()
        })
        .await;

    // a store that fails makes the agent refuse the token, and the view says so
    store.fail_with(Some("test store unavailable"));
    running
        .handle
        .set_token("o/r".to_string(), REFUSED.to_string())
        .await
        .expect("the agent answered");
    running
        .screens
        .until("the refusal", Duration::from_secs(10), |shown| {
            let row = shown.view.list().and_then(|list| list.tokens.rows.first());
            row.and_then(|row| row.status.as_deref())
                .is_some_and(|status| status.starts_with("Not saved:"))
        })
        .await;
    store.fail_with(None);
    assert!(store.get(&TokenKey::of("o", "r")).unwrap().is_none());

    running
        .handle
        .set_token("o/r".to_string(), format!("  {TOKEN}\n"))
        .await
        .expect("the agent stored the token");

    let stored = store
        .get(&TokenKey::of("o", "r"))
        .unwrap()
        .expect("the token reached the store");
    assert_eq!(
        stored.expose(),
        TOKEN,
        "the token is trimmed, and nothing else"
    );

    running.handle.quit();
    // the session ends first: joining the agent's thread blocks this runtime's only thread
    tokio::time::timeout(Duration::from_secs(60), running.ended)
        .await
        .expect("the app ended")
        .unwrap();
    assert_eq!(agent.join().unwrap(), 0);

    // no view the window was given, and no line the app or the agent logged, holds a
    // token. each is first shown to hold what it would be found in
    let seen = serde_json::to_string(&running.screens.all()).unwrap();
    let app_log = running.log.text();
    let agent_log: String = std::fs::read_dir(scratch.path().join("logs"))
        .unwrap()
        .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
        .collect();
    assert!(seen.contains("Not saved:"), "{seen}");
    assert!(
        app_log.contains("A token for o/r was not saved:"),
        "{app_log}"
    );
    assert!(agent_log.contains("The agent is running."), "{agent_log}");
    for secret in [TOKEN, REFUSED] {
        assert!(!seen.contains(secret), "a view holds the token");
        assert!(!app_log.contains(secret), "the app's log holds the token");
        assert!(
            !agent_log.contains(secret),
            "the agent's log holds the token"
        );
    }
}
