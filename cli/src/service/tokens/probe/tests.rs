use std::net::Ipv4Addr;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::time::timeout;

use crate::runtime::registration::HttpLimits;

use super::*;

const MARKER: &str = "probe-test-marker";
const RUNNERS: &str = "GET /repos/owner/repo/actions/runners?per_page=1 HTTP/1.1";
const RUNS: &str = "GET /repos/owner/repo/actions/runs?per_page=1 HTTP/1.1";
const EMPTY: &str = r#"{"total_count":0,"runners":[]}"#;

async fn loopback(limits: HttpLimits) -> (TcpListener, GitHubReader) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let reader = GitHubReader::new(Some(&base), limits).unwrap();
    assert_eq!(reader.base_url(), base);
    (listener, reader)
}

async fn exercise(
    owner: Owner,
    responses: &[(&str, u16, &str, &str)],
) -> (AccessCheck, Option<AccessCheck>) {
    let (listener, reader) = loopback(HttpLimits::default()).await;
    let token = Secret::new(MARKER.into());
    let mut expected = responses.iter();
    let serve = async {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            let (request, status, headers, body) = expected.next().unwrap();
            let mut socket = BufReader::new(stream);
            let mut line = String::new();
            socket.read_line(&mut line).await.unwrap();
            assert_eq!(line.trim_end(), *request);
            let mut authorized = false;
            loop {
                line.clear();
                assert_ne!(socket.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                authorized |= line
                    .trim_end()
                    .eq_ignore_ascii_case(&format!("authorization: Bearer {MARKER}"));
            }
            assert!(authorized);
            let response = format!(
                "HTTP/1.1 {status} Stub\r\nConnection: close\r\nContent-Length: {}\r\nX-Accepted-GitHub-Permissions: administration=write, actions=read, {MARKER}\r\n{headers}\r\n{body}",
                body.len(),
            );
            socket
                .get_mut()
                .write_all(response.as_bytes())
                .await
                .unwrap();
        }
    };
    let results = tokio::select! {
        () = serve => unreachable!(),
        result = timeout(Duration::from_secs(5), check(&reader, &owner, &token)) => result.unwrap(),
    };
    assert!(expected.next().is_none());
    let report = serde_json::to_string(&results).unwrap();
    assert!(!report.contains(MARKER));
    assert!(!report.contains("administration=write"));
    results
}

#[tokio::test]
async fn public_workflow_runs_are_readable_without_proving_a_grant() {
    let (runner, workflow) = exercise(
        Owner::Repository("owner/repo".into()),
        &[
            (RUNNERS, 200, "", EMPTY),
            (
                RUNS,
                200,
                "",
                r#"{"workflow_runs":[{"name":"probe-test-marker"}]}"#,
            ),
        ],
    )
    .await;
    assert_eq!(runner.state, "readable");
    let workflow = workflow.unwrap();
    assert_eq!(workflow.state, "readable");
    assert!(workflow.next_step.contains("without a token"));
}

#[tokio::test]
async fn a_denied_or_malformed_workflow_list_preserves_runner_access() {
    for (status, body, reason) in [
        (403, r#"{"message":"probe-test-marker"}"#, "access_denied"),
        (200, EMPTY, "invalid_response"),
    ] {
        let (runner, workflow) = exercise(
            Owner::Repository("owner/repo".into()),
            &[(RUNNERS, 200, "", EMPTY), (RUNS, status, "", body)],
        )
        .await;
        assert_eq!(runner.state, "readable");
        assert_eq!(workflow.unwrap().reason, reason);
    }
}

#[tokio::test]
async fn organizations_only_check_the_runner_list() {
    let (runner, workflow) = exercise(
        Owner::Organization("owner".into()),
        &[(
            "GET /orgs/owner/actions/runners?per_page=1 HTTP/1.1",
            200,
            "",
            EMPTY,
        )],
    )
    .await;
    assert_eq!(runner.state, "readable");
    assert!(workflow.is_none());
}

#[tokio::test]
async fn required_failures_skip_workflows_and_distinguish_inconclusive_reads() {
    for (status, headers, body, state, reason) in [
        (
            401,
            "",
            r#"{"message":"probe-test-marker"}"#,
            "failed",
            "token_rejected",
        ),
        (403, "", "", "failed", "access_denied"),
        (
            403,
            "X-RateLimit-Remaining: 0\r\n",
            "",
            "inconclusive",
            "rate_limited",
        ),
        (
            403,
            "Retry-After: 10\r\n",
            "",
            "inconclusive",
            "rate_limited",
        ),
        (
            403,
            "",
            r#"{"message":"Secondary rate limit"}"#,
            "inconclusive",
            "rate_limited",
        ),
        (429, "", "", "inconclusive", "rate_limited"),
        (404, "", "", "inconclusive", "not_found"),
        (
            302,
            "Location: /redirected\r\n",
            "",
            "inconclusive",
            "invalid_response",
        ),
        (503, "", "", "inconclusive", "invalid_response"),
        (
            200,
            "",
            r#"{"runners":[false]}"#,
            "inconclusive",
            "invalid_response",
        ),
        (
            200,
            "",
            "probe-test-marker",
            "inconclusive",
            "invalid_response",
        ),
    ] {
        let (runner, workflow) = exercise(
            Owner::Repository("owner/repo".into()),
            &[(RUNNERS, status, headers, body)],
        )
        .await;
        assert_eq!(runner.state, state);
        assert_eq!(runner.reason, reason);
        assert!(!runner.next_step.is_empty());
        assert_eq!(workflow.unwrap().state, "not_checked");
    }
}

#[tokio::test]
async fn a_stalled_server_reaches_the_readers_timeout() {
    let limits = HttpLimits {
        total_timeout: Duration::from_millis(100),
        ..HttpLimits::default()
    };
    let (_listener, reader) = loopback(limits).await;
    let owner = Owner::Repository("owner/repo".into());
    let token = Secret::new(MARKER.into());
    let (runner, _) = timeout(Duration::from_secs(5), check(&reader, &owner, &token))
        .await
        .unwrap();
    assert_eq!(runner.state, "inconclusive");
    assert_eq!(runner.reason, "github_unreachable");
}
