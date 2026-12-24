# Verification Strategy Craft

Read [plan-wording.md](./plan-wording.md) first. Its rules apply here too.

Repeatable checks let another reviewer confirm the result.

Apply this reference when drafting or reviewing the **Verification strategy** section of a spec — the ordered list describing how to confirm the work is done. It follows Acceptance criteria: the criteria say _what_ done means; the strategy says _how_ a person or pipeline checks it. Sourced from test-planning and bug-reporting practice: the [ISTQB glossary on test strategy](https://glossary.istqb.org/en_US/term/test-strategy) and [test plan](https://glossary.istqb.org/en_US/term/test-plan), the [Kubernetes KEP template's test plan](https://github.com/kubernetes/enhancements/blob/master/keps/NNNN-kep-template/README.md), and [Mozilla's bug-writing guidelines](https://bugzilla.mozilla.org/page.cgi?id=bug-writing.html).

Where a project's change-loop practices require a criterion to carry an external-verification designation and evidence destination, that annotation is traceability metadata, not a replacement for its observable outcome or verification steps. Follow those practices for the annotation's representation; the Verification strategy still maps the designated criterion to its agreed method and evidence destination.

## Ordered, Executable Steps

Give the reviewer a numbered sequence that catches failures early without requiring guesswork. “Run the e2e suite” names an action. “Make sure it works” leaves the reviewer to invent one. Include the expected result so a different reviewer can recognize failure.

**Guidelines:**

- MUST write the section as an ordered list; each step names a concrete command or an observable check with its expected outcome.
- MUST preserve the order of dependent steps. For bugs, reproduce the failure first, repeat the check after the fix, then run the required project gates. Within each stage, run the cheapest, most failure-prone independent checks first.
- MUST keep every step traceable to an acceptance criterion or a verification gate; a step that verifies nothing the spec states is scope creep in disguise.

## Steps to Reproduce for Bug Work

Follow Mozilla’s reproduction discipline. Unless the steps expose the original defect, a passing run after the fix cannot show that the defect disappeared. Keep the conditions and actions constant so only the expected result changes.

**Guidelines:**

- MUST, for bug work, open with numbered steps to reproduce the defect and the currently observed (broken) result.
- MUST state the post-fix expectation over the same steps — what running them shows once the fix lands.
- SHOULD note the environment specifics (route, data state, viewport, platform) when the defect only reproduces under them.

## Verification Gates

Passing the feature checks can still leave a broken build. Use the project’s development and verification conventions to identify required gates, typically format/lint, applicable unit, integration and end-to-end suites, and build. Give readers enough information to run them while leaving command syntax to project tooling docs.

**Guidelines:**

- MUST list the verification gates the changed surface requires as trailing steps, drawn from your project's own verification conventions.
- MUST state why a normally-expected gate is skipped (e.g., "docs-only change — test suites and build are unaffected"), never skip one silently.
- SHOULD name the gate and point to the section of the project's tooling guide that gives its command. Tell the reviewer where to run it and what result means it passed.

### Example verification strategy for a macOS save bug

In this example, the editor project's development guide gives the following instruction under “Lint checks”:

> From the repository root, run `npm run lint`.

1. On macOS with the affected editor build, open a saved file containing `draft`, replace the text with `final`, and press Command-S. Close and reopen the file. Observe that it still contains `draft`.
2. On the fixed build, start with the same file containing `draft` and repeat the edit, save, close, and reopen actions on macOS. After reopening the file, verify that it contains `final`.
3. From the repository root, run the lint command in the development guide's “Lint checks” section. Expect exit status 0.

## Coverage to Add or Update

A passing suite may never exercise the new behavior. Name the suite and behavior together so a reviewer can tell whether the promised coverage actually landed. Project testing conventions govern how to write those tests.

**Guidelines:**

- MUST name the test coverage to add or update as verification steps — the suite (unit, integration, e2e) and the behavior each addition pins down.
- MUST defer test-writing mechanics (naming, structure, locators, fixtures) to your project's own testing conventions rather than restating them here.
- SHOULD state when no new coverage is warranted and why (e.g., existing suites already pin the behavior; the surface is documentation-only).
