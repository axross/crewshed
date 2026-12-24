# Verification Evidence

Assess what each check establishes for the change.

## Review Finding Scope

A gap can leave contributor verification incomplete even when a reviewer cannot report it.

Apply available code-review finding boundaries before raising any QA finding. For missing external confirmation or evidence alone, check the acceptance-criteria limit on code inspection. Without that owner apply these evidence rules under project review policy. No extra exclusion follows.

## Evidence-Adequacy Decision Flow

Walkthroughs age as models improve. Keep the required order. Work by changed surface so a skip cannot hide a separate failure.

1. Identify the obligation and current integrated material.
2. Record what each skipped required check leaves open, why and at what risk. Apply [finding scope](#review-finding-scope) to gaps and continue.
3. Require a named command, manual route or reasoned inspection and an observed result per remaining check. Missing or failed required checks cannot prove compliance.
4. Reject irrelevant, stale or insensitive evidence. Leave the claim open.
5. Compare with an independent expectation. Record a demonstrated mismatch as an output violation subject to finding scope. Otherwise credit only the property shown. Finish all claims and checks before moving on.

Use the applicable rule and project severity tiers for reportable gaps.

## Acquisition Is Not Conformity Evidence

Knowing the rule cannot establish that the output follows it. For an overridable width of 160 and a consumer override of 240, consider three observations.

- Full instructions and effective width 160 still show a violation.
- Independently confirmed width 240 verifies that property even if acquisition remains unknown.
- Full instructions and unrelated lint success establish neither the override nor safe-area compliance.

Consult available contributor verification practices for how to obtain and bound integrated evidence. Otherwise credit only independently observed properties of the material, platform and stage inspected.

A non-author reviewing an open pull request need not list successful loads or checks here. Review and delivery practices govern fresh input and completion.

## Relevance and Currency

Reject stale or unrelated results. An earlier revision can differ from the integrated one. Inspection shows a branch, rendering shows a surface, simulation or emulation shows that runtime, and device use shows hardware behavior. Separate results leave any unexercised connection open.

## Evidence Required Before Completion

A change description can omit a run. Never infer from its silence that a check did not run. Accept author reports or project results wherever recorded as evidence that a command ran. Independent project results take precedence for the same run. Establish correctness separately.

- Require evidence of project format and lint runs after code or documentation edits.
- Require [manual evidence](./manual.md) for affected outputs within the listed conditions. Apply finding scope separately.
- Record a concrete reason and residual risk for each required skip. Leave it unverified.
- Require a second verification statement after each Critical or Major fix. The original result predates the repair.

## A Result That Could Not Have Come Out Otherwise

For `é` (U+00E9), UTF-8 uses two bytes (`C3 A9`) for one code point. A count of two supports byte counting here, one supports code points. For `a` both give one.

Verify that the fixture predicts different results under the candidate behaviors. Reject any result that would be unchanged if the behavior were absent or broken. Unit testing owns assertion design when the assertion misses the distinguishing output.

For a claimed failure cause, confirm the check ran and failed for exactly that reason. A broken harness can look identical. When one green check alone covers a behavior, ask how it was shown to fail, for example by reverting the fix, removing the branch or breaking the input, unless there is a good reason to omit that request.

## Evidence Format

A short report can make a skip actionable.

> On this revision I opened a draft on the record-detail screen in desktop Firefox. “Unpublished” appeared above the title. I checked available runtimes and skipped iOS because this host lacks a simulator. The banner may clip there. A human still needs to check the layout on a device.

Prefer naming each actual command and its result, each manual route or surface and its observed state. Include relevant log, screenshot or diff context by default when command success leaves the effect unclear.

Reject “tested manually” or “looks fine” without the route, state or behavior checked. Never credit a command for a surface it did not exercise.
