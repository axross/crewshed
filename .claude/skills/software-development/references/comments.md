# Comments

Let code explain itself first. Use doc-comments for API contracts and explanatory comments for individual steps. Apply the same voice and admissibility test to both before choosing form or length. A project mandate can require a comment. Otherwise neither doc coverage nor deletion protection overrides admissibility. These rules cover source comments only. Project policy governs commit messages, and prose documentation has its own conventions.

## Comment Scope

Ask who uses the text. Dedicated syntax such as `//`, `#` and `/* */` usually carries explanations. In a format without comment syntax, JSON Schema's `$comment` does the same job when no program uses it as data. A tool can render or consume `description`, so treating that field as commentary could change output.

**Guidelines:**

- MUST treat text as a comment when its only purpose is to explain the artifact it sits beside and no program reads it as data, whatever syntax carries it.
- MUST treat a field or keyword a format provides for commentary — one no validator, renderer, or consumer reads — as a comment held to every rule in this section, where the carrying format offers no dedicated comment syntax.
- MUST NOT treat a field a program renders, validates against, or hands to a consumer as a comment, however prose-like its content reads; the rules in this section do not reach it.

## Comment Voice

A single large edit can leave surrounding files with conflicting styles. A stated convention gives every contributor the same answer even where lint cannot detect drift.

Lowercase prose helps readers distinguish ordinary words from identifiers. Capitalizing for emphasis blurs that distinction and loses force with repetition.

**Guidelines:**

- MUST write comment prose in lowercase, first word of a sentence included, unless the word keeps its own casing under the rule below.
- MUST NOT use all-caps for emphasis. Rewrite the sentence so its structure carries the emphasis, or drop the emphasis.
- MUST keep the real casing of anything whose casing is part of its identity — proper nouns, code identifiers, file and directory paths, environment variable names, format and protocol names, and acronyms. Lowercasing `GITHUB_TOKEN` or `sha256` names something else.
- MUST keep a linter suppression directive in the tool's required casing; only the trailing human-readable reason follows the comment voice.
- MUST follow the project's own comment convention instead of this default where the project documents one. A project documents a convention by stating it — in its contributor documentation or its agent instructions — not by having source files that exhibit it.

## Admissibility

A name, a type or a change in structure can keep a fact with the code it describes. Try the available remedies in the project's maintainability order, otherwise names and types before structure. A comment can carry a fact left behind by an unavailable remedy.

Read the implementation and follow named project definitions, types, callees, call sites and tests. Public and private code count equally. Delete a duplicate fact because rewording leaves two copies that can drift.

Contracts can vary behind interfaces, overrides, injected dependencies and callbacks. Following a call into `fs` or a network client cannot reveal a fact originating outside the project. Those missing facts can earn a comment.

Version control preserves authorship and change history more accurately than file headers. Files, functions and blank lines already mark the boundaries that banners repeat.

Naming the unit eliminates the need to explain it.

**Bad Example:**

```ts
// the timeout, in milliseconds
const timeout = 500;
```

**Good Example:**

```ts
const timeoutMs = 500;
```

**Guidelines:**

- MUST try the name, the types, and the structure before writing any comment, in the order the project's maintainability practices set, or name and types, then structure where no such practice sets one, and write a comment only for what remains once every remedy available within the change has been used; a remedy that would break a published interface, exceed the change's scope, or need a type the language cannot express is unavailable.
- MUST NOT write a comment that states anything a reader recovers by reading the implementation, or by following it to a definition, type, callee, call site, or test in the project's own code that it names, whether the declaration is public or private.
- MUST treat as unrecoverable, and so admissible, a fact a reader cannot recover that way: one that varies by implementation behind an interface, an override, an injected dependency, or a callback; one that originates in a dependency, the platform, or an external system; or a rationale, constraint, or external fact that no named project definition states.
- MUST delete a comment the change adds or alters that fails the test above rather than reword it, except a comment a project rule or lint mandates; a restated fact is inadmissible at any length or phrasing, and a pre-existing comment the change leaves untouched is not a finding.
- MUST NOT add an author line or a change-history block to a file header.
- MUST NOT add a banner or section-divider comment.

