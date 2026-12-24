# Beneficiary Framing

Consult these examples before invoking either exception to [Beneficiary Framing](./plan-wording.md#beneficiary-framing), or when the rationale for the rule is in question.

## Why Naming Implementation Details Subordinates the Document

If a spec requires a named component, renaming it can appear to break the requirement even when the reader sees exactly the same result. A requirement that describes what the reader sees survives the rename and still detects a change in behavior.

## The Acceptance-Criterion Exception

Ask what would break if the path or identifier changed while behavior elsewhere stayed the same. Lint tooling may read only a particular config, CI may discover a workflow in a fixed location, and callers may depend on a public entry point or exported name. In those cases the path or name belongs in the acceptance criterion. Leaving it out would let a broken integration pass. Exclude a location whose only significance is where the current implementation happens to live.

**Examples:**

> **Exception applies** — "The rule forbidding a relative import across package boundaries must live in `eslint.config.js`, since that is where the project's lint tooling reads rules from." The file is the acceptance criterion itself.

> **Exception does not apply** — "The related-articles logic lives in `RelatedArticles.tsx`." The file is only where today's implementation happens to sit; the requirement is what a reader sees, not the name of the component that renders it.

## The System Design Illustrative-Snippet Exception

A diagram or snippet in [System design](./system-design.md) can show a cache-key shape, a function or hook signature, or a state-machine sketch when prose alone obscures the mechanism. Show the part a reviewer needs to understand and leave the implementation open. “Add a `RelatedArticles` component” still fails because the component name says nothing about what the reader sees.

**Examples:**

> **Exception applies** — `function cacheKey(userId: string, localeTag: string): string` shown to fix the shape of a cache key the section is discussing, with no claim that this is the function the implementation will ship.

> **Exception does not apply** — "Add a `getCachedArticle()` function to `lib/cache.ts` that wraps the existing Redis client." This names a real, buildable module and file rather than illustrating a shape; the naming prohibition reaches it.

A snippet that drifts from a shape into a real, buildable module or file name has stopped illustrating and started implementing, and the prohibition applies to it exactly as it would to prose.

## Raising Abstraction Without Losing Concreteness

“Add a `RelatedArticles` component” passes even if it shows nothing useful. “The reader sees up to three related articles” gives the reviewer a limit to check in the running product. Demand at least that precision when removing a mechanism. Replacing it with an adjective loses the test. Apply [Concrete, Checkable Language](./plan-wording.md#concrete-checkable-language) alongside beneficiary framing.
