use super::*;
use crate::github_status::budget::RateHeaders;
use crate::runtime::fake::MemoryLog;
use crate::token_store::MemoryTokenStore;
use serde_json::json;
use std::cell::RefCell;
use tokio::time::{advance, sleep};

struct Script {
    replies: RefCell<VecDeque<(u64, u64, serde_json::Value)>>,
    paths: RefCell<Vec<String>>,
}

impl Fetch for Script {
    fn base_url(&self) -> &str {
        "https://example.invalid"
    }
    async fn get(&self, request: &Get<'_>) -> Result<Answer, Cause> {
        self.paths.borrow_mut().push(request.path.into());
        let (seconds, remaining, body) = self
            .replies
            .borrow_mut()
            .pop_front()
            .expect("extra request");
        sleep(Duration::from_secs(seconds)).await;
        Ok(Answer {
            status: 200,
            body: serde_json::to_vec(&body).unwrap(),
            rate: RateHeaders {
                limit: Some(100),
                remaining: Some(remaining),
                reset: Some(3600),
                used: None,
            },
            ..Default::default()
        })
    }
}

fn inputs() -> (Snapshot, Arc<MemoryTokenStore>) {
    let store = Arc::new(MemoryTokenStore::default());
    let pools = ["a", "b"].map(|name| {
        let key = TokenKey::of("owner", name);
        store.set(&key, &Secret::new("planted".into())).unwrap();
        crate::agent::snapshot::PoolInfo {
            repository: key.to_string(),
            has_token: true,
            runners: vec![crate::agent::snapshot::RunnerInfo {
                registered_name: Some(name.into()),
                ..Default::default()
            }],
            ..Default::default()
        }
    });
    (
        Snapshot {
            pools: pools.into(),
            ..Default::default()
        },
        store,
    )
}

fn seconds(n: u64) -> Instant {
    Instant::now() + Duration::from_secs(n)
}

#[tokio::test(start_paused = true)]
async fn a_late_lookup_restores_the_scope_but_not_its_spent_budget() {
    let (input, store) = inputs();
    let a = json!({"runners":[{"name":"a","status":"online"}]});
    let b = json!({"runners":[{"name":"b","status":"online"}]});
    let script = Script {
        replies: RefCell::new(VecDeque::from([
            (0, 99, a.clone()),
            (0, 98, b),
            (10, 97, a),
            (
                5,
                96,
                json!({"runners":[{"name":"b","status":"online","busy":true}]}),
            ),
            (1, 95, json!({"workflow_runs":[{"id":4}]})),
            (12, 94, json!({"jobs":[]})),
        ])),
        paths: RefCell::default(),
    };
    let log = MemoryLog::default();
    let start = Instant::now();
    let mut collector = Collector::on_demand(
        &script,
        store,
        &log,
        Box::new(|| u64::try_from(start.elapsed().as_millis()).unwrap()),
    );
    collector.refresh(&input, seconds(24), pending).await;
    let before = collector.current(&input, &BTreeMap::new());
    assert_eq!(before.repositories[1].runners[0].github, "idle");
    advance(Duration::from_secs(15)).await;
    let deadline = seconds(24);
    collector.refresh(&input, deadline, pending).await;
    let after = collector.current(&input, &BTreeMap::new());
    assert_eq!(Instant::now(), deadline);
    assert_eq!(after.budget.unwrap().remaining, 95);
    assert_eq!(after.repositories[1], before.repositories[1]);
    assert!(after.repositories[0].checked_at > before.repositories[0].checked_at);
    assert_eq!(script.paths.borrow().len(), 6);
}

