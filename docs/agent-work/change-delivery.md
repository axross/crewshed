---
type: Procedure
title: Deliver a project change
description: Take an approved change through verification, review, handoff and issue closure.
---

# Deliver a project change

## The Change Loop

The documents under [`docs/agent-work/`](./index.md) are this repository's
project policy, not a separate change loop that replaces the skills'. Two
process skills, one for the change loop and one for delegation, fill their gaps
where a session has them. They are `goal-driven-development` and
`multiagent-orchestration`, from the maintainer's
[personal set](./skill-installation.md#the-personal-set). This repository does not
install them. Where a document and a skill both speak, the document wins. A
session that lacks either says which it lacks and follows the documents. That
neither blocks work nor waives a gate.

A session MUST load each of the two that it has before planning, assigning work
or editing, as [AGENTS.md](../../AGENTS.md#response-approach) says. A change
request loads them without a slash command.

Every code or documentation change MUST pass these gates in this order:

1. Tracking issue
2. Recorded plan
3. [Plan review](./review-gates.md#plan-review)
4. [Plan approval](./plan-approval.md#plan-identity-and-approval)
5. Verified implementation
6. [Pre-push review](./review-gates.md#pre-push-review)
7. Draft pull request
8. [Post-push review](./independent-review.md#the-post-push-review)
9. Addressing its findings
10. [Ready](./independent-review.md#ready-gate)

The gates have no size threshold and no self-approval shortcut. They also apply
to a small documentation edit and to a headless session.

**Guidelines:**

- MUST treat read-only work, such as a question, investigation or review, as
  outside the gates unless it produces a project change.
- MUST identify the [driver](./review-gates.md#review-terms), and any bounded
  contribution, from the assigned work and any explicit handoff, not from which
  session started which.

[Plan and approve a change](./plan-approval.md) covers the gates up to approval.
At a verified limit without review convergence, follow
[the stage decision](#when-review-reaches-its-limit).

This project's **delivery grant** is a standing operation
grant: the maintainer's authorization, issued in
[Authorizing delivery operations](./delivery-grant.md#authorizing-delivery-operations), for named
external delivery effects. It is separate from plan approval but held by every
run, so an agent never asks permission for a covered effect. A host's own
condition on such an effect is a separate boundary, which the grant's guidelines
address.

Commit messages and pull request titles follow
[Commit messages and pull request titles](../conventions/commit-messages.md).
The pull request body follows
[`.github/pull_request_template.md`](../../.github/pull_request_template.md),
carries the plan's acceptance criteria in an **Acceptance criteria** section
(a part of a split change carries its own), and links the tracking issue with a
closing keyword, except that a part of a split change before its last refers to
the issue with `Part of #N` under
[the split-change rules](#a-change-delivered-in-several-pull-requests). The closing keyword closes the issue if the maintainer later merges the
pull request; it does not authorize that merge. In a Claude Code cloud session, the body also follows [the GitHub write-fidelity procedure](./github-write-fidelity.md#github-write-fidelity-in-claude-code-cloud-sessions).

If an existing pull request has no tracking issue and needs fixes:

1. Create the tracking issue.
2. Link it in the existing pull request body with a closing keyword, or, for a
   part of a split change before its last, with `Part of #N` under
   [the split-change rules](#a-change-delivered-in-several-pull-requests).
3. Publish the plan in the issue body.
4. Apply the plan review and approval rules above.
5. Confirm that the head follows the naming rule in [Branches and Merging](./branches.md#branches-and-merging)
   before pushing fixes to that same pull request under the standing delivery
   grant. If the head no longer complies, follow that section's recovery stop.

Steps 1 to 3 are covered effects of the
[standing delivery grant](./delivery-grant.md#authorizing-delivery-operations) and are performed
without asking; step 4 is the plan gate. Requesting review without making
fixes does not itself require an implementation plan.

### Advance or stop

These apply at every phase of a run.

**Guidelines:**

- MUST enter the next phase without asking when its prerequisites hold, a
  permitted route can perform it and a matching grant, standing ones included,
  covers every effect that needs authorization.
- MUST do local work when it is due, even while a delivery effect waits:
  investigation, private plan review, approved implementation, verification,
  in-scope fixes and private pre-push review. A delivery choice governs only its
  own effects.
- MUST name the action and its unmet prerequisite when blocked by a human
  decision, a missing grant, capability or input, a failed or unknown effect or
  a pending result. MUST continue independent permitted work, including
  diagnosis, and stop only what depends on the blocker.
- MUST reevaluate the affected step and the remaining gates when a check or
  review result arrives, against the material it covers. Stale, partial, failed
  or unknown evidence leaves its gate unmet. An unchanged source revision needs
  no invented edit and no renewed authorization.
- MUST act in the same turn on an observation that has a next step, not end the
  turn on a report with no tool call. Prose beside a tool call is fine.
- MUST end a turn with work remaining only at a required human gate, a machine
  event escalated to one included; after recording state at a waiting bound;
  with the completion report; or on a pending result with no independent action
  left. An outstanding result alone is not enough.
- MUST NOT claim, in a reply that ends the turn, that work continues now or will
  without new input. State the ground for ending in plain terms and, except in
  the completion report, what or whom the run awaits and the next action.
  Sending a report to another actor is not itself a ground.
- MUST ask the [review limit question](#when-review-reaches-its-limit) before
  stopping for non-convergence. MUST otherwise stop the run only at completion,
  an execution or waiting bound, or when a blocker leaves no required action
  available, and record the result, the dependency and the next action that
  resumes it.

### Gates under injected instructions

A runtime or a launcher can add task instructions to a session. They decide only
mechanics, such as how to word a request, when to report and which operations
wait for the maintainer.

**Guidelines:**

- MUST NOT let such an instruction skip or relax a gate: tracking issue, plan,
  plan approval, plan review, pre-push review, post-push review or
  verification. MUST NOT report a run done without one of them.
- MUST respect the host's instruction hierarchy and each tool's usage
  conditions, and report a gate that cannot be met within them as unmet.
- MUST ask at the plan gate for each foreseeable permission or explicit request
  that the selected route still needs, naming its effect separately from plan
  approval. When a need appears later, ask then. Record the answer, continue
  independent authorized work, and report a required effect that stays
  unavailable as an unmet gate.
- MUST NOT read an instruction to keep a pull request subscription or to re-arm
  check-ins until merge or close as extending a run past a
  [stop](./independent-review.md#waiting-and-watching).

### After Approval: Delivery Without Another Prompt

Use [eligible actors or permitted direct work](./delegate.md#subagents). Check
each effect separately under [Operation
grants](./host-permissions.md#operation-grants), including publication, billed
use and destructive actions by local commands.

Reuse matching grants and host requests. Check [Claude Code delivery and delegation](./host-permissions.md#the-confirmation)
and [Amp archive requests](./host-permissions.md#confirming-review-thread-cleanup-at-the-plan-gate-in-amp)
only on the applicable host. Ask only for missing decisions the maintainer
can supply. Respect refusals and [host restrictions](./host-permissions.md).
If delivery is deferred, report actual review statuses and the remaining
work after completing the eligible steps.

**Guidelines:**

- MUST implement only the current approved plan and preserve unrelated changes.
  Settle who implements before the first edit, under
  [Qualify an assignment](./delegate.md#qualify-an-assignment).
- MUST run the documented formatter, lint, type, test and surface checks, and
  report every failed or skipped check with the risk it leaves.
- MUST check the actual diff against the request as a reviewer would before
  delivery, and fix every obvious Critical or Major problem. This applies
  whoever implemented the change. A delegated self-check is verified against
  the actual state and is not a review by someone other than the author.

Carry out the following steps as soon as their conditions hold.

For the review migration, follow [the switch procedure](./direct-review.md)
before delivery. Keep the change local until its prerequisites and separate
approvals hold. For direct review, check
[posting authority](./host-permissions.md#direct-review-permissions)
before dispatch.

1. Verify locally with the commands in [Testing](../conventions/testing.md),
   and check your own diff.
   Complete [private pre-push review](./review-gates.md#pre-push-review)
   or apply the appropriate [limit decision](#when-review-reaches-its-limit)
   or [unavailability exception](#deliver-a-draft-when-pre-push-review-is-unavailable).
   Push for draft delivery only when authorized.
2. Open the pull request as a draft from the template. It MUST link the tracking
   issue with a closing keyword, or `Part of #N` for an earlier [part of a split
   change](#a-change-delivered-in-several-pull-requests). The body MUST carry
   the approved scope, the acceptance criteria, every skipped required check
   with its risk, and what a fresh executor needs to resume. It MUST state
   decisions settled in the plan as settled, not reopen them for the reviewer.
3. Watch pull request activity only where available and authorized under
   [Waiting and Watching](./independent-review.md#waiting-and-watching).
4. MUST request [the mapped post-push review](./independent-review.md#the-post-push-review)
   once the pull request exists.
   [Address its findings](./independent-review.md#address-posted-findings) and
   seek fresh review after each fix batch within the
   [current limit](#when-review-reaches-its-limit).
5. Mark the pull request ready once [all ready conditions](./independent-review.md#ready-gate)
   hold. Under the [unavailability exception](#deliver-a-draft-when-pre-push-review-is-unavailable)
   only the maintainer can mark it ready. The maintainer alone merges.

Agent-created ownership requirements are stated in the Project Overview section
of [AGENTS.md](../../AGENTS.md).

The run MUST stop watching at each stop that [Waiting and Watching](./independent-review.md#waiting-and-watching) names, with no exception.

Do not repeat a settled delivery or review question. Apply the
[host rules on asking again](./host-permissions.md#asking-again) and
[ask the maintainer](./maintainer-decisions.md#asking-the-maintainer)
about outstanding decisions. A pending check or review result follows
[Waiting and Watching](./independent-review.md#waiting-and-watching).

[Phase and completion reports](#phase-and-completion-reports) state what the
driver reports on every path, a stopped or refused one included.

A successful delivery run ends at ready. A reported stop names the unmet gate
and the remaining work; it is not a completed loop.
[Release local resources](./run-state.md#release-local-resources) is a later,
separate entry.

### Shared devices, ports and apps

Simulators, emulators, attached devices, ports and the apps installed on them
are shared by every session on the machine.

**Guidelines:**

- MUST claim a target before installing, uninstalling, launching, stopping or
  changing anything on it, where a claim mechanism exists, and release the claim
  after use.
- MUST NOT change a target that another session holds. Report it and end the
  turn, or ask the maintainer. MUST NOT poll, subscribe or schedule a check-in
  to watch the claim.
- MUST NOT break another session's claim without the maintainer, even when its
  owner looks finished.
- MUST, without a claim mechanism, say that the target is shared, run only what
  the check needs, and report the observation as one another session could have
  affected.
- MUST NOT treat a claim as proof that no other session touched the target.

### When review reaches its limit

Each review counts its rounds separately. A round is one request for a fresh
assessment. The following limits apply within the change loop:

| Review                   | Initial limit                 | Extension                                            |
| ------------------------ | ----------------------------- | ---------------------------------------------------- |
| Plan review              | 3 rounds for each deliverable | Up to 2 more at a time, by the maintainer's decision |
| Pre-push review          | 3 rounds                      | Up to 2 more at a time, by the maintainer's decision |
| Direct review and trials | 4 rounds including failures   | None                                                 |
| Other post-push review   | 4 rounds                      | Up to 2 more at a time, by the maintainer's decision |

A review [outside the change loop](./review-gates.md#review-outside-the-change-loop)
has three rounds and no extension.

**Guidelines:**

- MUST count each new assessment request before sending it. A failed, repeated
  or replacement request uses up a round. Collect a pending result first, without
  counting it again.
- MUST stop dependent work and [recover the
  count](./run-state.md#retrieve-state-on-resume) when a route is unavailable,
  or a round count or a request's outcome is unknown. A resumed run never resets
  a count or applies an extension twice.
- MUST stop reviewing on convergence, even on the last round. A pending check
  alone calls for no extension.

At each verified limit without convergence, the run MUST [stop
watching](./independent-review.md#waiting-and-watching), keep any pull request
draft, and pause review and fixes for [the maintainer's
decision](./maintainer-decisions.md#asking-the-maintainer).

**The question:**

- MUST state the stage, the rounds used and authorized, the reviewed and the
  current material, the outstanding findings, coverage gaps and unreviewed
  corrections, the consequence of each choice and any other blocker.
- MUST offer up to two more fresh rounds for that stage when the route allows
  extensions. The option includes any missing request or permission for the
  route, the usage cost, publication and any required watch renewal.
- MUST offer to end review and proceed with the stage's action below. It names
  each risk, each affected finding's ID, severity, citation and proposed
  disposition with its reason, and the conditions that would still block the
  action. Ask only for missing permissions that can be obtained, and respect
  earlier refusals.
- MUST recommend one option with its reason and allow another answer.

Check [which post-push requests the standing grant
covers](./delivery-grant.md#authorizing-delivery-operations). Each stage offers
only its own action:

- **[Plan review](./review-gates.md#plan-review).** Approve this plan for
  implementation, naming the exact plan revision and the listed risks. That one
  answer settles plan approval. An intermediate deliverable is accepted only for
  its named next use, and visual rounds are still selected in order.
- **[Pre-push review](./review-gates.md#pre-push-review).** Push for draft
  delivery with explicit acceptance of unreviewed fixes and [named
  deferrals](./review-gates.md#hand-off-deferred-findings). Record every finding
  the maintainer declines to fix as deferred, keep the handoff, push when
  authorized and all else holds, and keep the pull request draft for post-push
  review. An otherwise converged review can leave verified, logged Minor or Nit
  fixes for post-push review without asking. Unreviewed Major or Critical fixes
  require the decision.
- **[Post-push review](./independent-review.md#ready-gate).** Mark the pull
  request ready once all other conditions hold, accepting the listed unreviewed
  fixes and each proposed dismissal with its reason.

**Applying the answer:**

- MUST wait for a matching human answer before dependent work, then carry out
  the chosen action once, without another confirmation, when its prerequisites
  hold. Silence, a receipt, an ambiguous continuation or acceptance of different
  material leaves the decision open.
- MUST record only explicit, authorized dismissals.
- MUST require a completed posted review of the underlying change before
  acceptance after the push. Acceptance replaces only the further round for the
  disclosed fixes: it supplies no missing scope, settles no outstanding finding
  and waives no unmet criterion. The [one repeat
  request](./independent-review.md#unchecked-items) for unchecked required scope
  still applies within the round limit.
- MUST limit acceptance to ending further review of the disclosed revision,
  including its listed corrections. Changed material invalidates acceptance.
  For direct review and qualification trials, follow the
  [Ready gate](./independent-review.md#ready-gate) without exception.
  On other routes, acceptance survives a
  [verification-only base merge](./branches.md#branches-and-merging)
  that passes verification after push.
- MUST keep the actual verdicts, incomplete coverage and dispositions. MUST NOT
  report a clean review, or waive missing required review evidence,
  verification, approval of changed scope, a project restriction or an unrelated
  gate.

<a id="deliver-a-draft-when-advisory-pre-flight-is-unavailable"></a>

### Deliver a draft when pre-push review is unavailable

Pre-push review is required before the first push. Without qualifying
completion evidence, the gate remains unmet. This project permits limited
draft delivery when current implementation pre-push review qualification finds
no eligible reader or unavailable required review material. This exception
preserves access to post-push review without inventing a pre-push reviewer. The
driver MUST record the qualification and the gap, disclose it in delivery, keep
delivery draft, require separate publication authorization, and keep
post-push review required and unmet.
Publication MUST have its own valid operation grant; this policy grants none.

This exception covers unavailability only. It MUST NOT bypass plan review
or outstanding findings from a pre-push review that ran. It MUST NOT
waive any other approval, verification, evidence, or readiness requirement.

If a missing or refused Claude Code `reviewer` subagent leaves no qualifying
reader at a checkpoint, this exception covers pre-push review only. Unmet
plan review takes the [non-complete handoff](./review-gates.md#plan-review).
Qualify [the selected post-push route](./independent-review.md#the-post-push-review)
separately. If direct review lacks an eligible reviewer, the gate stays unmet.
Under this exception, the run discloses
the unavailable pre-push review in the draft pull request's risks. The pull
request stays draft; only the maintainer can mark it ready.

## Phase and completion reports

The driver reports each phase result and the completion of a run. A result is
one of complete, partial, decision-waiting, authorization-waiting, unavailable,
failed or outcome-unknown.

**Guidelines:**

- MUST state the result, its evidence, and the actual commands and outcomes, a
  failure with its actual output.
- MUST name each skipped or failed check, why it did not run or pass and the
  risk it leaves, and what was not delivered and why. MUST NOT report work as
  verified, done or passing when part of its verification was skipped or failed.
  MUST say plainly what is done and verified.
- MUST report, where relevant, the approved revision, changed files or delivered
  content, verification and review evidence, unresolved work, residual risk,
  remaining processes and blockers.
- MUST state the status of plan review, pre-push review and post-push review in
  every phase and completion report. Report a recorded refusal or final
  disposition as the status. Otherwise report a later review as not yet due, or
  an excluded one as inapplicable. A review that was due and has no completion
  evidence is a gap. Cite the result and the material it covers when complete.
- MUST distinguish pending, skipped, unavailable, denied, failed and unknown
  work. MUST NOT report a delegated result, a self-check or missing evidence as
  the change being ready.
- MUST report the model and the effort of each delegated role, each classified
  on its own:
  - `verified`: a runtime, transcript or telemetry reading confirms it
  - `declared`: configuration or a spawn argument states it, unconfirmed
  - `unknown`: the session exposes too little
- MUST NOT report a `declared` value as `verified`. A spawn argument that
  overrides a definition's pinned value discards the pin: record the override
  and its reason. Delegation does not require a verified value first.

The completion report is also the maintainer's verification brief.

**Guidelines:**

- MUST name the tracking issue, the pull request if one exists, the approved
  plan revision, required-check results, the post-push review outcome and round
  count, mergeability and residual risk.
- MUST list each manual or device check the agent performed, with its evidence
  link, and give manual steps only for what a person still has to observe. Say
  when nothing remains.
- MUST report a check whose screenshot or video could not be published with a
  text observation, and name the missing artifact as a limitation.
- MUST take preview and artifact links from verified current evidence.
- MUST list the recorded local resources that a later
  [release](./run-state.md#release-local-resources) will free or keep.

## Tracking Issue Completion

A tracking issue is complete when:

- Its accepted scope is fulfilled.
- Required verification and acceptance evidence are complete.
- Its code or document changes, if any, are integrated into the default branch.

A merge does not waive outstanding acceptance obligations.

After the maintainer reports integration, the agent MUST verify its tracking
scope and close completed tracking issues and the execution-plan issues
explicitly linked to them under [the standing delivery grant](./delivery-grant.md#authorizing-delivery-operations), without
another confirmation. The maintainer's control of pull request merging does not
assign routine issue closure to the maintainer. New plans MUST use the
completion conditions rather than add a human-only closing step merely because
merging belongs to the maintainer.

Pull request closing keywords complete linked issues when the pull request
reaches the default branch. A slice merged into an intermediate branch still
needs its changes integrated into the default branch. For a change delivered in
several pull requests, its tracking issue can be completed only after every part
of its scope is complete, whether each slice reaches the default branch directly
or through another pull request; the parts of a split change reach it only
directly, under [the split-change rules](#a-change-delivered-in-several-pull-requests).
A broader parent with remaining work stays
open. An execution-plan issue left open after its completed scope reaches the
default branch can be closed manually under the same completion condition.

Ready ends activity watching. A later integration report calls for a bounded
check of the tracking scope and its integration, rather than persistent
post-ready monitoring or a restart of delivery. Closing an otherwise complete
issue requires neither a fresh code review nor completion of optional CI.
Manual closure records the same accepted work state as an automatic closing
keyword and uses the standing delivery grant. An actual human instruction to
keep an issue open still applies.

Issue state records the accepted work state, rather than an assumption about who
performs closure. A genuinely incorrect closure or a human-requested hold can
still justify reopening under the applicable authority.

**Guidelines:**

- MUST assess a new process assumption against the approved plan, the
  maintainer's actual instructions and the issue's current state before another
  state write.
- MUST reconcile a plan that literally reserves an action to the maintainer with
  the maintainer before taking the action over. For a conditional hold, MUST
  verify its release condition and remaining prerequisites.
- MUST tell an error in the agent's own account from a confirmed erroneous
  external change. Correct a wrong account in an append-only comment. For an
  external correction, MUST first establish the actual instruction and authority
  for that target and effect, keep history and verify the result by a separate
  read.

### Pull request size

A pull request SHOULD change no more than 15 files and no more than 1,000 lines,
counting additions and deletions. It exceeds the target only above either
number.

Left out of the count, with their lines, in any pull request:

- lockfiles
- generated or vendored files, including installed skill copies
- deleted files

A pull request is not measured at all only when the whole of it is a revert of
merged changes, or a mechanical bulk change such as a rename or a
search-and-replace. A mix of such a change with other work is measured.

**Guidelines:**

- MUST say in the description which exception the pull request relies on and why.
- SHOULD plan a change expected to exceed the target as several single-purpose
  pull requests under one tracking issue, listed in order in the approved plan.
- MUST put a change that exceeds the target and is not split to the maintainer,
  whether that is found at planning or during implementation. The maintainer
  decides each time. The author MUST NOT deliver it as one pull request alone.
- MUST record a decision to split as a plan revision, and a decision to deliver
  one pull request in the description, with who decided and why.

### A change delivered in several pull requests

A **split change** is one change planned as several pull requests, its
**parts**, under one tracking issue, whether [the size target](#pull-request-size)
calls for the split or the maintainer chose it. The
[plan gate](#the-change-loop), the change loop and
[acceptance evidence](./acceptance-evidence.md#acceptance-criteria-verified-out-of-tree)
keep their own rules. These rules extend the completion paragraph in
[Tracking Issue Completion](#tracking-issue-completion), and close its route
through another pull request for a split change: a part never reaches the
default branch through another part's branch.

- The approved plan lists the parts in order and the acceptance criteria each
  part carries. A change to the list is a plan revision.
- The parts merge into the default branch one at a time, in that order, none
  stacked on another. The run opens each part against the default branch only
  after the previous part merged, and takes it through the full change loop to
  ready.
- The run for the next part starts from a maintainer message or a fresh session
  that shows the previous part merged, consistently with
  [Waiting and Watching](./independent-review.md#waiting-and-watching), which
  has Claude Code act on a merge only from a human message or a fresh session.
  No run subscribes to, or schedules a check for, that merge.
- The run delivering each part follows the
  [plan-gate confirmation's rule on asking again](./host-permissions.md#asking-again).
- Each part's description carries only that part's acceptance criteria and
  accounts for the plan's other criteria as carried by another part, as
  acceptance evidence's accounting for criteria not projected into the body
  requires. A criterion designated out of tree that another part owns is
  accounted for the same way.
- Every part before the last refers to the tracking issue without a closing
  keyword (`Part of #N`), and the last part closes it.

## Working Without an Agent

Working without an agent does not lower the bar: branch, implement, run the
[check commands](../conventions/testing.md#check-commands), open a pull request following the
template, and obtain review before merge. Follow
[provider selection for manual changes](./independent-review.md#the-post-push-review)
before opening the draft. Agents likewise MUST use a branch
outside the default branch, preserve pushed history, and leave merging to the
human.

## What Catches a Loop Stopped Mid-Flight

The loop's own rules live in these documents, in skills and in
[`AGENTS.md`](../../AGENTS.md), all of which are read _inside_ the session, which is exactly where a run that has
already skipped the loop is doing its reasoning. Nothing here holds the loop
from outside the session; what follows is narrower than that.

The [Claude Code `Stop` hook](./quality-hooks.md#the-claude-code-quality-hooks) and [Amp turn-end hook](./quality-hooks.md#amp-quality-hooks) test the checkout, not how far the loop
got. The Claude Code hook also prints a reminder when pushed commits are ahead of
the default branch, which is where a run stopped between the push and the draft
pull request stands. The reminder is a message to the human; whether the agent
receives it is unverified, and it runs only where the check hook is wired in the
settings copy a session reads. Amp's hook has no such reminder, so on Amp a run
stopped between the push and the draft pull request is caught by nothing inside
the session. The plan-gate rule against stopping after push is a rule the run
follows, not a mechanism that enforces it, and the maintainer seeing a pushed
branch with no pull request is the last backstop.
