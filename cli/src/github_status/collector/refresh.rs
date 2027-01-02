use super::*;

#[cfg(test)]
mod tests;

impl Scope {
    fn clear_observations(&mut self) {
        *self = Self {
            checked: self.checked,
            poll: self.poll,
            retry: self.retry,
            backoff: self.backoff,
            ..Self::new(self.key.clone())
        };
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
            // credential changes invalidate conditional pages, never request limits.
            scope.clear_observations();
        }
    }

    pub(crate) fn reconcile(&mut self, wanted: &BTreeMap<TokenKey, BTreeSet<String>>) {
        self.scopes.retain(|key, scope| {
            let Some(names) = wanted.get(key) else {
                scope.clear_observations();
                return scope
                    .due(Level::Slowed)
                    .is_some_and(|due| due > Instant::now());
            };
            scope.runners.retain(|runner| names.contains(&runner.name));
            scope.turns.retain(|name, _| names.contains(name));
            true
        });
        for key in wanted.keys() {
            self.scopes
                .entry(key.clone())
                .or_insert_with(|| Scope::new(key.clone()));
        }
    }

    pub(crate) fn current(
        &mut self,
        snapshot: &Snapshot,
        listeners: &BTreeMap<String, ListenerView>,
    ) -> GithubStatus {
        let wanted = wanted(snapshot);
        self.reconcile(&wanted);
        self.show(&wanted, organization_groups(snapshot));
        self.scale_sets = scale_set_statuses(snapshot, Some(listeners));
        self.status()
    }

    pub(crate) async fn refresh(
        &mut self,
        snapshot: &Snapshot,
        deadline: Instant,
        changed: impl Future<Output = ()>,
    ) {
        let mut pending = wanted(snapshot);
        self.reconcile(&pending);
        tokio::pin!(changed);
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
            let Some(mut before) = self.scopes.get(&key).cloned() else {
                break;
            };
            let complete = tokio::select! {
                biased;
                () = &mut changed => false,
                () = sleep_until(deadline) => false,
                () = self.read_scope(&key, &names) => Instant::now() < deadline,
            };
            if !complete {
                // a late job lookup must not publish its runner list. keep the
                // elapsed turn and poll interval, and the host's budget and pauses.
                if let Some(scope) = self.scopes.get_mut(&key) {
                    before.checked = scope.checked;
                    before.poll = scope.poll;
                    *scope = before;
                }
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
