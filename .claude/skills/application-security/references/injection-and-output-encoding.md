# Injection and Output Encoding

Trace each displayed value. For page text, inspect the [text sink](#text-and-html-sinks) even when a schema has already accepted the value as a string. For authored markdown or rich text, also inspect the [pipeline configuration](#pipeline-configuration-to-watch).

## Build Securely

Encoding preserves attributes but cannot vet protocols.

- MUST let the framework encode per output context (HTML body, attribute, URL, JS, CSS) rather than hand-rolling encoding or concatenating strings into markup — encoding for the wrong context is no protection.
- MUST allow only `http:`/`https:` before any `href`, `src` or `style` sink. Strip `javascript:`, `data:` and unknown schemes. For dedicated contact actions the content needs, also allow validated `mailto:`/`tel:` links, supplied or generated.
- MUST forward only a known-safe attribute allowlist (e.g., `href`, `title`) from a custom render node, never spread authored-controlled attributes onto a DOM element, and never emit event-handler attributes (`onClick`, `onError`).
- MUST keep the authored-content format as constrained as the feature allows. For a new content source, check the [pipeline input requirements](./input-validation.md#rendering-pipeline-inputs).
- SHOULD render an external link with the project's safe-link pattern where it defines one, and otherwise with `rel="noopener noreferrer"` and `target="_blank"`. A new tab keeps the page open. The link withholds opener access and referrer.

## Text and HTML Sinks

A JSX string child, a template's auto-escaped interpolation or the DOM's `textContent` displays markup-significant characters as text. A raw-HTML sink interprets the same characters as markup.

- MUST display ordinary untrusted text through a text sink, including a string parsed from a request parameter.
- MUST sanitize authored HTML with a vetted, maintained HTML sanitizer (e.g., DOMPurify) when a feature requires markup. Pass only the sanitizer's output to the HTML sink.
- MUST flag Critical if a new render component passes untrusted content to a raw-HTML sink (e.g., `dangerouslySetInnerHTML`, `innerHTML`, `v-html`, `outerHTML`) outside that sanitized authored-HTML path.
- MUST flag Critical if code constructs a rendered element by concatenating strings or using raw-string templates. Apply the same severity to other paths that bypass framework output encoding outside the sanitized authored-HTML path.

## Pipeline Configuration to Watch

Identify the project's equivalents and watch for changes.

- A "dangerous protocols allowed" setting. If the parser preserves arbitrary schemes, the renderer needs to enforce the URL scheme allowlist before assigning the attribute.
- An unknown-node handler that reports rather than throwing (a silently-permissive fallback can let unexpected node types through).
- A final stage that converts the parsed tree into framework components / DOM, relying on the framework's automatic encoding.

- MUST review rendering-pipeline changes against the current dangerous-protocol handling, unknown-node handling, and output-encoding guarantees.

## Authored Attributes and URL Schemes

A custom node can introduce executable behavior through an event-handler attribute or an unchecked URL scheme.

- MUST flag Critical if a new custom render node emits an element whose attributes include event handlers (`onClick`, `onError`, etc.). Safe handlers forward only known scalar attributes (e.g., `href`, `title`). A node that copies arbitrary attributes is unsafe.
- MUST flag Major if "dangerous protocols allowed" is enabled and a change removes the compensating scheme allowlist without an equivalent scheme check in the renderer.

## Custom Render Nodes / Directives

Every custom node hand-generates markup outside the pipeline's normal path, so it re-assumes responsibility for encoding guarantees the pipeline otherwise provides for free.

- MUST flag Critical if a new custom node's component renders unescaped HTML from any authored attribute or child value.
- MUST flag Critical if a new node accepts user-controlled HTML in an attribute and assigns it to a sink such as `style={…}`, `srcSet`, or a raw-HTML prop.
- MUST flag Major if a node emits an `<a>` tag for an external URL without `rel="noopener noreferrer"` and `target="_blank"`, or without the project's established safe-link pattern where it defines one.

## Image / Media Sources

An optimizer's “unoptimized” option may skip the only host check on a user-controlled URL.

- Flag an existing bypass only if the diff worsens it (e.g., removes a metadata/source filter, or promotes the image to an eagerly-preloaded position).

- MUST flag Critical if a new component renders a media element with an authored-content-derived source that bypasses the host-allowlist check (e.g., via an "unoptimized" / raw `<img>` escape hatch) without an allowlist check.

## Framework-Specific Pitfalls

Framework auto-encoding is contextual — the same string is inert as text content but live as a URL or attribute — so proof of safety in one sink proves nothing about another.

- MUST flag Critical if a value derived from authored content is auto-encoded in one place (e.g., a list key) but the same value is also rendered into a URL/attribute sink without canonicalization, so it still flows unencoded to the DOM.
- MUST flag Major if a new component spreads authored-content-controlled attributes directly onto a DOM element without filtering to a known-safe attribute allowlist.

## Bypass Paths

A constrained input format is itself a security control: every capability the format cannot express is an attack the pipeline never has to defend against.

- MUST flag Critical if new code processes raw HTML through a pipeline that previously accepted only a constrained format — that widens the attack surface to anything the HTML layer accepts.
- MUST flag Critical if a new module loads authored content from the filesystem or arbitrary HTTP at runtime — the project rule is that all such content comes from the trusted data/content layer.
