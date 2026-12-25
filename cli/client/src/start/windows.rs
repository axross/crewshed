//! starts the core on Windows in two steps, since no safe call gives a program an
//! environment of choice and also has it inherit no handle. the first step is a
//! process of the core's own executable that leaves the caller's job, has no console
//! and inherits nothing. it then starts the core with the environment that Windows
//! saves for a new terminal.
//!
//! jobs can lie in one another, and a process that leaves one goes up only to the
//! first that lets nothing leave, with no error. so the core is told to leave as
//! well: that is refused where a job still holds the first step, and does nothing
//! where none does.

use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;
use std::{fs, io};

use winsafe::{self as w, co};

use super::saved::{Saved, command_line};
use super::{DETACH_MODE, Detached, JOB_FORBIDS_EXIT, Routed, Start, failed};
use crate::connection::windows::current_user_sid;
use crate::error::{ReasonCode, RpcError};
use crate::places::Places;
use crate::rights;

/// the argument of the first step that only ends, to see whether it can be started.
const PROBE_ARG: &str = "--probe";

pub(super) fn start(start: &Start) -> Result<Routed, Box<RpcError>> {
    // a way to drop the rights belongs here
    rights::refuse_administrator(start.answers.elevated())?;
    let program = text(start.program.as_os_str())?;
    let args = start
        .core_args()
        .iter()
        .map(|arg| text(arg))
        .collect::<Result<Vec<_>, _>>()?;
    let mut line = vec![program.as_str(), DETACH_MODE];
    line.extend(args.iter().map(String::as_str));
    let staying = co::CREATE::DETACHED_PROCESS | co::CREATE::NEW_PROCESS_GROUP;
    let leaving = if start.answers.stays_in_job() {
        staying
    } else {
        staying | co::CREATE::BREAKAWAY_FROM_JOB
    };
    match create(&program, &command_line(&line), leaving) {
        Ok(first) => wait(&first.hProcess, start.until),
        // creating a process that leaves a job gives this where the job lets nothing
        // leave
        Err(co::ERROR::ACCESS_DENIED) => {
            // the same error can have another cause, which a process that stays in
            // the job tells apart
            let probe = command_line(&[&program, DETACH_MODE, PROBE_ARG]);
            match create(&program, &probe, staying) {
                Ok(_) => Err(job_forbids_breakaway()),
                Err(error) => Err(failed(format_args!("CreateProcess failed: {error}"))),
            }
        }
        Err(error) => Err(failed(format_args!("CreateProcess failed: {error}"))),
    }
}

fn job_forbids_breakaway() -> Box<RpcError> {
    Box::new(RpcError::of(
        ReasonCode::JobForbidsBreakaway,
        "this terminal ends everything that it starts and lets nothing leave, so a core \
         started from here would end with it",
        "Start the core from another terminal with `crewshed core start`.",
    ))
}

fn text(value: &std::ffi::OsStr) -> Result<String, Box<RpcError>> {
    value
        .to_str()
        .map(str::to_string)
        .ok_or_else(|| failed("a path is not text that a command line can hold"))
}

/// a process that inherits no handle, with the caller's environment.
fn create(
    program: &str,
    line: &str,
    flags: co::CREATE,
) -> Result<w::guard::CloseHandlePiGuard, co::ERROR> {
    let mut information = w::STARTUPINFO::default();
    // no variable is given: with any, winsafe 0.0.29 passes a pointer to memory that
    // it has freed
    w::CreateProcess(
        Some(program),
        Some(line),
        None,
        None,
        false,
        flags,
        &[],
        None,
        &mut information,
    )
}

/// waits for the first step to have started the core.
fn wait(first: &w::HPROCESS, until: Instant) -> Result<Routed, Box<RpcError>> {
    let left = until.saturating_duration_since(Instant::now());
    let milliseconds = u32::try_from(left.as_millis()).unwrap_or(u32::MAX);
    let ended = first
        .WaitForSingleObject(Some(milliseconds))
        .map_err(|error| failed(format_args!("the start cannot be waited for: {error}")))?;
    if ended != co::WAIT::OBJECT_0 {
        // it goes on, and may start the core after this client has given up
        return Ok(Routed::UnderWay);
    }
    match first.GetExitCodeProcess() {
        Ok(0) => Ok(Routed::Taken),
        Ok(code) if code == u32::from(JOB_FORBIDS_EXIT) => Err(job_forbids_breakaway()),
        Ok(code) => Err(failed(format_args!(
            "the first step of the start ended with code {code}"
        ))),
        Err(error) => Err(failed(format_args!("the start cannot be read: {error}"))),
    }
}