## Comment Subject

Distinguish the reason the code has its current shape from the record of producing it. A reader needs the former at the code. Send deliberations, discarded alternatives, investigations, verification logs, approvals and comparisons to the destinations in Outside the Code. Present tense alone cannot turn history into a constraint.

"per-keystroke writes measure 40ms on low-end android, so writes are batched" states a measurement that characterizes the code's current behavior, and stays. "we benchmarked it and found 40ms", "confirmed on device", "approved by the maintainer", and "a bug report found this" each name a completed act — measuring, confirming, approving, discovering — rather than the code's behavior, and fail this test regardless of tense.

A work verb demoted into a noun phrase can keep the grammatical subject on the code while the content stays a work record — "the retry count is 3, a maintainer-approved value tuned after benchmarking" reads as a present fact but still reports an approval and a benchmarking session. Closing that path takes a deliberate rewrite of what the sentence says, not a mechanical check, so it stays a known residual rather than a case this test closes by itself.

This test does not always decide as cleanly as the pair above: whether "this workaround is needed until upstream bug #1234 is fixed" names a present upstream state or a past discovery can depend on what the reader already knows, though the tracker-reference ban below already catches the sharper form of the same sentence and narrows how often this test alone has to carry that call.

**Guidelines:**

- MUST write a comment about what the code does and why it is shaped that way now — a design constraint as a present fact about the code's shape, including a measurement that characterizes its current behavior. That is a comment's subject, not a license to restate what a reader recovers, which Admissibility above still deletes.
- MUST NOT write a comment about the work that produced the code — investigating, deciding, discarding an alternative, reviewing, verifying, approving, or comparing against a prior implementation — whatever tense or grammatical form carries it.
- MUST apply this test to a doc-comment exactly as to an explanatory comment; the exemption from the line-comment form and length budget that Doc-Comments below gives a doc-comment exempts it from neither this test nor from reading as a present contract rather than a narrative.
- MUST apply this test to a comment the file-local-rationale carve-out in Outside the Code below would otherwise leave in place over budget; that carve-out is for a "why" the code cannot recover any other way, not for a work record that already has one of that section's destinations.
- MUST treat this test as a diagnostic aid to Outside the Code's destination check below, not a rule that bypasses it: check a comment that fails this test against the three destinations there before concluding none of them accepts it, exactly as a comment over budget is checked, and leave in place any comment the file-local-rationale carve-out already admits.
- MUST read the ban on an author line or change-history block above (Admissibility) as this test's own most literal case, not a second, independent rule.

## Doc-Comments

Document the part of an API contract a reader still cannot recover after the remedies above, including purpose, invariants and side effects. A leading `//` block can document a module in a language without dedicated module docs. Like `/** */`, `///` or a docstring, it follows the project's doc-comment standard for form and length.

Each row asks what remains after remedies and what a reader cannot recover.

| Case                                                                                                                    | Doc-comment on the declaration | Explanatory comment on a step         | Throws tag             |
| ----------------------------------------------------------------------------------------------------------------------- | ------------------------------ | ------------------------------------- | ---------------------- |
| Transparent public type, such as `export interface Credentials { username: string; password: string }`, and its members | None                           | None                                  | n/a                    |
| `retryDelayMs` with its cap extracted as a named constant; range throw in the body                                      | None                           | None                                  | None                   |
| The same, where the cap's value comes from an upstream rate limit                                                       | None                           | On the constant: the upstream reason  | None                   |
| Published `retryDelay(): number` returning milliseconds, where a rename would break callers                             | The unit of measure only       | None                                  | None                   |
| Private converter mapping fields across 10+ lines                                                                       | None                           | None                                  | None                   |
| Private converter whose rounding must match an external ledger                                                          | None                           | On the rounding step: that constraint | None                   |
| Component lifecycle method or effect callback whose ordering depends on an external system, throw stated in the body    | The ordering dependency        | None                                  | None                   |
| Fake that deliberately throws, private in a test file or exported from a test-helpers module                            | None                           | None                                  | None                   |
| Public function awaiting an injected repository whose implementations reject on a conflict the code does not enumerate  | None                           | None                                  | The conflict rejection |
| Override that adds nothing to the inherited contract                                                                    | None                           | None                                  | None                   |
| Exported function in a project whose lint requires a doc-comment on every export, otherwise transparent                 | Minimal form the lint accepts  | None                                  | None                   |

