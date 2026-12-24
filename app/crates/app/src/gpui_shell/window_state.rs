//! a window the shell has at most one of. the engine opens a window after the request
//! has returned, so between closed and open the window is opening, and a further
//! request leads to that same window.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, Entity, Result, Task, Window, WindowId, WindowOptions, open_window,
};

/// what an open window holds, which names the window it is in.
pub(super) trait InWindow {
    fn window(&self) -> AnyWindowHandle;
}

impl InWindow for AnyWindowHandle {
    fn window(&self) -> AnyWindowHandle {
        *self
    }
}

pub(super) enum WindowState<T> {
    Closed,
    Opening {
        /// the window from when it is built until the shell is told that it is open.
        built: Option<AnyWindowHandle>,
        /// dropping it gives the request up.
        _request: Task<()>,
    },
    Open(T),
}

impl<T: InWindow> WindowState<T> {
    pub(super) fn opening(request: Task<()>) -> Self {
        Self::Opening {
            built: None,
            _request: request,
        }
    }

    pub(super) fn open(&self) -> Option<&T> {
        match self {
            Self::Open(open) => Some(open),
            Self::Closed | Self::Opening { .. } => None,
        }
    }

    pub(super) fn is_opening(&self) -> bool {
        matches!(self, Self::Opening { .. })
    }

    /// whether `id` is this window, open or still opening.
    pub(super) fn is_window(&self, id: WindowId) -> bool {
        let window = match self {
            Self::Closed => None,
            Self::Opening { built, .. } => *built,
            Self::Open(open) => Some(open.window()),
        };
        window.is_some_and(|window| window.window_id() == id)
    }

    /// records the window as it is built. false when the request has been given up, and
    /// the caller then [`discard`]s the window.
    #[must_use]
    pub(super) fn built(&mut self, window: AnyWindowHandle) -> bool {
        let Self::Opening { built, .. } = self else {
            return false;
        };
        *built = Some(window);
        true
    }

    /// gives up a window that is still opening.
    pub(super) fn cancel_opening(&mut self) {
        if self.is_opening() {
            *self = Self::Closed;
        }
    }
}

/// asks the engine for a window.
pub(super) fn request<V: Render>(
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Task<Result<(AnyWindowHandle, Entity<V>)>> {
    #[cfg(test)]
    if cx.has_global::<RefuseWindows>() {
        return Task::ready(Err(std::io::Error::other("the test refuses windows").into()));
    }
    open_window(options, cx, build)
}

/// removes a window built for a request that has been given up. dropping a request
/// does not always stop it: the engine may already be about to open the window.
pub(super) fn discard(window: &Window, cx: &mut App) {
    window.defer(cx, |window, _| window.remove_window());
}

/// while a test holds it, every request fails, which GPUI's test platform cannot do.
#[cfg(test)]
pub(super) struct RefuseWindows;

#[cfg(test)]
impl gpui_kit::Global for RefuseWindows {}
