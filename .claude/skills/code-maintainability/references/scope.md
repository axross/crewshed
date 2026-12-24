# Scope Discipline

Use the stated goal and concrete callers to judge the scope of a change.

## In-Scope vs Out-of-Scope

Each unrelated edit adds review work and puts another behavior at risk.

- MUST tie every changed file to the stated goal (from the task, the PR description, or the commit message); a file that does not trace back is out of scope.
- MUST keep a drive-by change — a renamed unrelated variable, a refactor of an untouched file, a formatter change to a file that did not need editing — out of the change; when reviewing, it is a scope-creep finding, per the project's change-management rules where it defines them.
- MUST NOT extend the change (or the review) into pre-existing concerns; surface them separately as pre-existing observations, per the project's review evidence rules.

## YAGNI

An imagined second caller makes the first pay for flexibility that real callers may never use.

- MUST inline a new abstraction (a new helper, data-access function, component prop, or generic type parameter) that has only **one** caller in the change and no documented future caller; the speculative abstraction is the finding.
- MUST treat a single-consumer UI component placed in a declared design-system tier that admits it as not speculative; its placement rests on the tier's declaration (see [names.md](./names.md#declared-design-system-tier)), not on a predicted caller.
- MUST NOT add a configuration option (a new prop, function argument, or environment variable) "just in case" with no live consumer; the declared-tier exemption above does not reach an unused variant, prop, or slot.
- MUST NOT widen a type speculatively — e.g., changing `(id: string)` to `(id: string | string[])` when no caller passes an array.

## DRY (Done Right)

Suppose a quote and its invoice both cap a discount at the same contractual limit. A change to that limit applies to both calculations. Extracting their repeated calculation gives the policy one home. A retry limit and a search result limit might both use `Math.min(count, 5)`, but each limit can change independently. Sharing a helper would couple separate policies.

- SHOULD extract a helper for two or more identical or near-identical blocks that implement the same concern.
- MUST NOT couple blocks whose similarity is coincidental and whose concerns differ.
- SHOULD apply the rule of three when judging repetition by count alone. The third occurrence signals a duplication smell. A second occurrence alone does not.

When the blocks implement the same concern, use the [cohesion test](./boundaries.md#cohesion) to state what the proposed abstraction's cases have in common. If the extraction adds or moves a shared module, check its [directory tier](./names.md#directory-tier) and [cross-tier imports](./boundaries.md#cross-tier-imports).

## KISS

Every new reader pays the cost of decoding a clever shortcut.

- SHOULD replace a clever one-liner that takes more than ten seconds to parse with a multi-line, named-step version; the unreadable line is the finding.
- SHOULD express a string operation with a clear standard-library call (e.g., a string split or a URL parser) rather than a regex, except where a regex is genuinely the clearest tool for a tightly-bounded match.
- SHOULD replace a new generic type parameter used at only one concrete type with that concrete type.

## SOLID Applied to Component Trees

A component that owns several unrelated entities couples their fetches, so one slow or failing entity holds up everything the component renders. Apply this section only under a project component convention separating server components from data access. Defer to that convention.

- SHOULD split a server-side component whose responsibility spans multiple unrelated entities (e.g., one component fetching a record **and** the site settings **and** the tag list) into per-concern children, each with its own loading/streaming boundary; the multi-entity component is the finding.
- MUST keep a server-side component from **mutating** data where data-access modules are read-only — mutations belong in request handlers or the data layer's own lifecycle hooks.
- SHOULD keep a loading/placeholder component independent of the loaded data shape (a skeleton must render with no data); a placeholder that depends on loaded data defeats the loaded/loading split.

## Change Size

Even a fully related change can overwhelm a reviewer and hide defects. Judge size separately from scope.

- SHOULD keep a change focused enough that it does not touch far more unrelated files or lines than its goal needs.
- SHOULD consult the project's pull request size target in its development conventions when judging whether a diff is outsized, where those conventions state one: the project's own numbers, else the development baseline's default. Count as they count (all changed files, additions plus deletions, with the conventions' exceptions applied). A diff over the target is a "consider splitting" finding on size alone, related files or not, with the split decision deferred to the human owner per the project's review escalation rules.
- SHOULD judge the change's size against its goal alone, and name no number, where neither the project nor an installed development baseline states a pull request size target.
- MUST check a pull request whose description records the human owner's decision to deliver it as one pull request for who decided and why, and MUST NOT raise it again as "consider splitting"; a description that claims the decision without naming who made it and why does not record it, and the finding stands.
