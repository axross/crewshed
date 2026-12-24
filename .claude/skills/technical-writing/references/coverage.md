# The Requirements Section

Apply this reference when drafting or reviewing the **Functional requirements** section of a spec — the comprehensive, user-perspective requirement list that follows Goals and Non-goals. Sourced from RFC and product-spec practice: the [Rust RFC template](https://github.com/rust-lang/rfcs/blob/master/0000-template.md) (guide-level before reference-level explanation) and [SVPG's "Revisiting the Product Spec"](https://www.svpg.com/revisiting-the-product-spec/).

## Guide-Level Before Reference-Level

Teach the experience before specifying its limits. The Rust RFC template puts guide-level explanation before formal reference detail because a reader who understands the normal case can see what a tie-break or boundary rule changes.

**Guidelines:**

- SHOULD order the list guide-level first — the behaviors a user would describe — followed by reference-level precision (exact thresholds, orderings, tie-breaks, boundary rules).

## Coverage: Primary Flow and the States Around It

Walk the experience through absence, failure and boundary cases. SVPG calls for accuracy across the whole experience. A missing fallback also leaves a gap in the acceptance criteria that trace back here. When writing those criteria, see [criterion.md](./criterion.md).

**Guidelines:**

- MUST cover the primary flow and the relevant empty, error, and edge states the work introduces or alters.
- SHOULD name the fallback behavior explicitly whenever a data-dependent feature can be data-less (e.g., a search with no matches shows an empty result list).
- SHOULD state exclusions that matter to correctness (e.g., “search results exclude drafts”) as their own requirements rather than leaving them implied.
