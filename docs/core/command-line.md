---
type: Specification
title: "The command line"
description:
  "Which commands will the command line have, what will each confirm and print,
  and which exit code will it end with?"
---

# The command line

**This page describes a design of which only a part is built.**
[What is built](#what-is-built) lists the commands available today. These issues of
[Epic #376](https://github.com/axross/crewshed/issues/376) build it:
[#361](https://github.com/axross/crewshed/issues/361) (runners, tokens, output
and confirmation), [#362](https://github.com/axross/crewshed/issues/362)
(configuration, lifecycle settings and token verification), [#363](https://github.com/axross/crewshed/issues/363) (images
and host checks), [#364](https://github.com/axross/crewshed/issues/364) (logs,
diagnostics and GitHub status),
[#365](https://github.com/axross/crewshed/issues/365) (login and replacement),
[#366](https://github.com/axross/crewshed/issues/366) (the package) and
[#367](https://github.com/axross/crewshed/issues/367) (updates). The app is a
client of its own agent, over
[protocol version 2](./agent-protocol.md#protocol-version-2), and the library's
foreground commands run through [a test helper](./entry-points.md#running-it).

The command line is `crewshed`, a client of the
[core service](./core-service.md) over [protocol version 3](./protocol-v3.md).

## What is built

The package `crewshed` in `cli/command/` builds the
[`crewshed` executable](./entry-points.md#the-command-line-executable), which no
release holds. The development build supports these commands, each with
`--json` and the [output rules](#output) below.

| Subject       | Available verbs                                                                                                        |
| ------------- | ---------------------------------------------------------------------------------------------------------------------- |
| `core`        | `start`, `stop`, `status`, `version`                                                                                   |
| `runners`     | `start`, `stop`, `restart`, `status` with or without `--follow`                                                        |
| `operations`  | `list`, `show`, `follow`, `cancel`                                                                                     |
| `config`      | `show`, `check`, `create`, `apply`, `reload`, `set`, `unset`, `add-pool`, `remove-pool`, `add-volume`, `remove-volume` |
| `tokens`      | `list`, `set`, `remove`, `verify`                                                                                      |
| `settings`    | `list`, `set`, `unset`                                                                                                 |
| `logs`        | `path`, `list`, `show` with or without `--follow`                                                                      |
| `diagnostics` | `path`, `list`, `collect`                                                                                              |
| `images`      | `list`                                                                                                                 |
| `host`        | `check`                                                                                                                |

`crewshed diagnostics path` reads the local `config.toml` even when the core
has stopped. It prints each pool with diagnostics enabled and its export folder.
In JSON, each entry in `pools` has a `pool` and a `directory`.
A missing file or a configuration with no destinations gives an empty list.
An invalid or unreadable file gives `config_invalid` (exit 9).

`crewshed diagnostics list` asks the running core for
[retained evidence and capacity](./protocol-v3.md#logs-diagnostics-and-host-checks).
An earlier job can still point to a different folder for the same pool.
The command prints `unknown` for counts the core cannot obtain.
Without a core it exits with code 3. Neither command creates a folder or
collects evidence.

Use `crewshed diagnostics collect --preview` to see which targets the core
would remove and whether each pool has room for new bundles.
Without a running core, the preview exits with code 3 and starts nothing.

`crewshed diagnostics collect` attempts removal even if export fails.
Without a core, [confirmation](#confirmation) covers all eligible evidence
before the command starts a core. With a running core, a terminal prompt
accepts only the loss shown.

The command waits and prints the finished operation, including
[each target's outcome](./protocol-v3.md#logs-diagnostics-and-host-checks).
An empty collection succeeds. A failed collection exits with code 13,
even when the core removed every target. With `--json`, read the operation
from standard output and the error from standard error.
Use `--no-wait` to print the current operation instead.

`crewshed host check` asks the running core
[what the computer lacks](./protocol-v3.md#logs-diagnostics-and-host-checks) and
prints every result with its next step. `crewshed images list` prints each
[image that the configured pools need](./protocol-v3.md#images) with its kind,
presence, details and warnings. Neither command starts a core: without one, both
exit with code 3.

`crewshed logs path` prints the local log folder (`path` in JSON).
`crewshed logs list` prints one core log name per line, newest first.
Pass a name to `crewshed logs show` to print that file's masked lines.
Without a name, the command reads the active log or the newest one after a
stop. With no files, it prints nothing and succeeds. The log commands never
start a core. See [log results](./protocol-v3.md#logs-diagnostics-and-host-checks)
for the JSON fields and file checks.

If the command cannot read the log or finds invalid UTF-8, it exits with
code 13 (`operation_failed`) and prints no partial text.
If the encoded answer exceeds 16 MiB, the command also exits with code 13.
Use `crewshed logs path` to find the file and read it directly.

`crewshed logs show --follow` prints the same initial text and then each
addition once. Without a name it waits for the first log and follows new
files across rotation, stops and restarts. With a name it follows only
that file. If the file disappears, the command exits with code 10
(`unknown_log`). An oversized update exits with code 13 and points to
`crewshed logs path`.

`crewshed describe` prints the [output schemas](#output) without contacting a core.
The development build uses the [exit codes](#exit-codes) for the errors it
can report. It has the following limits.

- Other commands in the [design](#commands) exit with code 15.
  An unknown command is a usage error.
- `core start` replaces no older core. It uses the one that runs, says that it is
  older, and names `core stop` and `core start` as the way to run the newer one.
  So its `--after-jobs`, `--yes`, `--max-failed-jobs`, `--no-wait` and
  `--request-key` are taken and have no effect.
- Without a core, either stop succeeds without starting one. The core keeps
  no record on disk of whether runners are wanted.

## Commands

A command is `crewshed`, a subject and a verb, such as `crewshed runners stop`,
except `licenses` and `describe`. "Client" below means that the command line
does the work itself. In the synopses, these stand for groups of options:

| Name     | Options                                                                   |
| -------- | ------------------------------------------------------------------------- |
| `MODE`   | `--after-jobs` with an optional `--wait-limit <duration>`, or `--if-idle` |
| `LOSS`   | `--preview`, `--yes`, `--max-failed-jobs <number>`                        |
| `WAIT`   | `--no-wait`, `--request-key <key>`                                        |
| `TARGET` | `--repository <owner/name>` or `--organization <login>`                   |

Every command also takes `--json`.

| Subject          | Command and arguments                                            | Behind it                                    |
| ---------------- | ---------------------------------------------------------------- | -------------------------------------------- |
| Core             | `core start [--after-jobs] LOSS WAIT`                            | Client; `core.replace` for an older core     |
|                  | `core stop MODE LOSS WAIT`                                       | `core.stop`                                  |
|                  | `core status`                                                    | `core.status`                                |
|                  | `core version`                                                   | Client; the core's version from `core.hello` |
| Runners          | `runners start WAIT`                                             | `runners.start`                              |
|                  | `runners stop MODE LOSS WAIT`                                    | `runners.stop`                               |
|                  | `runners restart MODE LOSS WAIT`                                 | `runners.restart`                            |
|                  | `runners status [--follow]`                                      | `state.get`; the `state` topic               |
| Operations       | `operations list`                                                | `operations.list`                            |
|                  | `operations show <id>`                                           | `operations.get`                             |
|                  | `operations follow <id>`                                         | `operations.wait`; the `state` topic         |
|                  | `operations cancel <id> LOSS`                                    | `operations.cancel`                          |
| Configuration    | `config show`                                                    | `config.read`                                |
|                  | `config create <file>`                                           | `config.apply` with `create`                 |
|                  | `config check [<file>]`                                          | `config.check`                               |
|                  | `config set <key>=<value>... [--unset <key>]... [--pool <name>]` | `config.edit`                                |
|                  | `config unset <key>... [--pool <name>]`                          | `config.edit`                                |
|                  | `config add-pool <name> <key>=<value>...`                        | `config.edit`                                |
|                  | `config remove-pool <name>`                                      | `config.edit`                                |
|                  | `config add-volume <pool> <suffix> <mount-path>`                 | `config.edit`                                |
|                  | `config remove-volume <pool> <suffix>`                           | `config.edit`                                |
|                  | `config apply <file> --revision <revision>`                      | `config.apply`                               |
|                  | `config reload`                                                  | `config.reload`                              |
| Tokens           | `tokens list`                                                    | `tokens.list`                                |
|                  | `tokens set TARGET`                                              | `tokens.set`                                 |
|                  | `tokens remove TARGET LOSS`                                      | `tokens.remove`                              |
|                  | `tokens verify [TARGET]`                                         | `tokens.verify`                              |
| Images           | `images list`                                                    | `images.list`                                |
|                  | `images build LOSS WAIT`                                         | `images.build`                               |
|                  | `images cancel LOSS`                                             | `operations.cancel` on the build under way   |
| GitHub status    | `github status [--follow]`                                       | `github.get`; the `github` topic             |
| Settings         | `settings list`                                                  | `settings.get`                               |
|                  | `settings set <name> <on\|off> LOSS`                             | `settings.set`                               |
|                  | `settings unset <name> LOSS`                                     | `settings.set`                               |
| Logs             | `logs path`                                                      | Client                                       |
|                  | `logs list`                                                      | `logs.list`                                  |
|                  | `logs show [<log>] [--follow]`                                   | `logs.read`; the `logs` topic                |
| Diagnostics      | `diagnostics path`                                               | Client                                       |
|                  | `diagnostics list`                                               | `diagnostics.list`                           |
|                  | `diagnostics collect LOSS WAIT`                                  | `diagnostics.collect`                        |
| Host             | `host check`                                                     | `host.check`                                 |
| Updates          | `update check`                                                   | Client                                       |
|                  | `update install [--after-jobs] LOSS WAIT`                        | Client; only the replacement is the core's   |
| The command line | `licenses`                                                       | Client                                       |
|                  | `describe`                                                       | Client                                       |

- Each command from `config create` to `config reload`, except `config check`,
  writes the configuration. Each of those also takes `LOSS` and `WAIT`, and each
  but `config create` takes `--revision <revision>`.
- A `<file>` is a complete configuration, and `-` reads it from standard input.
  A `<key>` is a [configuration key](./protocol-v3.md#configuration), and
  `labels` takes several values, separated by commas.
- `config set` and `config unset` send all their keys as one change, since some
  keys are valid only together, such as `diagnostics` and
  `diagnostic_directory`. `--unset` removes a key in the same change, so a pool
  can go from `repository` to `organization`.
- A settings `<name>` is `start_at_login`, `keep_awake`,
  `stop_on_network_change` or `resume_after_stop`.
- A `<duration>` is a number with `s`, `m` or `h`, such as `30m`.

## Editing individual values

Use a host key on its own, such as `routing_label` or `budget.cpus`. For a pool
key, give the pool's name with `--pool`. For example, to move a pool named
`build` from a repository to an organization, select the runner group and
remove the old target in the same command:

```sh
crewshed config set --pool build organization=example runner_group=Default --unset repository
```

The core checks the resulting configuration as a whole. If the change is
invalid, it saves nothing. A batch can contain up to 100 edits, counting
each key set or unset. Give each key only once. If you rename a pool,
use its original name with `--pool`. The command sends the rename last.
For larger changes, use `config check` and
`config apply` with a complete file.

To add a pool and attach a volume on a Windows host, use its name in both
commands. Remove the volume by its suffix before removing the pool:

```sh
crewshed config add-pool tests repository=example/tests runners=1 labels=tests,fast
crewshed config add-volume tests cache /cache
crewshed config remove-volume tests cache
crewshed config remove-pool tests
```

Without `--revision`, these commands read the current file revision before
submitting the change. To edit a version you already inspected, pass its
revision explicitly. A conflicting change requires a fresh read.

## Lifecycle settings

Run `crewshed settings list` to see which values the core uses and which
come from defaults. For example, `crewshed settings set keep_awake off`
saves an explicit value in `config.toml`. Run
`crewshed settings unset keep_awake` to restore the default. The
[settings response](./protocol-v3.md#settings) reports login registration
as `unverified`. Saving `start_at_login` does not register the core with
the operating system yet.

If another editor changed the file, a write or its preview exits with
code 8. Review the file with `crewshed config show` and
`crewshed config check`. If you want the core to use it, run
`crewshed config reload` before retrying the preference change.

## Without a running core

`crewshed config show` reads the current `config.toml` and prints the
[`config.read` result](./protocol-v3.md#configuration).
`crewshed config check` checks the same file. To check a replacement, pass its
path or use `crewshed config check -` with TOML on standard input. A proposal
uses the checkout rules at the host's configuration path, wherever the input
came from. Neither command saves changes or converts a legacy file.

If the core is unavailable, the command warns on standard error and uses the
same validator locally. No core executable or credentials are needed. Only
the core can compare a proposal with the pools in use. An offline check
reports that comparison as unavailable. A check that finds an invalid
configuration prints the problems and exits with code 9.

The rule is under
[What starts the core and the runners](./core-service.md#what-starts-the-core-and-the-runners).
This table applies it to each command.

| Commands                                                                                                                                                                                        | What happens                                                                                                                                                                                       |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `core start`, `runners start`, `runners restart`, `images build`, the configuration commands that write, `tokens set`, `tokens remove`, `settings set`, `settings unset`, `diagnostics collect` | The core starts, after any confirmation                                                                                                                                                            |
| `runners stop`, `core stop`, while a return of the runners is due or waits to resume                                                                                                            | They need the confirmation and end the return. `--preview` works and shows it                                                                                                                      |
| `runners stop`, `core stop`, otherwise; `images cancel`                                                                                                                                         | Nothing to do; the command and its `--preview` say so and succeed. After a crash a stop also says that [some containers or virtual machines may remain](./protocol-v3.md#losses-without-a-preview) |
| `config show`, `config check`, the `logs` commands, `diagnostics path`, `licenses`, `describe`, `core version`, `update check`                                                                  | They work. The configuration and log commands read files locally. A configuration check cannot report effects on running pools.                                                                    |
| `update install`                                                                                                                                                                                | It installs, and starts no core. Its `--preview` succeeds and shows that nothing would be lost                                                                                                     |
| `core start --preview`                                                                                                                                                                          | It succeeds, shows that nothing would be lost, and starts no core                                                                                                                                  |
| Every other command, and every other `--preview`                                                                                                                                                | Exit code 3, with `core start` as the next step                                                                                                                                                    |

[Stopping when no core runs](./core-service.md#stopping-when-no-core-runs) says
how a stop is kept without a core.

## Older, newer and other cores

A command acts on what it finds as follows:

| What the command line finds                           | What a command that needs the core does                                                                  |
| ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| No core                                               | [The table above](#without-a-running-core)                                                               |
| Access to the core blocked by the system or a sandbox | Exit code 4, and says that it cannot tell whether a core runs                                            |
| A core that does not answer                           | Exit code 11                                                                                             |
| A core of another user                                | Exit code 6                                                                                              |
| The agent of the current GUI                          | Exit code 6, and says to quit the Crewshed app                                                           |
| An older core                                         | Works with it, within the limits below, and says that a newer one is available; `core start` replaces it |
| A newer core                                          | Works with it, within the limits below                                                                   |

Every command that has a method behind it needs the core, and so do `core start`
and `update install`, with these two exceptions:

- `config show`, `config check` and the `logs` commands work as
  [without a core](#without-a-running-core) when the table gives an exit code or
  there is no common version, and say so on standard error.
- `core version` always prints the command line's own version. It adds the
  core's, or why that is not known.

`update install` refuses before it installs when the table gives an exit code.

While Marshal runs, the core answers, and a command that would start runners or
build an image is [refused](./core-service.md#finding-the-core).

A command works with a core that is one protocol version older or newer, unless
it needs something that the older core lacks. Such a command ends with exit code
15 and says that a newer core is available. With a greater distance there is no
common version. Of the commands that call the core, only these then work: status
(`core status`), stopping (`core stop`, `runners stop`), replacing
(`core start`, `update install`), and following or cancelling an operation
(`operations show`, `operations follow`, `operations cancel`, `images cancel`).
They then wait without showing progress. A command that needs another method
ends with exit code 15. The commands that do not need the core always work. The
[version rules](./protocol-v3.md#version-rules) say why.

A newer copy replaces an older core
[at a start action only](./core-service.md#replacing-the-core). A sandbox can
also stop a core from [starting](./core-service.md#where-a-core-runs), and the
command line then says to start it outside. On Windows a job around the command
line that lets nothing leave stops it too, and so do administrator rights:
[starting a core](./core-service.md#starting-a-core) then ends with exit code 6.

## Waiting and following

Commands wait and follow by these rules:

- `runners status`, `github status` and `logs show` take `--follow`.
  Interrupting a follow changes nothing. When a replacement ends the core, the
  follow goes on with the newer one. When a stop ends it, or it is lost, the
  runner and GitHub follows end with exit code 3. The log command keeps
  reading locally, with `subscription` set to `local` in JSON, and reconnects
  when the core returns. When the core ends a subscription as
  `too_large`, the command ends with 13.
- A command waits for its [operation](./protocol-v3.md#operations) and shows
  progress. `--no-wait` prints the operation instead.
- `core start` succeeds with nothing to do when a core of the same or a newer
  version runs, and says which. `update install` replaces only a core that is
  older than the installed release, and otherwise succeeds without a
  replacement.
- `core start` and `update install`, after a replacement, print the older core's
  finished operation and the version of the core that now answers.
- `operations cancel` and `images cancel` wait until the operation has ended,
  print it and succeed, also when its work was done before the cancel took
  effect. An operation that had already finished when asked refuses the cancel.
- Interrupting the wait leaves the operation running and prints its id.
- Every other command that waits, and `operations follow`, ends with the
  [exit code](#exit-codes) of the operation's error, with 14 when the operation
  was cancelled, and with 0 when it succeeded. `operations show` ends with 0
  whatever the operation's state is.
- `--request-key` passes the caller's key. A repeat of a command that writes the
  configuration has to pass the same `--revision` too, since the parameters have
  to be the same. A key has [1 to 200 characters](./protocol-v3.md#text-fields).
  Any other ends as a usage error, for `core start` too, whether or not a core
  runs.

## Output

`crewshed describe` prints one JSON document even without `--json`. Its
`commands` object maps each command name, such as `runners restart`, to the
JSON Schema for its result. Use the separate `runners status --follow`
and `logs show --follow` entries for each line of those streams.
The `error` schema covers the error
document on standard error. The remaining fields describe the
[protocol](./protocol-v3.md#self-description) this client supports.

Every command prints by these rules:

- Results go to standard output, and messages and errors to standard error.
- `--json` prints one document, or one per line with `--follow`, and errors as
  JSON on standard error.
- Where a method is behind the command, the document has that method's result
  type. The other documents have types in the client library, and `describe`
  prints every schema.
- In that result, the `operation` of a command that waits is the finished
  [operation](./protocol-v3.md#operations), and with `--no-wait` it is the
  operation as it is then.
- With `--follow` each line is the parameters of one
  [`events.update`](./protocol-v3.md#events-and-notices), and the first carries
  the whole value.
- An error is one document: the [error data](./protocol-v3.md#errors) with a
  `message`. When an operation failed or was cancelled, standard output still
  has the operation.
- `host check` prints its result also when a check failed, and then ends with
  exit code 13 and the reason `check_failed`. `config check` does the same for a
  configuration that is not valid, with exit code 9 and `config_invalid`.
- A result that no method returns, such as that of a stop without a core, has a
  type of its own.
- Nothing prompts unless both standard input and standard error are a terminal.

## Stop modes

`runners stop`, `runners restart` and `core stop` take `--after-jobs` or
`--if-idle`, and `--wait-limit` with the first. Without them they stop now.
[Stop modes](./protocol-v3.md#stop-modes) says what each does.

`crewshed runners restart --after-jobs --no-wait` prints the operation
as soon as the core accepts it. Use its ID with
`crewshed operations follow <id>` to wait for the result. To keep the
runners going, use `crewshed operations cancel <id>` while the core still
waits. Interrupting the command alone leaves the operation running.

A restart checks the configuration before stopping any runner.
It uses that same runner plan after the wait, even if the file changes.
Preferences saved through `settings` during the wait stay in effect.
If a runner would stay stopped, the restart needs [confirmation](#confirmation).

## Confirmation

A command that would lose something needs a confirmation, by the
[definition of destructive](./protocol-v3.md#preview-and-accepted-loss) and its
two exceptions.

| Situation                               | What the command does                                           |
| --------------------------------------- | --------------------------------------------------------------- |
| On a terminal                           | Shows the preview, asks, and accepts exactly the loss it showed |
| Without a terminal, and without `--yes` | Changes nothing and exits with code 5                           |
| With `--yes`                            | Accepts any loss                                                |
| With `--preview`                        | Shows the preview and stops                                     |

`--max-failed-jobs` limits what `--yes` accepts. A `--wait-limit` can fail the
jobs that still run at the limit, and for `core stop` end a build, so the
command asks for that loss.

The rule covers cancelling a build or a start. It asks nothing:

- for a `runners stop` when no runner runs, starts, is noted to start, is due to
  return or waits to resume;
- for a restart or a configuration change that makes no job fail, takes no
  runner away, removes no held evidence and ends no wait to resume; or
- for cancelling a wait.

A runner whose job state is not known counts as busy.

`core start` and `update install` ask when they would replace a core on which a
job or a build runs, that holds evidence, or whose runners would not all start
again. When the accepted loss includes running jobs or a build, by an answer or
by `--yes`, the replacement waits at most 6 hours. With `--after-jobs` they
accept no job failure and wait without a limit, so a running job or build needs
no confirmation.

Without a core, `tokens remove` and `diagnostics collect` ask by name before the
core starts. `images cancel` without a build says that there is nothing to do
and succeeds.

`--revision` names the configuration that the caller read, so that a change in
between is a `conflict`. `config apply` requires it, and `config create` is the
way to write a first file. For the other commands it is an option.

Use `crewshed config create host.toml` for the first configuration. To
replace it, read the revision with `crewshed config show --json` and pass
it to `crewshed config apply host.toml --revision <revision>`. Both commands
accept `-` for standard input. If you edit the host file directly, run
`crewshed config reload` to put it into use. A failed validation leaves
the working pools in place.

Use `--preview` with a running core to see which slots and jobs you would
lose. The core checks the loss again before saving. A stop during
[application](./protocol-v3.md#configuration) keeps the saved file.
Releasing a repository leaves its stored token intact. A competing create
or stale revision exits with code 8. Avoid concurrent external saves during
the final file replacement.

## Updates

`update check` and `update install` are the client's work, and only the
replacement is the core's. `update install` previews and asks, installs, and
then [replaces the core](./core-service.md#replacing-the-core). If the core then
refuses, the result says that the update is installed and that the older core
still runs, with the reason and `core start` as the next step. The exit code is
that of the refusal.

## Secrets

`tokens list` asks a running core for the repositories and organizations
in the [current configuration file](./protocol-v3.md#tokens). It says on
standard error that it cannot list other stored tokens. You can set or remove
a token by name even when the file is missing or invalid.

Run `crewshed tokens verify` to check each target in that file once. To
check a stored token independently of the file, use
`crewshed tokens verify --repository owner/name` or
`crewshed tokens verify --organization login`. These commands need a running
core. Without one they exit with code 3.

The [verification result](./protocol-v3.md#tokens) reports what the core
could read and how to resolve each failure. The core never requests
registration credentials. A readable runner list leaves registration
write access unverified. The optional workflow check cannot establish an
Actions grant because public runs can be readable without one.

The command prints all rows on standard output, even on failure. The
runner checks determine the exit code as shown in the table.

| Result                                                                    | Exit code |
| ------------------------------------------------------------------------- | --------- |
| A required credential is missing or unreadable, or GitHub rejected access | 12        |
| Otherwise, at least one required check is inconclusive                    | 11        |
| All runner lists were readable                                            | 0         |

For exits 11 and 12, standard error says whether a required check failed or
was inconclusive. With `--json`, exit 11 reports `github_unreachable`.
For exit 12, the first credential failure determines the error code.
Missing and unreadable tokens keep their reason codes. Both HTTP 401 and
a denial with HTTP 403 map to `token_rejected`. To distinguish them, read
the target's `runners.reason` on standard output. It gives `token_rejected`
for 401 and `access_denied` for 403 unless GitHub reports a rate limit.

An empty result displays an explicit empty selection. A file without
pools fails configuration validation before any GitHub call.

A token reaches the command line by these rules only:

- `tokens set` reads the token from standard input.
- When standard input and standard error are both a terminal, it prompts and
  turns the echo off. When only standard input is one, it refuses with exit
  code 2.
- There is no option, argument or environment variable for the token.
- A usage error never repeats an argument's value.

## Exit codes

Each error category has one exit code. A lost answer (16) has another category
than a refusal.

| Exit | Category                | Meaning                                                                                                               |
| ---- | ----------------------- | --------------------------------------------------------------------------------------------------------------------- |
| 0    |                         | Done                                                                                                                  |
| 1    | `internal`              | A defect                                                                                                              |
| 2    | `usage`                 | The command line is wrong                                                                                             |
| 3    | `core_not_running`      | No core runs, also for `core status`                                                                                  |
| 4    | `core_blocked`          | The system or a sandbox blocked access to the core, or a sandbox kept a core from starting                            |
| 5    | `confirmation_required` | A confirmation is missing or was declined; nothing changed, except that `update install` can have installed the files |
| 6    | `refused`               | The state does not allow it, such as while Marshal or another user's core runs                                        |
| 7    | `busy`                  | Another change is under way                                                                                           |
| 8    | `conflict`              | Something changed since the caller looked                                                                             |
| 9    | `invalid_input`         | A value or the configuration breaks a rule                                                                            |
| 10   | `not_found`             | The named thing does not exist                                                                                        |
| 11   | `unavailable`           | Docker, Tart, GitHub or the core does not answer                                                                      |
| 12   | `credential`            | A token is missing, refused or unreadable, also when a core does not start because the token store cannot be used     |
| 13   | `failed`                | The work ran and failed, also for a failed host check                                                                 |
| 14   | `cancelled`             | The operation was cancelled                                                                                           |
| 15   | `unsupported`           | The core's version lacks it                                                                                           |
| 16   | `outcome_unknown`       | The answer was lost, and the change may have happened                                                                 |
| 130  |                         | Interrupted                                                                                                           |

What a client can learn from an error, `retry` included, is under
[Errors](./protocol-v3.md#errors).
