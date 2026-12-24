//! a routing label edit, checked and then applied, through a session connected to the
//! library's own agent on a scratch host.

use std::ffi::OsString;
use std::sync::Arc;
use std::time::Duration;

use crewshed_core::agent::config::ConfigRead;
use crewshed_core::agent::{AgentOptions, Launch};
use crewshed_core::token_store::MemoryTokenStore;
use crewshed_session::{ConfigAnswer, ConfigRequest, Handle};
use serde_json::json;

use crate::support::{FAKE_DOCKER, NoLauncher, ONE_POOL, Scratch, run_session};

async fn read_config(handle: &Handle) -> ConfigRead {
    let ConfigAnswer::Read(file) = handle.config(ConfigRequest::Read).await.unwrap() else {
        panic!("expected a configuration file");
    };
    file
}

#[tokio::test(flavor = "current_thread")]
async fn a_real_agent_applies_a_checked_routing_label_edit() {
    let scratch = Scratch::new();
    scratch.write_config(ONE_POOL);
    let agent = {
        let root = scratch.path().to_path_buf();
        let engine = scratch.docker().into_os_string();
        std::thread::spawn(move || {
            let mut options = AgentOptions::new(Launch::Stopped);
            options.test_root = Some(&root);
            options.docker = Some(std::ffi::OsStr::new(FAKE_DOCKER));
            options.docker_environment = vec![(OsString::from("FAKE_DOCKER_DIR"), engine)];
            options.store = Some(Arc::new(MemoryTokenStore::default()));
            crewshed_core::agent::run(options, &mut std::io::stderr())
        })
    };

    crate::support::wait_for_agent(&scratch).await;
    let running = run_session(scratch.roots(), Arc::new(NoLauncher));
    running
        .screens
        .until("the list of pools", Duration::from_secs(30), |shown| {
            shown.view.list().is_some_and(|list| !list.pools.is_empty())
        })
        .await;

    let file = read_config(&running.handle).await;
    assert_eq!(file.status, "valid");
    let label = "scratch-runners";
    let edit = |check| ConfigRequest::Edit {
        revision: file.revision.clone(),
        edits: json!([{"op": "set", "path": "routing_label", "value": label}]),
        check,
    };
    let ConfigAnswer::Change(preview) = running.handle.config(edit(true)).await.unwrap() else {
        panic!("expected a preview");
    };
    assert_eq!(read_config(&running.handle).await, file);
    let ConfigAnswer::Change(applied) = running.handle.config(edit(false)).await.unwrap() else {
        panic!("expected an applied edit");
    };
    assert_eq!(applied, preview);
    let saved = read_config(&running.handle).await;
    assert_eq!(saved.settings["routing_label"], label);
    assert_eq!(saved.revision, applied.revision);

    running.handle.quit();
    // the session ends first: joining the agent's thread blocks this runtime's only thread
    tokio::time::timeout(Duration::from_secs(60), running.ended)
        .await
        .expect("the app ended")
        .unwrap();
    assert_eq!(agent.join().unwrap(), 0);
}
