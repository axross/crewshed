# Start with a reader

Identify the [root, its readers and how they receive it](./page-format.md#detect-before-proposing).
If “How do I release safely?” is their first question, two files can be enough.
For example, `docs/index.md` can point straight to the guide:

```markdown
---
okf_version: "0.3"
title: Scheduler engineering
description: Release instructions for Scheduler operators.
---

# Scheduler engineering

- [Deploy, verify or roll back Scheduler](./deployment.md)
```

Write `docs/deployment.md` as a [Procedure](./operations.md#permission-and-execution).
An initial question about retry timing and exhaustion would instead call for
a [Specification](../assets/docs-example/scheduling/outcomes.md#attempts-and-retries).
As more questions arise, the [Scheduler subject index](../assets/docs-example/scheduling/index.md)
shows when a Definition and a Specification belong together.

**Guidelines:**

- SHOULD answer the first question from implementation or an adopted decision, declare its primary type in [the page frontmatter](./page-format.md#okf-v03-requirements) and link it from the root.
- SHOULD add a page when a decision needs its own entry and link it where readers already look. When placement needs a convention, link human and agent entry points to the [same rule](../assets/docs-example/contributing/documentation.md#choose-a-subject).