A doc-comment or tag cell that names a comment is owed, and its absence is a finding; an explanatory-comment cell that names one is admissible, never owed. A throws tag is judged in its own column even though it is written inside a doc block.

The block below writes out the upstream-limit cap, the published `retryDelay`, which keeps its name and its `number` return type for existing callers, and the injected-repository rows:

```ts
// the upstream rate limit window is 30 seconds, so waiting longer gains nothing
const MAX_DELAY_MS = 30_000;

export function retryDelayMs(attempt: number): number {
  if (attempt < 0) throw new RangeError("attempt must not be negative");
  return Math.min(BASE_DELAY_MS * 2 ** attempt, MAX_DELAY_MS);
}

/** in milliseconds. */
export function retryDelay(): number {
  return state.delay;
}

/** @throws when another writer has saved the order since it was read. */
export async function saveOrder(
  order: Order,
  repository: OrderRepository,
): Promise<void> {
  await repository.save(order);
}
```

A body or named project callee can reveal a throw. A throwing fake or stub and a test assertion helper exist to fail. None owes a throws tag in those cases. Its absence is no finding and its presence needs a project mandate.

**Guidelines:**

- MUST give a declaration a doc-comment, in the project's doc-comment standard, for the part of its contract that is not recoverable under Admissibility once its remedies are used, and for nothing else; an override owes one for a change to the inherited contract that the base declaration does not state, because a caller holding the base type cannot recover which override runs; the doc-comment states that change as that caller meets it, never the override's mechanism. No declaration owes one unconditionally, for being exported or public, or for its length. A reason tied to one line or step is an explanatory comment on that line, under the rules below, not a doc-comment.
- MUST treat a module- or file-level comment as a doc-comment regardless of the syntax carrying it, owed by the rule above like any other, so neither the line-comment-form rule nor the length budget in Explanatory Comments below reaches it.
- MUST document, with the standard's throws tag (e.g., `@throws`), each condition under which a function throws or rejects that is not recoverable under Admissibility, where the language uses unchecked exceptions, except a test's failing assertions and the rejections of promises it awaits or returns, which Tests Identified by a Title or a Name below settles. Where an error reaches the caller as a value in the signature instead — a `Result` type, a `(value, error)` return pair, a typed union in the return type — the signature already states the condition, and no comment is owed on top of it.
- MUST NOT restate, in a documentation tag, a type the language's own type system already carries, in a statically typed language — a `@param {string} name` beside a parameter the signature already types as `string` repeats a fact the compiler already checks. This does not reach a language with no static type system to restate, such as plain JavaScript's existing `@param` usage.
- SHOULD add parameter/return documentation only for a fact the name, type, and body do not already make obvious, as an application of the first rule above; do NOT add restating noise.
- MUST let a project rule or lint that requires a doc-comment or a specific tag govern its presence over this reference, writing the mandated comment in the minimal form the rule accepts and in the doc-comment standard's format; such a comment is exempt from the deletion duty in Admissibility. Tags a tool reads as data, such as `@deprecated`, stay under Comment Scope.

## Tests Identified by a Title or a Name

