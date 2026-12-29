---
type: Architecture
title: "crewshed-core entry points"
description: "Which executable runs the library and which entry points are test-only?"
---

# crewshed-core entry points

## Running It

The library has no `main`. The app's executable runs it, in the modes that
[The Executable and Its Modes](../app/session.md#the-executable-and-its-modes) lists: the app, the resident agent, and
the hidden modes the library relaunches it in, the diagnostics exporter and on Unix
the container and VM shims, which `crewshed_core::command::run` dispatches. No
user-facing command is dispatched there, so the executable never serves protocol
version 1.

This is today's app, in which one executable is both the app and the agent. In the
[core service](./core-service.md) design, the core is no part of a client: the
[`crewshed` CLI](./command-line.md) and the GUI both connect to it, and it outlives
them. Only a part of that
design [is built](./core-service.md).

## The Core Executable

The package `crewshed-service` in `cli/service/` builds
`crewshed-core`, the [core service](./core-service.md). No release holds it, and
nothing but [a client](./core-service.md#starting-a-core) starts it. All of it is
the library's `service` module, `cli/src/service/`, behind the cargo feature
`service`, which is off by default and which only this package turns on, so the app
links none of it. The package cannot be named `crewshed-core`, which is the
library's name.

The core serves [protocol version 3](./protocol-v3.md) until a successful
`core.stop`. On macOS and Linux it also stops on `SIGTERM`, `SIGINT` or
`SIGHUP`. When started without arguments, it prepares to serve as follows.

1. It checks that it does not run inside a
   [sandbox](./core-service.md#starting-a-core), and on Windows that it has no
   administrator rights.
2. It takes the lock that says "a core of this user"
   ([The core service](./file-locations.md#the-core-service)).
3. It takes the [machine's lock](./foreground-instance.md#single-instance-lock),
   the one the resident agent takes, so the two never run together. It tries each
   lock again for a second, because a client that looks at a lock holds it for a
   moment.
4. It checks that the [token store](./token-store.md) can be used, by storing,
   reading back and removing an entry that holds no secret, under a new name at
   each start.
5. It opens the [control channel](./foreground-instance.md#control-channel),
   which on macOS checks the folder that also holds the configuration, so a core
   that refuses the folder writes no configuration there. From here on a client
   finds the core, and is answered once the configuration has been read.
6. It reads the [host configuration](./toml-configuration.md), converting a
   `config.json` as the app does, and looks up the token of each repository and
   organization that it names. A missing or invalid configuration, and a token
   that cannot be read, do not stop it: its state says so.

It writes its log where the agent writes its own. It works on a thread with a
stack of 8 MiB of its own, so it does not depend on the small one of a Windows
main thread. It exits with these codes:

| Exit | Meaning                                                                      |
| ---- | ---------------------------------------------------------------------------- |
| 0    | It was stopped as asked                                                      |
| 1    | It cannot run, or ran into a fault. The reason is on standard error          |
| 2    | A usage error                                                                |
| 4    | It runs inside a sandbox, or the check for one failed                        |
| 6    | It has administrator rights on Windows, or a lock or the channel is taken    |
| 12   | The token store cannot be used. The reason and the fix are on standard error |

A client that starts it passes `--attempt <id>`, under which a core that refuses
[leaves the reason](./core-service.md#starting-a-core). On Windows it also has the
mode `detach`, the first step of a start: it starts itself again with the saved
environment, outside any job that still holds it, and ends. It exits with 66 where
that job lets nothing leave, which the client reports. It also serves the hidden modes in which the runtime starts
its own executable again.

A debug build alone takes arguments for the tests, each of which needs
`--test-root <folder>`. That one moves the locks, the channel, the log and the
configuration under the folder. With `--test-root`, the core runs pools
with stand-ins for the engines and GitHub. It keeps tokens in memory by default.
With `--test-store unusable` the store fails its startup check.
With `--test-store unreadable` it cannot read the token for `o/r` until the
test sets or removes it. On macOS only, `--test-keychain <nonce>` instead uses
the real Keychain under `app.axross.crewshed.test.<nonce>`. Use a fresh
32-digit hexadecimal nonce and remove the test items before stopping the core.

The other test arguments answer the
sandbox check (`--test-sandbox`) and the question of administrator rights
(`--test-elevated`), keep a core that Windows starts in the job of the first step
(`--test-stay-in-job`), set the version that the core gives (`--test-version`), end
the core while it starts (`--test-crash`) or after a time (`--test-lifetime`), leave
its channel unanswered (`--test-silent`), hold its locks for a while after a stop
(`--test-linger`), and log what Docker and Tart say their versions are and the names
of the `CREWSHED_` variables that the core has (`--test-report`). They also fail the
first step of a start on Windows (`--test-first-step-fails`) or keep it past its
client's time (`--test-first-step-hangs`), and hold the core before it takes its locks
(`--test-gate-locks`) or opens its channel (`--test-gate-channel`) until a test lets
it go on. A release build refuses them all as unknown arguments. A debug
build that is run without `--test-root` is the real core of this computer.

## The Command Line Executable

The package `crewshed` in `cli/command/` builds `crewshed`, the
[command line](./command-line.md). No release holds it. It uses the client
library and `crewshed-config` for offline checks. It starts the `crewshed-core` executable that
lies beside it, so a build of the whole workspace puts the two in one folder.
The [available commands](./command-line.md#what-is-built) include
`crewshed describe`, which prints the client library's schemas even when
the core executable is absent.

A debug build takes `--test-root <folder>`, which it also passes to a core that it
starts, and with it arguments that stand in for the system's answers: whether it
runs inside a sandbox (`--test-sandbox`), whether a user is signed in at a Mac's
screen (`--test-signed-in`), and whether it has administrator rights on Windows
(`--test-elevated`). `--test-stay-in-job` keeps both steps of a start on Windows
in the caller's job, for tests that cargo runs in a job that lets nothing leave.
`--test-account-unread` and `--test-place-unread` make the account, and the command's
own place, ones that cannot be read. `--test-core-arg` passes an argument on to the
core, and `--test-gate` waits for a byte on standard input before a command
looks for a core. A release build refuses them all.

## The Test Helper

The tests run the library's `validate`, `build`, `start` and the four clients as real
processes through [`commands-helper`](../../cli/helpers/commands_helper.rs), a
test-only program of the `crewshed-core` package like `fake-docker` and
`instance-helper`, which a release never ships. It takes the arguments the commands
took, `--config <path>` and `--profile axpc|axmc`, with the profile following the
operating system when it is left out, and relaunches as the hidden modes, so the
tests hand it to the exporter and the shims. The helper returns the library entry point's exit code.

`validate`, the library's `command::load_plan` that the agent, `start` and `build`
share, reads the configuration file and the marker files above it, and writes
nothing. It does not check that a token file exists or who can read it; `start`
does. See [building the host image](./build-images.md#build) for `build`, and [foreground host entry points](./foreground-commands.md#running-a-host) for `start` and the four clients. The following exits apply to `validate`.

| Exit | Meaning                                                                                                                                                                                                                                      |
| ---- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0    | The configuration is valid. The plan summary is on standard output, with `\n` line endings.                                                                                                                                                  |
| 1    | The file is missing or unreadable, is not valid JSON, or breaks a rule. Every error is on standard error, in the format below and the [validation error order](./json-validation.md#error-order), and nothing is printed to standard output. |
| 2    | A usage error, including no `--profile` on an operating system that has no default.                                                                                                                                                          |

Without `--profile`, the helper takes `axpc` on Windows and `axmc` on macOS. On any
other operating system it stops with exit 2 and asks for `--profile`. The agent
takes `axmc` on macOS and `axpc` everywhere else.

A rejected configuration prints `Invalid host configuration (<path>):` and then
one line per error, a hyphen then `<path>: <problem>`, where the path uses the notation
`repositories[0].labels`. A configuration that is not an object keeps the path in
the header and has the single error `configuration: must be an object`.

A configuration larger than 1 MiB (1048576 bytes) is refused before it is parsed:
`Host configuration cannot be read: <path>: the file is larger than 1048576 bytes (1 MiB)`,
exit 1. Real configurations are a few kilobytes, so the limit only stops a mistaken
path from being read whole. It is a rule of the library, pinned by
`a_file_over_the_size_limit_is_rejected_without_being_parsed` in
`cli/tests/command.rs`, which also checks a file of exactly 1 MiB is read.

The uniqueness checks compare every pair of entries, so their time grows with the
square of the number of entries, and it grows with the labels per entry too. On a
release build in a 4-CPU cloud container, 8,000 entries (about 0.8 MB) in distinct
repositories take about 1 s when nothing collides, and 8,000 entries in one
repository with a distinct label each take about 1.1 s. With many labels per entry it takes
longer: 1,500 entries in one repository with 50 labels each take about 3 s. Colliding
entries grow the error output with the square too, because every error is reported:
8,000 entries in one repository with the default labels print about 32 million error
lines and use about 8.4 GB of memory, and several collisions per pair or shorter entries
(the 1 MiB limit fits about 11,900) give more. The 1 MiB limit bounds both. A TOML
pool is shorter than a JSON entry, so the limit admits more of them; [TOML Problems](./toml-configuration.md#toml-problems)
gives the figures. Real configurations are expected to have about ten entries.

Known limitation: when `validate` cannot write its output, for example a closed
pipe, it exits 1, the same code as a rejected configuration. The behaviour is
unchanged on purpose; a caller that must tell the two apart reads the output.
