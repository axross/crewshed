---
name: code-maintainability
description: Writing, refactoring or reviewing code for maintainability, including scripts embedded in builds or workflows. Use when a name misleads, a helper may belong elsewhere, a pipeline hides failure or cleanup leaks files. Project development, structure, routing, component and domain conventions govern local rules. Security owns trust decisions. Workflow policy owns job conditions. Covers cohesion, complexity, comments, DRY, SOLID, KISS, YAGNI and wrapper exit status.
user-invocable: false
---

# Code Maintainability

Write, refactor and review alike. Flag offending changes. Name and defer to owning skills. Summarize to avoid drift. Skip rules needing absent conventions. Recipes age as models improve.

## Names

See [names.md](./references/names.md) for:

- Identifiers, defaults, files, siblings, routes and tiers. Names aid search.

## Boundaries

See [boundaries.md](./references/boundaries.md) for:

- Vague objects, two verbs, descriptive clauses, cohesion, cross-tier imports, server/client splits and domain pipelines. Coupling spreads edits.

## Clarity

See [clarity.md](./references/clarity.md) for:

- Flow, nesting, budgets, repeated inline types, banned escapes, literals, suppressions, dead code, comments and changed declarations (docs or throws due?). Clarity saves time.

## Scope

See [scope.md](./references/scope.md) for:

- Repetition, abstractions, unused options, single-type generics, clever code, server UI mixed fetches, writes, skeletons, diff scope and size. Excess hides bugs.

## Caller outcomes

Success can mask failure. Trace caller command, interpreter, options, context and target kinds per runner/platform policy. Trace changed inputs to child arguments, then success, failure and cleanup back to caller. Keep required statuses, streams, files and state.

Trace error settings. Ensure errors for `catch` terminate. Handle launch errors separately (no child code). Capture needed codes at once before logs or cleanup. Return or exit as invoked with caller failure precedence. Run and check stages separately for masked required codes if streaming permits. SHOULD fail a relevant stage with final success, check parent status, then verify successful output delivery.

Track resources from acquisition to release on success, error and supported interruption. Check signal cleanup and resumption, exit or propagation. SHOULD inspect leftovers after success, post-acquisition error and relied-on interruptions.

Use documented checks and linter versions. Follow project verification, else test defect and preservation cases. Use supported launcher from parent. Before acceptance verify launch errors, child args (same for fixed inputs) and parent results including codes after logs and cleanup on success and failure. List untested paths. SHOULD consult security at trust boundaries and maintainability on names or shared structure. Absent either, apply policy and record open decisions with evidence.
