# Agent work

For a project change, start with [the change loop](./change-delivery.md#the-change-loop)
to select the review checkpoints and [the assignment procedure](./delegate.md#subagents)
to choose the actor and hand off its work.

## Change delivery

- [Deliver a project change](./change-delivery.md) — Take an approved change through verification, review, handoff and issue closure.
- [Plan and approve a change](./plan-approval.md) — Record the plan in its tracking issue, identify the approved revision and handle approval, changed scope and visual rounds.
- [Standing delivery grant](./delivery-grant.md) — Identify the exact authorized targets, effects, costs, exclusions and adoption evidence for agent delivery.
- [Branch naming and merging](./branches.md) — Choose a working branch, preserve published history and handle a nonconforming pull request head.
- [Apply host delivery permissions](./host-permissions.md) — Check operation grants and host permissions, and identify missing requests for delivery, delegation or Amp thread cleanup.
- [Out-of-tree acceptance evidence](./acceptance-evidence.md) — Decide when external evidence is required and who can approve changes to its method, destination or timing.
- [Checkpoint and resume a run](./run-state.md) — Publish recoverable state, resume or recover a run without repeating effects and release its local resources.

## Review

- [Reviews, private findings and dismissal](./review-gates.md) — Run plan review and pre-push review with a fresh reviewer, and decide who may dismiss or defer a finding.
- [Select and verify a post-push review](./independent-review.md) — Choose the provider under the adopted policy and decide whether the result meets the gate.
- [Direct review](./direct-review.md) — Assign a same-host reviewer, verify its submitted review, recover interrupted rounds and qualify both hosts before switching.
- [Wait for checks or a review result](./independent-review.md#waiting-and-watching) — Determine when the run can wait for a notification, resume with an approved check-in, or hand off to the maintainer.
- [Request the Codex review](./codex-review.md) — Use the external App for a Codex or manual change while that route applies.
- [Run an Amp review round](./amp-review.md) — Start a fresh child thread, verify its review and end the thread under the host conditions.
- [Request a Claude CI review](./claude-ci-review.md) — Verify the workflow and posted result while the legacy Claude Code route applies.
- [Interpret a historical Claude subagent review](./claude-subagent-review.md) — Identify the procedure used before Claude CI became the project’s review route for Claude Code.
- [Receive review and CI results on each host](./wait-for-checks.md) — Identify the host mechanism that delivers a check or review result and verify what arrived.

## Sessions

- [Start and provision an agent session](./session-setup.md) — Start Codex in the intended checkout, provision the toolchain used by Amp and Claude Code, and make the Claude Code settings copy.
- [Agent quality hooks](./quality-hooks.md) — Determine what Amp and Claude Code check after edits and at turn end, including failure and skip conditions.
- [Ask for a maintainer decision](./maintainer-decisions.md) — Choose the available question mechanism, including decisions from launched sessions and subagents.
- [Assign investigations, implementation and review](./delegate.md) — Qualify the actor and assignment for the host, route evidence to it and record an unavailable role.
- [Verify a GitHub write from Claude Code cloud](./github-write-fidelity.md) — Compose and verify the stored text, recognize observed rewrites and recover within the permitted correction limits.
- [Claude Code telemetry and session settings](./session-settings.md) — Choose operator-specific session settings and distinguish them from project telemetry attribution.

## Installed skills

- [Install and refresh project skills](./skill-installation.md) — Reinstall the locked skill set, deliver a refresh that brings document changes in two parts, handle a rename or a removal and verify source agreement and host selection.
- [Skill gaps and adopted deviations](./skill-exceptions.md) — Identify the authority, scope, evidence and reassessment conditions for project-specific exceptions.
