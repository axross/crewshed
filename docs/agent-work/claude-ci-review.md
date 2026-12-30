---
type: Procedure
title: Request and verify the Claude CI review
description: Request one Claude CI review round and verify its workflow, reviewer output and head commit.
---

<a id="request-the-alternative-claude-ci-review"></a>

# Request and verify the Claude CI review

<a id="claude-review-from-claude-code"></a>

<a id="alternative-claude-ci-review"></a>

## Claude CI review from Claude Code

Use this procedure only for a run that still has an authorized Claude CI
assignment. Never invoke it for the migration pull request, a qualification
trial or a [direct review](./direct-review.md).

A Claude CI round needs a completed review posted by `claude[bot]` on the
requested pull request. Check [the selected provider](./independent-review.md#the-post-push-review)
and [authority for the round](./delivery-grant.md#authorizing-delivery-operations).
Honor the run's [delivery choices](./host-permissions.md#what-each-answer-means).
If the maintainer declines review, record the restriction and keep the pull
request in draft with review unmet. Otherwise request a covered round without
asking again.

The maintainer installs the [Claude GitHub App](https://github.com/apps/claude)
and sets the [repository settings](#repository-settings). The
[workflow](../../.github/workflows/claude-review.yaml) runs Anthropic's official
`code-review@claude-code-plugins` plugin once with comments enabled, on one named
model with its subagents. It sets no effort. Workflow changes take effect on the
default branch after merge.

### Repository settings

The review job reads these settings. The maintainer sets them, and an agent
changes none of them.

| Name                                    | Kind     | Holds                                                                                                         | While it is missing                           |
| --------------------------------------- | -------- | ------------------------------------------------------------------------------------------------------------- | --------------------------------------------- |
| `CLAUDE_CODE_OAUTH_TOKEN`               | Secret   | The model credential                                                                                          | The Claude step fails and posts no review     |
| `CLAUDE_OTEL_EXPORTER_OTLP_ENDPOINT`    | Variable | The `https` base URL of the OTLP destination of the usage records, to which the job appends `/v1/logs`        | The review runs and sends no usage records    |
| `CLAUDE_OTEL_EXPORTER_OTLP_INSTANCE_ID` | Variable | The numeric instance ID of that destination                                                                   | The review runs and sends no usage records    |
| `CLAUDE_OTEL_EXPORTER_OTLP_TOKEN`       | Secret   | The destination's access token alone, with no instance ID, header name or encoding. Its scope is `logs:write` | The review runs and sends no usage records    |
| `CLAUDE_REVIEW_RUNNER`                  | Variable | The label of another runner for the job. It stays unset here                                                  | The job runs on `ubuntu-latest`, as it should |

The usage token MUST be able to write logs and nothing else. GitHub prints the
endpoint and the instance ID in the public log, and neither gives access without
the token. `CLAUDE_REVIEW_RUNNER` stays unset because this repository
[runs no self-hosted job](../security/workflow-permissions.md#self-hosted-runners-stay-out-of-this-repositorys-own-jobs),
and the job turns subprocess isolation off on a runner that GitHub does not host.

### Request one round

Save the target branch and the head SHA in
[run state](./run-state.md#save-and-resume-run-state) with the acceptance
criteria from the pull request body.
Post `@claude review` once in a top-level pull request comment.
The [request gate](../security/workflow-permissions.md#the-review-gate-admits-requesters-by-association)
starts a job for an owner, member or collaborator. The job stops before the
reviewer starts unless the pull request is open, drafts included, targets the
default branch from a branch of this repository, and has an owner, member,
collaborator or Dependabot as its author. The pull request can record a base
older than the tip of the default branch.

A comment by `claude[bot]` starts no round. A session that can comment only under
that identity asks the maintainer to post the request. That round is then the
run's own, and counts toward its round limit.

The prompt is fixed. Adding instructions to the comment does not change the
assignment. A push or a retarget during the round leaves it incomplete.

Do not request another round while one is pending. A new request cancels
the previous run on that pull request. Count every request, including a
failed one, against the [round limit](./change-delivery.md#when-review-reaches-its-limit).

### Verify the posted result

On each wake or resume, use the request time and pull request number
to identify the matching `issue_comment` run. Check that the review job
ran and succeeded. Without a conclusion, the run stays pending until the
job timeout plus [the waiting margin](./independent-review.md#waiting-and-watching)
has elapsed since the request.

Match the job's log to the request by the pull request number, the target branch
and the head SHA. Compare the last two with run state and the current pull
request. The logged base is the tip of the default branch that the job checked
out. Do not compare it with the base that the pull request records. Use the
logged PR head. The workflow run's `head_sha` identifies a default-branch
commit. Check the pull request history for intervening pushes, retargets and
edits to the acceptance criteria. The job does not notice an edit of the
criteria. A retarget that changes the diff or rules invalidates coverage even at
an unchanged head. Apply
[fresh review requirements](./independent-review.md#ready-gate)
to later changes.

The job logs how many `Read` calls on each [diff file](#what-a-claude-ci-round-reads)
succeeded and failed:

```text
Read calls on the pull request diff: 2 succeeded, 0 failed
Read calls on the head diff: 3 succeeded, 0 failed
```

When the log shows no successful read of either diff, treat the change as
[unchecked required material](./independent-review.md#unchecked-items) that the
route can reach, and request one more round. A failed read or an `unknown` count
alone does not hold a round back. The counts include the reads of subagents and
leave out `Grep`. They do not show which lines the reviewer read.

Read every page of review output for that round, including inline and
top-level comments. Identify `claude[bot]` posts during the matching job
and before any later request. Exclude the request and the run's own comments,
even from that login, and automated status messages. Check each inline's
`original_commit_id` against the reviewed head. For a standalone comment
without a SHA, require an unambiguous match to that job with unchanged
head, target and criteria throughout. Never credit an earlier round with
later changes.

Accept [native review output](../../REVIEW.md#adopted-review-arrangements)
only when the whole round is identifiable and complete. One inline finding
can suffice. A standalone no-findings comment can also suffice. Neither
requires a tally. Preserve all findings for [disposition](./independent-review.md#review-coverage-evidence).

A skipped, cancelled, failed or unfinished job leaves review incomplete, even if
the reviewer already posted. Job success alone cannot clear the gate. Block on
ambiguous evidence, stale posts or partial delivery. Even one
[failed or unconfirmed inline](../../REVIEW.md#claude-ci-publication-failures)
blocks the round. A silent omission can escape detection.

### Diagnose a missing or partial review

Find the run of the request, and check its steps in this order. Correct the cause
before requesting another authorized round. Never substitute another provider.

1. **No run, or a skipped job.** The comment is not on a pull request, lacks the
   trigger phrase, or comes from someone other than an owner, member or
   collaborator, `claude[bot]` included. A cancelled job was superseded by a
   newer request or cancelled by hand. A job also ends at its 30-minute limit.
2. **Guard Pull Request Source.** The pull request is closed, comes from a fork
   or has another author than those that
   [Request one round](#request-one-round) names, or the lookup failed.
3. **Install Subprocess Isolation Dependencies** and **Check out trusted review
   instructions.** A package installation or the checkout failed.
4. **Verify the pull request target.** A required rule file is missing or empty,
   the target is not the default branch, the head moved since the guard, or the
   lookup failed.
5. **Prepare the pull request diffs.** The merge base or the fetch failed, or a
   diff is empty.
6. **Claude Review.** Check the Claude GitHub App, the model credential and the
   turn limit. The Action can still post inline comments after the session
   ends, even a failed one, so check the pull request itself for posts.
7. **Count reads of the diffs.** Apply the rule on the counts under
   [Verify the posted result](#verify-the-posted-result).
8. **Verify the review source stayed unchanged.** The default branch moved between
   the checkout and the Action's fetch of it, or the pull request's state,
   repositories, target or head changed during the round. Posts can exist, and
   the round is still incomplete. An error of the lookup itself means neither.
   A later move of the default branch goes unnoticed.
9. **Send Usage Records.** This step never fails the job and has no bearing on
   the review. [Usage records](#usage-records) explains its line.

## Usage records

After the reviewer has ended, the last step sends the round's usage records as
OTLP logs to the destination that the
[repository settings](#repository-settings) name, the maintainer's Grafana Cloud.
The records hold each model response's model and input token counts, the output
tokens and cost as totals for each model, each tool call's name, class and
outcome, and each refused call, for the main session and for its subagents. The
final response of a subagent has no record of its own and counts only in its
model's totals.
They also name the repository, the session and the Claude Code version. They hold no prompt, response, tool input, command, result, file path or
credential. The
[log schema](https://github.com/axross/dotfiles/blob/0bf56ba3c6e0f9760df231aa5535205ad28e178a/docs/agent-usage-telemetry.md)
describes the fields.

The step logs one line:

```text
Usage records: sent
```

In place of `sent`, the line says why nothing was sent, such as a destination
that is not set up, a missing execution file of the review step or a refused
upload.

<a id="reviewer-procedure"></a>
<a id="establish-the-reviewed-revision"></a>
<a id="read-the-change-before-writing-findings"></a>
<a id="leave-out-proven-skill-copies"></a>
<a id="publish-the-findings"></a>

## What a Claude CI round reads

Before launching Claude, the default-branch workflow verifies the actual
merge target against its [trusted review instructions](../security/workflow-permissions.md#trusted-review-instructions).
Only the default branch currently qualifies. The checkout and the Action's
configuration restoration must use that same target. Missing or uncertain
policy sources leave review incomplete.

The job then writes two files outside the workspace, from the merge base of the
checkout and the head. The reviewer reads them with its file tools:

| File        | Context                     | Renames                             |
| ----------- | --------------------------- | ----------------------------------- |
| `pr.diff`   | Three lines                 | Detected                            |
| `head.diff` | Every line of the text file | Shown as a deletion and an addition |

The head is fetched as data and never checked out. The checkout holds the default
branch. Its copy of a file counts as the reviewed content only where
`head.diff` does not list the file, or lists it with a mode change alone, as the
[register](./skill-exceptions.md#deviation---claude-ci-takes-unlisted-files-from-the-checkout)
records.

Claude CI requires the complete diff, less
[proven skill copies](./independent-review.md#proven-skill-copies), and enough
context at the reviewed revision to apply the
[mandatory checks](../../REVIEW.md#mandatory-checks). Unrelated unchanged lines
are optional. Missing necessary context is a required gap even if no tool
exposes it. The reviewer follows the shared prompt and the policy's
[arrangement for Claude CI](../../REVIEW.md#adopted-review-arrangements).

Classify reported gaps under [Unchecked items](./independent-review.md#unchecked-items).
If the route can reach the required material or access is uncertain, request
review once more within the authorized limit. Block on a repeat. Block
immediately on unreachable required material. Earlier threads are outside
scope unless assigned. CI handles builds, lint and tests.
