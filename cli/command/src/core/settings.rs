use crewshed_client::connection::CallError;
use crewshed_client::error::{ReasonCode, RpcError};
use crewshed_client::find::Finder;
use crewshed_client::params::{NoParams, SettingsParams};
use crewshed_client::result::OrPreview;
use crewshed_client::settings::{LoginEntry, SettingKey, Settings, SettingsChanged, SettingsView};

use super::{Failure, core_program, ensure_started, no_core, operations, require, unanswered};
use crate::args::Invocation;
use crate::output::{Output, preview_words};

fn words(settings: &Settings, login: &LoginEntry) -> String {
    let mut lines = Vec::new();
    for key in SettingKey::ALL {
        let preference = match key {
            SettingKey::StartAtLogin => settings.start_at_login,
            SettingKey::KeepAwake => settings.keep_awake,
            SettingKey::StopOnNetworkChange => settings.stop_on_network_change,
            SettingKey::ResumeAfterStop => settings.resume_after_stop,
        };
        let value = if preference.on { "on" } else { "off" };
        let source = if preference.defaulted {
            "default"
        } else {
            "explicit"
        };
        lines.push(format!("{}: {value} ({source})", key.as_str()));
    }
    lines.push(format!("Login entry: {}. Crewshed has not checked whether the operating system will start it at login.", login.state));
    lines.join("\n")
}

pub(super) async fn list(finder: &Finder, output: &mut Output<'_>) -> Result<u8, Failure> {
    let reached = finder.find().await?.ok_or_else(|| Box::new(no_core()))?;
    require(&reached, "settings.get", output)?;
    let view: SettingsView = reached
        .connection
        .call("settings.get", &NoParams {})
        .await
        .map_err(unanswered)?;
    output.result(&view, &words(&view.settings, &view.login_entry));
    Ok(output.done())
}

pub(super) async fn change(
    finder: Finder,
    invocation: &Invocation,
    mut params: SettingsParams,
    output: &mut Output<'_>,
) -> Result<u8, Failure> {
    let method = "settings.set";
    let reached = if params.preview {
        finder.find().await?.ok_or_else(|| Box::new(no_core()))?
    } else {
        ensure_started(finder, core_program(invocation), output).await?
    };
    require(&reached, method, output)?;
    if params.preview {
        let answer: OrPreview<SettingsChanged> = reached
            .connection
            .call(method, &params)
            .await
            .map_err(unanswered)?;
        let OrPreview::Preview { preview } = &answer else {
            return Err(unanswered(CallError::BadAnswer));
        };
        output.result(&answer, &preview_words(preview));
        return Ok(output.done());
    }
    let mut answer = reached
        .connection
        .call::<_, SettingsChanged>(method, &params)
        .await;
    if let Err(error) = &answer
        && let Some(accept) =
            operations::confirmation(error, &params.accept, method, output).await?
    {
        params.accept = accept;
        answer = reached.connection.call(method, &params).await;
    }
    let changed = answer.map_err(|error| match error {
        CallError::Closed | CallError::Silent | CallError::BadAnswer => Box::new(RpcError::of(
            ReasonCode::AnswerLost,
            "the core's answer was lost and the preference may have changed",
            "Run `crewshed settings list` before trying again.",
        )),
        other => unanswered(other),
    })?;
    output.result(&changed, &words(&changed.settings, &changed.login_entry));
    Ok(output.done())
}
