---
type: Definition
title: "Crewshed host names"
description: "Which names on a host differ from those of Marshal 0.3.0, which do both share, and where does the old name remain?"
---

# Crewshed host names

<a id="renaming-the-cli"></a>

## Command names before `crewshed`

The earlier runner command had the provisional name `runners`, the repository's
name then. Every release that shipped that command called it `marshal`. The
development CLI is `crewshed`, a client of the core service. The project no longer
builds the `marshal` binary, but the names it gave the host stayed Marshal's until
the product's rename to Crewshed.

The app's executable is `marshal-app.exe`, a name of its own, so Task Manager tells it
from a leftover `marshal.exe`; the host names do not derive from it.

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

## Where the old names remain

The product, its library and this repository are Crewshed. The names below keep
`marshal`, the old repository name `runners`, or text that shows one of them. Each
stays until the change in its last column.

| Where the old name remains                                                                                                                                                                                                                                                                                                                                            | Why it stays                                                  | Ends with                                                                                                                                                                                               |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The Tauri shell in `app/crates/app`: its package and executable `marshal-app`, its text, identifiers, tests and test variables, and documents that name them                                                                                                                                                                                                          | The shell is to be deleted, not renamed                       | [#272](https://github.com/axross/crewshed/issues/272)                                                                                                                                                   |
| The whole GPUI trial in the same crate: its text, identifiers and `marshal-gui` pipe                                                                                                                                                                                                                                                                                  | The trial is renamed as one piece                             | [#370](https://github.com/axross/crewshed/issues/370)                                                                                                                                                   |
| Installer, bundle, signing, update feed and release: identifiers such as `app.axross.marshal`, folders, registry keys, asset and artifact names, `marshal-feed-check`, the headers of the licence notices that ship with the app and their generator, their scripts and tests, and the text that names them                                                           | The system, the updater and the releases know the app by them | [#366](https://github.com/axross/crewshed/issues/366) and [#374](https://github.com/axross/crewshed/issues/374), which replace them                                                                     |
| The shell's package, executable and bundle names wherever else they appear, such as `marshal-app.exe` and `Marshal.app` in shared crates, tests, tasks and workflows, and an instruction that sends an operator to that file, bundle, Start menu entry, login item or process                                                                                         | That is the name the operator finds                           | [#272](https://github.com/axross/crewshed/issues/272); where the definition outlives it, [#366](https://github.com/axross/crewshed/issues/366) or [#374](https://github.com/axross/crewshed/issues/374) |
| What the library must know about Marshal: the check and the handling of leftover containers, with the two lock names, the two container labels, their identifiers, tests and messages; the tests of old images and VMs; the recovery for a diagnostic container; this page; and the notes on a shared image tag                                                       | Marshal can still run on the same computer                    | A later change, which [#369](https://github.com/axross/crewshed/issues/369) makes possible                                                                                                              |
| Statements about Marshal's releases and what was observed with them, the pages on installing, updating and removing the released app, hosts that still run it, and links to history, `github.com/axross/runners` links and the anchors that keep old links to a renamed heading working among them, with the release record's rule that no repository takes that name | They describe what exists under that name                     | [#369](https://github.com/axross/crewshed/issues/369) for the hosts; history stays                                                                                                                      |
| Text in documents and comments that quotes what the Tauri shell or the GPUI trial shows or logs, such as its menu entries                                                                                                                                                                                                                                             | A quotation matches the program                               | The shell, [#272](https://github.com/axross/crewshed/issues/272), or the trial, [#370](https://github.com/axross/crewshed/issues/370)                                                                   |
| Third-party text, such as the .NET class `Marshal` and the names in licence notices                                                                                                                                                                                                                                                                                   | The names are not this project's                              | Stays                                                                                                                                                                                                   |

### Searching for the old name

From the repository root, list the tracked paths that hold `marshal`, in any case,
then the scripts that hold it, and then the lines of the other tracked files:

```sh
git ls-files | grep -i marshal

git grep -lia marshal -- .github/scripts

git grep -nia marshal -- . ':!app/crates/app' ':!app/notices' ':!docs/core/host-names.md' \
  ':!.github/scripts' ':!cli/*marshal*.rs' |
  sed -E 's/(marshal-app|Marshal\.app|app\.axross\.marshal|marshal-(feed-check|release|macos|<v|[0-9]))//g' |
  grep -iE '^[^:]+:[0-9]+:.*marshal'
```

Every script that the second command lists must build, install, sign, release or test
the app. The third command leaves out those scripts and the paths that are wholly an
exception: the licence notices and their generator, this page, and the files of the
check for Marshal. It leaves out `app/crates/app` too, which has a search of its own
below. It also strips the shell's file and bundle names and some of the release's
asset and artifact names. Where a change uses `marshal-app` or `app.axross.marshal`
for anything but the shell and its bundle, the search does not show it.

Read every line that remains against the table. A line about a running Marshal, its
lock, its labels, its containers or its images belongs to the check, and so does an
identifier for one of them, such as `MarshalLock`. A line
about `v0.3.0`, an earlier release or the released `marshal` command belongs to the
releases, and so does a page that describes installing or removing the released app.
A line that names an installer, a bundle, a release file or an entry must use the name
that is there. A line that only calls the product, its agent, its library or its
window Marshal fits no exception, on a page about updates or signing too: rename it.

Inside `app/crates/app`, only the shell's and the trial's own names are an exception. A
name that belongs to the library or to a shared crate, such as a settings key, a
folder or a type, follows the rename there too. Read every line that this search
finds against the first three rows of the table:

```sh
git grep -nia marshal -- app/crates/app
```

The tests of the check build the old names from parts, so that a bulk rename cannot
change a test with the code. The searches above miss those names, and this one
finds them:

```sh
git grep -nE '"(shal|ners)'
```

`runners` is also an ordinary word, a TOML key and part of a GitHub API path, so no
search can tell the old repository name apart. It remains only in the rows above:
Marshal 0.3.0's image and container labels, the links to history and the release
record's rule.
