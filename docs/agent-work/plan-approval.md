---
type: Procedure
title: Plan and approve a change
description: Record the plan in its tracking issue, identify the approved revision and handle approval, changed scope and visual rounds.
---

# Plan and approve a change

## Before a plan or edit

A new change starts in a tracking issue. An existing change resumes from its
recorded state under [Retrieve state on resume](./run-state.md#retrieve-state-on-resume).

**Guidelines:**

- MUST identify the change target and the documents that apply before planning,
  and rebuild an existing delivery's state instead of starting it again.
- MUST find or create the tracking issue before planning or editing, and record
  the plan there before asking for approval. A private plan-mode file does not
  satisfy this gate.
- MUST name the current phase, the tracking issue (or its absence) and the plan
  approval state in the first progress update of a change. Report a value as
  unknown while checking it.
- MUST surface a missing authorization or capability when a required tracking or
  delivery operation cannot be performed. MUST NOT replace a required target or
  gate with an easier one.
- MUST preserve and inspect edits that already exist without the required
  approval, then return to the missing plan or approval. MUST NOT reset them,
  continue dependent edits or claim an earlier approval.
- MUST NOT treat the approval of a merged change as approval of new work.

## The canonical plan

The body of the tracking issue holds the plan. Write it with
`product-requirement-document-authoring` and mark it with the
`<!-- ai-agent -->` comment marker. In a Claude Code cloud session, compose,
check and read back the body under
[GitHub write fidelity](./github-write-fidelity.md#github-write-fidelity-in-claude-code-cloud-sessions),
because the hosted write path can change a stored body.

The plan uses this section order:

1. Summary
2. Todo
3. Background with Assumptions
4. Goals and Non-goals
5. Functional requirements with UI design, System design and Alternatives
   considered
6. Non-functional requirements
7. Acceptance criteria
8. Verification strategy
9. Open questions

Functional requirements with its subsections, and Non-functional requirements,
are conditional.

**Guidelines:**

- MUST give a reason for each omitted conditional section.
- MUST describe outcomes that a beneficiary can observe.
- MUST keep Todo a fixed plain list. It does not track progress.
- MUST write acceptance criteria as plain, observable bullets that cover the
  applicable boundary states.
- MUST keep decided assumptions apart from open questions.
- MUST settle facts by investigation, and [ask the
  maintainer](./maintainer-decisions.md#asking-the-maintainer) about every open
  product, UX, scope, edge case, privacy, security, platform, compatibility,
  persistence or migration choice before approval.
- MUST name the source and scope of a consequential manual handoff, such as a
  merge or acceptance a person reserved, and what ends a conditional wait.
  Reserve an action to a person only when that source assigns it to them.
- MUST designate criteria that need evidence from outside the tree under
  [Out-of-tree acceptance evidence](./acceptance-evidence.md#acceptance-criteria-verified-out-of-tree).
- SHOULD publish evidence gathered to settle a choice outside the canonical
  content, for example in an issue comment.

## Visual rounds

A visual change is settled in one or more rounds. A low-fidelity round settles
regions, layout and hierarchy. A high-fidelity round then settles the concrete
look.

**Guidelines:**

- MUST present two to four distinct options in each round, after
  [plan review](./review-gates.md#plan-review) of the round.
- MUST get the maintainer's approval of each round on its own before opening the
  next. MUST NOT begin implementation until the final round is approved.
- MUST record the approved option against the plan as the design source of
  truth, and link it from the pull request. MUST keep it as an image, because a
  prose description is not the approved design.
- SHOULD publish each round as an artifact the maintainer can view, and follow
  any wireframe or high-fidelity design practice that this project adopts.

A plan with no visual change needs plan approval only.

## Plan identity and approval

The canonical content runs from the first plan section heading through the end
of Open questions. A status block and an archived original description are
outside it. The plan's revision is derived from that content.

**Guidelines:**

- MUST derive an immutable revision from the canonical content, bind approval to
  it, and carry it in every assignment and result the plan governs.
- MUST decode HTML character references before comparing. MUST NOT apply any
  other normalization, such as to whitespace, line endings or case, and MUST NOT
  use an issue's update time as the revision.
- MUST read the stored body byte-faithfully before comparing or rewriting it. A
  degraded read is not evidence that a plan or approval changed or disappeared,
  so distinguish changed content from degraded transport first.
- MUST obtain [plan review](./review-gates.md#plan-review) before presenting a
  new or revised plan. MUST then stop and get the maintainer's approval before
  implementation. A later gate never supplies a missing approval.
- MUST record the plan locator, revision, approval evidence and unresolved
  decisions.
- MUST treat approval, and execution or review results bound to the old
  revision, as stale when the canonical content changes, and stop before editing
  on a mismatch.
- MUST name the revision that a pull request's copy of the acceptance criteria
  came from, and copy the criteria again when the plan changes. A copy that
  names a superseded revision is stale, not evidence of what was approved.

### A bare continuation

A short message such as "continue" approves the plan only when run state already
records `awaiting plan approval` for that exact revision.

**Guidelines:**

- MUST treat a continuation right after an interruption or a reclaimed session,
  with no human decision in between, as a resume signal that approves nothing.
- MUST present the current plan again when the approved revision or the source
  of an approval is uncertain.
- MUST NOT attribute a statement, instruction or approval to a person unless
  they actually wrote it.

## Changes after approval

A clarification explains the approved plan without changing its scope,
acceptance criteria, non-goals, design artifacts or sensitive behavior.
Anything else is a plan revision.

**Guidelines:**

- MUST return to plan review and approval for added scope, preserving existing
  edits.
- MUST pause affected work on a plan revision, collect its actual partial state,
  revise the plan, get fresh approval and issue a fresh assignment.
- MUST read the new approved revision and audit the existing changes before
  implementing it directly.
- MUST NOT use results produced for a superseded plan as current results. Audit
  any work to be reused against the new revision.
- MUST commit only work that stays valid whatever an open decision turns out to
  be. Leave decision-dependent changes uncommitted and name them.

### Amend another approved plan

Approval of an amending plan also approves its write to another approved plan
only when all three of these hold:

- Every replacement block is quoted verbatim.
- The resulting revision is named before approval.
- The current revision was reproduced from stored bytes before the replacement
  was drafted.

If one is missing, MUST get separate approval against the amended plan's own
revision. After writing, MUST fetch the amended plan, derive its revision from
the stored bytes, compare it with the named one and stop on a mismatch.
