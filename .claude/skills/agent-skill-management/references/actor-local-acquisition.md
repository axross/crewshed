# Actor-local skill acquisition

Use this reference to establish which applicable skill material a controlled
internal actor has in its current context. It covers the loop driver,
implementers, investigators and internal reviewers, not affirmative consumption
attestations from reviewers in post-push review (review of the opened pull request by someone other than the author). Selection follows the active
task's development or review practices and applicable project policy;
installation and native host selection remain separate observations under
[active-loading.md](./active-loading.md).

## Required material in the actual actor

A fresh worker cannot rely on a parent's load. Its responsibilities can
extend beyond the initial assignment, so identify applicable material
as work changes. Complete acquisition covers the full applicable body
and applicable references without recursively following every citation.

**Guidelines:**

- MUST identify material for the actual actor before dependent work. Consult applicable project policy and task selection practices where present, including internal review requirements. Without a selection owner, use applicable instructions and discovery evidence and report unresolved applicability. Never invent a policy.
- MUST treat assigned material as a starting set. Reassess before dependent judgment or editing when responsibilities or required material change.
- MUST acquire each full applicable body and applicable reference in that actor's current context through a permitted route, or reuse fully retained current text under [Retention and recovery](#retention-and-recovery).
- MUST NOT infer acquisition from another actor's or session's load, even a parent or previous worker using the same assignment identifier.

## Acquisition route and correspondence

These routes answer different questions, even when their text matches:

| Route              | What its evidence can establish                                                               | What it does not establish                                                                    |
| ------------------ | --------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------- |
| Native loading     | Host-selected source and supplied content, to the extent the current host result exposes them | Full delivery, applicable references or another actor's context merely from a successful load |
| Direct acquisition | The complete text received from an identified source and content revision                     | Which same-name source the host selected for native loading                                   |
| Retained text      | Complete applicable text still available in this actor's current context                      | Current retention merely from a historical load, transcript or summary                        |

For example, a callback contains a whole body before the host prepares its final
model input. That observation can cover the callback stage while final delivery
remains unknown. A direct read can supply the required text while native source
selection remains unknown. Neither observation should absorb the other.

**Guidelines:**

- MUST correlate actor and current context with assignment and material revision. Use available evidence without prescribing identifiers or a ledger. Leave unresolved correspondence unknown.
- MUST distinguish required and observed material. Identify intended and observed sources and content, route, result locator and justified coverage. Handoff prose or host metadata can suffice.
- MUST identify the observation stage and its visibility limits; a raw callback or intermediate payload does not establish complete final delivery.
- MUST NOT use a disk hash, successful tool exit, actor acknowledgment or matching skill name alone as proof of complete acquisition in the current context.
- MUST keep direct acquisition and retention distinct from verified native loading; neither repairs missing host-selection evidence by implication.
- MUST limit correlation evidence to assignment needs. Never require publishing raw commands, complete transcripts, credentials or signed URLs.

## Coverage, not an execution result

Report coverage for the required material at the observed stage using the
following distinctions:

| Coverage    | Meaning                                                                                                                               |
| ----------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| Full        | Complete required text at the intended source/content revision is available to the identified actor in the identified current context |
| Partial     | Known truncation, gaps or missing required bodies/references leave the set incomplete                                                 |
| Unknown     | Evidence cannot establish delivery, completeness, source/content agreement or actor/context correspondence                            |
| Mismatch    | Observed source or content differs from the intended material revision                                                                |
| Unavailable | A required acquisition capability or material is inaccessible or prohibited                                                           |

Coverage concerns material, not whether execution succeeded, output conforms,
a finding is resolved or delivery is ready. A known mismatch can coexist with
an unknown observation at a later stage; report those scopes separately rather
than forcing them into one verdict.

**Guidelines:**

