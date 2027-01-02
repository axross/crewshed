use super::*;
use crate::profile::Profile;
use crate::runtime::secret::Secret;
use crate::service::connection::Shared;
use crate::service::testing::{Folder, Lines, Peer, RUN_ID, TWO_POOLS, configured, reason, run};
use crate::token_store::MemoryTokenStore;
use crewshed_client::connection::MAX_MESSAGE_BYTES;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::time::timeout;

const MARKER: &str = "planted-token";
const LINK: &str = "https://github.com/o/r/actions/runs/42/job/99";

async fn service(oversized: bool, exercise: impl AsyncFnOnce(Arc<Shared>, TcpListener)) {
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let folder = Folder::new();
    folder.write("config.toml", TWO_POOLS);
    let store = Arc::new(MemoryTokenStore::default());
    let mut hub = Hub::new(run(), configured(&folder));
    hub.verification_base(format!("http://{}", listener.local_addr().unwrap()));
    let mut pools = hub.state().borrow().pools.clone();
    let mut repo = pools.remove(0);
    repo.repository = Some("o/r".into());
    repo.has_token = !oversized;
    let template = repo.runners[0].clone();
    repo.runners = (0..100)
        .map(|n| {
            let mut runner = template.clone();
            runner.registered_name = Some(format!("worker-{n}"));
            runner
        })
        .collect();
    let mut org = pools.remove(0);
    org.repository = None;
    org.organization = Some("org".into());
    org.runner_group = Some("group".into());
    org.has_token = !oversized;
    org.runners[0].workload = Some("member".into());
    let mut set = repo.clone();
    set.runners.clear();
    set.name = "scale".into();
    let name = if oversized {
        "s".repeat(MAX_MESSAGE_BYTES)
    } else {
        "set".into()
    };
    set.on_demand = Some(
        serde_json::from_value(json!({"name":name,"state":"stopped","cleanup_incomplete":false}))
            .unwrap(),
    );
    hub.fleet.pools = vec![repo, org, set];
    hub.publish();
    for key in [
        TokenKey::of("o", "r"),
        TokenKey::parse_organization("org").unwrap(),
    ] {
        store.set(&key, &Secret::new(MARKER.into())).unwrap();
    }
    let log = Lines::default();
    let worker = hub.github(store.clone(), &log, watch::channel(BTreeMap::new()).1);
    let (calls, requests) = mpsc::unbounded_channel();
    let (_ending, ending) = watch::channel(None);
    let shared = Arc::new(Shared {
        calls,
        state: hub.state(),
        ending,
        limits: Default::default(),
        run_id: RUN_ID.into(),
        core_version: "1".into(),
    });
    timeout(Duration::from_secs(30),async {
        tokio::select! {
            () = hub.run(requests,store,Profile::Axpc,std::future::pending(),()) => panic!("hub ended"),
            () = worker => panic!("worker ended"),
            () = exercise(shared,listener) => {}
        }
    }).await.unwrap();
    assert!(!log.text().contains(MARKER));
}

