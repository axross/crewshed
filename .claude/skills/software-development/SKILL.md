---
name: software-development
description: Working on any project task, including read-only API questions, with a baseline for changing and verifying what consumers receive. Domain practices govern affected code, conduct governs external evidence and non-project work, change workflows govern progression and project policy sets commit and PR titles. Covers planning and sizing, caller compatibility, implementation, refactoring, comments, dependencies, format and lint loops, failed checks, installed versions, output verification and pull request descriptions. For tests, dev servers, builds, lint or deploys, find the documented command or ask.
user-invocable: false
---

# Software Development

Check an API claim, change an existing caller or verify what consumers receive. Apply the practices for each affected responsibility. Read applicable references in full before judging, since an exception can change the decision. Where order is open, derive steps locally. Walkthroughs age as models improve.

Requirement terms such as MUST, SHOULD and MAY follow [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119.html).

## Independent Operations

Batching saves trips. Missing inputs invalidate calls. Between incremental changes, follow [Make Incremental Changes](./references/change-management.md#make-incremental-changes).

**Guidelines:**

- MUST issue independent operations in the same turn.
- MUST wait when an earlier result determines a later operation's target, arguments or necessity.

See [independent-operations.md](./references/independent-operations.md) for:

- deciding whether candidate reads, checks or other operations depend on each other
- reasoning about repeated input costs or choosing batches within incremental changes

## Code Quality

Lint fixes can undo formatting.

See [code-quality.md](./references/code-quality.md) for:

- edits, format then lint, rerunning both after lint fixes
- language rules and imports

## Comments

Duplicate explanations drift as code changes.

See [comments.md](./references/comments.md) for:

- deciding when declarations need doc-comments under project and lint rules
- explanatory comments in tests with names or titles
- source comments, voice, admissibility, TODOs and fields without comment syntax

## Change Management

A symptom can appear far from the cause. Fixing it locally can break another caller.

See [change-management.md](./references/change-management.md) for:

- task scope, preserving existing callers' behavior and refactoring without changing routes
- correcting defects or review findings, tracing causes to their owners
- shared failures, competing remedies and temporary mitigation
- independent verification of incremental changes
- finding existing patterns and weighing new dependencies

## Project Documentation

A guessed command can pass the wrong suite.

See [project-docs.md](./references/project-docs.md) for:

- consulting contributor docs before project operations
- asking a human about missing commands
- recording a working answer with approval

## Living Documentation

Readers rely on current behavior even while a project plans its replacement. Route both needs explicitly so neither audience loses its answer.

**Guidelines:**

- MUST consult the project's living documentation capability, where available, whenever a change touches behavior that documentation describes. Follow its own reading and correction rules for the product, domain vocabulary, behavior, decisions and any conventions and operations in that tree. Without it this route adds no obligation.
- MUST distinguish future specifications from current descriptions. Use technical writing practices for both: their requirements guidance for what to build and their living documentation guidance for what exists. When both apply, use each for its own time frame. Without such practices, keep proposed behavior distinct from current facts.

## Verification

A gate can pass while the user still sees the defect. Match each claim to a check that could disprove it.

See [verification.md](./references/verification.md) for:

- mapping files to affected outputs before selecting checks, even for prose
- planning fragile obligations, independent expectations and distinguishing checks before execution
- manual checks of consumer output before completion alongside automated gates
- device checks on simulators and emulators or by humans on physical devices
- shared device settings, restoration after failure and whether to uninstall a build
- diagnosing failures, even identical base and current errors, across regressions, baseline defects, local or generated state and unavailable checks
- integrated results, governing rules and valid exceptions separately from skill acquisition
- evidence limits by revision, scope, platform, tier and stage, including skips and insufficient checks
- fixes and review changes that must achieve the goal and preserve required behavior

## Current External Documentation

Latest API docs can describe a different release.

See [current-docs.md](./references/current-docs.md) for:

- vendor claims and read-only API questions by installed version and official source
- refreshing official docs before changing behavior governed by fast-moving dependencies or editing configuration or discovery files that can break tools or agent discovery

## Commit Messages

Headers can drive releases. For commits and PR titles, follow the repository's rule, including how it marks a breaking change. Where it is silent, summarize the change and flag breaks explicitly. Where GitHub practices are available, use them to find the rule and the text a merge keeps.

Put no closing keyword or `@`-mention in a commit you write unless the repository's rule asks for one, since copies can trigger automation and notifications again. A PR body still links its issue, even where GitHub copies the body into a commit.

## Pull Request Size

Large diffs slow review and hide defects.

See [pull-request-size.md](./references/pull-request-size.md) for:

- planning, growth during implementation and writing or reviewing large changes
- project limits or defaults, counting files and lines and documenting exceptions
- the human owner's decision on an oversized unsplit change
- ordered splits under one tracking issue, merge sequence and final closure

## Pull Request Descriptions

Reviewers need the reasons the diff cannot show.

See [pull-request-descriptions.md](./references/pull-request-descriptions.md) for:

- writing or updating a body for developers in about 200 words of prose
- motivation first, template use even through an API and issue linking
- diff-verifiable and designated out-of-tree criteria, evidence links and risks
- local checks excluded by CI, including after a push
- settled choices, reviewer guidance and updates across rounds

## Topic-Specific Skills

One file can serve several contracts.

See [topic-specific-skills.md](./references/topic-specific-skills.md) for:

- selecting by responsibility before planning, explanation, edits, checks or review
- bounded discovery versus judgments needing full bodies and applicable references
- reassessing before newly affected work or when guidance is unavailable
