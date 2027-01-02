---
type: Architecture
title: "The core service"
description:
  "What will the core service own, what will start it and the runners, and how
  will one core replace another?"
---

# The core service

**This page describes a design of which only a part is built.** These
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

In a development build the client library [finds and starts a core](#starting-a-core).
The [`crewshed-core` executable](./entry-points.md#the-core-executable) runs
the host's pools on request. [`crewshed`](./command-line.md#what-is-built)
controls the core and its runners. It also manages tokens and can follow
or [cancel operations](./protocol-v3.md#cancelling). With `host check` and
`images list` it asks the core
[what the host lacks and which images it has](./protocol-v3.md#host-queries).
No release holds either executable.

The core can [wait for jobs](./protocol-v3.md#stop-modes) before it stops
or restarts runners. A restart checks the configuration before it stops
anything. If a token or an image prevents a runner from returning, the core
includes that runner in the [preview](./protocol-v3.md#preview-and-accepted-loss).

The core remembers whether runners are wanted only while it runs. If the
runtime fails, the core retries after 10, 30 and 60 seconds. A fourth
failure in 10 minutes leaves runners stopped. The [state](./protocol-v3.md#state)
shows the next try in `runners.restart_due`. An accepted stop ends the wait.

After a stop for sleep or a network change, runners stay stopped even with
`resume_after_stop` on. The state gives the reason. Use `crewshed runners start`
to start them again.

The core saves [lifecycle settings](./protocol-v3.md#settings) and leaves the
current GUI's login start alone. It ignores the GUI's `start_runners_on_launch`
key. The core runs no builds. Nothing replaces an older core. On Windows the core does
not yet prevent sleep. [#365](https://github.com/axross/crewshed/issues/365)
covers that work.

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

## Starting a core

A command that needs a core and finds none starts one in these steps. Their order
keeps two clients from starting two cores, and a client from saying that no core
runs while one is there.

1. The client connects, and uses a core that answers. It starts none when access
   is blocked, when a core does not answer, or when the current GUI's agent is
   there. A core that is stopping takes no requests: a start waits until it has
   ended and then starts one, and says that it is stopping if it has not ended in
   time.
2. Before it says that no core runs, or that another user's does, it checks for a
   sandbox. If it finds one, or the check fails, it starts nothing and reports
   blocked access.
3. It takes a start lock of its user and connects once more. Only the holder of
   this lock starts a core and removes old launchd jobs. Others wait for it, and
   then find the core. A command whose wait for the lock takes all of its time,
   with no core there, says that another command is still starting the core.
4. It starts the `crewshed-core` that lies beside it, by the system's route below,
   with an identifier of this attempt. It waits for an answer, for 19 seconds from
   the first look, so that a failure is reported within 20. It starts a core only
   while 10 of those seconds are left, so that it does not give up a core that it
   has just started. A command that waited longer, for the start lock or for a core
   that was ending, starts none and ends with `core_stopping`, where a core answered
   that it was stopping, or else with `busy`. The operator runs it again.
5. The core starts as [The core executable](./entry-points.md#the-core-executable)
   lists. It checks for a sandbox itself, and on Windows for administrator rights,
   for the case that something else started it.
6. A core that refuses leaves the reason under the identifier of the attempt, in a
   file that only the user can read, and so does the first step of a start on
   Windows that cannot go on. The client shows the reason of its own attempt and
   no other, and removes it. A later start removes a reason that nobody read. One
   reason is not the end of a start: where the core lost the lock of the user's
   core to another that still starts or ends, the client waits for that one, and
   starts a core again if it goes away.
7. When no core answers in time, the locks tell what is there. The lock of the
   user's core is held: a core does not answer, and the message names its process
   where the system tells it, and says that it may be starting or ending, so the
   operator tries again before ending it. Where Windows does not, the message says that
   another program can hold the lock instead, since any account can take a pipe's
   name. Only the machine's lock is held: the client connects
   once more, to recognise a current GUI that was still starting, and otherwise
   says that another user or another Crewshed program holds the computer. Neither
   is held: the core ended while it started or is slow to come up, and the message
   names its log folder. Where the route itself had not finished in time, as a
   first step on Windows that still runs, the command ends with `busy` and says
   that a core may still come up.

On macOS the connection to the channel tells which process serves it. On Windows
a connection does so only while the channel's pipe has a free instance, and a
core that does not answer can have none left. So a Windows core that has taken its
user's lock writes its process id, and the time the process started, to a file in
the configuration folder, and removes the file before it releases the lock. A
client names that process only while it runs and started at that time, so a record
that an ended core left names no process.

The client and the core take the user's folders from the account, and not from
`HOME` or `LOCALAPPDATA`, which a caller can have changed: a client would then
start a core that it never finds. On Windows they ask for the known folder of the
user. On macOS they read the user's entry with `/usr/bin/id -P`; where a sandbox
keeps a command from the account, the command reports blocked access.

A core that ends can close a connection with no message, and on macOS a full queue
of connections reads as no core. So the client looks at the locks before it says
that there is none.

The two systems take these routes:

|                     | macOS                                                                                                                                                                                                                                                                                                                                                              | Windows                                                                                                                                                                                               |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Route               | A job of launchd in the user's login session, `gui/<uid>`. Its property list lies in the folder of the attempts only while launchd reads it, never in `~/Library/LaunchAgents`. The job is interactive, has 30 seconds to end (`ExitTimeOut`), and nothing keeps it after sign-out. Its label, `app.axross.crewshed-core.run.<attempt>`, differs from core to core | Two steps. A `crewshed-core` that leaves the caller's job, has no console and inherits no handle starts the core with the saved environment, and tells it to leave any job that still holds the first |
| Environment         | The system's own, with the `PATH` `/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin`, as the app sets it for its agent                                                                                                                                                                                                                                              | What Windows saves for a new terminal, read from the registry: the variables of the computer, the session and the user, the system's folders, and the user's name. None comes from the caller         |
| Working folder      | The user's Crewshed folder                                                                                                                                                                                                                                                                                                                                         | The same                                                                                                                                                                                              |
| Rights              | The user's                                                                                                                                                                                                                                                                                                                                                         | The user's ordinary rights. A start from a process with administrator rights is refused, and so is a core that has them, whatever started it, since no way to drop them is built                      |
| Sandbox check       | `/usr/bin/sandbox-exec` applies a profile that allows everything to `/usr/bin/true`. Anything but success is a sandbox                                                                                                                                                                                                                                             | A restricted token or an app container                                                                                                                                                                |
| The route is closed | Nobody is signed in at the screen                                                                                                                                                                                                                                                                                                                                  | The caller's job, or one around it, lets nothing leave, or the caller has administrator rights                                                                                                        |

Windows jobs can lie in one another. A process that leaves its job goes up only
to the first job that lets nothing leave, and Windows reports no error. So the
first step starts the core with the flag that leaves a job as well. Windows
refuses the flag where a job still holds that step, and the start is then refused.
The flag does nothing where no job holds it.

A program of low priority passes its priority on to what it starts. So a Windows
core takes the normal priority class, whatever started it.

launchd keeps the job of a core that has ended. The holder of the start lock
removes the jobs of Crewshed for which launchd reports no process, and no others.

On a Mac, a core that launchd ends, as at a sign-out or a shutdown, stops cleanly,
and so does one that receives `SIGINT` or `SIGHUP`. Windows tells only a program
with a window that the session ends, and the core has none, so there it ends as in
a crash.

These cases are known and not covered:

- A sandbox whose profile denies nothing lets another one be applied, so the
  check does not see it. launchd then refuses the job, and the start fails.
- A job that lets nothing leave and does not end its members when it closes would
  not end the core. The start is still refused, because the two cannot be told
  apart.
- A start from Windows Terminal has not been tried, so it is not known whether it
  is refused.
- A sandbox on Windows that runs as another user, and has neither a restricted
  token nor an app container, is not recognised, so a core could start inside it.
- On Windows, a user who always has administrator rights, as with User Account
  Control turned off, cannot start a core. An administrator's SSH session usually
  has these rights too.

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

[Starting a core](#starting-a-core) says how each system starts such a process,
and how a sandbox is found. The
[platform experiments](https://github.com/axross/crewshed/issues/361#issuecomment-8017315891)
found that the way today's app starts its agent on Windows does not outlive
every terminal.

Both packages sign the core with the same identifier,
[`app.axross.crewshed-core`](./signing.md#the-cores-identifier), and the same team,
for good, because macOS ties token access to them. The same experiments found that on macOS a
newer build can read and update a token that an older build stored, but cannot
delete it.
[Another Build's Item on macOS](./token-store.md#another-builds-item-on-macos)
says how the core replaces and removes such a token. The core turns that on; the
app does not.
The app's [version 2 agent](./agent-protocol.md#protocol-version-2) and
the version 3 core take the same machine lock. Quit the app before
starting the core.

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
