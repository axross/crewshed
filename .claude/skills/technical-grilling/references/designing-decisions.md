# Designing Decisions

Use for human choices mid-task or in an [interview](./clarifying-interview.md), including questions returned to a parent. Use the human's reply language.

## Presenting a Decision

An informed choice requires outcomes the owner can compare. Establish the criteria first. Ask neutrally so a recommendation does not become a cue to agree.

**Good Example:**

> _"Should the export include archived rows?"_ — **Include them (Recommended)** matches the current report, whose query already counts archived rows; **Exclude them** makes a smaller file, but totals no longer reconcile. Another answer is welcome. The human owns this product decision because the requirements do not settle it. Export filtering and its expected totals remain blocked until the human answers.

**Guidelines:**

- MUST supply the question, alternatives and their consequences, why a human decision is needed, affected or blocked work, and the decision owner whenever handing a question to the host or a parent. Ordinary prose suffices; no fixed schema is required.
- MUST frame the decision as 2–4 concrete options, state the **default you would otherwise take** and mark it recommended, and leave room for an answer outside those options without relying on a built-in choice.
- MUST give each option the consequence of choosing it, so the human is choosing between outcomes rather than between labels.
- MUST state, for the recommended option, why it is the one you would take, and cite the evidence it rests on when there is any — what investigation found, the source consulted — so the human can weigh the recommendation instead of taking it on trust.
- MUST NOT supply a human answer even as a disclosed assumption. [Triage](./uncertainty-triage.md) reserves it to the owner.

## Decisions in One Prompt

A pull request makes reviewer selection relevant. Declining it removes that choice. A dependent question asked too early can suggest a commitment the human never made.

- MUST group the full [round](./clarifying-interview.md#walking-the-decision-tree) of independent choices together. Defer dependents unless the project explicitly adopts a conditional prompt for that decision.
- MUST show dependencies and evaluate prerequisites first. Use only explicit compatible answers on applicable branches. Return the decisions and dependencies for delivery and recompute from matched answers.
