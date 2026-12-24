# Wording Rules for Plans

Turn a request into an outcome someone can check. See [examples.md](./examples.md) before using either exception below or explaining the beneficiary rule.

## Beneficiary Framing

Describe every section from its beneficiary’s perspective, including Todo and the design sections. A reader sees the related articles at the end of an article. A developer using a lint rule sees which imports it rejects. Either outcome can be checked after a file moves or a component changes name.

**Guidelines:**

- MUST name the beneficiary and describe every section in terms of the change that beneficiary observes.
- MUST NOT name a file, line number, function, component, internal algorithm, or other implementation vehicle. System design can identify the module or service that owns shared state.
- MUST allow two exceptions. An acceptance criterion may name a path or identifier when that path or identifier is itself part of the required outcome. A System design snippet or diagram may illustrate a mechanism, such as a signature or transition table.
- MUST NOT use either exception to prescribe an incidental implementation detail.
- MUST keep the outcome at least as checkable when removing an implementation detail.

Design describes UI hierarchy, interaction states, accessibility and responsive intent or system data flow and shared-state ownership. Verification names coverage and checks. Follow project conventions for UI component structure, styling and markup, architectural wiring and module placement, and test names, structure, fixtures and locators. Even without conventions, leave those choices open so the spec survives a change of implementation.

## Concrete, Checkable Language

Two reviewers can agree that a page should feel fast and disagree about whether it does. Research on requirements smells links subjective terms to poor testability and greater downstream defect risk. Give each claim one clear meaning so a failed check identifies what to fix.

**Guidelines:**

- MUST replace vague quality adjectives ("user-friendly", "fast", "intuitive", "clean", "seamless") with concrete, checkable statements.
- MUST keep each requirement to one thing with only one reasonable interpretation (atomic: one requirement, one interpretation).
- MUST name the exact copy, threshold, attribute, or state transition expected instead of describing a quality in the abstract.

## Right-Sizing Scope

Spend detail where a wrong decision would cost most. Cross-team, irreversible or high-impact changes need alternatives and non-goals spelled out. A small reversible change may take a line per section. Shape Up’s appetite-first approach fixes the time or resource budget and shapes scope to fit it.

**Guidelines:**

- MUST right-size each section to the change: a one-line copy fix needs a sentence per required section, not a multi-paragraph spec; a cross-cutting feature needs more.
- SHOULD add detail only as decisions stabilize rather than speculatively covering capabilities not yet needed.
- SHOULD scale formality to the change's risk and reversibility, not to a fixed section template.

## Unresolved Decisions

**Guidelines:**

- MUST NOT embed an unresolved product, platform, privacy, compatibility, or scope decision silently as an assumption; surface it as an explicit question to the human instead, since a wrong silent assumption is more expensive to unwind than an asked question.
