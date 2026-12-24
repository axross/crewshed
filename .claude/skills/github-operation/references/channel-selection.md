# Channel Selection

Qualify a channel or diagnose a failure per operation and session. Hosts can expose one method while restricting another.

## Qualify an Authenticated Route

Use the harness's GitHub channel when it exposes the operation and can complete and verify it faithfully. Switching can change identity. Use an already available authenticated alternative such as GitHub CLI only where allowed below.

| Condition in this session                                                                                                              | Permitted action                                                                             | Required qualification                                                                                                                         |
| -------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| The session exposes no GitHub tool channel.                                                                                            | MAY use another authenticated route.                                                         | Establish that the channel is absent and qualify the alternative for this operation.                                                           |
| The channel exists but does not expose the requested operation.                                                                        | Report the operation as unavailable. The only exception is an attachment-carrying CLI write. | For that write, satisfy every condition in [Qualify Attachment Uploads](#qualify-attachment-uploads).                                          |
| The channel exposes the operation but cannot normally complete or verify it faithfully, such as a body read that strips HTML comments. | MAY use another authenticated route to complete or verify the exposed operation faithfully.  | Demonstrate the limitation during normal operation. Qualifying a read grants no write permission.                                              |
| An invocation fails, for example with an authentication error, timeout, rate limit, or server error (5xx).                             | Report the failure and keep the same route and credentials.                                  | If a write may have taken effect, reconcile the stored state before any retry under [publication and recovery](./publication-and-recovery.md). |

- MUST establish the alternative's presence and authenticated identity while keeping credentials out of commands, logs, and output.
- MUST qualify the specific operation and target, required fidelity, and verification capability within the host's restrictions and with the least permission needed. A prohibited purpose stays prohibited on every route.
- MUST separately satisfy [raw-operation qualification](#keep-raw-operations-default-deny) for any raw REST or GraphQL call.
- MUST limit capability reports to what the current session demonstrates.

### Establish Operation Capability

Dedicated-command help describes that command, not every operation its CLI can perform. For example, `gh pr comment` and `gh pr review` lacking a thread-reply option does not establish API inability: [`gh api`](https://cli.github.com/manual/gh_api) carries authenticated REST and GraphQL requests. Browser login state does not establish that CLI's authenticated identity. Neither fact qualifies a write.

- MUST check the installed API mechanism and the authoritative endpoint or schema before reporting API inability when that investigation is permitted; do not use a trial write to discover capability. When investigation is blocked or inconclusive, name the missing evidence instead of declaring the operation impossible.
- MUST classify REST or GraphQL calls carried by a CLI as raw operations under the rules below, not as high-level commands merely because the CLI is authenticated.

## Qualify Attachment Uploads

[GitHub CLI 2.99.0](https://github.com/cli/cli/releases/tag/v2.99.0) added `--attach` to `gh issue create|edit|comment` and `gh pr create|edit|comment`. It uploads an image or video, then replaces a relative reference with a `user-attachments` URL or appends the attachment. The release notes (checked 2026-10-30) limit support to GitHub.com and GitHub Enterprise Cloud.

- MAY use the session's authenticated GitHub CLI (2.99.0+) only for the attachment write when the sanctioned channel lacks upload in this session. Before writing verify that the CLI and channel authenticate as the same operator account, installed help lists `--attach` for this command and the authenticated host is GitHub.com or GitHub Enterprise Cloud. Establish support for this host in this session beyond the release notes, including [confirmation by re-read](./body-integrity.md) after writing.
- MUST report attachment unavailable if any condition fails or project instructions or host restrictions forbid this CLI write.
- MUST NOT extend this exception to other CLI writes or raw operations. The gap concerns file transfer alone.
- MUST inspect the file for credentials and personal data before uploading. The target's audience gains access.

## Keep Raw Operations Default-Deny

Raw calls can bypass safeguards in high-level commands. A missing command grants no REST or GraphQL access. Some harnesses restrict GraphQL while serving REST reads. Establish that limitation independently of invocation errors.

The following consequences keep a raw operation denied:

| Property                     | Examples                                                               |
| ---------------------------- | ---------------------------------------------------------------------- |
| Irreversible                 | Merging a pull request; deleting or force-updating a ref               |
| Silently wrong               | Replacing a whole label list; replacing a body from an unverified read |
| Privilege- or gate-affecting | APPROVE or REQUEST_CHANGES; collaborator permissions; Actions secrets  |
| Outward-facing or costly     | Dispatching a workflow; publishing a release                           |

Only the bounded inherent effects in these qualifications can be exceptions:

- [Qualify New Review Publication](#qualify-new-review-publication)
- [Qualify Disposition Replies](#qualify-disposition-replies)
- [Qualify Addressed-Thread Resolution](#qualify-addressed-thread-resolution)

- MUST treat raw routes as default-deny. An eligible operation satisfies all of the following:
  - No consequence listed above, unless a bounded exception below qualifies the operation.
  - A purpose the sanctioned channel cannot serve under the channel-selection rules above.
  - Compliance with every other access and authorization rule.
- MUST classify unlisted operations by those consequences, not by whether the table names them.
- MUST NOT infer write permission from a raw route that supplies stored bytes for reading.
- MUST NOT substitute ordinary comments for findings required on diff lines. A top-level COMMENT review is an alternative only when inline findings are not required; otherwise report the unavailable review operation.

## Qualify New Review Publication

New inline findings and advisory COMMENT reviews need separate qualification. Replies address existing findings only. Publication inherently has these effects, which grant no general raw comment access.

- storage
- visibility under the target's existing access controls
- ordinary GitHub notifications

GitHub's [new review-comment](https://docs.github.com/en/rest/pulls/comments#create-a-review-comment-for-a-pull-request) and [review creation](https://docs.github.com/en/rest/pulls/reviews#create-a-review-for-a-pull-request) contracts document notifications.

- SHOULD prefer an eligible authenticated high-level review-publication operation when one exists.
- MAY qualify raw publication of genuine new inline findings or an advisory COMMENT review only when the channel-selection rules above permit the alternative and the actual host/tool permits the operation. Before writing, establish:
  - authenticated identity
  - the intended PR
  - required reviewed material, including diff anchors for inline findings
  - a permitted read-back path

  Require a valid grant covering:
  - the target
  - review content
  - inherent publication effects

- MUST NOT deny that review solely for the inherent publication effects above. Apply [publication authorization](./publication-and-recovery.md#check-authorization-for-the-effect) to a matching compound grant rather than requesting approval again for covered effects.
- MUST preserve actual disclosure boundaries on public and private targets; neither private visibility nor COMMENT makes the content harmless. Keep additional raw-disqualifying effects denied even when authorized, including:
  - automation execution
  - cost
  - access expansion
  - privilege or gate changes
  - irreversible actions

  Assess material effects below before qualification.

- MUST keep new-review publication separate from disposition replies and resolution. This qualification does not permit:
  - closure
  - APPROVE/REQUEST_CHANGES
  - review dismissal
  - a substitute clean summary concealing required inline findings

  A genuine no-findings COMMENT can qualify under the same conditions.

- MUST NOT infer current route eligibility or publication authorization from a prior successful API call. Distinguish uncertainty about the rule from these missing prerequisites:
  - capability
  - required material
  - a grant

  Do not declare every route unavailable for a specific prerequisite gap.

## Qualify Disposition Replies

A disposition reply records one existing finding's actual state (fixed, human-dismissed or outstanding). It inherently stores content, exposes it under existing PR access controls and sends ordinary GitHub notifications. Other comments can trigger automation, so this exception grants no general raw publication. The [REST reply endpoint](https://docs.github.com/en/rest/pulls/comments#create-a-reply-for-a-review-comment) explicitly documents notifications.

- SHOULD prefer an eligible authenticated high-level reply operation when one exists.
- MAY qualify a raw disposition reply when the channel-selection rules above permit the alternative, the actual host/tool permits it, identity and target are established, the disposition has evidence under the change-loop owner's authority contract where present, and a valid grant covers reply publication and its inherent effects.
- MUST NOT deny that reply solely because it stores content, exposes it under existing access controls, or sends ordinary GitHub notifications. Apply [publication authorization](./publication-and-recovery.md#check-authorization-for-the-effect) to a matching compound grant rather than inventing another approval for effects it already covers.
- MUST keep additional raw-disqualifying effects denied, including automation execution, cost, access expansion, privilege or gate changes and irreversible actions; assess material effects below before qualification. A granted trigger comment does not qualify under this reply exception.
- MUST qualify reply and resolution separately: this exception permits neither closure nor a review verdict. A reply may record an outstanding disposition without concealing it through resolution, and it cannot replace new inline findings or authorize an invented fix or human dismissal.

## Qualify Addressed-Thread Resolution

Closing a substantively addressed review conversation updates the intended thread's resolved state, makes that state visible under the PR's existing access controls, and can satisfy a conversation-resolution merge condition. This exception permits only those inherent closure effects, including the granted condition, not additional outward-facing or costly effects, access expansion, a review verdict, protection changes, or concealing an outstanding finding.

- SHOULD prefer an eligible authenticated high-level resolution operation when one exists.
- MAY qualify raw resolution of a specific, substantively addressed review thread when the channel-selection rules above permit the alternative, the actual host/tool permits the operation, identity and target are established, and a valid grant covers resolution and its material downstream effects.
- MUST establish disposition through the change-loop owner's authority contract where present; otherwise require an actual human closure decision covering the outstanding matters. A sufficiently specific human instruction can supply both that decision and the operation grant; do not invent a second approval. A generic instruction to handle review does not establish an informed dismissal.
- MUST NOT deny that resolution solely because it updates the intended thread's resolved state and makes it visible under existing access controls, or satisfies the granted conversation-resolution condition. Do not require privileged protection reads solely to prove that no such inherent effect exists.
- MUST keep every other raw-disqualifying consequence, including additional outward-facing or costly downstream effects, denied even when authorized. Resolution causing an irreversible automatic merge is outside this exception; assess any separately eligible high-level route independently and never infer merge authority from a resolution grant.
- MUST preserve the existing present-sanctioned-channel missing-operation restriction, host prohibitions, permission prompts, and route/credential boundaries. This resolution exception covers resolving only, not reopening, review dismissal, verdict creation, protection changes, fabricated checks, or bypassing an outstanding finding.

## Assess Material Downstream Effects

An administrative read failure can leave necessary evidence missing without proving a write would fail. For new reviews and disposition replies distinguish ordinary GitHub notifications from automation triggered by content or a known event hook. Focus on effects material to this write.

- MUST assess documented or observable material downstream effects before qualification, including:
  - review/reply content for publication
  - relevant automation hooks for publication
  - enabled auto-merge for resolution
- MUST stop before the proposed write when unavailable evidence is necessary to establish route eligibility or grant coverage; report the specific unknown and the evidence or informed authorization needed. Authorization cannot make another raw-disqualifying consequence eligible.
- MUST NOT require an unbounded administrative audit to prove that no conceivable automation exists, or treat schema availability or viewer capability as an operation grant.
- MUST report administrative read failure, a write not attempted under the current route policy, and an observed write rejection as different observations; do not substitute one for another.
