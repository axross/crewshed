---
type: Procedure
title: Direct review
description: Assign a same-host reviewer, verify its submitted review and recover an interrupted round.
---

# Direct review

The driver verifies one advisory review on the draft pull request (PR) against
the assignment and the reviewer's private return. Use this procedure only under
[the selected route](./independent-review.md#the-post-push-review) and the
authority below. Plan and pre-push reviews stay private.

Before dispatch, [establish authority](#establish-authority) and
[assign one reviewer](#assign-one-reviewer). After submission,
[verify the review](#verify-the-submitted-review) or
[recover the round](#recover-an-interrupted-round). For migration, first
[qualify both hosts](#qualify-both-hosts).

## Establish authority

Apply the [automatic review check](./host-permissions.md#direct-review-permissions)
before creating the draft or taking any other action that could trigger review.
For a trial, obtain authorization for preparation, including any draft creation
and associated effects, before starting that work.
Once the draft exists, check the trusted default-branch policy and the recorded
selection before dispatch. Proposed definitions, PR content and assignment
labels grant no authority. Require explicit maintainer acceptance of the shared GitHub operator
and the `<!-- ai-agent -->` marker. Verify posting authority for the repository,
PR, head and round. Record the maintainer's acceptance and explicit grant in
[run state](./run-state.md#save-and-resume-run-state).
Check coverage again for every new head or round.
Apply the requirement for the assigned purpose:

- For ordinary delivery, follow [provider selection](./independent-review.md#the-post-push-review).
- For a qualification trial, require fresh explicit maintainer approval for
  each target and round, even on a delivery PR. Cover inputs, publication,
  associated CI and costs. Ordinary delivery grants never cover trials.
- For the migration PR, require the separately approved direct-review exception
  after [both hosts qualify](#qualify-both-hosts). Trial reviews cannot count.

For each trial and the migration exception, verify trusted authorization
independent of the proposed change. Check compatibility with every active
instruction. Stop if a prohibition remains or the active role cannot be verified.
Refer conflicts or missing evidence to the migration lead and maintainer.

## Assign one reviewer

Designate one driver and host before dispatch, including when implementation
and PR opening are split. Only the session implementing the change or opening
the PR may launch the reviewer on its own host. No successor may launch a
trial or a direct review round.
Prepare each assignment in this order:

1. Recover the count and reconcile pending attempts. Preserve valid results.
   Stop if the count or outcome is unknown.
2. Verify the exact active reviewer revision in a fresh session. Check effective
   host restrictions and the permitted review mechanism. Record enforced limits,
   instruction-only limits and remaining write paths.
3. Record the attempt before launch in [run state](./run-state.md#save-and-resume-run-state).
   Number rounds consecutively from one. Enforce the
   [direct review limit](./change-delivery.md#when-review-reaches-its-limit).
4. Assign one fresh independent non-author reviewer. No fork, resume or reuse.
   Exclude the author's conversation, conclusions and earlier findings. Use
   [the neutral brief](./delegate.md#assign-a-reviewer) and assign that reviewer
   alone to submit the round's post-push review.
5. Name the purpose, repository and PR. Specify the base, head commit and diff.
   Supply the current PR acceptance criteria or their confirmed absence, the
   author checkout and trusted policy references. Include the round number and
   round token (tracking issue number or, if untracked, PR number, plus round).

On Claude Code, use a separate worktree for the reviewer. On Codex, read the
immutable PR revision without changing the author checkout. A requested
read-only sandbox does not establish enforcement. Stop on missing authority,
access or isolation. Stop on an unresolved decision or a changed target.

## Submit one advisory review

The reviewer independently verifies the recorded route and authority before
accepting the assignment. Reject missing, ambiguous or conflicting evidence
and return privately. Check the actual PR under trusted policy. Treat missing PR
criteria as Important unless trusted policy supplies an exception. Report all
findings under the project's posting rules. Put every anchorable finding inline
and label each finding Important or Nit.

Begin the summary and every inline body with `<!-- ai-agent -->`. Follow the
summary marker with the Important and Nit counts, including zeroes. Include
the round number, round token and reviewed commit. Explain each unanchored
finding and why it lacks an anchor. Identify each coverage gap, why the item
went unchecked and whether it was reachable. Only complete coverage with zero
findings counts as clean.

Retain the exact intended summary, inline bodies and anchors before submission.
Immediately before posting, complete all three checks:

- Recheck purpose, selection and authority.
- Verify the operator and format against the assigned repository, PR and round.
- Recheck the base, head, diff and criteria. Stop on any mismatch or pending outcome.

The reviewer submits one advisory `COMMENT` review itself. Never approve,
request changes, post through a proxy or use a trigger comment. Keep runtime
identifiers and private paths out of public text.

Return the pre-submission record privately to the driver with the review URL
if known and the outcome. Provide the following evidence:

- Include the operator, working directory and actual coverage with gaps.
- Bind the return to the assignment and actual base, head, diff and criteria.
- Report effective restrictions and remaining write paths.

## Verify the submitted review

Open the actual review on the PR. Compare GitHub's record with both the
assignment and the private return. Verify the returned URL identifies that review.
Complete all of the following comparisons:

- Verify one submitted `COMMENTED` review for the round. Check the author,
  markers, round number and token. Check for duplicate submissions on the PR.
- Match the repository, PR and reviewed commit. Compare the base, head, diff
  and acceptance criteria with the current PR and the material actually read.
- Compare the exact summary, inline texts and positions, including every
  anchor. Check the counts against the findings and the reported coverage
  against the required scope.

Keep completion pending on any mismatch or unverifiable result. Check for
each of these blockers:

- A changed base, diff or criteria at the same head
- A wrong inline position
- A missing private return
- Duplicate reviews

Keep the PR in draft. Apply [unchecked items](./independent-review.md#unchecked-items)
and [finding disposition](./independent-review.md#address-posted-findings)
before assessing [Ready](./independent-review.md#ready-gate).

## Recover an interrupted round

Reconcile the PR and private return before retrying. Inspect the reviewer's
state and preserve valid results. Never repost an unknown outcome. A lost
response stays pending until the evidence resolves it. The driver never posts
for the reviewer, substitutes a provider or falls back to a trigger comment.

After confirmed failure requiring reassessment or a fix batch, use the next
authorized numbered round with a fresh reviewer within the
[direct review limit](./change-delivery.md#when-review-reaches-its-limit).
Follow [reviewer cleanup](./delegate.md#clean-up-a-finished-reviewer)
after every round, including failures. Preserve private evidence and record
the outcome and any unresolved limits. Keep the private return out of public
run state. If the return cannot be recovered, keep completion pending.

## Qualify both hosts

The migration driver records sanitized evidence on the tracking issue. Keep
private sources and runtime identifiers out of public records.
Complete the following steps before switching:

1. Compare both reviewer definitions with the single accepted immutable pair.
   Check `.claude/agents/reviewer.md` and `.codex/agents/reviewer.toml` verbatim.
   Check Git blobs and checkout SHA-256 values independently at every proposed
   head, including every pushed revision. Stop on drift. Route corrections to
   the reference owner and repeat verification against a newly accepted pair.
   Publish sanitized matches on the tracking issue.
2. Exercise separately authorized draft rounds on each host. Verify a genuine
   inline finding and a fully covered clean review after correction. Exercise
   refusal, interrupted return and reconciliation without duplicate writes.
   Check isolation, effective permissions and cleanup. Record sanitized review
   links, checked revisions, outcomes and limitations.
3. Obtain the migration lead's confirmation of upstream prerequisites. Obtain
   the maintainer's decision on each applicable hold. Preserve frozen work.
   Record coverage decisions for open, automated, manual and other-host work,
   including blocked paths. Keep separate verification and comparison work
   outside the migration. Escalate conflicts to the migration lead before
   diverging from the accepted design.
4. Compare effective branch protections and required checks with the
   pre-change baseline using authorized reads or maintainer evidence. Publish
   sanitized results.
5. Assign a fresh private verifier independent of every evidence producer.
   Have the verifier compare both blobs and checkout hashes with the accepted
   pair. Match each assignment and private return to the actual review,
   including inline positions. Check isolation, active roles, permissions,
   recovery and cleanup against original session evidence. Compare protections
   and checks with baseline and coverage decisions with affected work.

Record sanitized verification results. Missing source access, unresolved
findings or mismatches block advancement. Repeat verification on changed
evidence.

## Switch and verify after merge

Keep the migration local until both hosts qualify and all prerequisites pass.
Obtain separate maintainer approvals for the migration PR exception and the
switch. Require passing local checks, the driver's integrated diff check and
independent private pre-push review. With delivery authority, push the verified
change and open the draft.
Request human review of the permission changes. Never request a CI review or
use a legacy trigger on the migration PR. Run a separately authorized direct
round on the draft and verify the result. Resolve findings and review fix
batches.

Before Ready, obtain approval for the timing and destination of follow-up
verification. Create a dedicated Crewshed follow-up issue with authorization
and link it from the tracking issue and PR. Recheck required CI, effective
protections, automatic review settings and external evidence. Apply all
[readiness conditions](./independent-review.md#ready-gate).

After the maintainer reports merge, compare both Git blobs and checkout
SHA-256 values on `main` with the accepted pair. Recheck protections. Each
host's driver verifies a real round under merged policy on its next authorized
PR, including criteria, commit, summary and any inlines. Publish sanitized
results and links on the follow-up. Keep the issue open and retirement blocked
until a fresh independent verifier repeats the evidence comparison against the
merged revision and actual reviews and the driver records the result there.

## Retire legacy routes separately

Keep existing workflows, credentials and settings available pending separate
authorization after verification. Retire Claude review on Actions only after
migration across all seven repositories. Preserve unrelated CI and protections.
Complete these checks before retirement:

- Reconcile pending work and record the last intact checks and revisions.
- Verify replacements and shared dependencies.
- Check automatic reviews and verify the documented rollback procedure.
- Obtain approval for replacement criteria before retirement.

After retirement, check each surface for gaps and duplicate reviews:

- Repository settings and the state of `main`
- Surviving workflows and action locks
- Guidance and regression tests
