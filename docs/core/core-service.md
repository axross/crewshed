---
type: Architecture
title: "The core service"
description:
  "What will the core service own, what will start it and the runners, and how
  will one core replace another?"
---

# The core service

**This page describes a design of which only an idle core is built.** These
issues of
[Epic #376](https://github.com/axross/crewshed/issues/376) build it:
[#361](https://github.com/axross/crewshed/issues/361) (the core and the client
library), [#365](https://github.com/axross/crewshed/issues/365) (login start,
recovery, replacement and removal),
[#366](https://github.com/axross/crewshed/issues/366) (the command line's
package), [#367](https://github.com/axross/crewshed/issues/367) (its updates),
[#370](https://github.com/axross/crewshed/issues/370) (the GUI's connection),
[#271](https://github.com/axross/crewshed/issues/271) (the GUI's package) and
[#270](https://github.com/axross/crewshed/issues/270) (the GUI's updates). Today
the Crewshed app runs the [resident agent](./resident-agent.md#the-agent), with
[its lifecycle](./agent-lifecycle.md#the-agents-signals) and
[protocol version 2](./agent-protocol.md#protocol-version-2). The app keeps that
version until [#272](https://github.com/axross/crewshed/issues/272).

Two clients, the [command line](./command-line.md) and the GUI, talk to the core
over [protocol version 3](./protocol-v3.md).

The built part is the [`crewshed-core` executable](./entry-points.md#the-core-executable),
which no release holds. It takes the machine's lock, checks the token store,
opens the channel, reads the configuration, answers the
[served methods](./protocol-v3.md) and stops. It runs no runners and no builds,
writes no token and no setting, leaves the current GUI's login start alone, and
does not watch for sleep or network changes. The client library connects to a
core that runs, and finds or starts none.

## What the core owns

The core is one resident process per user and one per machine, kept by today's
[machine-wide lock](./foreground-instance.md#single-instance-lock). It outlives
its clients. It alone owns:

- runners and images;
- the configuration in use;
- tokens;
- login start; and
- the reaction to sleep and network changes.

Only the core writes tokens. On macOS a stored token trusts the program that
stored it, so a token that another program created would need a dialog before
the core could read it.

## Finding the core

Both clients use one client library. It finds, starts, version-checks and
replaces the core. The version check is the
[handshake](./protocol-v3.md#handshake). The library tells these cases apart:

| Case                                      | What it means for the client                                                           |
| ----------------------------------------- | -------------------------------------------------------------------------------------- |
| Connected                                 | The core of this user answers                                                          |
| No core                                   | No core runs                                                                           |
| Access blocked by the system or a sandbox | This does not show whether a core runs, and the client says so                         |
| A core that does not answer               | A core is there and gives no answer                                                    |
| A core of another user                    | The machine-wide lock is another user's                                                |
| The agent of the current GUI              | A build of the current GUI runs; the library says so and says to quit the Crewshed app |

A build of the current GUI excludes the core, because its agent takes the same
lock and channel.

A running [Marshal](./foreground-instance.md#the-check-for-marshal) does not
stop the core from answering. It stops the core from starting runners and
building images, as today.

## Where a core runs

A core that a client starts lives outside the client's terminal, SSH session or
tool, so it does not end with them.

- Tokens keep it from starting only when the place that stores them cannot be
  used as a whole, such as a locked keychain. It then refuses to start and gives
  the reason.
- A single stored token that it cannot read keeps only the pools that use it
  from running. The [state](./protocol-v3.md#state) and `tokens list` say so and
  how to repair it.
- A core does not run inside a sandbox of its caller, because it would keep the
  limits of that sandbox. It refuses to start there, and the client says to
  start it outside.

[#361](https://github.com/axross/crewshed/issues/361) finds the mechanism: how
each system starts a process that outlives its parent, and how a core detects a
sandbox. The
[platform experiments](https://github.com/axross/crewshed/issues/361#issuecomment-8017315891)
found that the way today's app starts its agent on Windows does not outlive
every terminal.

Both packages sign the core with the same identifier and team, for good, because
macOS ties token access to them. The same experiments found that on macOS a
newer build can read and update a token that an older build stored, but cannot
delete it.
[Another Build's Item on macOS](./token-store.md#another-builds-item-on-macos)
says how the core replaces and removes such a token. The core turns that on; the
app does not.
[#361](https://github.com/axross/crewshed/issues/361) decides how
[protocol version 2](./agent-protocol.md#protocol-version-2) lives beside
version 3 until [#272](https://github.com/axross/crewshed/issues/272).

## What starts the core and the runners

One setting, start at login (`start_at_login`), decides whether login starts the
core and the runners. Otherwise runners start only on an explicit start from the
command line or the GUI, and opening the GUI starts no runners. After a crash, a
replacement or a wait to resume, runners start again if they are still wanted.
The setting `start_runners_on_launch` goes away. The command line and the GUI
can both change start at login.

| Event                                                                                             | Core                                     | Runners                                                 |
| ------------------------------------------------------------------------------------------------- | ---------------------------------------- | ------------------------------------------------------- |
| Login, with start at login on                                                                     | Starts if absent                         | Start, also in a core that already runs                 |
| Login, with start at login off                                                                    | Is not started by the core's login entry | Do not start                                            |
| `runners start` or `runners restart`, or Start in the GUI                                         | Starts if absent                         | Start                                                   |
| `core start`, a GUI launch, or another command that starts a core                                 | Starts if absent                         | Do not start                                            |
| The GUI opens at login by its own setting ([#370](https://github.com/axross/crewshed/issues/370)) | As a GUI launch                          | Do not start                                            |
| Automatic restart after a crash                                                                   | Starts if absent                         | Start if still wanted, also in a core that already runs |
| Replacement                                                                                       | The newer one takes over                 | Start if still wanted                                   |
| End of a sleep or network stop                                                                    | Runs on                                  | Start if still wanted and the resume setting is on      |

A command that changes something starts the core when none runs, and says so. It
never starts runners by that. A command that only reads never starts the core. A
stop, a cancel, a `--preview` and `update install` start no core either,
although a stop and an installation change something: there is nothing to start
a core for. The [command line](./command-line.md#without-a-running-core) lists
each case.

## When runners are wanted

The core keeps on disk whether runners are wanted. Two rules hold for every
state and every event:

1. **The latest explicit request decides.** `runners.start`, `runners.restart`
   and a login make runners wanted. `runners.stop` and `core.stop` make them not
   wanted from the moment they are accepted, whatever else is under way.
2. **The core looks at the value at the moment it would start runners.** That
   covers the second half of a restart, the end of a replacement, a resume, and
   a recovery after a crash or a runtime failure. So none of them starts runners
   after an explicit stop.

While the core waits to resume, only the resume, a plain start, a restart or a
login starts runners, and the last three end the wait.

### Changes to the value

Besides explicit requests, these events change the value:

- Cancelling a waiting stop makes runners wanted when they still run. Cancelling
  a start makes them not wanted.
- A sleep or network stop while runners are wanted leaves the value and adds a
  wait to resume when the resume setting (`resume_after_stop`) is on. While they
  are not wanted it adds none. With the setting off, or where
  [today's rules](./agent-lifecycle.md#the-agents-signals) arm no resume,
  runners are no longer wanted.
- A build, or turning the resume setting off, ends the wait and makes runners
  not wanted. After a crash the wait goes on.
- An error stop makes them not wanted, and so does any start that cannot run,
  such as one without an image. The state keeps the reason.
- A start that waits for Docker, as today, still counts as starting. So "wanted"
  always means running, starting, noted to start, due to return after a crash or
  a failure, or waiting to resume.

The value lasts until the user signs out of the computer or the host restarts.
The end of a terminal, an SSH session or a tool does not end it. After a
sign-out or a reboot only the login entry, with start at login on, makes runners
wanted.

### After a crash

A core that a client starts after a crash, other than to replace one, starts no
runners and shows that their return is due. The automatic restart then finds
that core and asks it to go on. If it has not come after 10 minutes, the return
ends: runners are no longer wanted, and the state says why.

What a crash can leave behind is under
[Losses without a preview](./protocol-v3.md#losses-without-a-preview).

### Stopping when no core runs

`runners stop` and `core stop` work also when no core runs. The client library
then takes the core's lock, changes the value, and releases the lock. A restart
that is due therefore either sees the change or has already become the core that
is asked. This is the one change that needs no core, and it starts none.

## Forms of a start

`runners.start` has three forms.

| `form`      | Who sends it                                                                  | Effect on what is wanted                           |
| ----------- | ----------------------------------------------------------------------------- | -------------------------------------------------- |
| `plain`     | An operator, through a client                                                 | Makes runners wanted                               |
| `at_login`  | The login entry                                                               | Makes runners wanted                               |
| `if_wanted` | The automatic restart after a crash, and a newer core that lost the lock race | Changes nothing, and leaves a wait to resume alone |

The login entry starts the core, or asks an older one to be replaced. It then
sends the `at_login` form once to the core that answers, also when the
replacement was refused.
[Overlapping requests](./protocol-v3.md#overlapping-requests) says why nothing
has to send `at_login` or `if_wanted` again.

## A lost core

A client never starts a lost core again without a request from the operator.
Restarting after a crash is the core's own arrangement, which
[#365](https://github.com/axross/crewshed/issues/365) builds. That issue also
decides which copy login starts and how the core comes back after a crash.

## Replacing the core

A newer copy replaces an older core at a start action only: `core start`, a GUI
launch, login, or installing an update. Every other command works with the older
core, within the
[version limits](./command-line.md#older-newer-and-other-cores), and says that a
newer one is available. A core of the same or a newer version refuses to be
replaced. So does a core that is already being replaced.

### Steps

A replacement takes these steps:

1. The client, or the login entry,
   [previews](./protocol-v3.md#preview-and-accepted-loss) and asks where it can,
   and calls [`core.replace`](./protocol-v3.md#core) on the older core with the
   loss that it accepts and the time limit. It gets a refusal at once or an
   operation.
2. From then on the older core takes no new job. It takes jobs again if the
   operation fails or is cancelled.
3. The client, or the login entry, starts the newer core, which attaches to that
   operation with `core.attach`. No request names a program to run, and the
   client may leave.
4. Before the older core begins to wait, the attached newer core checks the rule
   below.
5. The older core waits for running jobs and a running build up to the limit,
   and ends. The newer core takes the lock and starts the runners if they are
   still wanted, or goes on waiting to resume.

The newer core attaches to the older one for two reasons. A client that had to
start it after the older core ended could leave first. An older core that
started it would run a program that a request names.

### Every runner comes back, or the loss was accepted

The rule of step 4: every runner that runs, waits to resume or is due to return
starts again after the replacement, or the request accepted its loss. The newer
core checks this whatever the reason would be, such as an unreadable token, a
version of Tart that it does not accept, a missing image, or a Marshal that
started meanwhile. It starts from the configuration file, so a difference from
the configuration in use counts.

If the rule does not hold, the operation fails as `confirmation_required` with
the reason, and the older core goes on. A replacement asked at login is judged
as if runners were wanted.

### An image that has to be built again

The common case of that rule is an image or a golden VM that the newer version
has to build again. So that a preview can show it, `core.replace` names the
version that takes over and the images that it needs. The core never infers them
from the client, because the client of `update install` is still the older copy.
That command reads both from the verified release.

The preview says that the runners stay stopped until the image is built and they
are started again, and this is a loss to accept, when both of these hold:

- runners are wanted, or the replacement is asked at login; and
- that image is missing, or its presence is not known because Docker or Tart
  does not answer.

A replacement that accepts no loss is then refused, the older core goes on, and
the refusal names the build as the reason. After an accepted one, the newer core
shows that an image has to be built. `images build` and then `runners start` are
the next steps.

What `update install` does, and what it reports when the core then refuses, is
under [Updates](./command-line.md#updates).

### When the replacement does not go through

The following cases end or change a replacement:

- The operation fails, and the older core goes on as before, when no newer core
  has been attached for 30 seconds, counted from the start or from a broken
  connection. A newer core whose connection breaks attaches again.
- The newer core ends when the operation has failed or was cancelled, or when a
  core stop took its place.
- If another core takes the lock between the two, the newer one sends it the
  `if_wanted` form of a start and ends, with a message that names that core.
  That core treats wanted runners as a return that is due, so it starts them.
- When the lock is held and no core answers, a client holds it for a moment, and
  the newer core tries again. A stop that a client makes in that moment is kept
  on disk, also when no runners are wanted: after a `core stop` the newer core
  ends, and after a `runners stop` it leaves the runners stopped.
- If the newer core dies after the older one began to end, that counts as a
  crash.
- If the older core crashes while the newer one waits, the newer one takes the
  lock and recovers.

### The time limit

The limit is 6 hours when the accepted loss includes running jobs or a build.
Every other replacement, such as one at login or one confirmed only for evidence
or an image, has no limit. A GUI asks in its own window or sets no limit.

## Installed files

Changes to the installed files have these effects:

- Replacing the installed files alone fails no running job.
- Removing the last copy stops the core at once, as today, so running jobs fail.
- An uninstaller that can ask, asks first
  ([#366](https://github.com/axross/crewshed/issues/366)).

[#365](https://github.com/axross/crewshed/issues/365) decides how the core
notices.
