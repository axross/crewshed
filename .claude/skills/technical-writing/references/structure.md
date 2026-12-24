# Structure and Flow

Apply these rules in two modes. **Author:** lay the document out — the order of sections and the path a reader walks from arrival to answer. **Review:** read the draft the way its reader will, top-down and impatient, and raise as a finding every place the answer is buried or a section appears with no reason to be there.

## Lead With the Answer

Engineering readers scan top-down and bail early; an answer buried under context is an answer that does not exist for most readers. Put the primary takeaway at the top, and let the supporting argument follow.

**Guidelines:**

- MUST put the document's primary takeaway — the decision, the recommendation, the result, the TL;DR — at the top, before the supporting argument.
- SHOULD open a design doc / RFC with a one-paragraph summary stating the decision and the headline trade-off; the rationale follows.
- SHOULD open a how-to or runbook with the success criterion and the prerequisites checklist before the first step.
- SHOULD state the finding in the opening of a post-mortem or an investigation write-up; building suspense is a fiction technique, not a technical-writing one.
- MUST make the opening summary stand on its own — a reader who reads only the lede should walk away with the correct headline, even if incomplete.

## Motivation and Stakes

Strategy, direction, and decision documents ask the reader to invest attention or change behavior, so the "why this matters" or "context" section must motivate the proposed change rather than merely describe the current state. A motivational opening answers _why now / why this approach / what's the cost of not acting_, where a descriptive opening only answers _what does the world look like_ — the same facts, but a weaker effect on the reader.

**Good Examples:**

> On-call has been paged for this same disk-full alert nine times this quarter, and each page costs about forty minutes of manual cleanup.

**Bad Examples:**

> The disk sometimes fills up.

**Guidelines:**

- MUST motivate the proposed change in the "why this matters" or "context" section, not describe the current state.
- MUST close the reader's implicit question — "why am I being asked to read this?" — in the opening; the rest of the document MUST NOT have to.
- MUST name the cost of inaction explicitly when the existing state genuinely is the motivation (a structural ceiling, a recurring incident, an approaching deadline).
- SHOULD frame proposed elements in a discussion document (RFC for input, proposal for review, direction document inviting feedback) as _candidates_ rather than _commitments_; candidate framing invites pushback, while commitment framing asks for sign-off and gets silence.

## Progressive Disclosure Within a Document

Introduce ideas just in time and order content from simple to complex so the reader never has to hold distant context in memory. Push rarely needed detail out of the main flow, and prefer forward references over backward ones.

**Guidelines:**

- SHOULD introduce a concept immediately before the instruction that uses it, not in a distant "background" section the reader has to hold in memory.
- SHOULD order content from simple to complex — the common path first, edge cases and advanced configurations after.
- SHOULD include a brief table of contents or section overview near the top of a long document; a reader with one specific question SHOULD be able to jump straight to the relevant section.
- SHOULD place detail that fewer than ~20% of readers will need behind a link, in a collapsible section, or in an appendix — not inline in the main flow.
- SHOULD prefer forward references ("we'll explain why in the next section"), which are cheap, over backward references ("as discussed above"), which force the reader to remember or scroll.

## Opening Scope Statement

**Guidelines:**

- MUST open with a short scope statement covering what the document covers, the reader's prerequisites and what is out of scope. See [reader.md](./reader.md#state-scope-and-prerequisites-up-front) when writing that statement.
