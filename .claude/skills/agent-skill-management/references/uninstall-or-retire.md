# Uninstall or retire a distributable skill

## Uninstall for one consumer

A path can serve multiple hosts, and the CLI may count the source itself as an install. Identify the consumer project, host and scope (project or global), separate source and installed entry. Resolve symlinks through parent directories and the final entry. Identify every reader of the backing directory and all installations the lock entry covers, including independent copies in other roots.

In this project-scoped example, `.claude/skills/example-skill` is a host-specific symlink to `.agents/skills/example-skill`, which Codex also reads. After checking that the final entry is a symlink and resolves to that shared directory, detach just the Claude link from the consumer project root:

```sh
unlink .claude/skills/example-skill
```

The shared directory and its lock entry still serve Codex. If two hosts read the very same entry directly, removing a filesystem entry cannot disable the skill for just one of them. Use a host-specific discovery setting if one is available.

An unscoped removal in [skills v1.7.6](https://github.com/vercel-labs/skills/tree/v1.7.6) targets all supported agent roots, including `skills/` in some layouts. Even with `--agent`, the CLI can delete a shared directory if it misses a reader. It can also retain the directory and lock entry if another detected agent's install path happens to coincide with the backing directory or the source.

If only the target host reads the installed directory but its lock entry also records an independent copy, remove just the verified consumer directory and retain the lock entry for the other copy.

For a project where Codex alone reads `.agents/skills/example-skill` and its entry in `skills-lock.json` represents only that installation, the intended removal covers both. Once you have verified these conditions and located the separate source, run from the consumer project root. Substitute the [consumer project's recorded CLI version](./refresh-and-drift.md#the-lockfile) if it differs from the example.

```sh
npx --yes skills@1.7.6 remove example-skill --agent codex
```

Inspect the directory and lock entry even when the CLI reports success. If either remains, resolve the apparent reader's path and ownership. Preserve anything another consumer uses. If you confirm no remaining consumer needs the installed directory, remove only that directory. Once all installations represented by the entry are gone, retry the scoped uninstall. If the entry persists, use the project's lockfile reconciliation procedure and verify that only the stale entry changed. If the project has no such procedure, report the stale entry as incomplete cleanup and preserve the source.

**Guidelines:**

- MUST identify the requested consumer and affected paths before removal. Choose an operation confined to that scope.
- MUST verify that a removed link or consumer directory is gone. For a host-specific discovery change, verify that discovery is disabled for that host and the shared path remains readable.
- MUST verify the separately maintained source is intact and other consumers can still read their copies through their own paths. Check the lock entry against the installations it still represents.

## Retire at the source

Retirement withdraws a skill from its owner's catalog and future installs. Locate the owned source (e.g. `skills/example-skill/`), managed copies, host links, lock entries, written catalog and routes. Independent installs in other projects belong to their consumers.

For an owner with the shared layout above, first unlink the verified host link. Once Codex is the last reader and its installation is the last one recorded by the entry, run the scoped uninstall above from the owner's project root and inspect the managed directory and lock entry. Remove the identified source directory and update its catalog and routes. If the CLI counted that source as an installation, retry the scoped uninstall after source removal. Apply the last-consumer cleanup above to any remaining managed copy or stale lock entry.

**Guidelines:**

- MUST establish that the requested change retires the owned distributable before deleting its source.
- MUST verify the retired source, managed copies, links, lock entries and applicable catalog references are gone. Check that unrelated skills and their entries remain intact.
