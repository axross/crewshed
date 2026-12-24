# Body Integrity

Apply this reference when verifying a written issue, pull request or comment, replacing its body, or checking a stored plan's identity.

## Protect the Whole Body

Editing replaces the whole body. Even a plausible sanitized read can corrupt intact text if reused.

1. Tags and HTML comments vanish, including state blocks, `<details>` wrappers and even angle-bracket placeholders in code spans.
2. Decoding makes `&#x27;` indistinguishable from a literal apostrophe.
3. The reader escapes `&`, `<`, `>`, `"` and `'` again.

- MUST get the complete byte-faithful current body before replacement and preserve unrelated content. Neither excerpts nor sanitized reads recover lost text. Never round-trip them. Compose new bodies directly.
- MUST confirm stored content before reporting or repairing corruption. Rendering corroborates visible content only.
- MAY undo step 3 for reading when faithful retrieval is unavailable. From the skill directory run `node scripts/decode-sanitized-read.mjs FILE` (Node built-ins only). Use `-` or pipe stdin without a filename. [The decoder](../scripts/decode-sanitized-read.mjs) writes one decoded layer or `--help`/`-h` to stdout (0), errors for missing terminal input or unreadable files to stderr (2).
- MUST NOT write decoded text back as stored bytes or use it to prove plan identity. Steps 1 and 2 are irreversible.
- SHOULD append a comment to avoid replacing unrelated text when delivery permits either. Follow any required storage location.

## Obtain and Compare Stored Bytes

If the sanctioned channel cannot supply the needed fidelity, qualify another read route under [channel-selection.md](./channel-selection.md). Candidate routes serve different materials:

| Candidate                              | Material it can serve                                   | Limitation                                                  |
| -------------------------------------- | ------------------------------------------------------- | ----------------------------------------------------------- |
| Repository REST endpoints              | Stored bodies, comments, and titles                     | Current authentication and harness restrictions still apply |
| Git                                    | Refs, commits, trees, and blobs, including PR head refs | No issue bodies, comments, or reviews                       |
| Raw-content or archive host            | A committed file or tree at a ref                       | No uncommitted content or issue bodies                      |
| PR diff or patch URL                   | Diff; patch commit messages and authors                 | Not the PR description                                      |
| Rendered issue page's embedded payload | Stored body and comments when present                   | Undocumented shape; last resort                             |

The original evidence for these candidates was unauthenticated public-repository reads, not private access or writes. A route that worked then is only a candidate now. Git and content hosts can be addressed by a content revision; body endpoints need the comparison discipline below.

An extractor often adds a newline and shell command substitution strips trailing newlines. Comparing either stdout with a stored field can report a false mismatch or hide one. HTML-entity decoding for plan identity, where the governing plan rules require it, happens after the stored-field comparison.

- MUST establish the route's current access and fidelity before relying on it; a past success or failure does not settle this session's case.
- MUST retain the exact submitted text. After the write, independently fetch the current body field for the resolved issue, pull request or individual comment. Identify the repository and object by ID or URL, including the comment's own ID or URL when applicable.
- MUST compare the full structured field with the submitted text byte for byte, preserving trailing newlines, line endings, Unicode and Markdown delimiters.
- MUST re-read the current body before replacement and reconcile any intervening change rather than overwriting another actor's work.

### Report What the Read Establishes

A faithful read might show that `https://example.org/guide` is stored as `` `https://example.org/guide` ``, including the backticks. A footer might replace an attribution line. Even the apparent removal of U+200B (ZERO WIDTH SPACE) can depend on the reader. A connector that drops that character can display a match while hiding an extra stored character, or display a mismatch while the stored body is intact.

- MUST identify the target and read route in the report. For a faithful read, record exact agreement or describe each difference between submitted and stored text, including changes alongside a recognizable pattern. Quote the affected spans where safe or name invisible code points. Attribute a change to a particular layer only with separate evidence.
- MUST report what a transforming read displayed, whether agreement or disagreement, and identify the reader's limitation. Until a permitted faithful read settles the comparison, keep stored fidelity unknown and make no corrective write.
- MUST assess a confirmed difference under [body correction](./publication-and-recovery.md#correct-a-verified-body-difference). Only a [qualified attachment write](#attach-images-and-videos) allows the intended attachment differences described below.
- MUST derive a canonical plan's revision from faithful stored text using the governing plan rules for content boundaries and normalization. Hold approval-dependent work while identity is unknown. If the canonical revision differs from the approved revision, obtain approval for the new revision before dependent work.

## Attach Images and Videos

For a [qualified](./channel-selection.md#qualify-attachment-uploads) `--attach` write, the subcommand determines what survives. `create` takes the body composed directly. `edit` with a body file replaces the body with that file. `edit` without a body flag keeps the stored body and appends the attachments. `--attach` rewrites a relative reference in place to the uploaded `user-attachments` URL. Unreferenced attachments land at the end, away from the content they illustrate.

- MUST build the body file for an `edit` from the byte-faithful stored body, not from a sanitized read.
- SHOULD place a visual beside the relevant content (such as an acceptance criterion) as a relative reference and put unreferenced visuals in a comment instead of appending them to the body.
- MUST NOT attach into a body that holds a canonical plan, whose identity a change loop derives from its stored bytes: a rewrite or append changes the plan. Attach in a comment instead.
- MUST re-read the stored body after any `--attach` write. Accept only the intended relative-reference rewrites to the uploaded `user-attachments` URLs or the intended appended attachments. Report every other difference under the comparison rules above.
