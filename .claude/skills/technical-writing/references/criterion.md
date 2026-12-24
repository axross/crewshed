# Acceptance Criteria Craft

Read [plan-wording.md](./plan-wording.md) first. Its rules apply here too.

Test the promised property so harmless edits still pass.

Apply this reference when drafting or reviewing the **Acceptance criteria** section — the checklist a reviewer uses to judge a finished change against a spec. It sits after the requirements sections (Functional and Non-functional requirements), so every criterion has something earlier in the document to trace to, and is followed by the Verification strategy section that describes how to check it (see [verification.md](./verification.md), when writing that section). Sourced from INVEST-adjacent testability practice and BDD/Gherkin acceptance-criteria craft: [LogRocket's INVEST guide](https://blog.logrocket.com/product-management/writing-meaningful-user-stories-invest-principle/), [Agile Alliance's INVEST glossary entry](https://agilealliance.org/glossary/invest/), [AltexSoft's acceptance-criteria guide](https://www.altexsoft.com/blog/acceptance-criteria-purposes-formats-and-best-practices/), [Adaptive US on acceptance criteria](https://www.adaptiveus.com/blog/how-to-leverage-nfrs-to-develop-acceptance-criteria), and [Cucumber's Gherkin style guide](https://cucumber.io/docs/bdd/better-gherkin/).

## Independent Verifiability

A reviewer can check a criterion by observing the result under a stated precondition. Given/When/Then is one way to express that check.

**Worked example:**

- **Background.** A reader who finishes an article has to scan a long list of related articles to choose what to read next.
- **Scope.** Limit the requirement to how many related articles appear at the end of the article. Leave their selection and order unspecified.
- **Functional requirement.** A reader who reaches the end of an article sees up to three related articles.
- **Acceptance criterion.** Given an article with four related articles available, when a reader reaches its end, at most three related articles are shown.

A reviewer can count the articles on the page. Three meet the upper bound and four exceed it, regardless of their order.

**Guidelines:**

- MUST phrase each criterion as one observable behavior a reviewer can check from the diff or the running product.
- MUST NOT require the reviewer to read implementation code to judge whether a criterion passed.
- SHOULD write each criterion so it can be judged independently of the others.

## Concrete Over Adjectival

“The confirmation appears within three seconds” gives the reviewer a threshold to measure.

**Guidelines:**

- MUST apply [Concrete, Checkable Language](./plan-wording.md#concrete-checkable-language) to each criterion.
- SHOULD prefer a concrete number or threshold over a relative claim ("under 3 seconds" rather than "fast").

## Unaffected Criteria: Property, Not Proxy

A byte comparison can reject an essential link repair yet pass unchanged text that points to a deleted target. Ask what must remain true and what repair the change makes unavoidable. When the proxy and the property diverge, record why the criterion changed so the next reviewer can check the same promise.

**Example:**

- **As a proxy** — "The three paragraphs following the list are byte-identical to their prior state."
- **What it was protecting** — that those paragraphs still make the claims they made, and every reference inside them still resolves to something that exists.
- **As a property** — "The three paragraphs following the list still make the same claims, and every reference in them still resolves to something that exists; any edit to them is confined to what removing the list made unavoidable."

Both forms are judged from the diff — the property form asks a reviewer to check something more specific there, not to stop checking the diff at all.

**Guidelines:**

- MUST name, in an unaffected criterion, the property that must survive rather than a mechanical equivalence standing in for it.
- MUST keep that named property judgable from the diff, so stating intent does not cost the diff-checkability every criterion in this file already requires.
- MUST reconcile the criterion, not the work, when the two diverge, and record the reconciliation rather than applying it silently.

## Gates and Bullets

Keep project gates with the steps that run them so reviewers can see which outcomes distinguish this change.

**Guidelines:**

- MUST keep verification gates (format/lint, test suites, build) out of the criteria checklist; they belong in the Verification strategy section per [verification.md](./verification.md).
- MUST write each criterion as a plain bullet (`-`), not a task-list checkbox (`- [ ]`) — unless the target process actually checks the boxes, an unchecked box reads as perpetually incomplete.

## Traceability

If no earlier section backs a criterion, either the spec is incomplete or the checklist expands scope. A project’s Definition of Done sets the bar across changes. Criteria identify the outcomes particular to this one.

**Guidelines:**

- MUST trace every criterion back to something the spec's other sections actually specify.
- MUST NOT introduce net-new scope only in the acceptance criteria.