- MUST justify each coverage claim from the observed text and correspondence, naming missing ranges, references, mismatches or visibility limits as applicable.
- MUST NOT call required-material acquisition full when text is truncated, stale, mixed across revisions or unavailable, or when final delivery or current retention is unobservable.
- MUST keep coverage separate from the execution-result vocabulary of any applicable handoff or change-loop practices. Apply their existing missing-required-material rule; a coverage record does not make a non-complete result successful.

## Retention and recovery

A transcript or compaction summary locates a previous read but cannot
replace lost context. Recover the gap at the applicable revision.
Rereading complete current text just to collect another receipt adds
cost without improving coverage.

**Example:**

> A body at revision A arrived through line 80. Recover the missing continuous
> ranges from A and check that the assembled body has no gaps. If the applicable
> source is now revision B, reacquire B instead; A's opening plus B's ending is
> not a complete body at either revision.

**Guidelines:**

- MUST reuse complete retained text when that exact applicable revision remains available in the actor's current context; do not reread it solely to produce another receipt.
- MUST reassess retention after compaction, context replacement, resumption or a source revision change. Reacquire required text that is no longer fully available; a summary does not replace a full body or required reference.
- MUST recover missing continuous ranges from one verified content revision through a permitted channel, checking revision consistency and gaps across the recovered set before dependent work.
- MUST NOT silently assemble different revisions into one complete body. When the applicable revision changes, reacquire the new revision rather than complete the old text with new ranges.
- MUST report inaccessible required material or unresolved recovery under the existing execution or handoff contract rather than claiming acquisition or execution success.

## Acquisition and output assessment

Acquisition establishes access to text. Permission to mutate and
output conformity each require separate evidence. Unknown acquisition
alone proves no violation. Use the active task's assessment owner.
Contributors verify the integrated output and generate evidence.
Internal reviewers judge the change. Quality assurance judges whether
the evidence is adequate.

**Guidelines:**

- MUST consult development output-verification practices, where present, when performing contributor verification of an integrated output against applicable rules and currently valid exceptions. If that owner is absent, name the unperformed assessment rather than infer conformity from acquisition.
- MUST consult code-review practices, where present, when a controlled internal reviewer assesses whether a change follows applicable rules and currently valid exceptions. Contributor verification does not replace that assessment. If that owner is absent, name the unperformed assessment rather than infer conformity from acquisition.
- MUST consult verification-evidence assessment practices, where present, when judging evidence sufficiency, including whether a check can distinguish correct from incorrect output. If that owner is absent, name the assessment limit rather than inventing a QA gate.
- MUST NOT turn internal acquisition correspondence or coverage into a demand for affirmative load or per-check attestations when completing post-push review (review of the opened pull request by someone other than the author); the applicable review-completion contract remains its owner.

## Skill-Acquisition Safeguards

A safeguard observes or refuses a controlled internal actor's mutation
based on acquisition. Limit it to the actors named above. This skill
owns qualification and prior authorization because a misplaced refusal
can block recovery itself. Project policy and host operations own
activation and mechanics.

**Example:**

> A project proposes a refusal that blocks an implementer's edits until its
> acquisition record is current. The human authorizes the safeguard before the
> contained trial. The trial runs in a session against a disposable target,
> shows that refusal lifts after full acquisition and that reads for recovery
> still work, and sets an expiry. Activating it in any wider scope needs its own
> verified trial and the human's separate authorization; until then, the
> refusal stays inactive everywhere else.

**Guidelines:**

- MUST NOT activate a safeguard without the human's separate authorization for it.
- MUST preserve the actor's normal permissions and recovery reads.
- MUST qualify observation and refusal in independently contained trials using disposable targets, and keep every unverified scope inactive.
- MUST NOT let observation interfere with valid work.
- MUST base refusal on actor-local evidence current through the mutation, reject incomplete acquisition, and permit valid work once acquisition is full.
- MUST bound refusal to the verified scope and duration, with independent expiry or rollback after an interruption.
