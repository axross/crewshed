---
type: Definition
title: "Marshal host names"
description: "Which names on a host are new since Marshal 0.3.0, which are shared with it, and which stay?"
---

# Marshal host names

## Renaming the CLI

The CLI's name is `marshal`. It was provisionally `runners`, the repository's name
then, until it was renamed before any release. The command-line binary that carried
it is no longer built, but the names it gave a host stayed Marshal's until the
product's rename to Crewshed gave them new values.

The app's executable is `marshal-app.exe`, a name of its own, so Task Manager tells it
from a leftover `marshal.exe`; the host names do not derive from it.

The `runners` names still in the repository were taken from the repository name, not
the binary's: the `.cache/runners` directory, the CI image tag
`runners-docker-test:ci`, the login-profile markers in `.agents/setup`, the
`repository=runners` telemetry attribute in `.claude/settings.example.json`, and the
Amp continuation marker.

## Names that differ from Marshal 0.3.0

These names that the agent makes on a host differ from the ones that the released
Marshal `v0.3.0` makes. No old name is used in place of a new one, and nothing of
Marshal's is read, imported or deleted except as the paragraphs below say.

| Name                        | Marshal 0.3.0                                                                | This build                                                                      |
| --------------------------- | ---------------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| Instance lock, Windows      | `\\.\pipe\marshal-instance`                                                  | `\\.\pipe\crewshed-instance`                                                    |
| Instance lock, macOS        | `/Users/Shared/.marshal-instance.lock`                                       | `/Users/Shared/.crewshed-instance.lock`                                         |
| Control channel, Windows    | `\\.\pipe\marshal-control-<user SID>`                                        | `\\.\pipe\crewshed-control-<user SID>`                                          |
| Control channel, macOS      | `~/Library/Application Support/marshal/control.sock`                         | `~/Library/Application Support/crewshed/control.sock`                           |
| Configuration folder        | `%LOCALAPPDATA%\marshal\`, `~/Library/Application Support/marshal/`          | `%LOCALAPPDATA%\crewshed\`, `~/Library/Application Support/crewshed/`           |
| Logs                        | `%LOCALAPPDATA%\marshal\logs\`, `~/Library/Logs/marshal/`, prefix `marshal-` | `%LOCALAPPDATA%\crewshed\logs\`, `~/Library/Logs/crewshed/`, prefix `crewshed-` |
| Private temporary files     | `.marshal-uid-<n>`                                                           | `.crewshed-uid-<n>`                                                             |
| Stored tokens               | service `app.axross.marshal`, label `Marshal: <key>`                         | service `app.axross.crewshed`, label `Crewshed: <key>`                          |
| Windows sign-in value       | `Marshal`; `MarshalTest` in a debug build                                    | `Crewshed`; `CrewshedTest` in a debug build                                     |
| Login item record, macOS    | `login-item-registered-by-marshal`                                           | `login-item-registered-by-crewshed`                                             |
| Job, golden and build VMs   | `marshal-job-`, `marshal-golden-`, `marshal-build-`                          | `crewshed-job-`, `crewshed-golden-`, `crewshed-build-`                          |
| Launcher in a golden VM     | `/usr/local/bin/marshal-launch`                                              | `/usr/local/bin/crewshed-launch`                                                |
| Temporary image tag         | `marshal-build-<time>`                                                       | `crewshed-build-<time>`                                                         |
| Image labels                | `com.github.axross.runners.*`                                                | `com.github.axross.crewshed.*`                                                  |
| Container labels            | `runners.diagnostic-lifecycle`, `runners.cpu-probe`                          | `crewshed.diagnostic-lifecycle`, `crewshed.cpu-probe`                           |
| `User-Agent` sent to GitHub | `marshal/<version>`                                                          | `crewshed/<version>`                                                            |

The credential service is not the app's bundle identifier, which is
`app.axross.marshal` still, with the folders the app's window keeps under it, its
login item, and what its installer, signing and update feed name.

Because the two locks differ, holding this build's lock does not keep Marshal from
running. So this build looks at Marshal's lock, and starts no runner and builds no
image while Marshal holds it:
[The check for Marshal](./foreground-instance.md#the-check-for-marshal) says when and
what it cannot prevent. That look is the one use of Marshal's two lock names.

An image or a golden VM that Marshal built carries the old labels or name only, so
this build asks for a new build. Marshal's VMs are neither used nor deleted. The two
old container labels are read for one thing each, while a pool is prepared: a
[diagnostic container that Marshal left](../runner-hosts/windows-diagnostics.md#recover-a-diagnostic-container-that-marshal-left)
is kept and refuses its pool, and a CPU probe container that Marshal left is removed,
while Marshal's lock is free.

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
