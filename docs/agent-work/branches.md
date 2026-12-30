---
type: Convention
title: Branch naming and merging
description: Choose a working branch, preserve published history and handle a nonconforming pull request head.
---

# Branch naming and merging

## Branches and Merging

Branch names identify the source of the change rather than the agent host.
Work MUST use one of these forms:

- `issue-<issue number>-<short description>` when a source or execution-plan
  issue exists, including a tracking issue used by the change loop. Use that
  issue's number, not the pull request's number.
- `noissue-<short description>` when no source issue exists, for an unplanned
  change without an issue-backed plan.

The short description summarizes the change, for example
`issue-123-fix-runner-label` or `noissue-fix-readme-typo`. The `noissue-` form
does not exempt a change from applicable tracking, plan-approval, or review
requirements; agent changes still follow [The Change Loop](./change-delivery.md#the-change-loop).

Compliance follows the current issue state, not the issue state at branch
creation. If a source or execution-plan issue is created later for a
`noissue-` change, work MUST use `issue-<issue number>-<short description>`
from that point, including when recovery creates a tracking issue.

**Guidelines:**

- MUST work on a topic branch.
- MUST NOT push to the default branch.
- MUST NOT require a delegated actor to share a checkout, use a separate
  worktree or follow another branch prefix unless a project document or the
  assignment requires it. Commits are delivered as the [delegation
  matrix](./delegate.md#delegation-matrix) says unless the assignment says
  otherwise.
- MUST leave merging to the maintainer. No gate, grant or ready state authorizes
  a merge.

Ready ends the run; [release](./run-state.md#release-local-resources) is a later,
separate entry. An existing pull request whose head does not follow this naming rule can still receive
post-push review, but an agent MUST NOT push fixes to that head. Recovery
stops before the first such push and asks the maintainer to choose a compliant
delivery target; it does not silently replace the pull request or exempt the
branch from this rule. An agent MUST NOT rename the branch automatically.

A host can restrict a session to pushing only a branch it assigns, as a Claude
Code cloud session can. When the assigned branch does not follow this naming
rule and the session cannot push a compliant one, the run MUST surface that at
the plan gate and push only on the maintainer's explicit exception for that run,
recorded in run state; without it, the run stops before the first push and
reports delivery as blocked.

When the base branch moves and a topic branch conflicts, merge the current base
into the topic branch and record any resolution in a new commit. Do not rebase,
amend, reset away, or force-push published history as conflict recovery. The run
MUST restore mergeability this way before the pull request is ready.

**Guidelines:**

- MUST resolve mechanical conflicts within the approved scope, including
  adjacent edits and reproducible generated files. Return competing intentions to
  the maintainer when reconciling them needs a product or architecture judgment.
- MUST rerun the checks of every surface that the merge or resolution touched,
  and record the results.
- MUST treat a resolution with any hand-edited hunk as a fix batch, which needs
  a [fresh post-push review](./independent-review.md#the-post-push-review). No
  earlier review covered those edits.
- For direct review and qualification trials, MUST apply the
  [Ready gate](./independent-review.md#ready-gate) to every base update,
  including a clean merge. The verification-only exception below applies
  only to other routes.
- On those other routes, MUST treat a clean base merge, or one resolved only
  by regenerating files such as a lockfile, as needing the checks again but
  no review round.
- On those other routes, a concurrent base update that the selected provider
  and project accept invalidates no review or grant.
