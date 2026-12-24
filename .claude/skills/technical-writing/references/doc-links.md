# Links and Addressability

Screen readers and TOC scanners read links alone. Name the destination. Keep anchors stable. Never cite unfinished work. Use relative links only within a doc set, never in a lone document. Elsewhere use fixed, durable URLs. Pin historical citations.

**Good Examples:**

> see the deployment README

**Bad Examples:**

> click here

> this page

> see the README

**Guidelines:**

- MUST use descriptive link text that names the destination — `the Postgres connection-pooling guide`, never `click here` or `this page`.
- SHOULD make a link's text make sense when read out of context, since screen readers and TOC scanners read link text alone.
- SHOULD prefer linking to canonical sources over restating their content; restated content drifts away from the original.
- SHOULD use relative links for cross-document references inside a doc set so the doc set survives directory moves and re-hosting.
- MUST NOT refer to unfinished work, even in the set (the PoC PR, local drafts). Never cite local artifacts outside the set (an internal wiki page, `../foo.md`). Use fixed, durable URLs for external links. Pin historical citations. External sources SHOULD be broadly accessible (public merged commits, published docs, canonical specs).
