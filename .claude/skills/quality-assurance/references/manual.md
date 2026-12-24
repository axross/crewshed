# Manual Verification Evidence

A rendered surface can reveal what source inspection misses. When exercising a change, consult available contributor guidance to map affected surfaces and choose runtime or device checks.

## Required Manual Checks

Use the practices governing each surface to identify risk. For every applicable check within [finding scope](./proof.md#review-finding-scope), ask the author for confirmation in the pull request description or review thread. Flag missing confirmation as Major within that scope. Use the [evidence format](./proof.md#evidence-format) for results and gaps.

- Exercise each affected user-facing view, screen or route-local component via the project's dev-server command. Without a runnable app review the rendered output.
- For any routing or not-found change, request a nonexistent identifier and verify the not-found UI. Valid routes cannot expose a broken fallback.

Where the project has the corresponding capability, also require the following checks. A default screen alone misses these paths.

- For a user-facing surface, exercise each shipped web and native platform the author's host can run. Accept simulation or emulation. A reasoned skip naming residual risk satisfies the reporting requirement while leaving the property open.
- For properties development verification reserves to hardware, require a human device check or a reasoned skip naming residual risk. Simulation alone cannot establish them. Use that practice's claim fields without adding any.
- Exercise each supported non-default content state on affected data-driven surfaces, including drafts or unpublished records where supported.
- Load a changed live or CMS preview inside its preview or admin surface.
- Inspect affected metadata responses directly, such as page source, sitemap, robots endpoint or social-share preview.
- For content or markup pipeline changes render a record containing the affected construct end to end.
- For instrumentation configuration changes confirm startup without exceptions and account for every affected destination. Startup alone says nothing about delivery.

Observe a recognizable test exception in the error tracker, identifiable sample at the metrics receiver or expected analytics event at its destination, according to the signal each configuration controls. For deliberately disabled delivery name the environment and show the effective disabling configuration. For an unobservable destination record a skip with signal, destination, environment, reason, remaining unknown behavior and risk. Report observations at the others.

## Dev-Server Output Inspection

Warning changes can reveal a regression or lost coverage before users see it.

- Flag Major for warnings from the project aggregate check on the changed branch absent from the same command on base, or base warnings lost without explanation in the change.
- Flag Critical if the change causes an uncaught exception during normal interaction. Users see the error even if tracking captures it.
- For added logging or data-layer calls, normally request the relevant aggregate output snippet in the pull request description to locate the change.

## What Manual Verification Cannot Replace

Always check [lint](./gate.md) separately. A clean launch cannot detect all source rule violations.
