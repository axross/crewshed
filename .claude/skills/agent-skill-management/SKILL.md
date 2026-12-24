---
name: agent-skill-management
description: Checking which agent skill is active, tracing a source change to its installed copy, and deciding where guidance belongs (instructions, docs, host configuration or a skill). Use when adding, editing, renaming, moving or removing skills, choosing a tier, auditing or writing an agent entry file, diagnosing drift, masking or missing discovery, checking actor-local acquisition, recovering lost text or reporting a defective loaded rule. Authoring owns metadata, development and review own task selection and output assessment, and project policy and host operations own safeguard activation and commands. Covers targeted refresh, lockfiles, safeguard qualification and retention.
user-invocable: false
---

# Agent Skill Management

When you place, change or troubleshoot guidance, trace it from the editable source to the actor who needs it. Derive routine steps from ownership and evidence because fixed walkthroughs age as models improve.

For a change, identify the [tier](#choosing-a-tier). Edit [local skills](#repository-local-skills) in place. For distributables, [check drift](#lockfile-changes-and-installed-copy-drift) before [refreshing](#distributable-skills-install-and-refresh) to protect unexpected edits, then inspect the lockfile and verify installed bytes. [Verify](#verification) either change.

For session checks start with [active loading](#discovery-and-active-loading). A matching copy can be masked, and a load can omit text an actor needs. Use actual project paths and resolve symlinks where hosts share an installation. Examples use `skills/` for source and `.claude/skills/` or `.agents/skills/` for the host skill root.

Keep the advertised routes accurate and make unfinished maintenance visible.

**Guidelines:**

- MUST sync any written skill index per project authoring conventions on addition, rename, move or removal in either tier. Without one, each `description` alone advertises applicability and no index is owed.
- MUST finish tasks touching skills or loading by reporting maintenance as **performed** (source, installed copy or lockfile changed), **skipped** (unneeded, say why) or **blocked** (needed, state obstacle).

The RFC 2119 keywords in this document are to be interpreted as described in [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119.html).

## Is the Material a Skill?

**Does the material need to surface unasked during matching work?** Discovery is the one advantage of a skill over a document. Every description competes for space on every task, even when the guidance never applies.

Split a mixed incident before assigning ownership. Who a project requires an agent to assign, how to verify assignment across projects and which permissions a host grants can have three different owners.

| The material is…                                                                      | Route it to                                                                                        |
| ------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| What the product is, means, does, and is constrained by                               | The project's own living documentation of the product                                              |
| A project-specific obligation for agents alone                                        | The project's agent instructions, such as `AGENTS.md`, or a document they route to                 |
| How human contributors and agents lay out, write, build, operate, and run the project | The project's contributor documentation                                                            |
| An actual personal, host, or environment preference or configured value               | That owner's supported configuration surface and workflow                                          |
| A capability that needs discovery while a matching task or surface is being worked on | Its existing skill owner, or [Choosing a Tier](#choosing-a-tier) below if a new skill is justified |

Configuration owns the setting itself. A host runbook can explain its workflow, but copying a portable rule into personal settings creates competing versions. Respect explicit project placement policy and the active host's instruction hierarchy.

Portability cannot decide whether you need a skill. A repository layout guide and a layout skill are equally project-specific.

**Guidelines:**

- MUST decide this before [Choosing a Tier](#choosing-a-tier), even for additions to an existing skill.
- MUST split mixed guidance by project scope, intended actor, and actual environment dependence before assigning each statement its owner.
- MUST keep reusable procedures with their capability owner, out of project instructions and personal settings. Use the supported configuration workflow for actual settings.
- MUST NOT create a skill when always-loaded instructions can already route to the material on demand. One line there costs the project's sessions little and other projects' skill listings nothing.
- MUST place an agent-only obligation that only some tasks need as [Agent Entry Files](#agent-entry-files) says, since every session loads the entry file.
- MUST retire a reclassified skill under applicable change gates. Move its content to the owning instructions, documentation or supported configuration and remove the skill so readers get one answer.

## Choosing a Tier

**Would this work unchanged in another project?** The answer determines whether consumers can share a source.

- **Distributable.** A self-contained skill names no repository-specific file, workflow or layout. Author under `skills/<name>/` and install with the CLI.
- **Repository-local.** A project's tailored authoring rules, change loop or diff review policy can encode its process as a capability. Commit it under the host skill root, such as `.claude/skills/<name>/` or `.agents/skills/<name>/`.

**Guidelines:**

- MUST choose exactly one tier by portability after [establishing the need for a skill](#is-the-material-a-skill) and before writing `SKILL.md`.
- MUST NOT store a repository-local skill under the source directory or manage it with `npx skills`; it never appears in `skills-lock.json`.
- MUST move deliberately when scope changes. For example, move a generalized local skill to `skills/<name>/` and reinstall with the CLI. Never keep a copy in both tiers.
- MAY locate a distributable's recorded source in `skills-lock.json`. If the entry is missing, check for a separate source or confirm direct project maintenance in the committed skill root before choosing an edit path. An incomplete installation can also lack an entry.

## Repository-Local Skills

The committed skill root is the only source here. Edit it in place because there is no installer to overwrite your work. Discovery still depends on the same metadata and routes.

**Guidelines:**

- MUST edit and commit `SKILL.md`, `references/` and any `scripts/` under the host's skill root, such as `.claude/skills/<name>/`. No separate source or install applies.
- MUST follow the same authoring standard as other skills under project conventions, including frontmatter, naming, discovery metadata and progressive disclosure.
- MUST rename with `git mv` on the directory and update frontmatter `name` and every old-name reference together so callers can still find it.

## Distributable Skills: Install and Refresh

The next install replaces local edits to a generated copy. Keep `SKILL.md` and `references/` together at the source, then use the [skills CLI](https://github.com/vercel-labs/skills) through `npx` to reproduce the installation. Choose the [CLI version](#lockfile-changes-and-installed-copy-drift) before running it.

**Commands:**

- Install or refresh every managed skill:

  ```bash
  npx skills add ./skills --agent claude-code --skill '*' --yes --copy
  ```

- Refresh a single skill by name:

  ```bash
  npx skills add ./skills --agent claude-code --skill <name> --yes --copy
  ```

- Refresh several named skills — one `--skill` flag each:

  ```bash
  npx skills add ./skills --agent claude-code --skill <name> --skill <other-name> --yes --copy
  ```

- List installed skills: `npx skills list`

**Guidelines:**

- MUST author under the source directory (`skills/<name>/`), never directly in the skill root.
- MUST NOT hand-edit an installed copy whose source you own. Edit the source and reinstall.
- MUST reinstall after any source edit to bring committed copies and `skills-lock.json` into agreement.
- MUST track and commit every installed root (`.claude/skills/<name>/`, `.agents/skills/<name>/` or both) and `skills-lock.json` with the source so a checkout reproduces that state.
- MUST pass `--copy` where symlinks are unsupported to get a real directory. A link install leaves the root empty or broken there.
- MUST refresh all managed skills with `--skill '*'` after broad changes. Target individual changes with `--skill <name>`, repeating the flag for each name. Each flag takes exactly one skill.
- MUST treat `No matching skills found` as an empty result. The CLI lists available skills instead of an install summary. Nothing reached the skill root and no lockfile was written. The list looks like help. A common cause is `--skill a,b,c`, which the CLI treats as one name.
- SHOULD run `npx skills add` from the repository root so `./skills` resolves and `skills-lock.json` is written there.
- SHOULD confirm every expected skill appears as `copied` in the summary before committing to catch an empty or incomplete install.

## Uninstall or Retire a Distributable Skill

A shared path may serve several hosts.

See [uninstall-or-retire.md](./references/uninstall-or-retire.md) for:

- removing one install or link while preserving source and other readers
- retiring owned source, managed installs, lock entries and catalog listing

## Discovery and Active Loading

Hosts can select a different copy.

See [active-loading.md](./references/active-loading.md) for:

- checking session origin and body, including after refresh
- diagnosing missing discovery, masking or stale text before install changes
- establishing selected source for revision comparisons

## Actor-local Acquisition and Recovery

A parent’s load can leave a worker without text.

See [actor-local-acquisition.md](./references/actor-local-acquisition.md) for:

- checking one actor's full applicable body and references or recovering after truncation or context loss
- separating acquisition from output assessment
- qualifying and separately authorizing safeguards that observe or refuse an actor's mutations

## Proposing a Change to an Installed Skill

A proposal grants no exception.

See [installed-rule-changes.md](./references/installed-rule-changes.md) for:

- tracing a suspected wrong, missing or outdated loaded rule to the owner who can correct it
- choosing a local convention, adopted deviation or upstream proposal
- checking deviation scope and status with optional, exhaustive or absent registers

## Agent Entry Files

Route generic rules so local copies cannot go stale.

See [entry-file-contract.md](./references/entry-file-contract.md) for:

- writing or auditing routing, bootstrap order, comment marker, default branch, merging human and delegation request
- canonical items 2–6 with or without change-loop or orchestration guidance
- adding text to an entry file or trimming one, since every session loads all of it

## Lockfile Changes and Installed-Copy Drift

Locks miss later edits on disk.

See [refresh-and-drift.md](./references/refresh-and-drift.md) for:

- choosing a CLI version or retrying an unresolved install command
- interpreting local paths, content hashes or pins in lock changes
- checking drift before refresh and verifying installed bytes afterward

## Verification

A sound edit can break a route. Skill changes gate on documentation checks and a skill structure validator where the project ships one.

**Guidelines:**

- MUST run the project's documentation checks (format, lint, relative-link integrity) after any skill change — a direct edit or a reinstall — and fix any failure before committing.
- MUST run the relative-link check whenever a skill's files or links moved, since a stale link inside an installed copy fails the same check as the source.
- MUST confirm, after adding, renaming, moving, or removing a skill or a reference file, that discovery metadata and parent routing still resolve to the change — per your skill-authoring conventions, which own those rules — because a tier move changes paths that discovery and routing depend on.
- SHOULD validate a changed skill with the structure validator your skill-authoring conventions ship, if any.
- SHOULD inspect the tracked changes after a refresh (for example, `git diff --stat HEAD`) to confirm the reinstall affected the expected files. The [installed-copy drift check](#lockfile-changes-and-installed-copy-drift) establishes byte-for-byte agreement.