async fn serve(
    listener: &TcpListener,
    mut first: Peer,
    second: &mut Peer,
    missing_run_id: bool,
) -> Value {
    let id = first.send("github.get", json!({})).await;
    let mut seen = Vec::new();
    for _ in 0..4 {
        let mut request = BufReader::new(listener.accept().await.unwrap().0);
        let mut line = String::new();
        request.read_line(&mut line).await.unwrap();
        let path = line
            .split_whitespace()
            .nth(1)
            .unwrap()
            .split('?')
            .next()
            .unwrap()
            .to_string();
        loop {
            line.clear();
            assert!(request.read_line(&mut line).await.unwrap() > 0);
            if line == "\r\n" {
                break;
            }
        }
        if seen.is_empty() {
            second.send("github.get", json!({})).await;
            let status = second.ask("core.status", json!({})).await;
            assert!(status.get("result").is_some());
        }
        assert!(!seen.contains(&path));
        let body = match path.as_str() {
            "/orgs/org/actions/runners" => json!({"runners":[{"name":"member","status":"online"},{"name":"elsewhere"}]}),
            "/repos/o/r/actions/runners" => json!({"runners":(0..100).map(|n| json!({"name":format!("worker-{n}"),"status":"online","busy":true})).collect::<Vec<_>>()}),
            "/repos/o/r/actions/runs" => json!({"workflow_runs":[{"id":42}]}),
            "/repos/o/r/actions/runs/42/jobs" if missing_run_id => json!({"jobs":[
                {"id":99,"runner_name":"worker-99","status":"in_progress"}
            ]}),
            "/repos/o/r/actions/runs/42/jobs" => json!({"jobs":(0..100).map(|n| json!({
                "id":n,"run_id":42,"runner_name":format!("worker-{n}"),
                "name":format!("\u{202e}{MARKER}{}", "🦀".repeat(115)),
                "workflow_name":format!("ghp_0123456789abcdef {}", "例".repeat(98)), "html_url":"https://example.invalid/ignore",
                "status":"in_progress"
            })).collect::<Vec<_>>()}),
            _ => panic!("unexpected path"),
        }.to_string();
        seen.push(path);
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\nX-RateLimit-Limit: 100\r\nX-RateLimit-Remaining: 89\r\nX-RateLimit-Reset: 4102444800\r\n\r\n{body}",
            body.len()
        );
        request
            .get_mut()
            .write_all(response.as_bytes())
            .await
            .unwrap();
    }
    let answer = first.read().await;
    assert_eq!(answer["id"], id);
    answer["result"].clone()
}

#[tokio::test]
async fn concurrent_connections_share_one_refresh_and_receive_the_whole_snapshot() {
    service(false, async |shared, listener| {
        let mut first = Peer::connect(&shared, 64 * 1024);
        let mut second = Peer::connect(&shared, 64 * 1024);
        first.hello().await;
        second.hello().await;
        let invalid = first.ask("github.get", json!({"token":MARKER})).await;
        assert_eq!(reason(&invalid), "unknown_parameter");
        assert!(!invalid.to_string().contains(MARKER));
        let value = serve(&listener, first, &mut second, false).await;
        let again = async {
            assert_eq!(second.read().await["result"], value);
            assert_eq!(second.ask("github.get", json!({})).await["result"], value);
        };
        tokio::select! { _ = listener.accept() => panic!("extra request"), () = again => {} }
        let text = value.to_string();
        assert!((65537..MAX_MESSAGE_BYTES).contains(&text.len()));
        for hidden in [
            "omitted_",
            MARKER,
            "example.invalid",
            "ghp_",
            "\u{202e}",
            "elsewhere",
        ] {
            assert!(!text.contains(hidden));
        }
        assert_eq!(value["budget"]["remaining"], 89);
        assert!(
            value["budget"]["resets_at"]
                .as_str()
                .unwrap()
                .ends_with('Z')
        );
        assert!(
            value["repositories"][0]["checked_at"]
                .as_str()
                .unwrap()
                .ends_with('Z')
        );
        let last = &value["repositories"][0]["runners"][99];
        assert_eq!(last["name"], "worker-99");
        assert_eq!(last["job"]["url"], LINK);
        assert_eq!(
            value["organizations"][0]["runners"],
            json!([{"name":"member","github":"idle"}])
        );
        assert_eq!(value["scale_sets"][0]["name"], "set");
    })
    .await;
}

#[tokio::test]
async fn a_job_without_its_run_id_gives_no_link_and_keeps_the_runner_list() {
    service(false, async |shared, listener| {
        let mut first = Peer::connect(&shared, 64 * 1024);
        let mut second = Peer::connect(&shared, 64 * 1024);
        first.hello().await;
        second.hello().await;
        let value = serve(&listener, first, &mut second, true).await;
        let repo = &value["repositories"][0];
        let last = &repo["runners"][99];
        assert_eq!(last["name"], "worker-99");
        assert_eq!(last["github"], "busy");
        assert!(last["job"].is_null());
        assert!(!value.to_string().contains("/runs/0/"));
        assert!(repo["checked_at"].is_string());
        assert_eq!(repo["job_names"], "unreadable");
        assert_eq!(repo["job_names_cause"], "error");
    })
    .await;
}

