---
type: Convention
title: "Commit messages and pull request titles"
description: "Write and check a commit header, a breaking change marker, a body and a pull request title."
---

# Commit messages and pull request titles

This repository follows
[Conventional Commits v1.0.0](https://www.conventionalcommits.org/en/v1.0.0/)
for commit messages and pull request titles. No hook or CI job checks them, so
their author MUST [check them](#check-a-message).

A commit's type and breaking marker decide what it releases.
[Version Rules](../releases/versions.md#version-rules) states that mapping and
how each merge method carries a message to `main`.

## Header

The first line has the form `<type>[(scope)][!]: <description>`, for example
`feat(cli): add a status command` or `docs: correct project terminology`.
SHOULD model a new header on the closest example.

**Guidelines:**

- MUST keep the header on one line, with exactly one space after the colon.
- MUST write a short imperative description that states the change accurately.
  MUST NOT end it with a period.
- SHOULD keep the header within about 72 characters.
- MUST write the type in lowercase, because another spelling can release
  nothing.
- SHOULD write the scope in lowercase, and MUST read types and scopes
  case-insensitively.
- MUST use a noun that names the affected part as the scope, such as `cli`, `app`
  or `host`. SHOULD omit the scope when no single part is primary.

## Types

Choose the type from what the diff delivers. MUST use `feat` for a user-facing
feature and `fix` for a user-facing bug fix.

| Type       | Use it for                                                |
| ---------- | --------------------------------------------------------- |
| `feat`     | A user-facing feature                                     |
| `fix`      | A user-facing bug fix                                     |
| `build`    | The build system or external dependencies                 |
| `chore`    | Housekeeping that fits no other type                      |
| `ci`       | CI/CD configuration, including pipeline and host settings |
| `docs`     | Documentation only                                        |
| `style`    | Formatting or whitespace only                             |
| `refactor` | A code change that neither fixes a bug nor adds a feature |
| `perf`     | A performance improvement                                 |
| `test`     | Adding or correcting tests                                |
| `revert`   | Reverting an earlier commit                               |

Dependabot writes `build(deps)`, `build(deps-dev)`, `ci(deps)` or
`chore(deps-dev)` under
[`.github/dependabot.yml`](../../.github/dependabot.yml).

## Breaking changes

```text
refactor(config): read settings from a single file

Loading one file makes configuration order predictable.

BREAKING CHANGE: config.local.json is no longer read. Move its settings
to config.json.
```

**Guidelines:**

- MUST mark a breaking change of any type with `!` immediately before the colon,
  a breaking footer or both. With `!` alone, the description itself MUST state
  what breaks.
- MUST write a breaking footer as uppercase `BREAKING CHANGE` or
  `BREAKING-CHANGE`, then a colon, a space and what breaks.
- MUST explain the impact and the migration in the commit, and carry both into
  the release notes.
- MUST NOT start another body line with `breaking change` or `breaking-change`,
  in any letter case, followed by a colon or a space. [Version
  Rules](../releases/versions.md#version-rules) counts it as breaking, even
  after spaces, `*` or `|`.

## Body and trailers

**Guidelines:**

- MAY add a body for context, rationale or migration notes. Use one when the
  diff does not show the reason. SHOULD wrap it at about 72 characters, except
  for URLs and code.
- MUST leave exactly one blank line after the header, and one between the body
  and the trailers.
- MUST write a trailer as one word, then either a colon and a space or a space
  and `#`, then its value: `reviewed-by: Z` or `refs #123`. Use hyphens for
  spaces in the word. Only `BREAKING CHANGE` may contain a space.
- MUST read other trailer words case-insensitively, and SHOULD write them in
  lowercase. A value MAY continue over several lines, until the next trailer
  or the end of the message.
- MUST NOT put a closing keyword, such as `Closes #1`, in a commit message. It
  belongs in the pull request body.
- MUST write a revert as `revert: <the reverted commit's header>`, such as
  `revert: feat(cli): add a status command`, and put Git's
  `This reverts commit <sha>.` line first in the body. Reword Git's default
  `Revert "..."` header to that form. The release cancels the pair only when the
  header and hash match, under [Version
  Rules](../releases/versions.md#version-rules).

## Pull request titles

A title can become a permanent commit subject on `main`.

**Guidelines:**

- MUST write every pull request title as a commit header, with the same type,
  scope, description and breaking marker rules.
- SHOULD use the type of the primary change when a pull request spans several.
- MUST keep body text and trailers out of the title. Put them in the pull request
  description.
- MUST write issue titles in plain descriptive prose. An issue states the problem
  or the deliverable.

## Check a message

SHOULD run this on a whole message before committing, and on a proposed
title. Pipe the message into it, or put a file path after the closing
quote:

```sh
node -e '
const [header = "", ...rest] = require("fs")
  .readFileSync(process.argv[1] ?? 0, "utf8").replace(/^\uFEFF/, "")
  .split(/\r?\n/).filter((line) => !line.startsWith("#"));
const [, type, scope, text = ""] = header.match(/^([a-z]+)(\([^)]*\))?!?: (.*)$/i) ?? [];
const types = /^(feat|fix|build|chore|ci|docs|style|refactor|perf|test|revert)$/i;
const errors = Object.entries({
  "empty message": !header.trim(),
  "header is not <type>[(scope)][!]: <description>": !type,
  "type is not allowed": type && !types.test(type),
  "empty scope": scope && !scope.slice(1, -1).trim(),
  "empty description": type && !text.trim(),
  "description ends with a period": text.endsWith("."),
  "second line is not blank": rest[0]?.trim(),
  "breaking footer is not uppercase": rest.some((line) =>
    /^breaking[ -]change(:| #)/i.test(line) && !/^BREAKING[ -]CHANGE/.test(line)),
  "type is not lowercase": types.test(type) && /[A-Z]/.test(type),
}).filter(([, failed]) => failed);
for (const line of rest)
  if (/^[ *|]*breaking[ -]change[: ]/i.test(line) && !/^BREAKING[ -]CHANGE: /.test(line))
    console.warn("warning: this line marks a breaking change: " + line);
if (header.length > 72) console.warn("warning: header is over 72 characters");
for (const [reason] of errors) console.error("error: " + reason);
process.exit(errors.length ? 1 : 0);
'
```

Exit `0` means the message passed, and a warning does not fail it. On any other
exit, MUST correct the message, or supply one the command can read, and run it
again. The command ignores lines that start with `#`.

The command cannot judge meaning. MUST still check that the type and scope fit
the diff, that one space follows the colon and that the trailers are correct.
MUST check a rewritten message again, its breaking marker included.
