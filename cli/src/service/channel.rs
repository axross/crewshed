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

/// the open channel; dropping it closes it at once.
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
    /// opens the channel, holding the lock, and serves every connection on the
    /// current runtime.
    pub(super) fn open(
        _lock: &InstanceLock,
        roots: &Roots,
        shared: Arc<Shared>,
    ) -> Result<Self, ChannelError> {
        let listener = Listener::open(roots)?;
        let address = listener.address();
        let counts = Arc::new(Counts::default());
        let accepting = tokio::spawn(accept(listener, shared, Arc::clone(&counts)));
        Ok(Self {
            accepting,
            counts,
            address,
        })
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
                // the read half stays until the error is written, so the pipe does
                // not close under it
                connection::refuse(write, shared.limits).await;
                drop(read);
            }
        });
    }
}

// the folder a test gives the lock and the channel is a debug build's
#[cfg(test)]
#[cfg(debug_assertions)]
mod tests;
