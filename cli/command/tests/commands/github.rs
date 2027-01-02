use super::*;

#[test]
fn status_without_runners_needs_no_subscription_or_credentials() {
    let rig = Rig::new();
    rig.run(&["github", "status", "--follow"])
        .refused(15, "unknown_method");
    if !can_start() {
        return;
    }
    rig.started();
    let answer = rig.run(&["github", "status"]);
    assert_eq!(answer.code, 0, "{answer:?}");
    valid("github status", &answer.document());
    assert_eq!(
        answer.document(),
        json!({"budget":null,"repositories":[],"organizations":[],"scale_sets":[]})
    );
}

#[cfg(unix)]
#[test]
fn a_core_without_github_get_includes_the_version_notice_in_one_json_error() {
    let ran = with_peer("0.0.0-0", vec![], |rig, _| rig.run(&["github", "status"]));
    assert_eq!(ran.code, 15, "{ran:?}");
    assert!(ran.out.is_empty());
    let error: Value = serde_json::from_str(&ran.err).unwrap();
    valid("error", &error);
    assert_eq!(error["reason"], "core_too_old");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("the core lacks this command"));
    assert!(message.contains("older than this command"));
}

#[cfg(unix)]
#[test]
fn the_last_job_group_and_scale_set_reach_both_outputs_and_wrong_links_are_refused() {
    let url = "https://github.com/o/r/actions/runs/42/job/99";
    let at = "2026-01-01T00:00:00.000Z";
    let mut value = json!({
        "budget":{"remaining":98,"limit":100,"resets_at":at,"seen_at":at,"level":"normal"},
        "repositories":[{
            "repository":"o/r","status":"ok","checked_at":at,"retry_at":null,
            "job_names":"shown","job_names_cause":null,"job_names_retry_at":null,
            "runners":(0..500).map(|n| json!({"name":format!("runner-{n}"),"github":"busy",
                "job":{"workflow":"Workflow","name":"Tests","run_id":42,"job_id":99,"url":url}})).collect::<Vec<_>>()
        }],
        "organizations":[{"organization":"org","runner_group":"group","checked_at":at,"status":"ok","runners":[{"name":"member","github":"idle"}]}],
        "scale_sets":[{"pool":"build","repository":"o/r","name":"scale","assigned":2,"running":1,"registered_idle":null}]
    });
    assert!(value.to_string().len() > 65536);
    let read = |result: &Value, json: bool| {
        with_peer(
            env!("CARGO_PKG_VERSION"),
            vec![("github.get", json!({}), json!({"result":result}))],
            |rig, _| {
                if json {
                    return rig.run(&["github", "status"]);
                }
                let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_crewshed"));
                command
                    .arg("--test-root")
                    .arg(&rig.root)
                    .args(["github", "status"]);
                common::ran(&mut command)
            },
        )
    };
    let answer = read(&value, true);
    assert_eq!(answer.code, 0, "{}", answer.err);
    valid("github status", &answer.document());
    assert_eq!(answer.document(), value);
    let human = read(&value, false);
    assert_eq!(human.code, 0, "{}", human.err);
    for text in [
        "98 of 100",
        "runner-499",
        url,
        "group",
        "member",
        "scale",
        at,
    ] {
        assert!(human.out.contains(text), "{text}");
    }
    value["repositories"][0]["runners"][0]["job"]["url"] =
        json!("https://example.invalid/untrusted");
    let rejected = read(&value, true);
    rejected.refused(13, "operation_failed");
    assert!(!rejected.err.contains("example.invalid"));
}
