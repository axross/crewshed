//! the core's side of the channel: today's pipe or socket, with today's access rules,
//! and the connections accepted on it, up to the limit.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::task::{JoinHandle, JoinSet};
use tokio::time::Instant;

#[cfg(unix)]
use crate::agent::channel::unix::{Listener, split};
#[cfg(windows)]
use crate::agent::channel::windows::{Listener, split};
use crate::instance::channel::ChannelError;
use crate::instance::lock::InstanceLock;
use crate::instance::roots::Roots;

use super::connection::{self, Shared};

/// how long the accept loop waits after the system refuses a connection.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

/// the connections that are open now: those served, and those being told that there
/// are too many.
#[derive(Debug, Default)]
struct Counts {
    open: AtomicUsize,
    refused: AtomicUsize,
}

/// a place in one of the two counts, given back when it is dropped.
struct Place(Arc<Counts>, bool);

impl Place {
    /// a place among the served connections, or else among the refused ones; none
    /// when both are full.
    fn take(counts: &Arc<Counts>, most: usize) -> Option<Self> {
        for (count, served) in [(&counts.open, true), (&counts.refused, false)] {
            if count.fetch_add(1, Ordering::SeqCst) < most {
                return Some(Self(Arc::clone(counts), served));
            }
            count.fetch_sub(1, Ordering::SeqCst);
        }
        None
    }

    fn served(&self) -> bool {
        self.1
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let count = if self.1 {
            &self.0.open
        } else {
            &self.0.refused
        };
        count.fetch_sub(1, Ordering::SeqCst);
    }
}

/// the channel before the core serves it: its pipe or socket is there, made with its
/// checks, and nothing is accepted yet. a client that connects waits, and a drop
/// closes the channel.
pub(super) struct Unserved(Listener);

impl Unserved {
    /// serves every connection on the current runtime.
    pub(super) fn serve(self, shared: Arc<Shared>) -> Channel {
        let address = self.0.address();
        let counts = Arc::new(Counts::default());
        let accepting = tokio::spawn(accept(self.0, shared, Arc::clone(&counts)));
        Channel {
            accepting,
            counts,
            address,
        }
    }
}

/// the channel that is served; dropping it closes it at once.
pub(super) struct Channel {
    accepting: JoinHandle<()>,
    counts: Arc<Counts>,
    address: String,
}

impl Drop for Channel {
    fn drop(&mut self) {
        self.accepting.abort();
    }
}

impl Channel {
    /// opens the channel on the current runtime, holding the lock.
    pub(super) fn open(_lock: &InstanceLock, roots: &Roots) -> Result<Unserved, ChannelError> {
        Listener::open(roots).map(Unserved)
    }

    /// where clients reach the channel.
    pub(super) fn address(&self) -> &str {
        &self.address
    }

    /// waits up to `within` for the connections to end, so that what the core said
    /// last reaches a client that reads, and closes the channel. a connection that
    /// has not ended then is dropped, so that a client that never reads cannot hold
    /// the core.
    pub(super) async fn close(mut self, within: Duration) {
        let deadline = Instant::now() + within;
        while self.counts.open.load(Ordering::SeqCst) + self.counts.refused.load(Ordering::SeqCst)
            > 0
            && Instant::now() < deadline
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        // the listener goes with its task, and the socket file with the listener
        self.accepting.abort();
        let _ = (&mut self.accepting).await;
    }
}

async fn accept(mut listener: Listener, shared: Arc<Shared>, counts: Arc<Counts>) {
    let mut connections = JoinSet::new();
    loop {
        while connections.try_join_next().is_some() {}
        let stream = match listener.accept().await {
            Ok(stream) => stream,
            Err(_) => {
                tokio::time::sleep(ACCEPT_BACKOFF).await;
                continue;
            }
        };
        let Some(place) = Place::take(&counts, shared.limits.connections) else {
            continue;
        };
        let shared = Arc::clone(&shared);
        connections.spawn(async move {
            let (read, write) = split(stream);
            if place.served() {
                connection::serve(read, write, shared).await;
            } else {
                connection::refuse(read, write, shared.limits).await;
            }
        });
    }
}

// the folder a test gives the lock and the channel is a debug build's
#[cfg(test)]
#[cfg(debug_assertions)]
mod tests;
