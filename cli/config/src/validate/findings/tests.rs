use super::*;
use crate::validate::{Failure, validate_toml_with, validate_with};

const PLANTED: &str = "ghp_plantedplantedplantedplantedplanted";
const RULE: CheckoutRule<'static> = CheckoutRule::Above(None);

/// the problems in today's text.
fn today(outcome: Result<impl std::fmt::Debug, Failure>) -> Vec<String> {
    match outcome {
        Err(Failure::Invalid(problems)) => problems,
        Err(Failure::Unreadable(problem)) => vec![problem],
        Ok(plan) => panic!("passed: {plan:?}"),
    }
}

/// every problem but an unknown key has today's words, path and line.
#[test]
fn the_parts_of_a_problem_of_config_toml_give_todays_text() {
    let text = r#"schema_version = 1
routing_label = "AXPC"
image_name = 3

[[pool]]
name = "r"
repository = "o/r"
runners = 0
labels = ["x", "x"]

[[pool]]
name = "r"
"#;
    let findings = of_toml(text.as_bytes(), Profile::Axpc, RULE);
    let written: Vec<String> = findings
        .iter()
        .map(|finding| {
            let line = finding.line.map(|line| format!("line {line}: "));
            let path = finding.path.as_ref().map(|path| format!("{path}: "));
            format!(
                "{}{}{}",
                line.unwrap_or_default(),
                path.unwrap_or_default(),
                finding.message
            )
        })
        .collect();
    let outcome = validate_toml_with(text.as_bytes(), Profile::Axpc, RULE).outcome;
    assert!(findings.len() > 4, "{findings:?}");
    assert_eq!(written, today(outcome));
}

#[test]
fn the_parts_of_a_problem_of_config_json_give_todays_text() {
    let text = br#"{"imageName": 3, "repositories": [{"owner": "o", "slots": 0}]}"#;
    let findings = of_json(text, Profile::Axpc, RULE);
    let written: Vec<String> = findings
        .iter()
        .map(|finding| {
            let path = finding.path.clone().unwrap_or("configuration".to_string());
            format!("{path}: {}", finding.message)
        })
        .collect();
    let outcome = validate_with(text, Profile::Axpc, RULE).outcome;
    assert!(findings.len() > 3, "{findings:?}");
    assert_eq!(written, today(outcome));
    assert!(findings.iter().all(|finding| finding.line.is_none()));
}

#[test]
fn a_file_that_passes_has_no_problem() {
    assert_eq!(of_toml(VALID.as_bytes(), Profile::Axpc, RULE), Vec::new());
}

const VALID: &str = r#"schema_version = 1
routing_label = "axpc"
image_name = "actions-runner:local"

[[pool]]
name = "r"
repository = "o/r"
runners = 1
"#;

#[test]
fn a_file_that_cannot_be_read_gives_one_problem_with_its_line() {
    let findings = of_toml(b"a = 1\n=", Profile::Axpc, RULE);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].line, Some(2));
    assert!(!findings[0].message.starts_with("line "), "{findings:?}");
    let findings = of_toml(b"\xff", Profile::Axpc, RULE);
    assert_eq!(findings.len(), 1);
    assert!(!findings[0].message.is_empty());
    let findings = of_json(b"{\n}}", Profile::Axpc, RULE);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].line, Some(2));
}

#[test]
fn two_keys_that_differ_in_case_are_named_without_their_text() {
    let text = format!(r#"{{"{PLANTED}": 1, "{}": 2}}"#, PLANTED.to_uppercase());
    let findings = of_json(text.as_bytes(), Profile::Axpc, RULE);
    assert_eq!(findings.len(), 1);
    assert!(!format!("{findings:?}").to_lowercase().contains(PLANTED));
}

#[test]
fn bounded_validation_keeps_the_order_and_leaves_unknown_keys_out_of_both_results() {
    for count in [100_u32, 101] {
        let keys: String = (0..count)
            .map(|index| format!("{PLANTED}{index} = 1\n"))
            .collect();
        let file = format!("{keys}{VALID}");
        let (validation, found, omitted) = check_toml(file.as_bytes(), Profile::Axpc, RULE);
        assert_eq!(omitted, count - 100);
        assert_eq!(found.len(), 100);
        for (line, problem) in (1..=100).zip(&found) {
            assert_eq!(problem.line, Some(line));
            assert_eq!(problem.path, None);
            assert_eq!(problem.message, "unknown key");
        }
        assert!(!format!("{validation:?}{found:?}").contains(PLANTED));
        assert_eq!(today(validation.outcome).len(), 100);
        let app = today(validate_toml_with(file.as_bytes(), Profile::Axpc, RULE).outcome);
        assert_eq!(app.len(), count as usize);
        assert!(app.last().unwrap().contains(PLANTED));
    }
}

#[test]
fn a_large_repeated_pool_has_two_conflicts_per_pair_and_the_same_prefix_as_the_app() {
    let (header, pool) = VALID.split_once("[[pool]]").unwrap();
    let file = |count| format!("{header}{}", format!("[[pool]]{pool}").repeat(count));
    let count = 8_000;
    let input = file(count);
    assert!(input.len() as u64 <= crate::MAX_CONFIG_BYTES);
    let (validation, found, omitted) = check_toml(input.as_bytes(), Profile::Axpc, RULE);
    assert_eq!(today(validation.outcome).len(), 100);
    assert_eq!(omitted as usize, count * (count - 1) - 100);
    let complete = of_toml(file(12).as_bytes(), Profile::Axpc, RULE);
    assert_eq!(complete.len(), 132);
    assert_eq!(found, complete[..100]);
}

#[test]
fn mixed_collision_counts_follow_changes_of_target_name_and_labels() {
    let mut input = VALID.to_string();
    for (target, name, label) in [("r", "r", "axpc"), ("d", "r", "axpc"), ("d", "b", "new")] {
        let pool = format!(
            "[[pool]]\nname = '{name}'\nrepository = 'o/{target}'\nrunners = 1\nlabels = ['{label}']\n"
        );
        input.push_str(&pool.repeat(17));
    }
    let complete = of_toml(input.as_bytes(), Profile::Axpc, RULE);
    let (_, found, omitted) = check_toml(input.as_bytes(), Profile::Axpc, RULE);
    assert_eq!(found, complete[..100]);
    assert_eq!(found.len() + omitted as usize, complete.len());
}

#[test]
fn json_keeps_no_unknown_key_in_either_result_including_a_parser_failure() {
    for text in [
        format!(r#"{{"{PLANTED}": 1}}"#),
        format!(r#"{{"{PLANTED}": 1, "{}": 2}}"#, PLANTED.to_uppercase()),
    ] {
        let (validation, found, omitted) = check_json(text.as_bytes(), Profile::Axpc, RULE);
        assert!(validation.outcome.is_err());
        assert!(!found.is_empty());
        assert_eq!(omitted, 0);
        assert!(
            !format!("{validation:?}{found:?}")
                .to_lowercase()
                .contains(PLANTED)
        );
    }
}
