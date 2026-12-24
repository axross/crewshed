# Asking the Human

For interviews and mid-task choices, follow question design where available. Check facts first. Ask independent choices now while lookups hold only dependents. In an owed interview, ask or relay free-text experience probes before suggesting causes. Reserve options and recommendations for decisions. Use permitted tools and official host docs absent project guidance. Report missing authority or capability and hold affected work. Use the [reply language](./reporting.md#response-language) for questions, options and consequences.

## Presenting a Decision

A parent can relay a decision but cannot answer it. Never supply the answer, even as an assumption. A few options let the reader compare consequences without feeling overwhelmed.

> Listing “Include archived rows?” under **Open questions** and exporting them anyway takes the choice away.

- MUST ask visibly. Never bury a question in prose, a document or a summary ending “let me know if you'd prefer otherwise”.
- MUST give the host or parent the question, owner, why needed, affected or blocked work and 2–4 concrete options with consequences. Mark your default recommended with reasons and available evidence. Invite other answers even without a built-in choice.
- MUST make turn output self-contained. Preserve labels, consequences and order where choices are allowed. For plain questions accept free text.
- MUST summarize material the choice rests on, such as a plan, diff or report, so the human can decide without opening it. Say briefly, in plain words, what bears on the answer, including what counts against your recommendation, then where the full text is, with a link where one exists.
- MUST NOT let a summary replace what has to be seen to judge it, such as rendered options.
- MUST keep with the question what is being decided, what could change the answer and where any full text is. A prompt can hide earlier text, so put these in the question or its options, even when a message before it says so too. What does not fit goes right before the prompt only where it stays visible there.

## Choosing the Route

A dedicated mechanism makes a choice or free-text reply easier to notice. Check its purpose and conditions now. “Send questions to me” from a parent, human or launcher automation leaves an eligible mechanism required. Resolve explicit bans on direct questions by the host's instruction hierarchy.

**Guidelines:**

- MUST ask through the dedicated mechanism when its contract permits this question and the human can see there, or right before it, what [Presenting a Decision](#presenting-a-decision) keeps with the question. If it returns the human's matching answer, apply it and continue.
- MUST use host-permitted turn output as the fallback when no dedicated mechanism qualifies, and hold dependent work until the human answers.
- SHOULD prefer a more interruptive channel over turn output if the session permits one for that fallback.

## Awaiting a Reply

A submission receipt confirms acceptance. A visible card can disappear at handoff. Even a report that the human submitted a choice leaves the decision open. Match explicit compatible replies, including partial chat answers. Hold the rest.

**Guidelines:**

- MUST leave an accepted question pending without resending it solely because the reply has yet to arrive. Continue independent work as the host permits and hold work that needs the answer.
- MUST put the outstanding question in the turn output at handoff unless the human's ability to answer it afterward is confirmed. Follow [Presenting a Decision](#presenting-a-decision) so the human can answer there.
- MUST distinguish the receipt, the human's report of seeing or missing the question, and a matched answer when reporting delivery. For causes or reliability follow claim verification where available. Distinguish observation, inference, assumptions and unknowns.

## Recovering an Unanswered Question

Recover when a question was reported missing, closed, cancelled, errored or ended without an answer.

**Recovery Example:**

> Two independent questions ask whether a surface is public or authenticated and how long exports are kept. The human answers “authenticated” and reports that the retention question disappeared. Reask only retention.
>
> “How long should we keep exports? **7 days (Recommended)** matches the current policy. **30 days** extends access. Other?”
>
> After the resend, “30 days” in chat settles retention. The surface stays authenticated. A later delivery of the same choice leaves both decisions settled.

**Guidelines:**

- MUST reconcile replies and recompute applicable questions before resending. Re-present only open questions whose prerequisites are settled, in plain text first and then through an eligible mechanism. Preserve options and their order unless established answers changed the question's applicability or meaning.
- MUST use the turn-output fallback if permitted delivery continues to fail, report the limitation and keep dependent work blocked. A stream closure alone cannot establish whether the run is headless.
- MUST match a later bare reply (an option number, label or free text) to the open decision and its presented choices, even after a resend. Resolve the decision once and retain earlier answers.

## Returning a Question You Cannot Ask

When a child cannot ask, returning evidence with the question lets the parent resume without guessing. Communication limits leave decision ownership unchanged.

**Example:**

> A one-shot child has identified the export's current behavior but cannot ask the human. It returns the export question, its verified findings, and the remaining blocked filtering work to the parent. It does not wait for a live answer or claim it can resume itself.

**Guidelines:**

- MUST return the question and any partial results to the parent when a child cannot ask, identifying what remains unresolved and blocked rather than assuming live communication or resumability.
- MUST have the parent integrate returned findings and present unresolved human decisions to the human, without treating the child's recommendation as an answer.
- MUST keep dependent work blocked when delivery fails, is unavailable, or has an unknown outcome; report the limitation and leave the decision unresolved unless an actual answer is established.
- MUST NOT fabricate an answer, attribute an unmade decision to the human, or treat silence, failed delivery, or inability to communicate as approval.
- MUST NOT put to the human, as an open item, an effect already covered by a valid operation grant as the change-loop capability defines one.
- MUST leave plan-approval revision and stop/resume semantics to the change-loop capability; ordinary question delivery or an answer to a narrower question does not substitute for that gate or grant new external-operation authorization.

## Decisions in One Prompt

Relay matched answers for question design after each round. Drop moot questions, revise narrowed options and add newly exposed choices. Only reopen affected branches. A downstream answer cannot supply a missing prerequisite.

Consider a project’s conditional prompt covering approval, publication, review and watching.

- Approval deferred, publication selected. Hold implementation and publication for approval.
- Approved plan, declined pull request, selected reviewer and watch. Keep approval within local grants. Discard both PR-only answers.
- Approved PR delivery, missing or disallowed reviewer. Keep delivery within scope and clarify review when needed.
- Reviewer selected, watching unanswered. Neither a subscription nor a scheduled check-in follows.

If a delivery cap splits a round, send consecutive prompts without waiting for answers between them. Only then is the round complete.

**Guidelines:**

- MUST ask a dependent question in a later round unless the project has explicitly adopted a conditional prompt for that decision.
- MUST make the dependencies visible in such a prompt and evaluate the upstream answer first. Discard inapplicable answers and retain only explicit, compatible answers on the surviving branch. A missing or conflicting answer leaves its effect and dependent work pending. A downstream answer never supplies its prerequisite.
- MUST carry a round's independent decisions in the same prompt, or in consecutive prompts only where a delivery cap requires it.
