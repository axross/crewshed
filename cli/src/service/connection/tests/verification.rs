use super::*;

#[path = "../../../../client/tests/support/schema.rs"]
mod schema;

fn matches_pattern(pattern: &str, text: &str) -> bool {
    regex::Regex::new(pattern).unwrap().is_match(text)
}

#[tokio::test]
async fn verification_accepts_one_name_up_to_its_advertised_limit_or_no_name() {
    let core = core();
    let mut peer = core.peer().await;
    let catalogue = peer.ask("core.describe", json!({})).await;
    let method = catalogue["result"]["methods"]
        .as_array()
        .unwrap()
        .iter()
        .find(|method| method["name"] == "tokens.verify")
        .unwrap();
    let params = &method["params"];
    let result = &method["result"];
    let login = "a".repeat(100);
    let repository = format!("{login}/{}", "r".repeat(100));
    for request in [
        json!({}),
        json!({"organization":login}),
        json!({"repository":repository}),
    ] {
        schema::wrong(params, params, &request).unwrap();
        let answer = peer.ask("tokens.verify", request.clone()).await;
        schema::wrong(result, result, &answer["result"]).unwrap();
        let rows = answer["result"]["tokens"].as_array().unwrap();
        if request == json!({}) {
            assert_eq!(rows.len(), 2);
        } else {
            assert_eq!(rows.len(), 1);
            for (field, name) in request.as_object().unwrap() {
                assert_eq!(&rows[0][field], name);
            }
        }
        for row in rows {
            assert_eq!(row["runners"]["state"], "failed");
            assert_eq!(row["runners"]["reason"], "token_missing");
        }
    }
    for request in [
        json!({"organization":format!("{login}x")}),
        json!({"repository":format!("{repository}x")}),
        json!({"repository":format!("{login}x/r")}),
        json!({"repository":"o/.."}),
        json!({"repository":"o/r","organization":"o"}),
        json!({"organization":42}),
        json!({"planted":"planted"}),
    ] {
        assert!(schema::wrong(params, params, &request).is_err());
        let answer = peer.ask("tokens.verify", request).await;
        assert_eq!(answer["error"]["code"], -32602);
        assert!(!answer.to_string().contains(&login));
        assert!(!answer.to_string().contains("planted"));
    }
}

#[cfg(debug_assertions)]
mod loopback {
    use super::*;
    use tokio::net::TcpListener;

    #[derive(Default)]
    struct Credentials {
        crewshed: MemoryTokenStore,
        marshal: MemoryTokenStore,
        unreadable: Option<TokenKey>,
        reads: Mutex<Vec<String>>,
    }

    impl TokenStore for Credentials {
        fn get(&self, key: &TokenKey) -> Result<Option<Secret>, StoreError> {
            self.reads.lock().unwrap().push(key.to_string());
            if self.unreadable.as_ref() == Some(key) {
                return Err(StoreError::new("planted store detail"));
            }
            self.crewshed.get(key)
        }

        fn set(&self, _: &TokenKey, _: &Secret) -> Result<(), StoreError> {
            panic!("verification wrote a credential")
        }

        fn remove(&self, _: &TokenKey) -> Result<(), StoreError> {
            panic!("verification removed a credential")
        }
    }

    async fn start(store: Arc<dyn TokenStore>) -> (Core, TcpListener) {
        let github = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let base = format!("http://{}", github.local_addr().unwrap());
        let core = Core::with_store(Limits::default(), |hub| hub.verification_base(base), store);
        (core, github)
    }

    async fn offline(peer: &mut Peer, github: &TcpListener, params: Value) -> Value {
        tokio::select! {
            biased;
            _ = github.accept() => panic!("unexpected GitHub request"),
            answer = peer.ask("tokens.verify", params) => answer,
        }
    }

