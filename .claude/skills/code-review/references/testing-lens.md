# Testing and Verification

Tests are how a change proves it works and stays working. Review them as behavior, and treat missing verification as a gap the report must name, not silently accept.

- Flag a new route, feature, or visually distinct surface that ships with no corresponding test coverage.
- Flag a test that asserts an implementation detail (a private call, an internal shape) rather than an observable contract, since it will fail on harmless refactors and pass through real regressions.
- Flag a regenerated snapshot or golden file whose visual/output change is not explained, and a removed snapshot not paired with a removed or restructured test.
- Flag a committed focus/only or skip marker, and any weakening of anti-flake configuration or "fix" of a flaky test by adding a sleep, retry, or poll instead of removing the nondeterminism.
- You should flag a new user-facing element that an end-to-end test would target but that exposes no stable test hook.
- You should flag missing manual verification when the change touches a data-driven surface (non-default and empty states), a routing change (the not-found path), or dev-server output (new warnings or errors), subject to the [Acceptance Criteria](./review-lenses.md#acceptance-criteria) boundary.
- Record which checks ran and which were skipped, per evidence-and-reporting.md; unverified is not the same as verified-passing.
