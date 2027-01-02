use super::*;
use crate::lifecycle_settings::Setting;
use crate::service::config::{self, Change};
use crewshed_client::error::ReasonCode;
use crewshed_client::params::SettingsParams;
use crewshed_client::settings::{SettingKey, SettingsChanged};

type Saved = Result<Configured, Box<RpcError>>;

pub(super) struct Pending {
    reply: Reply,
    worker: tokio::task::JoinHandle<Saved>,
}

pub(super) async fn finished(pending: &mut Option<Pending>) -> Saved {
    match pending {
        Some(save) => (&mut save.worker)
            .await
            .unwrap_or_else(|_| Err(errors::fault())),
        None => std::future::pending().await,
    }
}

impl Hub {
    pub(super) fn set_preference(&mut self, params: SettingsParams, reply: Reply) {
        if self.setting.is_some()
            || self.fleet.preparing_write
            || self.fleet.applying
            || self.fleet.collecting.is_some()
        {
            return reply.send(Err::<(), _>(write::busy()));
        }
        let Some(profile) = self.fleet.profile else {
            return reply.send(Err::<(), _>(errors::fault()));
        };
        let Some(revision) = self.configured.revision.clone() else {
            return reply.send(Err::<(), _>(tokens::configuration_error(&self.configured)));
        };
        if self
            .fleet
            .restart_plan()
            .is_some_and(|plan| plan.revision.as_ref() != Some(&revision))
        {
            return reply.send(Err::<(), _>(Box::new(RpcError::of(
                ReasonCode::ConfigChanged,
                "the pending restart read a different configuration",
                "Wait for the restart and review the configuration.",
            ))));
        }
        let setting = match params.key {
            SettingKey::StartAtLogin => Setting::StartAtLogin,
            SettingKey::KeepAwake => Setting::KeepAwake,
            SettingKey::StopOnNetworkChange => Setting::StopOnNetworkChange,
            SettingKey::ResumeAfterStop => Setting::ResumeAfterStop,
        };
        let path = self.configured.path.clone();
        let current = self.configured.loaded.clone();
        let change = Change::Setting {
            setting,
            value: params.value,
            revision,
        };
        let prepare = move || config::prepare(path, profile, current, change).map_err(|e| e.error);
        // a preview never publishes. a stalled read must not hold the writer or delay shutdown.
        if params.preview {
            if self.inspections.len() >= inspect::MAX_INSPECTIONS {
                return reply.send(Err::<(), _>(write::busy()));
            }
            self.inspections.spawn(async move {
                let checked = tokio::task::spawn_blocking(move || prepare()?.check_precondition())
                    .await
                    .unwrap_or_else(|_| Err(errors::fault()));
                reply.send(checked.map(|()| OrPreview::<SettingsChanged>::Preview {
                    preview: Loss::default(),
                }));
            });
            return;
        }
        let worker = tokio::task::spawn_blocking(move || {
            let mut file = prepare()?;
            file.stage()?;
            file.commit_if(|| Ok(()))
        });
        self.setting = Some(Pending { reply, worker });
    }

    pub(super) fn setting_finished(&mut self, result: Saved) {
        let Some(Pending { reply, .. }) = self.setting.take() else {
            return;
        };
        let mut saved = match result {
            Err(error) => return reply.send(Err::<(), _>(error)),
            Ok(saved) => saved,
        };
        // a restart may have checked this plan before the save and still be waiting for jobs.
        if let Some(plan) = self.fleet.restart_plan() {
            plan.revision.clone_from(&saved.revision);
            plan.loaded = Arc::clone(&saved.loaded);
        }
        saved.tokens = std::mem::take(&mut self.configured.tokens);
        self.configured = saved;
        // a concurrent start may have opened the old file before publication.
        if !self.fleet.reading.is_empty() && !self.fleet.ending {
            self.fleet.reading = tokio::task::JoinSet::new();
            if self.read_plan().is_err() {
                self.loaded(Ok(None));
            }
        }
        self.publish();
        let current = self.published.borrow();
        reply.send(
            current
                .settings_view()
                .ok_or_else(errors::fault)
                .map(|view| SettingsChanged {
                    settings: view.settings,
                    login_entry: view.login_entry,
                    state_revision: current.state_revision,
                }),
        );
    }
}
