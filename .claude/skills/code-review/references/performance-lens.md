# Performance and Reliability

This lens asks two questions of a change: what does it cost at runtime, and how does it behave when something fails. Flag the risk and, when you cannot measure it, say so and lower confidence accordingly.

- Flag an N+1 access pattern (iterating a collection and issuing one query or request per item) and a data read with no projection, filter, or result limit where the dataset can grow.
- Flag independent async work awaited sequentially into a waterfall when it could run concurrently, and a heavyweight or server-only module pulled into a client-shipped bundle.
- Flag caching applied to per-user, per-request, or authenticated data, and a new cached source with no write-side invalidation or no deliberately chosen lifetime.
- You should flag large or unoptimized assets that bypass the project's asset pipeline, missing intrinsic dimensions, and above-the-fold media that is not prioritized (or below-the-fold media not deferred).
- You should flag error handling placed in a nested helper instead of the root call site, and an error-reporting call that fires after an early return so the failure is never captured.
- You should flag a slow or external operation with no surrounding observability (a start/complete log pair or equivalent), and a new segment that needs a custom error boundary but has none.
- Mark any unmeasured performance claim "needs verification" and name the measurement that would confirm it.
