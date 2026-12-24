# Headings That Map to Reader Tasks

Headings are entry points from search and tables of contents. Use familiar terms to identify the answer or subject. Match each heading's form to its section's purpose. A procedure can have task-based step headings and noun-phrase headings for prerequisites; a reference policy can organize rules by named subjects. When reviewing, raise a heading that fails to say what it answers.

**Good Examples:**

> Configure the database connection — an action in a how-to guide.

> Mandatory checks — a subject in a review-policy reference.

> Connection options — a subject in an API reference.

> Why we chose Postgres over MySQL — a rationale in an explanation.

> Prerequisites — a recognizable supporting section in a runbook.

**Bad Examples:**

> Details — when the document title and heading hierarchy still leave the section's subject unclear.

> StorageManager internals — when the section explains connection options for API users who do not know that internal component.

**Guidelines:**

- MUST make each heading identify the answer or subject its section contains, considering the document title, heading hierarchy, and conventions familiar to the intended reader.
- MUST use terms the intended reader recognizes or searches for, rather than implementation-internal labels unfamiliar to that reader.
- SHOULD match heading form to section purpose: task-based for procedural sections in tutorials, how-to guides and runbooks; subject or term names, usually noun phrases, for reference sections, including policies; questions, or headings naming the issue explained, for explanations.
- SHOULD choose heading forms by section purpose; supporting sections such as `Prerequisites` need not take the same form as procedural steps.
- SHOULD use sentence case, not title case, and SHOULD NOT end a heading in punctuation. Both choices reduce visual noise when scanning a contents list.
- MUST NOT stack headings with no body text between them (an H2 immediately followed by an H3 with nothing in between); add at least one sentence of orientation under each heading.
- MUST NOT skip heading levels (jumping from H2 to H4); the hierarchy is also the document's outline for accessibility tools.
- SHOULD parallel headings in form within a section — if one H3 is a question, sibling H3s SHOULD also be questions.
- SHOULD keep section anchors stable — once published, treat heading IDs as part of the document's API; renaming a heading without preserving the old anchor breaks every external link.