Runners print the test identifier on failure. Put the summary there so it reaches the person diagnosing the failure. Registration titles include `it`, `test`, `describe` and Go `t.Run`. Function names include Go `TestXxx`, Rust `#[test]`, `unittest` methods and pytest functions. Choose by identifier regardless of runner. A collection that only registers children draws its summary from its own title and theirs. A class and its test methods work the same way. Table titles need distinguishing row values. An end-to-end section label works together with step titles, so this rule leaves the label alone.

The runner reports assertions and awaited or returned promise rejections as test failures. An awaited `readFile` rejection owes no tag. An incidental synchronous `JSON.parse` failure falls under the general throws rule. Hooks, fixtures, helpers, nested fakes and observers keep their separate contracts. A fact stated by neither the test identifier nor the body, such as an external calendar constraint, remains admissible and optional. Project mandates still govern.

| Case                                                                                                                         | Summary comment               | Throws tag                       |
| ---------------------------------------------------------------------------------------------------------------------------- | ----------------------------- | -------------------------------- |
| `it("rejects negative indexes without updating the record", …)` callback, 15 lines, with assertions and an awaited rejection | None                          | None                             |
| `describe("deleteRecordTool()", …)` that only registers children and a `beforeEach`, 40 lines                                | None                          | n/a                              |
| `it.each` table whose title interpolates the row values                                                                      | None                          | None                             |
| `it.each` table whose title omits the row values                                                                             | None: the remedy is the title | None                             |
| `it("handles inputs", …)`, a title that is not a behavior statement                                                          | None: the remedy is the title | None                             |
| `describe("tests", …)`, a collection title that names no subject or condition                                                | None: the remedy is the title | n/a                              |
| End-to-end `test("Item summary section", …)` whose `test.step` titles state each phase                                       | None                          | None                             |
| Titled test whose fixture date is fixed by an external settlement calendar that neither the title nor the body states        | That external fact only       | None                             |
| Titled test with an explicit `throw new Error("unreachable")`                                                                | None                          | None: stated in the body         |
| Titled test parsing a fixture with `JSON.parse`, where the parse is not under test                                           | None                          | Owed: the platform parse failure |
| Titled test awaiting `readFile` on a fixture                                                                                 | None                          | None: an awaited rejection       |
| Assertion helper `expectValidRecord(record)` in test code wrapping `expect`                                                  | None                          | None: it exists to fail          |
| Untitled `beforeEach` hook resetting a fake clock, transparent                                                               | None                          | None                             |
| Go `t.Run("returns zero when the cart is empty", …)` subtest reporting with `t.Errorf`                                       | None                          | n/a                              |
| pytest `test_rejects_negative_index` with an `assert`                                                                        | None                          | None                             |
| pytest `test_1`, a name that identifies no case                                                                              | None: the remedy is the name  | None                             |
| `unittest` test class `TestShippingFee` holding scenario methods                                                             | None                          | n/a                              |

**Guidelines:**

- MUST take the summary of a test identified by a title or a function name from that identifier, adding no summary comment and splitting no cohesive scenario to avoid one, and remedy an identifier that falls short in the identifier itself where that remedy is available; consult the project's unit-testing practices, or the project's end-to-end testing practices for an end-to-end test, when judging what a test's title or name must state, and absent such a practice require it to state what the test verifies.
- MUST NOT write a throws tag for a test's failing assertion, an assertion about a thrown or rejected result, or the rejection of a promise it awaits or returns; an explicit `throw` or an incidental synchronous failure such as a parse failure stays under the throws rule above, and a Go `t.Errorf` report or a Rust panic raises no throws question at all.

## Explanatory Comments

Use line comments to keep explanations next to the step they qualify. Readers must be able to see both at a glance. Counting characters prevents rewrapping a long paragraph to evade that limit.

**Guidelines:**