    #[tokio::test]
    async fn disconnecting_during_a_runner_get_releases_the_token_queue_before_the_http_timeout() {
        let store = Arc::new(MemoryTokenStore::default());
        let first = TokenKey::of("o", "d");
        let second = TokenKey::of("o", "r");
        for key in [&first, &second] {
            store
                .set(key, &Secret::new("planted-value".into()))
                .unwrap();
        }
        let (core, github) = start(store.clone()).await;
        let mut leaving = core.peer().await;
        let mut remaining = core.peer().await;
        leaving.send("tokens.verify", json!({})).await;
        let held = timeout(Duration::from_secs(5), async {
            let (stream, _) = github.accept().await.unwrap();
            let mut request = BufReader::new(stream);
            let mut line = String::new();
            request.read_line(&mut line).await.unwrap();
            assert_eq!(
                line,
                "GET /repos/o/d/actions/runners?per_page=1 HTTP/1.1\r\n"
            );
            request
        })
        .await
        .unwrap();
        let listed = timeout(Duration::from_secs(2), async {
            let id = remaining.send("tokens.list", json!({})).await;
            remaining.ask("core.status", json!({})).await;
            leaving.write.shutdown().await.unwrap();
            leaving.served.await.unwrap();
            let answer = tokio::select! {
                biased;
                _ = github.accept() => panic!("verification continued after disconnect"),
                answer = remaining.read() => answer,
            };
            assert_eq!(answer["id"], id);
            answer
        })
        .await
        .unwrap();
        let rows = listed["result"]["tokens"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row["has_token"] == true));
        assert_eq!(store.reads_of(&first), 2);
        assert_eq!(store.reads_of(&second), 1);
        drop(held);
    }

    #[tokio::test]
    async fn repeated_misses_after_a_successful_save_mean_unreadable_in_named_and_bulk_checks() {
        use crate::token_store::{MISS, REREADS};

        let store = Arc::new(MemoryTokenStore::default());
        let (core, github) = start(store.clone()).await;
        let mut peer = core.peer().await;
        let saved = peer
            .ask(
                "tokens.set",
                json!({"repository":"o/r","token":"planted-value"}),
            )
            .await;
        assert_eq!(saved["result"]["repository"], "o/r");
        let key = TokenKey::of("o", "r");
        let misses = vec![MISS; usize::try_from(1 + REREADS).unwrap()];
        for params in [json!({"repository":"o/r"}), json!({})] {
            let reads = store.reads_of(&key);
            store.script_reads(&key, &misses);
            let answer = offline(&mut peer, &github, params.clone()).await;
            assert_eq!(store.reads_of(&key) - reads, 1 + REREADS);
            assert!(!answer.to_string().contains("planted-value"));
            let rows = answer["result"]["tokens"].as_array().unwrap();
            if params == json!({}) {
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0]["repository"], "o/d");
                assert_eq!(rows[0]["runners"]["reason"], "token_missing");
            } else {
                assert_eq!(rows.len(), 1);
            }
            let stored = rows.last().unwrap();
            assert_eq!(stored["repository"], "o/r");
            assert_eq!(stored["runners"]["state"], "failed");
            assert_eq!(stored["runners"]["reason"], "token_unreadable");
            assert!(
                stored["runners"]["next_step"]
                    .as_str()
                    .unwrap()
                    .contains("tokens set")
            );
            assert_eq!(stored["workflows"]["state"], "not_checked");
        }
        let disk = peer.ask("config.read", json!({})).await;
        let file = TWO_POOLS.replace("o/r", "o/new");
        let released = peer
            .ask(
                "config.apply",
                json!({"file":file, "revision":disk["result"]["revision"]}),
            )
            .await;
        assert_eq!(
            released["result"]["repositories_released"],
            json!(["o/r"]),
            "{released}"
        );
        store.script_reads(&key, &misses);
        let answer = offline(&mut peer, &github, json!({"repository":"o/r"})).await;
        assert_eq!(
            answer["result"]["tokens"][0]["runners"]["reason"],
            "token_unreadable"
        );
        assert_eq!(store.keys(), [key]);
    }

    #[tokio::test]
    async fn only_bulk_verification_needs_a_valid_current_file_and_neither_reads_marshal() {
        let store = Arc::new(Credentials::default());
        let key = TokenKey::of("o", "removed");
        store
            .marshal
            .set(&key, &Secret::new("planted-marshal".into()))
            .unwrap();
        let (core, github) = start(store.clone()).await;
        let mut peer = core.peer().await;
        let before = peer.ask("state.get", json!({})).await;
        let path = before["result"]["configuration"]["path"].as_str().unwrap();
        std::fs::remove_file(path).unwrap();
        let absent = offline(&mut peer, &github, json!({})).await;
        assert_eq!(reason(&absent), "no_configuration");
        assert!(std::fs::metadata(path).is_err());
        let header = TWO_POOLS.split_once("[[pool]]").unwrap().0;
        for (file, expected) in [
            ("planted = [", "config_unusable"),
            (header, "config_invalid"),
        ] {
            std::fs::write(path, file).unwrap();
            let invalid = offline(&mut peer, &github, json!({})).await;
            assert_eq!(reason(&invalid), expected);
            assert!(!invalid.to_string().contains("planted"));
            assert_eq!(std::fs::read_to_string(path).unwrap(), file);
        }
        assert!(store.reads.lock().unwrap().is_empty());
        let named = offline(&mut peer, &github, json!({"repository":"o/removed"})).await;
        assert!(!named.to_string().contains("planted"));
        let rows = named["result"]["tokens"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["repository"], "o/removed");
        assert_eq!(rows[0]["runners"]["reason"], "token_missing");
        assert_eq!(rows[0]["workflows"]["state"], "not_checked");
        assert_eq!(store.marshal.reads_of(&key), 0);
        assert_eq!(
            store.crewshed.reads_of(&key),
            1 + crate::token_store::REREADS
        );
        assert!(
            store
                .reads
                .lock()
                .unwrap()
                .iter()
                .all(|name| name == key.as_str())
        );
        assert_eq!(store.marshal.keys(), [key]);
        assert_eq!(
            peer.ask("state.get", json!({})).await["result"],
            before["result"]
        );
    }

    const TARGETS: &str = r#"schema_version = 1
