# Terms and Acronyms

## Define Terms Once, Use Consistently

A domain-specific term must be defined on first use and then named the same way every time it appears. A reader who encounters two synonyms wonders whether the writer is signaling a distinction, so consistent terminology is precision, not stylistic monotony.

**Good Examples:**

> a _connection pool_ — a cache of reusable database connections

**Bad Examples:**

> The system has a "tenant" … later referred to as "customer", "organization", or "workspace" with no definitional bridge.

**Guidelines:**

- MUST define a domain-specific term on first use, either inline or by linking to an authoritative definition.
- MUST use the same term every time it appears — do not later swap in "customer", "organization", or "workspace" for "tenant" without an explicit definitional bridge.
- SHOULD maintain a short glossary at the end of long documents (or a project-wide glossary) when more than ~5 domain terms appear; introduce each term once, link to the glossary thereafter.
- MUST pick one term and note the synonym once — not switch between them — when two existing terms in the codebase or doc set conflict.

## Acronyms and Abbreviations

Spell out an acronym on first use with the acronym in parentheses, then use the acronym thereafter. Introduce acronyms only when they earn their keep, and lean on industry-standard ones only when the named primary reader can be expected to know them.

**Good Examples:**

> Time To Live (TTL)

**Guidelines:**

- MUST spell out an acronym on first use with the acronym in parentheses ("Time To Live (TTL)"), and use the acronym thereafter.
- SHOULD only introduce an acronym when it is significantly shorter than the spelled-out form and appears multiple times in the document; one-shot acronyms are noise.
- MUST NOT invent project-internal acronyms in a document aimed at a broader audience; spell them out or rename them.
- MAY use industry-standard acronyms (`HTTP`, `JSON`, `SQL`, `API`, `URL`, `TLS`) without expansion when the audience can be expected to know them; calibrate to the named primary reader.
