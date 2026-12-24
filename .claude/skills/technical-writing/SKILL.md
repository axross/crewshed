---
name: technical-writing
description: Writing, tightening, reviewing software docs, pages, PRDs, specs, RFCs, design docs, plans, tracking issues, requirements, acceptance criteria ("refine this issue", "is this requirement testable", "how do I verify this is done"), doc collections. Reporting owns chat reports. GitHub ops own creating and assigning issues. Except plans and requirements, excludes blogs, talks, newsletters, other published or personal work, marketing, fiction, non-software papers and product guides. Project conventions govern UI markup, architectural wiring, module placement and test mechanics. Covers manuals, passive voice, first runbooks, stale links, missing answers, evidence, exports, OKF.
user-invocable: true
---

# Technical Writing

Order by engineers', reviewers' and operators' questions. Review by these rules; cite faulty passages.

Choose the part, then every matching row. Open only their files. Exclude this skill from search. As a task grows, read its new row first. `x` means `./references/x.md`.

- **Specify a change**: PRD, feature spec, plan, issue, requirement, criterion, any design doc/RFC
- **Maintain collections**: `docs/` pages, index, links, migration
- **Write or review**: other documents, even specs of current behavior

Defer extra skill/reference rules to skill authoring, chat, progress and completion to reporting, UI accessibility to design. Summarize to curb drift. If unowned, use these rules. Keywords: [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119.html).

## Write or review

Plain English shows exceptions even in specs. Outside plans/design docs/RFCs, for one aspect with no new facts, open its file alone, or for `docs/` text: its file, `check-setup`, `check-focused` (OKF: `check-docs`, `check-root`):

- [reader knowledge, access, scope, prerequisites, self-containment, tutorial/how-to/reference/explanation mixes](./references/reader.md)
- [openings (runbook success, proposal decision, stakes, inaction cost), order, detail, concept timing](./references/structure.md)
- [headings](./references/headings.md)
- [paragraphs, transitions, drafting, cutting, next question](./references/passages.md)
- [writing links](./references/doc-links.md)
- [accessibility](./references/accessibility.md)
- [upkeep: stale/duplicate text, owner, review date](./references/doc-upkeep.md)
- [publishing](./references/publishing.md)
- [wordy, unclear sentences: actors, person, tense, sequence, verbs, filler, colon labels, pronouns](./references/sentences.md)
- [terms, acronyms in a text](./references/terms.md)
- [tone, blame, inclusion, dates, units](./references/tone.md)
- [hard words, CEFR C1 cap, exemptions](./references/vocabulary.md)
- [steps, choices, results, lists, tables, leads](./references/lists.md)
- [code setup/output, commands, literals, UI labels, fence languages](./references/code.md)
- [Mermaid, diagram prose, images, captions, alt text, color](./references/visuals.md)

Prose skips collections, bar `docs/` checks; a new/changed fact in `docs/`: its row (`placing`), the passage rows. Writing or fully reviewing a passage: `passages`, `sentences`, `terms`, `tone`, `vocabulary`, contents' rows; new sections add `headings`, `structure`. A whole document: all those, `reader`, `accessibility`, `doc-upkeep`, `publishing`.

## Specify a change

Plans take the beneficiary's viewpoint, naming no incidental implementation detail. Plans add writing rows only as below. Plan rules beat writing rules, except a design doc/RFC's opening, order and Summary lead.

Stand-alone:

- [plan length, vague claims](./references/plan-wording.md)
- [whether a plan needs a section](./references/sections.md)
- section order, nesting, omissions: `sections`, [template](./references/template.md)

Any section opens `plan-wording`:

- [one acceptance criterion, tracing](./references/criterion.md); a list adds [states, unaffected, size, repeats](./references/criteria-list.md)
- [one functional requirement](./references/requirement.md); the section adds [flow, empty/error/edge states, order](./references/coverage.md)
- [Goals and Non-goals](./references/goals.md)
- [Background](./references/background.md)
- [assumptions, open questions, risks/mitigations](./references/assumptions.md)
- [Summary or Todo](./references/summary-todo.md)
- [UI design: hierarchy, states, accessibility, responsive, copy, choices, mockups](./references/ui-design.md)
- [system design, data flow, shared state, alternatives](./references/system-design.md)
- [non-functional limit: performance, scale, security, reliability](./references/limits.md)
- [verification: steps, reproduction, coverage, gates, external evidence](./references/verification.md)
- [path/snippet exceptions, implementation detail, beneficiary rationale](./references/examples.md)
- whole plan/issue: `template`, `sections`, its sections' rows
- design doc/RFC part, or a plan's wording, links, code, diagrams or style, even a sentence: `plan-wording`, its section's rows, [exceptions](./references/exceptions.md), then what it lists for the request
- whole design doc/RFC: whole-document files, `sections`, `exceptions`, its sections' rows

## Maintain collections

Keep current behavior, constraints, procedures and exceptions findable. Plans give intent. Commits/PRs log changes and checks. Check routes. Edits break links. `docs/` is the docs root.

- [new collection: first index/guide](./references/start.md): with `page-format`, `page-types`, `indexes`
- [adding, changing, splitting, merging, retiring answers; first guides](./references/placing.md)
- judging a collection: [assess](./references/assess.md), `page-format`, `page-types`, `placing`, `links`, `route`; list the tree, then open those of `indexes`, `evidence`, `glossary`, `operations`, `diagrams` it holds
- [migrating, even a valid bundle or its steps](./references/migration.md): judging's files, `indexes`, `upkeep`
- [links: callers, paths, fragments, IDs, citations, exports](./references/links.md); moved page, renamed heading, stale link adds [route](./references/route.md)
- [format/metadata only](./references/page-format.md)
- [approval/export evidence](./references/evidence.md)
- [pre-plan: change may make pages wrong](./references/upkeep.md)
- [procedures, permissions, project rules, choices, guarantees, boundaries, contributors](./references/operations.md)
- [page type](./references/page-types.md), [index and its links](./references/indexes.md), [glossary](./references/glossary.md)
- [diagram's place, offline](./references/diagrams.md), with `visuals`

A check, diagnosis, page edit (even proposed), new collection, migration or judging also opens [setup](./references/check-setup.md) and its format's check, even if not run:

- plain pages: [check-focused](./references/check-focused.md)
- OKF root, adoption, new OKF metadata: [check-docs](./references/check-docs.md), [check-root](./references/check-root.md)
- export: `check-docs`, [check-export](./references/check-export.md)
