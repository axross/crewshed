# Page Format

Changing a page's metadata, even as a proposal, also needs [check-setup.md](./check-setup.md) and its format's check: [plain](./check-focused.md) or OKF ([setup](./check-docs.md), [check](./check-root.md)).

## Detect before proposing

“Adopt OKF for our engineering docs” calls for reviewing the populated
collection as it stands at checkout. Valid frontmatter can coexist with two
answers to the same question or a release command separated from its stop
condition.

| Request                                          | Work and completion claim                                                                                                            |
| ------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------ |
| Start a new or empty bundle                      | Answer the [first reader question](./start.md#start-with-a-reader).                                                                  |
| Add a first operations guide to an existing root | [Use the existing index and placement rules](./placing.md#choose-the-home-for-an-edit).                                              |
| Migrate a populated root or package              | [Assess the collection](./assess.md#assess-the-collection), design its subject layout, then migrate and verify the covered subjects. |
| Add frontmatter only                             | Make the requested format changes and report the format checks. Leave the editorial outcome open.                                    |
| Fix one page or keep docs current after a change | [Choose where the changed answer belongs](./placing.md#choose-the-home-for-an-edit) and update its callers.                          |

**Guidelines:**

- MUST identify the requested root or package and its entry points. Record in project guidance whether readers use only the checkout or also receive a separately distributed manual. For a separate manual, identify the project procedure that produces it. Select the checks for that format and distribution ([pre-OKF](./check-focused.md), [OKF root](./check-root.md) or [export](./check-export.md)).
- MUST preserve a working legacy layout until the project adopts migration. Follow its change gates, then carry an approved migration through to the owning pages and callers.

## OKF v0.3 requirements

OKF consumers discover typed concepts, assets and reserved navigation files
within one bundle. Untyped Markdown can coexist with concepts. The format
leaves the vocabulary open, so a consumer can encounter a type it has never
seen. See the [OKF v0.3 specification](https://github.com/open-knowledge-format/open-knowledge-format/blob/527e81aff55992be21507e97004286789126f88c/SPEC.md).

**Guidelines:**

- MUST write a concept as UTF-8 Markdown with a YAML 1.2 core-schema mapping between lines containing exactly `---`. Its only universally required field is a nonempty string `type`. Keys must be unique.
- MUST reserve `index.md` and `log.md` at every depth. Nested indexes and logs have no frontmatter. An existing OKF log uses newest-first YYYY-MM-DD headings. Git-backed living docs use the commit history for changes. Leave the optional log out when bootstrapping.
- MAY declare `okf_version: "0.3"`, a title and a description on the root index.
- SHOULD edit only the metadata the change affects, preserving existing extension keys and values.
