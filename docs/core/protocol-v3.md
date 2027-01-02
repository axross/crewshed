---
type: Specification
title: "Protocol version 3"
description: "Which methods, errors, limits and version rules will protocol version 3 have?"
---

# Protocol version 3

**This page describes a design of which only a part is built.** These
issues of
[Epic #376](https://github.com/axross/crewshed/issues/376) build it:
[#361](https://github.com/axross/crewshed/issues/361) (the foundation, runners
and tokens), [#362](https://github.com/axross/crewshed/issues/362)
(configuration), [#363](https://github.com/axross/crewshed/issues/363) (images
and host checks), [#364](https://github.com/axross/crewshed/issues/364) (logs,
diagnostics and GitHub status),
[#365](https://github.com/axross/crewshed/issues/365) (login and replacement),
[#367](https://github.com/axross/crewshed/issues/367) (updates) and
[#370](https://github.com/axross/crewshed/issues/370) (the GUI). Today the app's
agent serves [protocol version 2](./agent-protocol.md#protocol-version-2), with
its [configuration methods](./config-protocol.md#editing-the-configuration). The
app keeps version 2 until [#272](https://github.com/axross/crewshed/issues/272).

The [core service](./core-service.md) serves version 3 to the
[command line](./command-line.md) and the GUI.

Two parts of the design exist. The client library,
[`cli/client/`](../../cli/client), holds message types with their JSON Schema for:

- the methods `core.hello`, `core.ping`, `core.status`, `core.describe`,
  `core.stop`, `state.get`, `state.wait`, `events.subscribe`,
  `events.unsubscribe`, `operations.list`, `operations.get`, `operations.wait`,
  `operations.cancel`, `runners.start`, `runners.stop`, `runners.restart`,
  `config.read`, `config.check`, `config.edit`, `config.apply`, `config.reload`,
  `tokens.list`, `tokens.set`, `tokens.remove`, `tokens.verify`, `settings.get`,
  `settings.set`, `logs.list`, `logs.read`, `diagnostics.list`,
  `diagnostics.collect`, `images.list` and `host.check`;
- the `state` and `logs` topics and their `events.update` messages.

It also holds the types of `events.ended` and `core.ending`, which have no
schema, a connection to a core, and what
[finds and starts one](./core-service.md#starting-a-core). The types hold the words and fields
that these need today, so of what this page gives them they lack:

- in the state, and so in its updates: `build`, `leftovers_possible`,
  `keep_awake`, and the `resume` and `return_due` of `runners`;
- in the core status: `leftovers_possible`;
- in the result of an operation: `leftovers_possible`, `images` and
  `handed_over`;
- in a loss: `return` and `images_to_build`; and
- in the data of an error: `cause`.

The [core service](./core-service.md) in `cli/src/service/` serves all the
methods listed above. Its handshake names those methods and both
topics. [`core.describe`](#self-description) returns their schemas.
Every other method is `unsupported`.

`runners.start` supports only the `plain` form. Both stops and
`runners.restart` support all [stop modes](#stop-modes).
[`operations.cancel`](#cancelling) can end a start or a wait for jobs.
The core accepts new connections while `core.stop` waits so another client
can cancel the wait.

[`crewshed`](./command-line.md#what-is-built) is its client. No release holds
either executable.

## Transport

The transport follows these rules:

- The protocol is [JSON-RPC 2.0](https://www.jsonrpc.org/specification), one
  UTF-8 message per line, on today's per-user
  [socket or pipe](./foreground-instance.md#control-channel) with its access
  checks. Only the core's own user reaches it, and no remote client. On Windows
  the client also checks, before it sends a byte, that the server runs as the
  current user.
- Batches are refused. This departs from JSON-RPC 2.0.
- The core never acts on a request without an `id`, which is a string of at most
  200 characters (Unicode scalar values) or an integer that fits 64 bits.
- Parameters are named.
- Answers can arrive in another order than requests.
- Integers are written without a fraction or an exponent.
- Field names use snake case, and times are RFC 3339 strings in UTC, also in the
  fields that this page takes over from version 2, where they are numbers.

## Handshake

The first request is `core.hello`. It names the protocol versions, and the
client's kind, name and version. The answer gives the protocol version, the
core's version, an identifier of this run of the core, and its methods and
topics. Before it, every other request is refused. A version 2 client receives
an error and is disconnected.

`core.hello` accepts any kind of client that has the form of
[`client.kind`](#text-fields), one that the core does not know included. This
version names `command_line`, `gui`, `login_entry` and `core`, a newer core that
attaches or gives way. The core records the client's kind, name and version as
the origin of each operation. This is what the client says of itself, not
proof.

## Methods

The following methods exist, by subject:

| Subject       | Methods                                                                                               | Methods without a command, and why                                                                                                                                                   |
| ------------- | ----------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Core          | `core.hello`, `core.ping`, `core.status`, `core.describe`, `core.stop`, `core.replace`, `core.attach` | `core.hello`, `core.ping`, `core.replace`, `core.attach`: the client library's own; `core.describe`: for clients not built here, since `describe` prints the command line's own copy |
| State, events | `state.get`, `state.wait`, `events.subscribe`, `events.unsubscribe`                                   | `state.wait`, `events.*`: behind `--follow` and waiting commands                                                                                                                     |
| Operations    | `operations.list`, `operations.get`, `operations.wait`, `operations.cancel`                           |                                                                                                                                                                                      |
| Runners       | `runners.start`, `runners.stop`, `runners.restart`                                                    |                                                                                                                                                                                      |
| Images        | `images.list`, `images.build`                                                                         |                                                                                                                                                                                      |
| Configuration | `config.read`, `config.check`, `config.edit`, `config.apply`, `config.reload`                         |                                                                                                                                                                                      |
| Tokens        | `tokens.list`, `tokens.set`, `tokens.remove`, `tokens.verify`                                         |                                                                                                                                                                                      |
| GitHub status | `github.get`                                                                                          |                                                                                                                                                                                      |
| Settings      | `settings.get`, `settings.set`                                                                        |                                                                                                                                                                                      |
| Logs          | `logs.list`, `logs.read`                                                                              |                                                                                                                                                                                      |
| Diagnostics   | `diagnostics.list`, `diagnostics.collect`                                                             |                                                                                                                                                                                      |
| Host checks   | `host.check`                                                                                          |                                                                                                                                                                                      |

### Shared parameters and results

Several methods take the following parameters:

| Parameter            | Value                                             | Taken by                                              |
| -------------------- | ------------------------------------------------- | ----------------------------------------------------- |
| `request_key`        | A string of the caller's own, 1 to 200 characters | Each method that starts an operation                  |
| `mode`               | `now` (default), `after_jobs`, `if_idle`          | `runners.stop`, `runners.restart`, `core.stop`        |
| `wait_limit_seconds` | A positive integer                                | The same three with `after_jobs`, and `core.replace`  |
| `preview`            | A boolean, false by default                       | [Each destructive method](#preview-and-accepted-loss) |
| `accept`             | [The accepted loss](#preview-and-accepted-loss)   | Each destructive method                               |

A method that starts an operation answers `{operation}`, an
[Operation](#operations), and `config.edit`, `config.apply` and `config.reload`
answer it beside other fields. With `preview`, a destructive method answers
`{preview}`, a [loss](#preview-and-accepted-loss), and changes nothing. In the
tables below, "shared" names the parameters of this table that a method takes,
and `?` marks an optional field.

### Core

These methods concern the core itself:

| Method          | Parameters                                                                                         | Result                                                                   |
| --------------- | -------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| `core.hello`    | `versions`, `client` (`kind`, `name`, `version`)                                                   | `version`, `core_version`, `run_id`, `methods`, `topics`                 |
| `core.ping`     | none                                                                                               | `{}`                                                                     |
| `core.status`   | none                                                                                               | The core status                                                          |
| `core.describe` | none                                                                                               | `methods`, `topics`, `errors`; see [Self-description](#self-description) |
| `core.stop`     | shared: `mode`, `wait_limit_seconds`, `preview`, `accept`, `request_key`                           | `{operation}`                                                            |
| `core.replace`  | `version`, `images`, `at_login?`; shared: `wait_limit_seconds`, `preview`, `accept`, `request_key` | `{operation}`; its result is that of `core.stop`                         |
| `core.attach`   | `operation`, `check?`                                                                              | `version`, `accept`, `at_login`, `runners`                               |

The core status holds `state_revision`, `core_version`, `run_id`, the
[`activity`](#state), the [`runners`](#state) summary, `build_running`,
`held_evidence` (a count), `leftovers`, `leftovers_possible` and the running
`operations`. The result of a `core.stop` operation has `failed_jobs`,
`leftovers`, `leftovers_possible` and, when it ended a build, `images`.

[Replacing the core](./core-service.md#replacing-the-core) says what the next
two methods are for.

- `core.replace`: `version` is the version that takes over. `images` lists the
  images that it needs, each a `kind` (`runner_image`, `golden_linux` or
  `golden_macos`) with its image `contract` version, its `golden_version`, or
  both. `at_login` is true for a replacement asked at login.
- `core.attach`: `operation` is the replacement's. The result has the older
  core's own `version`, and the `accept` and `at_login` of the replacement.
  `runners` lists each runner (`pool`, `slot`) that runs, waits to resume or is
  due to return, and with `at_login` true every runner of the configuration in
  use. The newer core calls it again with `check`, which is `{"passed": true}`
  or `{"passed": false, "reason": …, "lost": …}`. The `reason` is a
  [reason code](#errors), which the failed replacement gives as its `cause`, and
  `lost` is the loss, with only the fields that this page gives it, because
  `core.attach` keeps its form. The older core begins to wait only after it
  passed.

These two methods carry words of a newer version to an older core, so for them
the older core does not refuse two things that it does not know. An image of an
unknown `kind` counts as one that has to be built, which is a loss to accept. An
unknown `reason` is passed on as it is. It refuses every other word that it does
not know. So the older core still does nothing that the request did not accept.

### Runners

Start, stop and restart act on all runners of the host, as today. A choice of
pools can be added later within version 3.

| Method            | Parameters                                                                 | Operation result                                 |
| ----------------- | -------------------------------------------------------------------------- | ------------------------------------------------ |
| `runners.start`   | `form?`: `plain` (default), `at_login`, `if_wanted`; shared: `request_key` | `removed`, `failed_jobs`, `handed_over`          |
| `runners.stop`    | shared: `mode`, `wait_limit_seconds`, `preview`, `accept`, `request_key`   | `failed_jobs`, `leftovers`, `leftovers_possible` |
| `runners.restart` | shared: as `runners.stop`                                                  | `failed_jobs`, `removed`, `leftovers`            |

The [forms of a start](./core-service.md#forms-of-a-start) differ in what they
make wanted. `removed` names what the start removed of what an earlier core
left. `leftovers` names what a stop could not remove. An entry of either has a
`kind` and a `name`, as today's leftovers do. `failed_jobs` lists the runners
(`pool`, `slot`) whose job failed by the operation or by an
[event during it](#events-during-an-operation).

### Images

These methods list and build images:

| Method         | Parameters                                 | Result                                                                 |
| -------------- | ------------------------------------------ | ---------------------------------------------------------------------- |
| `images.list`  | none                                       | `images`: `name`, `kind`, `presence`, `lines`, `warnings`              |
| `images.build` | shared: `preview`, `accept`, `request_key` | `{operation}`; its result has `images`, each a `name` and an `outcome` |

`kind` is `runner_image`, `golden_linux` or `golden_macos`. `presence` is
`present`, `missing`, `unusable` or `unknown`. `lines` and `warnings` are
[today's](./agent-protocol.md#the-snapshot). An `outcome` is `replaced`,
`unchanged` or `unknown`. The progress of a build is left to
[#363](https://github.com/axross/crewshed/issues/363), which also decides
whether build output travels as progress or through the logs.

`images.list` asks the host about each image that the pools of the
configuration in use need. Without a usable configuration it fails with
`no_configuration`, `config_invalid` or `config_unusable`, as a runner start
does. Its `warnings` differ from today's in one respect: a Docker image whose
runner has no known release date also carries `runner_age_unknown`.
[Host queries](#host-queries) says what it shares with `host.check`.

### Configuration

These methods read, check and change the configuration:

| Method          | Parameters                                                                           | Result                                                                      |
| --------------- | ------------------------------------------------------------------------------------ | --------------------------------------------------------------------------- |
| `config.read`   | none                                                                                 | `revision?`, `status`, `settings`, `pools`, `problems`, `problems_omitted`  |
| `config.check`  | none; or `revision` and `edits`; or `file`                                           | `valid`, `problems`, `problems_omitted`, `effects`, `repositories_released` |
| `config.edit`   | `revision`, `edits`; shared: `preview`, `accept`, `request_key`                      | `revision`, `effects`, `repositories_released`, `operation`                 |
| `config.apply`  | `file`, and `revision` or `create: true`; shared: `preview`, `accept`, `request_key` | As `config.edit`                                                            |
| `config.reload` | `revision`; shared: `preview`, `accept`, `request_key`                               | As `config.edit`                                                            |

- `config.read` returns the values, the problems and a revision. `status`,
  `settings`, `pools` and each problem (`path`, `line`, `message`) are
  [as today](./config-protocol.md#editing-the-configuration). Every list of
  problems, also in the state and in an error, has this form. It holds the first
  100, and `problems_omitted` beside it counts the rest. One thing differs from
  today, where the name of an unknown key is repeated: `path` names only the
  table that holds the key, and no field holds the key's text, which can be a
  token pasted by mistake. The same holds for an error about an unknown key in
  `edits`. A routing collision can repeat a label inherited by many pools.
  When the overlapping labels joined with a comma and space exceed 1,024 bytes, the
  message replaces the list with `(left out)`. The problem still counts
  and keeps its position, path and line.
- `config.edit` changes named values, pools and volumes, and addresses a pool by
  its name. `config.apply` replaces the file with a complete one, `file`, the
  TOML text, or creates it when the caller says with `create` that none exists.
  `config.reload` puts a file edited by hand into use. `config.check` checks
  edits or a complete file, or with no parameters the file on disk, and writes
  nothing.
- A write names the revision it started from, and is a `conflict` when the file
  changed.
- The lifecycle settings change through [`settings.set`](#settings).
  `config.edit` refuses them, while a complete or reloaded file can carry them.
  It also refuses `schema_version`, as `fixed_key`.
- The key `start_runners_on_launch` stays valid in the file until
  [#272](https://github.com/axross/crewshed/issues/272), for the current GUI,
  and the core ignores it.
- `effects` and `repositories_released` are
  [today's](./config-protocol.md#editing-the-configuration). The operation is
  already `succeeded` when nothing applies to running runners. Its own result
  has `revision`, `failed_jobs` and `applied`, which is true when the runners
  that run use the written configuration, and also when none runs.

The core compares the requested revision with the file on disk. After the
image check it checks the current loss and the file again. Creation uses
an exclusive write. The core serializes changes, but an external editor
can still save between the final comparison and the rename. An identical
replacement keeps the original file and revision.

A saved change becomes the configuration in use immediately. While the
runtime applies it, `configuration.last_apply` reports `applying`. Its
final outcome is `applied`, `failed` or `abandoned`. A stop abandons the
operation and keeps the file. If a job starts during the save and stopping
it would exceed the accepted loss, the core leaves the job running. Once
the file is saved, the operation fails with `applied` false. Preview
`config.reload` with the saved revision to check what still needs to change.
A rejected reload reports the file problems
and keeps the previous plan and its revision in use. Read the disk revision
with `config.read` before retrying.

For `config.check` and `config.edit`, `edits` takes 1 to 100 operations.
The core resolves names in order against the result of the previous
operation. For example, after renaming a pool, use its new name for
later operations in the batch. The core validates the complete result
before saving anything. An empty or longer batch gets `invalid_parameter`
at `params.edits`. For larger changes, send the complete TOML text in
`file` to `config.check` or `config.apply`.

An absent pool or volume gets `unknown_pool` or `unknown_volume` at
`params.edits[i]`, where `i` is the zero-based operation index.
An edit keeps unrelated comments and follows the
[file's line ending rules](./toml-configuration.md#changing-the-file).
An edit that leaves the bytes unchanged keeps the file and its revision. If the
file is in a form the editor cannot change, use a complete file instead.

Each operation in `edits` has one of these forms:

| `op`            | Other fields                                 |
| --------------- | -------------------------------------------- |
| `set`           | `key`, `value`, and `pool?` for a pool's key |
| `unset`         | `key`, and `pool?`                           |
| `add_pool`      | `values`, the pool's keys                    |
| `remove_pool`   | `pool`                                       |
| `add_volume`    | `pool`, `values` (`suffix`, `mount_path`)    |
| `remove_volume` | `pool`, `suffix`                             |

A `key` is a [TOML key](./toml-configuration.md#schema-version-1) of the host or
of the pool, such as `routing_label`, `budget.cpus` or `runners`.
The [command line](./command-line.md#without-a-running-core) can also check
a file locally. The core and the command line use the same file rules.
The core compares a valid plan with the configuration in use to report pool
effects and released repositories. Checking a file never advances the
revision in use. A revision for an edit preview must match the bytes on disk.

### Tokens

A token is for a repository or an organization. Each method names it with one of
`repository` (`owner/name`) or `organization` (the login), and keys and tokens
follow [the token store](./token-store.md#the-token-store).

| Method          | Parameters                            | Result                                                                         |
| --------------- | ------------------------------------- | ------------------------------------------------------------------------------ |
| `tokens.list`   | none                                  | `tokens`: `repository` or `organization`, `has_token`, `token_error?`, `pools` |
| `tokens.set`    | The name, `token`                     | The name, `state_revision`                                                     |
| `tokens.remove` | The name; shared: `preview`, `accept` | The name, `state_revision`                                                     |
| `tokens.verify` | One optional name                     | `tokens`: one verification per target                                          |

`tokens.list` reads `config.toml` afresh, without applying it. It lists only
the names in that file and reports a missing or invalid file even if the core
still has a configuration in use. Setting and removing a token need only its
name as a target. The core checks what would be lost again when it removes a
token. An empty preview gives no permission to remove a token stored since.

`token_error` is there when a token is stored but the core cannot read it. It
has the `reason` `token_unreadable` and a `next_step`, which says how to repair
it. `has_token` is still true then. The pools that use the token do not run, and
the others do.

With no name, `tokens.verify` reads the same file as `tokens.list` and
checks each distinct target once. With one name it ignores the file,
even if that target no longer has a pool. Only the core reads the
Crewshed credential. It checks targets in sequence and makes no request
for a missing or unreadable token. Like `tokens.list`, it reports a
known stored token as unreadable if repeated reads find no entry.
The test core with a test root
does not contact GitHub.

Each row names a `repository` or `organization`. The table describes the
checks and registration requirements in that row.

| Field                     | Meaning                                                                                                                                                                                        |
| ------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `runners`                 | Required read of the [runner list](https://docs.github.com/en/rest/actions/self-hosted-runners). Repository Administration or organization Self-hosted runners read access is required.        |
| `workflows`               | Only for repositories. After a successful runner check, read the [workflow runs](https://docs.github.com/en/rest/actions/workflow-runs). Public runs can be readable without an Actions grant. |
| `registration_permission` | `Administration: write` for a repository or `Self-hosted runners: write` for an organization.                                                                                                  |
| `registration_write`      | Always `unverified`. The core uses only GET and never requests a registration credential.                                                                                                      |

Each check gives a `state`, a `reason` and a `next_step`. A check reads one
page with `per_page=1`, allowing 10 seconds to connect and 30 seconds in
total per request. It follows no redirects. The accepted permissions
header describes the endpoint and cannot establish a token's grants.
The table lists the possible reasons for each check state.

| State          | Reason                                                                                                                                                                                                       |
| -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `readable`     | `readable` for a successful list response                                                                                                                                                                    |
| `failed`       | `token_missing` or `token_unreadable` in the store, `token_rejected` for HTTP 401 or `access_denied` for HTTP 403 without a rate limit                                                                       |
| `inconclusive` | `rate_limited` for HTTP 429 or a rate-limited 403, `not_found` for a missing or hidden target, `github_unreachable` for a connection failure or timeout, or `invalid_response` for any other unusable answer |
| `not_checked`  | `runner_check_failed` when the core skipped the optional workflow check                                                                                                                                      |

The [command line](./command-line.md#secrets) uses only the required
checks to determine success.

### GitHub status

`github.get` takes no parameters and needs no subscription. It reads each scope
that is due once, within today's
[intervals and request budget](./github-status.md#github-status), answers within
30 seconds, and gives the time of each scope's last check. A scope not read by
then keeps its earlier values and time.

The result has today's `budget`, `repositories`, `organizations` and
`scale_sets`, with no `omitted_*` counts. Each job also has `url`, the address
of its page. The core builds it from the configured repository.

### Settings

These methods read and change the lifecycle settings:

| Method         | Parameters                                                               | Result                                      |
| -------------- | ------------------------------------------------------------------------ | ------------------------------------------- |
| `settings.get` | none                                                                     | `settings`, `login_entry`                   |
| `settings.set` | `key`, `value` (true, false, null to unset); shared: `preview`, `accept` | `settings`, `login_entry`, `state_revision` |

`settings` holds `start_at_login`, `keep_awake`, `stop_on_network_change` and
`resume_after_stop`, each with `on` and `defaulted`. They use the
[agent's defaults](./agent-lifecycle.md#the-agents-signals).
The [development core](./core-service.md) does not yet resume runners
automatically after sleep or prevent sleep on Windows.
[What starts the core and the runners](./core-service.md#what-starts-the-core-and-the-runners)
says what `start_at_login` will do. Until
[#365](https://github.com/axross/crewshed/issues/365) connects the core to
the operating system, `login_entry.state` is `unverified`. The core saves
the preference without checking or changing login registration. The planned
states can include an `error` and a `next_step` where applicable:

- `registered`
- `not_registered`
- `turned_off`
- `requires_approval`
- `failed`

`settings.get` reports the configuration in use, with defaults if there is
none. `settings.set` requires a valid configuration and an explicit `value`.
It compares the file with the revision the core last adopted or saved.
A change on disk causes a `conflict` (`config_changed`), even for a preview.
Read-only requests and starts that fail before adopting a plan leave that
comparison unchanged.
The [same final check](#configuration) applies to these writes.
A successful save publishes the settings and login entry at the returned
state revision. It leaves the last configuration application result intact.

The core includes both fields in every state snapshot. Clients reading
snapshots from development builds that predate `settings.get` leave missing
`settings` and `login_entry` fields absent.

### Logs, diagnostics and host checks

These methods read logs, handle diagnostics and check the host:

| Method                | Parameters                                 | Result                                                                   |
| --------------------- | ------------------------------------------ | ------------------------------------------------------------------------ |
| `logs.list`           | none                                       | `logs`, an array of core file names, newest first                        |
| `logs.read`           | `log?`, a name from `logs.list`            | `log`, the selected name, and `lines`, the masked text with line breaks  |
| `diagnostics.list`    | none                                       | `pools`, an array with one entry per pool and export folder              |
| `diagnostics.collect` | shared: `preview`, `accept`, `request_key` | `{operation}` with collection progress and per-pool results              |
| `host.check`          | none                                       | `passed`, `checks`: `check`, `name?`, `outcome`, `message`, `next_step?` |

`logs.read` defaults to the active file. The offline reader uses the newest
file by name. When no eligible log exists and the caller omits the name, both
return `log: null` and an empty string for `lines`. If only other logs are
eligible, the core returns `operation_failed` for an unnamed read. The caller
can still request a listed file by name. The reader preserves line feeds
and replaces other control characters and bidirectional text controls
with the Unicode replacement character.

Both readers accept only regular core files in the log folder.
They exclude links and Windows reparse points. On Unix the current user
must own the folder (mode `0700`) and file (mode `0600`).
A malformed name gives `invalid_parameter`. A valid name outside the list
gives `unknown_log`. A read failure, including invalid UTF-8, gives
`operation_failed` (category `failed`, retry `after_change`) without any
partial text. If the full reply exceeds 16 MiB, `answer_too_large`
directs the operator to `crewshed logs path`.

`diagnostics.list` includes each destination in the configuration the core
uses. It also includes the destination recorded for each retained container
or VM after its job ends, even if the pool changed or left the configuration.
Each entry has these fields.

| Field       | Value                                                                |
| ----------- | -------------------------------------------------------------------- |
| `pool`      | Pool name                                                            |
| `directory` | Export folder, or `null` for evidence left to manual recovery        |
| `retained`  | Container or VM names, including any in finalisation                 |
| `bundles`   | Bundle count for this pool in this folder, including partial bundles |
| `remaining` | How many more bundles fit under the limit of ten, zero when full     |

Each retained name must contain 1–200 Unicode scalar values. If any name
falls outside that range, the core rejects the entire listing with
`operation_failed`.

Both counts are `null` for manual recovery or if the core cannot count
the bundles. The core skips folders that fail the
[private sink checks](./diagnostics.md#diagnostics).
It also skips a count if masking token-like text or replacing control
characters changes the pool name or path. The count worker receives
neither value in that case.

The counts share an eight-second deadline. A second list request during a
count gets `busy`. Listing reserves no space and returns no bundle names or
contents.

`diagnostics.collect` previews only unclaimed evidence from ended jobs with
[recorded settings](./diagnostics.md#diagnostics). The core refuses the
request with `operation_failed` if it cannot identify a target safely.
For example, accepting a masked name could select the wrong container.

The preview lists those targets in `evidence`. Each pool that needs a new
bundle gets one `export_room` entry with its `pool` and a required `room` value.
The core checks each recorded folder separately, including old folders.
Different spellings of the same folder share the limit of ten bundles
per pool, including partial bundles. Even when the core cannot identify
a folder, its count can still prove a shortage for that spelling alone.
The first matching row determines the pool's `room` value.

| `room`  | Meaning                                                           |
| ------- | ----------------------------------------------------------------- |
| `false` | At least one folder lacks room for all the exports it needs.      |
| `null`  | No known shortage, but a count or folder identity is unavailable. |
| `true`  | All required exports fit.                                         |

The core checks the loss again before claiming any target. With
`accept.loss`, new evidence or a missing room entry for a pool that needs
an export requires fresh confirmation. So does a change to a worse row
higher in the table. An improvement alone needs no new confirmation.
Repeated entries for a pool give `invalid_parameter`.

While a count is pending, only a request with the same key, `preview` and
`accept` can share it. Other collection requests get `busy`. After acceptance,
[the usual key rules](#operations) apply.

Counts reserve no space. After acceptance, all targets share one 24-second
deadline. The core attempts removal even after an export fails. A failed
removal leaves the target for retry. Once the sink admits a bundle, retrying
removal needs no new bundle.

The running operation reports the target count in `progress.message`.
The finished operation keeps `result.pools` even on failure.
`result.stop_failed` is true if the batch stop failed. It does not identify
which targets failed to stop. If no target needed a stop, the flag is false.

Each entry names the `pool`. The following fields count completed work and describe each target.

| Field      | Meaning                                                                   |
| ---------- | ------------------------------------------------------------------------- |
| `written`  | New bundles with export outcome `complete` or `gap` only                  |
| `removed`  | Targets removed                                                           |
| `outcomes` | One entry per target with its `name`, `export` outcome and `removed` flag |

A partial bundle left by a failed export uses room but adds nothing to
`written`. After admission, a removal retry reports `already_exported` and
adds nothing either.
An export succeeds with `complete` or `already_exported`. A failed stop or
removal fails the operation. Each export outcome below also fails it.

| Other `export` value | Meaning                                                            |
| -------------------- | ------------------------------------------------------------------ |
| `gap`                | The bundle lacks its final observation.                            |
| `sink_full`          | The folder had no room when the export ran.                        |
| `failed`             | The export failed or the sink refused it.                          |
| `skipped`            | The export deadline passed before the export began.                |
| `manual_recovery`    | The target has no recorded settings. The core leaves it untouched. |

A failed collection reports category `failed` and reason `operation_failed`
with retry guidance `after_change`. An empty collection succeeds.

A `check` is `docker`, `tart`, `softnet`, `permissions` or `image`, whose `name`
is that of the image, and an `outcome` is `passed`, `warning` or `failed`.
`passed` is false when a check failed, and each warned or failed check has a
`next_step`. Without a usable configuration the core still checks the tools, and
one failed `image` check has no `name`.

#### Host queries

`images.list` and `host.check` ask the programs of the host on each request, and
share these rules:

- The core answers within 15 seconds even when no program and no token store
  answers, and answers other requests, such as a state read, meanwhile.
- Four requests run at once across all connections, and a further one gets
  `busy`. When a client disconnects, the core ends its request and the programs
  that it started.
- Both work in every state of the core and change no runner, image or file. Once
  a stop of the core has stopped the runners, both get `core_stopping`.
- In each message, name, line and version, a token that the core holds is
  masked, and control characters and bidirectional text controls are replaced
  with the Unicode replacement character.
- A request reads the tokens to mask within 3 seconds in all. When the token
  store fails to read one of them in that time, the request judges the host the
  same, but each text that a program printed gives way to
  `<output left out: a token could not be read for masking>`. What the core has
  read into a form of its own, such as Tart's version number or a VM name, still
  shows, as does an image label of at most 32 characters, which is too short to
  hold a GitHub token.
- A read that the store has not answered outlasts its request. While four such
  reads wait, a further request reads no token and leaves program output out in
  the same way.

## Operations

Starting, stopping and restarting runners, a build, applying a configuration,
collecting diagnostics, and stopping or replacing the core each return an
operation. It goes on when the requester disconnects.

| Field                        | Holds                                                                                                           |
| ---------------------------- | --------------------------------------------------------------------------------------------------------------- |
| `id`                         | A string that identifies the operation and names this run of the core                                           |
| `method`, `origin`           | What was asked, and by whom: `kind`, `name`, `version`                                                          |
| `started_at`, `finished_at?` | Times                                                                                                           |
| `state`                      | `running`, `succeeded`, `failed` or `cancelled`                                                                 |
| `mode?`                      | The `mode` of a stop or a restart                                                                               |
| `deadline?`                  | The time when a limit ends the wait of a stop, a restart or a replacement                                       |
| `progress?`                  | `message`, plain text that says how far it is; a method can add fields                                          |
| `result?`                    | What the operation did, also on a failed or cancelled one that did something, such as `failed_jobs` or `images` |
| `error?`                     | [Error data](#errors), on a failed one                                                                          |
| `cancelled_by?`              | The request that ended it: `method`, `origin`                                                                   |
| `state_revision?`            | On a finished one, the revision with its effect                                                                 |

| Method              | Parameters                               | Result                              |
| ------------------- | ---------------------------------------- | ----------------------------------- |
| `operations.list`   | none                                     | `operations`                        |
| `operations.get`    | `operation`, an id                       | `{operation}`                       |
| `operations.wait`   | `operation`                              | `{operation}`, once it has finished |
| `operations.cancel` | `operation`; shared: `preview`, `accept` | `{operation}`, once it has finished |

- Operations live as long as this run of the core, which keeps the last 100
  finished ones. An id names its run, so an id of an earlier run is reported as
  such.
- A caller can give a key of its own, `request_key`. The same key with the same
  parameters returns the first operation. With other parameters it is a
  `conflict`, but `preview` and `accept` are not compared. The core keeps the
  last 10,000 keys of its run, also after it has forgotten the operation, and a
  repeat is then `not_found`. An older key is forgotten, and a request with it
  counts as a new one. Every key ends with the run.
- Every answer to a changing method names the state revision that includes its
  effect, as `state_revision`. For an operation, the finished operation names
  it.
- Before a core ends, it answers every waiting `operations.wait` with the
  operation that it named, now finished, also when that is the stop or the
  replacement itself. It then sends the [ending notice](#events-and-notices). So
  failed jobs and leftovers reach the client. The client waits for the ending
  notice and for that core to release its lock. A free lock proves the release.
  So does a `core.hello` answer with a different `run_id`, since a new core takes
  the lock before it answers. If the answer to the stop was lost, the client
  still succeeds with the notice and proof of release, and says that the
  details are missing.
- A replacement has succeeded when the newer core answers, which the client sees
  from its version. If the older core ended and no newer one answers, that is
  `unavailable`, with the reason `newer_core_missing`. A replacement that fails
  is an operation of the older core, which still answers.

### Cancelling

`operations.cancel` ends:

- a waiting stop, restart or core stop, with the core and the runners going on;
- a replacement, with the runners as they are wanted, so that a stop accepted
  meanwhile still applies;
- a start, with the runners stopped; and
- a build.

A build commits each image on its own, as today. So a cancel leaves every image
that is not yet committed as it was, the result names each image that was
replaced or whose state is not known, and a cancel after the last commit ends as
`succeeded`. The same holds for a core stop that ends a build. Immediate stops,
applying a configuration and collecting diagnostics take seconds to a few
minutes and refuse it, and so does a finished operation.

## Stop modes

`runners.stop`, `runners.restart` and `core.stop` take a `mode`.

| `mode`       | Effect                                                                                      |
| ------------ | ------------------------------------------------------------------------------------------- |
| `now`        | The default. Running jobs fail                                                              |
| `after_jobs` | Takes no new job and waits, with an optional time limit after which the remaining jobs fail |
| `if_idle`    | Refused when a job runs                                                                     |

A stop that waits for jobs has no time limit unless the caller gives one. A
runner whose job state is not known counts as busy. For `core.stop`, `now`
cancels a build, `after_jobs` waits for it, and `if_idle` is refused while it
runs. `runners.stop` leaves a build alone.

## Overlapping requests

The core does one thing at a time, besides running runners or not. The columns
below name what it can be doing, except applying a configuration and collecting
diagnostics, which a bullet after the table covers. "Waiting" means that a stop,
a restart or a core stop waits for jobs, or a core stop for a build. "Stopping"
and "Starting" also cover the two halves of a restart, and "Starting" covers the
wait to start again after a runtime failure. The table says what a method does
in each, and its `runners.start` is the plain form. A stop during a replacement
makes runners not wanted and changes how the older core ends them, but the state
stays "Being replaced".

| Method                                         | Stopped                                               | Starting                      | Running          | Waiting                  | Stopping                                                      | Building                                           | Being replaced                             |
| ---------------------------------------------- | ----------------------------------------------------- | ----------------------------- | ---------------- | ------------------------ | ------------------------------------------------------------- | -------------------------------------------------- | ------------------------------------------ |
| `runners.start`                                | Starts                                                | `busy`                        | No change        | `busy`                   | `busy`                                                        | `busy`                                             | `busy`                                     |
| `runners.stop`                                 | Ends a wait to resume or a due return; else no change | Ends the start                | Stops            | Replaces the waiting one | Ends a restart, a due return or a noted start; else no change | Ends a due return or a noted start; else no change | Stops the runners; the replacement goes on |
| `runners.restart`                              | Starts                                                | `busy`                        | Restarts         | `busy`                   | `busy`                                                        | `busy`                                             | `busy`                                     |
| `images.build`                                 | Builds                                                | `busy`                        | `refused`        | `refused`                | `busy`                                                        | `busy`                                             | `busy`                                     |
| `config.edit`, `config.apply`, `config.reload` | Writes                                                | `busy`                        | Applies          | `busy`                   | `busy`                                                        | `busy`                                             | `busy`                                     |
| `core.stop`                                    | Ends                                                  | Ends the start, then the core | Stops, then ends | Replaces the waiting one | Ends after the stop                                           | By its mode                                        | Ends                                       |
| `core.replace`                                 | Ends                                                  | `busy`                        | Waits, then ends | `busy`                   | `busy`                                                        | Waits, then ends                                   | `refused`                                  |
| `diagnostics.collect`                          | Runs                                                  | `busy`                        | Runs             | `busy`                   | `busy`                                                        | `busy`                                             | `busy`                                     |

- Stopped with a wait to resume, or with a return that is due, counts as
  stopped.
- A replaced waiting operation, and a restart that a stop ends, finish as
  `cancelled` and name the request that ended them.
- `runners.stop` is `refused` while a `core.stop` waits, so a core stop is never
  lost.
- While a configuration applies to running runners, or diagnostics are
  collected, a stop of the runners or the core is accepted: the apply is
  abandoned and keeps the written file, its operation ends as `cancelled` with
  `applied` false, and the collection finishes first, within the 24 seconds of
  [today's rules](./diagnostics.md#diagnostics), after which a container or
  virtual machine that was not removed stays held. Every other change,
  `settings.set` included, is `busy`, except a change of a token and the two
  noted forms of a start.
- Apart from that, `settings.set` is answered in every state. The token methods
  are always answered, and so are reading, `config.check`, `host.check` and
  `operations.cancel`.

The two noted forms of a start, `at_login` and `if_wanted`, are never `busy`.
The core takes note of them and starts the runners when what is under way ends,
if they are [wanted](./core-service.md#when-runners-are-wanted) then. In a
replacement the newer core does so. So nothing is sent again, and a later stop
wins. Only a core stop that is under way refuses them. The operation of a noted
start ends as `cancelled` when a later stop wins. In a replacement it ends as
`succeeded` with `handed_over` true when the older core ends.

## Events during an operation

A sleep or a network change stops the runners at once, as today. An error stop
does the same. The jobs that failed by it are in the result.

| Under way                                | What happens                                                                                                                                       |
| ---------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| A start, or the second half of a restart | Fails with the event as its reason, also while it waits for Docker. After a sleep or a network change the runners return only by a resume          |
| A waiting `runners.stop`                 | Succeeds, since the runners are stopped                                                                                                            |
| A waiting `runners.restart`              | Fails with the event as its reason. After a sleep or a network change the runners return only by a resume, and after an error stop only by a start |
| A waiting `core.stop` or a replacement   | Goes on to its end                                                                                                                                 |

After a runtime failure nothing is left to wait for, and no runner is registered
again meanwhile. A stop succeeds, a restart goes on to its second half, and a
core stop or a replacement goes on to its end.

## Preview and accepted loss

A request is destructive when it:

- makes a running job fail;
- stops runners that do not return by themselves;
- ends a build, a start that is under way or noted, or a return of the runners
  that is due or waits to resume, without starting them; or
- removes a token or held evidence.

A replacement after which a runner would not start again stops it in this sense.
Two things are not destructive: setting a new token in place of an old one, and
any other replacement of a core whose runners are idle and that holds no
evidence.

These methods can be destructive: `core.stop`, `core.replace`, `runners.stop`,
`runners.restart`, `config.edit`, `config.apply`, `config.reload`,
`images.build`, `settings.set`, `operations.cancel`, `tokens.remove` and
`diagnostics.collect`. `images.build` and `settings.set` can end only a wait to
resume. With `preview`, each method of the list changes nothing and returns what
would be lost. A preview of a request that the core would refuse for another
reason, such as `busy`, `refused` or `conflict`, gets that same answer. The loss
has these fields:

| Field of the loss | Holds                                                                                                              |
| ----------------- | ------------------------------------------------------------------------------------------------------------------ |
| `runners`         | Runners that would stop and not return, each `pool` and `slot`                                                     |
| `running_jobs`    | Runners whose job would fail                                                                                       |
| `unknown_jobs`    | Runners that the request would end and whose job state is not known; none for a request that waits without a limit |
| `build`, `start`  | True when a build, or a start, would end                                                                           |
| `return`          | `due` or `resume`, when a return of the runners would end                                                          |
| `tokens`          | Each `repository` or `organization` whose token would go                                                           |
| `evidence`        | Held evidence, each `pool` and `name`                                                                              |
| `images_to_build` | For `core.replace`, each image's `kind` and `name`                                                                 |
| `export_room`     | For `diagnostics.collect`, each `pool` and whether its export folder has room                                      |

Each request says what loss it accepts, in `accept`:

| `accept`                 | Accepts                                                                                |
| ------------------------ | -------------------------------------------------------------------------------------- |
| `"none"`, the default    | Nothing                                                                                |
| `{"loss": …}`            | The numbers and names that a preview returned                                          |
| `{"max_failed_jobs": 2}` | Any loss with at most that number of failed jobs; each of `unknown_jobs` counts as one |
| `"any"`                  | Any loss                                                                               |

When a request would lose more, the core refuses it as `confirmation_required`,
changes nothing and returns the preview. So the check and the change are one
step, for every client.

A time limit makes a waiting mode destructive: the jobs that still run at the
limit fail, and for a core stop or a replacement a build that still runs ends.
The request has to accept that loss. A replacement that accepts no loss waits
without a limit.

### Losses without a preview

Job containers, and on a Mac job virtual machines, can outlive a crashed core.
The next start of runners removes them, as today, with a job that still runs in
one, and with the evidence in a virtual machine, which is not exported. This
loss has no preview, because a recovery cannot ask. The only other loss without
one is the removal of the
[last installed copy](./core-service.md#installed-files).

The start names what it removed, in its result and in the [state](#state). Until
a start has run after a crash, the status and every stop of the runners or the
core say that some may remain (`leftovers_possible`), with or without a core.
Without a core, the client's own result of a stop has the field, and so does the
data of the error `core_not_running`.

## State

`state.get` returns the state. `state.wait` takes `state_revision` and returns
the state once it has reached that revision.

| Method               | Parameters                                                               | Result         |
| -------------------- | ------------------------------------------------------------------------ | -------------- |
| `state.get`          | none                                                                     | The state      |
| `state.wait`         | `state_revision`                                                         | The state      |
| `events.subscribe`   | `topic`: `state`, `github`, `logs`; `log?` for `logs`, as in `logs.read` | `subscription` |
| `events.unsubscribe` | `subscription`                                                           | `{}`           |

| Field                             | Holds                                                                                                                                                                                                 |
| --------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `state_revision`, `run_id`        | The revision, and the run of the core it belongs to                                                                                                                                                   |
| `core_version`                    | The core's version                                                                                                                                                                                    |
| `activity`                        | `word`: `none`, `starting`, `waiting`, `stopping`, `building`, `being_replaced`, `applying` or `collecting`; `since`; `operation?`                                                                    |
| `runners`                         | `running` and `wanted` (booleans), `up` and `slots` (numbers of runners), `reason?` (`code`, `message`), `resume?` (`state`, `cause`), `return_due?`, `restart_due?`                                  |
| `configuration`                   | `path`, `status`, `in_use?`, `migration?`, `last_apply?`, [as today](./agent-protocol.md#the-snapshot); `revision?`; `problems` and `problems_omitted`, as [`config.read`](#configuration) gives them |
| `repositories`, `organizations`   | Each `repository` or `organization`, `has_token`, `token_error?` and its `pools`, as [`tokens.list`](#tokens)                                                                                         |
| `pools`                           | [Today's pool fields](./agent-protocol.md#the-snapshot), from `name` and target to `runners`, `labels`, `diagnostics` and `on_demand`                                                                 |
| `images`                          | As `images.list`, of the [latest check](#images-in-the-state)                                                                                                                                         |
| `build?`                          | [Today's](./agent-protocol.md#the-snapshot) latest build, with `golden_vms` on a Mac                                                                                                                  |
| `leftovers`, `leftovers_possible` | What a stop could not remove, and whether a crash may have left more                                                                                                                                  |
| `removed?`                        | What the last start removed, also one that the core made by itself: `at` and `items`, as `removed` of `runners.start`                                                                                 |
| `settings`, `login_entry`         | As `settings.get`                                                                                                                                                                                     |
| `keep_awake`                      | `state`: `held`, `released`, `warning` or `off`; `message?`, the text of a warning                                                                                                                    |
| `operations`                      | The operations that run                                                                                                                                                                               |

No field holds a token or a JIT configuration.

### Images in the state

`images` holds what the latest check found. The following rules decide which
check is the latest:

- `images.list`, `host.check` and a runner start each check the images. A
  runner start's own check serves, and asks the host nothing more.
- The latest check is the one that began last, even when an earlier one ends
  after it.
- `images` is empty before the first check, and a change of the configuration in
  use empties it. A check that began before that configuration came into use
  does not enter it.

### Why runners are stopped

The `reason` of `runners` says why they are stopped, with
[today's codes](./resident-agent.md#agent-state) and `return_not_started`, for a
return that did not come. `resume` has the `state` `waiting`, or `no_gateway`
when the network cannot be recognized and none waits, and the `cause` `slept` or
`network_changed`. `return_due` is the time when a return after a crash ends,
and `restart_due` the time of the next start after a runtime failure.

## Events and notices

The core sends these as JSON-RPC notifications.

| Notification    | Parameters                                                                                                                                                                                            |
| --------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `events.update` | `subscription`, `topic`; for `state`, `state_revision` and either `snapshot`, or `previous_state_revision`, `changed` and `removed`; for `github`, `github`; for `logs`, `log`, `lines` and `replace` |
| `events.ended`  | `subscription`, `reason`, such as `too_large`                                                                                                                                                         |
| `core.ending`   | `reason`, such as `stopped` or `replaced`                                                                                                                                                             |

- A subscription to `state` begins with a full `snapshot`. Each update names its
  revision (`state_revision`) and the one before it (`previous_state_revision`),
  and carries in `changed` whole entries that changed, such as one pool with its
  runners, or their removal in `removed`. Sending the whole state with every
  change would send megabytes for one runner on a large host.
- `changed` has the fields of the [state](#state). In `pools`, `images`,
  `operations`, `repositories` and `organizations` it carries only the entries
  that changed, and every other field whole. `removed` has the same five fields,
  each a list of keys. The key of an entry is the `id` of an operation, the
  `repository` or `organization` of those two, and the `name` of a pool or
  image.
- Changes within 250 ms are joined. A client that falls behind gets a new full
  snapshot, never a gap. Revisions belong to one run of the core.
- A `github` update carries the whole `github.get` value, in `github`.
- Only `logs` takes a non-null `log` selector. The first update carries the
  [full log](#logs-diagnostics-and-host-checks) with `replace: true`.
  Append the masked `lines` when `replace` is false. A new file starts a
  fresh display with `replace: true`. An unnamed subscription waits for
  the first file and drains retained files in order on rotation.
- A missing or removed named file ends that subscription with `unknown_log`.
  A read failure ends it with `operation_failed`. When the encoded update,
  including its newline, exceeds 16 MiB, the subscription ends with
  `too_large` and sends no partial update.

Before the core ends, every connection that has said `core.hello` gets
`core.ending`. One that has not, such as one that connects while the core ends,
gets the error `core_stopping` with `id` null instead, and is closed. A
connection that ends without either says nothing about the core. The client connects again, and
only when no core answers was the core lost. A newer core that waits to replace
an older one does the same and attaches again.

`core.ending` is the last message of its connection, and so is every error with
`id` null, except `-32700` and `-32600` after `core.hello`, which refuse one line
and leave the connection open. A client closes its end as soon as it has read a
last message. The core closes the connection when the client has done so, and at
the latest 10 seconds after it began to write the message. Until then the
connection counts toward the 32, and on Windows it can count longer, as under
[Limits](#limits). A core that ends waits at most 2 seconds for its connections,
so a client that keeps its end open after `core.ending` delays the end of the
core by that time.

## Liveness

The following rules find a dead connection:

- A client sends `core.ping` at least every 30 seconds.
- The core closes a connection that is silent for 90 seconds, which also ends
  its subscriptions.
- A client that gets no answer to a ping within 10 seconds treats the connection
  as dead.

This replaces version 2's renewal of GitHub status, which guards one topic,
while every connection needs the same protection. Collection still stops when
nobody is subscribed.

## Limits

Each limit below has a value and a consequence:

| Limit                                                           | Value                                           | When it is passed                                                             |
| --------------------------------------------------------------- | ----------------------------------------------- | ----------------------------------------------------------------------------- |
| Connections                                                     | 32                                              | The next one gets an error and is closed                                      |
| Subscriptions                                                   | 16 for each connection                          | The next one is refused                                                       |
| Requests that wait, `state.wait` and `operations.wait` together | 100 for each connection                         | The next one is refused                                                       |
| Requests waiting for the token store                            | 32 across all connections                       | The next one gets `busy` with `retry` set to `later`                          |
| Requests sharing one diagnostic collection count                | 32 across all connections                       | The next one gets `busy` with `retry` set to `later`                          |
| Configuration reads and checks, log lists and reads             | 4 concurrent requests shared by all connections | A log request gets `busy` immediately. A configuration request waits          |
| Configuration reads and checks waiting                          | 32 across all connections                       | The next one gets `busy` with `retry` set to `later`                          |
| `images.list` and `host.check`                                  | 4 concurrent requests shared by all connections | The next one gets `busy` with `retry` set to `later`                          |
| From connecting to `core.hello`                                 | 5 seconds                                       | The connection gets an error and is closed                                    |
| Writing one message                                             | 10 seconds                                      | The connection is closed, with an error where it still takes one              |
| Silence from a client                                           | 90 seconds                                      | The connection is closed, and its subscriptions end                           |
| A message to the core                                           | 4 MiB                                           | The connection gets an error and is closed                                    |
| A message from the core: answer                                 | 16 MiB                                          | The answer is an error that says it does not fit                              |
| A message from the core: event                                  | 16 MiB                                          | The subscription ends with a notice that says so                              |
| An `id` that is a string                                        | As under [Text fields](#text-fields)            | The message is refused as an invalid request, with `id` null and `place` `id` |
| A `request_key`                                                 | As under [Text fields](#text-fields)            | The request is refused as `invalid_parameter`                                 |
| Request keys kept                                               | 10,000                                          | The oldest is forgotten, and a request with it counts as a new one            |
| Finished operations kept                                        | 100                                             | The oldest is forgotten, and its id is `not_found`                            |
| Problems of a configuration in one list                         | 100                                             | `problems_omitted` counts the rest                                            |

Log subscriptions use the same four inspection slots. If all are busy,
the subscription checks again on its next poll.

The core runs one token request at a time. The 32 places are shared by
`tokens.list`, `tokens.set`, `tokens.remove` and `tokens.verify`, including previews. The
request in progress takes none of those places.

An error that answers no request has `id` null.

The core writes the error of too many connections to at most 32 connections at a
time, and closes any further one without it.

4 MiB holds a configuration file of the largest size. Nothing is left out
silently.

On Windows the core cannot take back a message that it has begun to write. A
connection that the core closes while the client has not read such a message
stays counted, among the 32 served or the 32 being refused, until the client has
read it or has closed its end. Everything else of the connection, such as its
subscriptions and its requests that wait, ends when the core closes it.

### Text fields

Each text that a client sends has a limit of its own. The table holds the fields
that the client library's message types hold, for the methods
[listed above](#protocol-version-3). The core answers
a method that it does not serve yet as `unknown_method` before it reads a
parameter, so for those the limits hold where the client library reads the
parameters. A character is a Unicode scalar value, and both ends of a range are
accepted. Each field below has a length and the characters that it takes:

| Field                         | Sent in                                                                                                                 | Length                                                               | Characters                                                                                              |
| ----------------------------- | ----------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- |
| `id`, as a text               | Every request                                                                                                           | 0 to 200                                                             | Any                                                                                                     |
| `client.kind`                 | `core.hello`                                                                                                            | 1 to 32                                                              | `a` to `z`, `0` to `9` and `_`, the first a letter                                                      |
| `client.name`                 | `core.hello`                                                                                                            | 1 to 64                                                              | Printable ASCII, the space included                                                                     |
| `client.version`              | `core.hello`                                                                                                            | 1 to 64                                                              | Printable ASCII without the space                                                                       |
| `request_key`                 | Each method that starts an operation                                                                                    | 1 to 200                                                             | Any                                                                                                     |
| `operation`                   | `operations.get`, `operations.wait`, `operations.cancel`                                                                | 1 to 64                                                              | Any                                                                                                     |
| `subscription`                | `events.unsubscribe`                                                                                                    | 1 to 64                                                              | Any                                                                                                     |
| `log`                         | `logs.read`, `events.subscribe`                                                                                         | 32 to 41                                                             | `crewshed-`, 17 ASCII digits, `-`, 1 to 10 ASCII digits and `.log`                                      |
| `organization`                | `config.check`, `config.edit`, `tokens.set`, `tokens.remove`, `tokens.verify`, `tokens` in `accept.loss`                | 1 to 100                                                             | ASCII letters, digits and hyphens, the first no hyphen                                                  |
| `repository`                  | As `organization`                                                                                                       | 3 to 201: an owner of 1 to 100, `/`, a name of 1 to 100              | The owner as `organization`; the name ASCII letters, digits, `_`, `.` and `-`, and neither `.` nor `..` |
| `token`                       | `tokens.set`                                                                                                            | 1 to 1,280 UTF-16 code units, after white space around it is removed | Any                                                                                                     |
| `pool`                        | `config.check`, `config.edit`, `runners`, `running_jobs`, `unknown_jobs`, `evidence` and `export_room` in `accept.loss` | 1 to 64                                                              | Any                                                                                                     |
| `name`                        | `evidence` in `accept.loss`                                                                                             | 1 to 200                                                             | Any                                                                                                     |
| `file`                        | `config.check`, `config.apply`                                                                                          | 0 to 1,048,576 UTF-8 bytes                                           | Any TOML text                                                                                           |
| `revision`                    | `config.check`, `config.edit`, `config.apply`, `config.reload`                                                          | 1 to 64                                                              | Any                                                                                                     |
| `key`                         | `config.check`, `config.edit`                                                                                           | 1 to 64                                                              | Any                                                                                                     |
| `suffix`                      | `config.check`, `config.edit`                                                                                           | 0 to 1,048,576                                                       | Any                                                                                                     |
| `value`                       | `config.check`, `config.edit`                                                                                           | 0 to 1,048,576                                                       | Any                                                                                                     |
| `value[]`                     | `config.check`, `config.edit`                                                                                           | 0 to 1,048,576                                                       | Any                                                                                                     |
| `values.name`                 | `config.check`, `config.edit`                                                                                           | 1 to 64                                                              | Any                                                                                                     |
| `values.scale_set`            | `config.check`, `config.edit`                                                                                           | 1 to 45                                                              | Any                                                                                                     |
| `values.labels[]`             | `config.check`, `config.edit`                                                                                           | 0 to 1,048,576                                                       | Any                                                                                                     |
| `values.os`                   | `config.check`, `config.edit`                                                                                           | 0 to 1,048,576                                                       | Any                                                                                                     |
| `values.diagnostic_directory` | `config.check`, `config.edit`                                                                                           | 0 to 1,048,576                                                       | Any                                                                                                     |
| `values.runner_group`         | `config.check`, `config.edit`                                                                                           | 0 to 1,048,576                                                       | Any                                                                                                     |
| `values.mount_path`           | `config.check`, `config.edit`                                                                                           | 0 to 1,048,576                                                       | Any                                                                                                     |

For `config.check` and `config.apply`, the file limit counts bytes after JSON decoding. The
schema's character limit also applies. The keys in an `add_pool` or
`add_volume` object's `values` use the limits above, including those for
`organization`, `repository` and `suffix`. A `set` operation applies the same
limits to its `value` for the corresponding key. Each label has its own
limit. Configuration validation checks the contents after the request
passes these limits.

These rules hold for all of them:

- A value within its limit is taken as it was sent. The core does not trim, cut
  or repair it, except that the [token store](./token-store.md#the-token-store)
  removes white space around a token.
- A parameter outside its limit is refused in the category `invalid_input`, and
  `place` names the field, such as `params.client.name` or
  `params.accept.loss.evidence[0].name`. The reason is `invalid_parameter`, and
  for a token `token_invalid`.
- An `id` outside its limit makes the message an invalid request: the category
  `internal`, the reason `invalid_message`, `place` `id`, and an answer with `id`
  null. Such a message closes a connection that has not said `core.hello`, and
  leaves a later one open.
- No refusal repeats any part of the value.
- An unknown parameter or word is refused as `unsupported` before a parameter's
  limit counts.
- A refused parameter leaves the connection open. A client whose `core.hello`
  was refused can send it again within the 5 seconds that the handshake has.
- A text whose words are a fixed set, such as `method`, `mode` or `topic`, needs
  no length where the core refuses any other word. A word that the core accepts
  without knowing it, such as an image's `kind` or a `reason` between two cores,
  is a text field like any other and needs a limit.
- A text field that can be left out can still be `null`.

The parameter schemas of [`core.describe`](#self-description) state each limit
with `minLength`, `maxLength` and `pattern`. JSON Schema counts neither UTF-16
code units nor a trimmed text, so the token's schema gives its limit in words,
and no schema describes the `id`. The schemas of results, topics and errors state
no text limits, so a client that checks answers with them still accepts a core
whose limits were raised.

These rules hold for a text parameter that is added later:

- The pull request that adds it, to a new method or to one that exists, gives it
  a row in the table. The method's schema states the same limit, and the core
  refuses a value past it. Where a parameter takes a list, an object or a value
  of any JSON type, this counts for each text inside it, at any depth. Where JSON
  Schema cannot express a limit, the schema says it in words, and the field is a
  named exception of the test that looks for missing limits, with a test of its
  own.
- Some texts stay in the core after its answer for no other purpose than to
  describe the request or to recognise its repeat. A text that describes, such
  as an origin, has at most 256 characters. Of the parameters that the core
  compares for a request key, it keeps at most 256 characters together, the key
  itself not counted; where they are longer, such as a whole configuration file,
  it keeps a digest of them. What a method has to return or act on later, such
  as the accepted loss of a replacement, is not kept for this purpose, and the
  rule does not cover it.

[Version rules](#version-rules) say which limits can change.

## Errors

Protocol faults use the codes that JSON-RPC reserves, and every other error uses
one code, `-32000`.

| `code`   | When                                                            | Category                         |
| -------- | --------------------------------------------------------------- | -------------------------------- |
| `-32700` | A line that is not JSON                                         | `internal`                       |
| `-32600` | A message that is not a valid JSON-RPC request, or a batch      | `internal`                       |
| `-32601` | An unknown method                                               | `unsupported`                    |
| `-32602` | An unknown parameter or word, or a parameter with a wrong value | `unsupported` or `invalid_input` |
| `-32603` | A fault of the core                                             | `internal`                       |
| `-32000` | Every other error                                               | Any                              |

A request is also invalid when an object in its `params` names a member twice.

Every error carries the same `data`:

```json
{
  "category": "busy",
  "reason": "busy",
  "retry": "later",
  "place": null,
  "next_step": "Wait for the build to finish, or cancel it."
}
```

`category` is one of those with an [exit code](./command-line.md#exit-codes),
which says what each means. `reason` is a stable reason code. `retry` says
whether a retry can help: `no`, `later` or `after_change`. `place` is the place
in the input. A `confirmation_required` error adds `preview`, an invalid
configuration adds `problems` and `problems_omitted`, a refused or failed
replacement adds `cause`, the reason code of what stands in the way, such as
`token_unreadable` or `marshal_running`, and a token store failure adds `store`
(`kind`, `code`).

| `category`              | `retry`        | Reason codes                                                                                                                                                            |
| ----------------------- | -------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `internal`              | `no`           | `invalid_message`, `core_fault`                                                                                                                                         |
| `unsupported`           | `after_change` | `unknown_method`, `unknown_parameter`, `unknown_word`, `no_common_version`                                                                                              |
| `invalid_input`         | `after_change` | `invalid_parameter`, `config_invalid`, `config_unusable`, `no_configuration`, `token_invalid`, `message_too_long`                                                       |
| `confirmation_required` | `after_change` | `loss_not_accepted`, `runners_would_stay_stopped`                                                                                                                       |
| `refused`               | `later`        | `jobs_running`, `build_running`, `stop_waiting`, `core_stopping`, `being_replaced`, `too_many_connections`, `too_slow`, `wait_limit`                                    |
| `refused`               | `after_change` | `handshake_required`, `runners_running`, `marshal_running`, `use_settings`, `fixed_key`, `config_file_form`, `image_unusable`, `host_unsupported`, `subscription_limit` |
| `refused`               | `no`           | `not_older`, `not_cancellable`                                                                                                                                          |
| `busy`                  | `later`        | `busy`                                                                                                                                                                  |
| `conflict`              | `after_change` | `config_changed`, `file_exists`, `request_key_reused`                                                                                                                   |
| `not_found`             | `no`           | `unknown_operation`, `earlier_run`, `unknown_pool`, `unknown_volume`, `unknown_log`                                                                                     |
| `unavailable`           | `later`        | `docker_unreachable`, `tart_unreachable`, `github_unreachable`, `newer_core_missing`                                                                                    |
| `credential`            | `after_change` | `token_missing`, `token_rejected`, `token_unreadable`, `store_failed`                                                                                                   |
| `failed`                | `after_change` | `operation_failed`, `no_pool_started`, `config_unwritable`, and the stop reason of an event, such as `slept`                                                            |
| `failed`                | `no`           | `answer_too_large`                                                                                                                                                      |
| `cancelled`             | `later`        | `cancelled`                                                                                                                                                             |
| `usage`                 | `after_change` | `invalid_arguments`, `not_a_terminal`                                                                                                                                   |
| `core_not_running`      | `after_change` | `no_core`                                                                                                                                                               |
| `core_blocked`          | `after_change` | `access_denied`, `sandboxed`                                                                                                                                            |
| `outcome_unknown`       | `after_change` | `answer_lost`                                                                                                                                                           |

A start fails with `no_configuration` without a file, and with `config_invalid`
or `config_unusable` for a file that it cannot use. When no pool can start, the
error is the one that all pools share, such as `token_missing`, and otherwise
`no_pool_started`. A start that waits for Docker has not failed.
`host_unsupported` is for a host tool or system that this version does not
accept, such as a version of Tart. The issue that builds a method states when
each of its codes applies.

The client library adds the errors that only it can know: the last four rows,
and these in the categories above. A core also leaves `sandboxed`,
`other_user`, `core_silent`, `cannot_drop_rights`, `store_failed`,
`operation_failed` and `core_ended` as the reason of a start that it refuses, for
the client that started it.

| Case                                                                        | `category`              | `retry`        | Reason code             |
| --------------------------------------------------------------------------- | ----------------------- | -------------- | ----------------------- |
| A core of this user that does not answer                                    | `unavailable`           | `later`        | `core_silent`           |
| A core of another user, or another Crewshed program that holds the computer | `refused`               | `after_change` | `other_user`            |
| The agent of the current GUI                                                | `refused`               | `after_change` | `current_gui`           |
| A start while nobody is signed in at the Mac's screen                       | `refused`               | `after_change` | `not_signed_in`         |
| A start on Windows from a job that lets nothing leave                       | `refused`               | `after_change` | `job_forbids_breakaway` |
| A start or a core on Windows with administrator rights                      | `refused`               | `after_change` | `cannot_drop_rights`    |
| A start with no time left to start a core, or still under way               | `busy`                  | `later`        | `busy`                  |
| A core that ended while it started                                          | `failed`                | `after_change` | `core_ended`            |
| A command that the older core lacks                                         | `unsupported`           | `after_change` | `core_too_old`          |
| A confirmation that is missing or was declined                              | `confirmation_required` | `after_change` | `not_confirmed`         |
| A host check that failed                                                    | `failed`                | `after_change` | `check_failed`          |

After `outcome_unknown` the change may have happened, so a client does not
simply send the request again. It first reads the state or the operations. A
repeat with the same `request_key` is safe while the same run of the core
answers, which `run_id` shows, and while the core still keeps the key.

## Secrets

The following rules keep secrets out of what the core sends:

- Only `tokens.set` carries one, for a repository or an organization, and the
  schema marks it write-only.
- No answer, event, error or log holds a token that was given as a token.
- Diagnostic contents never travel. Their locations do.
- Log lines are the already masked ones.
- A problem with an unknown key gives its place and not its text.
- The core's log leaves out the values that a problem names.

One case remains: a token pasted into another text value of the configuration is
read back with it, and a problem that compares that value names it, as
[today](../security/local-agent.md).

## Self-description

`core.describe` returns every method, topic and error code with JSON Schema
generated from the Rust types. It is not an OpenRPC document, which requires
JSON Schema draft 7 and would add a format that neither client needs.
[`schemars`](./dependencies.md#dependencies) generates the schemas, in draft
2020-12.

## Version rules

The promise below starts with the first release of the command line. Until then
version 3 can change.

- Within version 3, methods, topics, parameters, fields, reason codes and words
  are only added. The values of `category`, of `retry` and of an operation's
  `state`, and the forms of `accept`, are closed sets, to which nothing is
  added.
- A client ignores what it does not know in an answer.
- The core does the opposite: it refuses a parameter or a word it does not know
  as `unsupported`, so that an older core never does more than a newer client
  meant. An older core that ignored a choice of pools would stop every runner.
  [Replacing a core](#core) has its own rule for what the newer core names.
- A limit of a [text field](#text-fields) is never lowered. The limit of `id`
  and the limits of the parameters of the methods that keep their form, listed
  below, keep their values in every version. These include `organization` and
  `repository`, which `accept.loss` holds, so these keep one limit in every
  method. Any other text limit can be raised within version 3.

These keep their form across versions:

- `core.hello`, `core.ping`, `core.status`, `core.stop`, `core.replace` and
  `core.attach`;
- `runners.stop`;
- `operations.get`, `operations.wait` and `operations.cancel`; and
- the ending notice, `core.ending`.

A core that serves none of a client's versions still answers `core.hello` with
its own version, and then takes only the others of these. So a newer client can
read status from, stop and replace an older core.

From version 4 on, a core also serves the version before its own, and a client
also speaks it. What a command does with an
[older or newer core](./command-line.md#older-newer-and-other-cores) is on the
command line's page.