#[tokio::test]
async fn an_oversized_github_answer_fails_without_an_abbreviated_result() {
    service(true, async |shared, _| {
        let mut peer = Peer::connect(&shared, 65536);
        peer.hello().await;
        let answer = peer.ask("github.get", json!({})).await;
        assert_eq!(reason(&answer), "answer_too_large");
        assert!(answer.get("result").is_none());
    })
    .await;
}

#[tokio::test]
async fn the_read_queue_is_bounded_and_disconnections_release_places() {
    use crewshed_client::envelope::Id;
    let (reads, batch) = watch::channel(Vec::new());
    let requests = Requests {
        reads,
        changes: mpsc::unbounded_channel().0,
    };
    let (to, mut answers) = mpsc::unbounded_channel();
    for n in 0..33 {
        requests.get(Reply {
            id: Id::Text(n.to_string()),
            to: to.clone(),
        });
    }
    assert_eq!(batch.borrow().len(), 32);
    assert_eq!(reason(&answers.recv().await.unwrap().document()), "busy");
    drop(answers);
    requests.disconnected();
    assert!(batch.borrow().is_empty());
}

#[tokio::test]
async fn a_changed_pending_scope_cannot_cancel_its_neighbors_or_publish_stale_names() {
    use crewshed_client::envelope::Id;
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let folder = Folder::new();
    folder.write("config.toml", TWO_POOLS);
    let store = Arc::new(MemoryTokenStore::default());
    let mut hub = Hub::new(run(), configured(&folder));
    hub.verification_base(format!("http://{}", listener.local_addr().unwrap()));
    let template = hub.state().borrow().pools[0].clone();
    hub.published.send_modify(|state| {
        Arc::make_mut(state).pools = ["a", "b", "c"]
            .map(|name| {
                let key = TokenKey::of("o", name);
                store.set(&key, &Secret::new(MARKER.into())).unwrap();
                let mut pool = template.clone();
                pool.repository = Some(key.to_string());
                pool.has_token = true;
                pool.runners.truncate(1);
                pool.runners[0].registered_name = Some(name.into());
                pool
            })
            .into();
    });
    let log = Lines::default();
    let worker = hub.github(store.clone(), &log, watch::channel(BTreeMap::new()).1);
    let requests = hub.github.as_ref().unwrap();
    let (to, mut answers) = mpsc::unbounded_channel();
    let read = |id: &str| {
        requests.get(Reply {
            id: Id::Text(id.into()),
            to: to.clone(),
        })
    };
    let clients = async {
        read("first");
        for name in ["a", "b", "c"] {
            let mut socket = BufReader::new(listener.accept().await.unwrap().0);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert!(socket.read_line(&mut headers).await.unwrap() > 0);
            }
            assert!(headers.starts_with(&format!("GET /repos/o/{name}/actions/runners?")));
            if name == "a" {
                read("second");
                let key = TokenKey::of("o", "b");
                store
                    .set(&key, &Secret::new("changed-token".into()))
                    .unwrap();
                requests.invalidate(key);
                hub.published.send_modify(|state| {
                    Arc::make_mut(state).pools[1].runners[0].registered_name =
                        Some("replacement".into());
                });
            }
            if name == "b" {
                assert!(headers.contains("changed-token"));
            }
            let body = json!({"runners":[{"name":name,"status":"online"},{"name":"replacement","status":"online"}]}).to_string();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket
                .get_mut()
                .write_all(response.as_bytes())
                .await
                .unwrap();
        }
        for id in ["first", "second"] {
            let answer = answers.recv().await.unwrap().document();
            assert_eq!(answer["id"], id);
            let repos = &answer["result"]["repositories"];
            for (i, name) in ["a", "replacement", "c"].iter().enumerate() {
                assert!(repos[i]["checked_at"].is_string());
                assert_eq!(
                    repos[i]["runners"],
                    json!([{"name":name,"github":"idle","job":null}])
                );
            }
        }
    };
    tokio::select! {
        () = worker => panic!("worker stopped"),
        result = timeout(Duration::from_secs(10), clients) => result.unwrap(),
    }
}
