# Non-Functional Requirements

Read [plan-wording.md](./plan-wording.md) first. Its rules apply here too.

See [sections.md](./sections.md#non-functional-requirements) when deciding whether the plan needs the section.

A scoped target such as “95th percentile under 200ms” lets reviewers compare implementations. “Fast” or “scalable” cannot. [AWS ADR guidance](https://docs.aws.amazon.com/prescriptive-guidance/latest/architectural-decision-records/adr-process.html) treats performance, availability and security requirements as consequences of a decision.

**Guidelines:**

- MUST state non-functional requirements (performance, scale, security, reliability) as short, measurable targets, per [plan-wording.md › Concrete, Checkable Language](./plan-wording.md#concrete-checkable-language).
- SHOULD scope each non-functional requirement to the specific component it constrains rather than declaring it for the whole system.
- SHOULD treat the section as a considered checklist — security, privacy, performance, failure behavior — answering only the ones the change genuinely touches.
- MUST NOT restate the implementation mechanism used to satisfy a constraint (e.g., "use Redis with a 5-minute TTL"), per [Beneficiary Framing](./plan-wording.md#beneficiary-framing); the constraint is the target, and the technique — if significant — belongs in [Alternatives considered](./system-design.md#alternatives-considered) when the plan weighs techniques.