- MUST write an explanatory comment in the language's line-comment form (e.g. `//`, `#`) rather than a block-comment form, where the carrying language offers a choice of comment forms; a commentary field or keyword in a format with no comment syntax of its own — see Comment Scope above — has no such choice to make and this rule does not apply to it.
- MUST keep an explanatory comment within a budget of about 300 characters of comment text — roughly four lines at an 80-column wrap, with a single line well within it. The budget protects a comment a reader can hold at a glance while still seeing the code it sits beside: rewrapping the same paragraph onto fewer, longer lines never brings it inside the budget, only shortening the prose does. A comment that needs more room is carrying material that belongs in Outside the Code below, not in a longer comment, unless that section's carve-out for file-local implementation rationale admits it.
- MUST NOT delete a comment that explains a "why", an edge case, or non-obvious behavior while it passes the Admissibility test above; an edge case or behavior the code beside it already shows is recoverable, and Admissibility's deletion duty applies to that comment where the change adds or alters it.
- MUST let the linter/formatter enforce comment conventions where it can, and fix any comment-style violations it reports.

## TODO Comments

A tracked `TODO` makes follow-up work findable. A loose tracker link gives no such promise. Use explanatory comment form and length, moving excess detail to the issue.

Judge whether the code at the site is unfinished regardless of whether the issue is open or closed. An umbrella issue can stay open long after one step ships. Turning its reference into a `TODO` would falsely tell the next reader that finished code needs work.

Four conventions allow identifiers or URLs because they name something the code cannot express in a prescribed form.

**Guidelines:**

- MUST write a `TODO` comment as `TODO(#123):` — the issue number in parentheses immediately after `TODO`, no space, followed by a colon — unless the project documents its own convention, in which case follow that instead.
- MUST reference, in a `TODO(#123):` comment, an issue already tracked in the project's own issue or ticket tracker that resolves to a follow-up someone can act on.
- MUST write a `TODO` only where the code beside it is itself unfinished; an issue's own open state is not by itself grounds for one, and an issue that is open but whose decisions the code already implements gives no license to mark that site a `TODO`.
- MUST use `TODO` for anything temporary or good-enough-but-not-perfect that a future action can settle, and MUST NOT mark the same case with `FIXME`, `XXX`, `HACK`, or any other marker; `TODO` is the one vocabulary this convention collects.
- MUST NOT reference the project's own issue or ticket tracker anywhere in a comment except inside a `TODO(#123):` comment; a bare issue number or a link to one, left in an explanatory comment or a doc-comment, is not admissible.
- MUST treat each of the following as admissible despite carrying an identifier or a URL:
  - an SPDX license identifier at the top of a source file — `// SPDX-License-Identifier: MIT`
  - a linter suppression directive's required reason — `// eslint-disable-next-line no-explicit-any -- vendor types are wrong here`
  - a documentation standard's own reference-link syntax inside a doc-comment, resolved by that standard rather than left as a bare address — Go's `[Wrap]`-style doc link, or TSDoc's `{@link}` tag
  - a reference to the upstream bug or specification a workaround is written against, naming the tracker and the issue rather than only describing it — `// works around a parser bug in the vendor's library, tracked upstream as issue 4821, until the next release`

## Outside the Code

Relocate useful information before removing a comment. Specifications and glossaries carry product facts and domain vocabulary. Decision records preserve rationale that constrains future work. A commit explains a single diff. None serves a reader who needs the reason for a local implementation choice while reading that file. Keep such a reason intact even over budget if shortening it would lose a necessary step, with or without living documentation. The length limit exists to move information safely.

**Guidelines:**

- MUST move a specification fact or a domain-vocabulary definition evicted from a comment into a specification or glossary entry, and a piece of rationale evicted from a comment into a decision record, where the project ships a living-documentation capability — consult that capability for when a record is owed and how it is written, rather than any summary of that gating here.
- MUST explain a specific change in its commit message, following project policy where present. Keep that reasoning out of comments beside the diff.
- MUST check a comment that exceeds the budget above or fails the Comment Subject test against the three destinations above before leaving it beside the code: a comment any one of them accepts belongs there, not in place.
- MUST leave a comment in place and over the budget when none of the three destinations accepts it because it is file-local implementation rationale, and shortening it into the budget would drop a step the reader needs.
