# Body Content Style

Apply this reference when writing the Markdown body of a `SKILL.md` or any reference file under the host project's skill root.

## Section Anatomy

A useful section teaches the topic before it commands behavior. Start with compact Markdown that demonstrates the point, then follow with requirement bullets.

**Example:**

```markdown
### Source URL Safety

External links from untrusted input can become clickable UI, so validation is a protocol allowlist:

1. Parse the value as an absolute URL.
2. Accept only web protocols.
3. Reject everything else before rendering metadata or links.

> Custom protocols are reserved for the project's own internal launch URLs, when it defines any.

**Guidelines:**

- MUST allow only `http:` and `https:` protocols.
- MUST reject `javascript:`, `data:`, custom protocols, and relative URLs.
- SHOULD render external links with `rel="noreferrer"` when they open a new tab.
```

**Guidelines:**

- MUST make every substantive rule section demonstrate its topic before listing requirements, regardless of heading depth.
- SHOULD write each section intro as rationale — why the rule exists — rather than a restatement of its first guideline bullet.
- MUST give each opinionated rule its reason, so later authors can tell when it has outlived its purpose. One reason can open a section whose rules share it.
- MUST put RFC-2119 guideline bullets after the description, under a `**Guidelines:**` label that readers and the validator look for.
- MUST distinguish substantive rule sections from reference routing: substantive sections use description-then-guidelines, while reference routes use the forms in [progressive-disclosure.md](./progressive-disclosure.md#wiring-reference-files-from-the-index).
- MAY use H3, H4, or deeper headings when hierarchy improves readability.
- SHOULD use standard Markdown such as prose, lists, blockquotes, tables, code snippets, or Mermaid diagrams when that explains the topic better than plain prose.
- SHOULD keep the demonstration short enough that the guideline bullets remain easy to scan.
- MUST NOT use examples as a substitute for explicit requirements.
- MUST review the rendered Markdown of every changed skill document — headings, tables, code fences, diagrams, and lists render as intended — since the rendered document, not the source, is what an agent consumes.

## RFC-2119 Keywords

RFC-2119 keywords mark how strongly a rule applies, so agents can tell absolute requirements from preferred defaults and true options.

| Keyword      | Synonym           | Meaning                                                                        |
| ------------ | ----------------- | ------------------------------------------------------------------------------ |
| "MUST"       | "REQUIRED"        | Non-negotiable requirement; no exceptions.                                     |
| "MUST NOT"   |                   | Non-negotiable prohibition; no exceptions.                                     |
| "SHOULD"     | "RECOMMENDED"     | Strongly preferred; deviation is allowed only after weighing the implications. |
| "SHOULD NOT" | "NOT RECOMMENDED" | Strongly discouraged; allowed only after weighing the implications.            |
| "MAY"        | "OPTIONAL"        | Genuinely optional; no preference implied.                                     |

**Guidelines:**

- MUST capitalize the keyword when it carries requirement-level meaning.
- MUST use RFC-2119 keywords for every normative guideline bullet.
- MUST state the RFC-2119 interpretation contract once in every `SKILL.md` whose entry or references carry normative bullets, as the last intro paragraph before the first `##` heading, so an installed skill defines its own vocabulary.
- SHOULD reserve MUST and MUST NOT for non-negotiable rules.
- SHOULD use SHOULD and SHOULD NOT when valid exceptions exist.
- MAY use ordinary prose without RFC-2119 keywords for definitions, examples, and explanatory paragraphs.

## Decision-Language vs Implementation-Language

A design-governance skill should explain choices and trade-offs; a mechanics skill should give concrete command shapes. An order nobody needs goes stale; losing a needed one breaks the task.

**Decision-language Example:**

> SHOULD choose the smaller scope when two skill boundaries overlap.

**Implementation-language Example:**

> MUST run the project's unit-test command after changing validation helpers.

**Guidelines:**

- SHOULD write design skills in decision-language: what to choose, why, and when to choose otherwise.
- SHOULD write mechanics skills in implementation-language: what to do, with which files or commands, and an order only where it matters.
- MUST keep a required order in any skill.
- MUST choose the dominant axis when a rule straddles both decision and implementation concerns.
- MUST cross-reference the neighboring skill instead of duplicating rules that belong elsewhere.

## Add What the Agent Lacks

A skill adds the author's judgment to the model's own. Other reasoning a model can derive adds nothing, and detailed steps go stale as models improve.

**Guidelines:**

- MUST start from what the agent can do and the principles, beliefs and ways of thinking it needs to decide how.
- MUST keep the author's principles, facts and reasoned opinions, even ones a model could guess.
- MUST otherwise focus on project-specific conventions, non-obvious edge cases, and required local tools or APIs.
- MUST keep the tool names, commands, fragile command forms, options, formats, scripts, assets and useful examples the capability needs, distributed validators included.
- MUST replace a walkthrough the model can derive with the principle behind it. Where a reader would expect steps, say why they are omitted.
- MUST NOT otherwise explain what the model can derive, or give general advice that carries no reason or fact.
- SHOULD cut a line a stronger model would not need, unless it holds a principle, fact or reasoned opinion.
- SHOULD recommend deleting a skill that holds no principle, fact or opinion beyond ordinary model behavior.

## Upstream Citation

A section that pins a version or mirrors a vendor's option surface makes a claim that goes stale silently when the vendor ships a release. The URL makes it checkable later. Listing only the options the skill uses saves the reader a second page and leaves less to go stale than a copied table.

**Bad Example:**

> A twelve-row table reproducing every option of a vendor's `init` call, with no link to the page it was copied from.

**Good Example:**

> `init` takes the vendor's full option set (see the linked reference). Two are load-bearing here: `serverZone` must match the organization's residency, since a mismatch sends data to an endpoint the project does not exist in; and raising `flushQueueSize` past its default of 30 widens the loss window when the app closes.

**Guidelines:**

- MUST cite the upstream documentation URL in any section that pins a version or mirrors a vendor's option surface, API signature, or configuration key.
- MUST list only the vendor options the skill uses, with any non-obvious caveat. MUST NOT copy a vendor table whole.
- MUST state the rule in the skill itself rather than delegating it to the link; a citation is evidence for a rule, never a substitute for stating one.
- SHOULD attach the verifying URL to a `Verified against <product> <version>` line, so a reader can tell what was checked rather than inferring it.
- SHOULD link the version-specific page when the rule depends on the version, and the stable page when it does not.

## Gotchas, Defaults, and Calibration

Name a default and explain exceptions only when they matter. Early warnings prevent surprises. Fragile steps need tighter guidance than judgment calls.

**Guidelines:**

- SHOULD include a gotcha near the top of the relevant file when a local fact defies reasonable assumptions.
- MUST name a default when multiple tools or approaches are valid.
- SHOULD mention alternatives only when they help the agent decide whether the default does not apply.
- SHOULD make fragile sequences prescriptive and judgment-heavy choices explanatory.
- SHOULD favor reusable procedures over one-off declarations.

## Precise Verbs

Precise verbs make requirements testable. "Validate every skill's frontmatter with the structure validator" is enforceable; "handle skill discovery" is not.

**Guidelines:**

- MUST use domain-anchored verbs such as `validate`, `route`, `cite`, `split`, `merge`, `link`, or `verify`.
- MUST NOT use vague verbs such as `handle`, `manage`, or `support` without a concrete object and action.
- SHOULD keep each guideline bullet focused on one action.
- MUST NOT use hedging language inside normative bullets.

## Section and Bullet Hygiene

Long sections hide rules. Beyond a small coherent list, split or move detail to references. Plurals group examples. Quotes separate them.

**Single Prose Example:**

> Too broad: Use for code.

**Good Examples:**

> code-review-guidelines owns review reporting and severity.

> quality-assurance owns test and verification evidence.

**Bad Example:**

> review-and-test-and-security-guidelines owns three separate decision contexts.

**Snippet example:** fenced code blocks are appropriate for Markdown, TypeScript, shell commands, Mermaid diagrams, and directory trees.

**Guidelines:**

- SHOULD keep each substantive section within the section-length ceiling defined in [scoping-and-mece.md](./scoping-and-mece.md).
- SHOULD keep bullets to one to three lines.
- SHOULD move long examples into concise fenced snippets instead of embedding them inside a sprawling bullet.
- MUST emphasize example and guideline labels as bold subheading-like paragraphs, such as `**Example:**` and `**Guidelines:**`.
- SHOULD format short prose examples as blockquotes under bold example labels instead of fenced `text` blocks.
- MUST group multiple Good/Bad examples under bold plural headings and blockquote each example.
- MAY split an overgrown section with deeper heading levels when the parent topic remains coherent.
- MUST preserve the description-then-guidelines pattern after splitting a substantive rule section.
- MUST preserve the parent routing-section pattern after splitting `SKILL.md` content into `references/`.
