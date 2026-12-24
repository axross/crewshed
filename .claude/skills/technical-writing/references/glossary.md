# The glossary

The legacy flat `specs/<domain>.md` convention pairs specs with glossary domain
headings. A typed Specification elsewhere creates no obligation to coin a term.
A glossary entry can link to a full Definition and still explain enough for a
reader to understand the word in context.

For example, **Job output** names what one Job produced, even after its record
is gone. Three near-misses narrow or shift that meaning:

| Candidate      | Likely interpretation       | Where it misleads                                          |
| -------------- | --------------------------- | ---------------------------------------------------------- |
| Output record  | A record that holds output  | Omits which job produced it.                               |
| Failure output | The output of a failed job  | Excludes successful jobs.                                  |
| Completed job  | An execution that has ended | Names the execution itself instead of what it left behind. |

**Guidelines:**

- SHOULD capture names from code, user-visible interfaces and team usage. Choose a new name whose ordinary meaning fits the concept. A plausible near-match hides the need to look it up.
- SHOULD use an optional cross-subject glossary for active aliases, UI labels and ambiguous terms. Give the minimum distinction, usually one to three sentences, and link to its owning section. Keep calculations, exceptions, procedures and guarantees at that owner.
- SHOULD explain a specialist term where its subject uses it. Group specialist terms in a subject-local Definition when readers consult them together.
- MUST account for every active alias and unique distinction when shortening a glossary, including meanings embedded in paragraphs. Move the distinction to an owner, retain a short finder or document the evidence for retirement in the change review.
- MUST preserve active spellings and disambiguation. Settle old grouping, presentation and heading compatibility [per route](./links.md#preserve-the-reading-route).
