# Check the export independently

Use the manual the project publishes or stages with its actual export
procedure. With the [installed skill and validator prepared](./check-docs.md#prepare-the-installed-skill),
set `export_dir` to the delivered documentation root outside the checkout.
Supply the same bundle-relative evidence arguments used for the checkout, if any.

```bash
node "$scripts_dir/check-docs.mjs" --validator "$validator" "$export_dir"
```

For each link reported as leaving the bundle, repair the
[citation at its owner](./links.md#portable-targets), produce a
fresh export and rerun the check. The offline validators check local
destinations. An external URL can pass that check even if it cites a moving
branch, a missing file or a section that was renamed.

**Guidelines:**

- MUST run the whole-root check on the actual published or staged documentation outside the checkout without `--source-root` when the project distributes a separate OKF manual.
- MUST include all distributed evidence and linked assets in the export and compare their hashes with the originals.
- MUST trace an index route and any moved fragment offline. For each external source citation, separately open the URL from the export as a recipient and verify its pinned revision, file and cited section. A moving revision, inaccessible file or missing section leaves the citation unresolved.
- MUST record the export artifact and its source revision alongside the checkout results. Give the offline validation result and the independently verified citations, including any unresolved source and the reason.
- SHOULD exercise the example or compare the claim with its implementation when checking runtime behavior.
