# Code Quality

Check every code edit in its final form.

Find the project's format and lint commands in [contributor documentation](./project-docs.md). Guessing can check the wrong files.

## Check Sequence

Format first so lint sees the intended layout. Lint can enforce formatting too, and even successful fixes can disturb it.

For example, with ESLint's `eqeqeq` rule and Prettier handling layout, changing `left == right` to `left===right` satisfies the lint rule. Running Prettier again restores `left === right`, and ESLint checks that final expression.

```mermaid
flowchart LR
  A[Change made] --> B[Format]
  B --> C[Lint]
  C --> D{Errors?}
  D -->|yes| E[Fix errors] --> H{Same edits recurring?}
  D -->|no| F{Did lint change files?}
  F -->|yes| H
  F -->|no| G[Clean]
  H -->|yes| I[Stop and report conflicting rules]
  H -->|no| B
```

**Guidelines:**

- MUST always run checks in this order after making any code change:
  1. **Format** (the project's format command) — auto-formats all modified files.
  2. **Lint** (the project's lint command) — checks the formatted files.
  3. **Fix all reported errors.** After any manual lint fix or linter auto-fix, repeat from **Format**, even if the linter exits successfully. If formatting and lint fixes keep undoing the same edits, stop and report the conflicting rules.
  4. **Finish** when lint passes on the formatted files without changing them.

- MUST NOT skip or reorder these steps.

## Formatting

Unformatted edits bury substantive changes in whitespace noise and invite style debates.

**Guidelines:**

- MUST run the project's format command after every set of code changes, before committing or considering the task done.
- MUST NOT manually adjust spacing, indentation, or line endings — let the formatter handle them.
- MUST NOT submit code that has not been passed through the formatter.

## Linting

Lint catches defects the formatter misses, including leftover layout errors. Unexplained suppressions hide future failures.

**Guidelines:**

- MUST run the project's lint command after formatting to surface code quality issues.
- MUST fix every lint **error** before considering the task complete.
- SHOULD fix lint **warnings** in any file that was modified as part of the task. MAY also fix pre-existing warnings in those files.
- MUST NOT suppress lint rules with the linter's inline suppression directive unless there is a clear, documented reason why the rule cannot be satisfied.
  - When suppression is genuinely necessary, add an inline comment on the same line explaining the reason.

## Import Hygiene

Stale imports hide dependencies and can bundle dead or runtime-specific code. Type-only imports signal what vanishes at runtime.

**Guidelines:**

- MUST NOT leave unused imports in modified files. The linter will flag these, but resolve them proactively.
- MUST NOT use barrel re-export files (an `index` module that re-exports everything) as import sources when a direct import path is available. Import directly from the module file.
  - This keeps bundle size small and avoids accidentally pulling in code intended for one runtime/boundary into another.
- SHOULD use type-only imports when the language supports them and the imported symbol is a type that is not used as a value.
