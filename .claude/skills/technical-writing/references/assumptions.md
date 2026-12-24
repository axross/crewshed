# Assumptions and Open Questions

Read [plan-wording.md](./plan-wording.md) first. Its rules apply here too.

## Assumptions vs. Open Questions

An assumption is a belief the plan depends on. Put it where the reader first encounters the problem so they can see what to revisit if it proves false. Ask blocking questions before finalizing the plan and keep non-blocking ones at the end.

**Guidelines:**

- MUST state assumptions and constraints the plan relies on in the Assumptions subsection under Background, distinct from open questions.
- SHOULD flag an assumption the reader is likely to disagree with rather than build around it unstated.

## Open Questions and Risks

As in the RFC tradition’s “Unresolved questions”, non-blocking questions can remain TBD. End with a record that people and agents can recover later. Separate non-blocking unknowns from known hazards so readers can act on the mitigations.

**Guidelines:**

- MUST end the document with an Open questions section; "None" is a valid entry and still worth stating.
- MUST record only non-blocking items here; a question that blocks confident planning is asked before the plan is finalized, never parked.
- SHOULD record a known hazard as a risk with its mitigation (e.g., "Risk: X may happen — mitigated by Y"), distinct from genuine unknowns.
