//! whether a core that was told to stop is gone: its notice that it ends, and then its
//! lock, which it releases last.

use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, timeout};

use crate::envelope::Notification;
use crate::error::{ReasonCode, RpcError};
use crate::event;
use crate::find;
use crate::lock::{self, Lock};
use crate::places::Places;

/// how long a core is given to be gone after its stop has ended.
pub const GONE_WITHIN: Duration = Duration::from_secs(30);

const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// waits for the core of `notifications` to end. it gives whether the core said that
/// it ends, which an answer that was lost needs before it counts as done.
///
/// # Errors
///
/// the core still holds its lock after `within`.
pub async fn gone(
    places: &Places,
    notifications: &mut mpsc::UnboundedReceiver<Notification>,
    within: Duration,
) -> Result<bool, Box<RpcError>> {
    let until = Instant::now() + within;
    let said = timeout(within, async {
        while let Some(notification) = notifications.recv().await {
            if notification.method == event::CORE_ENDING {
                return true;
            }
        }
        false
    })
    .await
    .unwrap_or(false);
    loop {
        // a look that fails says nothing, so it is taken again
        if matches!(lock::is_held(places, Lock::Core), Ok(false)) {
            return Ok(said);
        }
        if Instant::now() >= until {
            return Err(Box::new(RpcError::of(
                ReasonCode::CoreSilent,
                "the core was told to stop and has not ended",
                find::TRY_AGAIN_OR_END_THE_CORE,
            )));
        }
        sleep(LOOK_AGAIN).await;
    }
}

#[cfg(test)]
#[cfg(debug_assertions)]
mod tests {
    use crate::envelope::JsonRpc;

    use super::*;

    fn places(name: &str) -> (Places, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("cs-stop-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let places = Places::for_tests(&root);
        lock::prepare(&places).unwrap();
        (places, root)
    }

    fn ending() -> Notification {
        Notification {
            jsonrpc: JsonRpc::V2,
            method: event::CORE_ENDING.to_string(),
            params: serde_json::json!({"reason": "stopped"}),
        }
    }

    #[tokio::test]
    async fn a_core_is_gone_when_its_lock_is_free_and_its_notice_is_told_apart() {
        let (places, root) = places("gone");
        for said in [true, false] {
            let (sender, mut notifications) = mpsc::unbounded_channel();
            if said {
                sender.send(ending()).unwrap();
            }
            drop(sender);
            let found = gone(&places, &mut notifications, Duration::from_secs(5)).await;
            assert_eq!(found, Ok(said));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn a_core_that_keeps_its_lock_is_not_gone() {
        let (places, root) = places("kept");
        let _core = lock::try_take(&places, Lock::Core).unwrap().unwrap();
        let (sender, mut notifications) = mpsc::unbounded_channel();
        sender.send(ending()).unwrap();
        let kept = gone(&places, &mut notifications, Duration::from_millis(300)).await;
        std::fs::remove_dir_all(root).unwrap();
        let error = kept.unwrap_err();
        assert_eq!(error.data.reason, ReasonCode::CoreSilent.into());
        assert_eq!(
            error.data.next_step.as_deref(),
            Some("Try again, and if it goes on, end the core's process.")
        );
    }
}
