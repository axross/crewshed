# Verify a reader's route

Suppose the [operator's “rollback decision” link](../assets/docs-example/index.md#operations)
lands on “Releasing.” Change the caller's fragment from `#releasing` to
`#rolling-back`, then follow it again. At
[“Rolling back”](../assets/docs-example/operating/deployment.md#rolling-back),
the release operator first checks for data removed by a destructive migration.
If data was removed, hand the restore to on-call. Otherwise, redeploy only a
recorded previous revision compatible with the current schema.

**Guidelines:**

- SHOULD sample real tasks before and after a substantial move. Record the question, starting path and fragment, pages and sections opened, owning answer, limiting condition and stopping point for each route.
- MUST exercise the root, the relevant subject index and representative callers such as a README, runbook or dependent concept. Follow the affected routes at the documentation revision in the checkout and in any separate manual the project distributes. A root shortcut can hide a missing choice at a subject index. Run the checks for the project’s format and distribution ([pre-OKF](./check-focused.md), [OKF root](./check-root.md) or [export](./check-export.md)).
- MUST open the link from the original caller, including a caller whose target path still exists. Check the first passage for the answer and its exceptions. Repair misleading text, a wrong fragment or a detour in the caller. If the owner moved, [preserve supported entries](./links.md#preserve-the-reading-route). Follow a second link when the reader needs another owner's evidence or decision.
- MAY compare hops, distinct files or bytes opened to diagnose a detour. Count a file once per question and starting point when measuring whole-file exposure. Use the decision and its limits to judge the change.
