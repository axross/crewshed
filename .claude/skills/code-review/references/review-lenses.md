# What to Flag: Review Lenses

Apply these lenses to decide _what_ to look for once scope is set. Each lens is a class of defect, not a checklist to recite in full on every review — load the lenses that materially overlap the diff and skip the ones that do not. Every lens flags problems and cites the concrete risk; none rewrites the code.

Application security, testing, verification-evidence, code maintainability, component and instrumentation practices own their areas in depth; follow them for that depth when the diff touches the area. The checks here hold either way.

## Correctness

Correctness is the lens no change can skip: the other lenses assume the code does what it claims. Read the changed logic against the inputs it will actually receive, not those the author had in mind.

- Trace each changed branch against its boundary inputs (empty, zero, negative, null/undefined, the maximum, and the malformed) and flag any that produce a wrong result or an unhandled throw.
- Verify that a changed function's contract (its parameters, return shape, thrown errors, and side effects) still holds for every caller found while scoping.
- Flag an async result whose completion the caller depends on but does not await (or otherwise sequence), and any race between concurrent operations that share state.
- Flag an error path that is swallowed, logged and then continued as if it succeeded, or caught so broadly it hides an unrelated failure.
- Flag off-by-one bounds, inverted conditionals, and comparison/assignment or truthy/exact-equality confusions in changed expressions.
- You should assess acceptance criteria under the code-inspection boundary below.

## Acceptance Criteria

Another inspection round cannot establish a real-device result or a machine-specific measurement from code. Review findings therefore distinguish an evidenced violation from a criterion whose verification happens outside the diff. A criterion requiring a device measurement does not become a finding because its evidence is missing; changed code that contradicts the criterion still does.

This boundary concerns acceptance-criteria findings, not other evidenced defects. It does not waive contributor verification, publication of required evidence, or self-review's reporting of skipped required checks. A known unmet requirement remains unmet even when the review does not mention it.

- Report acceptance-criteria violations that code changes can demonstrate, using the applicable evidence and severity rules.
- Do not raise a finding solely because a criterion needs a real device, machine-specific measurements, or other verification outside code inspection, whether or not it carries an out-of-tree designation or evidence link; generic project-rule conformance and verification checks must not reintroduce that absence-only finding.
- Do not re-run or judge that external evidence as part of the acceptance-criteria inspection check.

## Refactoring Opportunities

Review can identify a smaller, clearer structure without turning the change into a cleanup campaign. Examine changed code for concrete simplifications; a shared responsibility duplicated by the change is a candidate, while a speculative abstraction for future callers is not. The existing evidence and severity rules decide whether and how to report an opportunity, without a new severity floor.

- Examine changed code for concrete ways to simplify responsibilities, remove meaningful duplication, or reduce unnecessary complexity, and report opportunities supported by evidence under the existing severity rules.
- Do not expand this examination into unrelated pre-existing cleanup or speculative abstractions.

## Maintainability and Design

Maintainability is about the next person to touch this code. Flag structure that will cost future readers, but do not block a merge over taste the project has not codified.

For added content, look for material a reader could lose without losing a rule or behavior. Look for rules a neighbour already owns, copied upstream documentation, restated general knowledge, routes without a selection condition and obligations out of proportion to the change.

- Examine every content-adding change for cuts. Record what to remove and why in the internal findings, or record an explicit "nothing" in Verification Evidence. For posted output, apply the selected arrangement's [reporting shape](./posted-review-policy.md#reporting-shape) and [summary scope](./posted-review-policy.md#summary-scope).
- Flag a name that misdescribes what a value or function does, and identifier or file names that break the surrounding directory's established convention.
- Flag dead code introduced by the change: unused imports and variables, unreachable branches, and commented-out blocks.
- Flag a comment that only restates the code it sits beside; the fix is deleting the comment, not rewording it.
- Flag a reference to the project's own issue or ticket tracker left in a comment outside a `TODO(#123):` comment, or outside whatever TODO convention the project documents in its place; an SPDX identifier, a linter-suppression reason, a documentation standard's reference link, and a citation of an upstream bug or specification are not violations.
- Flag a magic number or string where a shared constant or token already exists, or where one clearly should.
- You should flag a new shared abstraction with fewer than two real call sites (speculative generality) and, conversely, genuinely duplicated logic that should be consolidated, but only when the duplicates are the same concern, not merely similar-looking; a declared design-system tier changes this, as stated under Design-System Tier Placement below.
- You should flag a unit whose complexity or length crosses the project's configured threshold, or that mixes several responsibilities at one level.
- You should flag logic placed at the wrong tier (route-local code duplicated instead of shared, or one caller's concern hoisted into a shared module), subject to Design-System Tier Placement below.
- You should flag a drive-by refactor unrelated to the stated goal as a scope concern, separately from the change itself.

### Design-System Tier Placement

A project's declared tier for domain-neutral UI changes how the speculative-generality and wrong-tier findings above apply.

- You should check the host project for a declaration naming the tier's location, what it admits, and its owner, in its documentation, agent entry file, or project-specific skill, before applying the next two bullets; without one, with a lint rule alone, with a bare `ui/` or `common/` directory, or with a statement missing any of the three, the two findings above stand.
- You should not report a single-consumer UI component placed in a declared tier that admits it as speculative generality or wrong-tier placement.
- You should flag a domain-neutral UI component, meaning a primitive or control with its own file and export, that the change adds or moves into a feature when a declared tier admits it, and leave pre-existing placement alone; a private fragment unexported in its caller's file is not left behind.
- You should flag an unused variant, prop, or slot as speculative generality inside a declared tier as anywhere else; the exemption never excuses it.
