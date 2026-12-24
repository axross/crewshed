# Dependencies

A dependency can delay work until a prerequisite finishes and silently require success. Even a test for a skipped result can retain that implicit requirement.

## Review a new dependency

Derive expected downstream effects before choosing conditions. Inspect both written and implicit status checks. Evaluate every direct prerequisite outcome that changes eligibility, including skips and cancellations where applicable. When a predicate singles out one job, use its result through a direct dependency. A different job can fail independently.

Suppose a build skips documentation changes. Packaging needs success and diagnostics need that build to fail. An independent summary must cover every non-cancelled run. Making all three depend directly on the build exposes its result but can suppress the summary.

| Build   | Package | Diagnose | Summary by default | Required summary |
| ------- | ------- | -------- | ------------------ | ---------------- |
| Success | Runs    | Skips    | Runs               | Runs             |
| Failure | Skips   | Runs     | Skips              | Runs             |
| Skipped | Skips   | Skips    | Skips              | Runs             |

Reject the edge alone. Keep default success for packaging. Explicitly allow failure for diagnostics and require this build's failure. For the summary replace implicit success with a condition excluding only runs already cancelled at evaluation. Accept that correction on graph inspection. If a script writes the summary, pass the direct result and [trace inputs and status](./result.md). After a skip it must work without an artifact.

Normally compare predictions with representative runs when available. Match the triggering event and ref, job conclusions, step logs and artifacts. Here inspect the build result, three downstream conclusions and actual summary content for each case. Record cases observed separately from those traced only on paper.
