# Summary and Todo

Read [plan-wording.md](./plan-wording.md) first. Its rules apply here too.

**Todo** has no counterpart in the sources and is this skill's own addition. Sources for **Summary**: [Google's design-docs practice](https://www.industrialempathy.com/posts/design-docs-at-google/), the [Rust RFC template](https://github.com/rust-lang/rfcs/blob/master/0000-template.md), and the [RFC Style Guide (RFC 7322)](https://www.rfc-editor.org/rfc/rfc7322).

## Summary

Assume a newcomer stops after one paragraph. Can they explain the work and its purpose? This combines the Rust RFC length limit, the IETF standalone abstract and the context Google design docs give a new reader.

**Guidelines:**

- MUST open the document with a single-paragraph Summary explaining the work and its goal.
- MUST make the Summary readable standalone: no forward references to later sections, no undefined shorthand, no reliance on an external issue thread.
- MUST keep motivation depth and circumstance detail out of the Summary; they belong in Background.

## Todo

Give readers an actionable list of what will change or be created. Requirements describe the finished behavior, criteria show what proves it and verification explains how to check it. Keeping Todo fixed after approval preserves the agreed scope as work progresses.

**Guidelines:**

- MUST place Todo immediately after Summary and write its items as ordinary Markdown bullets, not task-list checkboxes.
- MUST describe each item at the deliverable or change-surface level, per [Beneficiary Framing](./plan-wording.md#beneficiary-framing).
- MUST keep Todo distinct from Functional requirements, Acceptance criteria, and Verification strategy: do not repeat finished behavior or verification steps there.
- MUST treat Todo as a static part of the approved plan, not update its items to report implementation progress.
