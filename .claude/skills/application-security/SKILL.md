---
name: application-security
description: Writing secure-by-default code or reviewing OWASP Top 10:2025 risks, including injection, XSS, SSRF, secrets, access control, privacy, PII and dependency review. Use for "is this safe", "harden", "security", "secure by default", schema validation, coercion, async parsing, forms, generated schemas, unchecked fetch or JSON.parse results and query parameters displayed as page text. Tool-owned admin UIs own request validation and CSRF.
user-invocable: false
---

# Application Security

Apply whenever building or reviewing code handling untrusted input, secrets, outbound requests, rendered content or dependencies. Build in controls so callers cannot forget. Before merge flag new risks as indicated (Critical, Major, Minor), mapped to local terms. Respect review exclusions. Never flag inside tool-owned admin route segments.

Cover equivalents even without adjacent guidance. Prefer naming relevant owners. Frameworks own handler placement and signatures, server state owns caching, invalidation and refetching, component practices own receiving, rendering and testing results, and instrumentation chooses signals.

Skip unrelated references.

## OWASP Top 10:2025 Coverage

In [2025](https://owasp.org/Top10/2025/), A01 Broken Access Control includes SSRF (formerly separate) and CSRF. Exposure spans A01 and A02 Security Misconfiguration, secrets A02 and A04 Cryptographic Failures. A03 Software Supply Chain Failures covers more than outdated components. Input and output checks address A05 Injection.

## Input Validation

[Validate requests and stored records](./references/input-validation.md) at runtime before use, caching or logging. Check handlers, server actions, data access, uploads, authored feeds, route and query inputs even for display. Recheck forms server-side because clients can bypass validation.

Follow the failure contract. Stay quiet if and only if specified, including default-off probes. Return typed failure for corrupt required state even if a fallback renders.

## Validation contracts

- [Parse once at entry](./references/validation-boundary.md). Derive shapes from schemas. Treat inputs as unknown. Casts cannot validate. Pass only parsed results inward. Never reparse inward or validate trusted internal data. Bridge validators once. Hoist schemas to module scope for reuse. Share primitive constraints and derive variants. Parsing can deep-copy and break identity.
- [Failures and tests](./references/validation-boundary.md). Branch for recovery or throw to a handler. Map failures to domain errors. Formatted errors can leak keys and values. Use only bounded approved labels and codes per recipient. Test custom constraints on observed inputs since generators assume correctness. Check rejection by tag or throw. Prefer paths or codes.
- [Bound attacker work](./references/security-posture.md) before regex or costly checks. Bound arrays and depth. Reject cycles before parsing to avoid loops. Strip extras by default to prevent mass assignment. Parsing cannot authorize, escape HTML or secure a fetch. Verify claims separately, resolve paths and check containment, parameterize SQL and authorize each action on the actual record at access time. A valid ID can name someone else's record. Domain logic decides permissions, quotas and uniqueness.
- [Formats and variants](./references/wire-values.md) follow producer evidence. Distinguish UUIDs from looser GUIDs. Require finite numbers and safe integers for whole values. Distinguish exhaustive and partial key sets. Parse whole arrays once. Use literal tags per branch when available for speed and clear errors. Require exclusive matches if overlap is invalid. Model varying completeness on one object. Intersections can fail to merge.
- [Custom checks](./references/wire-values.md) must never throw. Point cross-field errors at the field to fix. Skip comparisons on invalid inputs and abort wasted work. Preprocess only as needed for validation and reshape after it. Any async check requires async parsing in all callers.
- [Match producer absence](./references/defaults.md). Normalize mixed null and omission where equivalent. Input defaults parse. Output defaults bypass checks. Masking invalid data hides drift.
- [Convert text](./references/text-input.md) explicitly. Distinguish absent or blank required numeric queries from zero. Blank numeric fields send empty strings. Unchecked boxes omit keys. "false" is truthy in JS. Use raw inputs for form defaults and parsed values on submit. Validate required startup configuration and apply documented optional defaults.
- [Pair storage reads and writes](./references/stored-values.md) to prevent drift. Map stored shapes to domain shapes. Model patches, creates, depth, drafts and locale separately instead of making everything optional.
- [Generated schemas and model output](./references/model-output.md). Check dialect, input vs output and lost constraints or metadata. Descriptions instruct models. Reuse domain fields. Where strict mode requires all keys, map validated null to omission only where intended. Bound repair attempts and use only provider-approved labels and reasons. Filter agent-facing documents.

## Injection and Output Encoding

[Encode at each framework sink](./references/injection-and-output-encoding.md), including parsed query text and title attributes. Text can execute as markup. Sanitize required HTML and check pipelines, custom nodes and media for bypasses. Require HTTP(S) for web links and fetches. Allow `mailto:` and `tel:` for validated contact actions where needed.

## SSRF and Outbound Fetch

[Prefer allowlists](./references/ssrf-and-embeds.md) for user or CMS URLs. Validate resolved addresses against reserved ranges and cloud metadata before connecting and at every redirect because DNS can change. Prefer tight timeouts. Check new fetch callers, image hosts, embeds and metadata routes.

## CSRF on Mutation Endpoints

[Protect mutations even without fetches](./references/ssrf-and-embeds.md#csrf-on-mutation-endpoints) because browsers can send cookies cross-site.

## Access Control and Data Exposure

[Allowlist the minimum per recipient](./references/privacy-and-exposure.md) to hide new fields. Gate preview, unpublished and admin content explicitly. Check localhost gates and public assets. Exclude internal IDs, storage keys and env values from public data, metadata and analytics. Trace nested diagnostic causes through logs, capture and forwarding under consent.

## Secret and Environment-Variable Handling

[Centralize secret reads](./references/secret-handling.md) to prevent leaks. Ban secrets in commits, client prefixes, bundles, logs and telemetry. Check the `process.env` whitelist. Use placeholders in `.env.example`.

## Supply Chain

[Prefer standard or platform APIs](./references/supply-chain.md). Require justified, maintained, platform-agnostic dependencies pinned by lockfile without unvetted lifecycle scripts. Review manifests and locks for weight, compatibility, licenses and vulnerabilities. Assess CI credentials, writable outputs and downstream downloads separately because trusted publisher tags and immutable action SHAs cannot guarantee safe execution.
