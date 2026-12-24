---
name: quality-assurance
description: Assessing evidence before merge against independent predictions, checking startup of artifacts (even intermediate stages) or tracing CI dependencies and skips in design or review. Development runs checks, code review scopes findings and delivery owns progression. Covers manual UI, lint, format, command results, sensitivity and risk.
user-invocable: false
---

# Quality Assurance

Test predictions. Mark inspections as no proof of runs.

Artifacts and CI: follow project verification guidance else test risks. Honor runner trust. Use project commands and linter versions (prefer for CI logic). Findings vary by version.

Consult if available:

- Security on CI trust crossings or artifact credential, base provenance or privilege changes
- Maintainability on duplicate stages/job logic or names hiding artifact origin

Compare repeated guards and consumers. Match sources, privileges, credentials, grants and resources per operation. Name unknowns.

## QA

Cite contributor rules. Use project severity rules, floors and verdicts.

See [proof.md](./references/proof.md) for:

- Claims, gaps, scope, skips, instruction loads, reports and rechecks

See [manual.md](./references/manual.md) for:

- Output, routes, states, platforms and logs

See [gate.md](./references/gate.md) for:

- Lint, format, casts, suppressions or QA review of gate, hook or CI edits

## Build

Start with shipped stage and consumer use. Others may pass. Give context, platform, expected output/behavior. Trace inputs via stage outputs, paths, exclusions, inheritance and copies to files, settings and process behavior. Report target, invocation, evidence.

See [startup.md](./references/startup.md) for:

- Startup, overrides, base, destination, mode, directory or user

## CI

Filters can leave checks pending, skips green. Compare edits to old paths, additions to needs. Trace event, activity, ref and paths through changed filters both ways, dependencies and job/step guards to commands and effects or skips. Trace changed steps' inputs via evaluation. Check receiver contracts even if producers skip/fail. Use event, ref, results, logs and artifacts.

See [jobs.md](./references/jobs.md) for:

- Dependencies or status guards

See [result.md](./references/result.md) for:

- Script shell, inputs and exits even unaided
