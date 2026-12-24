# Diagnose a skill refresh

## The Lockfile

Like `package-lock.json`, `skills-lock.json` makes installs reproducible and drift detectable. Commit it. Each distributable entry records `source`, `sourceType` and a `computedHash` of installed content. Repository-local skills have no entry.

Since `skills@1.5.22`, `local` sources use `/`-separated paths relative to the lockfile directory for portability across checkouts and platforms. The CLI falls back to absolute paths only if no relative path exists, as across filesystem roots. Even a single-skill refresh normalizes **every** `local` source. Older versions write absolute paths, so either spelling can appear depending on the last installer.

Verified against the [`v1.5.22` release notes](https://github.com/vercel-labs/skills/releases/tag/v1.5.22), published 2026-08-05.

Refreshing your own edited local source leaves pins alone. A source pin and the CLI version have different purposes. Changing CLI version can rewrite unrelated entries. With no recorded version, use plain `npx skills` by default.

**Guidelines:**

- MUST commit `skills-lock.json` and regenerate it by running the install command, never by hand-editing.
- MUST treat a `computedHash` change with no corresponding source edit as install drift to investigate, not to blindly commit.
- MAY pin a non-local installed skill source to a revision.
- MUST NOT update a pin on a non-local skill source automatically; a pin refresh is a deliberate, scoped change that re-checks recorded deviations.
- SHOULD treat a CLI "update available" result as information, not as a reason to refresh.
- SHOULD run the CLI at the version the project recorded for its lockfile, in place of the bare `npx skills` in the install commands, and record that version where contributors will find it; where none is recorded and the bare form aborts with `could not determine executable to run`, retry once with an explicit version specifier (`npx --yes skills@latest …`).
- SHOULD treat a diff confined to equivalent spellings of `local` `source` paths, with unchanged hashes, as path normalization. Resolve each path from the lockfile directory to confirm it still identifies the same source. Check which CLI version last ran the install if the spellings alternate.

## Installed-Copy Drift Check

Run the bundled offline Node.js script before an install can overwrite an unexpected edit. It compares each distributable directory file by file, byte for byte, using only Node built-ins.

**Example:**

```bash
# Substitute the skill root the host reads (.claude/skills, .agents/skills, …).
node skills/agent-skill-management/scripts/check-installed-copies.mjs skills .claude/skills
```

Pass actual source and install roots. Expect `OK`, `LOCAL` or `DRIFT` and a summary. Drift includes missing, extra or changed files, missing installs and sourceless installs unless declared with `--local <name>` (repeat per local skill). The script ignores the lockfile because it cannot show later edits.

It exits 0 when every installed copy matches, 1 on drift, and 2 on a bad invocation or a root that is not a directory.

**Guidelines:**

- MUST check after every distributable change. Treat exit 1 as a missed reinstall or hand edit. Never fix drift by editing the installed tree.
- MUST supply both roots on every call, gates included. Guessing the layout risks a meaningless empty pass.
- MUST declare all repository-local skills via `--local` or the set in the project's own script copy. Inferring local status hides deleted sources.
- SHOULD wire it into the project's merge gate: it is offline and deterministic, which is exactly what a gate needs.
