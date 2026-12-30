---
type: Procedure
title: Direct review
description: Assign a same-host reviewer, verify its submitted review and recover an interrupted round.
---

# Direct review

The main agent (the driver) verifies the reviewer's own advisory review on
the draft pull request (PR). Use this procedure only when
[direct review is selected](./independent-review.md#the-post-push-review).

## Establish authority

Before any action that could trigger automatic review, apply the
[automatic review check](./host-permissions.md#direct-review-permissions).

Require a separately approved exception for the migration PR. Trials need
separate maintainer approval. Never request CI review or use a comment trigger,
including on the migration PR.

Before dispatch, verify the recorded route and posting authority for the
assigned PR under trusted default-branch policy. Apply existing grants
within their scope. The maintainer accepts the shared operator and marker.
Neither that acceptance nor a proposed rule grants posting authority.

Verify the active reviewer definition and host restrictions before dispatch.
If either conflicts with this procedure, block dispatch and report the conflict
to the migration lead. Missing authority, uncertain isolation, an incompatible
active definition or a changed target blocks posting.

## Assign one reviewer

The main agent delegates implementation, tests and fixes to an implementer.
The implementer returns local changes and never publishes.
The main agent pushes and opens the draft when authorized.

Only the main agent starts one fresh independent reviewer on the same host
for each round. The implementer and reviewer are peers. Neither starts the
other.

Reconcile pending attempts. Use the [project review budget](./change-delivery.md#when-review-reaches-its-limit)
and explicit extensions. Record the attempt before launch in
[run state](./run-state.md#save-and-resume-run-state).

Give the reviewer a [neutral brief](./delegate.md#assign-a-reviewer) naming
the repository, PR and current head. Supply the diff and the **Acceptance
criteria** section of the current PR body. If the section is missing, tell the
reviewer. Supply the trusted review rules separately. Assign only that
reviewer to submit the review. Exclude the author's conversation and earlier
verdicts. Never fork, resume or reuse a reviewer.

Verify isolation and the permitted posting mechanism. On Claude Code use a
separate worktree. On Codex inspect immutable PR material without writing to
the checkout. A sandbox request alone proves no restriction.

## Submit one advisory review

The reviewer checks the current change against trusted project rules. Verify
authority and the assigned target before accepting and again before posting.
Return privately on missing access, an unresolved decision or a pending outcome.
Report a missing **Acceptance criteria** section as a finding under `REVIEW.md`.

The reviewer submits one advisory `COMMENT` review itself on the assigned PR.
Never approve, request changes, merge or post through a proxy.
Begin the summary and every inline body with `<!-- ai-agent -->`.
Post findings inline where possible. Label each finding Important or Nit.
The summary identifies the reviewed commit and any coverage gaps. Explain
unanchored findings and why each gap arose. Report a clean result only for
complete coverage with zero findings. Return the review URL and outcome to
the main agent.

## Verify the submitted review

The main agent opens the submitted review by URL on the actual PR. Match
the author, reviewed commit and content to the assignment. Confirm the
reviewed commit matches the current PR head. Check the `COMMENTED` state,
markers and any duplicate submissions. Verify the summary and inline findings
against the PR diff and acceptance criteria. Check reported coverage against
the required scope, even for a clean review.

Record the outcome, URL, reviewed commit and verification in run state.
Keep the draft pending on a mismatch or incomplete evidence. Apply
[unchecked items](./independent-review.md#unchecked-items) and
[finding disposition](./independent-review.md#address-posted-findings).
Delegate fixes to the implementer and start a fresh reviewer when required.

## Recover an interrupted round

Check GitHub before any retry. If the reply was lost, find the review on the
PR and verify it against the recorded attempt. An unknown outcome stays
pending without reposting. After a confirmed failure, use a fresh reviewer
for any required retry within the project budget and applicable grants.
Follow [reviewer cleanup](./delegate.md#clean-up-a-finished-reviewer) after
each round, including failures.

## Switch and verify after merge

At every proposed head, including pushed revisions, compare the Git blobs
and checkout SHA-256 values of both reviewer definitions with the accepted
pair. Stop on drift. Publish sanitized matches on the tracking issue.

On the migration PR, link the verified review and commit in the acceptance
criteria. Before Ready, obtain maintainer approval for the timing and
destination of post-merge verification. Link the dedicated follow-up issue
from the PR and tracking issue. Apply the
[Ready gate](./independent-review.md#ready-gate).

Keep ordinary coverage until the approved switch. Before switching, obtain
the migration lead's prerequisite confirmation and the maintainer's decisions
on holds and coverage, including blocked work. Keep frozen work separate.
Each host's main agent verifies authorized inline and clean rounds, isolation,
recovery and cleanup. Compare effective branch protections and required checks
with baseline. Record sanitized evidence and independent verification on the
tracking issue. Require separate maintainer approval for the switch.

After the maintainer reports integration, recheck the pair and protections on
`main`. Each host's main agent links a verified review from its next
authorized PR on the follow-up issue. Keep legacy workflows, credentials and
settings available until migration is complete, independent verification
passes and the maintainer separately approves retirement.
