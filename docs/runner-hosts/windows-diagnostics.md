---
type: Procedure
title: "Collect and recover private diagnostics"
description: "Prepare a private sink, recover retained containers and verify that evidence is safe before disabling diagnostics."
---

# Collect and recover private diagnostics

This page describes `main`. For an installed Marshal `v0.3.0`, use
[this page at that tag](https://github.com/axross/crewshed/blob/v0.3.0/docs/runner-hosts/windows-diagnostics.md).

## Collecting private diagnostics

Diagnostics are off by default. Enable them only for the entry whose evidence
you need, after separate authorization to operate that host. The default
example enables neither diagnostics nor raw records. No resource allocation,
build command, tool version, registration or mount changes with this opt-in.
The sink is not exposed to the job as a bind mount or volume.

Collect private evidence as follows:

1. Pre-create a directory on a local Windows filesystem, outside any checkout of
   this repository.
   Restrict its owner and all allowed access rules to the account that runs
   Crewshed. Crewshed MUST NOT create the sink, relax permissions, or
   repair its access controls, and on Windows it does not check them, so this step
   is the only protection the evidence has. For a new, empty example directory,
   review the path before running these commands as that account:

   ```powershell
   $sink = 'C:\example-evidence'
   New-Item -ItemType Directory -Path $sink
   $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User
   $acl = New-Object Security.AccessControl.DirectorySecurity
   $acl.SetOwner($sid)
   $acl.SetAccessRuleProtection($true, $false)
   $rule = New-Object Security.AccessControl.FileSystemAccessRule $sid, 'FullControl', 'ContainerInherit, ObjectInherit', 'None', 'Allow'
   $acl.AddAccessRule($rule)
   Set-Acl -LiteralPath $sink -AclObject $acl
   ```

2. Set `diagnostics` to `true` and `diagnostic_directory` to that directory in
   the target pool. Leave `diagnostic_raw_records` absent or `false` unless
   private daemon/crash retention is separately wanted. Set it to `true` only
   with diagnostics enabled. Apply the change with **Stop all runners**, then
   **Start all runners**, in an authorized quiet window, and confirm that the
   window names no configuration problem. Validation rejects a sink
   inside a checkout of this repository without Docker, GitHub or token reads, but does
   not check that the sink exists, is private, or is writable.
3. After a container stops, the agent exports its evidence into a new
   `<name>-bundle-<32 hexadecimal digits>` directory in the sink, then removes the
   container, also when the export fails. Inspect the bundle privately.
   `identity.txt` holds only the actual immutable image ID, CPU/memory/swap/affinity
   readbacks, container exit and Docker's OOM flag. `metrics.txt` holds the bounded
   observer output, and `raw-<n>.log` files the raw records when they are on;
   [the image README](../../images/actions-runner/README.md)
   owns fields, sampling limits, and the exact raw-record locations. A
   `complete.txt` marker, written last, means copying finished, not that every
   observation was available or that the incident's cause is known.
4. Treat any directory without `complete.txt` as incomplete. A missing
   `final=observed` metric marks unavailable final observations after abrupt
   termination or a collection bound. Review every `gap=` and `unavailable`
   field. Missing counters MUST NOT be read as zero. A counter delta is
   container-wide, not a kill attributed to a daemon. Docker's `OOMKilled=false`
   does not exclude a killed child. Correlate time samples and process PIDs with
   separately authorized host kernel/WSL evidence; the container cannot read
   enclosing-host kill records.
5. Keep all raw records private. Crewshed never shows or logs them.
   Retained contents are untrusted operator evidence, MUST NOT become build
   inputs, and MUST NOT be published without human sanitization. Public
   summaries MUST omit credentials, registrations, private paths and
   machine-identifying values; an allowlisted metric file is not automatic
   permission to publish it.

The sink admits at most ten bundles per entry, counting every `<name>-bundle-`
entry, partials included, and at most 40 MiB of payload per bundle, less a small
reservation for the bundle's own files. A bundle inherits the sink's access rules.
The export reads only the collector's regular files, by name and within fixed
sizes, and refuses links, special files, unsafe paths, and duplicates; it never
copies a container's whole filesystem or its logs. At a job end the export ends by
18 s and the removal by 24 s after the container ended, and **Stop all runners**
finalises the diagnostic containers within its 30 s. A full, inaccessible or unsafe
sink, a failed or partial copy, a missing collector, or an unavailable final sample
is a diagnostic gap, logged as
`Diagnostic gap in pool <pool>, container <name>: <text>`, never the runner's
failure. A removal that fails leaves the container retained for the next
finalisation, at the next stop or start of the runners. The window's Diagnostics
section of each pool shows its bundles written, the room left of 10, and each
container it still keeps. [Diagnostics](../core/diagnostics.md#diagnostics) owns the timeline, the
exporter, and the startup finalisation.

Each diagnostic container the agent creates carries only the immutable
`crewshed.diagnostic-lifecycle=1` label, not a registration or private path. When
the agent prepares a pool, it finds containers with that label that an earlier run of
the pool left. With the pool's diagnostics on, it exports and removes each one with
the pool's current settings before any of the pool's slots registers. Ordinary unlabelled containers
keep their ordinary removal even when the entry now enables diagnostics. Prior
evidence is never automatically deleted. Operators MUST review and privately
archive or remove prior bundles before collecting beyond the quota. Retention
outside this feature is their decision.

The released `marshal` command used `runners.diagnostic-lifecycle=1`. When preparing
a pool, the agent leaves that pool's containers with the old label untouched, warns
for each and refuses the pool, whether diagnostics are on or off. Follow the
[manual recovery steps for containers that Marshal left](#recover-a-diagnostic-container-that-marshal-left).

A diagnostic job and its export on Docker Desktop were verified on axpc with
`marshal`: the bundle was written with its `complete.txt`, and its `diagnostics`
reported the counts and exited 0 (maintainer's
report, [#56](https://github.com/axross/runners/issues/56#issuecomment-6511420845)).

### Recover before disabling diagnostics

Recover an entry's diagnostic containers before turning its diagnostics off, and do
not start another runner against the retained evidence. When an entry's
diagnostics are already off and labelled containers of it remain, the agent gives
them one bounded `docker stop`, warns for each, and refuses that entry, naming this
section; the other entries run, and the window names the entry's reason. The agent
never removes or exports them while the entry's diagnostics are off, and does not
silently turn collection on.

Recover them with the agent that this page describes, after separate host
authorization. Do not start the released Marshal, `v0.3.0` or earlier, while they
remain: its start removes them without an export.

1. **Check the sink first.** Confirm that the entry's sink exists and that its
   access control step under
   [Collecting private diagnostics](#collecting-private-diagnostics) was done. List
   the containers to recover, keeping only names that are the entry's `name`, a
   hyphen, a slot number, a hyphen, and 17 digits, and record those names:

   ```powershell
   docker ps -a --filter "name=<name>-" --filter "label=crewshed.diagnostic-lifecycle=1" --format "{{.Names}}"
   (Get-ChildItem -LiteralPath 'C:\path\to\private-evidence' -Filter '<name>-bundle-*').Count
   ```

   The second command counts the entry's bundles in the sink. Archive enough of
   them privately, outside the sink, that the count is below 10 minus the number of
   containers to recover. The export refuses a bundle once the entry has 10, and the
   entry's next jobs after step 2 take quota too, so the count leaves them room. The
   next step removes a container even when its export fails, so a sink that fills
   during the recovery loses that container's evidence.
   Never dump configuration or registration values.

2. **Recover.** Keep `diagnostics` on for that entry, or turn it on again with
   `diagnostic_directory` set to the sink from step 1. Then choose
   **Start all runners**, or, when the runners are already running,
   **Stop all runners** first, in an authorized quiet window, because a stop stops
   every entry's job containers. The entry's preparation adopts each leftover container, exports it, and
   removes it before any slot registers, and logs one line for each:
   `Diagnostic container <name> that an earlier run left: exported, removed.`, with
   `export gap` or `not removed` in place of either word. It removes the container
   even when the export fails, reporting an `export gap`; that is why step 1 comes
   first.
3. **Confirm.** First wait until the agent's log has step 2's line for every
   container step 1 recorded.
   Treat a line with `export gap` or `not removed` as not recovered: an
   `export gap` container is already removed, and its evidence is lost. Run step 1's
   `docker ps -a` listing again and confirm that none of the names step 1 recorded
   is still listed. Other names can appear: step 2 started the entry's slots with
   diagnostics on, so each live slot's job container has the same name pattern and
   label. Those are expected, and must not be removed. Then confirm that the
   entry's Diagnostics section in the window keeps no container. A container still
   kept, such as one whose removal failed, is finalised again at the next
   **Stop all runners**; or abandon it as in step 5.
4. **Then disable.** Choose **Stop all runners**, set `diagnostics` to `false`,
   remove `diagnostic_directory` and `diagnostic_raw_records`, then choose
   **Start all runners** and confirm that the window names no configuration
   problem.
5. **Abandon, only by choice.** If you choose to abandon a container's evidence,
   choose **Stop all runners**, then remove only that identified, labelled
   container with `docker rm -f <name>`, never with a prune, and start the runners
   again.

This procedure is source guidance, not authorization to operate a host.

The library's diagnostic tests run on Linux, macOS, and Windows hosted runners, and
CI's image smoke command exercises the image's lifecycle and export with synthetic
jobs, no production registration, networking or shared mounts; neither is Docker
Desktop/WSL runtime behavior. Required hosted PR image evidence is still needed
when a local machine has no Docker daemon. Real-host diagnostic overhead and
retention remain unmeasured until a separately authorized Windows check.

Diagnostics alone MUST NOT be described as fixing daemon disappearance or
establishing an OOM kill, JVM crash, actual slots or peak usage. Missing runtime
evidence remains unknown.
Real-host diagnosis, memory/slot/CPU-affinity comparisons selected independently
from measured pressure and host headroom, and ordinary setup-action/SDK-manager/
wrapper reuse verification are separately approved follow-ups. Do not infer a
resource remedy or tool-reuse correction from fixture results, and do not rerun
the consumer workflow, alter host settings, roll out an image or inject build
options under this diagnostic-source change.

### Recover a diagnostic container that Marshal left

A diagnostic container of the released Marshal, `v0.3.0` or earlier, carries the
label `runners.diagnostic-lifecycle=1`. The agent that this page describes labels its
own containers `crewshed.diagnostic-lifecycle=1`. It never stops, removes, exports or
adopts one of Marshal's, with the pool's `diagnostics` on or off. It refuses the pool
instead, warns for each such container, and names this section in the pool's reason.

Recover each one by hand with Docker, after separate host authorization. If the
released Marshal, `v0.3.0` or earlier, runs, quit it first, because the containers of
its running jobs carry the same label. Do not start it for this. Its start does not
know the new label, so it removes the diagnostic containers that this agent retains,
without exporting them.

1. **Prepare a private directory.** Make a new one, outside any checkout of this
   repository, with the access rules of step 1 under
   [Collecting private diagnostics](#collecting-private-diagnostics). The commands
   below use `C:\example-evidence`.
2. **Find the containers** by Marshal's label. Keep only names that are the pool's
   `name`, a hyphen, a slot number, a hyphen, and 17 digits. Where the pool sets
   `scale_set`, list and match that name too:

   ```powershell
   docker ps -a --filter "name=<name>-" --filter "label=runners.diagnostic-lifecycle=1" --format "{{.Names}}"
   ```

3. **Stop** each one, which also succeeds for one that has ended:

   ```powershell
   docker stop <container>
   ```

4. **Copy the evidence out**, into a new directory for each container:

   ```powershell
   docker cp "<container>:/tmp/runner-diagnostics/." 'C:\example-evidence\<container>'
   docker inspect --format "{{.Image}}|{{.HostConfig.NanoCpus}}|{{.HostConfig.Memory}}|{{.HostConfig.MemorySwap}}|{{.HostConfig.CpuQuota}}|{{.HostConfig.CpuPeriod}}|{{.HostConfig.CpusetCpus}}|{{.State.OOMKilled}}|{{.State.ExitCode}}" <container> | Set-Content -LiteralPath 'C:\example-evidence\<container>-identity.txt'
   ```

   The second file goes beside the copied directory, not into it, because the job
   chose what that directory holds.

   Copy only the collector's directory, not the container's filesystem or logs.
   Never run `docker inspect` on it without that `--format`: the unfiltered output
   holds the job's environment, and with it the JIT configuration. The copied files
   come from a container that ran a job, and `docker cp` does not limit their names,
   kinds or sizes as the agent's export does. Treat them as untrusted, follow no link
   among them, and keep them private as step 5 under
   [Collecting private diagnostics](#collecting-private-diagnostics) says.

5. **Remove** the container, only once its copy is in the private directory. If
   the copy fails, the container holds the only evidence, so keep it unless you
   choose to abandon that evidence.

   ```powershell
   docker rm -f <container>
   ```

   Remove only the containers that step 2 identified, never with a prune.

6. **Prepare the pool again.** Choose **Start all runners**, or, when other pools are
   already running, **Stop all runners** first, in an authorized quiet window, because
   a stop stops every entry's job containers. Confirm that the window no longer
   refuses the pool.
