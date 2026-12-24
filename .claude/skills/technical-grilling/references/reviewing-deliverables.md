# Reviewing Deliverables

Apply this reference to investigation, planning, design, and comparable non-code deliverables, including read-only work outside a change loop.

## Scope and Reviewer

Identify a deliverable by requested purpose and substantive handoff. It includes any investigation conclusion, plan, design option set or comparable synthesis a human or later actor will rely on, regardless of filename or file count. One visual option set counts once. Low- and high-fidelity rounds count separately. A working note becomes reviewable when passed on as a conclusion.

Review protects downstream decisions even in read-only work without adding delivery gates. Follow the instruction hierarchy and permitted tool purposes. Absent project guidance use permitted tool contracts and official host documentation for reviewer selection.

**Guidelines:**

- MUST obtain advisory review of a deliverable before delivering it as the requested result or passing it into dependent work, whether the author is the main agent or a subagent and whether or not a change loop applies. A requested draft or option set is a result, not an exemption.
- MUST use a reviewer other than any agent that authored or revised the deliverable, with a fresh review context for every round. Different model names alone do not establish independence.
- SHOULD use a separate subagent as the default where eligible. Applicable host guidance selects the actor and mechanism; an equivalent separate non-author review context is valid only when it meets the same freshness and material-access requirements.
- MUST apply the practice to requested investigation, planning, and design, and to their intermediate deliverables used by a subsequent phase.
- MUST exclude routine status updates, clarification questions, verbatim source retrieval, private scratch work, and purely administrative review coordination or records. A substantive investigation, plan, or design output does not become exempt by being embedded in one of these forms.
- MUST exclude ordinary review reports, their findings and suggested corrections, and responses assessing those findings; do not review the review. A separate investigation, plan, or design deliverable created beyond assessing the existing artifact remains subject to review. Applying corrections to the original artifact retains that artifact's existing budget and current-review requirement.
- MUST use only an available, permitted review route with access to the required material. If none qualifies, report the cause and the unreviewed status; self-review does not satisfy this practice or authorize dependent work.

## Review Input and Findings

A fresh reviewer avoids the author's assumptions only if given the artifact and evidence to judge independently.

**Guidelines:**

- MUST give the reviewer the original task, settled constraints and applicable review criteria, the exact current artifact revision, and access to necessary evidence. Review visual designs at visual fidelity, including relevant states; a prose account is not a substitute.
- MUST NOT supply the author's completion receipt, claimed quality verdict, prior review findings, dispositions, or revision narrative as review input. Keep necessary assumptions, alternatives, and reasoning that are part of the artifact itself.
- MUST ask for evidence-grounded defects and missing requirements, not agreement or a minimum finding count. Each finding identifies its location, consequence, severity, evidence, and suggested correction; zero findings and unchecked material are separate outcomes.
- SHOULD keep the assignment short and neutral, referencing accessible material once and requesting compact actionable output. Do not achieve token savings by omitting requirements or evidence; do not claim savings without measurement.
- MUST review a stable target without a competing writer and verify the returned target identity and required-material coverage before using the verdict.

**Example assignment:**

> Review artifact revision [identity] against the original task [locator] and constraints [locator]. Use evidence [locators]. Identify unsupported claims, omissions, contradictions and defects relevant to intended use. Return findings with location, consequence, severity, evidence, and correction, or state no findings. Name required material you could not inspect. Do not edit or delegate further.

## Improvement and the Round Limit

A fresh assessment request for this revision starts a round, including any author reply and fixes. The initial draft costs none. Recheck the whole revision independently since fixes can introduce defects. The cap ends revision cycles and exposes open concerns at handoff.

**Guidelines:**

- MUST consult the applicable feedback-judgment practice when responding to findings. Review feedback does not authorize scope changes or settle human decisions.
- MUST repeat fresh review after corrections only while rounds remain; stop early when the current revision has a complete review and no unresolved findings under the applicable disposition rules.
- MUST follow the governing change loop’s explicit plan-review limits and human disposition procedure where present. Otherwise enforce a hard limit of three rounds per deliverable without offering or allowing extensions. Renaming, delegation, resumption and revision never reset the count.
- MUST record a consumed round immediately before each invocation requesting a new assessment, including an invocation that fails or returns partial or unknown results. Retrieving the same pending result is not a new assessment; a retry requesting another assessment consumes another round, regardless of a host's separate execution-retry budget.
- MUST retain the artifact identity, rounds consumed, findings and response evidence, latest reviewed revision, and limitations in the work's existing permitted record. If the remaining budget cannot be reconstructed from verified evidence, stop with a non-complete handoff rather than assume unused rounds. Do not create a mandatory new registry or storage service.
- MUST distinguish a correction from fresh reviewer confirmation.
- MUST disclose the latest artifact, coverage, concerns and unreviewed corrections when required review is unavailable or the limit arrives without convergence. Keep the handoff non-complete and hold dependent work unless the governing loop permits reliance after an explicit human decision. Never label that decision clean review.

## Relationship to Other Practices

Another agent's assessment adds scrutiny, not decision authority. Keep subject judgment, factual verification, and approval with their existing owners.

**Guidelines:**

- MUST keep review advisory. The agent responsible for the requested outcome retains synthesis and integration responsibility; receiving an artifact alone transfers neither. Review does not replace factual verification, human approval, operation authorization, or post-push review (review of the opened pull request by someone other than the author).
- MUST use applicable subject practices to judge evidence and design quality, and applicable finding-disposition rules to settle findings. When none exists, unsupported or non-blocking suggestions may be rejected with evidence; unresolved substantive concerns and human choices stay visible.
