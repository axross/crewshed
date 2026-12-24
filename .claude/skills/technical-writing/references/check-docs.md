# The Whole-Root Validator

## Prepare the installed skill

[Set up the Node checks](./check-setup.md#set-up-the-node-checks). For the whole-root check,
prepare the pinned validator in a Python 3 environment with PyYAML.

```bash
python3 -m venv .venv-okf
. .venv-okf/bin/activate
python3 -m pip install PyYAML==6.0.3
validator="$VIRTUAL_ENV/validate-okf-v0.3.py"
curl -fsSL https://raw.githubusercontent.com/open-knowledge-format/open-knowledge-format/527e81aff55992be21507e97004286789126f88c/skills/okf-generate/scripts/validate.py -o "$validator"
```

The command verifies the pinned validator's SHA-256 before invoking Python.
After setup the check runs offline. You can also point `--validator` at the
same file in a local [OKF v0.3 checkout](https://github.com/open-knowledge-format/open-knowledge-format/blob/527e81aff55992be21507e97004286789126f88c/skills/okf-generate/scripts/validate.py).

## Interpret the check

The exit status is **0** when the required checks pass, **1** for findings
that require a fix, and **2** when a setup, invocation or execution problem
prevents a complete check. Use the diagnostics to locate each finding:

- **Required by OKF.** A format error such as frontmatter on a nested `index.md` (`E004`) or on a `log.md` (`E006`) fails the check.
- **Required by this skill.** A living page needs a nonempty string `type`, a route from the root index and resolvable local links and fragments. OKF permits untyped Markdown and emits `W120`. The engineering check determines the type using the YAML 1.2 core schema. For example, an unquoted `type: On` is a string under that schema. The pinned Python parser can still emit `W120` for it. Quoting `"On"` makes both parsers read the same type.
- **Recommendations.** Upstream warnings remain visible. For example, a root index without a version declaration can receive `W125`. Check for an accompanying required finding before deciding what to fix.
- **Editorial review.** The report lists typed pages on both passing and failing runs. For each page, use its reader's question and the claim it owns to [review the declared type](./page-types.md#review-the-declared-type). Root reachability and fragment resolution can pass even when a subject index omits a decision, a valid heading answers another question or a runbook sends a reader through an unrelated guide. [Trace each affected reader's route](./route.md#verify-a-readers-route) to judge the answer and its limits.

Use `--evidence` for immutable **untyped Markdown** and give
its exact bundle-relative path. A reachable companion can cite the source
in its body or a local `sources[].resource` field. For a text receipt such
as `evidence/receipt.txt`, link it from the owning page, open the link in each
supported distribution and compare its bytes with the original. Omit that file from the
`--evidence` arguments.

```bash
node "$scripts_dir/check-docs.mjs" --validator "$validator" --source-root . \
  --evidence evidence/accepted.md --evidence evidence/incident.md docs
```
