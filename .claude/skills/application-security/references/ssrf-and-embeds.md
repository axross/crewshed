# SSRF and Outbound Fetch

Server requests inherit network access. Prevent user or CMS content from choosing internal or unintended targets.

## Build Securely

A denylist is bypass-prone. Prefer exact hosts and network defenses in depth. Bind each connection to a checked address because DNS can change between validation and use. The diagram shows the normal allowlist case.

```mermaid
flowchart TD
    A[Server-side fetch of a URL] --> B{URL derived from user/CMS input?}
    B -->|No| OK[Fetch normally]
    B -->|Yes| C{Host on a strict allowlist?}
    C -->|No| REJECT[Reject the request]
    C -->|Yes| D[Resolve host to its A/AAAA records]
    D --> E{Any resolved IP in a reserved range?}
    E -->|Yes| REJECT
    E -->|No| F[Fetch with automatic redirects disabled and a tight timeout]
    F --> G{Response is a redirect?}
    G -->|No| USE[Use the response]
    G -->|Yes| H{Follow this redirect?}
    H -->|No| STOP[Stop without fetching the redirect target]
    H -->|Yes| TARGET[Use the redirect target as the next URL]
    TARGET --> C
```

Reject these ranges and metadata targets after resolution.

| Range or host                                               | What it is                                          |
| ----------------------------------------------------------- | --------------------------------------------------- |
| `127.0.0.0/8`, `::1/128`                                    | Loopback / `localhost`                              |
| `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`             | RFC 1918 private networks                           |
| `169.254.0.0/16` (incl. `169.254.169.254`), `fd00:ec2::254` | Link-local, incl. AWS/Azure cloud-metadata endpoint |
| `224.0.0.0/4`                                               | Multicast                                           |
| `metadata.google.internal`, `*.internal`                    | Internal hostnames, incl. GCP metadata              |

- MUST prefer an allowlist of exact trusted hosts over a denylist of bad ranges. Use a denylist only as a last resort when the destination is genuinely user-open, and treat it as bypass-prone.
- MUST accept a discrete host or IP as input where the feature allows, rather than a whole URL, to avoid URL-parser-ambiguity bypasses.
- MUST resolve the host and reject the request if any resolved A/AAAA address falls in a reserved range above — validate the resolved IP, not just the URL string.
- MUST disable redirect following (`redirect: "manual"`) on an untrusted-URL fetch, or re-resolve and re-validate the final host after each redirect to defeat DNS rebinding.
- MUST scope an image-host or external-host allowlist entry to a single exact origin, never a wildcard.
- SHOULD pass a tight timeout (e.g., `signal: AbortSignal.timeout(<ms>)`) so a hung internal endpoint cannot stall the request.
- SHOULD protect a mutation endpoint from CSRF by checking `Origin` / `Sec-Fetch-Site` (or a shared-secret header for internal-hook callers), since browsers attach the victim's cookies to cross-site requests.

## The Outbound-Fetch Risk Surface

Check every server fetch of authored or user-controlled URLs, including link previews and embeds.

- MUST flag Critical if the diff removes the URL-validity check (e.g., `URL.canParse(href)`) on an authored URL before it flows into a fetch, without replacing it with a stricter check. That parse is often the only filter keeping malformed URLs out.
- MUST flag Major if the diff adds a new caller that `fetch`-es a user- or CMS-controlled URL without a hostname allowlist or a block-list for internal ranges (e.g., `127.0.0.0/8`, `169.254.169.254` — the cloud metadata endpoint, `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `localhost`, `*.internal`).
- MUST flag Major if a new server-side `fetch` follows redirects (the default `redirect: "follow"`) without checking the final `response.url` host against an allowlist. A redirect can land on an internal host even when the initial URL passes the allowlist.
- SHOULD flag a Minor recommendation that any new outbound fetch passes a tight timeout (e.g., `signal: AbortSignal.timeout(<ms>)`) so a hung internal endpoint does not stall the request.

## Image Optimization and Remote Hosts

The image-host allowlist defines which external origins the server will fetch on a visitor's behalf, so a wildcard entry delegates that fetch capability to every host it matches.

- A pre-existing optimized-image component may use an "unoptimized" escape hatch for an externally fetched image URL — flag a Critical only if the diff worsens this (e.g., promotes the image to an eagerly-preloaded position, or replaces the framework's `<Image>`-style component with a raw `<img>`).

- MUST flag Major if a new entry in the config allowlist of external hosts uses a wildcard hostname or covers more than one origin. Existing entries should be tightly scoped to a single origin.
- MUST flag Critical if a new component renders a media element with an "unoptimized" / host-check-bypassing source for a user- or CMS-controlled URL whose host is not validated. The "unoptimized" path skips the remote-host allowlist check.

## Social-Preview / Sitemap / Robots

Metadata routes run server-side with no user session in front of them, which makes a fetched URL parameter an unauthenticated proxy into the server's network position.

- MUST flag Critical if a social-preview image route accepts a `src` query parameter that flows into `fetch(src)` without an allowlist. This is the canonical OG-image SSRF pattern.
- MUST flag Major if sitemap or robots generation performs an unbounded `fetch` to a user- or CMS-controlled URL — those should read only through the project's own data-access layer where it defines one, and otherwise through an allowlisted, bounded fetch.

## CSRF on Mutation Endpoints

Browsers may attach cookies cross-site. Protect mutations with `Origin` or `Sec-Fetch-Site` checks or a shared-secret header for internal hooks.

- MUST flag Major if a new mutation handler (`POST`, `PUT`, `PATCH`, `DELETE`) does not check the `Origin` or `Sec-Fetch-Site` header for cross-site requests. Even idempotent endpoints can be abused (e.g., to flush caches).
- SHOULD recommend a shared-secret header for new mutation endpoints invoked only by internal hooks (e.g., a data-layer lifecycle hook that triggers revalidation).

## Out-of-Scope

The data or content tool owns CSRF and request validation for its dedicated admin UI even without project review guidance.

- MUST NOT flag findings inside a tool-owned admin route segment. The data/content layer owns its CSRF and request validation there. If the project defines a code-review skill with diff-scoping rules, defer to it for which directories are excluded.
