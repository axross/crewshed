# Exceptions for Plans

Even to change only the wording, first read [plan-wording.md](./plan-wording.md) and the reference of the section the text belongs to, such as [criterion.md](./criterion.md) for an acceptance criterion or [requirement.md](./requirement.md) for a requirement. A section without a reference, such as a rollout, needs none.

Then read the writing references for the request. To write or review a whole design doc or RFC, take the files that the entry lists for it instead.

**Only rewording, or only named aspects to change or check, in any section:** the references for those and no others. That is [sentences.md](./sentences.md) for wording, [lists.md](./lists.md) for a list or table, [visuals.md](./visuals.md) for a diagram, [terms.md](./terms.md), [tone.md](./tone.md), or the one for another aspect. A caption or a sentence that comes with it is not new prose.

**Anything else:** every case that matches. The cases add up, also with the references for wording or an aspect that the request names.

- **New prose in a design doc or RFC, even two sentences:** [passages.md](./passages.md), [sentences.md](./sentences.md), [terms.md](./terms.md), [tone.md](./tone.md) and [vocabulary.md](./vocabulary.md). Add [lists.md](./lists.md), [code.md](./code.md), [doc-links.md](./doc-links.md) or [visuals.md](./visuals.md) for what the text holds, and [headings.md](./headings.md) and [structure.md](./structure.md) for a new section.
- **Reviewing a section that has its own reference, or any section of a plan:** none.
- **Reviewing another section of a design doc or RFC, such as a rollout:** the references for new prose.

Read this when a writing rule applies to a plan, a design doc or an RFC. The plan rules win over every writing rule that conflicts with them, except for the opening, the order and the lead of the Summary of a design doc or RFC. The known conflicts follow, and this general rule settles any other. Each item gives the rule for a plan, then the rule that other documents keep and that gives way to it.

- **A section is only a list or a table.** The template's sections need no introductory sentence, and its long lists need no extra headings. Gives way: Every list and table is introduced.
- **Opening.** In a plan from the template, Summary, then Goals and Non-goals, take the place of a scope and prerequisites statement. A design doc or RFC keeps that statement and leads with its decision and main trade-off, in its Summary. Gives way: The document opens with scope and prerequisites, and a proposal with its decision.
- **Motivation.** Background states the problem before any solution and argues for none. In a design doc or RFC this holds inside Background, not for what stands before it. Gives way: The context section argues for the proposed change.
- **Mixed document types.** In a plan from the template, the fixed headings need no type labels, and its order leaves no room for a contents list or an appendix. Gives way: Each section of a mixed document is labeled.
- **Steps in the verification strategy.** A step may open with its platform, place or subject. Gives way: A step opens with an imperative verb.
- **Command steps.** A step may point to the project's guide for its command, and may group one check's actions. Gives way: A step is one action, and its command can be copied.
- **Snippets.** A snippet stays illustrative, such as the shape of a key or a signature, and need not run. Gives way: Every code example runs.
- **Goals and Non-goals.** One flat list holds both, each kind with its own opening verb, or the two-column table that the plan rules permit, however short. Gives way: List items share one form or the list is split, and a short two-column table becomes a list.
- **Mixed plan lists.** A list such as Open questions may hold unknowns and risks together. Gives way: List items share one form, or the list is split.
- **Summary.** It refers to no later section. Gives way: A forward reference is preferred to a backward one.
- **Background.** Causes may stand as bullets. Gives way: A connected argument stays prose.
- **Proposals in an RFC.** Requirements state what should be. The RFC may still present its decision as a candidate. Gives way: Proposed elements are framed as candidates.
- **Links.** A plan may link the prior discussion it rests on, even an issue that is still open, and the living design. It should still carry a description or image of that design. Gives way: Unfinished work is not cited, and links stay durable.
- **Accessibility.** A plan states accessibility intent as testable criteria. The design of an accessible interface still belongs to UI guidance. Gives way: UI accessibility belongs to UI guidance.
- **Who the text is for.** The beneficiary decides what a plan describes. A plan from the template need not name its reader. A design doc or RFC still names one. Gives way: The writer names the primary reader first.

## Design docs and RFCs

The writing rules govern the opening, the order and what the Summary leads with, so the decision and its rationale come first. This is the one place where they win over the plan rules. Apart from that, the plan rules govern the content of every section they cover, the framing ones included: Summary, Background, Assumptions, Goals and Non-goals, requirements, UI and system design, alternatives, measurable limits, acceptance criteria, verification and Open questions. The wording rules for plans apply to every section. Any other section, such as a rollout or a list of drawbacks, otherwise follows the rules for other documents. An item that speaks of a plan from the template does not reach a design doc, which also may have an appendix.
