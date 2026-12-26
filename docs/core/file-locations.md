---
type: Specification
title: "File locations"
description:
  "Where are the configuration, logs, private state, lock, control channel,
  diagnostics and licence notices on Windows and macOS?"
---

# File locations

This page says where today's app keeps its files, as the current source builds it.
The released Marshal keeps its configuration and logs in other folders, and some
names here are still Marshal's;
[Crewshed host names](./host-names.md) compares them. The
[core service and the command line](./core-service.md), which no release holds, use
the same configuration and log folders, and add
[what a start needs](#the-core-service). The configuration folder is what these
pages call the Crewshed folder.

`~` is the user's home folder. Tokens are not files;
[Host token store](./token-store.md) says where each system keeps them.

## Configuration

| Item                 | Windows                      | macOS                                     |
| -------------------- | ---------------------------- | ----------------------------------------- |
| Configuration folder | `%LOCALAPPDATA%\crewshed\`   | `~/Library/Application Support/crewshed/` |
| Configuration file   | `config.toml` in that folder | `config.toml` in that folder              |

[The Agent's Configuration](./resident-agent.md#the-agents-configuration) says how
the agent loads the file, how it migrates a `config.json` in the same folder, and
who must own the folder on macOS.
[Control Channel](./foreground-instance.md#control-channel) says when the macOS
folder is created, and [Changing the File](./toml-configuration.md#changing-the-file)
how a write protects `config.toml`. To prepare the file, an operator follows the
[Windows](../runner-hosts/windows-pools.md#the-host-configuration) or
[Mac](../runner-hosts/mac-pools.md#the-host-configuration) host configuration.

## Logs

| Item              | Windows                         | macOS                       |
| ----------------- | ------------------------------- | --------------------------- |
| Log folder        | `%LOCALAPPDATA%\crewshed\logs\` | `~/Library/Logs/crewshed/`  |
| The agent's files | `crewshed-<time>-<pid>.log`     | `crewshed-<time>-<pid>.log` |
| The app's files   | `app-<time>-<pid>.log`          | `app-<time>-<pid>.log`      |

[Logs](../app/session.md#logs) says when a file is continued in a new one and how
many are kept. [The Log](./foreground-commands.md#the-log) says how the folder is
created and checked.

## Private state

The app keeps these for itself:

| File or folder                      | What it is for                                                                                                                           | Windows                               | macOS                                                                                                                                                        |
| ----------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `update-stopped-by-you.json`        | Says whether the runners start after an [update](../app/updates.md#updates)                                                              | In the configuration folder           | In the configuration folder                                                                                                                                  |
| `agent-ended-moved`                 | Says that the last agent ended because [the app was moved or replaced](../app/mac-installation.md#installing-upgrading-and-uninstalling) | Not written                           | In the configuration folder                                                                                                                                  |
| `login-item-registered-by-crewshed` | Records that the app registered its [login item](../app/session.md#the-agent-and-the-apps-session)                                       | Not written                           | In the configuration folder                                                                                                                                  |
| Update staging                      | Holds the files of an [update](../app/updates.md#updates) while it installs                                                              | `%LOCALAPPDATA%\Marshal MSI staging\` | Folders `tauri_current_app…` and `tauri_updated_app…` in the system's temporary folder, or beside the app when the app is on another volume than that folder |
| Previous version of the app         | Kept only when an update on the Mac could neither [install nor be undone](../app/updates.md#updates)                                     | None                                  | `Marshal (previous version).app` beside the app or in the home folder; if neither can be written, `current_app` in the staging folder `tauri_current_app…`   |
| Web view data                       | Holds what the app's web view stores                                                                                                     | `%LOCALAPPDATA%\app.axross.marshal\`  | `~/Library/WebKit/app.axross.marshal/` and `~/Library/Caches/app.axross.marshal/`                                                                            |

## Lock and control channel

| Item                     | Windows                                               | macOS                                      |
| ------------------------ | ----------------------------------------------------- | ------------------------------------------ |
| Instance lock            | The named pipe `\\.\pipe\crewshed-instance`           | `/Users/Shared/.crewshed-instance.lock`    |
| Control channel          | The named pipe `\\.\pipe\crewshed-control-<user SID>` | `control.sock` in the configuration folder |
| Second launch of the app | A named mutex                                         | `/tmp/app_axross_marshal_si.sock`          |

[Single-Instance Lock](./foreground-instance.md#single-instance-lock) and
[Control Channel](./foreground-instance.md#control-channel) say how each is built
and who can reach it. The last row lets a second launch of the app find the running
one.

## The core service

| Item                             | Windows                                               | macOS                                                                                                                                                 |
| -------------------------------- | ----------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| Lock of the user's core          | The named pipe `\\.\pipe\crewshed-core-<user SID>`    | `core.lock` in the configuration folder                                                                                                               |
| Start lock of the user's clients | The named pipe `\\.\pipe\crewshed-start-<user SID>`   | `start.lock` in the configuration folder                                                                                                              |
| Record of the core's process     | `core.process` in the configuration folder            | None                                                                                                                                                  |
| Reasons of starts that failed    | `attempts\<attempt>.json` in the configuration folder | `attempts/<attempt>.json` in the configuration folder                                                                                                 |
| The launchd job of a core        | None                                                  | The label `app.axross.crewshed-core.run.<attempt>` in `gui/<uid>`; its property list, `attempts/<attempt>.plist`, is removed once launchd has read it |

The core and its clients take the user's folders from the account, so a changed
`HOME` or `LOCALAPPDATA` moves none of them; the app's agent follows those
variables. For a user whose environment is as the system set it, both name the
same folders.

The core's log files are [the agent's](#logs). On macOS the two lock files and the
folder of the attempts are only the user's, as is the folder that holds them.
[Starting a core](./core-service.md#starting-a-core) says what each is for.

## Diagnostics

Each pool with diagnostics on names its own folder in `diagnostic_directory`,
which has no default on either system.
[Schema Version 1](./toml-configuration.md#schema-version-1) states the key,
[Diagnostic jobs and retained evidence](./diagnostics.md#diagnostics) what is
exported there, and
[Collecting private diagnostics](../runner-hosts/windows-diagnostics.md#collecting-private-diagnostics)
how an operator prepares the folder on Windows.

## Licence notices

These are the notices of the installed app:

| Item                      | Windows                                                   | macOS                                                                  |
| ------------------------- | --------------------------------------------------------- | ---------------------------------------------------------------------- |
| `THIRD-PARTY-NOTICES.txt` | `%LOCALAPPDATA%\Programs\marshal\THIRD-PARTY-NOTICES.txt` | `/Applications/Marshal.app/Contents/Resources/THIRD-PARTY-NOTICES.txt` |

A copy of the app in `~/Applications` holds the file in its own bundle there.
[Generating licence notices](../app/notices.md#licence-notices) says how the file
is made. [#366](https://github.com/axross/crewshed/issues/366) adds where the
command line's package puts its notices.
