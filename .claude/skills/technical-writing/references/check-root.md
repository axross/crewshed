# Check the whole documentation root

`check-docs.mjs` inventories visible Markdown even if every living page is untyped.
In a populated directory without a root index it reports the missing
`index.md` and continues checking the available pages and links.

## Run and interpret the check

With the [installed skill and validator prepared](./check-docs.md#prepare-the-installed-skill),
run the project gates from the containing checkout at the documentation revision.
This checks `docs/`. `--source-root` resolves links to nearby repository files
but cannot authorize relative links outside the doc set.

```bash
node "$scripts_dir/check-docs.mjs" --validator "$validator" --source-root . docs
```

For checkout-only docs, record checkout, revision and results.
That completes structural checks. For a separate manual,
[check its output](./check-export.md).

**Guidelines:**

- MUST run project gates and the whole-root check for the declared distribution when determining whether a tree meets the required format and engineering rules. Record the validator revision, expected warning paths and reasons, and any unresolved sources or routes.
- MUST verify each named source against its companion and original bytes. Its expected `W120` stays in the report. An additional untyped living page or a separate error on the named source still fails.
