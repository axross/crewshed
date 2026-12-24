# Pull Request Size

Check size when planning, when a change grows, when writing or reviewing a potentially large pull request and whenever one issue needs multiple pull requests.

## Why Size Has a Target

Large diffs slow review and leave more files unread. Estimate early so the reviewer can inspect every file and the human owner can decide on oversized work before it exists. Use [change-management.md](./change-management.md) for the scope of the work itself.

## The Target

Count changed files and their lines after [Exceptions](#exceptions). Count additions and deletions separately so replacing a line counts twice.

**Example:**

> A pull request edits 9 files, deletes 4 more, and regenerates a lockfile with thousands of changed lines. The deleted files and the lockfile are left out, so it is measured on the 9 edited files and their lines.

**Guidelines:**

- SHOULD keep a pull request within the pull request size target: no more than 15 changed files and no more than 1,000 changed lines (additions plus deletions), after leaving out excepted files and their lines.
- MUST read the boundary as exceeding the target only when the pull request changes more than 15 files or more than 1,000 lines; one with exactly 15 files and exactly 1,000 lines is within it.
- MUST apply a project's own pull request size numbers, where its conventions state them, in place of these defaults, and these defaults where it states none.

## Exceptions

A reviewer can regenerate a lockfile or recognize an already reviewed revert. A file’s length can overstate the work of checking what depends on it when the whole file goes away. Apply each exception narrowly so one mechanical edit cannot hide unrelated changes.

- By file, in any pull request: lockfiles; generated or vendored files, including installed skill copies; and deleted files.
- By pull request, only when the whole pull request is one: a revert of merged changes, or a mechanical bulk change such as a rename or a search-and-replace.

**Guidelines:**

- MUST leave lockfiles, generated or vendored files (including installed skill copies) and deleted files out of the count, file by file and with their lines, in any pull request.
- MUST treat a revert of merged changes, or a mechanical bulk change such as a rename or a search-and-replace, as an exception only when the whole pull request is one, and MUST NOT measure such a pull request.
- MUST measure in full, apart from the by-file exceptions, a pull request that mixes a revert or a mechanical bulk change with other changes.
- MUST say in the description which exception the pull request relies on and why.

## Planning a Change That Would Exceed It

Split before implementation when possible. Retrofitting boundaries can leave parts impossible to review or merge independently.

One issue keeps the goal visible across the ordered, single-purpose pull requests in its approved plan.

**Guidelines:**

- SHOULD plan a change expected to exceed the pull request size target, before implementing it, as several single-purpose pull requests under one tracking issue, the approved plan listing them in order.
- SHOULD make each part pass its checks and be reviewable and mergeable on its own, so that merging the parts one at a time never leaves the default branch broken between them.

## A Change That Is Not Split

Size alone cannot tell you whether the parts can merge independently. Ask the human owner every time, including when growth appears mid-change. Their decision applies to that change alone.

**Guidelines:**

- MUST report to the human owner a change that exceeds the pull request size target and is not planned as several pull requests, whether that is known at planning time or found during implementation, and MUST NOT deliver it as one pull request on the author's own decision.
- MUST record the owner's decision to split as a revision of the approved plan that lists the parts in order.
- MUST record the owner's decision to deliver the change as one pull request in the description as settled, naming who decided and why, as [Settled Decisions](./pull-request-descriptions.md#settled-decisions) requires of any decision settled with a stakeholder.
- MUST NOT present such a decision as one of the exceptions above.

## Linking and Merging a Split Change

Closing early hides outstanding work. Independent targets let each part merge in plan order without relying on another branch.

**Guidelines:**

- MUST have the parts of a split change merged into the default branch one at a time, in the plan's order, and MUST NOT open one against another part's branch.
- MUST refer to the tracking issue in each part before the last without a closing keyword (for example `Part of #123`), and MUST close it only from the last part, per [Issue Linking](./pull-request-descriptions.md#issue-linking).
- MUST follow a project's own delivery policy for merge order and linking where it states one, which prevails over these defaults.

## Ownership of the Rules

Apply the owner's rules when they differ from a default below. This keeps local approval and delivery authority intact.

| Rule                                               | Owner                                           | Here                                                    |
| -------------------------------------------------- | ----------------------------------------------- | ------------------------------------------------------- |
| Target, counting, exceptions, description          | development baseline                            | stated                                                  |
| Planning as several pull requests and listing them | change loop                                     | stated as a sizing rule; approval and revision deferred |
| Merge order and linking                            | delivery policy, through the issue-linking rule | stated as the default; a project's policy prevails      |
| Putting an unsplit change to the owner             | conduct                                         | the decision is stated; how it is asked is deferred     |

**Guidelines:**

- MUST consult the project's change-loop practices for approving and revising the plan of a split change, where present; where absent, MUST record the split and its order in the tracking issue.
- MUST consult the project's conduct practices for putting the decision on an unsplit oversized change to the human owner, where present; where absent, MUST still take the change to the human owner before it is delivered as one pull request.
