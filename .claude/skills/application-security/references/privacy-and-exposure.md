# Access Control and Data Exposure

Check every recipient of content, identifiers, environment values, analytics properties and error context. A public route can expose a record through metadata alone.

## Build Securely

Check the caller's authority for each action on the actual record. A valid identifier can still belong to someone else.

- MUST default a public surface to the least data that renders the feature — select the public fields in, rather than returning a whole record and trimming it down.
- MUST gate unpublished, preview, draft, and admin-only content behind an explicit authenticated check, not behind an unguessable route.
- MUST keep internal identifiers, database IDs, storage keys, stack traces, and environment-derived values out of any public response, metadata route, or analytics payload.
- MUST parse a data-layer record through its public schema before serializing it, so non-public fields cannot ride along.
- MUST expose a value through the framework's public/client env-var prefix only when it is safe for every visitor to read. Prefer a derived boolean or public identifier over a broad value.
- MUST give any locally-gated code path an equivalent production path — never ship a localhost-only auth bypass.
- SHOULD confirm each publicly served asset (media, cover, avatar, blob-backed) is intentionally public before exposing its URL.

## Public Content Boundaries

The public surface may render published content, public profile data, public media assets, metadata, and search/discovery files. Unpublished, preview-only, admin-only fields, secrets, and operational identifiers are not public just because the author controls the content layer.

- MUST flag Critical if unpublished or preview content can be reached from a public route without the authenticated draft/preview path.
- MUST flag Critical if sitemap, robots, structured data (e.g., JSON-LD), social-preview (Open Graph) image routes, or generated page metadata can expose unpublished content or private fields.
- MUST flag Major if a public response exposes internal storage keys, database IDs, raw data-layer records, stack traces, or environment-derived values that are not required for the user-facing feature.
- SHOULD verify that public media exposure is intentional for the publicly served asset resources (media, cover images, avatar images, and any blob-backed assets).

## Client and Environment Exposure

Values sent to the browser/client are public. The framework's public/client-exposed env-var prefix is a release decision, not only a typing convenience.

- MUST flag any newly exposed client-prefixed env value unless it is safe for every visitor to read.
- MUST flag Critical if secrets, tokens, DSNs with auth tokens, admin emails, session values, or database URLs can reach client bundles, HTML, metadata, logs, or analytics payloads.
- MUST verify `process.env.*` access remains limited to the env-access files allowed by [secret-handling](./secret-handling.md).
- SHOULD ask for a narrower public value when a client component only needs a derived boolean or public identifier.

## Diagnostic Destinations

A local logger can serialize an exception's cause and a console integration can forward that output. A fixed outer message can therefore expose JSON source, SQL or bound parameters.

- MUST verify each destination's authorization against its actual serialized fields, including nested causes and context attached by automatic capture. Approve a retained cause only where that detail is permitted for every recipient, including log forwarding bridges. Otherwise require a fixed classification with the original exception omitted.
- MUST flag consent checks placed after remote capture or enqueue. A transport that discards events after capture still exposes them to the collector.
- SHOULD request evidence from the project's error-tracking verification procedure when a destination or forwarding path is uncertain. Withhold approval until the evidence covers each recipient and its consent gate.

## Localhost / Production Divergence

Local-only code can escape production tests and fail after deployment.

- MUST flag Major if the diff causes a code path to execute only when running locally (per the project's environment flag) but no equivalent exists for production — a localhost-only auth bypass that ships to production via a deployed branch is a recurring class of bug.
