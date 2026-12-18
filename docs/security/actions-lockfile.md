---
type: Procedure
title: "Locking the actions that workflows run"
description: "Name an action by a major tag, record its commit in the lockfile, and add, bump, re-lock and verify it."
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

A tag keeps its name when its commit moves. Re-lock to follow it:

```sh
gh actions-lock --relock --no-onboard --no-narrow
```

`--no-onboard` refuses to add a workflow or action nobody locked, so the command
changes commits only. Read each changed commit through its upstream comparison, as
[REVIEW.md](../../REVIEW.md#public-repository-safety-lenses) asks of a reviewer, before committing it.

## Bump the Verify Action

`github/gh-actions-lock` is written in more than one place, and the extension's
pin and the verify action's tag move together. Change all of these:

- the `gh extension install` command above, and install the new version locally;
- the `uses:` line of
  [`.github/actions/verify-actions-lock/action.yml`](../../.github/actions/verify-actions-lock/action.yml);
- `DOCUMENTED_FULL_TAGS` in
  [`.github/scripts/action-references.mjs`](../../.github/scripts/action-references.mjs),
  the one place the reference rule names the full tag, which the checks and
  their tests read;
- the full tag named in [Action References](#action-references).

Then re-lock, as for any bump. Whether Dependabot follows the full `verify/` tag
form is not confirmed, so the bump is by hand.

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

## What the Lockfile Does Not Protect

- **A moved tag is not reported.** The lockfile keeps the locked commit running
  until someone re-locks; nothing here compares a tag with its lock, so a tag that
  was repointed stays unseen until the next re-lock shows it in a diff.
- **The locked commit is the reviewed one only if someone reads it.** A re-lock
  puts whatever the tag points to into the diff, and the diff is read through the
  upstream comparison.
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
  which says the locked commit is what runs. A runner is expected to print "Using
  locked action versions from the workflow's lockfile" in the job log's "Set up job"
  step on every runner type; the first runs of this change record whether hosted
  Linux, Windows and macOS runners do.
