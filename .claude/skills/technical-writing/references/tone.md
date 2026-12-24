# Tone and Inclusive Language

Apply these rules in two modes. **Author:** set the document's voice and choose inclusive and global-friendly phrasing. **Review:** read for phrasing that will alienate or exclude a reader; raise each as a finding. Voice and maintenance look like soft topics next to grammar rules, but a document that alienates a reader or rots in place fails just as badly as one with broken sentences.

## Voice and Tone

The target voice is conversational but professional — the way a senior engineer explains something at a whiteboard to a colleague, not the way a vendor whitepaper performs authority. The narrator stays out of the way: a technical document is about the system, not the writer.

**Guidelines:**

- SHOULD aim for **conversational but professional** — write the way a senior engineer explains something at a whiteboard to a colleague, not the way a vendor whitepaper performs authority.
- MUST NOT be jokey, sarcastic, or self-deprecating in technical documentation; humor that lands for one reader fails for the next, and dated jokes age the document.
- SHOULD use plain words over inflated ones — `find out` over `ascertain`, `many` over `plethora`, `earlier` over `aforementioned`. A word that carries a precise technical sense is not "inflated"; see the exempt list under [Vocabulary Level](./vocabulary.md#vocabulary-level--cefr-c1-ceiling), when a plainer word would lose precision.
- SHOULD NOT hedge with "obviously", "simply", "just", "of course", or "as everyone knows" — these phrases shame any reader for whom the topic is not obvious.
- SHOULD keep the narrator invisible — a technical document is about the system, not the writer; "I think" and "I prefer" have no place in a team or product document.

## Don't Blame the Reader

Phrasing that anticipates reader error or labels a step "easy" reads as accusatory and alienates anyone who is stuck. The system, not the person, owns the failure mode, and the document should assume an intelligent, time-pressed reader rather than a lazy or inattentive one.

**Guidelines:**

- MUST NOT phrase instructions as if the reader will get them wrong — "If you forget to..." or "Make sure you don't..." reads as accusatory; rewrite as a positive instruction.
- MUST NOT blame the reader for the error in error-handling and troubleshooting prose ("You probably mistyped the command"); blame the situation ("This error appears when the command is mistyped or when..."). The system, not the person, owns the failure mode.
- MUST cut "Easy", "simple", "trivial", "just" applied to a step — if the step is genuinely easy the adjective is unnecessary, and if it is not easy the adjective alienates the reader who is stuck on it.
- SHOULD assume the reader is intelligent and time-pressed, not lazy or inattentive; this assumption shapes every word choice.

## Inclusive and Global Language

Inclusive phrasing avoids gendered and ableist language, and global-friendly phrasing avoids idioms, cultural references, and locale-implicit formats that trip up non-native readers and translators.

**Guidelines:**

- MUST use gender-neutral phrasing — "the developer can configure their pool" or rewritten in second person ("you can configure your pool"); avoid generic "he" or "she".
- MUST avoid ableist language (`crazy`, `insane`, `dumb`, `lame`, `sanity check`) — substitute precise alternatives (`unexpected`, `surprising`, `confidence check`).
- SHOULD avoid English idioms, sports metaphors, and US-cultural references — "out of the park", "ballpark figure", "Hail Mary", "low-hanging fruit" — non-native readers and translators stumble on them.
- MUST use unambiguous date formats (ISO 8601 `YYYY-MM-DD`, or spelled-out months `28 April 2026`); never the ambiguous numeric form `04/28/26`, which reads differently across locales.
- SHOULD include units and timezone explicitly in time and currency references — `200 ms`, `$2.50 USD`, `2026-04-28 14:00 UTC` — locale-implicit forms misroute global readers.
