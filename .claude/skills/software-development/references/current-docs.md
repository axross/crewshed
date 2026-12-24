# Current External Documentation

Check vendor behavior against vendor docs even for read-only API questions. For project commands use [project-docs.md](./project-docs.md).

## Check a Vendor Claim

The latest API reference may list `timeout` even if the project's previous major release rejects it. Match the installed version before relying on that parameter.

**Guidelines:**

- MUST follow the project's external-research practices, where present, for source ranking, version matching, when to stop and how to report evidence.
- MUST use the installed source and lockfile to establish the version when the project has no external-research practices. Use matching official documentation as the primary source, name the sources and versions checked, and identify any gap that leaves the claim unverified.

## When to Refresh Docs

Breaking changes and new defaults can invalidate yesterday's answer. Use the project's list to identify fast-moving dependencies.

**Guidelines:**

- MUST consult current official docs before changing behavior governed by a fast-moving framework, service, or tool the project depends on.
- MUST treat the dependencies the project documents as fast-moving as the ones this rule covers, and add a dependency to that list when the project takes on another.

## Configuration and Discovery Files

A small syntax error in linter or formatter configuration, skill frontmatter, a hook or settings file can disable the tool for every output. The vendor controls that syntax.

**Guidelines:**

- MUST refresh the owning tool's official docs before changing a configuration or discovery file whose mismatch would break the toolchain or agent discovery rather than a single output.
- SHOULD consult the project's documentation for which of its files carry that risk, rather than inferring it from a filename.
