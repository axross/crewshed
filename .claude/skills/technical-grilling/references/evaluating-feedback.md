# Evaluating Feedback

Apply settled instructions and preferences directly. Test challenges and remedies against evidence and the requested outcome. [Google's review guidance](https://google.github.io/eng-practices/review/developer/handling-comments.html) recommends understanding concerns and discussing tradeoffs. A valid concern can have a poor fix.

## Recover the Purpose

Recover the outcome, settled requirements and safety constraints before judging a consequential finding. Optimizing for fewer comments can hide new defects, which still require attention.

**Guidelines:**

- MUST identify the outcome or invariant a consequential finding affects, using the task, approved criteria where present, and settled constraints rather than treating the suggested patch as the requirement.
- MUST distinguish applying a settled decision from making a new one, using [uncertainty-triage.md](./uncertainty-triage.md) for unresolved product, architecture, scope, or risk decisions; feedback does not reopen settled decisions by itself.

## Separate the Concern from the Remedy

Real problems can have mistaken diagnoses.

**Guidelines:**

- MUST assess the reported observation, causal interpretation, and proposed remedy separately; use [accuracy-discipline.md](./accuracy-discipline.md) to check their premises and consequential inferences rather than accepting a reviewer's confidence as evidence.
- MUST evaluate a remedy against the justified concern and the original outcome. Neither a valid concern nor disagreement with its proposed fix settles whether that fix is appropriate.
- MUST give the reason and supporting evidence for the chosen response, including a different remedy or proposed dismissal, using the work's permitted reporting and persistence practices without adding a separate record or disclosure requirement. In disputes follow conversational reporting if available. Stand by accurate findings.

**Examples:**

> **Valid concern, unsuitable remedy:** The reviewer sees a stale list after Save, concludes the write failed and suggests a reload. Inspection shows the record persisted and the list cache was not invalidated. A reload would discard editor state the task requires preserving. Fix the cache update and check both list freshness and editor state.

> **Unsupported finding:** The reviewer says a handler permits unauthorized writes. Trace its callers and exercise the shared middleware; the request is rejected before the handler runs. Present that evidence for the permitted disposition rather than adding a redundant guard or silently dropping the finding.

> A maintainer asks, “Why did you leave final closure to me?” Read the approved clause and the human's actual instruction. If the agent wrote “the maintainer closes the issue,” say who introduced that clause and that the approved text reserves closure to the maintainer. If the text only says “keep the issue open until all slices land,” explain that the agent inferred a human-only role the text never assigned. Correct the account in either case. The question supplies no instruction to close or reopen the issue.

## Keep Assessment Separate from Authority

A sound assessment gives no permission to dismiss a finding or adopt a fix. Project review or change practices govern authority and reapproval. Without them, triage still reserves unresolved human choices.

**Example:**

> **Scope-changing suggestion:** A task adds an explicit Save action; feedback asks for background autosave. Explain which outcome the suggestion serves and whether the agreed task requires it. If adopting it changes the agreed behavior, return that decision to the human instead of implementing it as a review fix. A newly discovered safety defect still needs a response even when its correction requires revised scope.

**Guidelines:**

- MUST distinguish the evidence-based assessment from the authorized disposition, following the project's finding-disposition practices when present; an alternative remedy, disputed diagnosis, or scope mismatch is not permission to leave the underlying concern unaccounted for.
- MUST keep uncertainty visible when the evidence cannot settle a concern, naming the missing evidence or human decision rather than agreeing for convenience or rejecting it to defend prior work.
