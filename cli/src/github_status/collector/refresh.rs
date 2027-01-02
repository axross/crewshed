use super::*;

#[cfg(test)]
mod tests;

pub(crate) enum Change {
    NoReaders,
    Token(TokenKey),
    Targets(BTreeMap<TokenKey, BTreeSet<String>>),
}

impl Scope {
    fn rollback(&mut self, mut before: Self) {
        // a cancelled request still spent its turn. keep any new waits and
        // pending hidden lookup, but publish only the last complete observation.
        before.checked = self.checked;
        before.poll = self.poll;
        before.turns = std::mem::take(&mut self.turns);
        before.hidden_tried = self.hidden_tried;
        before.hidden_pending |= self.hidden_pending;
        if self.retry > before.retry {
            before.retry = self.retry;
            before.backoff = self.backoff;
        }
        if self.lookup_retry > before.lookup_retry {
            before.lookup_retry = self.lookup_retry;
            before.lookup_backoff = self.lookup_backoff;
        }
        *self = before;
    }

    fn without_credential(&self) -> Self {
        Self {
            checked: self.checked,
            poll: self.poll,
            retry: self.retry,
            backoff: self.backoff,
            ..Self::new(self.key.clone())
        }
    }

    fn clear_runners(&mut self) {
        // job visibility and lookup waits belong to the credential, even
        // between the last runner leaving and its replacement registering.
        *self = Self {
            names: self.names,
            hidden_tried: self.hidden_tried,
            lookup_retry: self.lookup_retry,
            lookup_retry_at: self.lookup_retry_at,
            lookup_backoff: self.lookup_backoff,
            ..self.without_credential()
        };
    }

    fn waiting(&self, now: Instant) -> bool {
        self.checked.is_some() && self.due(Level::Slowed).is_some_and(|due| due > now)
            || self.lookup_retry.is_some_and(|retry| retry > now)
            || self
                .hidden_tried
                .is_some_and(|tried| tried + HIDDEN_RETRY > now)
    }
}

impl<'a, F: Fetch> Collector<'a, F> {
    pub(crate) fn on_demand(
        fetch: &'a F,
        store: Arc<dyn TokenStore>,
        log: &'a dyn Log,
        now: Box<dyn Fn() -> u64 + 'a>,
    ) -> Self {
        Self::build(fetch, Some(store), log, now, None, watch::channel(true).1)
    }

    pub(crate) fn forget(&mut self, key: &TokenKey) {
        if let Some(scope) = self.scopes.get_mut(key) {
            *scope = scope.without_credential();
        }
    }

    pub(crate) fn reconcile(
        &mut self,
        mut scopes: BTreeMap<TokenKey, BTreeSet<String>>,
    ) -> BTreeMap<TokenKey, BTreeSet<String>> {
        self.scopes.retain(|key, scope| {
            let Some(names) = scopes.get(key).filter(|names| !names.is_empty()) else {
                scope.clear_runners();
                return scopes.contains_key(key) || scope.waiting(Instant::now());
            };
            scope.runners.retain(|runner| names.contains(&runner.name));
            scope.turns.retain(|name, _| names.contains(name));
            true
        });
        scopes.retain(|_, names| !names.is_empty());
        for key in scopes.keys() {
            self.scopes
                .entry(key.clone())
                .or_insert_with(|| Scope::new(key.clone()));
        }
        scopes
    }

    pub(crate) fn current(
        &mut self,
        snapshot: &Snapshot,
        listeners: &BTreeMap<String, ListenerView>,
    ) -> GithubStatus {
        let wanted = self.reconcile(configured_scopes(snapshot));
        self.show(&wanted, organization_groups(snapshot));
        self.scale_sets = scale_set_statuses(snapshot, Some(listeners));
        self.status()
    }

    pub(crate) async fn refresh(
        &mut self,
        snapshot: &Snapshot,
        deadline: Instant,
        mut changed: impl AsyncFnMut() -> Change,
    ) {
        let mut pending = self.reconcile(configured_scopes(snapshot));
        let mut attempted = BTreeSet::new();
        while !pending.is_empty() && !self.waiting() && Instant::now() < deadline {
            // a stalled first request can outlast the polling interval.
            let untried = pending
                .keys()
                .find(|key| self.scopes.get(*key).is_some_and(|s| s.checked.is_none()));
            let Some((key, at)) = untried
                .map(|key| (key.clone(), Instant::now()))
                .or_else(|| self.next(&pending))
            else {
                break;
            };
            if at > Instant::now() {
                break;
            }
            let Some(names) = pending.remove(&key) else {
                break;
            };
            let Some(before) = self.scopes.get(&key).cloned() else {
                break;
            };
            let mut invalidated = BTreeSet::new();
            let mut latest = None;
            let mut stop = false;
            let complete = {
                let read = async {
                    attempted.insert(key.clone());
                    self.read_scope(&key, &names).await;
                };
                tokio::pin!(read);
                loop {
                    tokio::select! {
                        biased;
                        () = sleep_until(deadline) => break false,
                        change = changed() => match change {
                            Change::NoReaders => {
                                stop = true;
                                break false;
                            }
                            Change::Token(owner) => {
                                let active = owner == key;
                                invalidated.insert(owner);
                                if active { break false; }
                            }
                            Change::Targets(targets) => {
                                let active = targets.get(&key) != Some(&names);
                                latest = Some(targets);
                                if active { break false; }
                            }
                        },
                        () = &mut read => break Instant::now() < deadline,
                    }
                }
            };
            if !complete && let Some(scope) = self.scopes.get_mut(&key) {
                scope.rollback(before);
            }
            for owner in invalidated {
                self.forget(&owner);
            }
            if let Some(configured) = latest {
                let mut targets = self.reconcile(configured);
                targets.retain(|owner, _| !attempted.contains(owner));
                pending = targets;
            } else if !attempted.contains(&key) {
                // a queued credential change can win before the read starts.
                pending.insert(key, names);
            }
            if stop {
                break;
            }
        }
    }

    async fn read_scope(&mut self, key: &TokenKey, names: &BTreeSet<String>) {
        if let Some(scope) = self.scopes.get_mut(key) {
            scope.checked = Some(Instant::now());
        }
        let Some(store) = self.store.clone() else {
            return;
        };
        let Ok(permit) = self.reads.clone().acquire_owned().await else {
            return;
        };
        let owner = key.clone();
        let found = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            store.get(&owner)
        })
        .await
        .unwrap_or_else(|_| Err(crate::token_store::StoreError::new("token read failed")));
        self.check(
            key,
            names,
            match found {
                Ok(None) => Err(crate::token_store::StoreError::new("missing token")),
                other => other,
            },
        )
        .await;
    }
}