/// starts `program` with `args`, the saved environment and `folder`, or else the
/// user's Crewshed folder, as its working folder.
pub(super) fn detach(
    program: &Path,
    args: &[OsString],
    folder: Option<&Path>,
    stay_in_job: bool,
) -> io::Result<Detached> {
    let saved = saved_environment()?;
    let folder = match folder {
        Some(folder) => folder.to_path_buf(),
        None => Places::of_this_host()
            .map_err(io::Error::other)?
            .folder()
            .to_path_buf(),
    };
    fs::create_dir_all(&folder)?;
    let staying = co::CREATE::DETACHED_PROCESS | co::CREATE::NEW_PROCESS_GROUP;
    let leaving = if stay_in_job {
        staying
    } else {
        staying | co::CREATE::BREAKAWAY_FROM_JOB
    };
    let mut core = detached(program, leaving);
    core.args(args)
        .env_clear()
        .envs(saved.into_variables())
        .current_dir(folder);
    match core.spawn() {
        Ok(_) => Ok(Detached::Started),
        // a job still holds this process and lets nothing leave, which a process that
        // stays in it tells apart from another cause of the same error
        Err(error) if !stay_in_job && error.kind() == io::ErrorKind::PermissionDenied => {
            detached(program, staying)
                .args([DETACH_MODE, PROBE_ARG])
                .spawn()
                .map(|_| Detached::JobForbidsBreakaway)
                .map_err(|_| error)
        }
        Err(error) => Err(error),
    }
}

/// a command for a process with no console and no standard streams.
fn detached(program: &Path, flags: co::CREATE) -> Command {
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(flags.raw());
    command
}

/// `key` of `root`, or `None` where it is not there.
fn open(root: &w::HKEY, key: &str) -> io::Result<Option<w::guard::RegCloseKeyGuard>> {
    match root.RegOpenKeyEx(Some(key), co::REG_OPTION::NoValue, co::KEY::READ) {
        Ok(opened) => Ok(Some(opened)),
        Err(co::ERROR::FILE_NOT_FOUND) => Ok(None),
        Err(error) => Err(io::Error::other(format!(
            "the registry key {key} cannot be read: {error}"
        ))),
    }
}

/// the value `name` of `opened` with whether it may name others, or `None` where it
/// is not there or is not text. `key` names `opened` in an error.
fn text_value(opened: &w::HKEY, key: &str, name: &str) -> io::Result<Option<(String, bool)>> {
    match opened.RegQueryValueEx(Some(name)) {
        Ok(w::RegistryValue::Sz(value)) => Ok(Some((value, false))),
        Ok(w::RegistryValue::ExpandSz(value)) => Ok(Some((value, true))),
        Ok(_) | Err(co::ERROR::FILE_NOT_FOUND) => Ok(None),
        Err(error) => Err(io::Error::other(format!(
            "the registry value {name} of {key} cannot be read: {error}"
        ))),
    }
}

/// the variables of one key, with whether each may name others; `None` where the key
/// is not there.
fn values(root: &w::HKEY, key: &str) -> io::Result<Option<Vec<(String, String, bool)>>> {
    let failed = |error: co::ERROR| {
        io::Error::other(format!("the registry key {key} cannot be read: {error}"))
    };
    let Some(opened) = open(root, key)? else {
        return Ok(None);
    };
    let listed = opened
        .RegEnumValue()
        .map_err(failed)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(failed)?;
    let mut values = Vec::new();
    for (name, kind) in listed {
        // no other type is a variable, and winsafe cannot read every type
        if !matches!(kind, co::REG::SZ | co::REG::EXPAND_SZ) {
            continue;
        }
        if let Some((value, expandable)) = text_value(&opened, key, &name)? {
            values.push((name, value, expandable));
        }
    }
    Ok(Some(values))
}

