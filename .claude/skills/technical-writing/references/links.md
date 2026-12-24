# Cross-References

## Preserve the reading route

A link to a formula can settle an eligibility question; the same link cannot
tell a caller which result a mode returns. A link can resolve and still lead
to the wrong authority. A relocated section may also have readers arriving via
a published bookmark outside the checkout.

**Guidelines:**

- SHOULD link a precondition to its Specification, a release procedure to the Policy that grants permission, and a summary term to its full Definition when the calculation matters.
- MUST inventory controlled callers, published bookmarks and shipped export entries separately. Search docs, agent instructions, templates, code comments, test messages and scripts. Redirect editable callers to the live owner.
- MUST check whether a fragment also selects a record or table row. Preserve that identifier or update and exercise the selector.
- MUST keep a supported path or fragment usable. If it already serves the reader’s decision, keep the owning passage there and link to it from the subject index. If the owner moves, retain an entry that reaches the new passage. In an OKF bundle, an editable Markdown page kept for a bookmark still has to pass the [whole-root check](./check-root.md). For uncertain external use, consult the published contract or maintainer and preserve the route pending a decision.
- MAY remove obsolete pages, headings and previous-path lists within an explicitly authorized retirement. Record its scope and authority in the change review, update inbound links and verify the affected distributions. A repository search alone cannot establish that an external bookmark is unused.
- MUST repair prose whose meaning depended on its former position, including “the table above”, “see below” and “this guide owns”.

## Portable targets

In OKF a leading slash resolves from the bundle root. A relative path resolves
from the directory of the file containing it, including in source metadata.
Choose the citation while the source is open. Check how the project delivers
the manual.

- **Checkout only.** In `docs/release.md`, link to the README’s release
  approval heading by fixed, durable URL. Open the file and heading in the
  checkout at the runbook's revision.
- **Published by copying the docs directory.** A link to a sibling source
  tree will leave that copy. Link to an accessible file at the verified
  revision or ship a permitted excerpt in the bundle. Give the excerpt's
  source path and revision where available, and link it from the exact claim
  it supports. Where no published source URL is available, a local checkout
  path alone gives the recipient nothing to inspect.
- **Exporter.** Cite a workflow by URL pinned to the verified revision,
  even if the exporter rewrites links. Open the link in the actual
  export and check the file and section.

**Guidelines:**

- SHOULD use file-relative links within a doc set for local Markdown readers. Use the exact filename, percent-encode spaces and keep section fragments.
- MUST keep navigation between indexes, concepts and bundled assets usable offline. Embedded images and local OKF path fields resolve inside the bundle in both distributions.
- MUST NOT cite unfinished work. Outside the set or in a lone document, use fixed, durable URLs. Never use relative or branch-relative links there. Pin historical citations to the revision described.
- MUST use descriptive link text that names the destination. See [doc-links.md](./doc-links.md) when wording it.
- MUST give an exported source outside the bundle a URL pinned to the source revision the manual cites, or include a permitted copy or attributed excerpt inside the bundle. Verify the cited passage from the delivered manual. Preserve immutable evidence and its approved assets byte-for-byte.
