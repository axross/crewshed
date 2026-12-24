# The index

A scheduling index can list a Definition of retry limits beside the
Specification of what a client sees while waiting. A directory can contain
both. A root index can lead through nested indexes to either page.

**Guidelines:**

- SHOULD list concepts directly at the root while readers can select an answer there. Add a nested index when readers need to choose among a subject's subquestions. OKF permits a directory without an index.
- SHOULD link a subject index from its parent, state its scope and give each locally owned decision a descriptive route there. A caller with a specific question can link straight to the owning section.
- SHOULD keep rules at their typed owner and use indexes for navigation.
- SHOULD use Markdown links for index entries so OKF consumers can traverse them offline. An HTML link that works in a browser does not establish an OKF relationship.
- MUST preserve the existing frontmatter of an OKF root index when refreshing it. A nested index has none. See [page-format.md](./page-format.md#okf-v03-requirements) when adding frontmatter.
- SHOULD add a page only when it owns an answer.
