# Migrating Documentation

## Design the target

A root labeled “Specifications” and “Guides” asks a newcomer to predict
which kind of document contains the answer. A reader who asks when a job
becomes terminal can choose “Scheduling.” An operator deciding whether to
roll back can choose “Operating a release.” Try both routes in the
[worked Scheduler migration](../assets/scheduler-migration.md).

**Guidelines:**

- SHOULD sketch the smallest tree that answers the observed questions. Name each subject in the project's language and say which decisions it owns. Choose [page types and local indexes](./page-types.md#choose-the-subject) once the owners are clear.
- SHOULD compare a minimal repair, such as a direct heading link, with a different grouping when ownership is ambiguous. Try a root lookup, [placing a new claim from a contributor entry point](./operations.md#contributor-routes) and the affected caller routes. Weigh the cost of maintaining old entries.
- MUST account for each affected decision in working notes or the existing change record. Before retiring a page, follow each still-supported decision it alone answers to its owner in the edited tree, including rare exceptions and undo paths. Record the authority for any decision retired with the page.
- MUST investigate missing answers in implementation, tests, configuration or an adopted decision. Write the rule and the case that distinguishes it from a plausible alternative at their owner. Where sources conflict or evidence runs out, tell the reader there what the source establishes, what remains unknown and which decision depends on it. A local observation may cover only one stage of a longer process.

## Migrate one reading route

After choosing the subject boundaries, make the first edit for one real
question. The [cancellation example](../assets/scheduler-migration.md#complete-the-cancellation-answer)
shows the README change, the answering passage and the excerpt that ships
with it. Work on related questions together when they share an owner.

1. **Write the owning passage while its sources are open.** Include the
   condition that changes the answer. If one component produces a result
   and another displays it, inspect both ends or a test covering the whole
   path. Link the [evidence the recipient can inspect](./links.md#portable-targets)
   in that edit. When only an earlier event is observed, say which later
   outcome is unknown and what evidence would settle it.
2. **Find the entries for the decision you just edited.** Use the reader's
   question and action to [find the affected claims](./upkeep.md#find-the-affected-claim).
   When a specification and a runbook both suggest the action, read each
   from the state its reader is in. Could a reader repeat an operation
   that has already succeeded? Correct the advice at each affected entry.
   Point each editable
   entry at the passage that answers its own question. Preserve a supported
   bookmark for the readers who still use it. A question from a handoff
   may need its first link from the subject index.
3. **Try the result from the original entry.** Read its first landing and
   follow the citation in each supported distribution. For a procedure, walk the
   branches using inputs the named operator can obtain from the stated
   screen, command or record. When an input is missing, give its supported
   source or tell the operator where to stop. As you finish the subject,
   update the original question in your working notes with the old and new
   landings, the answer or exception you found, and where you verified it.
   If a route is still open, record what the reader lacks and what would
   resolve it. These observations form the handoff as work progresses.

A metric's formula, its result-buffer contract and its presentation can change
independently. A sampled stage can compute values for several participants
while returning a score for only one. A caller needs the result Specification
to know whose score is available. By contrast, a configuration name, its
requiredness and its failure behavior together tell the operator what to set.
A testing convention and the counterexample that motivated it also belong
together.

**Guidelines:**

- MUST trace the slice's claims to their owners, callers, paths and fragments, exported assets, metadata and supporting evidence before editing.
- SHOULD split claims when they serve different decisions and can change independently. Keep facts that a reader must apply together on one page; page length and heading count alone do not justify a split.
- MUST carry the claim's limits and rationale into its typed owner. Carry the supporting source or permitted, attributed excerpt with the claim when it moves.
- MUST preserve established type names and metadata. Correct generated material at its producer. Replace editable duplicates with the local decision and a direct link to the owner. Retire obsolete material within the agreed scope.
- MUST compare the published paths and fragments from before the edit with the [supported entries](./links.md#preserve-the-reading-route) in the new bundle. Include old heading fragments on pages whose paths survive. Exercise each affected supported entry or identify the explicit retirement that covers it. Update indexes, glossary entries and [editable callers](./route.md#verify-a-readers-route) for their own readers.
- MUST keep the action, authority, cost and stop or recovery condition together. Walk every branch a reader could take, including fallbacks after the numbered steps. Starting from the observed state, name the effect of each action. Remove alternatives that would create an unintended second effect during recovery. If the same action is valid for a deliberate new change, keep that decision under its own entry condition.

## Close the requested scope

In a flat library, a retry page can already answer both “When is the next
attempt?” and “What happens after the last one?” Opening that page from the
root and exercising exhaustion can justify keeping the layout. A local index
with only that destination would give the reader another step.

**Guidelines:**

- MUST reconcile the edited tree and working questions with the initial inventory. Use the observations made while editing to identify covered subjects, unresolved questions, remaining owners and cross-package callers. Exercise any remaining in-scope routes or name them as pending. Limit the completion claim to routes actually exercised.
- MUST fix each required finding from the checks for the declared distribution ([pre-OKF](./check-focused.md), [OKF root](./check-root.md) or [export](./check-export.md)) and rerun affected checks on the delivered tree. This includes retained compatibility pages. If a required check still fails or cannot run, report that scope as incomplete, with the finding or blocker.
- MUST report editorial results separately. Replay representative questions from the root and callers. For a repaired defect, show the original failure, the edited owner and the route to the complete answer. For a retained layout, identify a working owner, its boundary case and the detour an extra split or directory would introduce.
