# System Design Section Framing

Read [plan-wording.md](./plan-wording.md) first. Its rules apply here too.

Show where decisions bind others so readers can weigh the cost of reversing them.

See [sections.md](./sections.md) to decide whether the plan needs it or alternatives.

## Data Flow, Mechanics, and Module Boundaries at Spec Level

Start with the broadest useful view of the modules or services involved. Name each one's responsibility and what its interface accepts and returns. Match the detail to the change. For a small mechanism, a focused diagram and a paragraph can cover the relevant transitions. For a new service boundary, show how data and ownership change across it. [Design Docs at Google](https://www.industrialempathy.com/posts/design-docs-at-google/), [C4 model](https://c4model.com/), [arc42](https://arc42.org/overview/), [GitLab documentation ladder](https://docs.gitlab.com/charts/architecture/decision-making/)

Choose a form that makes the behavior easy to follow. A flowchart can trace cache invalidation, a sequence diagram can show an authentication handshake, and a transition table can describe event-driven UI behavior. Prefer diagrams that render in the target document. [GitHub Mermaid rendering](https://github.blog/developer-skills/github/include-diagrams-markdown-files-mermaid/)

**Guidelines:**

- MUST describe data flow as named entities moving between processes and stores, and state which module or service owns each piece of shared state and how other modules may read or mutate it.
- SHOULD add a diagram or a clarifying code snippet whenever it communicates the structure or mechanism better than prose; SHOULD open with the high-level shape before component detail.
- MUST keep snippets illustrative — the shape of a key, a signature, a transition table — rather than pre-writing the implementation the coding phase will produce; this is the narrower, section-specific form of the illustrative-snippet exception [Beneficiary Framing](./plan-wording.md#beneficiary-framing) states, worked through examples, for when a snippet is in doubt, in [examples.md § The System Design Illustrative-Snippet Exception](./examples.md#the-system-design-illustrative-snippet-exception).
- MUST NOT prescribe file layout or routing — the module- or service-level boundary the data-flow guideline above states is this section's own level of description; file layout and routing sit one level further down, per [Beneficiary Framing](./plan-wording.md#beneficiary-framing).

## Alternatives Considered

Nest **Alternatives considered** under System design. Explain what the choice makes harder and why you rejected each serious competitor. Future readers can then tell whether the trade-off still holds before reopening the decision. Compare the Rust RFC’s rationale and Michael Nygard’s ADR consequences. [Rust RFC template](https://github.com/rust-lang/rfcs/blob/master/0000-template.md), [Michael Nygard’s ADR format](https://github.com/architecture-decision-record/architecture-decision-record/blob/main/locales/en-001/templates/decision-record-template-by-michael-nygard/index.md)

**Guidelines:**

- MUST list each realistic alternative that was seriously evaluated and why it was rejected.
- SHOULD record a rejected alternative even when the current answer seems obvious, since the record's value is in preventing the same alternative from being re-proposed later.
- SHOULD reduce a comparison to the 2–4 criteria that actually drove the decision (cost, latency, blast radius, ownership) rather than an exhaustive feature matrix.