/// the values of `key` that `wanted` names, each under the variable's name. no other
/// value of the key is read.
fn named(key: &str, wanted: &[(&str, &str)]) -> io::Result<Vec<(String, String, bool)>> {
    let mut found = Vec::new();
    let Some(opened) = open(&w::HKEY::LOCAL_MACHINE, key)? else {
        return Ok(found);
    };
    for (name, variable) in wanted {
        if let Some((value, expandable)) = text_value(&opened, key, name)? {
            found.push(((*variable).to_string(), value, expandable));
        }
    }
    Ok(found)
}

/// what a new terminal of this user gets: the folders that the system knows of
/// itself, then the variables that are saved for the computer, for the session and
/// for the user, and the user's name.
fn saved_environment() -> io::Result<Saved> {
    const WINDOWS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let mut saved = Saved::default();

    saved.add(named(WINDOWS, &[("SystemRoot", "SystemRoot")])?);
    let drive = saved
        .get("SystemRoot")
        .and_then(|root| root.get(..2))
        .map(str::to_string)
        .ok_or_else(|| io::Error::other("the system does not tell its own folder"))?;
    saved.add([("SystemDrive".to_string(), drive, false)]);
    saved.add(named(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion",
        &[
            ("ProgramFilesDir", "ProgramFiles"),
            ("ProgramFilesDir (x86)", "ProgramFiles(x86)"),
            ("ProgramW6432Dir", "ProgramW6432"),
            ("CommonFilesDir", "CommonProgramFiles"),
            ("CommonFilesDir (x86)", "CommonProgramFiles(x86)"),
            ("CommonW6432Dir", "CommonProgramW6432"),
        ],
    )?);
    let profiles = format!(r"{WINDOWS}\ProfileList");
    saved.add(named(
        &profiles,
        &[
            ("ProgramData", "ProgramData"),
            ("ProgramData", "ALLUSERSPROFILE"),
            ("Public", "PUBLIC"),
        ],
    )?);
    let sid = current_user_sid()?;
    saved.add(named(
        &format!(r"{profiles}\{sid}"),
        &[("ProfileImagePath", "USERPROFILE")],
    )?);
    saved.add(named(
        r"SYSTEM\CurrentControlSet\Control\ComputerName\ActiveComputerName",
        &[("ComputerName", "COMPUTERNAME")],
    )?);

    let computer = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
    let computer = values(&w::HKEY::LOCAL_MACHINE, computer)?
        .ok_or_else(|| io::Error::other("no variables are saved for this computer"))?;
    saved.add(computer);
    let session = session_id()?;
    for key in [
        "Volatile Environment".to_string(),
        format!(r"Volatile Environment\{session}"),
        "Environment".to_string(),
    ] {
        saved.add(values(&w::HKEY::CURRENT_USER, &key)?.unwrap_or_default());
    }
    // the computer's variables name the system's own account
    let user = w::GetUserName()
        .map_err(|error| io::Error::other(format!("GetUserName failed: {error}")))?;
    saved.add([("USERNAME".to_string(), user, false)]);
    Ok(saved)
}

fn session_id() -> io::Result<u32> {
    let failed =
        |error: co::ERROR| io::Error::other(format!("the session cannot be read: {error}"));
    let token = w::HPROCESS::GetCurrentProcess()
        .OpenProcessToken(co::TOKEN::QUERY)
        .map_err(failed)?;
    match token
        .GetTokenInformation(co::TOKEN_INFORMATION_CLASS::SessionId)
        .map_err(failed)?
    {
        w::TokenInfo::SessionId(session) => Ok(*session),
        _ => Err(io::Error::other("the process token has no session")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a variable that only this process has does not come with the saved ones, and
    /// those that Windows and its user save do.
    #[test]
    fn the_saved_environment_is_not_the_callers() {
        let saved = saved_environment().unwrap();
        // cargo sets it for the tests, and nothing saves it
        assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
        assert_eq!(saved.get("CARGO_MANIFEST_DIR"), None);
        for name in [
            "SystemRoot",
            "SystemDrive",
            "ProgramFiles",
            "ProgramData",
            "COMPUTERNAME",
            "USERNAME",
            "USERPROFILE",
            "PATH",
            "TEMP",
        ] {
            let value = saved.get(name);
            assert!(value.is_some_and(|value| !value.is_empty()), "{name}");
        }
        let path = saved.get("PATH").unwrap_or_default().to_lowercase();
        assert!(path.contains(r"\system32"), "{path}");
    }
}
