---
type: Procedure
title: Direct review
description: Assign a same-host reviewer, verify its submitted review and recover an interrupted round.
---

# Direct review

The main agent (the driver) assigns a reviewer on the same host.
The driver verifies the reviewer's own advisory review on the draft pull
request (PR). The driver also recovers interrupted rounds.

Use this procedure only when trusted default-branch policy
[selects direct review](./independent-review.md#the-post-push-review).
Confirm the recorded route and [applicable grants](./host-permissions.md#operation-grants)
before acting. Legacy reviews and Amp use their own procedures.

Before adoption, this procedure covers only authorized trials and the
approved migration exception. For the migration PR, start
[migration checks](#check-the-migration-before-ready-and-after-merge)
at the first proposed head, before the draft exists. Continue through
post-merge verification.

## Establish authority

Before any action that could trigger automatic review, apply the
[automatic review check](./host-permissions.md#direct-review-permissions).

Require a separately approved exception for the migration PR. Trials need
separate maintainer approval. Never request CI review or use a comment trigger,
including on the migration PR.

Before dispatch, verify the recorded route and posting authority for the
assigned PR under trusted default-branch policy. Apply existing grants
within their scope.

The maintainer accepts that agents can use the same authenticated GitHub
operator account. The maintainer also accepts the [agent marker](../../.claude/skills/github-operation/references/identity-and-targets.md#attribute-comments-without-inventing-a-bot).
Neither that acceptance nor a proposed rule grants posting authority.

Verify the active reviewer definition and host restrictions before dispatch.
If either conflicts with this procedure, block dispatch and report the conflict
to the migration lead.

Each of these conditions blocks posting:

- Missing authority.
- Uncertain isolation.
- An incompatible active definition.
- A changed target.

## Assign one reviewer

For an agent-authored change, the main agent delegates implementation and
tests to an implementer. For a [manual change](./change-delivery.md#working-without-an-agent),
the author implements the change and runs the checks. The maintainer
designates the main agent for the handoff before the draft opens.

On either route, the main agent delegates fixes to an implementer.
The implementer returns local changes and never publishes.
The main agent pushes and opens the draft when authorized.

Only the main agent starts one fresh independent reviewer on the same host
for each round. The implementer and reviewer are peers. Neither starts the
other.

Reconcile pending attempts. Use the [project review budget](./change-delivery.md#when-review-reaches-its-limit)
and explicit extensions. Record the attempt before launch in
[run state](./run-state.md#save-and-resume-run-state).

Give the reviewer a [neutral brief](./delegate.md#assign-a-reviewer) with these inputs:

- The repository and PR.
- The current head and diff.
- The **Acceptance criteria** section of the current PR body.
- The trusted review rules, separate from the PR criteria.
- The author's checkout path for Claude Code reviews.

If the **Acceptance criteria** section is missing, tell the reviewer.
On Claude Code, give the reviewer the author's checkout path privately
so the reviewer can verify that its worktree is separate.

Assign only that reviewer to submit the review. Exclude the author's
conversation and earlier verdicts. Never fork or resume a reviewer.
Never reuse a reviewer.

Verify isolation and the permitted posting mechanism. On Claude Code use a
separate worktree. On Codex inspect immutable PR material without writing to
the checkout. A sandbox request alone proves no restriction.

## Submit one advisory review

The reviewer checks the current change against trusted project rules. Verify
authority and the assigned target before accepting and again before posting.
Report a missing **Acceptance criteria** section as a finding under `REVIEW.md`.

Return privately if any of these conditions holds:

- Required access is missing.
- A decision remains unresolved.
- A review submission for this assignment is pending or its outcome is unverified.

The reviewer submits one advisory `COMMENT` review itself on the assigned PR.
The reviewer must never take these actions:

- Approve the PR.
- Request changes.
- Merge the PR.
- Post through a proxy.

Begin the summary and every inline body with `<!-- ai-agent -->`.
Post findings inline where possible. Label each finding Important or Nit.
The summary identifies the reviewed commit and any coverage gaps. Explain
unanchored findings and why each gap arose. Report a clean result only for
complete coverage with zero findings.

Return these details privately to the main agent:

- The review URL, if known.
- The commit you reviewed.
- The actual publishing account, if known.
- The outcome, including any failure or uncertainty.
- The coverage and any gaps.

## Verify the submitted review

The marker identifies agent output. Neither the marker nor the shared account
identifies the assigned reviewer. The main agent therefore checks the posted
review against the independent reviewer's assignment.

For each submission, the main agent opens the review by URL on the actual PR.
Initial verification always requires the current PR head.
The main agent verifies the review as follows:

- Match the author to the assignment.
- Match the reviewed commit to the assignment and current PR head.
- Match the content to the assignment.
- Confirm the `COMMENTED` state.
- Check the summary and inline markers.
- Check for duplicate submissions.
- Verify the summary and inline findings against the PR diff and acceptance
  criteria.
- Check reported coverage against the required scope, even for a clean review.

Record these details in run state:

- The outcome.
- The review URL.
- The reviewed commit.
- The verification result.

Keep the draft pending on a mismatch or incomplete evidence. Apply
[unchecked items](./independent-review.md#unchecked-items) and
[finding disposition](./independent-review.md#address-posted-findings).
Delegate fixes to the implementer. Start a fresh reviewer when required.

For a decision at the post-push review limit, apply the [Ready gate](./independent-review.md#ready-gate).

## Recover an interrupted round

Check GitHub before any retry. If the reply was lost, find the review on the
PR and verify it against the recorded attempt. An unknown outcome stays
pending without reposting. After a confirmed failure, use a fresh reviewer
for any required retry within the project budget and applicable grants.
Follow [reviewer cleanup](./delegate.md#clean-up-a-finished-reviewer) after
each round, including failures.

<a id="switch-and-verify-after-merge"></a>

## Check the migration before Ready and after merge

At every proposed head, including pushed revisions, compare the Git blobs
and checkout SHA-256 values of both reviewer definitions with the accepted
pair. Stop on drift. Publish sanitized matches on the tracking issue.

On the migration PR, link the verified review and commit in the acceptance
criteria. Before Ready, obtain maintainer approval for the timing and
destination of post-merge verification. Link the dedicated follow-up issue
from the PR and tracking issue. Apply the
[Ready gate](./independent-review.md#ready-gate).

Keep ordinary coverage until the approved switch. The [approved migration plan](https://github.com/axross/crewshed/issues/434)
sets the scope of the switch. Frozen work means tasks placed on hold for the
migration. Leave those tasks with their current owners. Preserve their
resources and evidence.

Before switching, the main agent obtains the migration lead's confirmation
that the plan's prerequisites are met. The main agent checks that confirmation
against the evidence on the tracking issue. The main agent also verifies the
maintainer's decisions on holds and coverage, including blocked work.
Hold the switch if any prerequisite or decision is unknown.

Each host's main agent verifies the following:

- An authorized round with inline findings.
- An authorized clean round.
- Reviewer isolation.
- Recovery.
- Cleanup.

Compare effective branch protections and required checks with baseline.
Record sanitized evidence and independent verification on the tracking issue.
Require separate maintainer approval for the switch.

After the maintainer reports integration, recheck the pair and protections on
`main`. Each host's main agent links a verified review from its next
authorized PR on the follow-up issue.

Keep the following available pending retirement:

- Legacy review workflows.
- Their credentials.
- Their settings.

Retirement requires all of these conditions:

- Migration is complete.
- Independent verification passes.
- The maintainer separately approves retirement.
