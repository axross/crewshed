# Secret and Environment-Variable Handling

Keep secrets behind one boundary. Check both the diff and where runtime values can travel.

## Build Securely

A single typed module makes each reader visible.

- MUST read every secret through the project's single env boundary — an env-derived runtime barrel that re-exports typed values — where the project defines one, and never through `process.env.*` scattered across modules. On a project with no such boundary, confine env access to one module and treat introducing that boundary as the fix.
- MUST NOT hardcode a credential, token, DSN, connection string, or password literal in source, tests, or fixtures — even temporarily. Read it from an env var and document a placeholder in `.env.example`.
- MUST keep secret-bearing files (`.env.local`, `.env.*.local`, `*.pem`, `*.key`) gitignored so they never enter a commit.
- MUST apply the framework's public/client env-var prefix ONLY to values safe for every visitor to read. Treat the prefix as the public-bundle boundary, not a naming convenience.
- MUST keep secrets out of log lines, error-report extras, and analytics payloads, including nested error context.
- SHOULD prefer scoped, short-lived credentials, and rotate any secret the moment it reaches version control or a shared log — deletion does not undo the exposure.
- SHOULD add a placeholder line to `.env.example` in the same change that introduces a new runtime env var, so a fresh checkout documents what it needs.

## Committed Secrets

Every clone may retain a deleted secret. Rotate it immediately.

- MUST flag Critical if the diff contains a literal matching any of these shapes
  - A service credential — a long random string assigned to an application-secret variable outside the single sanctioned config file that legitimately holds it
  - A service token with an embedded auth secret (e.g., a connection URL or DSN that includes credentials past the host)
  - A storage / blob access token (recognizable by its provider-specific prefix)
  - A database auth token (often JWT-shaped)
  - A test-user password literal anywhere outside `.env.example`
  - A third-party analytics or service token outside the whitelisted env-access files
- MUST flag Critical if `.env.local`, `.env.production`, `.env`, or any `*.pem` / `*.key` file appears in the diff. They are gitignored — appearance means the gitignore was bypassed.
- MUST flag Major if a value previously read from `process.env.*` is hard-coded into the diff "for testing".

## `process.env` Whitelist

Flag Critical for any new `process.env.*` access outside the project's approved files. Typical exceptions serve different phases.

| File category                  | Why it is whitelisted                                                                                                                      |
| ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------ |
| The env-derived runtime barrel | The single sanctioned module that reads env vars and re-exports typed runtime values (origin, environment name, service DSNs/tokens, etc.) |
| Data-layer config              | The data/content layer needs DB/storage credentials at build/startup time                                                                  |
| App-framework config           | Build/config-time access to CI and deployment env vars                                                                                     |
| Test config                    | Test config-time access to CI flags, base URL, and automation-bypass secrets                                                               |

- MUST flag Critical if a component, repository, helper, request handler, or data-layer resource reads `process.env` directly, where the project defines a single env-derived runtime barrel it should go through instead. Where the project defines none, flag the scattered access as the finding and name the missing boundary.

## Public / Client-Exposed Env-Var Boundary

Treat a public prefix such as `*_PUBLIC_*` as publication to every client.

- Check even values that may be public by design (environment name, build/commit identifier, error-tracker DSN, analytics token).

- MUST flag Critical if a secret value is read via a client-exposed (public-prefixed) env var. The public prefix is the public-bundle boundary — anything prefixed is shipped to every client.
- MUST flag Major if a new client-exposed env var is introduced without a one-line justification of why it must be public.

## Logging and Telemetry

Logs and telemetry can copy secrets into systems with separate access and retention policies. Trace [diagnostic destinations](./privacy-and-exposure.md#diagnostic-destinations) when a logger or error tracker forwards context.

- MUST flag Critical if a secret value (DSN, token, password, session ID, auth header) reaches any log or console output, error-report extras, or analytics event payload.
- MUST account for a "send default PII" option being enabled in the error-tracker config (if the project enables it) because IP addresses, cookies, and request bodies may already be attached.
- MUST flag Major if a change adds explicitly sensitive context (e.g., a bearer token) on top of that default.

## `.env.example`

An undocumented env var fails at runtime on the next fresh checkout or deployment, long after the change that introduced it merged.

- MUST flag Major if the diff introduces a new env var consumed at runtime but does not add a placeholder line to `.env.example`.
