//! the management CLI for the runner hosts in this repository; see
//! `docs/core/entry-points.md`.

pub use crewshed_config::{checkout, de, fold, json, profile, validate};

pub mod affinity;
pub mod agent;
pub mod build;
pub mod command;
pub mod control;
pub mod convert;
pub mod diagnostics;
pub mod edit;
pub mod github_status;
pub mod golden;
pub mod host_config;
pub mod image;
pub mod instance;
pub mod lifecycle_settings;
pub mod macos;
#[cfg(unix)]
pub mod private;
pub mod readiness;
pub mod runtime;
pub mod scaleset;
#[cfg(feature = "service")]
pub mod service;
#[cfg(unix)]
pub mod shim;
pub mod start;
pub mod summary;
pub mod token_store;
#[cfg(unix)]
pub mod vm_shim;
pub mod windows_host;
