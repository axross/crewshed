# Placing an Edit

To write the answer's text, also read [passages](./passages.md), [sentences](./sentences.md), [terms](./terms.md), [tone](./tone.md) and [vocabulary](./vocabulary.md).

## Choose the home for an edit

For a first operations guide in an established collection, start at its
index. Keep its [established subjects and page types](./page-types.md#engineering-defaults)
and follow its placement rules, if any. A pre-OKF manual with untyped pages
can use the same format for its first operations guide. In Scheduler, the
[index](../assets/docs-example/index.md) links the
[placement convention](../assets/docs-example/contributing/documentation.md#choose-a-subject):
Operating owns release steps and Contributing owns repository practices.
Link the [Procedure](./operations.md#permission-and-execution)
where the operator would look for it.

For a newly supported import format, a row in the supported-formats section
can suffice. Try a corrupt archive before describing that case. If the on-call
runbook sends operators there to clean up an interrupted import, move those
steps and their stop condition to the recovery procedure and update the
runbook's link.

**Guidelines:**

- MUST use the affected reader’s question to choose the owner. Update a passage or add a section when that page already serves the decision. When it mixes independently changing decisions, move the affected material to its existing owner or give it its own page in the project's format if the question needs an independent entry.
- MUST act on gaps and overlaps exposed by the edit. For a missing answer, verify what the implementation, tests, configuration or an adopted decision establishes. Put the [supporting evidence](./links.md#portable-targets) at the answering passage. If it covers only part of the question, state the remaining uncertainty there and identify what would settle it.
- MUST consolidate competing accounts at one owner, retaining unique cases and rationale. Retire an obsolete page or section once its supported decisions and routes are accounted for.
- MUST make the structural changes needed to answer the in-scope question in the same edit. Update affected [indexes](./indexes.md#the-index), [glossary entries](./glossary.md#the-glossary) and editable callers. [Preserve supported bookmarks](./links.md#preserve-the-reading-route). Stop when the affected readers can reach and apply the supported answer, including the case that changes their decision.

## Record what became true

An adopted target architecture and a deployed component can answer different
questions about the same service. A later contributor also needs to know why
an apparently workable alternative violates a settled constraint. When a retry
limit changes, replace the value and the reason for it on the governing page.
The commit shows the previous limit. The pull request holds the benchmark and
review discussion that led to the change.

**Guidelines:**

- MUST describe observable behavior in the present tense, identifying targets and illustrative examples explicitly.
- MUST put a settled constraint and its current rationale on the page that governs it. Include a rejected alternative when readers are likely to try it. Keep deliberation and run results with the commit or pull request that settled the change. Link that source when a current claim depends on it.
- MUST replace superseded guidance at the chosen owner. Use the project’s change history for earlier states and verification runs.
- MUST retire obsolete guidance when a feature disappears and [settle support for affected routes](./links.md#preserve-the-reading-route).
- SHOULD read each changed page on its own and exercise a boundary case from a consumer's or operator's entry point. Run the documentation checks for the collection's format ([pre-OKF](./check-focused.md), [OKF root](./check-root.md) or [export](./check-export.md)).
