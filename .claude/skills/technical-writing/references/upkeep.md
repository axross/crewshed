# Consulting and Upkeep

## Consult before planning

A change to retry timing can invalidate both the scheduler's contract and an
operator's procedure for recognizing a stuck job. The index identifies the
initial owners. Their preconditions and authority links reveal other readers.

**Guidelines:**

- MUST consult the index to locate unfamiliar subjects before planning a change. Follow precise caller links directly and trace the dependencies whose claims the change would invalidate.
- SHOULD stop reading when the routes establish that the change affects no documented claim. Revisit that conclusion if implementation reveals a dependency.

## Find the affected claim

| Change                                            | Consult                                                                      |
| ------------------------------------------------- | ---------------------------------------------------------------------------- |
| A metric changes eligibility, units or weighting  | Its Definition and the Specifications that consume it                        |
| A mode returns a different result or error        | Its result Specification and readers that present the value                  |
| Responsibility moves between components           | The Architecture, diagrams and operational diagnostics that use the boundary |
| A team changes an implementation practice         | Its Convention, counterexamples and enforcement                              |
| A release permission changes                      | The Policy and each entry point that relies on it                            |
| A command, prerequisite or success signal changes | Its Procedure and the caller's route to recovery                             |
| A term, file or heading moves                     | Glossary conventions, indexes, inbound links and external anchors            |

**Guidelines:**

- MUST trace the changed decision through the terms readers use for the question and the action it permits. A link to a surviving page or a sentence in another runbook can still direct readers to the old behavior. Correct invalidated claims and their entry points in the same change.
- SHOULD leave a page alone when the change preserves its claims and reading routes.
