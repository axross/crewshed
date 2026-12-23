---
type: Definition
title: "Marshal host names"
description: "Which names on a host are new since Marshal 0.3.0, which are shared with it, and which stay?"
---

# Marshal host names

## Renaming the CLI

The CLI's name is `marshal`. It was provisionally `runners`, the repository's name
then, until it was renamed before any release. The command-line binary that carried
it is no longer built, but the per-host names derive from it, and the agent keeps
them:

- the instance lock, `\\.\pipe\marshal-instance` on Windows and
  `/Users/Shared/.marshal-instance.lock` on macOS;
- the control channel, `\\.\pipe\marshal-control-<user SID>` on Windows and a
  `control.sock` under `~/Library/Application Support/marshal/` on macOS;
- the log directory and file names, `%LOCALAPPDATA%\marshal\logs\` and
  `~/Library/Logs/marshal/`, with the `marshal-` prefix.

A rename would be a breaking change for every host that runs the last command-line
release or the app. An agent under the new names would not see a running instance's
lock, so a second one could start beside it; the app could not reach that instance's
channel; and the logs would land in a new directory, away from the earlier ones.

The app's executable is `marshal-app.exe`, a name of its own, so Task Manager tells it
from a leftover `marshal.exe`; the names above do not derive from it.

The `runners` names still in the repository were taken from the repository name, not
the binary's: the `.cache/runners` directory, the CI image tag
`runners-docker-test:ci`, the login-profile markers in `.agents/setup`, the
`repository=runners` telemetry attribute in `.claude/settings.example.json`, and the
Amp continuation marker.

## Names that differ from Marshal 0.3.0

These names that the agent makes on a host differ from the ones that the released
Marshal `v0.3.0` makes. No old name is used in place of a new one.

| Name                        | Marshal 0.3.0                                       | This build                                             |
| --------------------------- | --------------------------------------------------- | ------------------------------------------------------ |
| Job, golden and build VMs   | `marshal-job-`, `marshal-golden-`, `marshal-build-` | `crewshed-job-`, `crewshed-golden-`, `crewshed-build-` |
| Launcher in a golden VM     | `/usr/local/bin/marshal-launch`                     | `/usr/local/bin/crewshed-launch`                       |
| Temporary image tag         | `marshal-build-<time>`                              | `crewshed-build-<time>`                                |
| Image labels                | `com.github.axross.runners.*`                       | `com.github.axross.crewshed.*`                         |
| Container labels            | `runners.diagnostic-lifecycle`, `runners.cpu-probe` | `crewshed.diagnostic-lifecycle`, `crewshed.cpu-probe`  |
| `User-Agent` sent to GitHub | `marshal/<version>`                                 | `crewshed/<version>`                                   |

An image or a golden VM that Marshal built carries the old labels or name only, so
this build asks for a new build. Marshal's VMs are neither used nor deleted. The two
old container labels are read for one thing each, while a pool is prepared: a
[diagnostic container that Marshal left](../runner-hosts/windows-diagnostics.md#recover-a-diagnostic-container-that-marshal-left)
is kept and refuses its pool, and a CPU probe container that Marshal left is removed.

## Names that both products share

Both name these alike, from the pool names and the configuration that the operator
chooses:

- job container names and CPU probe container names;
- runner names;
- cache volumes;
- diagnostic bundle names;
- scale set names;
- the image tag, which is the configured `image_name` or the default
  `actions-runner:local`.

On axpc both products use the same Docker Engine, so a build by either one replaces
the image under a shared tag. The other product then refuses that image and registers
no runner until it builds again. On axmc each product builds the image inside a golden
VM of its own, so neither replaces the other's image.
