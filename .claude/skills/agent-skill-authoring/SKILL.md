---
name: agent-skill-authoring
description: Creating, refining, splitting, consolidating, renaming, auditing, or designing adoption evaluations for agent skills — portable content boundaries and agentskills.io authoring. Triggers on `SKILL.md`, frontmatter, `description`, "where does this rule belong", "split this skill", "recast this skill as a capability", "audit skill portability", and "compare skill revisions". Skill management owns installation and active loading; project policy and host guidance own gates and execution; QA practices judge evidence sufficiency only within their scope. Covers capability framing, judgment versus mechanism, conditional references, structural validators, and task/treatment/scorer/opportunity contracts.
user-invocable: false
---

# Agent Skill Authoring

When you create, refine, split, consolidate, rename or audit an agent skill, turn a durable convention into a capability an agent can find and apply. When designing an adoption evaluation, compare revisions at the decision each rule serves. Finding a skill and following it are different behaviors.

Use the agentskills.io format. For the active inventory and topic routing, defer to each skill's `description` and the host project's skill-root listing. Keep any written index (such as `AGENTS.md`) in sync too.

**Guidelines:**

- MUST validate changes to skill frontmatter, body and reference linkage. Run the bundled CLI2 checks over the affected skill or declared collections. See the [audit checklist](./references/audit-checklist.md).
- SHOULD propose or implement a skill update when any task reveals a reusable convention, outdated guidance, a recurring review issue or a missing project rule. Future tasks can then discover the lesson.
- SHOULD skip maintenance when nothing generalizes beyond the fix and state that you skipped it, including in any skill-maintenance report required by project skill management.

The RFC 2119 keywords in this document are to be interpreted as described in [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119.html).

## Scoping and MECE

Group decisions that change together. Two owners can silently give different answers.

See [scoping-and-mece.md](./references/scoping-and-mece.md) for:

- choosing a boundary, name, split, consolidation or source of truth
- checking neighbors for overlap before adding guidance
- separating portable judgment and workflow meaning from project policy, host execution and distribution
- classifying mixed paragraphs and references before migration
- classifying every section as mechanism or judgment in vendor or runner skills beneath a tool-agnostic owner
- using section length and growth to restructure

## Capability Framing

Name the activity so an agent can tell what it gains at first glance.

See [capability-framing.md](./references/capability-framing.md) for:

- framing a skill as an ability the agent gains
- naming the activity and avoiding document suffixes
- aligning the H1 and opener with discovery
- recasting a guideline-style skill in fixed order with requirements intact

## Frontmatter and Naming

Check parsed fields and distribution. Hosts can reject valid YAML.

See [frontmatter-and-naming.md](./references/frontmatter-and-naming.md) for:

- editing or creating `SKILL.md` metadata
- required and optional standard fields versus host invocation controls
- choosing a directory matching `name`
- assessing harness fields for the receiving host and distribution path

## Description Writing

Put the deciding words first because a listing can cut off the rest.

See [description-writing.md](./references/description-writing.md) for:

- choosing a trigger for a new skill or editing only `description`
- ordering trigger, identity, boundary and coverage so only coverage risks truncation
- fusing trigger and identity in the opening clause and why bare tokens or “The ability to …” alone fail
- naming refused surfaces and handoffs to competing skills
- selecting user phrases and symptoms without broadening scope
- targeting a roughly 640-byte corpus mean rather than a per-skill cap

## Body Content Style

Teach the choice and why it matters. As models improve, steps they can infer quickly go stale.

See [body-content-style.md](./references/body-content-style.md) for:

- revising or writing substantive body or reference sections
- balancing concise explanation, examples and guideline bullets
- deciding what to keep or cut, and giving opinionated rules a reason
- citing upstream URLs for version pins and choosing which vendor options to list
- placing RFC-2119 bullets in detailed references apart from parent routing

## Progressive Disclosure

Use the entry to identify the capability, state unconditional rules and route readers to detail. Keep skills and agent entry files tree-shakable: let each reader skip what their task, role and phase do not need. Unneeded text bloats their context and distracts from the rules that matter. A bypassable procedure can hide a prerequisite.