#[tokio::test(start_paused = true)]
async fn a_pause_holds_every_scope_and_removed_runners_and_credentials_leave_no_rows() {
    let (mut input, store) = inputs();
    let script = Script {
        replies: RefCell::new(VecDeque::from([(
            0,
            10,
            json!({"runners":[{"name":"a","status":"online"}]}),
        )])),
        paths: RefCell::default(),
    };
    let log = MemoryLog::default();
    let mut collector = Collector::on_demand(&script, store, &log, Box::new(|| 100));
    collector.refresh(&input, seconds(24), pending).await;
    let before = collector.current(&input, &BTreeMap::new());
    assert_eq!(before.budget.unwrap().level, "paused");
    assert_eq!(before.repositories[0].runners.len(), 1);
    assert_eq!(before.repositories[1].checked_at, None);
    advance(Duration::from_secs(90)).await;
    collector.refresh(&input, seconds(24), pending).await;
    collector.forget(&TokenKey::of("owner", "a"));
    let after = collector.current(&input, &BTreeMap::new());
    assert!(after.repositories[0].runners.is_empty());
    assert_eq!(after.repositories[0].checked_at, None);
    input.pools[0].has_token = false;
    input.pools[1].runners.clear();
    assert!(
        collector
            .current(&input, &BTreeMap::new())
            .repositories
            .is_empty()
    );
    assert_eq!(script.paths.borrow().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_stalled_scope_cannot_starve_one_not_yet_attempted() {
    let (input, store) = inputs();
    let script = Script {
        replies: RefCell::new(VecDeque::from([
            (26, 99, json!({})),
            (0, 98, json!({"runners":[{"name":"b","status":"online"}]})),
            (26, 97, json!({})),
        ])),
        paths: RefCell::default(),
    };
    let log = MemoryLog::default();
    let mut collector = Collector::on_demand(&script, store, &log, Box::new(|| 100));
    collector.refresh(&input, seconds(24), pending).await;
    collector.refresh(&input, seconds(24), pending).await;
    let answer = collector.current(&input, &BTreeMap::new());
    assert_eq!(answer.repositories[0].checked_at, None);
    assert_eq!(answer.repositories[1].runners[0].name, "b");
    assert_eq!(script.paths.borrow().len(), 3);
}

#[tokio::test(start_paused = true)]
async fn removing_and_readding_a_scope_keeps_its_poll_interval_but_no_cached_data() {
    let (mut input, store) = inputs();
    input.pools.truncate(1);
    let script = Script {
        replies: RefCell::new(VecDeque::from([(
            0,
            99,
            json!({"runners":[{"name":"a","status":"online"}]}),
        )])),
        paths: RefCell::default(),
    };
    let log = MemoryLog::default();
    let mut collector = Collector::on_demand(&script, store, &log, Box::new(|| 100));
    collector.refresh(&input, seconds(24), pending).await;
    let key = TokenKey::of("owner", "a");
    collector.scopes.get_mut(&key).unwrap().poll = Duration::from_secs(120);
    collector.current(&Snapshot::default(), &BTreeMap::new());
    collector.forget(&key);
    advance(Duration::from_secs(90)).await;
    collector.refresh(&input, seconds(24), pending).await;
    let answer = collector.current(&input, &BTreeMap::new());
    assert_eq!(answer.repositories[0].checked_at, None);
    assert!(answer.repositories[0].runners.is_empty());
    assert_eq!(script.paths.borrow().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_change_while_fetching_discards_the_old_answer_and_keeps_the_interval() {
    let (mut input, store) = inputs();
    input.pools.truncate(1);
    let script = Script {
        replies: RefCell::new(VecDeque::from([
            (10, 99, json!({"runners":[{"name":"a","status":"online"}]})),
            (0, 98, json!({"runners":[{"name":"new","status":"online"}]})),
        ])),
        paths: RefCell::default(),
    };
    let log = MemoryLog::default();
    let mut collector = Collector::on_demand(&script, store.clone(), &log, Box::new(|| 100));
    let key = TokenKey::of("owner", "a");
    collector
        .refresh(&input, seconds(24), async || {
            sleep(Duration::from_secs(5)).await;
            store.set(&key, &Secret::new("new-token".into())).unwrap();
            Change::Token(key.clone())
        })
        .await;
    input.pools[0].runners[0].registered_name = Some("new".into());
    collector.refresh(&input, seconds(24), pending).await;
    assert!(
        collector.current(&input, &BTreeMap::new()).repositories[0]
            .runners
            .is_empty()
    );
    assert_eq!(script.paths.borrow().len(), 1);
    advance(Duration::from_secs(10)).await;
    collector.refresh(&input, seconds(24), pending).await;
    assert_eq!(
        collector.current(&input, &BTreeMap::new()).repositories[0].runners[0].name,
        "new"
    );
    assert_eq!(script.paths.borrow().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn the_deadline_includes_a_blocked_token_read() {
    use crate::token_store::StoreError;
    struct Held(
        tokio::sync::Notify,
        std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
    );
    impl TokenStore for Held {
        fn get(&self, _: &TokenKey) -> Result<Option<Secret>, StoreError> {
            self.0.notify_one();
            self.1
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(5))
                .unwrap();
            Ok(Some(Secret::new("late".into())))
        }
        fn set(&self, _: &TokenKey, _: &Secret) -> Result<(), StoreError> {
            unreachable!()
        }
        fn remove(&self, _: &TokenKey) -> Result<(), StoreError> {
            unreachable!()
        }
    }
    let (release, gate) = std::sync::mpsc::channel();
    let store = Arc::new(Held(
        tokio::sync::Notify::new(),
        std::sync::Mutex::new(gate),
    ));
    let (input, _) = inputs();
    let script = Script {
        replies: RefCell::default(),
        paths: RefCell::default(),
    };
    let log = MemoryLog::default();
    let mut collector = Collector::on_demand(&script, store.clone(), &log, Box::new(|| 100));
    let deadline = seconds(24);
    tokio::join!(collector.refresh(&input, deadline, pending), async {
        store.0.notified().await;
        advance(Duration::from_secs(24)).await;
    });
    release.send(()).unwrap();
    assert_eq!(Instant::now(), deadline);
    assert!(script.paths.borrow().is_empty());
}

fn one_runner(busy: bool) -> serde_json::Value {
    json!({"runners":[{"name":"a","status":"online","busy":busy}]})
}

#[tokio::test(start_paused = true)]
async fn timing_out_the_twentieth_lookup_cannot_buy_another_try() {
    let (mut input, store) = inputs();
    input.pools.truncate(1);
    let script = Script {
        replies: RefCell::new(VecDeque::from([
            (0, 99, one_runner(false)),
            (0, 98, one_runner(true)),
            (0, 97, json!({"workflow_runs":[{"id":4}]})),
            (30, 96, json!({"jobs":[]})),
            (0, 95, one_runner(true)),
        ])),
        paths: RefCell::default(),
    };
    let log = MemoryLog::default();
    let start = Instant::now();
    let mut collector =
        Collector::on_demand(&script, store, &log, Box::new(|| start.elapsed().as_secs()));
    let key = TokenKey::of("owner", "a");
    collector.refresh(&input, seconds(24), pending).await;
    collector
        .scopes
        .get_mut(&key)
        .unwrap()
        .turns
        .insert("a".into(), LOOKUP_TURNS - 1);
    let before = collector.current(&input, &BTreeMap::new());
    advance(Duration::from_secs(15)).await;
    collector.refresh(&input, seconds(24), pending).await;
    let late = collector.current(&input, &BTreeMap::new());
    assert_eq!(late.repositories, before.repositories);
    assert_eq!(late.budget.unwrap().remaining, 97);
    collector.refresh(&input, seconds(24), pending).await;
    let after = collector.current(&input, &BTreeMap::new());
    assert_eq!(after.repositories[0].runners[0].github, "busy");
    assert_eq!(collector.scopes[&key].turns["a"], LOOKUP_TURNS);
    assert_eq!(script.paths.borrow().len(), 5);
}

#[tokio::test(start_paused = true)]
async fn a_late_hidden_retry_keeps_the_minute_and_the_pending_work() {
    for already_busy in [false, true] {
        let (mut input, store) = inputs();
        input.pools.truncate(1);
        let script = Script {
            replies: RefCell::new(VecDeque::from([
                (0, 99, one_runner(already_busy)),
                (0, 98, one_runner(true)),
                (30, 97, json!({"workflow_runs":[]})),
                (0, 96, one_runner(true)),
                (0, 95, one_runner(true)),
                (0, 94, json!({"workflow_runs":[]})),
            ])),
            paths: RefCell::default(),
        };
        let log = MemoryLog::default();
        let start = Instant::now();
        let mut collector =
            Collector::on_demand(&script, store, &log, Box::new(|| start.elapsed().as_secs()));
        let key = TokenKey::of("owner", "a");
        collector.reconcile(configured_scopes(&input));
        collector.names(&key, Names::Hidden);
        collector.refresh(&input, seconds(24), pending).await;
        let before = collector.current(&input, &BTreeMap::new());
        advance(HIDDEN_RETRY).await;
        collector.refresh(&input, seconds(24), pending).await;
        let late = collector.current(&input, &BTreeMap::new());
        assert_eq!(late.repositories, before.repositories);
        assert_eq!(late.budget.unwrap().remaining, 98);
        collector.refresh(&input, seconds(24), pending).await;
        assert_eq!(script.paths.borrow().len(), 4);
        advance(Duration::from_secs(37)).await;
        collector.refresh(&input, seconds(24), pending).await;
        assert_eq!(script.paths.borrow().len(), 6);
        assert_eq!(collector.scopes[&key].names, Names::Shown);
    }
}

#[tokio::test(start_paused = true)]
async fn cancelling_the_active_scope_keeps_other_due_reads_on_the_original_deadline() {
    let (mut input, store) = inputs();
    let mut c = input.pools[1].clone();
    c.repository = "owner/c".into();
    c.runners[0].registered_name = Some("c".into());
    store
        .set(&TokenKey::of("owner", "c"), &Secret::new("third".into()))
        .unwrap();
    input.pools.push(c);
    let script = Script {
        replies: RefCell::new(VecDeque::from([
            (30, 99, one_runner(false)),
            (1, 98, json!({"runners":[{"name":"b","status":"online"}]})),
            (21, 97, json!({"runners":[{"name":"c","status":"online"}]})),
        ])),
        paths: RefCell::default(),
    };
    let log = MemoryLog::default();
    let mut collector = Collector::on_demand(&script, store, &log, Box::new(|| 100));
    let (changes, mut events) = tokio::sync::mpsc::unbounded_channel();
    let deadline = seconds(24);
    tokio::join!(
        collector.refresh(&input, deadline, async || events.recv().await.unwrap()),
        async {
            sleep(Duration::from_secs(5)).await;
            for name in ["a", "b"] {
                changes
                    .send(Change::Token(TokenKey::of("owner", name)))
                    .unwrap();
            }
        }
    );
    assert_eq!(Instant::now(), deadline);
    let answer = collector.current(&input, &BTreeMap::new());
    assert_eq!(answer.repositories[0].checked_at, None);
    assert_eq!(answer.repositories[1].runners[0].name, "b");
    assert_eq!(answer.repositories[2].checked_at, None);
    assert_eq!(script.paths.borrow().len(), 3);
}

struct LookupFailure {
    status: u16,
    lookups: std::cell::Cell<u32>,
}

impl Fetch for LookupFailure {
    fn base_url(&self) -> &str {
        "https://example.invalid"
    }

    async fn get(&self, request: &Get<'_>) -> Result<Answer, Cause> {
        assert!(request.etag.is_none());
        if request.path.contains("/actions/runners?") {
            let runners =
                ["a", "replacement"].map(|name| json!({"name":name,"status":"online","busy":true}));
            return Ok(Answer {
                status: 200,
                body: serde_json::to_vec(&json!({"runners":runners})).unwrap(),
                ..Default::default()
            });
        }
        assert!(request.path.contains("/actions/runs?"));
        self.lookups.set(self.lookups.get() + 1);
        sleep(Duration::from_secs(10)).await;
        Ok(Answer {
            status: self.status,
            ..Default::default()
        })
    }
}

async fn replace_runner(collector: &mut Collector<'_, LookupFailure>, input: &mut Snapshot) {
    let mut runner = input.pools[0].runners.remove(0);
    assert!(
        collector
            .current(input, &BTreeMap::new())
            .repositories
            .is_empty()
    );
    advance(Duration::from_secs(51)).await;
    collector.refresh(input, seconds(24), pending).await;
    let scope = &collector.scopes[&TokenKey::of("owner", "a")];
    assert!(scope.runners.is_empty() && scope.pages.is_empty() && scope.turns.is_empty());
    assert!(scope.runs.is_empty() && scope.queue.is_empty());
    assert_eq!(scope.checked_at, None);
    runner.registered_name = Some("replacement".into());
    input.pools[0].runners.push(runner);
    collector.refresh(input, seconds(24), pending).await;
    let answer = collector.current(input, &BTreeMap::new());
    assert_eq!(answer.repositories[0].runners.len(), 1);
    assert_eq!(answer.repositories[0].runners[0].name, "replacement");
    assert_eq!(answer.repositories[0].runners[0].github, "busy");
}

#[tokio::test(start_paused = true)]
async fn a_runner_gap_keeps_the_failed_lookup_retry_and_its_doubling_backoff() {
    let (mut input, store) = inputs();
    input.pools.truncate(1);
    let fetch = LookupFailure {
        status: 500,
        lookups: std::cell::Cell::new(0),
    };
    let log = MemoryLog::default();
    let start = Instant::now();
    let mut collector = Collector::on_demand(
        &fetch,
        store,
        &log,
        Box::new(|| u64::try_from(start.elapsed().as_millis()).unwrap()),
    );
    for wait in [0, 15, 30, 60] {
        advance(Duration::from_secs(wait)).await;
        collector.refresh(&input, seconds(24), pending).await;
    }
    assert_eq!(fetch.lookups.get(), 4);
    let before = collector.current(&input, &BTreeMap::new());
    let retry = before.repositories[0].job_names_retry_at.unwrap();
    replace_runner(&mut collector, &mut input).await;
    assert_eq!(fetch.lookups.get(), 4);
    let after = collector.current(&input, &BTreeMap::new());
    assert!(after.repositories[0].checked_at > before.repositories[0].checked_at);
    assert_eq!(after.repositories[0].job_names, "unreadable");
    assert_eq!(after.repositories[0].job_names_retry_at, Some(retry));
    advance(Duration::from_secs(69)).await;
    collector.refresh(&input, seconds(24), pending).await;
    assert_eq!(fetch.lookups.get(), 5);
    let failed = collector.current(&input, &BTreeMap::new());
    assert_eq!(
        failed.repositories[0].job_names_retry_at,
        Some(retry + 250_000)
    );
}

#[tokio::test(start_paused = true)]
async fn a_new_busy_runner_waits_for_the_hidden_minute_unless_the_credential_changed() {
    for changed in [false, true] {
        let (mut input, store) = inputs();
        input.pools.truncate(1);
        let fetch = LookupFailure {
            status: 403,
            lookups: std::cell::Cell::new(0),
        };
        let log = MemoryLog::default();
        let mut collector = Collector::on_demand(&fetch, store.clone(), &log, Box::new(|| 100));
        collector.refresh(&input, seconds(24), pending).await;
        assert_eq!(fetch.lookups.get(), 1);
        if changed {
            let key = TokenKey::of("owner", "a");
            store
                .set(&key, &Secret::new("replacement-token".into()))
                .unwrap();
            collector.forget(&key);
        }
        replace_runner(&mut collector, &mut input).await;
        assert_eq!(fetch.lookups.get(), if changed { 2 } else { 1 });
        let after = collector.current(&input, &BTreeMap::new());
        assert_eq!(after.repositories[0].job_names, "hidden");
        advance(Duration::from_secs(15)).await;
        collector.refresh(&input, seconds(24), pending).await;
        assert_eq!(fetch.lookups.get(), 2);
    }
}
