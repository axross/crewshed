# Focused checks

[Set up Node](./check-setup.md#set-up-the-node-checks) in this shell. Run each applicable
script with Node and an optional directory (default `./docs`). Exit 0
means PASS or “Nothing to check” (root `index.md` missing, not a file or
stat failed), 1 findings, 2 usage or execution errors.
Pre-OKF links get path checks only. Open affected fragments
from callers to check headings and answers.

At the checkout root run
`node "$scripts_dir/check-references.mjs" --source-root . docs`.
Reject relative links beyond the set even if they resolve. For a separate manual,
set `export_dir` to its delivered root outside the checkout and run `node "$scripts_dir/check-references.mjs" "$export_dir"`.

| Command                | Question                                                                                                                         |
| ---------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `check-index.mjs`      | Can readers reach every page from the root index? OKF routes may use nested indexes. Legacy layouts list pages directly.         |
| `check-references.mjs` | Do local Markdown links, fragments and OKF path fields resolve? Also checks rendered HTML links and images for export usability. |
| `check-glossary.mjs`   | Does each legacy flat spec have a matching glossary heading? OKF type names do not imply a glossary pairing.                     |
