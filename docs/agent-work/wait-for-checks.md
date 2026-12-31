---
type: Procedure
title: Wait for review and CI
description: Identify the host mechanism that delivers a check or review result and verify what arrived.
---

# Wait for review and CI

## Waiting on CI and Review

[Waiting and Watching](./independent-review.md#waiting-and-watching) governs what each host waits on, when it may schedule a check-in,
and which results are human waits.
Its waiting bound governs deadlines, budget resets and teardown at each stop. A cloud environment's lifetime is not that deadline.
Authorization belongs to [Operation grants](./host-permissions.md#operation-grants)
and recovery state to [run state](./run-state.md#what-run-state-records).
The [standing delivery grant](./delivery-grant.md#authorizing-delivery-operations) covers neither scheduling nor subscriptions.
For initial and renewed watch consent in Claude Code, follow
[Waiting and Watching](./independent-review.md#waiting-and-watching).

For [direct review](./direct-review.md), wait for the assigned subagent through
the host's worker completion mechanism. The main agent
[verifies the submitted review](./direct-review.md#verify-the-submitted-review)
on GitHub. If the result is uncertain,
[recover the round](./direct-review.md#recover-an-interrupted-round) before
retrying. Required GitHub checks still follow the host's waiting rules.

For an existing [Codex App assignment](./codex-review.md), wait for the App
result and the required GitHub checks.
Qualify the session's tools under [GitHub Operation](../../.claude/skills/github-operation/SKILL.md).

For an Amp-authored pull request, the awaited results are its required GitHub
checks and the review its Amp review child thread posts. The
[Amp review child thread from Amp](./amp-review.md#amp-review-child-thread-from-amp)
procedure covers how to wait for the child, read back its posted review, and
verify the result.

For an existing [Claude CI assignment](./claude-ci-review.md#claude-ci-review-from-claude-code),
wait for the workflow review and required GitHub checks. Claude Code's
[subagent documentation](https://code.claude.com/docs/en/sub-agents) says
subagents run in the background by default and that, while fork mode is on, an
interactive session cannot block on one, so a worker's completion arrives as a
notification. The subscription is the Remote `subscribe_pr_activity` tool, and
`unsubscribe_pr_activity` ends it. Under the tools' live contracts, a subscribed
pull request's comments, reviews, and check results reach the conversation as
events in one session at a time. If another session already watches the pull
request, the subscribe result says so and this session receives no events. In this
repository, Claude CI rounds have delivered their inline findings and tally
comment this way, and a notice that the head's check suites completed without a
failure has arrived as an event.

Use the current pull request head when reading check results. A connector read
can return only a first page of workflow runs, so it cannot establish complete
required-check coverage by itself. Read the selected review's posted result and
its findings through the tools the session exposes, and respect each read's
pagination and completeness limits. Missing output leaves the check or review
unverified. [Review coverage evidence](./independent-review.md#review-coverage-evidence) defines review-completion evidence.

Claude Code on the web also documents
[PR auto-fix](https://code.claude.com/docs/en/claude-code-on-the-web), which
delivers review comments and CI failures when enabled. It also investigates
events, pushes clear fixes, and can publish review-thread replies under the
user's GitHub identity. Watch consent covers the Remote event
subscription. Enabling Auto-fix requires a scoped grant for its subscription,
pushes, and replies. Its documented stop path
is clearing **Auto-fix** in the session's CI status bar or asking Claude to stop
watching the pull request. This documentation does not establish that Auto-fix
delivers successful-check transitions, and the consulted official pages give no
verified procedure for invoking the Remote tools. The events observed above are
this repository's only live evidence of their behavior. Use the definitions
exposed by the host.

A host or harness instruction to keep watching until merge or close is handled as
[Waiting and Watching](./independent-review.md#waiting-and-watching) says.
