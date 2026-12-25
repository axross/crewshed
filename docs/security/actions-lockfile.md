---
type: Procedure
title: "Locking the actions that workflows run"
description: "Name an action by a major tag, record its commit in the lockfile, and add, bump, re-lock and verify it; the document also owns the weekly relock, the optional relock token and the Require lockfile policy."
---

# Locking the actions that workflows run

[`.github/workflows/actions.lock`](../../.github/workflows/actions.lock) records the
commit of every action that a workflow or composite action in this repository runs,
including the actions those actions run in turn. The workflows themselves name only
major tags, and GitHub documents that the runner then uses the locked commit, so a
moved or hijacked tag should change nothing here until someone re-locks and reads
the diff. GitHub's [documentation of the
lockfile](https://docs.github.com/en/actions/concepts/security/workflow-dependency-lockfiles)
describes the format. The `gh` extension `gh actions-lock` writes it and checks it.
[Actions Relock](#actions-relock) runs every week and reports the tags that have
moved since the last lock.

## Action References

One rule covers every `uses:` line in a workflow or composite action under
[`.github/`](../../.github). `mise run check:action-references` fails on any other
form.

- **An action in another repository** is named by a major tag, `owner/action@v4`.
  The one full tag is `github/gh-actions-lock@verify/v0.5.1`, the form its vendor
  documents for the verify action.
- **A composite action of this repository** is named `$/.github/actions/<name>` in
  a step, never `./.github/actions/<name>`. The lockfile follows only the `$/`
  form into the actions that the composite action runs. actionlint does not know
  the form, so [`.github/actionlint.yaml`](../../.github/actionlint.yaml) ignores its
  one message about a missing ref, per workflow, and the spec of each composite
  action checks the inputs its callers pass, which actionlint no longer does.
- **A reusable workflow of this repository** is called by a job as
  `./.github/workflows/<name>.yaml`. It runs from the caller's own commit, so it
  needs no pin, and the lockfile of this repository covers its actions.
- **A commit SHA** stands only for a reusable workflow of another repository called by
  a job, which the lockfile does not record. A `docker://` image is named by its
  digest and a downloaded executable is verified by its checksum, as
  [Pinning Convention](./dependency-pins.md#pinning-convention) says.

## Install the Extension

The extension is not a mise tool. Install it once, at the version this document
names:

```sh
gh extension install github/gh-actions-lock --pin v0.5.1
```

Only a session with the extension installed can regenerate the lockfile. A
session without it, such as a cloud session, changes the workflow, says in the
pull request that `actions.lock` needs regenerating, and hands the change over.
It never edits the lockfile by hand and never installs the extension on its own.

## Add an Action

1. Name the action by its major tag in the workflow or composite action.
2. Run `gh actions-lock --no-narrow --no-interactive` from the repository root.
3. Run `gh actions-lock --verify`, then commit the workflow change and the
   lockfile together.

Always pass `--no-narrow`. Without it the tool rewrites a major tag in the
workflow to the highest full version tag, which the reference rule above refuses.

## Bump an Action

Change the tag in every workflow and composite action that names the action, then
run the same two commands as for an added action. The lockfile gains the new
entry and loses the one nothing uses any more. Dependabot's `github-actions`
entry proposes the bump of a major tag in a workflow. Whether it also reads the
composite actions under [`.github/actions/`](../../.github/actions) is not
confirmed, so check the references inside them by hand when the actions beside
them are bumped.

`claude-review.yaml` is an
[exact copy of a shared workflow](./workflow-permissions.md#review-workflow-properties),
so a new major version of an action that it names, `actions/checkout` or
`anthropics/claude-code-action`, goes into axross/dotfiles first. The whole bump
of that action waits until the new copy can go into the same pull request,
because every workflow names the same major. Other updates that Dependabot groups
into the same proposal go into a pull request of their own. A re-lock that
changes only the lockfile can merge at any time.

A tag keeps its name when its commit moves. Re-lock to follow it:

```sh
gh actions-lock --relock --no-onboard --no-narrow
```

`--no-onboard` refuses to add a workflow or action nobody locked, so the command
changes commits only. Read each changed commit through its upstream comparison, as
[REVIEW.md](../../REVIEW.md#public-repository-safety-lenses) asks of a reviewer, before committing it.

## Check the References Inside Composite Actions

The weekly relock moves the commit a tag points to and never raises a major
version, so a newer major of an action that only a composite action names is
found by nobody unless Dependabot raises it. Dependabot reads the composite action
directories ([its first run](https://github.com/axross/runners/actions/runs/50209833402)
updated `/.github/actions/verify-actions-lock`), but whether it raises a major
version there is unconfirmed. Check by hand
whenever a Dependabot pull request or a bump changes an action:

```sh
rg -n 'uses:' .github/actions --glob 'action.y*ml'
```

Every action in the output must name the same major tag as the workflows that use
the same action; `mise run check:action-references` checks the form of each
reference, not its version. Raise a lagging major in the composite action and
re-lock, as for any bump.

## Bump the Verify Action

`github/gh-actions-lock` is written in more than one place, and the extension's
pin and the verify action's tag move together. Change all of these:

- the `gh extension install` command above, and install the new version locally;
- the `uses:` line of
  [`.github/actions/verify-actions-lock/action.yml`](../../.github/actions/verify-actions-lock/action.yml)
  and the one of
  [`.github/actions/relock-actions-lock/action.yml`](../../.github/actions/relock-actions-lock/action.yml);
- `DOCUMENTED_FULL_TAGS` in
  [`.github/scripts/action-references.mjs`](../../.github/scripts/action-references.mjs),
  the one place the reference rule names the full tag, which the checks and
  their tests read;
- the full tag named in [Action References](#action-references).

Then re-lock, as for any bump. `mise run test:actions-relock-workflow` fails when
the two composite actions name different versions. Whether Dependabot follows the
full `verify/` tag form is not confirmed, so the bump is by hand.

## Verify

`gh actions-lock --verify` checks every workflow against the lockfile without
writing, and exits non-zero when a reference has no entry or a different one, an
entry is unused, or a locked commit no longer verifies upstream. Run it unscoped,
with no workflow named. A tag that has moved to a newer commit does not fail it,
except the one full tag, the verify action's: if that tag moved, `--verify` fails
until a re-lock, as the tool's documentation says; this has not been tested here.

**Actions Merge Checks**
([`actions-merge-checks.yaml`](../../.github/workflows/actions-merge-checks.yaml))
runs it through the composite action
[`verify-actions-lock`](../../.github/actions/verify-actions-lock/action.yml) on a
pull request that changes `.github/workflows/` or `.github/actions/`, and on a
push to `main` that does. It holds only `contents: read`, keeps no checkout
credential and reads no secret, so it also runs for pull requests from forks and
from Dependabot. It is advisory, like every check here.

## Actions Relock

[`actions-relock.yaml`](../../.github/workflows/actions-relock.yaml) re-resolves
every major tag in the lockfile and reports the ones that moved, because nothing
else notices that a tag was repointed. It runs on Fridays at 17:23 UTC and on
demand (`gh workflow run actions-relock.yaml`), one run at a time. It has three
jobs, each on `ubuntu-latest`, each starting with a checkout that keeps no
credential, and each running one composite action of this repository:

| Job       | Runs                                                                 | Holds                                                                  |
| --------- | -------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| `relock`  | the one third-party action, `github/gh-actions-lock`, and our script | `contents: read`                                                       |
| `propose` | our script, `git`, `gh` and `actions/download-artifact`              | `contents: read`, and the optional token `ACTIONS_RELOCK_GITHUB_TOKEN` |
| `report`  | our script, `gh` and `actions/download-artifact`                     | `contents: read` and `issues: write`                                   |

`mise run test:actions-relock-workflow` fails when a job gains a permission, a
second job reads the token, `propose` or `report` runs a third-party action, a
checkout keeps its credential, or the two composite actions that name
`github/gh-actions-lock` name different versions. A pull request can edit that
spec, so it catches an accident, not a hostile change.

`relock` runs `gh actions-lock --relock --no-onboard --no-narrow` through the
verify action's `args` input, a use outside that action's documented purpose, so a
later release of the action may stop supporting it and the job then fails. Its
script fails the job unless the working tree is unchanged or only
`actions.lock` differs, and hands the relocked lockfile to the next jobs as the
`actions-relock` artifact, kept for seven days. `propose` and `report` take
nothing from the artifact but that file, and accept it only when it differs from
the checked-out lockfile in the locked commits of existing entries and in nothing
else. They write the list of changed entries themselves, from the two lockfiles.

### The Weekly Procedure

1. After a Friday run, look for an open issue titled "Moved action refs in
   actions.lock", assigned to you. It lists each moved entry with its upstream
   comparison, and a run in which nothing moved leaves no issue. A run that fails
   writes no issue: GitHub's failed-run notice, which goes to whoever last
   changed the cron line, is the signal, and a manual dispatch is the fallback.
2. If the optional token exists, the issue links the pull request that the run
   opened or updated, from the branch `noissue-actions-relock`. Otherwise, from a
   branch of `main`, run `gh actions-lock --relock --no-onboard --no-narrow`.
3. [Read the diff](#reading-a-lockfile-diff), run `gh actions-lock --verify`, and
   open a pull request with the lockfile change alone. Actions Merge Checks runs
   on it.
4. Merge it. The next run that finds nothing moved closes the issue, which can be
   a week later.

A change that is more than a locked commit (a new transitive entry, a changed
format version) is not accepted by the jobs: `report` opens or updates the issue
with a note that the relocked lockfile failed validation, then fails the run. Relock
by hand and read the whole diff. An action release that replaces an entry keyed by
its own commit, such as the actions another action pulls in, is such a change.

The report issue is found by a hidden marker line that names the base branch, so
renaming it does not detach it and a closed issue is never reopened: a run that
finds drift after you closed the issue opens a new one. A later run that finds the
same drift updates the issue body, and posts a comment when the set of entries
changed, because a body edit notifies nobody. A new issue is assigned to the login
in the optional repository variable `ACTIONS_RELOCK_ASSIGNEE` or, when it is
unset, to the repository owner, only when GitHub lists that login as assignable;
otherwise the run warns and leaves the issue unassigned. An update never assigns
again. Runs are serialised, which makes a duplicate issue unlikely, and the script
updates the newest of several matches and closes all of them when nothing moved.

GitHub can delay a scheduled run or drop it without a trace, and disables the
schedule of a public repository after 60 days without activity in it, so a
week without an issue is not proof that nothing moved. Dispatch the workflow
after a long quiet period.

### Reading a Lockfile Diff

A lockfile diff is a change to the commits that CI runs, so read it before it
merges, whatever opened it: a Dependabot pull request, a relock pull request or a
hand run that follows a report issue.

- Check that `gh actions-lock --verify` passes and that the entries were generated,
  never edited by hand.
- Open the upstream comparison of each changed commit, which the report issue and
  the relock pull request list, and read what the advance changes in the action's
  handling of secrets, tokens, network access and downloads, and its new
  dependencies. A tag that stays the same is not a reason to skip it.
- Read the direction of each comparison too: a tag moved back to an older commit
  appears as an ordinary change, and `--verify` does not flag it.
- Call out by name in the review each action that REVIEW.md's supply-chain rule
  names, and every action it pulls in, which the lockfile lists as a transitive
  entry. A change to how one of them handles a secret, token or signature goes to
  the maintainer before it merges.

[REVIEW.md](../../REVIEW.md#public-repository-safety-lenses) holds the rule a
reviewer applies.

### The Optional Relock Token

The baseline needs no secret. GitHub says writing the lockfile needs the
`workflow` OAuth scope
([GitHub](https://docs.github.com/en/actions/how-tos/administer/enforce-workflow-lockfiles)),
and the job token `GITHUB_TOKEN` is expected not to have a `workflows`
permission, which this repository has not tried. That is why `report` writes an
issue and not a pull request. With a repository
secret named `ACTIONS_RELOCK_GITHUB_TOKEN`, `propose` also force-pushes
`noissue-actions-relock` and opens or updates one pull request from it. Without
the secret the job ends successfully and changes nothing. No token exists today,
and nothing in the workflow requires one.

Create it only as a fine-grained personal access token, limited to this
repository and given an expiry. It is expected to need read and write access to
Contents, Pull requests and Workflows, with Metadata read, which GitHub adds. That
set is the one the push and the pull request call for, not yet tried here. Know
what it reaches before creating it:

- **It is a repository secret, not an Environment secret.** This repository allows
  an Environment only on the two release signing jobs, so no job-level approval
  stands between the secret and a run.
- **A run on another branch could read it.** A person with write access can
  dispatch the workflow from a branch whose copy of `actions-relock.yaml` has been
  edited to print the secret, and the ruleset on `main` blocks only deletion and
  force pushes, so the token could also push to `main`. The token's scope is
  therefore the whole of what the secret can do, and the maintainer decides
  whether the weekly pull request is worth it.
- **Rotation.** An expired or revoked token makes `propose` fail; the report issue
  then says that the automatic pull request failed and gives the local steps. Rotate
  by creating a new token with the same scope and replacing the secret. Delete the
  secret to return to issues only.

### What the Run Has Shown

A probe ran the workflow on GitHub before it merged. The probe was a copy that
starts on a push to a throwaway branch, with `jdx/mise-action@v5` locked to an
earlier release's commit
([run](https://github.com/axross/runners/actions/runs/50219300289),
[record](https://github.com/axross/runners/pull/353#issuecomment-7829440597)).
Every job read the lockfile, and the `$/` composite actions sourced their sibling
files. With no token set, `propose` proposed nothing. `report` opened one issue
that named the moved entry, with its comparison link, and assigned it to the
maintainer. The first dispatched and scheduled runs on `main` are to be recorded on
[issue 343](https://github.com/axross/runners/issues/343). Until then, what this
section says about those runs is the design, not an observation.

## The Require Lockfile Policy

Planned, not active. The plan on [issue 343](https://github.com/axross/runners/issues/343)
creates GitHub's "Require lockfile" Actions policy for this repository after both
parts merge, targeting `.github/workflows/*.yaml` and `.github/workflows/*.yml`,
directly as active, because the evaluate mode is not available on this plan. Until
that issue records the policy as active, with its id, nothing blocks a run and this
section describes what is expected.

- **A blocked run.** GitHub's
  [documentation](https://docs.github.com/en/actions/how-tos/administer/control-workflow-execution)
  says the policy blocks the runs of targeted workflows that are not onboarded to
  the lockfile. Such a run is expected to end as a start failure with no jobs and no
  reason in the run. Settings, Actions, Policies, Policy insights lists the blocked
  runs. This has not been observed here.
- **A branch that is not updated past the change that locked the workflows** has no
  entry for them, or no lockfile at all, so its runs are blocked. Merge `main` into
  it, as [Branches and Merging](../agent-work/branches.md#branches-and-merging)
  asks, and run `gh actions-lock --verify`.
- **A workflow added without its lockfile entry** is blocked, so add the entry in
  the same change, as [Add an Action](#add-an-action) says.
- **Dependabot's update runs** have no workflow file, so the two path patterns should
  not match them, but GitHub does not document it. Whether the policy blocks them is
  unconfirmed until the first Dependabot GitHub Actions run after it is active.

**Disabling it** is the maintainer's. A policy that blocks a valid workflow is turned
off in Settings, Actions, Policies, by setting its enforcement to disabled or by
deleting it, or through GitHub's
[REST API for Actions policies](https://docs.github.com/en/rest/actions) by
updating it to disabled or deleting it. The issue that records its creation holds
the policy's id.

## What the Lockfile Does Not Protect

- **A moved tag is reported only by the weekly relock.** The lockfile keeps the
  locked commit running until someone re-locks, and `--verify` does not compare a
  tag with its lock, so a tag that was repointed stays unseen until the next
  [Actions Relock](#actions-relock) run, which can be a week away.
- **The locked commit is the reviewed one only if someone reads it.** A re-lock
  puts whatever the tag points to into the diff, and the diff is read through the
  upstream comparison.
- **A relock never raises a major version.** It follows a tag to its newest commit
  and stops there, so a new major of an action is a bump by hand or by Dependabot,
  and the references inside composite actions need the
  [manual check](#check-the-references-inside-composite-actions).
- **A report can be late or missing.** GitHub delays and drops scheduled runs, and
  a failed relock writes no issue.
- **What an action fetches while it runs** is outside the lockfile: the review
  plugin that
  [Claude CI](./dependency-pins.md#claude-ci-dependency-exceptions) installs at
  runtime, the tools `jdx/mise-action` installs, and any download an action makes.
- **A reusable workflow of another repository**, a `docker://` image and a
  downloaded executable are not recorded; the commit-SHA, image digest and checksum rules of
  [Pinning Convention](./dependency-pins.md#pinning-convention) cover them.
- **A local `./` action** is not followed. Its nested actions are neither locked
  nor verified, which is why composite actions here are named with `$/`.
- **Enforcement at run time** rests on GitHub's
  [documentation](https://docs.github.com/en/actions/concepts/security/workflow-dependency-lockfiles),
  which says the locked commit is what runs. Every job of the first runs printed
  "Using locked action versions from the workflow's lockfile" in its "Set up job"
  step, on hosted Linux, Windows, macOS and arm64 runners
  ([record](https://github.com/axross/runners/pull/344#issuecomment-7826105008)).
  A reference with no entry kept its workflow from starting
  ([record](https://github.com/axross/runners/issues/343#issuecomment-7826130075)).
  No run here has shown what runs after a tag moves.
