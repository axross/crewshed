# Change Management

Keep every task safe to review by isolating its goal and cause.

## Stay Within Scope

Extra changes obscure what caused a regression and make rollback harder.

**Example:**

> **Caller change:** A chart now accepts timestamps tagged as seconds as well as its existing milliseconds input. Its shared decoder expects milliseconds. Convert the new input in the chart caller and check that each input displays the expected time.

**Guidelines:**

- MUST only make changes that are necessary to fulfil the stated task. A task boundary is the single user-facing goal described in the request.
- MUST preserve existing behavior and routing during refactors unless the requested change intentionally modifies them.
- SHOULD flag opportunities for improvement — technical debt, naming issues, missing tests — as a written note to the user rather than making unsolicited changes.

## Choose a Causal Correction

Aim for the smallest coherent correction without speculative redesign. Patching a cited line can miss the cause. [SRE troubleshooting](https://sre.google/sre-book/effective-troubleshooting/) tests explanations against expected and observed behavior. [Refactoring workflows](https://martinfowler.com/articles/workflowsOfRefactoring/fallback.html) separate preparatory, behavior-preserving work from behavior changes.

For feedback or uncertain intent, use the project's conduct practices for feedback judgment. In their absence, keep diagnosis separate from authority.

1. Separate the observation, explanation, and suggestion.
2. Check the factual premises of each.
3. Return unresolved human tradeoffs rather than treating a proposed fix as a new requirement.

Use available maintainability and domain practices for design. Their absence never justifies speculative abstractions.

**Examples:**

> **Shared cause:** A chart and an export both misread timestamps. Tracing confirms their shared decoder mixes seconds with milliseconds. Correct that conversion at its owner rather than multiplying values separately in each consumer; verify both consumers and the already-correct input variant. A shared symptom alone would not establish a shared cause.

> **Mechanical fix:** A documentation link still names a renamed target. Correct the link and check its destination. No architectural investigation or invented competing explanation is needed.

> **Urgent mitigation:** An authorized temporary feature disable stops harmful writes while diagnosis continues. Record what it prevents, what remains unresolved, and how resolution will be verified; the stopped symptom alone does not establish a permanent fix.

**Guidelines:**

- MUST trace a consequential correction from the expected and observed behavior to an evidenced failure mechanism and its owning responsibility before choosing a permanent remedy; urgent mitigation can precede complete diagnosis, and a cited line or failing check alone does not establish the owner.
- SHOULD prefer a correction to that mechanism over compensations in its consumers, comparing credible remedies against required behavior, scope, complexity, and regression risk. A guard, retry, or adapter is appropriate when the actual contract and failure mechanism justify it.
- MUST NOT add an exception, suppression, or relaxed test expectation solely to hide the symptom or satisfy the review; a changed expectation needs independent support from the intended contract, not the output of the proposed implementation.
- SHOULD address a verified shared cause with one coherent correction rather than independent symptom patches. The project's review-disposition practices, where present, still own each finding's identity and resolution evidence; without them, account for each concern in the response.
- MUST distinguish temporary mitigation from verified resolution, retaining its limits and unresolved risk under the work's existing reporting and authority rules.

## Make Incremental Changes

Verifying one step at a time identifies which change introduced a failure.

**Guidelines:**

- SHOULD decompose large tasks into a sequence of small, independently verifiable steps.
- MUST verify each step (see [code-quality.md](./code-quality.md)) before moving on to the next. Do not accumulate unverified changes across many files before checking.

## Follow Existing Patterns

Following local patterns lets reviewers focus on behavior without relearning the style.

**Guidelines:**

- MUST read the code in the area you are modifying. Mimic its architecture/structure, naming conventions, and coding idioms.
- MUST search the codebase for how similar problems are already solved.
- MUST NOT silently change conventions that are already established project-wide. If there is a compelling reason to change a convention, surface it to the user first.

## Adding Dependencies

Dependencies add maintenance, supply-chain risk and bundle weight. Compare options for portability and evidence of continuing support.

- For a new dependency,
  - MUST compare at least two packages.
  - MUST prefer platform-agnostic packages over platform-specific ones. This keeps future targets open.
  - MUST prefer more popular, well-tested and maintained packages.

**Guidelines:**

- SHOULD NOT add a new dependency when the task can be reasonably accomplished with the packages already in the project's manifest, or with built-in language/platform APIs.
- MUST add dependencies through npm rather than editing the manifest by hand, so the lockfile stays consistent.
