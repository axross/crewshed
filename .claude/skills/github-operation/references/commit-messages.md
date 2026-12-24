# Commit Messages and Pull Request Titles

Apply this reference before writing any text that becomes a commit message: a local commit, a commit a GitHub operation creates, a pull request title, and a pull request body where the merge settings make it part of the message. These rules apply to any Git repository. The [merge behavior](#follow-the-text-through-the-merge) is GitHub's.

A wrong type or a missing breaking mark can publish a wrong version or skip a release, and published history is not rewritten. A **mark** below is text a tool reads to choose a release: a type, `!`, a breaking footer or the tool's own words.

## Find the Rules

A rule may exist only in configuration. A tool's name, or the label "Conventional Commits", does not fix which marks are read. Two kinds of source state rules:

- what reads the message: a release or versioning tool and the CI step that runs it, a commit linter, a hook, a CI check or a GitHub ruleset
- what people wrote: contributor documents and the agent file

- MUST look for both kinds, reading the configuration and the version in use, such as the locked package or the action reference and its inputs.
- MUST check, where you can read them, the [GitHub rules](https://docs.github.com/en/rest/repos/rules#get-rules-for-a-branch) for the branch you push and the one the message merges into. A `commit_message_pattern` rule is in no repository file.

## Settle What to Write

What the release tool reads decides what gets released, and the written rule states intent. Both outrank anything this reference says about a format.

- MUST write a message that satisfies every source.
- MUST ask the human before writing where:
  - no message can satisfy them all, whether a document conflicts with a tool, a tool with another tool or a document with another document
  - neither you nor the person merging can put a mark the change needs into the message
  - a required form would add a mark the change does not call for
- MUST, where only the person merging can add a mark, write your text and report what to add.
- MUST check each message before committing, with the project's own checker where one exists.
- MUST NOT change configuration or skip a check to make a message pass.

A release that the tool makes for every commit, or by the repository's own configuration, is the repository's choice and needs no question.

Where the repository states no rule and nothing reads its messages, history shows a habit, not a rule. You MAY follow its style, but MUST write a plain summary.

- MUST state a breaking change in words wherever no rule or tool names a mark for it.

## Write a Conventional Commit

Where the repository uses [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/), its own rule and tool outrank this section.

```text
<type>[(scope)][!]: <description>

<optional body>

BREAKING CHANGE: <what breaks and how to adapt>
```

Choose the type from what the change delivers. `feat` adds a feature and drives a minor release. `fix` corrects a bug and drives a patch release. Types such as `docs`, `refactor`, `test`, `build`, `ci` and `chore` describe other work, within the set the repository allows.

- MUST use `feat` for a new feature and `fix` for a bug fix.
- MUST mark a breaking change, whatever its type, with both a `BREAKING CHANGE:` footer after a blank line and `!` before the header's colon, so that a reader of either sees it. The next two rules are the only exceptions.
- MUST leave the footer out only where the message cannot take one, as in a title.
- MUST leave `!` out where a tool that reads the header is found not to parse it, as with [semantic-release's default preset](#semantic-release), or where the repository's rule forbids it, and only there.
- MUST, where a title cannot show a break to the tool, say so there in plain words and tell the human the footer the merge message needs.
- MUST write a pull request title as a header of the same form.
- MUST, where the repository says nothing else, write an imperative description with no final period, in a header of about 72 characters, so headers read alike in history and release notes and are not cut off in one-line views.

## Check What the Tool Reads

For another tool or configuration, read its own matching rules.

### semantic-release

[`@semantic-release/commit-analyzer` 14.0.0](https://github.com/semantic-release/commit-analyzer/tree/v14.0.0#readme) uses the `angular` preset unless configured otherwise. That preset's [header pattern](https://github.com/conventional-changelog/conventional-changelog/blob/conventional-changelog-angular-v9.4.3/packages/conventional-changelog-angular/src/parser.js) does not read `!`:

- `feat!: …` without a footer releases nothing.
- A `BREAKING CHANGE:` footer gives a major release. `BREAKING-CHANGE:` is not read.

The `conventionalcommits` preset (10.4.3) [reads `!`](https://github.com/conventional-changelog/conventional-changelog/blob/conventional-changelog-conventionalcommits-v10.4.3/packages/conventional-changelog-conventionalcommits/src/parser.js).

### codacy/git-version

Its `minor-identifier` and `major-identifier` inputs set the marks. Unless the workflow sets them, the defaults come from the action version referenced. Where nothing passes them, as when the tool is run directly, they come from the tool's own version. A separate input, `tool-version`, chooses the program that matches them and defaults to the latest release. It tests body lines too and counts any other commit as a patch. It lowercases each line before matching, so a configured plain string with a capital letter never matches and a `/regex/` has to match lowercase text.

- With the action from 2.5.3 to [2.8.8](https://github.com/codacy/git-version/blob/2.8.8/action.yml), the defaults are `feature:` (minor, anywhere on a line) and `breaking:` (major). `feat:`, `!` and a breaking footer do nothing there.
- From [tool version 2.8.4](https://github.com/codacy/git-version/blob/2.8.4/src/git-version.cr), a major mark, `breaking:` or a configured string, counts only at the start of a line. Before it, it counts anywhere.
- The action at [2.9.0](https://github.com/codacy/git-version/blob/2.9.0/action.yml) also reads `feat:`, `!` and a breaking footer, and its default marks, `feature:` included, count only at the start of a line, though a tool pinned below 2.9.0 can match the `breaking` ones anywhere.

## Keep Stray Marks Out

A mark in a body line, a pull request body or a commit list can release a version too. semantic-release reads `BREAKING CHANGE` in any capitals at the start of any body line, so "Breaking change: none" releases a major version. With `conventional-commits-parser` [before 7.1.2](https://github.com/conventional-changelog/conventional-changelog/blob/conventional-commits-parser-v7.1.1/packages/conventional-commits-parser/src/regex.ts), no colon is needed and spaces, `*` or `|` may come first. A wrapped line starting "Breaking change detection" or a table row then does the same. [From 7.1.2](https://github.com/conventional-changelog/conventional-changelog/blob/conventional-commits-parser-v7.1.2/packages/conventional-commits-parser/src/regex.ts), it needs the colon, and still accepts a leading `*`.

- MUST NOT put a mark the change does not call for into a message, or into a body or commit list that reaches one. Reword text that only quotes or discusses a mark.
- MUST NOT, unless the change is breaking, start any line of a message, or of a body that reaches one, with "breaking change", even after spaces, `*` or `|`.

## Follow the Text Through the Merge

Which text reaches the default branch depends on the merge method the human picks and the repository's settings:

- **Merge commit:** the branch's commits arrive as written, plus a merge commit whose message follows `mergeCommitTitle` and `mergeCommitMessage`.
- **Rebase:** the commits arrive with their messages. The pull request title and body do not.
- **Squash:** the message follows `squashMergeCommitTitle` and `squashMergeCommitMessage`. Under [GitHub's default](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/configuring-commit-squashing-for-pull-requests), a pull request with one commit takes that commit's message, not the pull request title. With more commits, it takes the title and the commit list. Other settings build it from the title, the body or the commit list.

Without write access, the REST repository response omits these settings, while the [GraphQL `Repository` object](https://docs.github.com/en/graphql/reference/repos#object-repository) returns them.

- MUST establish the merge method and read these settings, then shape every source you control so that the default message is right.
- MUST, where the method or the settings cannot be established, put the mark in every candidate source that can hold it, and say so.
- MUST report what you could not set. Merging is the human's.

## Recheck After a Later Push

A new commit on an open pull request can add a break or a feature, and can change which text the merge defaults to.

- MUST check the title, and the body where it is part of the message, against the whole change after such a push, and report any mark the human now needs to add.

## Repair a Wrong Message

What can still be corrected depends on where the message has reached.

- MUST NOT amend or rewrite a commit without permission.
- MUST correct the text a merge will use where you can still set it, such as the title or body. Otherwise, as when a one-commit squash takes the commit's own message, tell the human what the merge message needs, or ask to rewrite.
- MUST, where the message has already reached the pull request's base branch or the branch the release tool reads, report what was released or skipped, rewrite nothing there and leave the remedy to the human.
