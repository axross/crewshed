---
type: Policy
title: Skill gaps and adopted deviations
description: Identify the authority, scope, evidence and reassessment conditions for project-specific exceptions.
---

# Skill gaps and adopted deviations

## Deviations and Gaps

Two different things route here, and they resolve the same way. A **deviation**
is a collision: an installed capability requires one thing, this project
proposes or has adopted a bounded alternative. A **gap** is an installed capability being wrong,
outdated, or simply silent on a case that comes up here, or a capability the
library does not have at all. Either way the installed skill is left exactly as
it is, and the resolution is written down in this document.

That matters because an unrecorded deviation reads to the next agent, and to a
reviewer, as a plain violation of a required rule, and an unrecorded gap gets
rediscovered from scratch by whoever hits it next.

Agent Skill Management's
[Route the finding, not an immediate edit](../../.claude/skills/agent-skill-management/references/installed-rule-changes.md#route-the-finding-not-an-immediate-edit)
section states how to verify a suspected gap and what to do when its source
cannot be established. A real gap is resolved by one or both of two routes: an issue opened on
[`axross/skills`](https://github.com/axross/skills) when the gap generalizes
beyond this project, and a written note in the register below saying what the
capability states, what this project does instead, and how to handle the case
meanwhile. The human's go-ahead MUST be obtained before opening an upstream
issue or posting feedback on an existing one, since it is a public write beyond
this repository's delivery grant, and
the gap MUST be recorded locally in the meantime rather than leaving the finding
to depend on that issue landing. This project deletes an entry that is resolved
or retired from the register rather than keeping it with a Resolved status; its
history stays in git.

A conflicting choice is only valid after a person adopts it. Its entry MUST
record:

- the installed rule with its source and revision
- the concrete counterexample
- the alternative behavior and its rationale
- the evidence of the person's adoption, with its location and what was accepted
- the scope and the conditions for reassessment

An agent's assertion, the entry's existence or an upstream request is not
adoption evidence. An exception applies only while its adoption, scope and
assumptions hold, and never against a host restriction. Reassess it when the
installed rule or those assumptions change.

[Agent Skill Management](../../.claude/skills/agent-skill-management/SKILL.md)'s
installed-rule change contract owns how to route a finding, whose
[Distinguish addition, exception, and proposal](../../.claude/skills/agent-skill-management/references/installed-rule-changes.md#distinguish-addition-exception-and-proposal)
section also covers an additive local convention and checking an exception
against the host's priority and tool restrictions. For an entry adopted by
the maintainer's merge, GitHub records both the merge and the plan approval on
the tracking issue, as the [standing delivery grant](./delivery-grant.md#authorizing-delivery-operations) explains. The contract's
[Publish a third-party proposal only with permission](../../.claude/skills/agent-skill-management/references/installed-rule-changes.md#publish-a-third-party-proposal-only-with-permission)
section covers upstream publication, and its
[Route the finding, not an immediate edit](../../.claude/skills/agent-skill-management/references/installed-rule-changes.md#route-the-finding-not-an-immediate-edit)
section covers how the exposing task continues and what to report about a pending
upstream request.

<a id="gap---github-operation-names-no-rewrite-by-the-hosted-write-path"></a>

[GitHub Write Fidelity](./github-write-fidelity.md#github-write-fidelity-in-claude-code-cloud-sessions)
covers hosted writes. GitHub Operation explains how to
[compare stored bytes](../../.claude/skills/github-operation/references/body-integrity.md#obtain-and-compare-stored-bytes)
and [correct a confirmed difference](../../.claude/skills/github-operation/references/publication-and-recovery.md#correct-a-verified-body-difference).

<a id="deviation---a-breaking-change-releases-a-minor-version-not-a-major"></a>

The project explicitly maps breaking changes to a minor bump during `0.x`
under [Version Rules](../releases/versions.md#version-rules).

## The Register

This register covers gaps in the installed skills and the project's
active deviations from their rules.

<a id="gap---the-library-has-no-docker-shell-or-github-actions-workflow-skill"></a>

### Local guidance for Dockerfiles, scripts and workflows

Version 2 of the library has no skill for Dockerfiles, shell scripts or GitHub
Actions workflows. Use the [pinned linters](../../mise.toml) for each file type and the
[language-specific review criteria](../../REVIEW.md#language-lenses).

Apply the general rules in `application-security` and `code-maintainability`.
The second also covers scripts inside builds and workflows. `quality-assurance`
covers whether a built artifact starts, how CI jobs depend on each other and what
a script's result proves.
[Security](../security/index.md) covers supply chains and runner trust
boundaries. Ask the maintainer about questions these sources leave open.

#### Dockerfiles and workflows

The local linter for Dockerfiles is hadolint, and the one for GitHub Actions
workflows is actionlint.

#### Shell and PowerShell scripts

This project checks shell scripts with shellcheck and PowerShell scripts
with PSScriptAnalyzer.

### Deviation - the Claude CI review token is not bounded to read access

- **Status:** Active.
- **Rule:** `code-review`'s Running a Reviewer Safely in CI section, in
  `references/posted-review-policy.md`, the guideline on scoping the reviewer's
  credentials to the least privilege it needs and never granting write access to
  repository contents. This is the installed copy at `axross/skills` commit
  `1d021a20a58eed1762129cac9a7909d430c1d83b`, where the guideline asks for the
  same.
- **Counterexample:** the review job cannot show that the token its `gh` uses is
  bounded. The action takes the installed Claude GitHub App's grant through an
  OpenID Connect exchange, so the job's `permissions:` block does not limit it,
  and that grant can include writing contents. The workflow requests the token
  with `contents: read`, but nobody has observed whether it is narrowed. Bounding
  it with the job token needs that token passed through the action's
  `github_token` input, which changes the posting identity and needs pull request
  write scope.
- **Alternative behaviour:** request `contents: read` for the App token, restrict
  [review tools](../security/workflow-permissions.md#review-tools-and-token-access)
  and instruct the reviewer and its subagents to write only review output on the
  requested pull request. The instructions cannot reduce the token's
  permissions.
- **Rationale:** keep the distinct `claude[bot]` identity seen on
  [PR #262](https://github.com/axross/runners/pull/262#issuecomment-7494098080).
  The [upstream job-token trial](https://github.com/axross/skills/issues/1033#issuecomment-7538133109)
  produced a summary under the shared `github-actions[bot]` identity.
  Verify the author of each post on the actual round.
- **Adoption evidence:** the maintainer's answers of 2026-11-27 (PST) in the run's
  question tool, recorded at
  [#182 comment 7230279897](https://github.com/axross/runners/issues/182#issuecomment-7230279897);
  the plan-approval record at
  [#182 comment 7230663882](https://github.com/axross/runners/issues/182#issuecomment-7230663882)
  and the revision-5 approval at
  [#182 comment 7230785663](https://github.com/axross/runners/issues/182#issuecomment-7230785663);
  the maintainer's merge of the pull request for #182, which adopted the original
  entry; and, for the #244 update, the maintainer's decision of 2026-12-05 (PST), at the questions of the run for
  [#244](https://github.com/axross/runners/issues/244), to keep this deviation and
  leave the workflow unchanged, recorded at
  [#244 comment 7447508589](https://github.com/axross/runners/issues/244#issuecomment-7447508589),
  with the plan approval recorded at
  [#244 comment 7447690801](https://github.com/axross/runners/issues/244#issuecomment-7447690801),
  and adopted by the maintainer's merge of the pull request for #244; and, for the
  revision of the grounds, the maintainer's decision and plan approval of
  2026-12-08 (PST), to keep the App token and revise this entry's wording only,
  recorded at
  [#261 comment 7536777482](https://github.com/axross/runners/issues/261#issuecomment-7536777482),
  and adopted by the maintainer's merge of the pull request for #261.
  [#339](https://github.com/axross/runners/issues/339) retains the App token
  with the marketplace plugin on the maintainer's merge. For the revision for the
  shared workflow, the plan of
  [#415](https://github.com/axross/crewshed/issues/415), which states the token
  request and its exposure, adopted by the maintainer's merge of the pull request
  for #415.
- **Scope:** the Claude CI review job, its main session and its subagents.
- **Reassessment:** when the token, the job's permissions or runner, the
  allowlist, any additional tool approvals, or the rule changes, or when the
  library's entry "Deviation — Claude App token and the Actions token trial" in
  its
  `docs/operations/agent-skills.md` changes status: resolved, a blocker or an
  App-token fallback recorded, in the entry or where the entry says to record
  it, or removed or renamed. At each skills refresh, read that entry at the
  refresh's target commit and check where the entry records blockers.
  Recheck the
  [workflow properties](../security/workflow-permissions.md#review-workflow-properties)
  before changing the token. Reconcile the review identity across policy, trigger
  controls and the delivery grant.
- **Upstream status:** the library ended its trial of the job token and kept the
  App token as [its own exception](https://github.com/axross/skills/blob/1d021a20a58eed1762129cac9a7909d430c1d83b/docs/operations/agent-skills.md#deviation--claude-app-token-and-the-actions-token-trial),
  read on 2026-12-24. The library's decision supports this entry and changes nothing here. No skill
  defect is claimed.

### Deviation - proven skill copies are not read in review

- **Status:** Active.
- **Rule:** `code-review`'s Reading Surrounding Context section, in
  [`references/scoping.md`](../../.claude/skills/code-review/references/scoping.md#reading-surrounding-context):
  "Read the full file containing each changed hunk, not only the hunk."
  This is the installed copy at `axross/skills` commit
  `1d021a20a58eed1762129cac9a7909d430c1d83b`.
- **Counterexample:** the move to version 2 of the library changes 187
  generated files, and a posted review does not read a refresh of that size in
  full. The reviews of the refreshes in
  [#246](https://github.com/axross/crewshed/pull/246) and
  [#262](https://github.com/axross/crewshed/pull/262) reported the copies as not
  read. Unread required material keeps a pull request from becoming ready.
- **Alternative behaviour:** no reviewer on any route has to read a
  [proven skill copy](./independent-review.md#proven-skill-copies), a file that
  its refresh removes, or a skill removed together with its lock entry. The
  merge checks compare each copy with the library at the recorded commit.
- **Rationale:** the comparison shows what reading a copy could show about this
  repository, that it is the library's text at that commit. The library reviews
  that text itself. The alternative offered, keeping the copies required, needed
  an install split into about ten small pull requests.
- **Adoption evidence:** the maintainer's decision of 2026-12-24 in the session's
  question tool, recorded at
  [#391 comment 8024715857](https://github.com/axross/crewshed/issues/391#issuecomment-8024715857),
  accepting that a mistake in the library's own text is not caught here; the
  plan approval of the same day, recorded at
  [#391 comment 8025514573](https://github.com/axross/crewshed/issues/391#issuecomment-8025514573);
  and adopted by the maintainer's merge of the pull request for part 2 of
  [#391](https://github.com/axross/crewshed/issues/391).
- **Scope:** the installed copies under `.claude/skills/` as material under
  review, under the conditions in
  [Proven skill copies](./independent-review.md#proven-skill-copies). Skills
  that a reviewer applies, a copy that a hand-written change names as the owner
  of a rule, and every hand-written file stay required.
- **Reassessment:** when the rule changes, when the comparison check or what it
  compares changes, or when a mistake in library text reaches this repository
  that reading the copies would have caught.
- **Upstream status:** no request is filed. No skill defect is claimed.

### Deviation - links to installed skills stay relative

- **Status:** Active.
- **Rule:** `technical-writing`'s Portable targets section, in
  [`references/links.md`](../../.claude/skills/technical-writing/references/links.md#portable-targets):
  "Outside the set or in a lone document, use fixed, durable URLs. Never use
  relative or branch-relative links there." The skill repeats the rule in
  [`doc-links.md`](../../.claude/skills/technical-writing/references/doc-links.md),
  [`reader.md`](../../.claude/skills/technical-writing/references/reader.md),
  [`operations.md`](../../.claude/skills/technical-writing/references/operations.md)
  and its checks of a documentation set. Two other skills forbid linking to a
  skill, because its files can move. For every document it is
  `agent-skill-authoring` in
  [`cross-referencing.md`](../../.claude/skills/agent-skill-authoring/references/cross-referencing.md)
  and for entry files also `agent-skill-management` in
  [`entry-file-contract.md`](../../.claude/skills/agent-skill-management/references/entry-file-contract.md).
  This entry covers each of them, in the
  installed copies at `axross/skills` commit `1d021a20a58eed1762129cac9a7909d430c1d83b`.
- **Counterexample:** the documents and entry files link to the installed copies
  so that a reader opens the text in effect in the checkout. A URL fixed to a
  commit keeps showing the old text after a refresh, and the link checks do not
  notice when the skill file moves.
- **Alternative behaviour:** a document or an entry file links to an installed
  skill by relative path. A standalone export still needs fixed URLs.
- **Rationale:** the merge checks catch a link to a moved Markdown file of a
  skill, and under `docs/` also a renamed heading. They did so for
  the two links to a skill that `technical-writing` replaced.
- **Adoption evidence:** the maintainer accepted relative links to installed
  skills on 2026-12-24 in the session's question tool, first in place of names or
  unlinked paths, recorded at
  [#391 comment 8024715857](https://github.com/axross/crewshed/issues/391#issuecomment-8024715857),
  and then in place of fixed URLs, recorded at
  [#391 comment 8040080896](https://github.com/axross/crewshed/issues/391#issuecomment-8040080896);
  the plan approval of the same day, recorded at
  [#391 comment 8025514573](https://github.com/axross/crewshed/issues/391#issuecomment-8025514573);
  and adopted by the maintainer's merge of the pull requests for parts 3 and 4 of
  [#391](https://github.com/axross/crewshed/issues/391).
- **Scope:** links from `docs/`, `AGENTS.md`, `CLAUDE.md` and `REVIEW.md` to
  files under `.claude/skills/`. On 2026-12-24 the maintainer
  [declined an exception](https://github.com/axross/crewshed/issues/391#issuecomment-8040080896)
  for links from `docs/` to other repository files, and
  [#400](https://github.com/axross/crewshed/issues/400) tracks those.
- **Reassessment:** when the library's rule on links or the maintainer's personal
  skill set changes.
- **Upstream status:** no request is filed. No skill defect is claimed.

### Deviation - procedures that keep the project's own way

- **Status:** Active.
- **Rule:** five rules of the installed copies at `axross/skills` commit
  `1d021a20a58eed1762129cac9a7909d430c1d83b`. The fields below use these numbers.
  1. `software-development`,
     [Adding Dependencies](../../.claude/skills/software-development/references/change-management.md#adding-dependencies):
     "MUST add dependencies through npm rather than editing the manifest by hand".
  2. `application-security`,
     [CI Action Identity and Exposure](../../.claude/skills/application-security/references/supply-chain.md#ci-action-identity-and-exposure):
     "SHOULD select a full commit SHA when publisher trust has not been
     established or immutable action identity is required."
  3. `application-security`,
     [Build Securely](../../.claude/skills/application-security/references/supply-chain.md#build-securely):
     "MUST confirm a permissive license (MIT / ISC / Apache-2.0)". The same list in
     [Dependency Quality Signals](../../.claude/skills/application-security/references/supply-chain.md#dependency-quality-signals)
     is covered too. The rest of the rule, which rejects copyleft (GPL / AGPL)
     where it is incompatible, still applies.
  4. `agent-skill-management`,
     [Installed-Copy Drift Check](../../.claude/skills/agent-skill-management/references/refresh-and-drift.md#installed-copy-drift-check):
     "Treat exit 1 as a missed reinstall or hand edit."
  5. `agent-skill-management`,
     [Install and Refresh](../../.claude/skills/agent-skill-management/SKILL.md#distributable-skills-install-and-refresh):
     "MUST refresh all managed skills with `--skill '*'` after broad changes."
- **Counterexample:**
  1. Most tools, images, crates and actions used here are in no `package.json`.
  2. `check:action-references` fails on an action named by a commit SHA.
  3. The app needs crates under other licences, such as `MPL-2.0`.
  4. The drift script also exits with 1 when the library has moved on, or has a
     skill that is not adopted here.
  5. `--skill '*'` would install the library's whole catalogue.
- **Alternative behaviour:**
  1. A dependency that no `package.json` lists is added in the file that lists it
     and pinned as [Dependency pins](../security/dependency-pins.md) states.
  2. An action is named by its major tag, and `actions.lock` records its commit.
  3. For crates only, the accepted licences are the ones that the `cargo-deny`
     files under `cli/` and `app/` allow.
  4. `check:skill-copies` judges a copy, as
     [Skill installation](./skill-installation.md) states.
  5. The refresh command there names each skill.
- **Rationale:**
  1. Each pin still moves in the same change as its version.
  2. The lockfile is documented to fix the commit all the same, and a re-lock
     shows a new one as a diff.
  3. Those files name each accepted licence, so a crate under any other one fails
     the check.
  4. The check compares a copy with the commit that the lockfile records.
  5. Only the adopted skills are installed.
- **Adoption evidence:** the maintainer's plan approval of 2026-12-24, recorded at
  [#391 comment 8025514573](https://github.com/axross/crewshed/issues/391#issuecomment-8025514573).
  The plan states that the project keeps its present gates and values wherever
  version 2 differs. Procedures 1, 2, 3 and 5 were in force at that
  approval. The same plan describes the check in 4, which part 2 added. The merge of the pull request for part 4 of
  [#391](https://github.com/axross/crewshed/issues/391) adopts this entry.
- **Scope:** dependencies, actions and installed skills of this repository, for
  these five rules only.
- **Reassessment:** when one of the five rules or the project's procedure changes.
- **Upstream status:** no request is filed. No skill defect is claimed.

### Deviation - Claude CI reads diffs that the job prepared

- **Status:** Active.
- **Rule:** `code-review`'s
  [Running a Reviewer Safely in CI](../../.claude/skills/code-review/references/posted-review-policy.md#running-a-reviewer-safely-in-ci)
  section: "Run the reviewer against the diff read through the platform API". This
  is the installed copy at `axross/skills` commit
  `1d021a20a58eed1762129cac9a7909d430c1d83b`.
- **Counterexample:** GitHub refuses to return a diff of more than 300 files. The
  platform's diff also shows three lines of context, so a check that needs the
  rest of a changed file at the head cannot be made from it.
- **Alternative behaviour:** the job writes
  [two diff files](./claude-ci-review.md#what-a-claude-ci-round-reads) with Git
  from the merge base and the head, one of them with every line of each changed
  text file, and the reviewer reads those.
- **Rationale:** the rule's aim holds. The base is checked out, the head is not,
  and both files lie outside the workspace and every instruction path.
- **Adoption evidence:** the maintainer's decision in
  [axross/dotfiles#151](https://github.com/axross/dotfiles/issues/151) that seven
  repositories hold exact copies of one review workflow; the plan of
  [#415](https://github.com/axross/crewshed/issues/415), which states that the job prepares the diffs;
  and adopted by the maintainer's merge of the pull request for #415.
- **Scope:** the Claude CI review job.
- **Reassessment:** when the rule or the preparation changes, or when a round
  shows a prepared diff that differs from the pull request's change.
- **Upstream status:** no request is filed. No skill defect is claimed.

### Deviation - Claude CI takes unlisted files from the checkout

- **Status:** Active.
- **Rule:** `code-review`'s
  [Reading Surrounding Context](../../.claude/skills/code-review/references/scoping.md#reading-surrounding-context)
  section: where only another revision is checked out, read the reviewed revision
  by read-only retrieval or from a separate checkout, "not from the local tree".
  This is the installed copy at `axross/skills` commit
  `1d021a20a58eed1762129cac9a7909d430c1d83b`.
- **Counterexample:** a check needs a file that the pull request does not change.
  The checkout holds the tip of the default branch, and no head file is on disk.
- **Alternative behaviour:** the checkout copy counts as the reviewed content of
  a path that `head.diff` does not list, or lists with a mode change alone. A
  path through a symbolic link is judged by the file it resolves to at the head.
  The exception does not cover a path that the default branch renamed or deleted
  and the pull request changes. There the reviewer reports a gap if a check
  depends on the copy under a new name.
- **Rationale:** a merge keeps the content of a file that the pull request does
  not change, and the reviewer can read it with its file tools.
- **Adoption evidence:** the maintainer's decision in
  [axross/dotfiles#151](https://github.com/axross/dotfiles/issues/151) that seven
  repositories hold exact copies of one review workflow; the plan of
  [#415](https://github.com/axross/crewshed/issues/415), which states this use of the checkout;
  and adopted by the maintainer's merge of the pull request for #415.
- **Scope:** the Claude CI review job.
- **Reassessment:** when the rule changes, when `head.diff` stops listing every
  changed path, or when a round relies on a copy that differs from the merged
  content.
- **Upstream status:** no request is filed. No skill defect is claimed.

### Deviation - Claude CI divides a review among subagents

- **Status:** Active.
- **Rule:** `code-review`'s
  [The Reviewer Reports, It Does Not Act](../../.claude/skills/code-review/references/escalation.md#the-reviewer-reports-it-does-not-act)
  section: "Do not delegate the review elsewhere". This is the installed copy at
  `axross/skills` commit `1d021a20a58eed1762129cac9a7909d430c1d83b`.
- **Counterexample:** the review plugin hands its steps, such as the search for
  bugs, to subagents. The rule can be read as forbidding that.
- **Alternative behaviour:** the main session can use subagents of the same round.
  They are told to return their results to it, and it alone is told to post.
- **Rationale:** the review does not leave the round, and the shared workflow runs
  the plugin as published.
- **Adoption evidence:** the maintainer's decision in
  [axross/dotfiles#151](https://github.com/axross/dotfiles/issues/151) that seven
  repositories hold exact copies of one review workflow; the plan of
  [#415](https://github.com/axross/crewshed/issues/415), which states that the reviewer can use subagents;
  and adopted by the maintainer's merge of the pull request for #415.
- **Scope:** the Claude CI review job.
- **Reassessment:** when the rule, the plugin's steps or the subagents' tools
  change.
- **Upstream status:** no request is filed. No skill defect is claimed.

<a id="deviation---a-failed-claude-ci-inline-publication-gets-a-failure-notice"></a>

### Claude CI plugin review

The following exceptions become active for the Claude CI job only when
the maintainer merges the pull request implementing
[the approved #339 plan](https://github.com/axross/runners/issues/339).
They apply to the [installed copies](../../skills-lock.json) from
`axross/skills` at `1d021a20a58eed1762129cac9a7909d430c1d83b`.
Reassess them when those rules or the plugin, Action or review permissions
change. No upstream change is requested.

**Review scope.** Code Review requires [full files for changed hunks](../../.claude/skills/code-review/references/scoping.md#reading-surrounding-context).
The [first measured round](https://github.com/axross/runners/issues/258#issuecomment-7568401030)
left files unread despite a dedicated retrieval tool. Claude CI checks
[the full diff and necessary context](./claude-ci-review.md#what-a-claude-ci-round-reads)
to focus on what can affect the change. It may omit unrelated unchanged
lines, and [proven skill copies](#deviation---proven-skill-copies-are-not-read-in-review).
Missing required material still blocks completion.

**Posting.** [Project-adopted arrangements](../../.claude/skills/code-review/references/posted-review-policy.md#project-adopted-review-arrangements)
allow [native posts](../../REVIEW.md#adopted-review-arrangements).
A successful inline can conceal another pending write. Retain
[the failure notice adopted in PR #297](https://github.com/axross/runners/pull/297)
under the [current posting rule](../../REVIEW.md#claude-ci-publication-failures)
so the requester receives the affected finding. The maintainer accepts
the risk that a silent omission may go undetected.

**Dependencies.** Application Security permits [trusted Action tags](../../.claude/skills/application-security/references/supply-chain.md#ci-action-identity-and-exposure),
and the project names the Action by its major tag like every other action, with its
commit recorded in [`actions.lock`](../../.github/workflows/actions.lock) under the
[project's rule](../security/dependency-pins.md#claude-ci-dependency-exceptions), so
the Action no longer departs from the project's own pinning rule. The marketplace
plugin updates at runtime outside [dependency locking](../../.claude/skills/application-security/references/supply-chain.md#build-securely).
The maintainer accepts those updates to avoid maintaining a vendored
copy. Revisit the exception when workflow dependency locking changes.
