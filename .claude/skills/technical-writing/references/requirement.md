# Functional Requirements Craft

Read [plan-wording.md](./plan-wording.md) first. Its rules apply here too.

A task can finish while the user still lacks the promised behavior.

Apply this reference when drafting or reviewing a requirement in the **Functional requirements** section of a spec. Sourced from RFC and product-spec practice: [Intercom's job stories](https://www.intercom.com/blog/using-job-stories-design-features-ui-ux/), the [EARS requirement notation](https://alistairmavin.com/ears/), and [ISO/IEC/IEEE 29148](https://www.iso.org/standard/72089.html). See [sections.md](./sections.md#functional-requirements) when deciding whether the plan needs the section.

## What Should Be, Not What To Do

“A reader who reaches the end of an article sees up to three related articles” specifies an experience and its upper bound. “Add a RelatedArticles component” could be completed even if the reader sees four articles.

**Guidelines:**

- MUST phrase each requirement as an observable "what should be" statement from the user's perspective, not a "what to do" task, per [Beneficiary Framing](./plan-wording.md#beneficiary-framing).
- MUST keep each requirement atomic and concretely checkable, per [plan-wording.md › Concrete, Checkable Language](./plan-wording.md#concrete-checkable-language).

## One Requirement at a Time

**Guidelines:**

- MUST NOT restate existing unchanged behavior as requirements; state only what this work makes true.
- SHOULD write each requirement as the user would experience it before adding formal qualifiers.
