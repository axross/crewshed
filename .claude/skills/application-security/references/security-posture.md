# Security Posture

## Unknown-Key Handling Is a Real Protection

Strip unmodeled fields by default. Never pass arbitrary extras from
untrusted data through, even for speed. State the purpose of retained keys
at the schema and validate expected extras. Prefer rejecting surprises
when they signal drift, especially with version-controlled producers.

Never spread a permissively parsed object into a write or update.
Select fields explicitly so an added `isAdmin` cannot grant privileges.

## What a Parse Does Not Do

Name the remaining control when adding a schema. Verify an address exists
or belongs to someone independently. Check permission against the caller,
action and actual record. Resolve paths and enforce containment. Parameterize
SQL and encode for each output context. Sanitize required HTML.

Accept only HTTP(S) for incoming URLs to fetch or render as web links.
Enforce protocol and hostname policy again at fetch time because even a
well-formed URL may lead to a private service.

## Constrain Before Checking

Put a maximum length first and stop oversized strings before any regex
or expensive check. Anchor custom patterns and avoid nested quantifiers
because backtracking can grow exponentially. Prefer non-backtracking
patterns and avoid ambiguous alternatives. Use built-in format checks
when available.

## Shapes That Consume Unbounded Work

Prefer a transport body limit as the primary defense. Bound every external
array and recursive depth as well. Never parse a graph that could contain
cycles because traversal may never terminate.

## What Travels With an Error

At credential, payment and personal-data boundaries, never enable input
reporting, interpolate rejected values or attach them to issues. Never
send a rejected value in a client or tracker message. Formatting may retain
private keys and nested causes. Send only bounded, authorized schema labels
and fixed reasons to each client, local log or remote recipient. Map dynamic
paths to a finite vocabulary or omit them.

## The Response Side

Decode JSON text before checking shape. A shape check cannot decode it.
Apply a response schema or sanitizer to any payload containing fields the
recipient may not see. Allowlist outgoing fields. Prefer selecting from
the domain schema so a newly added field stays private. Prefer validation for stable shapes.
For legitimate differences in query depth, locale or drafts that would
break a fixed schema, prefer an allowlisting projection. Document at a projection why it
accepts every input and which guarantees it lacks. Projection alone never
proves validity. On unexpected throws prefer explicit failure with a fixed
classification for an authorized channel or the responsible caller.
