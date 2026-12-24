# The Criteria List

## Coverage: Happy Path, Edge Cases, Non-Effects

Many defects hide beyond the primary flow. Boundary-value analysis checks a limit and the first value past it to expose boundary errors. A happy path can still pass while a neighboring surface breaks, so give that surface its own criterion.

**Guidelines:**

- MUST cover the happy path.
- MUST cover the relevant edge, disabled, empty, and error states.
- MUST include an explicit "X is unaffected" criterion when the change sits next to a surface that must stay untouched.

## Right-Sized Checklists

Too few criteria leave gaps. A long list may describe several stories or repeat one outcome. Practitioner estimates of three to seven or eight are a starting point.

**Guidelines:**

- SHOULD right-size the checklist to roughly three to seven criteria; treat materially more as a signal to reconsider the change's scope rather than padding restatements of the same behavior.
- MUST NOT restate the same observable behavior across multiple bullets.