See [tree-shaking.md](./references/tree-shaking.md) for:

- placing text in a skill or an entry file such as `AGENTS.md`, or judging one, by what typical tasks load but do not need

See [checkpoint-placement.md](./references/checkpoint-placement.md) for:

- placing a prerequisite where the actor sees it before acting or keeping it inside a procedure the actor already needs

See [progressive-disclosure.md](./references/progressive-disclosure.md) for:

- splitting references by readers' situations or size, or keeping a single file
- linking an action label directly instead of a `See` route
- separating load-bearing rules from elaboration and choosing which rules, reasons and examples stay in the entry
- naming the decision and decisive fact in a route even when a required element is missing
- separating RFC-2119 bullets and Guidelines blocks from routing

## Cross-Referencing and Discovery

Use topics between skills and relative links within one. A sibling may be absent after installation.

See [cross-referencing.md](./references/cross-referencing.md) for:

- adding, renaming, moving, deleting or linking skills and references
- choosing one source for detailed rules
- auditing an intra-skill link with the [scoped check](./references/cross-referencing.md#link-resolution-check)
- verifying cross-skill topics, discovery and any index
- selecting applicable owners and hosts even without an optional owner or project host guide

## Project Skill Archetypes

Separate placement, construction and appearance so a shared surface has clear owners.

See [project-skill-archetypes.md](./references/project-skill-archetypes.md) for:

- scaffolding project structure, component and UI/design skills
- ownership, skeletons, topic lists and tables
- growth through examples and mechanical boundary checks

## Skill-Adoption Evaluation Design

Freeze the comparison before execution. Otherwise surviving results can determine what counts as success.

See [skill-adoption-evaluation.md](./references/skill-adoption-evaluation.md) for:

- designing adoption studies or comparing intentional rule revisions
- freezing task, treatment, scorer, opportunity and claim scope without leaking answers
- comparing unnecessary reads and missed rules by actor and checkpoint across natural tasks, boundary controls and incomplete or zero-applicable populations
- separating synthetic report checks from live qualification and routing sufficiency only to applicable QA practices or reporting absent review

## Auditing and Validation

Prefer checking structure first in audits. A working link can still point to the wrong owner.

See [audit-checklist.md](./references/audit-checklist.md) for:

- auditing multiple skills or reporting skill-tree quality
- documenting or running bundled scripts and assets
- validating collections and reporting findings, incomplete checks and editorial judgments
- scheduling `scripts/link-freshness/check.mjs` for stale vendor URLs, why only confirmed dead links fail and how a `pull_request` trigger enables request forgery
- checking inventory, discovery, section anatomy, RFC-2119 bullets, cross-skill topics and relative links
- tracing needed and skippable cases for changed routes, observed site and revision, overlap, stale assumptions and orphan references
- checking ownership and portability within the change

## Protected Markdownlint Execution

Declare roots so missing files surface.

See [markdownlint-setup.md](./references/markdownlint-setup.md) for:

- adopting markdownlint-cli2 for Markdown and skills with or without existing lint
- selecting one skill, multiple source or installed collections, focused checks or optional audits

## Markdownlint Rule Coverage

Check execution coverage. A crashed warning rule can look like success.

See [markdownlint-execution.md](./references/markdownlint-execution.md) for:

- declaring skill or collection roots, raw snapshots and focused partial checks
- YAML, fence closure, local file boundaries, anchors and parent-to-reference links
- title, RFC and label profiles, parsed routes and examples, opt-in missing-Guidelines audit
- separating advisories from load or runtime failures and coverage gaps
- extending shared rule and context execution and verifying document and rule coverage

## Interpreting Authoring Advisories

Read warnings in context. A quoted example can match a warning pattern.

See [markdownlint-advisories.md](./references/markdownlint-advisories.md) for:

- mapping old warnings to rule IDs and editorial decisions
- sizes, guideline counts and token calibration
- measuring descriptions across a full collection by CLI or JavaScript API
