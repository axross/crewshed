//! what the shell takes from the desktop and GPUI's test platform does not have, so a
//! test puts its own in: the tray icon, and the display that Windows gives up.

use std::sync::Arc;

use crewshed_view::View;
use gpui_kit::{App, GraphicalEnvironment, Result, Task, WindowingRequest};

use super::bridge::Bridge;

pub(super) trait Tray {
    fn show(&mut self, view: &View, cx: &mut App);
}

/// the display the app attaches for a window and releases when it has none.
pub(super) trait Display {
    fn is_attached(&self, cx: &App) -> bool;
    fn attach(&self, cx: &App) -> Task<Result<()>>;
    fn release(&self, cx: &App) -> Task<Result<()>>;
}

pub(super) struct Desktop {
    pub(super) tray: Box<dyn Tray>,
    /// none where the app keeps its display while it has no window.
    pub(super) display: Option<Box<dyn Display>>,
}

impl Desktop {
    pub(super) fn of_this_platform(
        bridge: Arc<Bridge>,
        cx: &mut App,
    ) -> std::result::Result<Self, Box<dyn std::error::Error>> {
        #[cfg(any(windows, target_os = "macos"))]
        let tray: Box<dyn Tray> = Box::new(super::native::Tray::new(bridge, cx)?);
        #[cfg(not(any(windows, target_os = "macos")))]
        let tray: Box<dyn Tray> = {
            let _ = (bridge, cx);
            Box::new(NoTray)
        };
        Ok(Self {
            tray,
            display: cfg!(windows).then(|| Box::new(EngineDisplay) as Box<dyn Display>),
        })
    }
}

/// Linux has no tray: its build is for development only.
#[cfg(not(any(windows, target_os = "macos")))]
struct NoTray;

#[cfg(not(any(windows, target_os = "macos")))]
impl Tray for NoTray {
    fn show(&mut self, _view: &View, _cx: &mut App) {}
}

struct EngineDisplay;

impl Display for EngineDisplay {
    fn is_attached(&self, cx: &App) -> bool {
        cx.graphical_environment().is_some()
    }

    fn attach(&self, cx: &App) -> Task<Result<()>> {
        cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect()))
    }

    fn release(&self, cx: &App) -> Task<Result<()>> {
        cx.request_windowing(WindowingRequest::Headless)
    }
}
