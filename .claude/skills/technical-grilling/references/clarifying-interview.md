# Clarifying Interview

Start when triage leaves at least one human decision. Let answers reshape the conversation because a fixed questionnaire can miss newly exposed choices.

Use [designing-decisions.md](./designing-decisions.md) for question content, options and grouping by dependency. Interviews can span executions. Follow conversational question delivery and confirmation when available, using eligible host channels. Otherwise still block dependents until actual answers arrive. Children unable to ask return open questions and partial results to the parent. Before acting, obtain human confirmation of scope, each decision and answer, all self-settled items with evidence and explicit non-goals. Reopen affected branches after adjustments and reconfirm. A missed assumption can invalidate the work.

## Walking the Decision Tree

An upstream answer can change another question's meaning, eliminate an option or remove the question entirely. Asking too early can force the human to choose among invalid options.

Ask in rounds. The **frontier** includes every open human decision with all prerequisites settled. A [pending lookup](./uncertainty-triage.md#lookups-still-running) keeps only its dependents out. Ask all questions on the frontier together to keep round trips proportional to depth. In a sequential interview, dependents wait until an answer settles their prerequisites.

> Round one asks _is this surface public or authenticated?_ together with a decision that touches nothing else, such as how long exported data is kept. The anonymous-rate-limit, empty-state, and unauthorized-redirect questions wait: answering **authenticated** deletes the first, turns the second from "what does a stranger see" into "what does a signed-in user with no data see," and exposes the third. Put in round one beside the upstream question, three of those four would be wrong. Round two asks the survivors, reshaped by the answer.

**Guidelines:**

- MUST identify which open decisions are upstream of others — whose answer changes another's options, relevance, or existence — and ask the upstream decision first, holding its dependents for a later round unless the project has adopted a [conditional prompt for that decision](./designing-decisions.md#decisions-in-one-prompt).
- MUST put every open decision whose prerequisites are settled into the current round, rather than walking one branch at a time; withholding a settled decision to finish another branch first costs the human a round trip for nothing.
- MUST recompute the frontier after each round's answers: drop the questions they made moot, revise the options they narrowed, add the ones they exposed, and ask the next round from the result.
- MUST reopen only the affected branch when a later answer contradicts an earlier one, rather than restarting the interview.
- SHOULD state the dependency when asking a downstream question ("since this is authenticated, …"), so the human can recognize an upstream answer they want to revisit.

## Stress-Testing the Work

Even a request that answers every question it names can hide decisions, contradictions and failure modes. Probe all three in every owed interview and add open decisions to the frontier.

> The request settles "cache the list for five minutes" and the human's answers so far say the list is per-user. Pressing surfaces an unraised decision — whether the cache is cleared when the user signs out on a shared device — and a failure mode of the chosen direction: a stale list after a write. Both change what gets built, so both are asked. A probe about what happens on a leap-second would not change the work under any answer, so it is not asked.

Probe only where answers change the work. Stress testing never creates an interview when [triage](./uncertainty-triage.md#whether-an-interview-is-owed) finds no open decisions.

When experience matters to a choice, elicit a concrete episode before offering explanations. Suggesting a cause can invite agreement. Observe uninterrupted when behavior matters, then ask “What did you see after submitting?” Follow their words. “What did ‘duplicate’ mean?” Keep spontaneous reports distinct from prompted answers and causal accounts.

> Two receipts need not imply two orders. Check records yourself. If needed ask “What points to two orders, two notices for one order, or something else?” Invite correction. Record uncertainty separately from decisions.

**Guidelines:**

- MUST stress-test the work in every interview the triage owes, unasked; the posture is the interview's default, not a mode the human invokes.
- MUST enumerate the decisions the work depends on that the request never raised; noticing an unraised decision is not settling it.
- MUST ask the human, as frontier questions, each of those decisions the triage sorts to them, and settle the rest by investigation, listing what you settled per the confirmation above.
- MUST point out a contradiction between a new answer and an earlier one, or between an answer and what investigation found, naming both sides and the evidence, and put it to the human as a question; a factual premise found wrong is instead reported plainly per [accuracy-discipline.md](./accuracy-discipline.md#checking-the-premise), whereas a contradiction that reopens a decision is the human's to resolve.
- MUST probe the failure modes and edge cases of the direction being chosen, asking the ones whose handling turns on the human's judgment and settling the rest by investigation.
- MUST count a probe only when a different answer would change the work; the ban on inventing a decision to look rigorous is stated in [uncertainty-triage.md](./uncertainty-triage.md#whether-an-interview-is-owed).

## Exhaustive by Default

There is no question budget. Finish only with an empty frontier and no decision waiting on another.

Even a one-line change can carry a wrong assumption into review or production. Triage keeps the interview finite by excluding settled decisions and facts. No open decisions means no questions.

**Guidelines:**

- MUST put every decision the request leaves open to the human, stopping only when the tree is walked out.
- MUST NOT end the interview because it has run long, because the human seems impatient, or because the remaining questions feel minor.
- MUST NOT scale the interview down because the work looks small — the count of open decisions sets its depth, never the size of the expected output.
- MUST keep exhaustiveness ranging over decisions only; asking what investigation could answer is a sorting failure, not thoroughness.
