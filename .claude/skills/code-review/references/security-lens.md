# Security and Privacy

Security findings carry fixed severity floors (see severity.md) because their worst case is severe even when the diff is small. Treat every value that crosses a trust boundary as hostile until the code proves otherwise.

- Flag any secret, token, credential, or private key committed in source, config, or a test, and any secret read outside the project's sanctioned configuration path.
- Flag request input (path and query params, headers, bodies, and uploaded content) that reaches a query, a shell command, a filesystem path, or an outbound request without validation and coercion; static types do not guarantee runtime shape.
- Flag rendering of untrusted content into a raw-HTML sink or an unsanitized attribute, and any dangerous URL protocol (e.g., `javascript:`) not stripped before it reaches a rendered link.
- Flag data or an endpoint that lacks the access control its sensitivity requires, and any non-public content reachable through a public route, metadata, sitemap, or media URL.
- Flag a `fetch` (or equivalent) of a user- or content-controlled URL that could be steered at an internal-network host, and any new external host added to an allowlist without tight scoping.
- You should flag analytics or error-reporting changes that capture unnecessary PII, secrets, or private content, and a client-exposed environment variable holding a value that should stay server-side.
- You should flag a new dependency that is unjustified, unmaintained, or ships an install-time script that runs unexpected code, and confirm the lockfile was updated.
