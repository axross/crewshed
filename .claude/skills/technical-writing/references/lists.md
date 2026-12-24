# Lists and Tables

Apply these rules in two modes. **Author:** choose the container — prose, bullets, numbered steps, a table, a code block, or a diagram — and format what goes inside it. **Review:** check that each container matches the content it holds, and raise a finding where a table has no real comparison axis or a list breaks parallelism. The choice of container is part of the meaning in both modes; a list versus a table versus prose tells the reader how to read the content.

## Choosing the Container

The container you pick signals how the content should be read: bulleted lists for unordered sets, numbered lists for sequences whose order carries meaning, tables for items compared across a shared set of attributes, and prose for a single connected argument.

**Examples:**

> A set of options, a set of features, or a set of caveats reads naturally as a bulleted list because the reader could rearrange the items without loss of meaning.

> Comparing three database engines across cost, latency, and durability reads best as a table because the items share a consistent set of attributes worth comparing column-by-column.

**Guidelines:**

- SHOULD use a **bulleted list** when items are unordered and the reader could rearrange them without loss of meaning.
- SHOULD use a **numbered list** when order matters — procedures, ranked alternatives, or any sequence whose meaning changes when reordered.
- SHOULD use a **table** when items share a consistent set of attributes worth comparing column-by-column.
- SHOULD keep content as **prose** when it is genuinely a single connected argument; bulleting connected reasoning fragments it and removes the connective tissue.
- MAY express a list of two items as prose with "and"/"or"; promote to a list at three or more items, and at any count when the items are non-trivially long.
- MUST promote an "embedded list" inside a sentence ("…by first X, then Y, and finally Z…") to a real list when the sequence is the point of the sentence.

## Parallelism in List Items

List items in a single list should share grammatical form — the same part-of-speech start, the same approximate length, the same capitalization, and the same end punctuation. Items that resist parallelism are a signal that the list is heterogeneous and should be split rather than forced.

**Bad Examples:**

> A list whose first item is a noun phrase, second is an imperative sentence, and third is a question fails parallelism; fix the form before publishing.

**Guidelines:**

- MUST keep list items grammatically parallel — same part-of-speech start, same approximate length, same capitalization, same end punctuation.
- MUST keep capitalization and punctuation consistent across all items in one list — either every item is a complete sentence ending in a period, or every item is a noun phrase with no period; never mixed.
- SHOULD split a list whose items resist parallelism into two lists with different headings rather than forcing parallelism through awkward phrasing.

## Numbered Procedure Steps

Give the reader a way to tell whether to continue or take another action.

**Good Example:**

> Check that Python 3 is available before running the service URL example:
>
> 1. Open a terminal.
> 2. Run `python3 --version`. The output should start with `Python 3.`
>
>    **If the shell cannot find `python3`,** install Python 3 and repeat step 2.

**Guidelines:**

- MUST start each numbered step with an imperative verb in second person — `Run`, `Open`, `Configure`, `Verify`.
- SHOULD describe one user-visible action per numbered step; if a step contains "and then", split it.
- SHOULD place the expected result of a step immediately after the step so the reader can verify before moving on.
- MUST call out decision points inside a procedure explicitly ("If the build fails with X, see Y") rather than burying them in a sentence the reader might miss.
- SHOULD make command steps copy-paste-runnable.

## Introducing Lists and Tables

Every list and table needs a lead-in sentence ending in a colon so the reader knows what they are about to scan; the heading describes the topic while the lead-in describes the list. Very long lists become unscannable and need sectioning, conversion, or splitting.

**Good Examples:**

> "The following flags control retry behavior:" — a lead-in ending in a colon that uses _following_ because the list is on the same screen.

**Guidelines:**

- MUST introduce every list and table with a lead-in sentence ending in a colon.
- SHOULD use the word _following_ (or _below_) in the lead-in when the list is on the same screen; avoid "the list" or "the table" as bare references when the reader can already see it.
- MUST NOT let a list or table appear as the only content under a heading with no introductory sentence.
- SHOULD section long lists (>~10 items) with sub-headings, convert them to a table, or split them — long flat bullet lists are unscannable.

## Tables

Tables earn their cost when the comparison axis is real and every column holds a single, parallel data type under a meaningful header. Keep cells short, keep the column order stable, and demote trivial two-column tables to a description list or prose.

**Good Examples:**

> A column header named "Latency (p95)" names the attribute being compared rather than the position.

**Bad Examples:**

> A "Type" column whose entries are sometimes a TypeScript type and sometimes a free-form description fails the predictability contract.

**Guidelines:**

- MUST give every column a meaningful header that names the attribute, not the position.
- SHOULD keep table cells to at most ~2 sentences; longer content belongs in prose with a reference to it, not crammed into a cell.
- MUST keep each column to a single, parallel data type.
- SHOULD keep a stable column order — when comparing alternatives, put the recommended choice first or last consistently across the document set.
- SHOULD express a table with only two columns and ~3 rows as a description list or prose instead.

## Table Captions

**Guidelines:**

- SHOULD give a table a short, self-contained caption that describes what the reader is looking at, not what the writer drew.

See [visuals.md](./visuals.md#figure-and-table-captions) when a figure needs a caption too.
