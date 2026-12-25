//! starts the core on Windows in two steps, since no safe call gives a program an
//! environment of choice and also has it inherit no handle. the first step is a
//! process of the core's own executable that leaves the caller's job, has no console
//! and inherits nothing. it then starts the core with the environment that Windows
//! saves for a new terminal.

use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;
use std::{fs, io};

use winsafe::{self as w, co};

use super::saved::{Saved, command_line};
use super::{DETACH_MODE, Start, failed};
use crate::connection::windows::current_user_sid;
use crate::error::{ReasonCode, RpcError};

/// the argument of the first step that only ends, to see whether it can be started.
const PROBE_ARG: &str = "--probe";

pub(super) fn start(start: &Start) -> Result<(), Box<RpcError>> {
    refuse_administrator_rights(start)?;
    let program = text(start.program.as_os_str())?;
    let args = start
        .core_args()
        .iter()
        .map(|arg| text(arg))
        .collect::<Result<Vec<_>, _>>()?;
    let mut line = vec![program.as_str(), DETACH_MODE];
    line.extend(args.iter().map(String::as_str));
    let leaving = co::CREATE::DETACHED_PROCESS
        | co::CREATE::NEW_PROCESS_GROUP
        | co::CREATE::BREAKAWAY_FROM_JOB;
    match create(&program, &command_line(&line), leaving) {
        Ok(first) => wait(&first.hProcess, start.until),
        // creating a process that leaves a job gives this where the job lets nothing
        // leave
        Err(co::ERROR::ACCESS_DENIED) => {
            // the same error can have another cause, which a process that stays in
            // the job tells apart
            let staying = co::CREATE::DETACHED_PROCESS | co::CREATE::NEW_PROCESS_GROUP;
            let probe = command_line(&[&program, DETACH_MODE, PROBE_ARG]);
            match create(&program, &probe, staying) {
                Ok(_) => Err(Box::new(RpcError::of(
                    ReasonCode::JobForbidsBreakaway,
                    "this terminal ends everything that it starts and lets nothing leave, \
                     so a core started from here would end with it",
                    "Start the core from another terminal with `crewshed core start`.",
                ))),
                Err(error) => Err(failed(format_args!("CreateProcess failed: {error}"))),
            }
        }
        Err(error) => Err(failed(format_args!("CreateProcess failed: {error}"))),
    }
}

/// a start from a process with administrator rights is refused, until there is a way
/// to drop them, which belongs here.
fn refuse_administrator_rights(start: &Start) -> Result<(), Box<RpcError>> {
    let elevated = match start.answers.elevated() {
        Some(answer) => answer,
        None => is_elevated()
            .map_err(|error| failed(format_args!("the rights cannot be read: {error}")))?,
    };
    if !elevated {
        return Ok(());
    }
    Err(Box::new(RpcError::of(
        ReasonCode::CannotDropRights,
        "this terminal has administrator rights, which cannot be dropped, and a core \
         runs with the user's ordinary rights only",
        "Run `crewshed core start` in an ordinary terminal.",
    )))
}

fn is_elevated() -> w::SysResult<bool> {
    let token = w::HPROCESS::GetCurrentProcess().OpenProcessToken(co::TOKEN::QUERY)?;
    match token.GetTokenInformation(co::TOKEN_INFORMATION_CLASS::Elevation)? {
        w::TokenInfo::Elevation(elevation) => Ok(elevation.TokenIsElevated()),
        _ => Err(co::ERROR::INVALID_DATA),
    }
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
fn wait(first: &w::HPROCESS, until: Instant) -> Result<(), Box<RpcError>> {
    let left = until.saturating_duration_since(Instant::now());
    let milliseconds = u32::try_from(left.as_millis()).unwrap_or(u32::MAX);
    let ended = first
        .WaitForSingleObject(Some(milliseconds))
        .map_err(|error| failed(format_args!("the start cannot be waited for: {error}")))?;
    if ended != co::WAIT::OBJECT_0 {
        // it goes on, and the wait for the core tells what became of it
        return Ok(());
    }
    match first.GetExitCodeProcess() {
        Ok(0) => Ok(()),
        Ok(code) => Err(failed(format_args!(
            "the first step of the start ended with code {code}"
        ))),
        Err(error) => Err(failed(format_args!("the start cannot be read: {error}"))),
    }
}

/// starts `program` with `args`, the saved environment and `folder`, or else the
/// Crewshed folder of that environment, as its working folder.
pub(super) fn detach(program: &Path, args: &[OsString], folder: Option<&Path>) -> io::Result<()> {
    let saved = saved_environment()?;
    let folder = match folder {
        Some(folder) => folder.to_path_buf(),
        None => saved
            .get("LOCALAPPDATA")
            .map(|local| PathBuf::from(local).join("crewshed"))
            .ok_or_else(|| io::Error::other("no LOCALAPPDATA is saved for this user"))?,
    };
    fs::create_dir_all(&folder)?;
    let flags = co::CREATE::DETACHED_PROCESS | co::CREATE::NEW_PROCESS_GROUP;
    Command::new(program)
        .args(args)
        .env_clear()
        .envs(saved.into_variables())
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(flags.raw())
        .spawn()
        .map(drop)
}

/// the variables of one key, with whether each may name others; `None` where the key
/// is not there.
fn values(root: &w::HKEY, key: &str) -> io::Result<Option<Vec<(String, String, bool)>>> {
    let failed = |error: co::ERROR| {
        io::Error::other(format!("the registry key {key} cannot be read: {error}"))
    };
    let opened = match root.RegOpenKeyEx(Some(key), co::REG_OPTION::NoValue, co::KEY::READ) {
        Ok(opened) => opened,
        Err(co::ERROR::FILE_NOT_FOUND) => return Ok(None),
        Err(error) => return Err(failed(error)),
    };
    let names = opened
        .RegEnumValue()
        .map_err(failed)?
        .map(|value| value.map(|(name, _)| name))
        .collect::<Result<Vec<_>, _>>()
        .map_err(failed)?;
    let mut values = Vec::new();
    for name in names {
        match opened.RegQueryValueEx(Some(&name)).map_err(failed)? {
            w::RegistryValue::Sz(value) => values.push((name, value, false)),
            w::RegistryValue::ExpandSz(value) => values.push((name, value, true)),
            _ => {}
        }
    }
    Ok(Some(values))
}

/// the values of `key` that `wanted` names, each under the variable's name.
fn named(key: &str, wanted: &[(&str, &str)]) -> io::Result<Vec<(String, String, bool)>> {
    let found = values(&w::HKEY::LOCAL_MACHINE, key)?.unwrap_or_default();
    Ok(wanted
        .iter()
        .filter_map(|(value, variable)| {
            found
                .iter()
                .find(|(name, ..)| name.eq_ignore_ascii_case(value))
                .map(|(_, value, expandable)| ((*variable).to_string(), value.clone(), *expandable))
        })
        .collect())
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
