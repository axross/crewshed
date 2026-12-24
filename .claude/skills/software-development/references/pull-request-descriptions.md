# Pull Request Descriptions

Write or update the body to guide review. Follow project policy for the title. Without a convention, summarize the change and flag any break explicitly.

## Who the Description Is For

Before opening Files, a developer needs the reason for the change, a starting point, verification, risks and what deserves attention. Keep the body to those needs.

The same orientation serves future readers and machine reviewers. [Why Over What](#why-over-what) explains what they cannot recover from the diff.

Every push regenerates the diff. A second account in prose goes stale. For each passage, ask whether reading the diff alone would recover it. Keep the motivation, orientation and cautions the diff leaves out.

A file, module or symbol can be a useful destination under [Reviewer Guidance](#reviewer-guidance). The redundancy lies in narrating its contents.

Plans and issues omit implementation details for the beneficiary. Here the developer needs concrete names to navigate, and short prose leaves room for evidence.

**Bad Example:**

> Updated `src/session/refresh.ts` to wrap the refresh call in a mutex. Updated `src/session/index.ts` to export the new mutex helper. Updated `src/session/refresh.test.ts` to cover the new locking path. Tests added.

**Good Example:**

> Two tabs waking from sleep both saw an expired token and raced to refresh it; the loser's refresh invalidated the winner's new token and logged the user out. Start in `src/session/refresh.ts` — it serializes refreshes through a single in-flight promise rather than locking storage, which is the decision worth arguing with. The rest of the diff follows from that choice.

**Guidelines:**

- MUST write the description for the developer about to read this diff: what a reviewer needs before opening the Files tab, and nothing beyond it.
- MUST NOT restate in prose what the diff already shows. Apply the test above to a specific passage: content the reviewer would have recovered by reading the diff is the redundancy; why the change was made, where to begin reading, and what to watch for are not recoverable from the diff and stay.
- MUST NOT read that prohibition as barring a file, module, or symbol name: naming one as a destination to start reading at is [Reviewer Guidance](#reviewer-guidance)'s recommendation, and stays owned there; narrating what that file now does is the second telling.
- MUST NOT read the redundancy prohibition as licence to omit or shorten what [Acceptance Criteria and Residual Risk](#acceptance-criteria-and-residual-risk), [Risk Disclosure](#risk-disclosure), and [Settled Decisions](#settled-decisions) require — those sections are not the redundancy being targeted here.
- SHOULD keep the description's prose — the motivation, the orientation, and the risk notes — to about 200 words, roughly three short paragraphs. Links, per-criterion status lists, and quoted acceptance criteria are not prose and are not counted against that ceiling; they run at whatever length the reviewer needs.
- MUST NOT apply the beneficiary-viewpoint rule that governs a plan or an issue body here: those keep file and symbol names out because they are written for the change's beneficiary; a pull request description is written for a developer, who needs them.

## Why Over What

A diff rarely explains why anyone chose this approach. Reviewers need that context most, and it must survive for future readers and automated review after the original participants leave.

**Bad Examples:**

> Fix bug

> Phase 1

> Address feedback

**Good Example:**

> Guard the session refresh against concurrent tab wake-ups. Two tabs waking from sleep both saw an expired token and raced to refresh it; the loser's refresh invalidated the winner's new token and logged the user out. Serialize refreshes through a single in-flight promise instead of locking storage — simpler, and the extra latency on the losing tab is bounded by one request.

**Guidelines:**

- MUST state the problem or motivation and why this approach was chosen, not only what changed.
- MUST NOT restate the diff mechanically; see [Who the Description Is For](#who-the-description-is-for) for the redundancy prohibition, its reason, and the test that applies it.
- SHOULD name known trade-offs, shortcomings, or deliberately deferred work so the reviewer does not rediscover them as findings.
- MUST keep the description self-contained: when linking an external page for context, summarize its load-bearing points inline — links rot and sit behind access walls.

## Template Usage

GitHub pre-fills a pull request template (`.github/pull_request_template.md` on the default branch) only through the web UI and only from the default branch. An API body starts empty.

Use the template for placement. Add missing sections for required content. Without a template, supply those sections directly so no reviewer loses information.

**Guidelines:**

- MUST use the project's template sections for every pull request when available, reproducing them manually in programmatic submissions.
- MUST add a section for a required item the template has no home for, rather than omitting the item; the template's shape yields to what a reviewer needs, and only in that direction.
- MUST fill each kept section with real content or delete the section; MUST NOT leave an empty heading, placeholder text, or an unchecked prompt in the submitted body.
- SHOULD delete the template's instructional HTML comments once their section is filled; they never render, but they clutter the raw body that agents and API consumers read.
- MUST keep the Related issues and acceptance-criteria sections even when neither an issue nor a diff-verifiable criterion exists, stating that explicitly instead of deleting them — reviewers otherwise cannot tell "no issue" from "forgot to link", or "no criterion a diff can settle" from a projection nobody wrote.

## Issue Linking

A closing keyword closes the issue on merge. A later revert can reopen it. Plain references keep related work open.

**Guidelines:**

- MUST link the tracking issue with a closing keyword (e.g. `Closes #123`) in the pull request body when one exists, except in a part of a split change other than its last, which refers to the issue without one (e.g. `Part of #123`); [Linking and Merging a Split Change](./pull-request-size.md#linking-and-merging-a-split-change) owns that exception.
- MUST NOT put closing keywords or `@`-mentions in commit messages you write unless the repository's rule asks for one — every copy, cherry-pick, and fork push of the commit re-fires the automation and re-pings the people.
- SHOULD link related non-tracking context (prior pull requests, discussions, design docs) as plain references without closing keywords.

## Acceptance Criteria and Residual Risk

Every reviewer can read the body. A CI reviewer without tracker credentials or a colleague without a seat may never see the plan.

Keep the plan authoritative for revisions. Quote its approved wording in the body so reviewers can judge diff-verifiable criteria. Contributors still verify and publish evidence for designated out-of-tree criteria.

For necessary out-of-tree verification, follow the project's change-loop planning and projection practices where present. Otherwise, agree the verification method and evidence destination in the approved plan, retain its designation verbatim in the body with a published evidence link before claiming readiness, and seek renewed plan approval before changing the designation. Missing required evidence is a delivery gap even when the reviewer reports no finding.

When CI excludes the changed paths, a reviewer cannot find a required local result in the checks view. One line can supply it: “CI excludes documentation changes. `make check-links` found 0 broken links at `a13c9ef`.” This evidence can support an approved criterion without adding one or changing its designation. The session report still records what ran and what it produced.

For example, suppose the approved criterion reads “Cold start takes under 2 seconds on the test phone (verified out of tree: a comment on the draft PR).” The draft quotes that sentence and marks it pending evidence. The contributor posts the measured time and tested commit in the agreed comment, adds its permalink beside the criterion and follows it to verify the result before marking the criterion met.

A reviewer reports skipped checks separately. That report has a different author and audience, and review guidance must stand alone. Both artifacts need the limitation.

**Guidelines:**

- MUST carry the change's acceptance criteria in the body: every criterion a reviewer can confirm or refute from the diff and every criterion the approved plan designates for out-of-tree verification, quoted verbatim including the designation, each with its status; plus the number of criteria not carried, a locator for the plan that holds them, and the plan revision they were copied from, so a later reader can tell a current projection from one the plan has moved past. Include a published evidence link beside each designated criterion before claiming readiness, not merely an issue or pull-request number; follow the project's projection sequencing where present.
- MUST NOT make that obligation conditional on the reviewer being able to reach the plan. A reviewer holding no credential for the project's tracker is the case the body exists to serve.
- MUST place the criteria under whichever template section covers acceptance or verification, and under an `## Acceptance criteria` heading where the template covers neither.
- MUST name every required check skipped, why and the residual risk in the risk section, adding one if missing, per [verification.md](./verification.md).
- SHOULD include before/after screenshots or a recording for any user-visible change, beside the criteria they bear on.
- MUST summarize a required check run locally when CI does not cover it for the changed paths. Under acceptance or verification, give the command or manual procedure, the observed result and the tested commit or a durable link identifying that revision. Keep transcripts out of the body and omit duplicate results for a matching successful CI check.
- MUST preserve pending and failed CI statuses when reporting a local result. Claim a path exclusion only when the CI configuration or run establishes it. After a push, keep earlier evidence tied to its tested commit and obtain current evidence before claiming the new revision is verified.

## Risk Disclosure

Visible risks direct scrutiny and help affected readers plan recovery.

**Guidelines:**

- For breaking changes, MUST state what breaks, who is affected and how to migrate. Mark the title with the project's breaking marker. Use plain words instead only where the project has no marker or a tool that reads the title does not parse it.
- SHOULD flag risky or contentious areas of the diff explicitly rather than letting the reviewer discover them.
- SHOULD note rollback considerations when the change is hard to reverse (migrations, config, persisted formats).

## Settled Decisions

An intentional departure can look like an oversight in the diff. Asking reviewers to settle it again bypasses the stakeholder who agreed to it and may never see the thread.

Leave room for new evidence by naming what would change the decision.

**Bad Example:**

> This sits outside our usual standard. If the reasoning does not hold up, it should go.

**Good Example:**

> This sits outside our usual standard, and it was settled with the maintainer while planning rather than left there by oversight. Overturning it wants a new argument, not a restatement of the standard it is already known to sit outside.

**Guidelines:**

- MUST record a decision already settled with a stakeholder as settled when the description explains it, naming that it was settled and with whom.
- MUST NOT offer a settled decision back to the reviewer as an open question, or invite the reviewer to overturn it; take new information that changes such a decision to the person who settled it instead.
- SHOULD flag such a decision rather than passing over it in silence — keeping a reviewer from reporting a deliberate choice as a defect is why it is mentioned at all.
- SHOULD state what revisiting the decision would take, so the reviewer can weigh the cost of objecting rather than guess at it.

## Reviewer Guidance

Two sentences can improve engagement by telling reviewers where to begin and what judgment would help.

**Guidelines:**

- SHOULD name the file or change to start reading from when the diff spans more than a few files — a destination to start at, never a narration of what it now does; see [Who the Description Is For](#who-the-description-is-for) for that distinction.
- SHOULD state the kind of feedback wanted (quick sanity check, deep design critique, copy review) when it is not the default full review.
- SHOULD surface genuinely open questions as explicit questions, not buried caveats — a decision already settled with a stakeholder is not one of them.

## Description Freshness

Each new reviewer and automated pass reads the current body. An outdated description directs them to the wrong risks.

**Guidelines:**

- MUST update the description when review-driven changes alter the scope, approach, or risk profile it describes.
- MUST re-check the description against the final diff before the pull request leaves draft.

## Size in the Description

What a description records about size is the exception the pull request relies on, or the human owner's decision to deliver an oversized change as one pull request. [pull-request-size.md](./pull-request-size.md) owns both, and when each applies.
