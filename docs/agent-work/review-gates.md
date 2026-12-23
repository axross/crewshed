---
type: Policy
title: Reviews, private findings and dismissal
description: Run plan review and pre-push review with a fresh reviewer, and decide who may dismiss or defer a finding.
---

# Reviews, private findings and dismissal

## Review terms

Three reviews cover a change.

| Review           | What it reviews                                                                                               | Where its findings go                                         | What waits for it                                                                                                         |
| ---------------- | ------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------- |
| Plan review      | Every deliverable before plan approval: investigation conclusions, plans and design options                   | Back to the author, privately                                 | Relying on a conclusion, asking for a visual selection, asking for plan approval, and dependent work on a selected output |
| Pre-push review  | The initial implementation, after it is verified and before the first `git push`, and only then               | Back to the driver, privately                                 | The first push and the draft pull request                                                                                 |
| Post-push review | The pull request after it is opened. See [the post-push review](./independent-review.md#the-post-push-review) | The reviewer or review service posts them on the pull request | [Ready](./independent-review.md#ready-gate)                                                                               |

The **driver** is the actor responsible for advancing the change. Round counts
and limits are in
[When review reaches its limit](./change-delivery.md#when-review-reaches-its-limit).
Older records use other terms: "phase-deliverable review" means plan review,
"advisory pre-flight" means pre-push review, and "independent review" or
"external review" means post-push review.

**Guidelines:**

- MUST use a fresh reviewer for each round that is not the author, not a fork of
  the author's session and not resumed.
- MUST NOT let one review satisfy another review's gate.
- MUST follow a route that the maintainer, the project documents or an
  applicable skill selects for a review, and record the route and its grounds in
  [run state](./run-state.md#what-run-state-records). MUST NOT replace an
  unavailable or failed selected route with another one. The gate stays unmet.
- MUST [qualify the reviewer](./delegate.md#qualify-an-assignment) separately at
  each checkpoint. An earlier actor's availability proves nothing later.
- MUST review a stable target with no competing writer.
- MUST ask a private reviewer for defects and missing requirements backed by
  evidence, not for agreement or a number of findings.
- MUST treat review as advice. The author keeps responsibility for the result.

## Plan review

Plan review happens before reliance, so that a costly choice is checked before
implementation builds on it.

**Guidelines:**

- MUST obtain review before accepting an investigation conclusion for planning,
  presenting a plan for approval, presenting a visual round for selection, or
  passing a selected output to dependent work.
- MUST give the reviewer the original task, settled constraints and criteria,
  the exact current revision and the needed evidence, with visual designs as
  images. MUST NOT give it the author's completion claims, earlier findings or
  dispositions.
- MUST reuse a result that still covers identical material, and review changed
  material again within the remaining rounds.
- MUST advance only a current revision that has a complete review and no
  unresolved findings. Plan review has no exception for Minor or Nit fixes: a
  corrected deliverable needs a fresh round, or the maintainer's
  [decision at the limit](./change-delivery.md#when-review-reaches-its-limit).
- MUST return the output and the review gap, and hold dependent work, when
  required review is unavailable.

### Review outside the change loop

An investigation conclusion, plan, design option set or requested draft that is
not part of a change also gets this review before it is handed over or used by
dependent work.

**Guidelines:**

- MUST limit such a review to **three rounds** per deliverable, with no
  extension. Renaming, delegating or resuming does not reset the count.
- MUST keep the deliverable's revision, the rounds used, the findings, the
  responses and the coverage limits in the work's permitted record.
- MUST, at that limit without convergence or with no eligible reviewer, disclose
  the latest artifact, coverage, concerns and unreviewed corrections, and hold
  dependent work.
- MUST NOT apply this to routine updates, clarification questions, verbatim
  retrieval, private scratch work, ordinary review findings or responses to
  them.

## Pre-push review

Pre-push review follows every verified initial implementation, before the first
push, whoever implemented it. Later pushes before the pull request opens start
no review. Post-push review starts when the pull request opens.

**Guidelines:**

- MUST give the reviewer what
  [the pre-push assignment](./delegate.md#assign-a-reviewer) lists, with a
  stable target and no competing writer.
- MUST review correctness against the approved criteria, maintainability,
  security and test coverage, with the severities Critical, Major, Minor and Nit.
- MUST review again after every fix batch, with a fresh reviewer, within the
  round limit. A plan change abandons the current round.
- MUST report the result as private, with only partial independence: the review
  shares the author's workspace, and only the driver can report that it never
  ran. MUST NOT present it, or the driver's own check, as post-push review.
- MUST finish without asking the maintainer once every finding has a terminal
  state and the review covers the verified revision. In the last round only,
  that coverage may leave out verified Minor or Nit fixes recorded as findings.
  Post-push review covers them. An unreviewed Critical or Major fix needs the
  maintainer's [decision at the limit](./change-delivery.md#when-review-reaches-its-limit).
- MUST follow
  [the draft-delivery exception](./change-delivery.md#deliver-a-draft-when-pre-push-review-is-unavailable)
  when no reviewer qualifies, and record the gap. It is not a clean review.

## Findings and dismissal

Keep each private finding's ID, severity, citation, claim, suggested fix,
disposition and reason. [Run state](./run-state.md#what-run-state-records) limits
what of this is stored.

**Guidelines:**

- MUST keep every finding's ID, severity and citation, without omission or
  regrading.
- MUST give every pre-push finding one terminal state before the draft pull
  request: **fixed**, with its commit; **dismissed**; or **deferred**.
- MUST assess the observation, the claimed cause and the suggested fix
  separately. A different remedy is allowed. A remedy that changes approved
  scope returns to [plan approval](./plan-approval.md#changes-after-approval).
- MUST treat rejecting a finding as wrong or unsupported as dismissing it.
- MUST NOT leave a finding unaddressed on the ground that an earlier or a later
  review exists.

Who may dismiss a finding depends on the review and the severity:

| Finding                                               | Who may dismiss it                                                                                                                     |
| ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------- |
| Minor or Nit from a private review (plan or pre-push) | The driver, with a recorded reason                                                                                                     |
| Critical or Major from a private review               | The maintainer, with a recorded reason                                                                                                 |
| Any posted finding, whatever its severity             | The maintainer, with the decision's scope and reason recorded under [posted findings](./independent-review.md#address-posted-findings) |

Only the maintainer defers a finding. **Deferred** applies only when the
maintainer, at the round limit, knowingly declines a fix. The driver never marks
a finding deferred itself.

### Hand off deferred findings

A deferral ends pre-push review and leaves a risk that the maintainer must be
able to read.

**Guidelines:**

- MUST keep for each deferred finding its ID, severity, citation, claim,
  suggested fix, disposition, reason and evidence, with the review round, the
  reviewed revision and the evidence of the maintainer's decision.
- MUST make that record accessible to the maintainer and label it as handoff
  evidence. MUST NOT give it to a later reviewer as input.
- MUST keep delivery incomplete when the record cannot be saved or published,
  and keep the full findings in the current handoff.
- MUST report a record lost in an interruption as unavailable. MUST NOT
  reconstruct it, and the gap permits no extra review round.