routing_label = "axpc"
image_name = "actions-runner:local"
[[pool]]
name = "locked"
repository = "o/locked"
runners = 1
labels = ["locked"]
[[pool]]
name = "first"
repository = "O/R"
runners = 1
labels = ["first"]
[[pool]]
name = "second"
repository = "o/r"
runners = 1
labels = ["second"]
[[pool]]
name = "org"
organization = "O"
runner_group = "private"
runners = 1
labels = ["org"]
"#;

    #[tokio::test]
    async fn all_missing_targets_appear_once_without_contacting_github() {
        let store = Arc::new(Credentials::default());
        let (core, github) = start(store).await;
        let mut peer = core.peer().await;
        let before = peer.ask("state.get", json!({})).await;
        let path = before["result"]["configuration"]["path"].as_str().unwrap();
        std::fs::write(path, TARGETS).unwrap();
        let answer = offline(&mut peer, &github, json!({})).await;
        let rows = answer["result"]["tokens"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0]["repository"], "o/locked");
        assert_eq!(rows[1]["repository"], "o/r");
        assert_eq!(rows[2]["organization"], "o");
        for row in rows {
            assert_eq!(row["runners"]["reason"], "token_missing");
            assert_eq!(row["registration_write"], "unverified");
        }
    }

    #[tokio::test]
    async fn an_unreadable_credential_and_a_denied_workflow_read_leave_other_results_intact() {
        let store = Arc::new(Credentials {
            unreadable: Some(TokenKey::of("o", "locked")),
            ..Credentials::default()
        });
        let org = TokenKey::parse_organization("o").unwrap();
        for (key, marker) in [
            (TokenKey::of("o", "locked"), "planted-locked"),
            (TokenKey::of("o", "r"), "planted-repo"),
            (org, "planted-org"),
        ] {
            store
                .crewshed
                .set(&key, &Secret::new(marker.into()))
                .unwrap();
        }
        let (core, github) = start(store.clone()).await;
        let mut peer = core.peer().await;
        peer.ask("events.subscribe", json!({"topic":"state"})).await;
        let initial = peer.read().await;
        let before = &initial["params"]["snapshot"];
        let path = before["configuration"]["path"].as_str().unwrap();
        std::fs::write(path, TARGETS).unwrap();
        let receiver = core.shared.state.clone();
        let id = peer.send("tokens.verify", json!({})).await;
        for (path, marker, status, body) in [
            (
                "/repos/o/r/actions/runners?per_page=1",
                "planted-repo",
                "200 OK",
                r#"{"total_count":0,"runners":[]}"#,
            ),
            (
                "/repos/o/r/actions/runs?per_page=1",
                "planted-repo",
                "403 Forbidden",
                r#"{"message":"planted-repo"}"#,
            ),
            (
                "/orgs/o/actions/runners?per_page=1",
                "planted-org",
                "200 OK",
                r#"{"total_count":0,"runners":[]}"#,
            ),
        ] {
            let (stream, _) = timeout(Duration::from_secs(5), github.accept())
                .await
                .unwrap()
                .unwrap();
            let mut request = BufReader::new(stream);
            let mut line = String::new();
            request.read_line(&mut line).await.unwrap();
            assert_eq!(line, format!("GET {path} HTTP/1.1\r\n"));
            let mut authorized = false;
            loop {
                line.clear();
                assert_ne!(request.read_line(&mut line).await.unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                if let Some((header, value)) = line.split_once(':')
                    && header.eq_ignore_ascii_case("authorization")
                {
                    assert!(value.trim() == format!("Bearer {marker}"));
                    authorized = true;
                }
            }
            assert!(authorized);
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            request
                .get_mut()
                .write_all(response.as_bytes())
                .await
                .unwrap();
        }
        let answer = tokio::select! {
            biased;
            _ = github.accept() => panic!("extra GitHub request"),
            answer = peer.read() => answer,
        };
        assert!(!answer.to_string().contains("planted"));
        assert_eq!(answer["id"], id);
        let rows = answer["result"]["tokens"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        let locked = &rows[0];
        assert_eq!(locked["repository"], "o/locked");
        assert_eq!(locked["runners"]["state"], "failed");
        assert_eq!(locked["runners"]["reason"], "token_unreadable");
        assert!(
            locked["runners"]["next_step"]
                .as_str()
                .unwrap()
                .contains("tokens set")
        );
        assert_eq!(locked["workflows"]["state"], "not_checked");
        let repo = &rows[1];
        assert_eq!(repo["repository"], "o/r");
        assert_eq!(repo["runners"]["state"], "readable");
        assert_eq!(repo["workflows"]["state"], "failed");
        assert_eq!(repo["workflows"]["reason"], "access_denied");
        assert_eq!(repo["registration_permission"], "Administration: write");
        let org = &rows[2];
        assert_eq!(org["organization"], "o");
        assert_eq!(org["runners"]["state"], "readable");
        assert!(org.get("workflows").is_none());
        assert_eq!(org["registration_permission"], "Self-hosted runners: write");
        assert!(
            rows.iter()
                .all(|row| row["registration_write"] == "unverified")
        );
        assert_eq!(*store.reads.lock().unwrap(), ["o/locked", "o/r", "o"]);
        assert_eq!(std::fs::read_to_string(path).unwrap(), TARGETS);
        assert!(!receiver.has_changed().unwrap());
        assert_eq!(&peer.ask("state.get", json!({})).await["result"], before);
    }
}
