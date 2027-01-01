---
type: Specification
title: "Building the host image or golden VM"
description: "What does a build replace, and what happens to the previous image on failure?"
---

# Building the host image or golden VM

## Build

The current library exposes the foreground `build` entry point through the
[test-only commands helper](./entry-points.md#running-it). The lock, control
channel and exit codes below describe that foreground process. In the app,
the [resident agent](./resident-agent.md#the-agent) keeps its lock and accepts a
build request while runners are stopped. Windows operators can follow the
[Build image menu procedure](../runner-hosts/windows-image.md#building-the-runner-image).
For the last released `marshal` executable, use the guide at that release's tag, as [the last `marshal` release](./release-artifacts.md#the-last-command-line-release) says.

`build` builds the image the configuration names, from the definition embedded in
the binary, and reads nothing from a checkout or the working directory. It does
these in order:

1. It takes the instance lock. When the lock is held it exits 1 and changes
   nothing, naming the instance's state when this user's channel answers within
   5 s, and otherwise giving `start`'s message for a lock held elsewhere. It then
   makes [the check for Marshal](./foreground-instance.md#the-check-for-marshal):
   unless Marshal's lock is free, it exits 1 before any Docker or `tart` call.
2. It validates the configuration as `validate` does; an invalid one exits 1.
   `--profile axmc` then builds the golden VM instead, as
   [The Golden VM Build](#the-golden-vm-build) describes. An image name given by
   digest is refused, because it cannot be tagged. It prints the name it builds.
3. It contains its children as `start` does on Windows, and opens the control
   channel. While it builds, `status` answers `state: building`, `image: <name>`,
   and `elapsed: <s> s`; a `start`, a resume, `restart`, and `diagnostics` are refused, naming
   the build; `stop` aborts it.
4. Docker must answer `docker info` within 30 s, or `build` exits 1 before any
   build. A `docker info` that fails ends it at once, and the message gives the
   client's output, or why the client could not start. The foreground build returns this failure
   immediately. During startup, `start` waits for Docker.
5. It removes the temporary tags of the image's repository that carry the image
   label, which an earlier `build` that was killed left. A failed removal is a
   warning.
6. It runs one
   `docker build --pull --no-cache --label com.github.axross.crewshed.image=actions-runner --label com.github.axross.crewshed.built=<s> --tag <temporary> -`,
   with the context on standard input and the client's output on the terminal.
   The temporary tag is `<repository>:crewshed-build-<yyyyMMddHHmmssfff>` in UTC,
   where the repository is the name without its tag: everything before the last
   `:` that follows the last `/`, so a registry port stays.
7. It makes the check for Marshal again, and a lock that is not free fails the
   build as step 8 says. It tags the build as the configured name, which commits it. It then removes the
   temporary tag, and prunes the dangling images that carry the image label. A failed tag removal is a warning naming the
   tag, which the next `build` removes, and a failed prune is a warning; both still
   exit 0.
8. A failed build removes the temporary tag, leaves the configured name as it was,
   and exits 1. A retag that fails, or that stalls for 120 s and is ended, is
   checked against the configured name: `docker image inspect`, and where that
   fails `docker image ls`, which shows whether the name holds anything, within 4 s
   together. With no stop asked:
   - A stalled retag that committed succeeds, and still prunes.
   - A retag that reported a failure exits 1 even when it committed, and says that
     the name holds the new image. It prunes nothing; a later `build` does.
   - A retag that did not commit leaves the name as it was, and exits 1.
   - A name that cannot be read is "commit unknown", and `build` exits 1.

   Each of the cases that exit 1 removes the temporary tag.

The context is a ustar archive of the embedded files at their paths in
`images/actions-runner/`, sorted by path, with mode `0644`, owner and group 0, and
time 0, so the same binary always sends the same bytes. A debug build builds the
directory named by `CREWSHED_TEST_BUILD_DEFINITION` instead, for the real-Docker
test; a release build ignores it, and `tests/build_definition.rs` shows both
halves.

`stop`, SIGINT, SIGTERM, and SIGHUP on Unix, and Ctrl+C and Ctrl+Break on Windows
abort a build within 30 s of the request. The build client is killed at once; the
library has no graceful way to end it.

- **Before the retag.** The temporary tag is removed, by 26 s, and `build` exits 1.
  The configured name keeps its previous image. A failed removal names the tag.
- **During the retag.** The `docker tag` client gets up to 5 s from the stop. When
  it succeeds within them, the build has committed, and `build` exits 0. Otherwise,
  and when it fails after the stop, the configured name is read as in step 8,
  within 4 s. This build's build-time label means the build committed, and `build`
  exits 0; another, or no image under the name, means it did not, and `build`
  exits 1. A failed or late read is "commit unknown", which names the image, and
  `build` exits 1.
- **After the retag.** The build has committed: the tag removal finishes, the prune
  is skipped for the next `build`, and `build` exits 0.
- At 28 s whatever still runs is dropped, and `build` exits 1.

An orphaned build client can still apply the temporary tag after `build` removed
it, on Unix always and on Windows until the Job Object closes, and a hard kill or a
console close can leave one too. The next `build` removes it.

| Exit | Meaning                                                                              |
| ---- | ------------------------------------------------------------------------------------ |
| 0    | The configured name holds the new image                                              |
| 1    | A refused, invalid, or failed `build`, Docker not answering, or an uncommitted abort |
| 2    | A usage error                                                                        |

A `build` that exits 1 has left the configured name as it was, except where its message
says that the name holds the new image or that the commit is unknown, or that what still
ran at the exit deadline was ended.

On axmc, exit 0 means the golden VM holds the new image. Exit 1 is a refused, failed or
stopped build. It deletes its build VM and keeps the previous golden VM, with these
exceptions: at the exit deadline the build VM is left to its shim or the next build, and
a rename that failed or was cut short may have made a new golden VM, which the message
then says, or says is unknown. See [Stop and failure](#stop-and-failure).

### The Golden VM Build

In the [foreground test helper](./entry-points.md#running-it), `build --profile axmc` builds a golden Linux VM when the configuration includes a Linux pool. Linux job VMs clone that template. A macOS-only configuration goes straight to [the golden macOS VM build](./macos-pools.md#the-golden-macos-vm-build). With both kinds of pool, the Linux build runs first.

The foreground process takes the lock, validates, contains and opens the control channel
as above, and answers `status` and `stop` the same way, but it calls `tart`, not
`docker`. A debug build runs the `tart` that `CREWSHED_TEST_TART` names, and a release
build always runs `tart` from `PATH`, as the [Tart Backend](./tart-backend.md#tart-backend) does. It
does these in order:

1. **Prerequisites.** It reads Tart's version, then finds Softnet on the `PATH` the Tart
   client carries and judges its file and version, as
   [Host Prerequisites](./tart-backend.md#host-prerequisites) says. A refusal, a missing `tart` or
   `softnet` included, exits 1 before any VM exists, with a message that names the
   host document's section ([Installing Tart and Softnet](../runner-hosts/mac-setup.md#installing-tart-and-softnet)
   or [Setting Up Softnet](../runner-hosts/mac-setup.md#setting-up-softnet)). A warning, such
   as a newer patch version, is logged and the build runs. `build` does not wait for
   Tart, as it does not wait for Docker.
2. **Leftovers.** Every local VM whose name is `crewshed-build-linux-<yyyyMMddHHmmssfff>`
   is stopped forcibly and deleted, within 15 s each. These are the build VMs of
   a host process that died: its [VM shim](./tart-backend.md#the-vm-shim) deletes its VM when the host process is gone,
   and this deletes any that the shim could not. A VM that cannot be deleted is a
   warning.
3. **Pull and clone.** `tart pull` of the base image by its pinned digest
   (`golden::pins::BASE_REFERENCE`), within 30 min, and `tart clone` of it to a new
   build VM, `crewshed-build-linux-<yyyyMMddHHmmssfff>`. The name is recorded before
   the clone runs, so a clone that fails halfway is deleted. The build VM keeps the
   base's CPUs, memory and 20 GB disk: the build does not run `tart set`, because no
   job needs more than the image build takes, and every job VM is sized from the pool
   when it is cloned.
4. **Boot.** `tart run` under the VM shim (this program run again, as for a job VM),
   then the wait for the guest agent, every second with each question bounded at 5 s,
   until it answers, `tart run` ends, or 120 s pass. A boot that fails has the job VM
   boot failure's text, naming the build VM, with the same hints. The wait is
   `tart::boot`, which the Tart backend's job VM boot shares.
5. **Provisioning.** The six guest calls of [Golden VM Provisioning](./tart-backend.md#golden-vm-provisioning),
   in order, each through `tart exec` with its own budget. Their output is read as data,
   cut at 64 KiB, and appears only in the message of a call that failed, on one line. A
   call that exits non-zero fails the build. The listing from the third call goes to
   `golden::key`; a mismatch, a second key, or an empty or oversize listing fails the
   build before the fourth call, which installs from Docker's repository.
6. **The image.** It waits up to 60 s for the Docker Engine in the VM (`docker info`
   every 2 s, each bounded at 10 s), then builds the runner image from the definition
   embedded in the binary, with the context on the standard input of
   `tart exec -i`, and follows the axpc flow as far as a new VM needs: the one
   `docker build` with exactly axpc's arguments under the temporary tag
   `<repository>:crewshed-build-<yyyyMMddHHmmssfff>` in UTC, a `docker image inspect` of
   the labels that requires the library's image contract, a `docker tag` to the configured
   `imageName`, and the removal of the temporary tag (a failure of the removal is a
   warning). It does not remove earlier temporary tags or prune dangling images,
   because the VM is new. The build's output is forwarded to the log line by line,
   masked and cut as a container's output is.
7. **Commit.** `sync`, then `sync -f /`, as root in the build VM, within 2 min, then `tart stop` of the
   build VM with a 60 s wait, within 90 s, then the wait for `tart run` to end, then
   `tart rename` to the golden name,
   `crewshed-golden-linux-g<golden VM version>-c<image contract version>-r<runner version>-<yyyyMMddHHmmss>`
   with the build time: the time taken just before the in-VM `docker build`, the same
   value as the temporary tag's and the `built` label's, not the start of the build.
   **The rename is the commit.** `tart stop` ends the VM at once, with no shutdown
   inside the guest (Tart's `stop` interrupts `tart run`, which stops the virtual
   machine forcibly), so the `sync` is what puts the files the image build wrote last
   on the golden VM's disk. A rename that fails, or does not finish within 120 s, is
   checked with a listing, as [Stop and failure](#stop-and-failure) says.
8. **After the commit.** It deletes every other golden VM, whatever its versions, and
   removes from Tart's cache each image named in `golden::pins::RETIRED_BASE_PINS`, with
   `tart delete`; the current pin is never deleted, and the list never holds it. A
   failure of any of these is a warning that the next `build` tries again, and
   `build` still exits 0, because the newest golden VM is the one used.

`imageName` is optional on axmc. When it is absent, `build` names the image
`actions-runner:local` (`runtime::pool::DEFAULT_IMAGE_NAME`), and `validate` and its
summary do not change.

**The Docker group.** The fourth guest call creates the `docker` group with the id
`DOCKER_GROUP_ID`, so the socket the runner container mounts is owned by the group that
the runner image's `runner` user is in, and adds `admin` to it. A `docker` group that exists with
another id fails the build before any Docker package is installed. The group change reaches
`tart exec` commands only when the guest agent next starts, and the build VM is not
restarted. The image build therefore runs `sudo -n docker`
(`golden::steps::build_vm_docker_command`), where it could instead have rebooted the VM,
which would add a boot and a second wait for the agent. Job VMs, which boot from the
golden VM, run `docker` as `admin` without `sudo`.

#### Stop and failure

Any failure, and `stop`, SIGINT, SIGTERM and SIGHUP at any step
before the rename, drop the call in flight, which kills its `tart` client, and delete
the build VM: a graceful stop and then a forced stop if that fails, then `tart delete`,
within 15 s as one `teardown` budget (7.5 s, 3 s, 3 s and 1.5 s for a listing). The previous golden VM is not touched.
The exit deadline of 28 s from the stop applies as it does on axpc, and at it `build`
exits 1, naming that the VM shim or the next build deletes the build VM. The rename has
the same grace as axpc's retag: when a stop arrives during it, `tart rename` gets up to
5 s from the stop, its client is then ended, and a listing, within 4 s, says whether
the golden name exists. If it does, the build has committed and `build` exits 0; if it does not, the build VM is
deleted and `build` exits 1; if the listing fails, the exit is 1 with "commit unknown"
and the golden name to look for. The build VM is still deleted by its own name, which
removes it if the rename did not happen. If it did, there is no such VM to delete, and
with the listing failing too the deletion cannot be confirmed, so `build` warns that the
next build deletes it if it is still there. The 5 s grace, the 4 s listing and the 15 s
clean-up fit inside the 28 s deadline, and a unit test holds the constants to that. After
the rename, a stop skips the rest of the clean-up, and `build` exits 0. A rename that
fails after the stop is judged by the same listing.

**A rename that fails with no stop asked.** The same 4 s listing checks a rename that
reports a failure, or does not finish within 120 s. If the golden name exists, `build`
still exits 1, and says that the golden VM was replaced. It removes no old golden VM and
no retired base; a later build does. If the name does not exist, the build VM is deleted
and the previous golden VM stays. If the listing fails, the exit is 1 with "commit
unknown" and the golden name to look for.

**A rename that was never issued.** With or without a stop, a rename whose `tart` client
cannot start was never issued: nothing is listed, the previous golden VM stays, and
`build` exits 1.

**Marshal before the pull.** Before each golden VM's build pulls its base image, the
build makes [the check for Marshal](./foreground-instance.md#the-check-for-marshal),
so a Marshal that started while the golden Linux VM was built leaves the golden macOS
VM uncloned.

**Marshal during a clean-up.** The build makes the check again directly before each
removal of a leftover temporary tag or build VM, and, after a golden VM's commit, of
an old golden VM or retired base. Once the lock is not free, the rest of that
clean-up is left for the next build. A committed build stays successful.

**Marshal at the commit.** Directly before `tart rename`, the build makes the check
again, for the golden Linux VM and the golden macOS VM alike. Unless Marshal's lock is free, the
build VM is not renamed: it is deleted as after any failure, the earlier golden VM
stays, and `build` exits 1 with the refusal.

**A host process that dies.** A build VM is held by a [VM shim](./tart-backend.md#the-vm-shim), so a host process that is
killed, or crashes, leaves its build VM to the shim, which stops and deletes it within
15 s. A shim that is killed too leaves it to the next `build`, which deletes every build
VM by name form.

**Keep-awake.** The foreground `build` holds no keep-awake and ignores the sleep and
network signals, which only a running instance reacts to; the resident agent's build
holds it while `keep_awake` is on. A Mac that sleeps during a build that does not hold
it stops the VM's work, and the build fails or is stopped; the host document tells the
operator to keep the Mac awake.

**Windows.** `build --profile axmc` on Windows exits 1 before the lock, the
configuration and any engine, with `error: the axmc profile runs only on macOS`. The
code compiles on Windows and holds the VM with `VmLauncher::Direct` there, which no run
reaches.

## What a Build Reports

The library keeps an account of each image that a build covers: the Docker image, or the
golden Linux VM and the golden macOS VM. A caller outside the library can receive the
golden VMs' accounts. It cannot reach the Docker build's account, which stays inside the
library. No command or app shows an account yet. A failed golden Linux VM does not stop
the golden macOS VM's build, and each has its own account.

- **Outcome.** `replaced` when the image's name holds the new image, `unchanged` when the
  build did not change what it holds, and `unknown` when a commit was issued and that
  could not be found out. It is also `unknown` while a commit is under way, so a build
  dropped at the exit deadline during one leaves it so.
- **End.** Succeeded, failed with a cause and a message, cancelled by a stop, or not
  started because the stop came first. A failure is recorded before the build removes
  what the image left, so a stop during that removal does not make it a cancel.
- **Stage.** The last stage the image entered, from the table below. A failed or
  cancelled image keeps it.

| Stage        | Docker image                 | Golden VM                                           |
| ------------ | ---------------------------- | --------------------------------------------------- |
| `checking`   | Docker answers, leftovers go | Tools answer, leftovers go                          |
| `pulling`    | Not used                     | The base is fetched                                 |
| `preparing`  | Not used                     | The build VM is cloned, booted and provisioned      |
| `building`   | The image is built           | Linux only, the runner image is built inside the VM |
| `committing` | The configured name moves    | The VM is shut down and takes its final name        |
| `cleaning`   | Old images go                | Old VMs go                                          |

A failed image has one of these causes:

| Cause                | When                                                                                                                                                                                     |
| -------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Marshal              | Marshal's lock is not free before a base is pulled or an image is committed                                                                                                              |
| Host unsupported     | The `docker` or `tart` client cannot be started, Tart's version is not supported, Softnet is missing, unsupported, silent or set up wrongly, or macOS is too old for the golden macOS VM |
| Docker not answering | `docker info` fails or does not answer, within 30 s at the start or within 5 s after a failed `docker build`, or the configured name cannot be read after a retag                        |
| Tart not answering   | `tart --version` does not answer, Tart cannot list its VMs, or a local `tart` call, such as a clone, a stop or a rename, runs out of its time                                            |
| Other                | Anything else                                                                                                                                                                            |

The checks at the start run in order and stop at the first that fails, which gives the
cause: a silent Tart is "Tart not answering" even where Softnet is missing too.

A `docker build` on the host that fails is followed by one `docker info`, which tells
whether Docker still answers; a stop ends that question at once, and the image stays
failed with `Other`. A failed or stalled `docker tag` needs no question, as the read of
the configured name tells. A pull that runs out of its time, a call into a build VM, its
Docker included, and a `tart run` that does not end are `Other`, since the network or
the guest can be the reason. The host's `docker build` has no bound of its own, so one
that stalls ends only with a stop. A commit that took effect keeps its outcome, and only
its cause follows these rules.
